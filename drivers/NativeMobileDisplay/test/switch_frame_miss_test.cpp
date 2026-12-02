// SPDX-License-Identifier: BSD-2-Clause-Patent
#include <gtest/gtest.h>

#include <cstdint>
#include <vector>

#include "../SwitchFrameMiss.h"

namespace {

constexpr uint64_t kPeriodUs = 16667;
constexpr uint64_t kGapUs = 250000;

unsigned countHints(const std::vector<uint64_t> &frameCounts)
{
    SwitchFrameMiss miss;
    uint64_t t = 1000000;
    unsigned hints = 0;
    EXPECT_FALSE(miss.present(t, kPeriodUs, kGapUs));
    for (uint64_t n : frameCounts) {
        t += n * kPeriodUs;
        if (miss.present(t, kPeriodUs, kGapUs))
            ++hints;
    }
    return hints;
}

TEST(SwitchFrameMiss, Steady60HzNeverFires)
{
    EXPECT_EQ(countHints(std::vector<uint64_t>(120, 1)), 0u);
}

TEST(SwitchFrameMiss, SingleDropFiresOnce)
{
    EXPECT_EQ(countHints({1, 1, 2, 1, 1, 1}), 1u);
    EXPECT_EQ(countHints({1, 1, 3, 1, 1, 1}), 1u);
}

TEST(SwitchFrameMiss, Steady30HzVideoNeverFires)
{
    EXPECT_EQ(countHints(std::vector<uint64_t>(120, 2)), 0u);
}

TEST(SwitchFrameMiss, TransitionFrom60HzToSteady30HzFiresOnceOnly)
{
    std::vector<uint64_t> seq(10, 1);
    seq.insert(seq.end(), 120, 2);
    EXPECT_EQ(countHints(seq), 1u);
}

TEST(SwitchFrameMiss, Steady24HzPulldownNeverFires)
{
    std::vector<uint64_t> seq;
    for (int i = 0; i < 60; ++i) {
        seq.push_back(3);
        seq.push_back(2);
    }
    EXPECT_EQ(countHints(seq), 0u);
}

TEST(SwitchFrameMiss, TransitionFrom60HzToSteady24HzPulldownFiresOnceOnly)
{
    std::vector<uint64_t> seq(10, 1);
    for (int i = 0; i < 60; ++i) {
        seq.push_back(3);
        seq.push_back(2);
    }
    EXPECT_EQ(countHints(seq), 1u);
}

TEST(SwitchFrameMiss, SustainedIrregularHitchingRearmsContinuously)
{
    // Irregular 33-66 ms frames (like fast Settings scroll) over ~2.5 s should re-arm every >= 400 ms.
    std::vector<uint64_t> seq = {1, 1};
    const uint64_t pattern[] = {3, 2, 3, 3, 2, 2, 3};
    for (int i = 0; i < 9; ++i)
        seq.insert(seq.end(), std::begin(pattern), std::end(pattern));
    const unsigned hints = countHints(seq);
    EXPECT_GE(hints, 5u);
    EXPECT_LE(hints, 8u);
}

TEST(SwitchFrameMiss, SevereColdStallFiresAndRearmsUntilIdle)
{
    SwitchFrameMiss miss;
    uint64_t t = 1000000;
    EXPECT_FALSE(miss.present(t, kPeriodUs, kGapUs));
    t += 4 * kPeriodUs;
    EXPECT_TRUE(miss.present(t, kPeriodUs, kGapUs));
    t += kGapUs + kPeriodUs;
    EXPECT_FALSE(miss.present(t, kPeriodUs, kGapUs));
    t += 2 * kPeriodUs;
    EXPECT_FALSE(miss.present(t, kPeriodUs, kGapUs));
}

}  // namespace
