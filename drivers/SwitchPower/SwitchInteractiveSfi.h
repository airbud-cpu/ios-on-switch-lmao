// SPDX-License-Identifier: BSD-2-Clause-Patent
#ifndef SWITCH_INTERACTIVE_SFI_H
#define SWITCH_INTERACTIVE_SFI_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/*
 * Hysteretic pressure gate driving XNU SFI and non-focal I/O demotion during
 * active interactive windows (touch, frame miss, launch/foreground, or game mode).
 * Once active, holds through the interactive window and a quiet release delay so
 * throttling background work does not drop load below the entry threshold and flap.
 */
struct switch_interactive_sfi_tunables {
    uint32_t enter_busy_permille;
    uint32_t quiet_busy_permille;
    uint32_t enter_windows;
    uint64_t min_hold;
    uint64_t quiet_hold;
};

struct switch_interactive_sfi {
    struct switch_interactive_sfi_tunables tunables;
    uint32_t busy_streak;
    uint64_t hold_until;
    uint64_t quiet_until;
    bool quiet;
    bool active;
};

static inline void switch_interactive_sfi_init(struct switch_interactive_sfi *s,
                                               struct switch_interactive_sfi_tunables tunables)
{
    s->tunables = tunables;
    s->busy_streak = 0;
    s->hold_until = 0;
    s->quiet_until = 0;
    s->quiet = false;
    s->active = false;
}

static inline bool switch_interactive_sfi_step(struct switch_interactive_sfi *s, uint64_t now, bool boot,
                                               uint64_t boost_until, bool game_mode, uint32_t busy_all_permille)
{
    if (boot) {
        s->busy_streak = 0;
        s->hold_until = 0;
        s->quiet_until = 0;
        s->quiet = false;
        s->active = false;
        return false;
    }

    const bool boosted = boost_until > now;
    const bool interactive = boosted || game_mode;

    if (!s->active) {
        if (interactive && busy_all_permille >= s->tunables.enter_busy_permille) {
            if (s->busy_streak < s->tunables.enter_windows) {
                s->busy_streak++;
            }
            if (s->busy_streak >= s->tunables.enter_windows) {
                s->active = true;
                s->quiet = false;
                s->quiet_until = 0;
                uint64_t until = now + s->tunables.min_hold;
                if (boosted && boost_until > until) {
                    until = boost_until;
                }
                s->hold_until = until;
            }
        } else {
            s->busy_streak = 0;
        }
        return s->active;
    }

    if (boosted && boost_until > s->hold_until) {
        s->hold_until = boost_until;
    }

    if (!interactive) {
        if (now >= s->hold_until) {
            s->active = false;
            s->busy_streak = 0;
            s->hold_until = 0;
            s->quiet = false;
            s->quiet_until = 0;
        }
        return s->active;
    }

    if (busy_all_permille < s->tunables.quiet_busy_permille) {
        if (!s->quiet) {
            s->quiet = true;
            s->quiet_until = now + s->tunables.quiet_hold;
        } else if (now >= s->hold_until && now >= s->quiet_until) {
            s->active = false;
            s->busy_streak = 0;
            s->hold_until = 0;
            s->quiet = false;
            s->quiet_until = 0;
        }
    } else {
        s->quiet = false;
        s->quiet_until = 0;
        if (game_mode && now + s->tunables.min_hold > s->hold_until) {
            s->hold_until = now + s->tunables.min_hold;
        }
    }

    return s->active;
}

#ifdef __cplusplus
}
#endif

#endif /* SWITCH_INTERACTIVE_SFI_H */
