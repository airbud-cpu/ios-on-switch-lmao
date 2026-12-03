// <switch/resident.h>: when the page-out scan passes over a page of the resident set, and both XNU trees' hooks.
#include <gtest/gtest.h>

#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <deque>
#include <string>

#define DEVELOPMENT 1
#include <switch/resident.h>
#include <switch/resident_line.h>

#include "bazel/testing/source_text.h"

using switch_ios::test::Between;
using switch_ios::test::SourceText;

namespace {

constexpr uint64_t kPage = 16384;
constexpr uint64_t kMemoryPages = (4ull << 30) / kPage;
constexpr uint64_t kCap = kMemoryPages / SWITCH_RESIDENT_CAP_DIVISOR;
// kern_memorystatus.c on a device of 3 to 6 GiB: critical is 4% of memory, soft 15/4 of that.
constexpr uint64_t kCritical = kMemoryPages * 4 / 100;
constexpr uint64_t kSoft = kCritical * 15 / 4;

switch_resident_state Settled()
{
    switch_resident_state s = {};
    s.hot_pages = (100ull << 20) / kPage;
    s.cap_pages = kCap;
    s.headroom_pages = (700ull << 20) / kPage;
    s.file_pages = (1200ull << 20) / kPage;
    s.free_pages = 4000;
    s.free_reserved = 1000;
    s.available_pages = (1300ull << 20) / kPage;
    s.soft_threshold_pages = kSoft;
    return s;
}

size_t Count(const std::string &text, const std::string &needle)
{
    size_t n = 0;
    for (size_t at = text.find(needle); at != std::string::npos; at = text.find(needle, at + needle.size())) {
        ++n;
    }
    return n;
}

TEST(SwitchResident, CapIsAnEighthOfMemory)
{
    EXPECT_EQ(switch_resident_cap_pages(kMemoryPages) * kPage, 512ull << 20);
}

TEST(SwitchResident, KeepsWithinBudgetOnASettledSystem)
{
    const switch_resident_state s = Settled();
    EXPECT_EQ(switch_resident_judge(&s), SWITCH_RESIDENT_KEEP);
    EXPECT_EQ(switch_resident_budget(&s), kCap);
}

TEST(SwitchResident, KeepsNothingOnceThePressureLevelLeavesNormal)
{
    switch_resident_state s = Settled();
    s.headroom_pages = 0;
    EXPECT_EQ(switch_resident_judge(&s), SWITCH_RESIDENT_PRESSURE);
    s.hot_pages = 1;
    EXPECT_EQ(switch_resident_judge(&s), SWITCH_RESIDENT_PRESSURE);
}

TEST(SwitchResident, BudgetShrinksWithHeadroomBeforeAnyPressureLevel)
{
    switch_resident_state s = Settled();
    for (uint64_t headroom = s.cap_pages * 2; headroom != 0; headroom /= 2) {
        s.headroom_pages = headroom;
        const uint64_t budget = switch_resident_budget(&s);
        EXPECT_LE(budget, headroom);
        EXPECT_LE(budget, s.cap_pages);
        s.hot_pages = budget;
        s.file_pages = budget * 4;
        EXPECT_EQ(switch_resident_judge(&s), SWITCH_RESIDENT_KEEP) << headroom;
        s.hot_pages = budget + 1;
        EXPECT_EQ(switch_resident_judge(&s), SWITCH_RESIDENT_OVER_BUDGET) << headroom;
    }
}

TEST(SwitchResident, NeverTurnsTheScanAwayBelowTheFreeReserve)
{
    switch_resident_state s = Settled();
    s.free_pages = s.free_reserved - 1;
    EXPECT_EQ(switch_resident_judge(&s), SWITCH_RESIDENT_FREE_RESERVE);
}

// Keeping a page only changes which file page the scan takes: for every state it keeps in, the file cache holds at
// least as many pages outside the set as inside it, so a colder file page exists to take instead.
TEST(SwitchResident, AKeptPageAlwaysLeavesAColdFilePageToTake)
{
    switch_resident_state s = Settled();
    for (uint64_t file = 0; file <= kCap * 4; file += 257) {
        for (uint64_t hot = 0; hot <= kCap + 3; hot += 131) {
            s.file_pages = file;
            s.available_pages = file + s.free_pages + kSoft;
            s.hot_pages = hot;
            if (switch_resident_judge(&s) == SWITCH_RESIDENT_KEEP) {
                ASSERT_GE(file, hot);
                ASSERT_GE(file - hot, hot) << file << " " << hot;
                ASSERT_LE(hot, kCap);
            }
        }
    }
    s.file_pages = s.hot_pages * 2 - 1;
    EXPECT_EQ(switch_resident_judge(&s), SWITCH_RESIDENT_NO_COLD_FILE);
}

// Jetsam counts every file page as available and assumes it can take what it counts. Whenever the policy keeps,
// what is available without any page of the set is still at or above the soft threshold.
TEST(SwitchResident, TheSetStaysOutsideWhatJetsamCountsOn)
{
    EXPECT_EQ(kCritical * kPage >> 20, 163u);
    EXPECT_EQ(kSoft * kPage >> 20, 614u);
    switch_resident_state s = Settled();
    for (uint64_t available = 0; available <= kMemoryPages / 2; available += 509) {
        for (uint64_t hot = 0; hot <= kCap + 3; hot += 131) {
            s.available_pages = available;
            s.file_pages = available > s.free_pages ? available - s.free_pages : 0;
            s.hot_pages = hot;
            if (switch_resident_judge(&s) == SWITCH_RESIDENT_KEEP) {
                ASSERT_GE(available, hot + kSoft) << available << " " << hot;
            }
        }
    }
    // With available memory at the soft threshold the cold-file rule alone still kept half of the file cache, about
    // 300 MiB, and about 80 MiB at the critical one.
    s = Settled();
    s.available_pages = kSoft;
    s.file_pages = kSoft - s.free_pages;
    s.hot_pages = s.file_pages / 2;
    EXPECT_EQ(switch_resident_judge(&s), SWITCH_RESIDENT_JETSAM_MARGIN);
    s.hot_pages = 1;
    EXPECT_EQ(switch_resident_judge(&s), SWITCH_RESIDENT_JETSAM_MARGIN);
    s.available_pages = kCritical;
    s.file_pages = kCritical - s.free_pages;
    EXPECT_EQ(switch_resident_judge(&s), SWITCH_RESIDENT_JETSAM_MARGIN);
    // A set larger than what is available at all (a count gone wrong) keeps nothing.
    s.hot_pages = kCritical + 1;
    EXPECT_EQ(switch_resident_judge(&s), SWITCH_RESIDENT_JETSAM_MARGIN);
    s = Settled();
    s.available_pages = s.hot_pages + kSoft;
    EXPECT_EQ(switch_resident_judge(&s), SWITCH_RESIDENT_KEEP);
    s.available_pages -= 1;
    EXPECT_EQ(switch_resident_judge(&s), SWITCH_RESIDENT_JETSAM_MARGIN);
}

struct ModelPage {
    bool hot;
    bool shared_cache;
    bool referenced;
};

struct ScanResult {
    size_t examined = 0;
    size_t stolen = 0;
    size_t kept = 0;
    size_t referenced_reactivated = 0;
    size_t longest_without_steal = 0;
};

// The inactive scan around the keep, as vm_pageout_scan has it: a referenced page is reactivated under
// reactivate_limit, from which a shared cache page is exempt, and every 1000th reactivation in a row is a forced
// steal; that run resets only on a steal. `rides`: the keep as a term of that clause instead of a branch of its own.
ScanResult RunScan(std::deque<ModelPage> queue, bool rides, size_t want, uint32_t reactivate_limit)
{
    ScanResult r;
    switch_resident_scan scan = {};
    const switch_resident_state settled = Settled();
    uint32_t reactivated = 0;
    uint32_t reclaim_run = 0;
    size_t run = 0;
    while (r.stolen < want && !queue.empty() && r.examined < 4000000) {
        ModelPage m = queue.front();
        queue.pop_front();
        ++r.examined;
        const bool policy = m.hot && !m.referenced && switch_resident_judge(&settled) == SWITCH_RESIDENT_KEEP;
        bool steal = true;
        if (!rides && policy && switch_resident_scan_keep(&scan)) {
            ++r.kept;
            steal = false;
        } else if (m.referenced || (rides && policy)) {
            if (++reactivated >= reactivate_limit && !m.shared_cache) {
            } else if (++reclaim_run >= 1000) {
            } else {
                ++(m.referenced ? r.referenced_reactivated : r.kept);
                m.referenced = false;
                steal = false;
            }
        }
        if (steal) {
            reclaim_run = 0;
            switch_resident_scan_stole(&scan);
            ++r.stolen;
            run = 0;
        } else {
            queue.push_back(m);
            r.longest_without_steal = std::max(r.longest_without_steal, ++run);
        }
    }
    return r;
}

// A queue of nothing but unreferenced pages of the set gives up one page in 64. As a term of XNU's clause the keep's
// only bound for a shared cache page was the forced steal, one page in a thousand examined, until free memory reached
// the reserve.
TEST(SwitchResidentScan, AStretchOfKeptPagesGivesUpOnePageInSixtyFour)
{
    for (const bool shared_cache : {true, false}) {
        const std::deque<ModelPage> queue(20000, ModelPage{true, shared_cache, false});
        const ScanResult now = RunScan(queue, false, 300, 5000);
        EXPECT_EQ(now.stolen, 300u);
        EXPECT_EQ(now.longest_without_steal, size_t{SWITCH_RESIDENT_KEEP_RUN}) << shared_cache;
        EXPECT_LT(now.longest_without_steal, 64u) << shared_cache;
        EXPECT_EQ(now.examined, 300u * 64u) << shared_cache;
    }
    const std::deque<ModelPage> queue(20000, ModelPage{true, true, false});
    const ScanResult rode = RunScan(queue, true, 300, 5000);
    EXPECT_EQ(rode.longest_without_steal, 999u);
    EXPECT_GT(rode.examined, 250000u);
}

// A list's replay is one long stretch of the set. Walking it costs the stretch one page in 64 and leaves the rest
// behind the cold pages, which are then taken without another keep in the way.
TEST(SwitchResidentScan, AStretchIsWalkedOnceAndTheColdPagesBehindItAreTaken)
{
    std::deque<ModelPage> queue(8192, ModelPage{true, false, false});
    queue.insert(queue.end(), 2000, ModelPage{false, false, false});
    const ScanResult r = RunScan(queue, false, 1000, 5000);
    EXPECT_EQ(r.stolen, 1000u);
    EXPECT_EQ(r.kept, 8192u - 8192u / 64u);
    EXPECT_EQ(r.examined, 8192u + (1000u - 8192u / 64u));
    EXPECT_LT(r.longest_without_steal, 64u);
}

// A keep is not a reactivation: XNU's budget for pages that really were referenced is theirs alone.
TEST(SwitchResidentScan, KeepsSpendNothingOfTheReactivationLimit)
{
    std::deque<ModelPage> queue;
    for (int i = 0; i < 3000; ++i) {
        queue.push_back(ModelPage{true, false, false});
        queue.push_back(ModelPage{false, false, true});
    }
    const uint32_t limit = 500;
    EXPECT_EQ(RunScan(queue, false, 2000, limit).referenced_reactivated, limit - 1u);
    EXPECT_LE(RunScan(queue, true, 2000, limit).referenced_reactivated, limit / 2u);
}

TEST(SwitchResident, LineNamesEveryCount)
{
    switch_resident_counts c = {};
    c.marked = 9000;
    c.verdict[SWITCH_RESIDENT_KEEP] = 4100;
    c.verdict[SWITCH_RESIDENT_OVER_BUDGET] = 12;
    c.verdict[SWITCH_RESIDENT_PRESSURE] = 13;
    c.verdict[SWITCH_RESIDENT_NO_COLD_FILE] = 14;
    c.verdict[SWITCH_RESIDENT_FREE_RESERVE] = 15;
    c.verdict[SWITCH_RESIDENT_JETSAM_MARGIN] = 16;
    c.verdict[SWITCH_RESIDENT_SCAN_RUN] = 17;
    c.hot_reclaimed = 60;
    c.hot_evicted_with_file = 7;
    c.shared_cache_reclaimed = 800;
    c.shared_cache_read_back = 90;
    c.pageins = 500;
    c.pageins_evicted_before = 41;
    c.pagein_pages = 2600;
    c.pageins_small = 300;
    const switch_resident_state s = Settled();
    char line[900];
    const size_t n = switch_resident_format(line, sizeof(line), &c, &s, 14, 104856);
    EXPECT_LT(n, sizeof(line) - 1);
    EXPECT_STREQ(
        line,
        "SwitchResident: 100 MiB kept of budget 512 MiB (cap 512, file cache 1200 MiB); since boot 9000 pages "
        "marked, scan kept 4100, gave up 12 over budget, 13 under pressure, 16 inside jetsam's soft threshold, "
        "14 without cold file pages, 15 at the free reserve, 17 to end a run of keeps; 60 kept pages reclaimed, 7 "
        "evicted with their file; shared cache 800 reclaimed, 90 read back; user-facing page-ins 500, 41 of "
        "pages evicted before, 2600 pages asked, 300 of one or two pages; evictions remembered 104856");
    char small[40];
    EXPECT_EQ(switch_resident_format(small, sizeof(small), &c, &s, 14, 0), sizeof(small) - 1);
}

struct Tree {
    const char *dir;
    const char *macros;
};

const Tree kTrees[] = {
    {"../xnu-12377.121.6/osfmk/vm/", "vm_page_internal.h"},
    {"../xnu-10063.141.1/osfmk/vm/", "vm_page.h"},
};

// A page that leaves its object with the bit still set would keep counting against the budget for ever, and a reused
// page would carry the bit into an object it was never marked in.
TEST(SwitchResidentSource, BothTreesClearTheBitWhereverAPageIsFreedOrMoved)
{
    for (const Tree &tree : kTrees) {
        const std::string dir = tree.dir;
        const std::string resident = SourceText(dir + "vm_resident.c");
        const std::string free_queues =
            Between(resident, "\nvm_page_free_prepare_queues(", "\nvm_page_free_prepare_object(");
        EXPECT_NE(free_queues.find("SWITCH_VM_PAGE_HOT_CLEAR(mem);"), std::string::npos) << dir;
        EXPECT_NE(resident.find("m2->vmp_switch_hot = m1->vmp_switch_hot;"), std::string::npos) << dir;
        EXPECT_NE(resident.find("m1->vmp_switch_hot = FALSE;"), std::string::npos) << dir;

        const std::string pageout = SourceText(dir + "vm_pageout.c");
        const size_t reclaim = pageout.find("\nreclaim_page:");
        const size_t clear = pageout.find("SWITCH_VM_PAGE_HOT_CLEAR(m);", reclaim);
        const size_t removed = pageout.find("vm_page_remove(m", reclaim);
        ASSERT_NE(reclaim, std::string::npos) << dir;
        ASSERT_NE(clear, std::string::npos) << dir;
        ASSERT_NE(removed, std::string::npos) << dir;
        EXPECT_LT(clear, removed) << dir;

        // The secluded grab hands a stolen page straight to its new owner, and the free queue is the last stop for
        // any path this list does not name.
        const size_t steal = resident.find("/* finish what vm_page_free() would have done... */");
        ASSERT_NE(steal, std::string::npos) << dir;
        EXPECT_NE(resident.substr(steal - 120, 120).find("SWITCH_VM_PAGE_HOT_CLEAR(mem);"), std::string::npos) << dir;
        EXPECT_GE(Count(resident, "SWITCH_VM_PAGE_HOT_CLEAR(mem);"), 3u) << dir;
    }
}

// The keep is a branch of its own ahead of XNU's "page was referenced" clause: no term of that clause, no use of its
// limit, no pmap operation, and the page goes back on the inactive queue as it came.
TEST(SwitchResidentSource, TheScanKeepsInABranchOfItsOwn)
{
    for (const Tree &tree : kTrees) {
        const std::string dir = tree.dir;
        const std::string pageout = SourceText(dir + "vm_pageout.c");
        const size_t keep = pageout.find("switch_vm_resident_keep()");
        const size_t clause = pageout.find("(m->vmp_reference || (m->vmp_xpmapped && !object->internal &&");
        const size_t limit = pageout.find("++reactivated_this_call >= reactivate_limit");
        ASSERT_NE(keep, std::string::npos) << dir;
        ASSERT_NE(clause, std::string::npos) << dir;
        ASSERT_NE(limit, std::string::npos) << dir;
        EXPECT_EQ(Count(pageout, "switch_vm_resident_keep()"), 1u) << dir;
        EXPECT_LT(keep, clause) << dir;
        EXPECT_EQ(pageout.substr(clause, limit - clause).find("vmp_switch_hot"), std::string::npos)
            << dir << ": the keep still rides the reference clause";

        const std::string condition = pageout.substr(keep - 300, 300);
        for (const char *term : {"m->vmp_switch_hot", "!m->vmp_reference", "!m->vmp_no_cache",
                                 "page_from_bg_q == FALSE", "!object->internal", "!m->vmp_dirty && !m->vmp_precious"}) {
            EXPECT_NE(condition.find(term), std::string::npos) << dir << term;
        }
        const std::string branch = pageout.substr(keep, clause - keep);
        const size_t requeue = branch.find("vm_page_enqueue_inactive(m, FALSE);");
        ASSERT_NE(requeue, std::string::npos) << dir;
        EXPECT_NE(branch.find("continue;", requeue), std::string::npos) << dir;
        for (const char *banned : {"vm_page_activate(", "vm_page_deactivate(", "pmap_clear_ref",
                                   "reactivated_this_call", "object_is_shared_cache"}) {
            EXPECT_EQ(branch.find(banned), std::string::npos) << dir << banned;
        }

        // A steal ends the run where XNU resets its own.
        const size_t reset = pageout.find("inactive_reclaim_run = 0;", limit);
        ASSERT_NE(reset, std::string::npos) << dir;
        EXPECT_NE(pageout.substr(reset, 120).find("switch_vm_resident_stole();"), std::string::npos) << dir;
    }
    const std::string impl = SourceText("../switch/vm/resident.c");
    const std::string keep = Between(impl, "\nbool switch_vm_resident_keep(void)", "\n}\n");
    const size_t judge = keep.find("switch_resident_judge(&s)");
    const size_t run = keep.find("switch_resident_scan_keep(&g_scan)");
    ASSERT_NE(judge, std::string::npos);
    ASSERT_NE(run, std::string::npos);
    EXPECT_LT(judge, run);
}

// The mark is set only inside the page queues hold the fault already makes to queue a new, speculative or cleaned
// page: the fault path takes the lock no more often than it did.
TEST(SwitchResidentSource, FaultsMarkOnlyFilePagesInsideAHoldTheFaultAlreadyMakes)
{
    for (const Tree &tree : kTrees) {
        const std::string dir = tree.dir;
        const std::string fault = SourceText(dir + "vm_fault.c");
        EXPECT_EQ(Count(fault, "SWITCH_VM_PAGE_HOT_FAULT("), 1u) << dir;
        const std::string enqueue = Between(fault, "\nvm_fault_enqueue_page(", "\n}\n");
        const size_t mark = enqueue.find("SWITCH_VM_PAGE_HOT_FAULT(m, page_queues_locked);");
        const size_t unlock = enqueue.rfind("__VM_PAGE_UNLOCK_QUEUES_IF_NEEDED();");
        ASSERT_NE(mark, std::string::npos) << dir;
        ASSERT_NE(unlock, std::string::npos) << dir;
        EXPECT_LT(mark, unlock) << dir;

        const std::string macros = SourceText(dir + tree.macros);
        const std::string macro =
            Between(macros, "#define SWITCH_VM_PAGE_HOT_FAULT(mem, queues_locked)", "#define SWITCH_VM_PAGE_HOT_CLEAR");
        const size_t held = macro.find("(queues_locked) &&");
        const size_t internal = macro.find("!VM_PAGE_OBJECT(mem)->internal");
        const size_t device = macro.find("!VM_PAGE_OBJECT(mem)->private");
        const size_t thread = macro.find("switch_vm_resident_thread()");
        const size_t set = macro.find("SWITCH_VM_PAGE_HOT_SET_LOCKED(mem);");
        for (const size_t at : {held, internal, device, thread, set}) {
            ASSERT_NE(at, std::string::npos) << dir;
        }
        EXPECT_LT(held, thread) << dir;
        EXPECT_LT(internal, thread) << dir;
        EXPECT_LT(device, thread) << dir;
        EXPECT_LT(thread, set) << dir;
        EXPECT_EQ(macro.find("lock_queues()"), std::string::npos) << dir << ": the mark takes no lock of its own";
    }
}

// The counts are kprof's: nothing of them is compiled into a plain debug kernel or a release one.
TEST(SwitchResidentSource, CountsCompileOnlyIntoKprofKernels)
{
    const std::string header = SourceText("../switch/include/switch/resident.h");
    EXPECT_NE(header.find("#if (DEVELOPMENT || DEBUG) && defined(SWITCH_KPROF) && SWITCH_KPROF\n"
                          "#define SWITCH_RESIDENT_COUNTS 1"),
              std::string::npos);
    const std::string impl = SourceText("../switch/vm/resident.c");
    const size_t counts = impl.find("\nvoid switch_vm_resident_count_reclaim(");
    ASSERT_NE(counts, std::string::npos);
    EXPECT_EQ(impl.find("os_log"), std::string::npos);
    EXPECT_EQ(impl.find("printf("), std::string::npos);
    EXPECT_EQ(impl.find("DEVELOPMENT"), std::string::npos) << "resident.c gates on SWITCH_RESIDENT_COUNTS alone";
    for (size_t at = impl.find("g_counts"); at != std::string::npos; at = impl.find("g_counts", at + 1)) {
        const size_t guard = impl.rfind("#if ", at);
        const size_t end = impl.rfind("#endif", at);
        ASSERT_NE(guard, std::string::npos);
        EXPECT_TRUE(end == std::string::npos || end < guard) << impl.substr(at, 40);
        EXPECT_EQ(impl.compare(guard, 27, "#if SWITCH_RESIDENT_COUNTS\n"), 0) << impl.substr(at, 40);
    }
    const std::string objects = SourceText("../switch/objects.bzl");
    const std::string kprof = Between(objects, "_KPROF_OBJECTS = {", "\n}\n");
    for (const char *object : {"osfmk/vm/vm_fault.c", "osfmk/vm/bsd_vm.c", "osfmk/vm/vm_object.c",
                               "osfmk/vm/vm_pageout.c", "osfmk/vm/vm_phantom_cache.c", "switch:vm/resident.c"}) {
        EXPECT_NE(kprof.find(std::string("\"") + object + "\""), std::string::npos) << object;
    }
    for (const Tree &tree : kTrees) {
        const std::string dir = tree.dir;
        EXPECT_NE(SourceText(dir + tree.macros)
                      .find("defined(SWITCH_KPROF) && SWITCH_KPROF\n"
                            "#define SWITCH_RESIDENT_COUNTS 1"),
                  std::string::npos)
            << dir;
        for (const char *file : {"vm_fault.c", "vm_pageout.c", "vm_object.c", "vm_phantom_cache.c", "bsd_vm.c"}) {
            const std::string src = SourceText(dir + file);
            for (size_t at = src.find("switch_vm_resident_count_"); at != std::string::npos;
                 at = src.find("switch_vm_resident_count_", at + 1)) {
                const size_t guard = src.rfind("#if ", at);
                const size_t end = src.rfind("#endif", at);
                ASSERT_NE(guard, std::string::npos) << dir << file;
                EXPECT_TRUE(end == std::string::npos || end < guard) << dir << file;
                EXPECT_EQ(src.compare(guard, 26, "#if SWITCH_RESIDENT_COUNTS"), 0) << dir << file;
            }
        }
    }
}

}  // namespace
