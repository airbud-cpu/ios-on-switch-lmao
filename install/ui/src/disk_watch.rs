// SPDX-License-Identifier: GPL-3.0-or-later
use std::env;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use switch_disk::{Bus, Disk};

use crate::mock::{
    ALIGN_BYTES, CardOption, GIB, RelocationEstimate, SizeConstraints, SlotStatus, align_down, format_bytes,
};

const MIN_IOS_BYTES: u64 = 16 * GIB;
const APP_DATA_DIR_NAME: &str = "switch-ios";

pub fn default_cache_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join(APP_DATA_DIR_NAME)
                .join("cache");
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join(APP_DATA_DIR_NAME).join("cache");
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = env::var_os("XDG_CACHE_HOME")
            && !xdg.is_empty()
        {
            return PathBuf::from(xdg).join(APP_DATA_DIR_NAME);
        }
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home).join(".cache").join(APP_DATA_DIR_NAME);
        }
    }
    env::temp_dir().join(APP_DATA_DIR_NAME).join("cache")
}

#[cfg(not(feature = "mock"))]
pub fn probe_host_space(cache_dir: &std::path::Path) -> Option<u64> {
    switch_disk::available_space(cache_dir).ok()
}

#[derive(Default)]
struct WakeState {
    pending: bool,
    waker: Option<Waker>,
}

#[derive(Clone, Default)]
pub struct WakeSignal(Arc<Mutex<WakeState>>);

impl WakeSignal {
    pub fn notify(&self) {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        state.pending = true;
        if let Some(waker) = state.waker.take() {
            waker.wake();
        }
    }

    pub fn wait(&self) -> WakeWaiter {
        WakeWaiter(self.0.clone())
    }
}

pub struct WakeWaiter(Arc<Mutex<WakeState>>);

impl Future for WakeWaiter {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if state.pending {
            state.pending = false;
            Poll::Ready(())
        } else {
            state.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

pub fn probe_live_cards() -> Vec<CardOption> {
    let Ok(disks) = switch_disk::list() else {
        return Vec::new();
    };
    disks
        .into_iter()
        .filter(|d| d.pickable() && d.bus != Bus::Virtual)
        .map(disk_to_card)
        .collect()
}

pub fn disk_confirm_token(path: &std::path::Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\.\").or_else(|| raw.strip_prefix(r"\\?\")) {
        return rest.to_owned();
    }
    path.file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| raw.into_owned())
}

fn disk_to_card(disk: Disk) -> CardOption {
    let device_path = disk.path.to_string_lossy().into_owned();
    let id = disk_confirm_token(&disk.path);

    let name = if disk.model.trim().is_empty() {
        format!("{} storage", bus_label(&disk.bus))
    } else {
        disk.model.trim().to_owned()
    };

    let has_hekate = disk.mounted().any(|vol| {
        vol.mount_point.join("bootloader/hekate_ipl.ini").is_file()
            && vol.mount_point.join("bootloader/payloads").is_dir()
    });

    let slot = disk
        .partitions
        .iter()
        .find(|part| {
            let lower = part.name.to_ascii_lowercase();
            lower == "ios" || lower == "ios-setup" || lower.contains("switchroot")
        })
        .map_or(SlotStatus::None, |part| SlotStatus::ExistingIos {
            size_bytes: part.size,
            partition_index: part.number,
        });

    let scheme = format!("{} · {}", bus_label(&disk.bus), partition_summary(&disk));
    let layout_summary = match disk.mounted().next() {
        Some(vol) => format!("{} at {}", vol.file_system, vol.mount_point.display()),
        None => format!("{} unmounted", format_bytes(disk.size)),
    };

    let size_constraints = (disk.size >= 32 * GIB).then(|| {
        let reserved = (disk.size / 10).max(8 * GIB);
        let max_bytes = align_down(disk.size.saturating_sub(reserved), ALIGN_BYTES).max(MIN_IOS_BYTES);
        SizeConstraints {
            min_bytes: MIN_IOS_BYTES,
            max_bytes,
            total_card_bytes: disk.size,
            fat_total_bytes: disk.size.saturating_sub(reserved / 2),
            fat_used_bytes: reserved / 2,
            other_partitions_bytes: reserved / 2,
            relocate_estimate: RelocationEstimate::Proportional,
        }
    });

    CardOption {
        id,
        device_path,
        name,
        capacity_bytes: disk.size,
        scheme,
        layout_summary,
        has_hekate,
        slot,
        pending_journal: None,
        size_constraints,
        unusable_reason: None,
    }
}

fn bus_label(bus: &Bus) -> &'static str {
    match bus {
        Bus::Sd => "SD",
        Bus::Usb => "USB",
        Bus::Sata => "SATA",
        Bus::Nvme => "NVMe",
        Bus::Scsi => "SCSI",
        Bus::Virtual => "Virtual",
        Bus::Other(_) => "Removable",
    }
}

fn partition_summary(disk: &Disk) -> String {
    match disk.partitions.len() {
        0 => "No partitions".to_owned(),
        1 => "1 partition".to_owned(),
        n => format!("{n} partitions"),
    }
}
