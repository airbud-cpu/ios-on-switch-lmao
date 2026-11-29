// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::{BuildOption, CardOption, DemoScenario, PendingJournal, RelocationEstimate, SizeConstraints, SlotStatus};

pub const KIB: u64 = 1024;
pub const MIB: u64 = 1024 * KIB;
pub const GIB: u64 = 1024 * MIB;
pub const TIB: u64 = 1024 * GIB;

/// 16 MiB partition alignment boundary matching hekate's AU alignment.
pub const ALIGN_BYTES: u64 = 16 * MIB;
pub const DEFAULT_IOS_BYTES: u64 = 64 * GIB;
pub const COARSE_STEP_BYTES: u64 = GIB;
pub const FINE_STEP_BYTES: u64 = ALIGN_BYTES;

pub fn demo_builds() -> Vec<BuildOption> {
    vec![
        BuildOption {
            id: "24B119".to_owned(),
            label: "iPadOS 27.2".to_owned(),
            product: "iPad12,1".to_owned(),
            release_tag: "v0.2.0".to_owned(),
            download_summary: "~7.8 GiB download · ~24 GiB temp disk space · min 16 GiB card slot".to_owned(),
            min_partition_bytes: 16 * GIB,
            host_workspace_bytes: 24 * GIB,
            unsupported_reason: None,
        },
        BuildOption {
            id: "21H461".to_owned(),
            label: "iPadOS 17.7.11".to_owned(),
            product: "iPad7,1".to_owned(),
            release_tag: "v0.2.0".to_owned(),
            download_summary: "~6.1 GiB download · ~16 GiB temp disk space · min 16 GiB card slot".to_owned(),
            min_partition_bytes: 16 * GIB,
            host_workspace_bytes: 16 * GIB,
            unsupported_reason: None,
        },
        BuildOption {
            id: "25A999".to_owned(),
            label: "iPadOS 28.0".to_owned(),
            product: "iPad14,1".to_owned(),
            release_tag: "v0.3.0".to_owned(),
            download_summary: "~8.4 GiB download".to_owned(),
            min_partition_bytes: 16 * GIB,
            host_workspace_bytes: 26 * GIB,
            unsupported_reason: Some("Requires a newer installer (unknown step kind 'apfs_v3')".to_owned()),
        },
    ]
}

pub fn demo_cards(scenario: DemoScenario) -> Vec<CardOption> {
    if scenario == DemoScenario::NoCards {
        return Vec::new();
    }
    if scenario == DemoScenario::NoHekate {
        return vec![stock_card_without_hekate("disk4")];
    }
    let pending = scenario == DemoScenario::PendingJournal;
    vec![
        CardOption {
            id: "disk4".to_owned(),
            device_path: "/dev/disk4".to_owned(),
            name: "SanDisk Extreme PRO 1TB".to_owned(),
            capacity_bytes: 954 * GIB,
            scheme: "GPT + hybrid MBR".to_owned(),
            layout_summary: "820 GiB FAT32 (410 GiB used) · 64 GiB iOS · 32 GiB emuMMC · 38 GiB L4T".to_owned(),
            has_hekate: true,
            slot: SlotStatus::ExistingIos {
                size_bytes: 64 * GIB,
                partition_index: 10,
            },
            pending_journal: pending.then(|| PendingJournal {
                stage: "Relocating FAT32 tail clusters".to_owned(),
                detail: "Carving 64 GiB iOS-setup partition from FAT32 tail".to_owned(),
                progress_pct: 62,
            }),
            size_constraints: Some(SizeConstraints {
                min_bytes: 16 * GIB,
                max_bytes: 340 * GIB,
                total_card_bytes: 954 * GIB,
                fat_total_bytes: 820 * GIB,
                fat_used_bytes: 410 * GIB,
                other_partitions_bytes: 134 * GIB,
                relocate_estimate: RelocationEstimate::Samples(vec![
                    (16 * GIB, 512 * MIB),
                    (64 * GIB, 4 * GIB + 256 * MIB),
                    (128 * GIB, 14 * GIB),
                    (340 * GIB, 68 * GIB),
                ]),
            }),
            unusable_reason: None,
        },
        CardOption {
            id: "disk5".to_owned(),
            device_path: "/dev/disk5".to_owned(),
            name: "Samsung PRO Plus 256GB".to_owned(),
            capacity_bytes: 238 * GIB,
            scheme: "MBR-only hekate".to_owned(),
            layout_summary: "206 GiB FAT32 (88 GiB used) · 32 GiB emuMMC".to_owned(),
            has_hekate: true,
            slot: SlotStatus::None,
            pending_journal: None,
            size_constraints: Some(SizeConstraints {
                min_bytes: 16 * GIB,
                max_bytes: 112 * GIB,
                total_card_bytes: 238 * GIB,
                fat_total_bytes: 206 * GIB,
                fat_used_bytes: 88 * GIB,
                other_partitions_bytes: 32 * GIB,
                relocate_estimate: RelocationEstimate::Proportional,
            }),
            unusable_reason: None,
        },
        stock_card_without_hekate("disk6"),
        CardOption {
            id: "disk7".to_owned(),
            device_path: "/dev/disk7".to_owned(),
            name: "Kingston Canvas Go! 128GB".to_owned(),
            capacity_bytes: 119 * GIB,
            scheme: "GPT + hybrid MBR".to_owned(),
            layout_summary: "119 GiB FAT32 (108 GiB used · 11 GiB free)".to_owned(),
            has_hekate: true,
            slot: SlotStatus::None,
            pending_journal: None,
            size_constraints: None,
            unusable_reason: Some("Only 11.0 GiB free on FAT32. At least 16 GiB is required.".to_owned()),
        },
    ]
}

fn stock_card_without_hekate(id: &str) -> CardOption {
    CardOption {
        id: id.to_owned(),
        device_path: format!("/dev/{id}"),
        name: "Lexar PLAY 512GB".to_owned(),
        capacity_bytes: 476 * GIB,
        scheme: "FAT32".to_owned(),
        layout_summary: "476 GiB FAT32 (142 GiB used · Nintendo folder only)".to_owned(),
        has_hekate: false,
        slot: SlotStatus::None,
        pending_journal: None,
        size_constraints: Some(SizeConstraints {
            min_bytes: 16 * GIB,
            max_bytes: 280 * GIB,
            total_card_bytes: 476 * GIB,
            fat_total_bytes: 476 * GIB,
            fat_used_bytes: 142 * GIB,
            other_partitions_bytes: 0,
            relocate_estimate: RelocationEstimate::Proportional,
        }),
        unusable_reason: None,
    }
}

pub fn align_down(value: u64, alignment: u64) -> u64 {
    if alignment == 0 {
        return value;
    }
    value - (value % alignment)
}

pub fn align_up(value: u64, alignment: u64) -> u64 {
    if alignment == 0 {
        return value;
    }
    let rem = value % alignment;
    if rem == 0 {
        value
    } else {
        value.saturating_add(alignment - rem)
    }
}

pub fn snap_nearest(value: u64, alignment: u64) -> u64 {
    if alignment == 0 {
        return value;
    }
    let rem = value % alignment;
    let down = value - rem;
    if rem.saturating_mul(2) >= alignment {
        down.saturating_add(alignment)
    } else {
        down
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= TIB {
        format!("{:.2} TiB", bytes as f64 / TIB as f64)
    } else if bytes >= GIB {
        format!("{:.1} GiB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_gib(bytes: u64) -> String {
    if bytes.is_multiple_of(GIB) {
        format!("{} GiB", bytes / GIB)
    } else if bytes.is_multiple_of(MIB) {
        format!("{:.2} GiB ({} MiB)", bytes as f64 / GIB as f64, bytes / MIB)
    } else {
        format!("{:.2} GiB", bytes as f64 / GIB as f64)
    }
}

pub fn format_duration(duration: Duration) -> String {
    let total_secs = duration.as_secs();
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}

pub fn interpolate_samples(points: &[(u64, u64)], target: u64) -> u64 {
    if points.is_empty() {
        return 0;
    }
    if target <= points[0].0 {
        return points[0].1;
    }
    let last = points[points.len() - 1];
    if target >= last.0 {
        return last.1;
    }
    for pair in points.windows(2) {
        let (x0, y0) = pair[0];
        let (x1, y1) = pair[1];
        if target >= x0 && target <= x1 {
            if x1 == x0 {
                return y1;
            }
            let num = (target - x0) as u128;
            let den = (x1 - x0) as u128;
            return if y1 >= y0 {
                y0 + (((y1 - y0) as u128 * num) / den) as u64
            } else {
                y0 - (((y0 - y1) as u128 * num) / den) as u64
            };
        }
    }
    last.1
}
