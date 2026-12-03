// SwitchSdReadAhead.h: when a small read of the FAT partition becomes a fill, and when the buffer may answer one.
#include <gtest/gtest.h>

#include "../SwitchSdReadAhead.h"

namespace {
constexpr uint64_t kEnd = 1000000;
constexpr uint32_t kRead = 16;  // 8 KiB, what the FAT walk reads
}  // namespace

TEST(SdReadAhead, AThirdSequentialReadFillsTheBuffer)
{
    SwitchSdReadAhead ahead;
    EXPECT_EQ(ahead.note(5000, kRead, kEnd), 0u);
    EXPECT_EQ(ahead.note(5016, kRead, kEnd), 0u);
    EXPECT_EQ(ahead.note(5032, kRead, kEnd), kSwitchSdAheadSectors);
}

TEST(SdReadAhead, AReadElsewhereStartsTheRunAgain)
{
    SwitchSdReadAhead ahead;
    ahead.note(5000, kRead, kEnd);
    ahead.note(5016, kRead, kEnd);
    EXPECT_EQ(ahead.note(9000, kRead, kEnd), 0u);
    EXPECT_EQ(ahead.note(9016, kRead, kEnd), 0u);
    EXPECT_EQ(ahead.note(9032, kRead, kEnd), kSwitchSdAheadSectors);
}

TEST(SdReadAhead, ALargeReadIsNeverExtended)
{
    SwitchSdReadAhead ahead;
    const uint32_t large = kSwitchSdAheadMaxRead + 8;
    ahead.note(0, large, kEnd);
    ahead.note(large, large, kEnd);
    EXPECT_EQ(ahead.note(2 * large, large, kEnd), 0u);
    EXPECT_EQ(ahead.note(3 * large, kSwitchSdAheadMaxRead, kEnd), kSwitchSdAheadSectors);
}

TEST(SdReadAhead, AFillStopsAtThePartitionsEnd)
{
    SwitchSdReadAhead ahead;
    ahead.note(kEnd - 80, kRead, kEnd);
    ahead.note(kEnd - 64, kRead, kEnd);
    EXPECT_EQ(ahead.note(kEnd - 48, kRead, kEnd), 48u);
}

TEST(SdReadAhead, OneFillAtATime)
{
    SwitchSdReadAhead ahead;
    ahead.note(0, kRead, kEnd);
    ahead.note(16, kRead, kEnd);
    ASSERT_NE(ahead.note(32, kRead, kEnd), 0u);
    ahead.began(32, kSwitchSdAheadSectors, 7);
    EXPECT_FALSE(ahead.holds(32, kRead, 7));
    EXPECT_EQ(ahead.note(48, kRead, kEnd), 0u);
    ahead.ended(true, 7);
    EXPECT_TRUE(ahead.holds(48, kRead, 7));
}

TEST(SdReadAhead, TheBufferAnswersOnlyWhatLiesWhollyInsideIt)
{
    SwitchSdReadAhead ahead;
    ahead.began(1000, kSwitchSdAheadSectors, 0);
    ahead.ended(true, 0);
    EXPECT_TRUE(ahead.holds(1000, kRead, 0));
    EXPECT_TRUE(ahead.holds(1000 + kSwitchSdAheadSectors - kRead, kRead, 0));
    EXPECT_FALSE(ahead.holds(1000 + kSwitchSdAheadSectors - kRead + 1, kRead, 0));
    EXPECT_FALSE(ahead.holds(999, kRead, 0));
}

TEST(SdReadAhead, AnyWriteQueuedSinceTheFillWasEndsIt)
{
    SwitchSdReadAhead ahead;
    ahead.began(1000, kSwitchSdAheadSectors, 4);
    ahead.ended(true, 4);
    EXPECT_TRUE(ahead.holds(1000, kRead, 4));
    EXPECT_FALSE(ahead.holds(1000, kRead, 5));
}

// A write queued while the fill was on its way to the card comes after it: the fill's own data is what the card held
// when it was queued, and nothing later may be answered from it.
TEST(SdReadAhead, AWriteQueuedDuringTheFillLeavesNothingToAnswerFrom)
{
    SwitchSdReadAhead ahead;
    ahead.began(1000, kSwitchSdAheadSectors, 4);
    ahead.ended(true, 5);
    EXPECT_FALSE(ahead.holds(1000, kRead, 5));
    EXPECT_FALSE(ahead.holds(1000, kRead, 4));
}

TEST(SdReadAhead, AFailedFillAnswersNothing)
{
    SwitchSdReadAhead ahead;
    ahead.began(1000, kSwitchSdAheadSectors, 4);
    ahead.ended(false, 4);
    EXPECT_FALSE(ahead.holds(1000, kRead, 4));
}

// The FAT walk: after the two reads that set the run, every 32 reads cost one command.
TEST(SdReadAhead, AWalkCostsOneCommandInThirtyTwo)
{
    SwitchSdReadAhead ahead;
    unsigned commands = 0;
    const unsigned reads = 2 + 10 * (kSwitchSdAheadSectors / kRead);
    for (unsigned i = 0; i < reads; ++i) {
        const uint64_t at = 51228 + static_cast<uint64_t>(i) * kRead;
        if (ahead.holds(at, kRead, 0)) {
            ahead.note(at, kRead, kEnd);
            continue;
        }
        ++commands;
        if (const uint32_t fill = ahead.note(at, kRead, kEnd)) {
            ahead.began(at, fill, 0);
            ahead.ended(true, 0);
        }
    }
    EXPECT_EQ(commands, 2u + 10u);
}
