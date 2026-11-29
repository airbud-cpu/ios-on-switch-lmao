// SPDX-License-Identifier: GPL-3.0-or-later
use super::{ALIGN_BYTES, DEFAULT_IOS_BYTES, align_down, align_up, format_bytes, interpolate_samples, snap_nearest};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchModel {
    V1,
    V2,
    Lite,
    Oled,
}

impl SwitchModel {
    pub const ALL: [SwitchModel; 4] = [SwitchModel::V1, SwitchModel::V2, SwitchModel::Lite, SwitchModel::Oled];

    pub fn label(self) -> &'static str {
        match self {
            Self::V1 => "Switch (V1)",
            Self::V2 => "Switch (V2)",
            Self::Lite => "Switch Lite",
            Self::Oled => "Switch OLED",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::V1 => "HAC-001",
            Self::V2 => "HAC-001(-01)",
            Self::Lite => "HDH-001",
            Self::Oled => "HEG-001",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            Self::V1 => "Original 2017–2019 console · 6.2\" LCD · narrow kickstand",
            Self::V2 => "2019+ battery-revision console · 6.2\" LCD · narrow kickstand",
            Self::Lite => "Handheld-only console · 5.5\" LCD · attached controls",
            Self::Oled => "7\" OLED screen · wide adjustable stand · LAN dock",
        }
    }

    pub fn is_supported(self) -> bool {
        matches!(self, Self::Oled)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HardmodStatus {
    Yes,
    No,
}

impl HardmodStatus {
    pub const ALL: [HardmodStatus; 2] = [HardmodStatus::Yes, HardmodStatus::No];

    pub fn label(self) -> &'static str {
        match self {
            Self::Yes => "Yes, it is hardmodded",
            Self::No => "No, it is unmodified",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            Self::Yes => "A modchip (Picofly, HWFLY, Instinct-NX, or similar) is installed and can boot hekate.",
            Self::No => "Stock console with no modchip installed; boots straight into Nintendo software.",
        }
    }

    pub fn is_supported(self) -> bool {
        matches!(self, Self::Yes)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GateRejection {
    UnsupportedModel(SwitchModel),
    NotHardmodded,
    HekateNotFound {
        card_name: String,
        card_id: String,
        device_path: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemoScenario {
    Standard,
    NoHekate,
    LowHostSpace,
    PendingJournal,
    WriteError,
    NoCards,
}

impl DemoScenario {
    pub const ALL: [DemoScenario; 6] = [
        DemoScenario::Standard,
        DemoScenario::NoHekate,
        DemoScenario::LowHostSpace,
        DemoScenario::PendingJournal,
        DemoScenario::WriteError,
        DemoScenario::NoCards,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DemoScenario::Standard => "Standard",
            DemoScenario::NoHekate => "No hekate",
            DemoScenario::LowHostSpace => "Low Host Space",
            DemoScenario::PendingJournal => "Pending Journal",
            DemoScenario::WriteError => "Write Error",
            DemoScenario::NoCards => "No Card",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostSpaceShortfall {
    pub required_bytes: u64,
    pub available_bytes: u64,
}

impl HostSpaceShortfall {
    pub fn deficit_bytes(self) -> u64 {
        self.required_bytes.saturating_sub(self.available_bytes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WizardStep {
    Model,
    Hardmod,
    Card,
    Setup,
    Size,
    Confirm,
    Progress,
}

impl WizardStep {
    pub fn label(self) -> &'static str {
        match self {
            Self::Model => "Model",
            Self::Hardmod => "Modchip",
            Self::Card => "microSD",
            Self::Setup => "Setup",
            Self::Size => "Allocation",
            Self::Confirm => "Review",
            Self::Progress => "Install",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Model => "Which Switch do you have?",
            Self::Hardmod => "Is your Switch OLED hardmodded?",
            Self::Card => "Choose a microSD card",
            Self::Setup => "Set up your install",
            Self::Size => "Choose a partition size",
            Self::Confirm => "Review your changes",
            Self::Progress => "Installation progress",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Model => "Check the model number printed on the back of your console (HAC-001, HDH-001, or HEG-001).",
            Self::Hardmod => "Confirm whether your Switch OLED has a hardware modchip installed.",
            Self::Card => "Insert the microSD card from your Switch and select it below.",
            Self::Setup => "Choose the operation and iPadOS release to stage onto your card.",
            Self::Size => "Allocate a 16 MiB-aligned APFS container from FAT32 free space.",
            Self::Confirm => "Verify what stays untouched and confirm the target device.",
            Self::Progress => "Keep the microSD card connected until installation finishes.",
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
    pub host_workspace_bytes: u64,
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
    pub device_path: String,
    pub name: String,
    pub capacity_bytes: u64,
    pub scheme: String,
    pub layout_summary: String,
    pub has_hekate: bool,
    pub slot: SlotStatus,
    pub pending_journal: Option<PendingJournal>,
    pub size_constraints: Option<SizeConstraints>,
    pub unusable_reason: Option<String>,
}

impl CardOption {
    pub fn selectable_for_picker(&self) -> Result<(), String> {
        if let Some(reason) = &self.unusable_reason {
            return Err(reason.clone());
        }
        Ok(())
    }

    pub fn usable_for_mode(&self, mode: Mode) -> Result<(), String> {
        if let Some(reason) = &self.unusable_reason {
            return Err(reason.clone());
        }
        if !self.has_hekate {
            return Err("hekate was not found on this card.".to_owned());
        }
        match mode {
            Mode::Install if !self.slot.has_slot() => {
                Err("No existing iOS slot on this card. Choose Partition & Install.".to_owned())
            }
            Mode::Partition | Mode::PartitionAndInstall if self.size_constraints.is_none() => {
                Err("Not enough contiguous free space on FAT32 to carve a 16 GiB slot.".to_owned())
            }
            _ => Ok(()),
        }
    }

    pub fn matches_confirm(&self, typed: &str) -> bool {
        typed.trim().eq_ignore_ascii_case(&self.id)
    }
}
