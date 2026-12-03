// SPDX-License-Identifier: MIT
// made_ahead.h: a product published after a release began is drained by its producer; one published before every
// release since is left to the releases; and, from two threads at once, no product outlives both the release's drain and
// the producer's check.
#include "../made_ahead.h"

#include <gtest/gtest.h>
#include <atomic>
#include <thread>

namespace {

TEST(ReleaseEpoch, AProductAskedForBeforeAReleaseIsDrainedByItsProducer)
{
    gm20b::ReleaseEpoch epoch;
    const gm20b::ReleaseEpoch::Stamp asked = epoch.asked();
    epoch.releasing();
    int published = 0, drained = 0;
    epoch.handOver(
        asked,
        [&] {
            published++;
        },
        [&] {
            drained++;
        });
    EXPECT_EQ(published, 1);
    EXPECT_EQ(drained, 1);
}

TEST(ReleaseEpoch, AProductAskedForAfterTheLastReleaseIsLeftInThePool)
{
    gm20b::ReleaseEpoch epoch;
    epoch.releasing();
    const gm20b::ReleaseEpoch::Stamp asked = epoch.asked();
    int drained = 0;
    epoch.handOver(
        asked, [] {},
        [&] {
            drained++;
        });
    EXPECT_EQ(drained, 0);
    EXPECT_FALSE(epoch.outlived(asked));
}

// A pool of one slot, a release that drains it and a producer that publishes into it, racing: afterwards the slot is
// empty in every round
TEST(ReleaseEpoch, NoProductOutlivesBothTheDrainAndTheCheck)
{
    for (int round = 0; round < 20000; round++) {
        gm20b::ReleaseEpoch epoch;
        std::atomic<int> slot{0};
        const gm20b::ReleaseEpoch::Stamp asked = epoch.asked();
        std::atomic<bool> go{false};
        std::thread release([&] {
            while (!go.load(std::memory_order_acquire)) {
            }
            epoch.releasing();
            slot.store(0, std::memory_order_relaxed);
        });
        go.store(true, std::memory_order_release);
        epoch.handOver(
            asked,
            [&] {
                slot.store(1, std::memory_order_relaxed);
            },
            [&] {
                slot.store(0, std::memory_order_relaxed);
            });
        release.join();
        ASSERT_EQ(slot.load(), 0) << "round " << round;
    }
}

}  // namespace
