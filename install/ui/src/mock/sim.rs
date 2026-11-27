// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::{BuildOption, CardOption, MIB, Mode, format_gib};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageStatus {
    Pending,
    Active,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageState {
    pub id: &'static str,
    pub label: &'static str,
    pub irreversible: bool,
    pub status: StageStatus,
    pub detail: String,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub speed_bytes_per_sec: u64,
    pub elapsed: Duration,
}

impl StageState {
    pub fn fraction(&self) -> f32 {
        match self.status {
            StageStatus::Done => 1.0,
            StageStatus::Pending => 0.0,
            StageStatus::Active | StageStatus::Failed => {
                if self.total_bytes == 0 {
                    0.0
                } else {
                    (self.done_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunOutcome {
    Running,
    Done {
        ejected: bool,
        preserved_note: String,
        next_steps: Vec<String>,
    },
    Failed {
        title: String,
        message: String,
        failed_stage: String,
        card_state: String,
    },
    Cancelled {
        message: String,
    },
}

#[derive(Clone, Debug)]
pub struct SimulatedRun {
    pub stages: Vec<StageState>,
    pub active_index: usize,
    pub irreversible_entered: bool,
    pub logs: Vec<String>,
    pub outcome: RunOutcome,
    pub fail_on_write: bool,
}

impl SimulatedRun {
    pub fn start(
        mode: Mode,
        build: Option<&BuildOption>,
        card: &CardOption,
        ios_bytes: Option<u64>,
        resuming_journal: bool,
        fail_on_write: bool,
    ) -> Self {
        let mut stages = Vec::new();
        if mode.needs_build() {
            stages.push(StageState {
                id: "download",
                label: "Download release & IPSW payload",
                irreversible: false,
                status: StageStatus::Pending,
                detail: "Waiting".to_owned(),
                done_bytes: 0,
                total_bytes: 240 * MIB,
                speed_bytes_per_sec: 48 * MIB,
                elapsed: Duration::ZERO,
            });
            stages.push(StageState {
                id: "verify",
                label: "Verify manifests & build shader seed",
                irreversible: false,
                status: StageStatus::Pending,
                detail: "Waiting".to_owned(),
                done_bytes: 0,
                total_bytes: 96 * MIB,
                speed_bytes_per_sec: 64 * MIB,
                elapsed: Duration::ZERO,
            });
        }
        if mode.needs_size() || resuming_journal {
            stages.push(StageState {
                id: "partition",
                label: if resuming_journal {
                    "Resume FAT32 relocation journal"
                } else {
                    "Relocate FAT32 tail & carve iOS slot"
                },
                irreversible: true,
                status: StageStatus::Pending,
                detail: "Waiting".to_owned(),
                done_bytes: 0,
                total_bytes: 160 * MIB,
                speed_bytes_per_sec: 52 * MIB,
                elapsed: Duration::ZERO,
            });
        }
        if mode.needs_build() {
            stages.push(StageState {
                id: "write",
                label: "Stream APFS container to microSD",
                irreversible: true,
                status: StageStatus::Pending,
                detail: "Waiting".to_owned(),
                done_bytes: 0,
                total_bytes: 256 * MIB,
                speed_bytes_per_sec: 64 * MIB,
                elapsed: Duration::ZERO,
            });
            stages.push(StageState {
                id: "boot",
                label: "Stage switchroot/ios & hekate entry",
                irreversible: true,
                status: StageStatus::Pending,
                detail: "Waiting".to_owned(),
                done_bytes: 0,
                total_bytes: 32 * MIB,
                speed_bytes_per_sec: 32 * MIB,
                elapsed: Duration::ZERO,
            });
        }

        if let Some(first) = stages.first_mut() {
            first.status = StageStatus::Active;
            first.detail = "Initializing simulated pipeline".to_owned();
        }

        let build_note = build.map_or("none (partition only)".to_owned(), |b| {
            format!("{} ({})", b.label, b.id)
        });
        let size_note = ios_bytes.map_or("existing slot".to_owned(), format_gib);
        let logs = vec![
            "[sim] Pure UI simulation — zero disk, mount, or network I/O".to_owned(),
            format!("[sim] Mode: {} · Build: {build_note}", mode.label()),
            format!(
                "[sim] Target: /dev/{} ({}) · Allocation: {size_note}",
                card.id, card.name
            ),
        ];

        let irreversible_entered = stages.first().is_some_and(|s| s.irreversible);
        Self {
            stages,
            active_index: 0,
            irreversible_entered,
            logs,
            outcome: RunOutcome::Running,
            fail_on_write,
        }
    }

    pub fn overall_fraction(&self) -> f32 {
        if self.stages.is_empty() {
            return 1.0;
        }
        let sum: f32 = self.stages.iter().map(StageState::fraction).sum();
        (sum / self.stages.len() as f32).clamp(0.0, 1.0)
    }

    pub fn active_stage(&self) -> Option<&StageState> {
        self.stages.get(self.active_index)
    }

    pub fn cancel(&mut self) -> bool {
        if self.irreversible_entered || !matches!(self.outcome, RunOutcome::Running) {
            return false;
        }
        self.logs
            .push("[sim] Cancelled by operator before any sectors were written.".to_owned());
        self.outcome = RunOutcome::Cancelled {
            message: "Cancelled before touching the microSD card. No partitions or files were modified.".to_owned(),
        };
        true
    }

    pub fn tick(&mut self, dt: Duration, mode: Mode) -> bool {
        if !matches!(self.outcome, RunOutcome::Running) {
            return false;
        }
        let Some(stage) = self.stages.get_mut(self.active_index) else {
            return false;
        };

        stage.status = StageStatus::Active;
        stage.elapsed += dt;
        let step_bytes = (stage.total_bytes / 12).max(4 * MIB);
        stage.done_bytes = stage.done_bytes.saturating_add(step_bytes).min(stage.total_bytes);

        if self.fail_on_write && stage.id == "write" && stage.done_bytes * 2 >= stage.total_bytes {
            stage.status = StageStatus::Failed;
            stage.detail = "Simulated sector write failure at LBA 0x0040_0000".to_owned();
            let failed_stage = stage.label.to_owned();
            self.logs
                .push("[err] I/O error writing sector 0x0040_0000 (simulated ENXIO)".to_owned());
            self.logs
                .push("[sim] Partition table and relocation journal remained intact.".to_owned());
            self.outcome = RunOutcome::Failed {
                title: "Write interrupted".to_owned(),
                message: "Simulated I/O error while streaming the APFS container to the microSD card.".to_owned(),
                failed_stage,
                card_state: "Horizon FAT32 and emuMMC are intact; the iOS partition can be rewritten safely."
                    .to_owned(),
            };
            return false;
        }

        stage.detail = stage_detail(stage.id, stage.fraction());

        if stage.done_bytes >= stage.total_bytes {
            stage.status = StageStatus::Done;
            stage.detail = "Complete".to_owned();
            self.logs.push(stage_done_log(stage.id).to_owned());
            self.active_index += 1;
            if let Some(next) = self.stages.get_mut(self.active_index) {
                next.status = StageStatus::Active;
                next.detail = stage_detail(next.id, 0.0);
                if next.irreversible && !self.irreversible_entered {
                    self.irreversible_entered = true;
                    self.logs
                        .push("[sim] Entering card-write phase — cancellation locked for safety.".to_owned());
                }
                return true;
            }
            self.logs
                .push("[sim] Flushed caches and unmounted simulated microSD volumes.".to_owned());
            self.outcome = RunOutcome::Done {
                ejected: true,
                preserved_note: "Horizon OS, Atmosphere, emuMMC, and bootargs.txt preserved intact.".to_owned(),
                next_steps: done_next_steps(mode),
            };
            return false;
        }

        true
    }
}

fn stage_detail(id: &str, frac: f32) -> String {
    match id {
        "download" if frac < 0.5 => "Fetching release bundle & IPSW manifest".to_owned(),
        "download" => "Streaming OS DMG & cryptex slices".to_owned(),
        "verify" => "Verifying SHA-256 digests & precompiling Tegra shader seed".to_owned(),
        "partition" if frac < 0.6 => "Relocating occupied FAT32 tail clusters with journal".to_owned(),
        "partition" => "Updating GPT + hybrid MBR (16 MiB AU aligned)".to_owned(),
        "write" => "Streaming sparse APFS container extents".to_owned(),
        "boot" => "Writing switchroot/ios/boot.bin & bootloader/ini/ios.ini".to_owned(),
        _ => "Working".to_owned(),
    }
}

fn stage_done_log(id: &str) -> &'static str {
    match id {
        "download" => "[ok] Release inputs and IPSW slices verified in local cache.",
        "verify" => "[ok] Cryptex trust cache and Tegra GM20B shader seed ready.",
        "partition" => "[ok] GPT + hybrid MBR updated; 16 MiB-aligned iOS partition committed.",
        "write" => "[ok] APFS container written and superblock checksums verified.",
        "boot" => "[ok] Installed switchroot/ios/ and bootloader/ini/ios.ini.",
        _ => "[ok] Step complete.",
    }
}

fn done_next_steps(mode: Mode) -> Vec<String> {
    match mode {
        Mode::Partition => vec![
            "Re-run the installer in Install iPadOS mode to write an iPadOS release into the new slot.".to_owned(),
            "Horizon OS, saves, and emuMMC remain untouched on the microSD card.".to_owned(),
        ],
        Mode::Install | Mode::PartitionAndInstall => vec![
            "Safely remove the microSD card and insert it into your Nintendo Switch OLED.".to_owned(),
            "Boot into hekate.".to_owned(),
            "Open More Configs -> iOS to boot iPadOS.".to_owned(),
        ],
    }
}
