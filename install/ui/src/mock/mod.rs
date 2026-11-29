// SPDX-License-Identifier: GPL-3.0-or-later
pub mod fixtures;
pub mod sim;
pub mod types;

pub use fixtures::{
    ALIGN_BYTES, COARSE_STEP_BYTES, DEFAULT_IOS_BYTES, FINE_STEP_BYTES, GIB, KIB, MIB, TIB, align_down, align_up,
    demo_builds, demo_cards, format_bytes, format_duration, format_gib, interpolate_samples, snap_nearest,
};
pub use sim::{RunOutcome, SimulatedRun, StageState, StageStatus};
pub use types::{
    BuildOption, CardOption, DemoScenario, DiskSegments, GateRejection, HardmodStatus, HostSpaceShortfall, Mode,
    PendingJournal, RelocationEstimate, SizeConstraints, SlotStatus, SwitchModel, WizardStep,
};

const LOW_HOST_SPACE_BYTES: u64 = 8 * GIB + 400 * MIB;

#[derive(Clone, Debug)]
pub struct WizardState {
    pub scenario: DemoScenario,
    pub step: WizardStep,
    pub selected_model: Option<SwitchModel>,
    pub hardmod: Option<HardmodStatus>,
    pub rejection: Option<GateRejection>,
    pub mode: Mode,
    pub builds: Vec<BuildOption>,
    pub selected_build_id: String,
    pub cards: Vec<CardOption>,
    pub live_card_ids: Vec<String>,
    pub selected_card_id: Option<String>,
    pub ios_size_bytes: u64,
    pub resume_journal: bool,
    pub confirm_text: String,
    pub host_cache_path: String,
    pub host_available_bytes: Option<u64>,
    pub run: Option<SimulatedRun>,
}

impl WizardState {
    pub fn new(scenario: DemoScenario) -> Self {
        let builds = demo_builds();
        let cards = demo_cards(scenario);
        let mode = Mode::PartitionAndInstall;
        let selected_card_id = first_selectable_card_id(&cards);
        let ios_size_bytes = selected_card_id
            .as_deref()
            .and_then(|id| cards.iter().find(|c| c.id == id))
            .and_then(|c| c.size_constraints.as_ref())
            .map_or(DEFAULT_IOS_BYTES, SizeConstraints::default_size);

        Self {
            scenario,
            step: WizardStep::Model,
            selected_model: None,
            hardmod: None,
            rejection: None,
            mode,
            builds,
            selected_build_id: "24B119".to_owned(),
            cards,
            live_card_ids: Vec::new(),
            selected_card_id,
            ios_size_bytes,
            resume_journal: false,
            confirm_text: String::new(),
            host_cache_path: String::new(),
            host_available_bytes: (scenario == DemoScenario::LowHostSpace).then_some(LOW_HOST_SPACE_BYTES),
            run: None,
        }
    }

    pub fn select_model(&mut self, model: SwitchModel) {
        self.selected_model = Some(model);
        self.rejection = None;
    }

    pub fn select_hardmod(&mut self, status: HardmodStatus) {
        self.hardmod = Some(status);
        self.rejection = None;
    }

    pub fn dismiss_rejection(&mut self) {
        self.rejection = None;
    }

    pub fn set_scenario(&mut self, scenario: DemoScenario) {
        self.scenario = scenario;
        self.cards = demo_cards(scenario);
        self.live_card_ids.clear();
        self.rejection = None;
        self.resume_journal = false;
        self.confirm_text.clear();
        self.run = None;
        self.host_available_bytes = (scenario == DemoScenario::LowHostSpace).then_some(LOW_HOST_SPACE_BYTES);
        self.selected_card_id = first_selectable_card_id(&self.cards);
        self.sync_mode_for_selected_card();
        self.sync_size_for_selected_card();
        if self.step == WizardStep::Progress {
            self.step = WizardStep::Card;
        }
    }

    pub fn set_host_space(&mut self, cache_path: String, available_bytes: Option<u64>) {
        self.host_cache_path = cache_path;
        self.host_available_bytes = if self.scenario == DemoScenario::LowHostSpace {
            Some(LOW_HOST_SPACE_BYTES)
        } else {
            available_bytes
        };
    }

    pub fn required_host_bytes(&self) -> u64 {
        if self.resume_journal || !self.mode.needs_build() {
            return 0;
        }
        self.selected_build().map_or(0, |b| b.host_workspace_bytes)
    }

    pub fn host_space_shortfall(&self) -> Option<HostSpaceShortfall> {
        let required_bytes = self.required_host_bytes();
        let available_bytes = self.host_available_bytes?;
        (required_bytes > 0 && available_bytes < required_bytes).then_some(HostSpaceShortfall {
            required_bytes,
            available_bytes,
        })
    }

    pub fn insert_demo_cards(&mut self) {
        self.scenario = DemoScenario::Standard;
        self.cards = demo_cards(DemoScenario::Standard);
        self.live_card_ids.clear();
        self.rejection = None;
        self.selected_card_id = first_selectable_card_id(&self.cards);
        self.sync_mode_for_selected_card();
        self.sync_size_for_selected_card();
    }

    pub fn sync_live_cards(&mut self, live: Vec<CardOption>) {
        let mut combined = live;
        let live_ids: Vec<String> = combined.iter().map(|c| c.id.clone()).collect();
        let demo = demo_cards(self.scenario)
            .into_iter()
            .filter(|c| !live_ids.contains(&c.id));
        combined.extend(demo);

        self.cards = combined;
        self.live_card_ids = live_ids;

        if let Some(GateRejection::HekateNotFound { card_id, .. }) = &self.rejection
            && !self.cards.iter().any(|c| c.id == *card_id)
        {
            self.rejection = None;
        }

        let keep_selected = self.selected_card_id.as_deref().is_some_and(|id| {
            self.cards
                .iter()
                .any(|c| c.id == id && c.selectable_for_picker().is_ok())
        });
        if !keep_selected {
            self.selected_card_id = first_selectable_card_id(&self.cards);
        }
        self.sync_mode_for_selected_card();
        self.sync_size_for_selected_card();
    }

    pub fn visible_steps(&self) -> Vec<WizardStep> {
        let mut steps = vec![WizardStep::Model, WizardStep::Hardmod, WizardStep::Card];
        if !self.resume_journal {
            steps.push(WizardStep::Setup);
            if self.mode.needs_size() {
                steps.push(WizardStep::Size);
            }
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
        if let Some(card) = self.selected_card()
            && card.usable_for_mode(mode).is_err()
        {
            return;
        }
        self.mode = mode;
        self.resume_journal = false;
        self.sync_size_for_selected_card();
    }

    pub fn select_card(&mut self, card_id: &str) {
        if let Some(card) = self.cards.iter().find(|c| c.id == card_id)
            && card.selectable_for_picker().is_ok()
        {
            self.selected_card_id = Some(card.id.clone());
            self.rejection = None;
            self.resume_journal = false;
            self.confirm_text.clear();
            self.sync_mode_for_selected_card();
            self.sync_size_for_selected_card();
        }
    }

    pub fn choose_resume_journal(&mut self, card_id: &str) {
        if let Some(card) = self.cards.iter().find(|c| c.id == card_id)
            && card.has_hekate
            && card.pending_journal.is_some()
        {
            self.selected_card_id = Some(card.id.clone());
            self.rejection = None;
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

    pub fn sync_mode_for_selected_card(&mut self) {
        let Some(card) = self.selected_card() else {
            return;
        };
        if !card.has_hekate {
            return;
        }
        if card.usable_for_mode(self.mode).is_err()
            && let Some(&fallback) = Mode::ALL.iter().find(|&&m| card.usable_for_mode(m).is_ok())
        {
            self.mode = fallback;
        }
    }

    pub fn sync_size_for_selected_card(&mut self) {
        if let Some(constraints) = self.selected_card().and_then(|c| c.size_constraints.as_ref()) {
            self.ios_size_bytes = constraints.clamp_aligned(self.ios_size_bytes);
        }
    }

    pub fn can_advance(&self) -> bool {
        if self.rejection.is_some() {
            return false;
        }
        match self.step {
            WizardStep::Model => self.selected_model.is_some(),
            WizardStep::Hardmod => self.hardmod.is_some(),
            WizardStep::Card => self.selected_card().is_some_and(|c| c.selectable_for_picker().is_ok()),
            WizardStep::Setup => {
                let mode_ok = self
                    .selected_card()
                    .is_some_and(|c| c.usable_for_mode(self.mode).is_ok());
                let build_ok = !self.mode.needs_build() || self.selected_build().is_some_and(BuildOption::is_supported);
                mode_ok && build_ok && self.host_space_shortfall().is_none()
            }
            WizardStep::Size => self.selected_card().and_then(|c| c.size_constraints.as_ref()).is_some(),
            WizardStep::Confirm => {
                self.selected_card()
                    .is_some_and(|c| c.has_hekate && c.matches_confirm(&self.confirm_text))
                    && self.host_space_shortfall().is_none()
            }
            WizardStep::Progress => false,
        }
    }

    pub fn next_step(&mut self) {
        if !self.can_advance() {
            return;
        }

        match self.step {
            WizardStep::Model => {
                let Some(model) = self.selected_model else {
                    return;
                };
                if !model.is_supported() {
                    self.rejection = Some(GateRejection::UnsupportedModel(model));
                    return;
                }
            }
            WizardStep::Hardmod => {
                let Some(status) = self.hardmod else {
                    return;
                };
                if !status.is_supported() {
                    self.rejection = Some(GateRejection::NotHardmodded);
                    return;
                }
            }
            WizardStep::Card => {
                let Some(card) = self.selected_card() else {
                    return;
                };
                if !card.has_hekate {
                    self.rejection = Some(GateRejection::HekateNotFound {
                        card_name: card.name.clone(),
                        card_id: card.id.clone(),
                        device_path: card.device_path.clone(),
                    });
                    return;
                }
            }
            _ => {}
        }

        self.rejection = None;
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
        if self.rejection.is_some() {
            self.rejection = None;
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
            self.rejection = None;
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
        self.step = WizardStep::Model;
        self.selected_model = None;
        self.hardmod = None;
        self.rejection = None;
        self.resume_journal = false;
        self.confirm_text.clear();
        self.run = None;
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

fn first_selectable_card_id(cards: &[CardOption]) -> Option<String> {
    cards
        .iter()
        .find(|c| c.selectable_for_picker().is_ok())
        .map(|c| c.id.clone())
}
