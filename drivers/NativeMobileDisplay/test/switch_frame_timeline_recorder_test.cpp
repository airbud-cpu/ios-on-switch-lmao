// SPDX-License-Identifier: BSD-2-Clause-Patent
// A --//kernel:recorder kernel without --//bazel:stats_frame: the frame timeline's tracepoints and the recorder's pacing
// triggers run, and none of the SwitchFrame lines or stats windows do.
#include <gtest/gtest.h>

#include <string>

#include "../../TegraDisplayFlip/SwitchFrameTimeline.h"
#include "bazel/testing/source_text.h"

static_assert(SWITCH_FRAME_TIMELINE == 1, "the recorder alone turns the timeline's tracepoints on");
static_assert(SWITCH_FRAME_LINES == 0, "the recorder alone logs no SwitchFrame line");

using switch_ios::test::Block;
using switch_ios::test::SourceText;

TEST(SwitchFrameTimelineRecorder, TheDisplaysLinesAndCountersFollowStatsFrameNotTheTimeline)
{
    const std::string display = SourceText("../NativeLegacyDisplay.cpp");
    EXPECT_NE(display.find("static constexpr bool stats = SWITCH_FRAME_LINES;"), std::string::npos);
    EXPECT_NE(display.find("static constexpr bool frameHists = SWITCH_FRAME_LINES;"), std::string::npos);
    EXPECT_NE(display.find("if (SWITCH_FRAME_LINES && judged.slow)\n                noteSlowFrame("),
              std::string::npos);
}

TEST(SwitchFrameTimelineRecorder, EveryPresentFeedsThePacingTriggers)
{
    const std::string display = SourceText("../NativeLegacyDisplay.cpp");
    const auto pacing = Block(display, "void noteRecorderPacing(uint64_t stamp)");
    EXPECT_TRUE(
        pacing.has("recorderPacing.present(Span::ticksToUs(stamp), period, idleSincePresent, touchMotion(stamp))"));
    EXPECT_TRUE(pacing.has("switch_recorder_late_frame(pacing.value)"));
    EXPECT_TRUE(pacing.has("switch_recorder_slow_pacing(pacing.value)"));
    size_t presents = 0;
    for (size_t at = display.find("noteMissedFrame(stamp);\n        noteRecorderPacing(stamp);");
         at != std::string::npos;
         at = display.find("noteMissedFrame(stamp);\n        noteRecorderPacing(stamp);", at + 1))
        ++presents;
    EXPECT_EQ(presents, 3u) << "every notePresent feeds both";
}
