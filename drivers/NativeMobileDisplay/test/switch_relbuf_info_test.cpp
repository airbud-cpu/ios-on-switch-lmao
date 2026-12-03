// SPDX-License-Identifier: BSD-2-Clause-Patent
#include <gtest/gtest.h>

#include <cstdint>
#include <string>

#include "../SwitchRelbufInfo.h"
#include "bazel/testing/source_text.h"

using switch_ios::test::Block;
using switch_ios::test::CodeText;
using switch_ios::test::SourceText;

namespace {

constexpr uint64_t kLeadUs = 650;
constexpr uint64_t kPeriodUs = 16667;
constexpr uint64_t kFrameEnd = 1000000;
// QuartzCore's display timer fires 500 us before T when relbuf is supported; the render thread is on a core 442 us
// before T at the median of the 2 Dec captures.
constexpr uint64_t kRenderWakeBeforeT = 442;

// QuartzCore 24B119 IOMFBDisplay::wait_for_relbuf_info(T) (0x1842ddecc): no block once T has passed or once the newest
// notification's time1 plus 750 us is past T; otherwise one timed wait until T. In microseconds.
uint64_t coreAnimationBlockUs(uint64_t vsyncTime, uint64_t now, uint64_t time1)
{
    if (vsyncTime <= now)
        return 0;
    if (time1 + switch_relbuf_info::kFreshUs > vsyncTime)
        return 0;
    return vsyncTime - now;
}

TEST(SwitchRelbufInfo, ALatchAtTheFrameEndLetsTheNextFrameStartWithoutBlocking)
{
    const uint64_t released = switch_relbuf_info::releasedAt(kFrameEnd, kLeadUs);
    for (uint64_t t = kFrameEnd + 500; t <= kFrameEnd + 1300; t += 10)
        EXPECT_EQ(coreAnimationBlockUs(t, t - kRenderWakeBeforeT, released), 0u) << "T = frame end + " << t - kFrameEnd;
}

TEST(SwitchRelbufInfo, TheFrameEndAloneIsNotFreshOnceTPassesItBy750Us)
{
    const uint64_t t = kFrameEnd + 760;
    EXPECT_EQ(coreAnimationBlockUs(t, t - kRenderWakeBeforeT, kFrameEnd), kRenderWakeBeforeT);
    EXPECT_EQ(coreAnimationBlockUs(t, t - kRenderWakeBeforeT, switch_relbuf_info::releasedAt(kFrameEnd, kLeadUs)), 0u);
}

TEST(SwitchRelbufInfo, ALatchFromTheFrameBeforeNeverPassesForTheNextVsync)
{
    const uint64_t released = switch_relbuf_info::releasedAt(kFrameEnd - kPeriodUs, kLeadUs);
    for (uint64_t t = kFrameEnd + 500; t <= kFrameEnd + 1300; t += 10)
        EXPECT_EQ(coreAnimationBlockUs(t, t - kRenderWakeBeforeT, released), kRenderWakeBeforeT);
}

TEST(SwitchRelbufInfoSource, TheFamilyOwnsTypeSevenAndEachLatchFeedsItsSender)
{
    const std::string display = SourceText("../NativeLegacyDisplay.cpp");
    const CodeText code(display);
    for (const char *intercept : {"registerNotificationPort", "kRegisterPort64Slot", "kRegisterPort32Slot",
                                  "kClientCloseSlot", "isNotificationCall", "sendAsyncResult64WithOptions",
                                  "relbufClients", "hookPrimaryClient"})
        EXPECT_FALSE(code.has(intercept)) << intercept;
    EXPECT_TRUE(code.has("setProperty(\"SupportRelbufInfoCb\", 1ULL, 32);"));

    const CodeText retire =
        Block(display, "bool retireSwap(const OriginalLegacySwapRequest *request, bool force, uint64_t shownAt = 0)");
    EXPECT_TRUE(retire.before("IOMobileFramebufferLegacy::completeCurrentSwap();", "notifyRelbufInfo(retiredId,"));
    EXPECT_TRUE(retire.has("if (retiredId && shownAt)"));
    EXPECT_TRUE(retire.has("notifyRelbufInfo(retiredId, shownAt);"));

    const CodeText notify = Block(display, "void notifyRelbufInfo(uint32_t swap, uint64_t shownAt)");
    EXPECT_TRUE(notify.has("switch_relbuf_info::releasedAt(shownAt, presentationLeadTicks())"));
    EXPECT_TRUE(notify.has("native_legacy_relbuf_notify(this, swap, released, released)"));
    EXPECT_TRUE(notify.has("KDBG(SWITCH_KDBG_CODE(SWITCH_KDBG_RELBUF), swap, released,"));
    EXPECT_FALSE(notify.has("IOLock"));

    const CodeText newClient =
        Block(display, "IOReturn newUserClient(task_t task, void *security, UInt32 type, IOUserClient **client) override");
    EXPECT_TRUE(newClient.before("#if !SWITCH_IPSW_KIND_24B119", "answerPowerRequests(*client);"));

    const CodeText retireThrough =
        Block(SourceText("../SwitchRetireDisplay.h"), "void retireThrough(uint64_t seq, uint64_t shownAt)");
    EXPECT_TRUE(retireThrough.has("retireSwap(head, true, retireAt)"));
    const CodeText retireLatched = Block(SourceText("../SwitchCompletionFlipDisplay.h"),
                                         "void retireLatchedThrough(uint64_t seq, uint64_t shownAt = 0)");
    EXPECT_TRUE(retireLatched.has("retireSwap(head, true, shownAt)"));
}

}  // namespace
