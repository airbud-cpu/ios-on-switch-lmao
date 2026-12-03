// SPDX-License-Identifier: BSD-2-Clause-Patent
#include <gtest/gtest.h>

#include <cstdint>
#include <vector>

#include "../SwitchRecorderPacing.h"

namespace {

constexpr uint64_t kPeriodUs = 16667;
constexpr uint64_t kGapUs = 250000;

struct Presents {
    SwitchRecorderPacing pacing;
    uint64_t t = 1000000;
    std::vector<SwitchRecorderPacing::Verdict> fired;

    void frames(uint64_t periods, unsigned n, bool idle = false)
    {
        for (unsigned i = 0; i < n; ++i) {
            t += periods * kPeriodUs;
            const auto v = pacing.present(t, kPeriodUs, kGapUs, idle);
            if (v.kind != SwitchRecorderPacing::kNone)
                fired.push_back(v);
        }
    }

    unsigned count(SwitchRecorderPacing::Kind kind) const
    {
        unsigned n = 0;
        for (const auto &v : fired)
            n += v.kind == kind;
        return n;
    }
};

TEST(SwitchRecorderPacing, Steady60HzNeverFires)
{
    Presents r;
    r.frames(1, 600);
    EXPECT_TRUE(r.fired.empty());
}

TEST(SwitchRecorderPacing, ASteady30HzSceneCapturesItselfOnce)
{
    Presents r;
    r.frames(2, 30 * 20);
    ASSERT_EQ(r.count(SwitchRecorderPacing::kSlow), 1u);
    EXPECT_EQ(r.count(SwitchRecorderPacing::kLate), 0u);
    const uint64_t value = r.fired[0].value;
    EXPECT_GE(value >> 32, SwitchRecorderPacing::kMinPresents);
    EXPECT_EQ(value >> 32, value & 0xffffffffu);
}

TEST(SwitchRecorderPacing, ASecondPacedWellArmsItAgain)
{
    Presents r;
    r.frames(2, 90);
    r.frames(1, 120);
    r.frames(2, 90);
    EXPECT_EQ(r.count(SwitchRecorderPacing::kSlow), 2u);
}

TEST(SwitchRecorderPacing, AStillScreenBetweenSlowStretchesDoesNotArmIt)
{
    Presents r;
    r.frames(2, 90);
    r.t += 2 * kGapUs;
    r.frames(2, 90);
    EXPECT_EQ(r.count(SwitchRecorderPacing::kSlow), 1u);
}

TEST(SwitchRecorderPacing, OccasionalDropsAreNotASlowScene)
{
    Presents r;
    for (unsigned i = 0; i < 40; ++i) {
        r.frames(1, 5);
        r.frames(2, 1);
    }
    EXPECT_EQ(r.count(SwitchRecorderPacing::kSlow), 0u);
}

TEST(SwitchRecorderPacing, TooFewPresentsAreAStillScreenNotASlowOne)
{
    Presents r;
    r.frames(10, 30);
    EXPECT_EQ(r.count(SwitchRecorderPacing::kSlow), 0u);
}

TEST(SwitchRecorderPacing, ASixPeriodMissIsLateButAStillScreenIsNot)
{
    Presents r;
    r.frames(1, 10);
    r.frames(6, 1);
    ASSERT_EQ(r.count(SwitchRecorderPacing::kLate), 1u);
    EXPECT_EQ(r.fired[0].value, 6 * kPeriodUs);
    r.frames(1, 10);
    r.t += kGapUs;
    r.frames(1, 1);
    r.frames(7, 1, true);
    EXPECT_EQ(r.count(SwitchRecorderPacing::kLate), 1u);
}

}  // namespace
