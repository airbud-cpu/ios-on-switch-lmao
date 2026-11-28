// SPDX-License-Identifier: GPL-3.0-or-later
pub mod fixtures;
pub mod sim;

pub use fixtures::{
    ALIGN_BYTES, COARSE_STEP_BYTES, DEFAULT_IOS_BYTES, FINE_STEP_BYTES, GIB, KIB, MIB, TIB, align_down, align_up,
    demo_builds, demo_cards, format_bytes, format_duration, format_gib, interpolate_samples, snap_nearest,
};
pub use sim::{RunOutcome, SimulatedRun, StageState, StageStatus};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemoScenario {
    Standard,
    PendingJournal,
    WriteError,
    NoCards,
}

impl DemoScenario {
    pub const ALL: [DemoScenario; 4] = [
        DemoScenario::Standard,
        DemoScenario::PendingJournal,
        DemoScenario::WriteError,
        DemoScenario::NoCards,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DemoScenario::Standard => "Standard",
            DemoScenario::PendingJournal => "Pending Journal",
            DemoScenario::WriteError => "Write Error",
            DemoScenario::NoCards => "No Card",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WizardStep {
    Setup,
    Card,
    Size,
    Confirm,
    Progress,
}

impl WizardStep {
    pub fn label(self) -> &'static str {
        match self {
            Self::Setup => "Setup",
            Self::Card => "microSD",
            Self::Size => "Allocation",
            Self::Confirm => "Review",
            Self::Progress => "Install",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Setup => "Set up your microSD",
            Self::Card => "Choose a microSD card",
            Self::Size => "Choose a partition size",
            Self::Confirm => "Review your changes",
            Self::Progress => "Installation progress",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            WizardStep::Setup => "Choose the operation and iPadOS release to stage.",
            WizardStep::Card => "Select the Nintendo Switch microSD card to prepare.",
            WizardStep::Size => "Allocate a 16 MiB-aligned APFS container from FAT32 free space.",
            WizardStep::Confirm => "Verify what stays untouched and confirm the target device.",
            WizardStep::Progress => "Simulated execution — no disk or network I/O is performed.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    PartitionAndInstall,
    Install,
    Partition,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::PartitionAndInstall, Mode::Install, Mode::Partition];

    pub fn needs_build(self) -> bool {
        matches!(self, Mode::PartitionAndInstall | Mode::Install)
    }

    pub fn needs_size(self) -> bool {
        matches!(self, Mode::PartitionAndInstall | Mode::Partition)
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::PartitionAndInstall => "Partition & Install",
            Mode::Install => "Install iPadOS",
            Mode::Partition => "Partition microSD",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            Mode::PartitionAndInstall => {
                "Shrink Horizon FAT32, carve a 16 MiB-aligned iOS partition, and write iPadOS."
            }
            Mode::Install => "Write iPadOS into an existing iOS, iOS-setup, or Linux partition on the card.",
            Mode::Partition => "Shrink Horizon FAT32 and carve an empty iOS-setup slot without installing yet.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildOption {
    pub id: String,
    pub label: String,
    pub product: String,
    pub release_tag: String,
    pub download_summary: String,
    pub min_partition_bytes: u64,
    pub unsupported_reason: Option<String>,
}

impl BuildOption {
    pub fn is_supported(&self) -> bool {
        self.unsupported_reason.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SlotStatus {
    None,
    ExistingIos { size_bytes: u64, partition_index: u32 },
}

impl SlotStatus {
    pub fn label(&self) -> String {
        match self {
            SlotStatus::None => "No iOS slot".to_owned(),
            SlotStatus::ExistingIos {
                size_bytes,
                partition_index,
            } => format!("iOS slot #{partition_index} ({})", format_bytes(*size_bytes)),
        }
    }

    pub fn has_slot(&self) -> bool {
        !matches!(self, SlotStatus::None)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingJournal {
    pub stage: String,
    pub detail: String,
    pub progress_pct: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelocationEstimate {
    Samples(Vec<(u64, u64)>),
    Proportional,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SizeConstraints {
    pub min_bytes: u64,
    pub max_bytes: u64,
    pub total_card_bytes: u64,
    pub fat_total_bytes: u64,
    pub fat_used_bytes: u64,
    pub other_partitions_bytes: u64,
    pub relocate_estimate: RelocationEstimate,
}

impl SizeConstraints {
    pub fn estimate_relocation(&self, ios_bytes: u64) -> u64 {
        match &self.relocate_estimate {
            RelocationEstimate::Samples(points) => interpolate_samples(points, ios_bytes),
            RelocationEstimate::Proportional => {
                if self.fat_total_bytes == 0 || self.fat_used_bytes == 0 {
                    return 0;
                }
                let carved = ios_bytes.min(self.fat_total_bytes) as u128;
                let est = (self.fat_used_bytes as u128 * carved) / (self.fat_total_bytes as u128);
                (est as u64).min(self.fat_used_bytes)
            }
        }
    }

    pub fn clamp_aligned(&self, raw: u64) -> u64 {
        let min = align_up(self.min_bytes, ALIGN_BYTES);
        let max = align_down(self.max_bytes, ALIGN_BYTES).max(min);
        snap_nearest(raw, ALIGN_BYTES).clamp(min, max)
    }

    pub fn default_size(&self) -> u64 {
        self.clamp_aligned(DEFAULT_IOS_BYTES)
    }

    pub fn segments(&self, ios_bytes: u64) -> DiskSegments {
        let ios = self.clamp_aligned(ios_bytes);
        let relocated = self.estimate_relocation(ios).min(self.fat_used_bytes);
        let fat_kept = self.fat_used_bytes.saturating_sub(relocated);
        let new_fat_total = self.fat_total_bytes.saturating_sub(ios);
        let fat_free = new_fat_total.saturating_sub(self.fat_used_bytes);
        DiskSegments {
            fat_kept_bytes: fat_kept,
            fat_relocated_bytes: relocated,
            fat_free_bytes: fat_free,
            ios_new_bytes: ios,
            other_bytes: self.other_partitions_bytes,
            total_bytes: self.total_card_bytes.max(1),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskSegments {
    pub fat_kept_bytes: u64,
    pub fat_relocated_bytes: u64,
    pub fat_free_bytes: u64,
    pub ios_new_bytes: u64,
    pub other_bytes: u64,
    pub total_bytes: u64,
}

impl DiskSegments {
    pub fn remaining_fat_bytes(self) -> u64 {
        self.fat_kept_bytes
            .saturating_add(self.fat_relocated_bytes)
            .saturating_add(self.fat_free_bytes)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardOption {
    pub id: String,
    pub name: String,
    pub capacity_bytes: u64,
    pub scheme: String,
    pub layout_summary: String,
    pub slot: SlotStatus,
    pub pending_journal: Option<PendingJournal>,
    pub size_constraints: Option<SizeConstraints>,
    pub unusable_reason: Option<String>,
}

impl CardOption {
    pub fn usable_for_mode(&self, mode: Mode) -> Result<(), String> {
        if let Some(reason) = &self.unusable_reason {
            return Err(reason.clone());
        }
        match mode {
            Mode::Install if !self.slot.has_slot() => {
                Err("No existing iOS slot on this card — switch to Partition & Install.".to_owned())
            }
            Mode::Partition | Mode::PartitionAndInstall if self.size_constraints.is_none() => {
                Err("Not enough contiguous free space on FAT32 to carve a 16 GiB slot.".to_owned())
            }
            _ => Ok(()),
        }
    }

    pub fn matches_confirm(&self, typed: &str) -> bool {
        typed.trim() == self.id
    }
}

#[derive(Clone, Debug)]
pub struct WizardState {
    pub scenario: DemoScenario,
    pub step: WizardStep,
    pub mode: Mode,
    pub builds: Vec<BuildOption>,
    pub selected_build_id: String,
    pub cards: Vec<CardOption>,
    pub selected_card_id: Option<String>,
    pub ios_size_bytes: u64,
    pub resume_journal: bool,
    pub confirm_text: String,
    pub show_logs: bool,
    pub run: Option<SimulatedRun>,
}

impl WizardState {
    pub fn new(scenario: DemoScenario) -> Self {
        let builds = demo_builds();
        let cards = demo_cards(scenario);
        let mode = Mode::PartitionAndInstall;
        let selected_card_id = first_usable_card_id(&cards, mode);
        let ios_size_bytes = selected_card_id
            .as_deref()
            .and_then(|id| cards.iter().find(|c| c.id == id))
            .and_then(|c| c.size_constraints.as_ref())
            .map_or(DEFAULT_IOS_BYTES, SizeConstraints::default_size);

        Self {
            scenario,
            step: WizardStep::Setup,
            mode,
            builds,
            selected_build_id: "24B119".to_owned(),
            cards,
            selected_card_id,
            ios_size_bytes,
            resume_journal: false,
            confirm_text: String::new(),
            show_logs: false,
            run: None,
        }
    }

    pub fn set_scenario(&mut self, scenario: DemoScenario) {
        self.scenario = scenario;
        self.cards = demo_cards(scenario);
        self.resume_journal = false;
        self.confirm_text.clear();
        self.run = None;
        self.selected_card_id = first_usable_card_id(&self.cards, self.mode);
        self.sync_size_for_selected_card();
        if self.step == WizardStep::Progress {
            self.step = WizardStep::Setup;
        }
    }

    pub fn insert_demo_cards(&mut self) {
        self.scenario = DemoScenario::Standard;
        self.cards = demo_cards(DemoScenario::Standard);
        self.selected_card_id = first_usable_card_id(&self.cards, self.mode);
        self.sync_size_for_selected_card();
    }

    pub fn visible_steps(&self) -> Vec<WizardStep> {
        let mut steps = vec![WizardStep::Setup, WizardStep::Card];
        if self.mode.needs_size() && !self.resume_journal {
            steps.push(WizardStep::Size);
        }
        steps.push(WizardStep::Confirm);
        steps.push(WizardStep::Progress);
        steps
    }

    pub fn selected_build(&self) -> Option<&BuildOption> {
        self.builds.iter().find(|b| b.id == self.selected_build_id)
    }

    pub fn selected_card(&self) -> Option<&CardOption> {
        let id = self.selected_card_id.as_deref()?;
        self.cards.iter().find(|c| c.id == id)
    }

    pub fn select_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.resume_journal = false;
        if self.selected_card().is_none_or(|c| c.usable_for_mode(mode).is_err()) {
            self.selected_card_id = first_usable_card_id(&self.cards, mode);
        }
        self.sync_size_for_selected_card();
    }

    pub fn select_card(&mut self, card_id: &str) {
        if let Some(card) = self.cards.iter().find(|c| c.id == card_id)
            && card.usable_for_mode(self.mode).is_ok()
        {
            self.selected_card_id = Some(card.id.clone());
            self.resume_journal = false;
            self.confirm_text.clear();
            self.sync_size_for_selected_card();
        }
    }

    pub fn choose_resume_journal(&mut self, card_id: &str) {
        if let Some(card) = self.cards.iter().find(|c| c.id == card_id)
            && card.pending_journal.is_some()
        {
            self.selected_card_id = Some(card.id.clone());
            self.resume_journal = true;
            self.confirm_text.clear();
            self.step = WizardStep::Confirm;
        }
    }

    pub fn set_ios_size(&mut self, raw_bytes: u64) {
        if let Some(constraints) = self.selected_card().and_then(|c| c.size_constraints.as_ref()) {
            self.ios_size_bytes = constraints.clamp_aligned(raw_bytes);
        }
    }

    pub fn adjust_ios_size(&mut self, delta_bytes: i64) {
        let target = if delta_bytes >= 0 {
            self.ios_size_bytes.saturating_add(delta_bytes as u64)
        } else {
            self.ios_size_bytes.saturating_sub(delta_bytes.unsigned_abs())
        };
        self.set_ios_size(target);
    }

    pub fn sync_size_for_selected_card(&mut self) {
        if let Some(constraints) = self.selected_card().and_then(|c| c.size_constraints.as_ref()) {
            self.ios_size_bytes = constraints.clamp_aligned(self.ios_size_bytes);
        }
    }

    pub fn can_advance(&self) -> bool {
        match self.step {
            WizardStep::Setup => {
                !self.mode.needs_build() || self.selected_build().is_some_and(BuildOption::is_supported)
            }
            WizardStep::Card => self
                .selected_card()
                .is_some_and(|c| c.usable_for_mode(self.mode).is_ok()),
            WizardStep::Size => self.selected_card().and_then(|c| c.size_constraints.as_ref()).is_some(),
            WizardStep::Confirm => self
                .selected_card()
                .is_some_and(|c| c.matches_confirm(&self.confirm_text)),
            WizardStep::Progress => false,
        }
    }

    pub fn next_step(&mut self) {
        if !self.can_advance() {
            return;
        }
        let steps = self.visible_steps();
        if let Some(pos) = steps.iter().position(|s| *s == self.step)
            && let Some(&next) = steps.get(pos + 1)
        {
            self.step = next;
            if next == WizardStep::Confirm {
                self.confirm_text.clear();
            } else if next == WizardStep::Progress {
                self.start_run();
            }
        }
    }

    pub fn prev_step(&mut self) {
        if self.step == WizardStep::Progress {
            return;
        }
        let steps = self.visible_steps();
        if let Some(pos) = steps.iter().position(|s| *s == self.step)
            && pos > 0
        {
            self.step = steps[pos - 1];
        }
    }

    pub fn jump_to_step(&mut self, target: WizardStep) {
        if self.step == WizardStep::Progress || target == WizardStep::Progress {
            return;
        }
        let steps = self.visible_steps();
        let current_idx = steps.iter().position(|s| *s == self.step).unwrap_or(0);
        if let Some(target_idx) = steps.iter().position(|s| *s == target)
            && target_idx < current_idx
        {
            self.step = target;
        }
    }

    pub fn start_run(&mut self) {
        let Some(card) = self.selected_card().cloned() else {
            return;
        };
        let build = self
            .mode
            .needs_build()
            .then(|| self.selected_build().cloned())
            .flatten();
        let ios_bytes = (self.mode.needs_size() && !self.resume_journal).then_some(self.ios_size_bytes);
        let run = SimulatedRun::start(
            self.mode,
            build.as_ref(),
            &card,
            ios_bytes,
            self.resume_journal,
            self.scenario == DemoScenario::WriteError,
        );
        self.run = Some(run);
        self.step = WizardStep::Progress;
    }

    pub fn restart(&mut self) {
        self.step = WizardStep::Setup;
        self.resume_journal = false;
        self.confirm_text.clear();
        self.run = None;
        self.show_logs = false;
    }

    pub fn preserved_items(&self) -> Vec<String> {
        let mut items = vec![
            "Horizon OS games, screenshots, and Atmosphere files on FAT32".to_owned(),
            "Existing emuMMC and L4T Linux partitions".to_owned(),
            "Existing bootloader/hekate_ipl.ini and switchroot/ios/bootargs.txt".to_owned(),
        ];
        if self.mode == Mode::Partition {
            items.push("No iPadOS files written yet (partition slot only)".to_owned());
        }
        items
    }

    pub fn overwritten_items(&self) -> Vec<String> {
        let mut items = Vec::new();
        if self.resume_journal {
            items.push("Finish interrupted FAT32 tail relocation and commit the iOS-setup partition".to_owned());
        } else if self.mode.needs_size() {
            items.push(format!(
                "Shrink Horizon FAT32 by {} and rewrite GPT + hybrid MBR",
                format_gib(self.ios_size_bytes)
            ));
        }
        if self.mode.needs_build() {
            let slot_desc = self
                .selected_card()
                .map(|c| c.slot.label())
                .unwrap_or_else(|| "iOS partition".to_owned());
            items.push(format!(
                "Format and replace the target {slot_desc} with a fresh APFS container"
            ));
            items.push("Update switchroot/ios/ boot payload and bootloader/ini/ios.ini".to_owned());
        }
        items
    }
}

fn first_usable_card_id(cards: &[CardOption], mode: Mode) -> Option<String> {
    cards
        .iter()
        .find(|c| c.usable_for_mode(mode).is_ok())
        .map(|c| c.id.clone())
}
