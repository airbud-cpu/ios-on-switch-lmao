// SPDX-License-Identifier: BSD-2-Clause-Patent
#include <gtest/gtest.h>

#include "drivers/SwitchPower/SwitchInteractiveSfi.h"

namespace {
constexpr uint64_t kMs = 1'000'000;

switch_interactive_sfi_tunables defaultTunables()
{
    return {
        .enter_busy_permille = 1600,
        .quiet_busy_permille = 800,
        .enter_windows = 2,
        .min_hold = 500 * kMs,
        .quiet_hold = 600 * kMs,
    };
}

TEST(SwitchInteractiveSfi, StaysOffDuringBootAndUncontestedLoad)
{
    switch_interactive_sfi s{};
    switch_interactive_sfi_init(&s, defaultTunables());

    for (uint64_t t = 0; t < 100 * kMs; t += 8 * kMs) {
        EXPECT_FALSE(switch_interactive_sfi_step(&s, t, true, t + 600 * kMs, true, 4000));
    }
    for (uint64_t t = 100 * kMs; t < 300 * kMs; t += 8 * kMs) {
        EXPECT_FALSE(switch_interactive_sfi_step(&s, t, false, t + 600 * kMs, false, 1200));
    }
    for (uint64_t t = 300 * kMs; t < 500 * kMs; t += 8 * kMs) {
        EXPECT_FALSE(switch_interactive_sfi_step(&s, t, false, 0, false, 4000));
    }
}

TEST(SwitchInteractiveSfi, EngagesAfterStreakAndHoldsWithoutFlapping)
{
    switch_interactive_sfi s{};
    switch_interactive_sfi_init(&s, defaultTunables());

    uint64_t now = 1000 * kMs;
    const uint64_t boost = now + 600 * kMs;
    EXPECT_FALSE(switch_interactive_sfi_step(&s, now, false, boost, false, 3200));
    now += 8 * kMs;
    EXPECT_TRUE(switch_interactive_sfi_step(&s, now, false, boost, false, 3200));

    // Once background work is SFI-throttled, total load drops below entry threshold; must hold without flapping.
    for (unsigned i = 0; i < 60; ++i) {
        now += 8 * kMs;
        EXPECT_TRUE(switch_interactive_sfi_step(&s, now, false, boost, false, 1100));
    }

    // Disengages cleanly once boost window expires.
    now = boost;
    EXPECT_FALSE(switch_interactive_sfi_step(&s, now, false, boost, false, 3800));
}

TEST(SwitchInteractiveSfi, GameModeEngagesWithoutTouchesAndReleasesWhenQuiet)
{
    switch_interactive_sfi s{};
    switch_interactive_sfi_init(&s, defaultTunables());

    uint64_t now = 0;
    EXPECT_FALSE(switch_interactive_sfi_step(&s, now, false, 0, true, 2400));
    now += 8 * kMs;
    EXPECT_TRUE(switch_interactive_sfi_step(&s, now, false, 0, true, 2400));

    // Stays active while busy >= quiet threshold, even without touches.
    for (unsigned i = 0; i < 100; ++i) {
        now += 8 * kMs;
        EXPECT_TRUE(switch_interactive_sfi_step(&s, now, false, 0, true, 1200));
    }

    // Drops below quiet threshold: holds through quiet_hold (600 ms), then disengages.
    const uint64_t quietStart = now + 8 * kMs;
    for (now = quietStart; now < quietStart + 592 * kMs; now += 8 * kMs) {
        EXPECT_TRUE(switch_interactive_sfi_step(&s, now, false, 0, true, 400));
    }
    now = quietStart + 600 * kMs;
    EXPECT_FALSE(switch_interactive_sfi_step(&s, now, false, 0, true, 400));
}

TEST(SwitchInteractiveSfi, SingleBusySpikeDoesNotEngage)
{
    switch_interactive_sfi s{};
    switch_interactive_sfi_init(&s, defaultTunables());

    uint64_t now = 500 * kMs;
    const uint64_t boost = now + 600 * kMs;
    EXPECT_FALSE(switch_interactive_sfi_step(&s, now, false, boost, false, 3000));
    now += 8 * kMs;
    EXPECT_FALSE(switch_interactive_sfi_step(&s, now, false, boost, false, 900));
    now += 8 * kMs;
    EXPECT_FALSE(switch_interactive_sfi_step(&s, now, false, boost, false, 3000));
}
}  // namespace
