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
}
