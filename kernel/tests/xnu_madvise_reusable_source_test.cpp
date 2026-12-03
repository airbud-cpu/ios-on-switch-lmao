// madvise(MADV_FREE_REUSABLE) of one page, the call libmalloc makes each time it frees one: 7 a frame on Core
// Animation's render thread and 1600 a second across the system on boot C04955F1. What the kernel may do for that
// page, as a source guard on both trees. Per page: no allocation, no zero fill, eight PTE stores (the page's four
// entries twice: the second pass clears a marker bit), one barrier, one invalidate of the four entries and one
// synchronise.
#include <gtest/gtest.h>

#include <string>

#include "bazel/testing/source_text.h"

using switch_ios::test::Between;
using switch_ios::test::Body;
using switch_ios::test::Count;
using switch_ios::test::SourceText;

namespace {

const char *const kTrees[] = {"../xnu-12377.121.6", "../xnu-10063.141.1"};

TEST(XnuMadviseReusableSource, NoPageIsZeroedOnFreeUnlessAskedFor)
{
    for (const char *tree : kTrees) {
        SCOPED_TRACE(tree);
        const std::string vmObject = SourceText(std::string(tree) + "/osfmk/vm/vm_object.c");
        const std::string vmUnix = SourceText(std::string(tree) + "/bsd/vm/vm_unix.c");

        EXPECT_EQ(Count(vmObject, "int madvise_free_debug_sometimes = 1;"), 0u);
        EXPECT_EQ(Count(vmObject, "int madvise_free_debug_sometimes = 0;"), 2u);
        EXPECT_EQ(Count(vmObject, "int madvise_free_debug = 0;"), 2u);
        /* Still there to turn on: vm.madvise_free_debug_sometimes. */
        EXPECT_NE(vmUnix.find("&madvise_free_debug_sometimes, 0,"), std::string::npos);
    }
}

TEST(XnuMadviseReusableSource, OnePageTakesNoDelayedWorkContext)
{
    for (const char *tree : kTrees) {
        SCOPED_TRACE(tree);
        const std::string vmObject = SourceText(std::string(tree) + "/osfmk/vm/vm_object.c");
        const std::string body = Body(vmObject, "\ndeactivate_pages_in_object(\n");

        EXPECT_EQ(Count(body, "vm_page_delayed_work_get_ctx()"), 1u);
        EXPECT_NE(body.find("if (size > PAGE_SIZE_64) {\n\t\tdwp_start = vm_page_delayed_work_get_ctx();\n\t}"),
                  std::string::npos);
        /* The context on the stack holds one page's work, and nothing frees it. */
        EXPECT_NE(body.find("dwp_start = &dw_array;\n\t\tdw_limit = 1;\n\t\tdwp_finish_ctx = FALSE;"),
                  std::string::npos);
    }
}

TEST(XnuMadviseReusableSource, ClearingAPagesBitsIsOneBarrierOneInvalidateOneSynchronise)
{
    for (const char *tree : kTrees) {
        SCOPED_TRACE(tree);
        const std::string pmapC = SourceText(std::string(tree) + "/osfmk/arm/pmap/pmap.c");
        const std::string body = Body(pmapC, "arm_force_fast_fault_with_flush_range(\n\tppnum_t         ppnum,");

        /* Pass 1 stores the page's four entries with a marker on those to invalidate; pass 2 clears the marker. */
        EXPECT_EQ(Count(body, "write_pte_fast(pte_p, tmplate);"), 1u);
        EXPECT_EQ(Count(body, "write_pte_fast(pte_p, spte);"), 1u);
        EXPECT_EQ(Count(body, "FLUSH_PTE_STRONG();"), 1u);
        EXPECT_EQ(Count(body, "flush_tlb_region_async("), 1u);
        EXPECT_NE(body.find("pt_attr_page_size(pmap_get_pt_attr(pmap)) * PAGE_RATIO, pmap, true, false);"),
                  std::string::npos);
        EXPECT_EQ(Count(body, "sync_tlb_flush();"), 1u);
        /* A block is unfolded only through the walker, which a page never mapped with the hint leaves at once. */
        EXPECT_EQ(Count(body, "switch_pmap_hint_unfold_locked("), 0u);
        EXPECT_EQ(Count(body, "switch_pmap_pv_unfold_hints_ex(pai, mode, options, false);"), 1u);
    }
}

}  // namespace
