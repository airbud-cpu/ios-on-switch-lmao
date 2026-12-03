// SPDX-License-Identifier: MIT
// ca_pass_log.h: Core Animation's per-pass log options, and the options of its compute paths, found by name in a
// QuartzCore's table, wherever that build put them, and switched together or not at all.
#include <cstring>
#include <utility>
#include <vector>
#include <gtest/gtest.h>
#include "drivers/TegraGM20BMetal/ca_pass_log.h"

namespace {
using namespace gm20b;

// A QuartzCore's debug option table and the calls made on it
struct Table {
    std::vector<const char *> names;
    std::vector<std::pair<unsigned, bool>> sets;
    unsigned asked = 0;
};

Table *gTable;

const char *nameOf(unsigned index)
{
    ++gTable->asked;
    return index < gTable->names.size() ? gTable->names[index] : nullptr;
}

void setOption(unsigned index, bool on)
{
    gTable->sets.emplace_back(index, on);
}

const CADebugOptions kCalls = {nameOf, setOption};

// 24B119's order around the two options (31 and 138 there), shortened
const std::vector<const char *> k24B119 = {
    "CA_COLOR_FLUSH",
    "CA_PRINT_SHADERS",
    "CA_PRINT_OFFSCREENS",
    "CA_PRINT_DETACHING",
    "CA_DISABLE_50HZ",
    "CA_PRINT_MEMORYLESS_OFFSCREENS",
    "CA_EXPORT_COMPATIBLE_CONTENTS",
};

struct CAPassLog : testing::Test {
    Table table;

    void SetUp() override
    {
        gTable = &table;
    }
};

TEST_F(CAPassLog, AnOptionIsFoundByItsNameAtWhateverIndexTheBuildGaveIt)
{
    table.names = k24B119;
    EXPECT_EQ(caDebugOption(kCalls, "CA_PRINT_OFFSCREENS"), 2u);
    EXPECT_EQ(caDebugOption(kCalls, "CA_PRINT_MEMORYLESS_OFFSCREENS"), 5u);
    table.names.insert(table.names.begin(), "CA_AN_OLDER_BUILD_HAS_ONE_MORE");
    EXPECT_EQ(caDebugOption(kCalls, "CA_PRINT_OFFSCREENS"), 3u);
    EXPECT_EQ(caDebugOption(kCalls, "CA_PRINT_OFFSCREENS_NOT"), kNoCADebugOption);
}

TEST_F(CAPassLog, OnSetsTheMemorylessOptionBeforeTheLogItWidensAndOffClearsThemInReverse)
{
    table.names = k24B119;
    ASSERT_TRUE(caPassLog(kCalls, true));
    EXPECT_EQ(table.sets, (std::vector<std::pair<unsigned, bool>>{{5, true}, {2, true}}));
    table.sets.clear();
    ASSERT_TRUE(caPassLog(kCalls, false));
    EXPECT_EQ(table.sets, (std::vector<std::pair<unsigned, bool>>{{2, false}, {5, false}}));
}

TEST_F(CAPassLog, ATableLackingEitherOptionSetsNothing)
{
    table.names = {"CA_COLOR_FLUSH", "CA_PRINT_OFFSCREENS"};
    EXPECT_FALSE(caPassLog(kCalls, true));
    table.names = {"CA_PRINT_MEMORYLESS_OFFSCREENS"};
    EXPECT_FALSE(caPassLog(kCalls, true));
    EXPECT_TRUE(table.sets.empty());
}

TEST_F(CAPassLog, TheComputePathsAreSwitchedByApplesOwnOptionsTogetherOrNotAtAll)
{
    table.names = {"CA_COLOR_FLUSH", "CA_DISABLE_COMPUTE_DOWNSAMPLE_BLUR", "CA_DISABLE_LUMA_COMPUTE",
                   "CA_DISABLE_COMPUTE_BLUR"};
    ASSERT_TRUE(caComputePaths(kCalls, false));
    EXPECT_EQ(table.sets, (std::vector<std::pair<unsigned, bool>>{{3, true}, {1, true}}));
    table.sets.clear();
    ASSERT_TRUE(caComputePaths(kCalls, true));
    EXPECT_EQ(table.sets, (std::vector<std::pair<unsigned, bool>>{{3, false}, {1, false}}));
    table.sets.clear();
    table.names = {"CA_DISABLE_COMPUTE_BLUR", "CA_DISABLE_BACKDROP_COMPUTE"};
    EXPECT_FALSE(caComputePaths(kCalls, false));
    EXPECT_TRUE(table.sets.empty());
}

TEST(CAPassLine, APassLineOpensWithItsRenderNumberAndItsKind)
{
    EXPECT_TRUE(caPassLine("[7][RENDER] s:framebuffer\n"));
    EXPECT_TRUE(caPassLine("[1204][COMPUTE COALESCED] (0xc27d17c00) blur s:[64 x 64 (0.02 MB)]"));
    EXPECT_FALSE(caPassLine("[7] displays changed"));
    EXPECT_FALSE(caPassLine("[RENDER] no number"));
    EXPECT_FALSE(caPassLine("[7][SOMETHING]"));
    EXPECT_FALSE(caPassLine("SwitchMetal: ca-pass 0 12 [7][RENDER] s:framebuffer"));
    for (const char *cut : {"", "[", "[7", "[7]", "[7][", "[7][REN"})
        EXPECT_FALSE(caPassLine(cut)) << cut;
}

const char *endless(unsigned)
{
    ++gTable->asked;
    return "CA_SOMETHING_ELSE";
}

TEST_F(CAPassLog, ATableThatNeverEndsIsReadNoFurtherThanTheLimit)
{
    const CADebugOptions calls = {endless, setOption};
    EXPECT_EQ(caDebugOption(calls, "CA_PRINT_OFFSCREENS"), kNoCADebugOption);
    EXPECT_EQ(table.asked, kCADebugOptionLimit);
}

}  // namespace
