// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::{BuildOption, CardOption, GIB, MIB, Mode, format_bytes, format_gib};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageStatus {
    Pending,
    Active,
    Done,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageUnit {
    Bytes,
    Binaries,
    ShaderBuckets,
    Tasks,
    Files,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageState {
    pub id: &'static str,
    pub label: &'static str,
    pub short_label: &'static str,
    pub unit: StageUnit,
    pub weight: u32,
    pub irreversible: bool,
    pub status: StageStatus,
    pub detail: String,
    pub done: u64,
    pub total: u64,
    pub rate_per_sec: u64,
    pub elapsed: Duration,
    ticks_target: u32,
}

impl StageState {
    pub fn fraction(&self) -> f32 {
        match self.status {
            StageStatus::Done => 1.0,
            StageStatus::Pending => 0.0,
            StageStatus::Active | StageStatus::Failed => {
                if self.total == 0 {
                    0.0
                } else {
                    (self.done as f64 / self.total as f64).clamp(0.0, 1.0) as f32
                }
            }
        }
    }

    pub fn progress_summary(&self) -> String {
        match self.unit {
            StageUnit::Bytes => format!(
                "{} / {} · {}/s",
                format_bytes(self.done),
                format_bytes(self.total),
                format_bytes(self.rate_per_sec)
            ),
            StageUnit::Binaries => format!(
                "{} / {} binaries · {}/s",
                format_count(self.done),
                format_count(self.total),
                self.rate_per_sec
            ),
            StageUnit::ShaderBuckets => format!("{} / {} buckets · {}/s", self.done, self.total, self.rate_per_sec),
            StageUnit::Tasks => format!("{} / {} steps", self.done, self.total),
            StageUnit::Files => format!("{} / {} files", self.done, self.total),
        }
    }

    pub fn compact_metric(&self) -> String {
        match self.status {
            StageStatus::Done => super::format_duration(self.elapsed),
            StageStatus::Pending => String::new(),
            StageStatus::Failed => "ERR".to_owned(),
            StageStatus::Active => match self.unit {
                StageUnit::ShaderBuckets => format!("{}/{}", self.done, self.total),
                StageUnit::Tasks => format!("{}/{}", self.done, self.total),
                _ => format!("{}%", (self.fraction() * 100.0).round() as u32),
            },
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
    pub device_path: String,
    pub build_id: Option<String>,
    pub product_id: Option<String>,
    pub ios_size_arg: String,
    pub resuming_journal: bool,
    pub pretranslate: bool,
    pub stages: Vec<StageState>,
    pub active_index: usize,
    pub irreversible_entered: bool,
    pub logs: Vec<String>,
    pub outcome: RunOutcome,
    pub fail_on_write: bool,
    logged_milestones: u8,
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
        let pretranslate = build.is_some_and(|b| b.id.starts_with("24"));
        let mut stages = Vec::new();

        if mode.needs_build() {
            stages.push(StageState {
                id: "prepare",
                label: "Fetch and decode release & IPSW",
                short_label: "Fetch & decode IPSW",
                unit: StageUnit::Bytes,
                weight: 18,
                irreversible: false,
                status: StageStatus::Pending,
                detail: "Waiting".to_owned(),
                done: 0,
                total: 6 * GIB + 200 * MIB,
                rate_per_sec: 48 * MIB,
                elapsed: Duration::ZERO,
                ticks_target: 14,
            });
            if pretranslate {
                stages.push(StageState {
                    id: "pretranslate",
                    label: "Pretranslate arm64e binaries",
                    short_label: "Pretranslate arm64e",
                    unit: StageUnit::Binaries,
                    weight: 16,
                    irreversible: false,
                    status: StageStatus::Pending,
                    detail: "Waiting".to_owned(),
                    done: 0,
                    total: 2_780,
                    rate_per_sec: 230,
                    elapsed: Duration::ZERO,
                    ticks_target: 16,
                });
            }
            stages.push(StageState {
                id: "seed",
                label: "Compile GPU shader seed",
                short_label: "Compile GPU shaders",
                unit: StageUnit::ShaderBuckets,
                weight: 24,
                irreversible: false,
                status: StageStatus::Pending,
                detail: "Waiting".to_owned(),
                done: 0,
                total: 256,
                rate_per_sec: 14,
                elapsed: Duration::ZERO,
                ticks_target: 22,
            });
            stages.push(StageState {
                id: "assemble",
                label: "Build boot files & plan APFS volumes",
                short_label: "Assemble APFS volumes",
                unit: StageUnit::Tasks,
                weight: 10,
                irreversible: false,
                status: StageStatus::Pending,
                detail: "Waiting".to_owned(),
                done: 0,
                total: 6,
                rate_per_sec: 1,
                elapsed: Duration::ZERO,
                ticks_target: 12,
            });
        }
        if mode.needs_size() || resuming_journal {
            stages.push(StageState {
                id: "partition",
                label: if resuming_journal {
                    "Resume FAT32 relocation journal"
                } else {
                    "Partition microSD card"
                },
                short_label: "Partition microSD",
                unit: StageUnit::Bytes,
                weight: 12,
                irreversible: true,
                status: StageStatus::Pending,
                detail: "Waiting".to_owned(),
                done: 0,
                total: 12 * GIB + 400 * MIB,
                rate_per_sec: 52 * MIB,
                elapsed: Duration::ZERO,
                ticks_target: 12,
            });
        }
        if mode.needs_build() {
            stages.push(StageState {
                id: "write_apfs",
                label: "Stream APFS container to partition",
                short_label: "Stream APFS container",
                unit: StageUnit::Bytes,
                weight: 16,
                irreversible: true,
                status: StageStatus::Pending,
                detail: "Waiting".to_owned(),
                done: 0,
                total: 11 * GIB + 200 * MIB,
                rate_per_sec: 64 * MIB,
                elapsed: Duration::ZERO,
                ticks_target: 18,
            });
            stages.push(StageState {
                id: "write_boot",
                label: "Write FAT boot files & finalize GPT",
                short_label: "Stage boot & GPT",
                unit: StageUnit::Files,
                weight: 4,
                irreversible: true,
                status: StageStatus::Pending,
                detail: "Waiting".to_owned(),
                done: 0,
                total: 14,
                rate_per_sec: 14,
                elapsed: Duration::ZERO,
                ticks_target: 8,
            });
        }

        if let Some(first) = stages.first_mut() {
            first.status = StageStatus::Active;
            first.detail = stage_detail(first.id, 0.0, 0, first.total, pretranslate, resuming_journal);
        }

        let build_id = build.map(|b| b.id.clone());
        let product_id = build.map(|b| b.product.clone());
        let ios_size_arg = ios_bytes.map_or_else(|| "existing".to_owned(), |b| format_gib(b).replace(' ', ""));
        let mode_arg = mode_cli_arg(mode);

        let mut cmd = format!(
            "$ switch-install --mode {mode_arg} --device {} --size {ios_size_arg}",
            card.device_path
        );
        if let Some(bid) = &build_id {
            cmd.push_str(&format!(" --build {bid}"));
        }
        if resuming_journal {
            cmd.push_str(" --resume-journal");
        }

        let irreversible_entered = stages.first().is_some_and(|s| s.irreversible);
        let mut run = Self {
            device_path: card.device_path.clone(),
            build_id,
            product_id,
            ios_size_arg,
            resuming_journal,
            pretranslate,
            stages,
            active_index: 0,
            irreversible_entered,
            logs: vec![cmd],
            outcome: RunOutcome::Running,
            fail_on_write,
            logged_milestones: 0,
        };
        if let Some(first_id) = run.stages.first().map(|s| s.id) {
            run.push_stage_start_log(first_id);
        }
        run
    }

    pub fn overall_fraction(&self) -> f32 {
        let total_weight: u32 = self.stages.iter().map(|s| s.weight).sum();
        if total_weight == 0 {
            return 1.0;
        }
        let weighted: f32 = self.stages.iter().map(|s| s.fraction() * s.weight as f32).sum();
        (weighted / total_weight as f32).clamp(0.0, 1.0)
    }

    pub fn total_elapsed(&self) -> Duration {
        self.stages.iter().map(|s| s.elapsed).sum()
    }

    pub fn active_stage(&self) -> Option<&StageState> {
        self.stages.get(self.active_index)
    }

    pub fn cancel(&mut self) -> bool {
        if self.irreversible_entered || !matches!(self.outcome, RunOutcome::Running) {
            return false;
        }
        self.logs
            .push("[info] Cancelled before any sectors were written.".to_owned());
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
        let step_delta = stage.total.div_ceil(u64::from(stage.ticks_target)).max(1);
        stage.done = stage.done.saturating_add(step_delta).min(stage.total);

        if self.fail_on_write && stage.id == "write_apfs" && stage.done * 2 >= stage.total {
            stage.status = StageStatus::Failed;
            stage.detail = "Sector write failure at LBA 0x0040_0000".to_owned();
            let failed_stage = stage.label.to_owned();
            self.logs
                .push("[err] I/O error writing sector 0x0040_0000 (ENXIO)".to_owned());
            self.logs
                .push("[info] Resume state preserved; Horizon FAT32 and emuMMC remained intact.".to_owned());
            self.outcome = RunOutcome::Failed {
                title: "Write interrupted".to_owned(),
                message: "I/O error while streaming the APFS container to the microSD card.".to_owned(),
                failed_stage,
                card_state: "Horizon FAT32 and emuMMC are intact; the iOS partition can be rewritten safely."
                    .to_owned(),
            };
            return false;
        }

        let stage_id = stage.id;
        let done = stage.done;
        let total = stage.total;
        let frac = stage.fraction();
        stage.detail = stage_detail(stage_id, frac, done, total, self.pretranslate, self.resuming_journal);

        if self.logged_milestones == 0 && frac >= 0.30 && done < total {
            self.logged_milestones = 1;
            self.push_stage_milestone_log(stage_id, 1);
        } else if self.logged_milestones == 1 && frac >= 0.65 && done < total {
            self.logged_milestones = 2;
            self.push_stage_milestone_log(stage_id, 2);
        }

        if done >= total {
            self.stages[self.active_index].status = StageStatus::Done;
            self.stages[self.active_index].detail = "Complete".to_owned();
            self.logs.push(self.stage_done_log(stage_id));
            self.active_index += 1;
            self.logged_milestones = 0;

            if let Some((next_stage_id, next_irreversible)) = self.stages.get_mut(self.active_index).map(|next| {
                next.status = StageStatus::Active;
                next.detail = stage_detail(next.id, 0.0, 0, next.total, self.pretranslate, self.resuming_journal);
                (next.id, next.irreversible)
            }) {
                if next_irreversible && !self.irreversible_entered {
                    self.irreversible_entered = true;
                    self.logs
                        .push("[info] Card writes started; cancellation disabled until flush.".to_owned());
                }
                self.push_stage_start_log(next_stage_id);
                return true;
            }

            self.logs
                .push(format!("$ switch-eject --device {} --sync", self.device_path));
            self.logs.push(format!(
                "[ok] Flushed write caches and safely unmounted {}.",
                self.device_path
            ));
            self.outcome = RunOutcome::Done {
                ejected: true,
                preserved_note: "Horizon OS, Atmosphere, emuMMC, and bootargs.txt preserved intact.".to_owned(),
                next_steps: done_next_steps(mode),
            };
            return false;
        }

        true
    }

    fn push_stage_start_log(&mut self, id: &str) {
        let build = self.build_id.as_deref().unwrap_or("24B119");
        let product = self.product_id.as_deref().unwrap_or("iPad12,1");
        let dev = &self.device_path;
        let line = match id {
            "prepare" => {
                format!("$ switch-fetch --product {product} --build {build} --assets boot,overlay,bootstrap,gpu,seed")
            }
            "pretranslate" => format!("$ switch-translate --build {build} --roles os,app-cryptex,system-cryptex"),
            "seed" => format!("$ switch-seed --build {build} --arch gm20b --depth deep --native-buckets 256"),
            "assemble" => format!("$ switch-assemble --build {build} --volumes Switch-iOS-Data,Switch-iOS-Preboot"),
            "partition" if self.resuming_journal => {
                format!("$ switch-part resume --device {dev} --journal switchroot/ios/.part.jnl")
            }
            "partition" => {
                format!("$ switch-part relocate --device {dev} --journal switchroot/ios/.part.jnl")
            }
            "write_apfs" => format!("$ switch-apfs write --device {dev} --slot 10 --build {build}"),
            "write_boot" => {
                format!("$ switch-sd install --device {dev} --dest switchroot/ios --ini bootloader/ini/ios.ini")
            }
            _ => return,
        };
        self.logs.push(line);
    }

    fn push_stage_milestone_log(&mut self, id: &str, milestone: u8) {
        let dev = &self.device_path;
        let size = &self.ios_size_arg;
        let line = match (id, milestone) {
            ("prepare", 1) => {
                "[info] Fetched AEA key from WKMS · decoding OS root container (5.8 GiB UDIF -> APFS)".to_owned()
            }
            ("prepare", 2) => {
                "[info] Extracted System & App cryptex DMGs + 5 IM4P members (kernelcache, DeviceTree, trust caches)"
                    .to_owned()
            }
            ("pretranslate", 1) => {
                "[info] Pretranslated OS volume (1,482 Mach-O binaries + /private/var deltas)".to_owned()
            }
            ("pretranslate", 2) => {
                "[info] Pretranslated App (408) & System (890) cryptexes · emitted a64x-cache-pretranslated.bin"
                    .to_owned()
            }
            ("seed", 1) => {
                "[info] Matched SwitchShaderStack 7a4c91e20f8b3d12 · crawled QuartzCore & cryptex metallibs".to_owned()
            }
            ("seed", 2) => {
                "[info] Compiled 16/16 pipeline pack buckets -> pack.bin · compiling 256 native GM20B shader buckets"
                    .to_owned()
            }
            ("assemble", 1) => {
                "[info] Built boot package (bl31, bl33, kernelcache, DeviceTree, installd cdhash, launchd catalog)"
                    .to_owned()
            }
            ("assemble", 2) => {
                "[info] Seeded Switch-iOS-Data (overlay, switch-bootstrap, TegraGM20BMetal + shader seed) & sealed Preboot cryptexes".to_owned()
            }
            ("partition", 1) => {
                "[info] Relocated occupied FAT32 tail clusters in 48 journaled batches (CRC32 verified)".to_owned()
            }
            ("partition", 2) => {
                format!("$ switch-part commit --device {dev} --slot 10 --align 16MiB --size {size}")
            }
            ("write_apfs", 1) => {
                "[info] Marked GPT slot #10 as iOS-setup · Phase A/B streaming System, Data & Preboot extents".to_owned()
            }
            ("write_apfs", 2) => {
                "[info] Phase C: committing APFS spaceman, omap, checkpoint areas & container superblock".to_owned()
            }
            ("write_boot", 1) => {
                "[info] Boot volume updated: 14 written, 2 unchanged (preserved hekate_ipl.ini & bootargs.txt)"
                    .to_owned()
            }
            ("write_boot", 2) => {
                "[info] Promoted GPT partition #10 from iOS-setup to iOS · cleared resume state".to_owned()
            }
            _ => return,
        };
        self.logs.push(line);
    }

    fn stage_done_log(&self, id: &str) -> String {
        match id {
            "prepare" => "[ok] Release assets & IPSW containers verified (SHA-256 matched).".to_owned(),
            "pretranslate" => "[ok] Pretranslation deltas cached (2,780 binaries, cdhash pairs ready).".to_owned(),
            "seed" => "[ok] GPU shader seed ready (stack 7a4c91e20f8b3d12, 261 staged files).".to_owned(),
            "assemble" => "[ok] APFS plan ready: 16,777,216 target blocks (~11.2 GiB to write).".to_owned(),
            "partition" => "[ok] GPT + hybrid MBR updated; 16 MiB-aligned iOS-setup partition committed.".to_owned(),
            "write_apfs" => "[ok] APFS container written & checkpoint superblock verified (64.0 MiB/s).".to_owned(),
            "write_boot" => "[ok] Staged switchroot/ios/, bootloader/ini/ios.ini & finalized GPT.".to_owned(),
            _ => "[ok] Step complete.".to_owned(),
        }
    }
}

fn mode_cli_arg(mode: Mode) -> &'static str {
    match mode {
        Mode::PartitionAndInstall => "partition-and-install",
        Mode::Install => "install",
        Mode::Partition => "partition",
    }
}

fn format_count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn stage_detail(id: &str, frac: f32, done: u64, total: u64, pretranslate: bool, resuming: bool) -> String {
    match id {
        "prepare" if frac < 0.25 => "Resolving release assets (boot, overlay, bootstrap, gpu, seed)".to_owned(),
        "prepare" if frac < 0.55 => "Fetching IPSW spans & WKMS AEA key; unwrapping OS root DMG".to_owned(),
        "prepare" => "Decoding System & App cryptexes and extracting IM4P trust caches".to_owned(),
        "pretranslate" if frac < 0.45 => "Translating OS volume arm64e binaries & /private/var deltas".to_owned(),
        "pretranslate" if frac < 0.72 => "Translating App cryptex binaries & collecting cdhash pairs".to_owned(),
        "pretranslate" => "Translating System cryptex & writing a64x-cache-pretranslated.bin".to_owned(),
        "seed" if frac < 0.12 => "unpack: validating seed.tar & matching SwitchShaderStack key".to_owned(),
        "seed" if frac < 0.24 => "crawl: indexing QuartzCore default.metallib & cryptex corpora".to_owned(),
        "seed" if frac < 0.44 => {
            let b = ((frac - 0.24) / 0.20 * 16.0).clamp(1.0, 16.0).round() as u32;
            format!("pack: compiling GPU pipeline bucket {b}/16 -> pack.bin")
        }
        "seed" if frac < 0.90 => format!("native: compiling GM20B shader bucket {done}/{total}"),
        "seed" => "link: stamping pack.bin & packing rec-7a4c91e20f8b3d12/index".to_owned(),
        "assemble" => match done {
            0 | 1 => "Building boot package (bl31, bl33, kernelcache, DeviceTree, installd pin)".to_owned(),
            2 => "Seeding Switch-iOS-Data from System /private/var".to_owned(),
            3 if pretranslate => "Applying pretranslated OS overlay & cdhash pairs".to_owned(),
            3 => "Applying Switch overlay & system apps".to_owned(),
            4 => "Staging switch-bootstrap, TegraGM20BMetal.bundle & compiled shader seed".to_owned(),
            5 => "Assembling & sealing Switch-iOS-Preboot cryptexes".to_owned(),
            _ => "Planning APFS extents, checkpoint areas & free-space map".to_owned(),
        },
        "partition" if resuming => "Resuming interrupted FAT32 tail relocation journal".to_owned(),
        "partition" if frac < 0.65 => "Relocating occupied FAT32 tail clusters with crash-safe journal".to_owned(),
        "partition" => "Updating GPT + hybrid MBR (16 MiB AU aligned)".to_owned(),
        "write_apfs" if frac < 0.20 => "Marking GPT slot #10 as iOS-setup & writing Phase A relocations".to_owned(),
        "write_apfs" if frac < 0.80 => "Phase B: streaming System, Switch-iOS-Data & Preboot extents".to_owned(),
        "write_apfs" => "Phase C: writing APFS spaceman, omap & container superblock".to_owned(),
        "write_boot" if frac < 0.60 => "Writing switchroot/ios/ payload & bootloader/ini/ios.ini".to_owned(),
        "write_boot" => "Promoting GPT slot #10 to iOS, flushing caches & unmounting".to_owned(),
        _ => "Working".to_owned(),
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
