// SPDX-License-Identifier: BSD-2-Clause-Patent
#ifndef SWITCH_SFI_OVERLAY_H
#define SWITCH_SFI_OVERLAY_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Must match osfmk/mach/sfi_class.h (verified by static_assert in sfi.c). */
enum {
    SWITCH_SFI_CLASS_UNSPECIFIED = 0x00,
    SWITCH_SFI_CLASS_DARWIN_BG = 0x01,
    SWITCH_SFI_CLASS_APP_NAP = 0x02,
    SWITCH_SFI_CLASS_MANAGED_FOCAL = 0x03,
    SWITCH_SFI_CLASS_MANAGED_NONFOCAL = 0x04,
    SWITCH_SFI_CLASS_DEFAULT_FOCAL = 0x05,
    SWITCH_SFI_CLASS_DEFAULT_NONFOCAL = 0x06,
    SWITCH_SFI_CLASS_KERNEL = 0x07,
    SWITCH_SFI_CLASS_OPTED_OUT = 0x08,
    SWITCH_SFI_CLASS_UTILITY = 0x09,
    SWITCH_SFI_CLASS_LEGACY_FOCAL = 0x0A,
    SWITCH_SFI_CLASS_LEGACY_NONFOCAL = 0x0B,
    SWITCH_SFI_CLASS_USER_INITIATED_FOCAL = 0x0C,
    SWITCH_SFI_CLASS_USER_INITIATED_NONFOCAL = 0x0D,
    SWITCH_SFI_CLASS_USER_INTERACTIVE_FOCAL = 0x0E,
    SWITCH_SFI_CLASS_USER_INTERACTIVE_NONFOCAL = 0x0F,
    SWITCH_SFI_CLASS_MAINTENANCE = 0x10,
    SWITCH_SFI_CLASS_RUNAWAY_MITIGATION = 0x11,
};

/*
 * Every off-time stays under one 60 Hz refresh period: a UI thread that waits on a throttled thread through a
 * semaphore or condition variable, which promotes nobody, then loses one frame at most.
 */
#define SWITCH_SFI_REFRESH_USECS         16666ULL
#define SWITCH_SFI_WINDOW_USECS          26000ULL
#define SWITCH_SFI_OFFTIME_BG_USECS      16000ULL
#define SWITCH_SFI_OFFTIME_UTILITY_USECS 13000ULL
#define SWITCH_SFI_OFFTIME_MANAGED_USECS 10000ULL

/*
 * Only throttle background, utility, and SFI-managed non-focal classes, matching
 * XNU's own CLPC policy. Non-focal default/user-initiated/user-interactive classes
 * host SpringBoard helpers (WidgetRenderer, iconservicesagent, chronod, widget
 * extensions) and must never be force-idled during UI interaction.
 */
static inline uint64_t switch_sfi_interactive_offtime(uint32_t class_id)
{
    switch (class_id) {
    case SWITCH_SFI_CLASS_MAINTENANCE:
    case SWITCH_SFI_CLASS_DARWIN_BG:
    case SWITCH_SFI_CLASS_APP_NAP:
    case SWITCH_SFI_CLASS_RUNAWAY_MITIGATION:
        return SWITCH_SFI_OFFTIME_BG_USECS;
    case SWITCH_SFI_CLASS_UTILITY:
        return SWITCH_SFI_OFFTIME_UTILITY_USECS;
    case SWITCH_SFI_CLASS_MANAGED_NONFOCAL:
        return SWITCH_SFI_OFFTIME_MANAGED_USECS;
    default:
        return 0;
    }
}

/*
 * Composes external (sfi_ctl / thermalmonitord) SFI settings with the interactive
 * isolation overlay. External class offtimes only apply once ext_window_usecs > 0,
 * matching stock SFI where a missing window leaves SFI disabled. When both are active,
 * interactive offtimes scale proportionally into ext_window_usecs and stay strictly
 * below it so threads always make forward progress.
 */
static inline void switch_sfi_compose(const uint64_t *ext_offtime, uint32_t max_class, uint64_t ext_window_usecs,
                                      bool interactive_active, uint64_t min_window_usecs, uint64_t *eff_window_usecs,
                                      uint64_t *eff_offtime)
{
    const uint64_t window =
        ext_window_usecs != 0 ? ext_window_usecs : (interactive_active ? SWITCH_SFI_WINDOW_USECS : 0);
    *eff_window_usecs = window;

    for (uint32_t i = 0; i < max_class; i++) {
        if (!interactive_active) {
            eff_offtime[i] = ext_offtime[i];
            continue;
        }
        uint64_t eff = ext_window_usecs != 0 ? ext_offtime[i] : 0;
        const uint64_t base = switch_sfi_interactive_offtime(i);
        if (base != 0 && window > min_window_usecs) {
            uint64_t scaled = (base * window) / SWITCH_SFI_WINDOW_USECS;
            if (scaled < min_window_usecs) {
                scaled = min_window_usecs;
            }
            if (scaled > window - min_window_usecs) {
                scaled = window - min_window_usecs;
            }
            if (scaled > eff) {
                eff = scaled;
            }
        }
        eff_offtime[i] = eff;
    }
}

#ifdef __cplusplus
}
#endif

#endif /* SWITCH_SFI_OVERLAY_H */
