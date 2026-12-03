// SPDX-License-Identifier: BSD-2-Clause-Patent
#include <gmock/gmock.h>
#include <gtest/gtest.h>

#include <cstdint>
#include <string>

#include "bazel/testing/source_text.h"
#include "switch/sfi_overlay.h"

namespace {
using switch_ios::test::Body;
using switch_ios::test::SourceText;
using testing::HasSubstr;

constexpr uint32_t kMaxClass = SWITCH_SFI_CLASS_RUNAWAY_MITIGATION + 1;
constexpr uint64_t kMinWindow = 500;

TEST(SwitchSfiOverlay, FocalKernelOptedOutAndUiHelperClassesAreNeverThrottled)
{
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_UNSPECIFIED), 0u);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_KERNEL), 0u);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_OPTED_OUT), 0u);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_MANAGED_FOCAL), 0u);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_DEFAULT_FOCAL), 0u);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_LEGACY_FOCAL), 0u);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_USER_INITIATED_FOCAL), 0u);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_USER_INTERACTIVE_FOCAL), 0u);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_DEFAULT_NONFOCAL), 0u);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_LEGACY_NONFOCAL), 0u);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_USER_INITIATED_NONFOCAL), 0u);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_USER_INTERACTIVE_NONFOCAL), 0u);

    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_MAINTENANCE), SWITCH_SFI_OFFTIME_BG_USECS);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_DARWIN_BG), SWITCH_SFI_OFFTIME_BG_USECS);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_APP_NAP), SWITCH_SFI_OFFTIME_BG_USECS);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_RUNAWAY_MITIGATION), SWITCH_SFI_OFFTIME_BG_USECS);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_UTILITY), SWITCH_SFI_OFFTIME_UTILITY_USECS);
    EXPECT_EQ(switch_sfi_interactive_offtime(SWITCH_SFI_CLASS_MANAGED_NONFOCAL), SWITCH_SFI_OFFTIME_MANAGED_USECS);
}

TEST(SwitchSfiOverlay, NoClassIsOffForAWholeRefreshPeriodAndEachKeepsAThirdOfTheWindow)
{
    for (uint32_t i = 0; i < kMaxClass; ++i) {
        const uint64_t off = switch_sfi_interactive_offtime(i);
        EXPECT_LT(off, SWITCH_SFI_REFRESH_USECS) << "class " << i;
        EXPECT_GE((SWITCH_SFI_WINDOW_USECS - off) * 3, SWITCH_SFI_WINDOW_USECS) << "class " << i;
    }
}

TEST(SwitchSfiOverlay, ComposePassthroughWhenInteractiveOff)
{
    uint64_t ext[kMaxClass] = {};
    uint64_t eff[kMaxClass] = {};
    uint64_t effWindow = 0;

    ext[SWITCH_SFI_CLASS_DARWIN_BG] = 12000;
    ext[SWITCH_SFI_CLASS_USER_INTERACTIVE_FOCAL] = 4000;
    switch_sfi_compose(ext, kMaxClass, 30000, false, kMinWindow, &effWindow, eff);

    EXPECT_EQ(effWindow, 30000u);
    EXPECT_EQ(eff[SWITCH_SFI_CLASS_DARWIN_BG], 12000u);
    EXPECT_EQ(eff[SWITCH_SFI_CLASS_USER_INTERACTIVE_FOCAL], 4000u);
    EXPECT_EQ(eff[SWITCH_SFI_CLASS_MANAGED_NONFOCAL], 0u);
}

TEST(SwitchSfiOverlay, PreWindowExternalOfftimeDoesNotLeakIntoInteractiveMode)
{
    uint64_t ext[kMaxClass] = {};
    uint64_t eff[kMaxClass] = {};
    uint64_t effWindow = 0;

    ext[SWITCH_SFI_CLASS_USER_INTERACTIVE_FOCAL] = 8000;
    switch_sfi_compose(ext, kMaxClass, 0, true, kMinWindow, &effWindow, eff);

    EXPECT_EQ(effWindow, SWITCH_SFI_WINDOW_USECS);
    EXPECT_EQ(eff[SWITCH_SFI_CLASS_USER_INTERACTIVE_FOCAL], 0u);
    EXPECT_EQ(eff[SWITCH_SFI_CLASS_USER_INITIATED_NONFOCAL], 0u);
    EXPECT_EQ(eff[SWITCH_SFI_CLASS_MANAGED_NONFOCAL], SWITCH_SFI_OFFTIME_MANAGED_USECS);
    EXPECT_EQ(eff[SWITCH_SFI_CLASS_UTILITY], SWITCH_SFI_OFFTIME_UTILITY_USECS);
    EXPECT_EQ(eff[SWITCH_SFI_CLASS_DARWIN_BG], SWITCH_SFI_OFFTIME_BG_USECS);
}

TEST(SwitchSfiOverlay, CoexistenceScalesIntoExternalWindowAndPreservesInvariant)
{
    uint64_t ext[kMaxClass] = {};
    uint64_t eff[kMaxClass] = {};
    uint64_t effWindow = 0;

    for (const uint64_t extWindow : {500ULL, 1000ULL, 10000ULL, 15000ULL, 20000ULL, 50000ULL, 100000ULL}) {
        ext[SWITCH_SFI_CLASS_DARWIN_BG] = extWindow > 2000 ? extWindow - 1000 : 0;
        ext[SWITCH_SFI_CLASS_USER_INTERACTIVE_FOCAL] = extWindow > 5000 ? 2000 : 0;
        switch_sfi_compose(ext, kMaxClass, extWindow, true, kMinWindow, &effWindow, eff);
        EXPECT_EQ(effWindow, extWindow);
        EXPECT_EQ(eff[SWITCH_SFI_CLASS_USER_INTERACTIVE_FOCAL], ext[SWITCH_SFI_CLASS_USER_INTERACTIVE_FOCAL]);
        for (uint32_t i = 0; i < kMaxClass; ++i) {
            if (eff[i] != 0) {
                EXPECT_LT(eff[i], effWindow) << "class " << i << " window " << extWindow;
                EXPECT_GE(eff[i], ext[i]) << "class " << i << " window " << extWindow;
            }
        }
    }
}

TEST(SwitchSfiOverlay, BothKernelsGuardPromotionsAndDemoteNonFocalIo)
{
    for (const char *tree : {"xnu-10063.141.1", "xnu-12377.121.6"}) {
        const std::string base = std::string("../") + tree + "/osfmk/kern/";
        const std::string sfiC = SourceText(base + "sfi.c");
        const std::string sfiH = SourceText(base + "sfi.h");
        const std::string tpC = SourceText(base + "thread_policy.c");
        const std::string spC = SourceText(base + "sched_prim.c");

        EXPECT_THAT(sfiH, HasSubstr("void switch_sfi_set_interactive(bool active);")) << tree;
        EXPECT_THAT(sfiH, HasSubstr("bool switch_sfi_should_demote_io(void *thread);")) << tree;

        const std::string classify = Body(sfiC, "\nsfi_thread_classify(");
        ASSERT_FALSE(classify.empty()) << tree;
        EXPECT_THAT(classify, HasSubstr("thread->kern_promotion_schedpri != 0")) << tree;
        EXPECT_THAT(classify, HasSubstr("thread->user_promotion_basepri > MAXPRI_THROTTLE")) << tree;
        EXPECT_THAT(classify, HasSubstr("TH_SFLAG_PROMOTE_REASON_MASK")) << tree;
        EXPECT_THAT(classify, HasSubstr("thep_promote_above_task")) << tree;
        EXPECT_LT(classify.find("user_promotion_basepri > MAXPRI_THROTTLE"), classify.find("THREAD_QOS_MAINTENANCE"))
            << tree;

        const std::string setInteractive = Body(sfiC, "\nswitch_sfi_set_interactive(");
        ASSERT_FALSE(setInteractive.empty()) << tree;
        EXPECT_LT(setInteractive.find("simple_unlock(&sfi_lock);"), setInteractive.find("sfi_wakeup_classes_unlocked("))
            << tree;

        const std::string demoteIo = Body(sfiC, "\nswitch_sfi_should_demote_io(");
        ASSERT_FALSE(demoteIo.empty()) << tree;
        EXPECT_THAT(demoteIo, HasSubstr("task == kernel_task")) << tree;
        EXPECT_THAT(demoteIo, HasSubstr("TH_MODE_REALTIME")) << tree;
        EXPECT_THAT(demoteIo, HasSubstr("iotier_override != THROTTLE_LEVEL_NONE")) << tree;
        EXPECT_THAT(demoteIo, HasSubstr("TASK_GRAPHICS_SERVER")) << tree;
        EXPECT_THAT(demoteIo, HasSubstr("TASK_CONTROL_APPLICATION")) << tree;
        EXPECT_THAT(demoteIo, HasSubstr("TASK_FOREGROUND_APPLICATION")) << tree;
        EXPECT_THAT(demoteIo, HasSubstr("task_coalition_focal_count(task) > 0")) << tree;
        EXPECT_THAT(demoteIo, HasSubstr("thep_darwinbg")) << tree;
        EXPECT_THAT(demoteIo, HasSubstr("THREAD_QOS_UTILITY")) << tree;
        EXPECT_THAT(demoteIo, HasSubstr("tep_sfi_managed")) << tree;

        // Apple's code counts an SFI un-throttle as an interrupt wakeup of its task; ours does the same.
        const std::string threadUnblock = Body(spC, "\nthread_unblock(");
        ASSERT_FALSE(threadUnblock.empty()) << tree;
        EXPECT_THAT(threadUnblock, testing::Not(HasSubstr("sfi_wait_class"))) << tree;

        const std::string userPromo = Body(tpC, "\nthread_recompute_user_promotion_locked(");
        ASSERT_FALSE(userPromo.empty()) << tree;
        EXPECT_THAT(userPromo, HasSubstr("switch_sfi_active_or_waiting(thread)")) << tree;
        EXPECT_THAT(userPromo, HasSubstr("pend_token.tpt_update_thread_sfi = 1;")) << tree;

        const std::string getEff = Body(tpC, "\nproc_get_effective_thread_policy(");
        ASSERT_FALSE(getEff.empty()) << tree;
        EXPECT_THAT(getEff, HasSubstr("switch_sfi_should_demote_io(thread)")) << tree;
        EXPECT_THAT(getEff, HasSubstr("value = THROTTLE_LEVEL_TIER2;")) << tree;
    }
}
}  // namespace
