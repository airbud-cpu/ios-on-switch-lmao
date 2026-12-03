// SwitchSdReadAhead.h: when a small read of the FAT partition becomes a fill, and when the buffer may answer one.
#include <gtest/gtest.h>

#include "../SwitchSdReadAhead.h"

namespace {
constexpr uint64_t kEnd = 1000000;
constexpr uint32_t kRead = 16;  // 8 KiB, what the FAT walk reads

// `count` reads of `sectors` each, one after the other from `at`; what the last one's note() returned.
uint32_t runOf(SwitchSdReadAhead &ahead, uint64_t at, unsigned count, uint32_t sectors = kRead)
{
    uint32_t fill = 0;
    for (unsigned i = 0; i < count; ++i)
        fill = ahead.note(at + static_cast<uint64_t>(i) * sectors, sectors, kEnd);
    return fill;
}
}  // namespace

TEST(SdReadAhead, ARunOfSequentialReadsFillsTheBuffer)
{
    SwitchSdReadAhead ahead;
    EXPECT_EQ(runOf(ahead, 5000, kSwitchSdAheadRun), 0u);
    EXPECT_EQ(ahead.note(5000 + kSwitchSdAheadRun * kRead, kRead, kEnd), kSwitchSdAheadSectors);
}

TEST(SdReadAhead, AReadElsewhereStartsTheRunAgain)
{
    SwitchSdReadAhead ahead;
    runOf(ahead, 5000, kSwitchSdAheadRun);
    EXPECT_EQ(runOf(ahead, 9000, kSwitchSdAheadRun), 0u);
    EXPECT_EQ(ahead.note(9000 + kSwitchSdAheadRun * kRead, kRead, kEnd), kSwitchSdAheadSectors);
}

// Capture 34's directory records: one sector, the next four, then a jump. The queue already merges the four; a fill
// there reads 256 KiB to answer 1 KiB.
TEST(SdReadAhead, DirectoryRecordsNeverFill)
{
    SwitchSdReadAhead ahead;
    for (uint64_t record = 6547072; record < 6547072 + 40 * 640; record += 640)
        EXPECT_EQ(runOf(ahead, record, 5, 1), 0u);
}

TEST(SdReadAhead, ALargeReadIsNeverExtended)
{
    SwitchSdReadAhead ahead;
    const uint32_t large = kSwitchSdAheadMaxRead + 8;
    EXPECT_EQ(runOf(ahead, 0, kSwitchSdAheadRun + 4, large), 0u);
    EXPECT_EQ(ahead.note((kSwitchSdAheadRun + 4) * large, kSwitchSdAheadMaxRead, kEnd), kSwitchSdAheadSectors);
}

TEST(SdReadAhead, AFillStopsAtThePartitionsEnd)
{
    SwitchSdReadAhead ahead;
    const uint64_t last = kEnd - 3 * kRead;
    runOf(ahead, last - kSwitchSdAheadRun * kRead, kSwitchSdAheadRun);
    EXPECT_EQ(ahead.note(last, kRead, kEnd), 3 * kRead);
}

TEST(SdReadAhead, OneFillAtATime)
{
    SwitchSdReadAhead ahead;
    runOf(ahead, 0, kSwitchSdAheadRun);
    const uint64_t at = kSwitchSdAheadRun * kRead;
    ASSERT_NE(ahead.note(at, kRead, kEnd), 0u);
    ahead.began(at, kSwitchSdAheadSectors, 7);
    EXPECT_FALSE(ahead.holds(at, kRead, 7));
    EXPECT_EQ(ahead.note(at + kRead, kRead, kEnd), 0u);
    ahead.ended(true, 7);
    EXPECT_TRUE(ahead.holds(at + kRead, kRead, 7));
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

// The FAT walk: after the reads that set the run, every 32 reads cost one command.
TEST(SdReadAhead, AWalkCostsOneCommandInThirtyTwo)
{
    SwitchSdReadAhead ahead;
    unsigned commands = 0;
    const unsigned reads = kSwitchSdAheadRun + 10 * (kSwitchSdAheadSectors / kRead);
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
    EXPECT_EQ(commands, kSwitchSdAheadRun + 10u);
}
