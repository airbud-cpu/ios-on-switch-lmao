// SPDX-License-Identifier: MIT
// What a Control Center shaped frame (glass_frame.h) does to the render server's submission path, a row per thing such
// frames add: how many of its encoders the submit worker encoded ahead of its commit and what stopped the rest
// (TegraGM20BMetalPipeline.mm), how its early schedule came out (TegraGM20BMetalSchedule.mm tryEarlySchedule), the kernel
// calls its commit and its worker made, and what commitAndWaitUntilSubmitted costs the committing thread. Settled
// rows wait for the worker before the commit, so what they report is the code's and not the host's speed; paced rows
// record a pass every 120 us as Core Animation does and are printed only. The table goes to glass_frame.txt.
#include "glass_frame.h"
#include "../TegraGM20BMetalInternal.h"
#include "../frame_cpu_counts.h"

#include <gtest/gtest.h>
#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdio>
#include <fstream>
#include <mutex>
#include <pthread.h>
#include <string>
#include <thread>
#include <vector>

namespace {

using Clock = std::chrono::steady_clock;
using glass_frame::Features;

constexpr int kFrames = 8, kWarm = 3;
constexpr auto kPace = std::chrono::microseconds(120);

std::atomic<pthread_t> gCommitter{nullptr}, gWorker{nullptr};
std::atomic<uint64_t> gCommitterCalls{0}, gWorkerCalls{0}, gOtherCalls{0};

// kernel_model::arriving: every call into the kernel, by the thread that made it: the committing thread, the submit
// worker (the thread that promises and submits), or another (a new queue's first memory is made on one of the device's
// own threads, in whichever frame that thread gets to it)
int countCall(uint32_t method, const void *)
{
    const pthread_t self = pthread_self();
    if (pthread_equal(self, gCommitter.load(std::memory_order_relaxed))) {
        gCommitterCalls.fetch_add(1, std::memory_order_relaxed);
        return KERN_SUCCESS;
    }
    if (method == TegraGM20BMethodSubmitJob || method == TegraGM20BMethodWriterPromise)
        gWorker.store(self, std::memory_order_relaxed);
    (pthread_equal(self, gWorker.load(std::memory_order_relaxed)) ? gWorkerCalls : gOtherCalls)
        .fetch_add(1, std::memory_order_relaxed);
    return KERN_SUCCESS;
}

struct Row {
    const char *name;
    Features features;
    // settled, the frame reaches its commit encoded but for the two encoders a commit always finds unencoded
    // (gm20bPublishEncoder), is scheduled early behind one promise, and leaves in the job of what was encoded ahead and
    // at most one more
    bool whole = true;
};

struct Frame {
    int encoders = 0, ahead = 0;
    uint32_t stopped = 0, veto = 0, givenBack = 0;
    int early = -1;  // gm20b::EarlyOutcome its queue head's try came out as
    size_t jobsRecording = 0, jobs = 0, promises = 0;
    uint64_t committerCalls = 0, workerCalls = 0, otherCalls = 0;
    uint64_t sleeps = 0;         // times that call slept for another thread
    bool handlerInside = false;  // its scheduled handler ran on the committing thread, inside that call
    // commitAndWaitUntilSubmitted, as backboardd's render thread calls it: its duration and its time on a core
    double commitUs = 0, commitCpuUs = 0;
};

const char *const kEarly[] = {"made", "shape", "pending", "order", "small", "busy", "kernel"};
const char *const kVetoes[] = {"-",       "counters", "shadows", "variant", "probes", "parallel", "ops",
                               "refused", "planar",   "native",  "failed",  "other",  "device",   "channel"};

std::string vetoNames(uint32_t bits)
{
    std::string out;
    for (; bits; bits &= bits - 1) {
        const unsigned bit = unsigned(__builtin_ctz(bits));
        out += (out.empty() ? "" : "+") + std::string(bit < std::size(kVetoes) ? kVetoes[bit] : "?");
    }
    return out.empty() ? "-" : out;
}

size_t jobCount()
{
    std::lock_guard<std::mutex> l(kernel_model::callLock);
    return kernel_model::model.jobs.size();
}

size_t promiseMakes()
{
    std::lock_guard<std::mutex> l(kernel_model::callLock);
    return size_t(std::count_if(kernel_model::model.promiseCalls.begin(), kernel_model::model.promiseCalls.end(),
                                [](const auto &c) {
                                    return c.op == TegraGM20BPromiseMake;
                                }));
}

double us(Clock::duration d)
{
    return double(std::chrono::duration_cast<std::chrono::nanoseconds>(d).count()) / 1000.0;
}

double median(std::vector<double> v)
{
    std::sort(v.begin(), v.end());
    return v.empty() ? 0 : v[v.size() / 2];
}

// One frame as backboardd's render thread makes it: enqueued before its first encoder, a scheduled and a completed
// handler, committed and waited for scheduled in one call. `settled`: the worker has encoded ahead all it will before the commit.
Frame frame(id<MTLCommandQueue> queue, glass_frame::Scene &scene, const Features &features, uint32_t number,
            bool settled)
{
    gm20b::FrameCpuCounts &counts = gm20b::frameCpuCounts();
    uint64_t early0[size_t(gm20b::EarlyOutcome::Count)];
    for (size_t k = 0; k < std::size(early0); k++)
        early0[k] = counts.early[k];
    Frame f;
    const size_t jobs0 = jobCount();
    id<MTLCommandBuffer> cb = [queue commandBuffer];
    [cb enqueue];
    [cb addCompletedHandler:^(id<MTLCommandBuffer>){
    }];
    __block pthread_t handlerThread = nullptr;
    [cb addScheduledHandler:^(id<MTLCommandBuffer>) {
        handlerThread = pthread_self();
    }];
    void (^paced)(void) = nil;
    if (!settled)
        paced = ^{
            std::this_thread::sleep_for(kPace);
        };
    glass_frame::record(cb, scene, features, number, paced);
    if (settled)
        (void)scale_frames::waitAhead(cb);
    const size_t jobs1 = jobCount(), promises0 = promiseMakes();
    const uint64_t mine0 = gCommitterCalls, worker0 = gWorkerCalls, other0 = gOtherCalls;
    const uint64_t sleeps0 = gRM->stats.scheduledWaits.load(std::memory_order_relaxed);
    const auto committing = Clock::now();
    const uint64_t onCore = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID);
    ((BOOL (*)(id, SEL))objc_msgSend)((id)cb, sel_registerName("commitAndWaitUntilSubmitted"));
    f.commitCpuUs = double(clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) - onCore) / 1000.0;
    f.commitUs = us(Clock::now() - committing);
    f.handlerInside = handlerThread && pthread_equal(handlerThread, pthread_self());
    f.sleeps = gRM->stats.scheduledWaits.load(std::memory_order_relaxed) - sleeps0;
    f.committerCalls = gCommitterCalls - mine0;
    [cb waitUntilCompleted];
    EXPECT_EQ(cb.status, MTLCommandBufferStatusCompleted)
        << cb.error.description.UTF8String << " (" << [[(id)cb valueForKey:@"switchMetalPath"] UTF8String] << ")";
    f.workerCalls = gWorkerCalls - worker0;
    f.otherCalls = gOtherCalls - other0;
    f.jobsRecording = jobs1 - jobs0;
    f.jobs = jobCount() - jobs1;
    f.promises = promiseMakes() - promises0;
    for (size_t k = 0; k < std::size(early0); k++)
        if (counts.early[k] != early0[k])
            f.early = int(k);
    NSDictionary *p = ((NSDictionary * (*)(id, SEL)) objc_msgSend)((id)cb, sel_registerName("switchMetalPipelined"));
    f.encoders = [p[@"encoders"] intValue];
    f.ahead = [p[@"pipelined"] intValue];
    f.stopped = [p[@"stopped"] unsignedIntValue];
    f.veto = [p[@"veto"] unsignedIntValue];
    f.givenBack = [p[@"given_back"] unsignedIntValue];
    return f;
}

std::vector<Frame> frames(const Features &features, bool settled)
{
    id<MTLCommandQueue> queue = [glass_frame::opened().device newCommandQueue];
    glass_frame::Scene scene = glass_frame::scene();
    std::vector<Frame> made;
    for (int n = 0; n < kWarm + kFrames; n++) {
        const Frame f = frame(queue, scene, features, uint32_t(n), settled);
        if (n >= kWarm)
            made.push_back(f);
    }
    return made;
}

// The last frame's shape (every settled frame past the warm ones has it) with the frames' medians of the times
std::string line(const char *name, bool settled, const std::vector<Frame> &made)
{
    const Frame &f = made.back();
    std::vector<double> commit, onCore;
    for (const Frame &each : made) {
        commit.push_back(each.commitUs);
        onCore.push_back(each.commitCpuUs);
    }
    char out[640];
    snprintf(out, sizeof out,
             "%-10s %-7s encoders %3d ahead %3d stopped %-8s veto %-8s given back %-8s early %-7s jobs %zu (+%zu "
             "recording) promises %zu calls %llu committing %llu worker %llu other; commitAndWaitUntilSubmitted %.0f "
             "us, %.0f on a core (least %.0f; %llu sleeps), scheduled handler %s\n",
             name, settled ? "settled" : "paced", f.encoders, f.ahead, vetoNames(f.stopped).c_str(),
             vetoNames(f.veto).c_str(), vetoNames(f.givenBack).c_str(), f.early < 0 ? "none" : kEarly[f.early], f.jobs,
             f.jobsRecording, f.promises, (unsigned long long)f.committerCalls, (unsigned long long)f.workerCalls,
             (unsigned long long)f.otherCalls, median(commit), median(onCore),
             *std::min_element(onCore.begin(), onCore.end()), (unsigned long long)f.sleeps,
             f.handlerInside ? "in the call" : "on another thread");
    return out;
}

const Row kRows[] = {
    {"chain", {}},
    {"heap", {.heap = true}},
    {"backdrop", {.backdrop = true}},
    {"mips", {.mips = true}},
    {"xr", {.xr = true}},
    // the stand-in of a texture the frame wrote is drawn again by the commit's encode alone (VetoShadows)
    {"xr-written", {.xrWritten = true}, false},
    {"signal", {.signal = true}},
    {"wait", {.wait = true}},
    {"wait-first", {.waitFirst = true}},
    {"waits", {.waitEach = true}},
    {"compute", {.compute = true}},
    {"compute-chain", {.computeChain = true}},
    {"all",
     {.heap = true, .backdrop = true, .mips = true, .xr = true, .signal = true, .wait = true, .waitFirst = true}},
};

void expectWhole(const Frame &f, const std::string &text)
{
    EXPECT_EQ(f.ahead, f.encoders - 2) << text;
    EXPECT_EQ(f.stopped | f.veto | f.givenBack, 0u) << text;
    EXPECT_EQ(f.early, int(gm20b::EarlyOutcome::Made)) << text;
    EXPECT_LE(f.jobs, 2u) << text;
    EXPECT_EQ(f.promises, 1u) << text;
    EXPECT_EQ(f.committerCalls, 0u) << "the committing thread calls the kernel: " << text;
    EXPECT_EQ(f.workerCalls, f.jobs + 1) << "the worker's promise and jobs: " << text;
}

uint64_t draws()
{
    return gRM->stats.draws.load(std::memory_order_relaxed);
}

void withKernelEvents(bool on = true)
{
    std::lock_guard<std::mutex> l(kernel_model::callLock);
    kernel_model::model.kernelEvents = on;
}

TEST(GM20BFacadeGlassFrame, WhatAControlCenterShapedFrameMeets)
{
    withKernelEvents();
    ASSERT_TRUE(glass_frame::opened().device != nil);
    ASSERT_TRUE(((SwitchMetalTexture *)glass_frame::scene().xr)->_raw.standIn != nullptr)
        << "the pack's conversion state gives BGR10_XR its stand-in";
    ASSERT_TRUE(glass_frame::opened().kernel != nil);
    ASSERT_TRUE(gRM->completion->settleTwins(uint64_t(5) * NSEC_PER_SEC))
        << "the forms the states' creation asks the store for, whose kernel calls are no frame's";
    gCommitter.store(pthread_self());
    kernel_model::arriving.store(countCall);
    const char *at = getenv("TEST_UNDECLARED_OUTPUTS_DIR");
    std::ofstream report(std::string(at ? at : ".") + "/glass_frame.txt");
    for (const bool settled : {true, false})
        for (const Row &row : kRows) {
            const std::vector<Frame> made = frames(row.features, settled);
            const std::string text = line(row.name, settled, made);
            report << text;
            printf("%s", text.c_str());
            if (settled && row.whole)
                for (const Frame &f : made)
                    expectWhole(f, text);
        }
    char rates[4096];
    const size_t n = metal_frame_rates(rates, sizeof rates);
    printf("%.*s\n", int(n), rates);
    kernel_model::arriving.store(nullptr);
}

// A state asks for the kernel of a shape it has not been dispatched in on the store's queue, where the pack is read
// first (TegraGM20BMetalCompute.mm): until that answers, the dispatch is one whose kernel is not made yet, which the
// encode ahead stops at and the early schedule refuses. So the first frame a state is dispatched in may lose both from
// the dispatch on, whether or not the answer came before its commit; every later frame is whole.
TEST(GM20BFacadeGlassFrame, AStatesFirstDispatchInAShapeIsAskedOnceAndLaterFramesAreWhole)
{
    withKernelEvents();
    ASSERT_TRUE(glass_frame::opened().device != nil);
    ASSERT_TRUE(gRM->completion->settleTwins(uint64_t(5) * NSEC_PER_SEC));
    id<MTLCommandQueue> queue = [glass_frame::opened().device newCommandQueue];
    glass_frame::Scene scene = glass_frame::scene();
    scene.kernel = glass_frame::blurState(glass_frame::opened().device);
    ASSERT_TRUE(scene.kernel != nil);
    const Features features{.compute = true};
    const Frame first = frame(queue, scene, features, 0, true);
    EXPECT_EQ(first.encoders, 118);
    printf("a state's first dispatch: ahead %d of %d, stopped %s, early %s, jobs %zu\n", first.ahead, first.encoders,
           vetoNames(first.stopped).c_str(), first.early < 0 ? "none" : kEarly[first.early], first.jobs);
    EXPECT_TRUE(first.ahead == first.encoders - 2 || (first.stopped & VetoOps)) << vetoNames(first.stopped);
    for (uint32_t n = 1; n < 4; n++) {
        const Frame later = frame(queue, scene, features, n, true);
        EXPECT_EQ(later.ahead, later.encoders - 2) << n;
        EXPECT_EQ(later.stopped | later.veto | later.givenBack, 0u) << n;
        EXPECT_EQ(later.early, int(gm20b::EarlyOutcome::Made)) << n;
    }
}

// A wait for a value its event does not hold yet stops the encode ahead and holds what follows it: nothing after it is
// submitted until the value is signalled, and then the rest runs.
TEST(GM20BFacadeGlassFrame, AWaitNotYetReachedHoldsWhatFollowsIt)
{
#if __has_feature(thread_sanitizer)
    // IOSurfaceSharedEvent delivers its notification through IOSurface.framework, which the sanitizer does not see
    GTEST_SKIP();
#endif
    ASSERT_TRUE(glass_frame::opened().device != nil);
    // the event is the CPU's here: the model's kernel hears no value the test sets
    withKernelEvents(false);
    id<MTLCommandQueue> queue = [glass_frame::opened().device newCommandQueue];
    glass_frame::Scene scene = glass_frame::scene();
    id<MTLSharedEvent> event = [glass_frame::opened().device newSharedEvent];
    id<MTLCommandBuffer> cb = [queue commandBuffer];
    for (int p = 0; p < 12; p++) {
        if (p == 6)
            [cb encodeWaitForEvent:event value:1];
        glass_frame::pass(cb, scene.offscreen, p == 0, nil, 4, 0);
    }
    (void)scale_frames::waitAhead(cb);
    const uint64_t drawn = draws();
    [cb commit];
    for (int spin = 0; spin < 2000 && draws() - drawn < 24; spin++)
        std::this_thread::sleep_for(std::chrono::microseconds(100));
    std::this_thread::sleep_for(std::chrono::milliseconds(20));
    EXPECT_EQ(draws() - drawn, 24u) << "the six passes before the wait, and none after it";
    EXPECT_NE(cb.status, MTLCommandBufferStatusCompleted);
    event.signaledValue = 1;
    [cb waitUntilCompleted];
    EXPECT_EQ(cb.status, MTLCommandBufferStatusCompleted) << cb.error.description.UTF8String;
    EXPECT_EQ(draws() - drawn, 48u);
    withKernelEvents();
}

// The worker stops ahead of a wait not reached as the frame records; the value is reached before the commit. The
// commit's turn takes the wait out of the frame's ranges: scheduled early, every draw once.
TEST(GM20BFacadeGlassFrame, AWaitReachedBeforeTheCommitNoLongerSplitsTheFrame)
{
    withKernelEvents();
    ASSERT_TRUE(glass_frame::opened().device != nil);
    id<MTLCommandQueue> queue = [glass_frame::opened().device newCommandQueue];
    glass_frame::Scene scene = glass_frame::scene();
    id<MTLSharedEvent> event = [glass_frame::opened().device newSharedEvent];
    gm20b::FrameCpuCounts &counts = gm20b::frameCpuCounts();
    for (uint32_t n = 0; n < 3; n++) {
        id<MTLCommandBuffer> cb = [queue commandBuffer];
        [cb enqueue];
        for (int p = 0; p < 24; p++) {
            if (p == 12)
                [cb encodeWaitForEvent:event value:n + 1];
            glass_frame::pass(cb, scene.offscreen, p == 0, nil, 4, n);
        }
        (void)scale_frames::waitAhead(cb);
        event.signaledValue = n + 1;
        const uint64_t drawn = draws(), made = counts.early[size_t(gm20b::EarlyOutcome::Made)];
        [cb commit];
        [cb waitUntilCompleted];
        EXPECT_EQ(cb.status, MTLCommandBufferStatusCompleted) << cb.error.description.UTF8String;
        EXPECT_EQ(draws() - drawn, 96u);
        EXPECT_EQ(counts.early[size_t(gm20b::EarlyOutcome::Made)] - made, 1u);
        NSDictionary *p =
            ((NSDictionary * (*)(id, SEL)) objc_msgSend)((id)cb, sel_registerName("switchMetalPipelined"));
        EXPECT_EQ([p[@"pipelined"] intValue], 12) << [[p description] UTF8String];
        EXPECT_NE([p[@"stopped"] unsignedIntValue] & VetoOps, 0u) << [[p description] UTF8String];
    }
}

// The worker goes on across a signal it will release into its event's word, and the commit then keeps that signal as a
// range of its own (the kernel's event words gone): what the worker encoded past the signal is not the first range's.
// The encode ahead is given back and the frame encoded range by range, every draw once.
TEST(GM20BFacadeGlassFrame, AnEncodeAheadPastAnEventTheCommitKeepsIsGivenBack)
{
    withKernelEvents();
    ASSERT_TRUE(glass_frame::opened().device != nil);
    id<MTLCommandQueue> queue = [glass_frame::opened().device newCommandQueue];
    glass_frame::Scene scene = glass_frame::scene();
    const Features features{.signal = true};
    uint64_t each = 0;
    for (uint32_t n = 0; n < 4; n++) {
        const bool kept = n == 3;
        id<MTLCommandBuffer> cb = [queue commandBuffer];
        [cb enqueue];
        glass_frame::record(cb, scene, features, n, nil);
        (void)scale_frames::waitAhead(cb);
        const uint64_t drawn = draws();
        if (kept)
            gRM->eventWords.store(false, std::memory_order_relaxed);
        [cb commit];
        [cb waitUntilCompleted];
        gRM->eventWords.store(true, std::memory_order_relaxed);
        EXPECT_EQ(cb.status, MTLCommandBufferStatusCompleted) << cb.error.description.UTF8String;
        NSDictionary *p =
            ((NSDictionary * (*)(id, SEL)) objc_msgSend)((id)cb, sel_registerName("switchMetalPipelined"));
        if (!kept) {
            each = draws() - drawn;
            EXPECT_EQ([p[@"given_back"] unsignedIntValue], 0u) << [[p description] UTF8String];
            continue;
        }
        EXPECT_EQ(draws() - drawn, each) << "every draw of the frame once";
        EXPECT_NE([p[@"given_back"] unsignedIntValue] & VetoOps, 0u) << [[p description] UTF8String];
        EXPECT_EQ([p[@"pipelined"] intValue], 0) << [[p description] UTF8String];
    }
}

// A command buffer too short to be handed to the worker that begins with a reached wait: its one range, the wait's
// command at its front, is encoded whole at the commit.
TEST(GM20BFacadeGlassFrame, AShortFrameThatBeginsWithAReachedWaitIsOneJob)
{
    withKernelEvents();
    ASSERT_TRUE(glass_frame::opened().device != nil);
    id<MTLCommandQueue> queue = [glass_frame::opened().device newCommandQueue];
    glass_frame::Scene scene = glass_frame::scene();
    id<MTLSharedEvent> event = [glass_frame::opened().device newSharedEvent];
    event.signaledValue = 7;
    id<MTLCommandBuffer> cb = [queue commandBuffer];
    [cb encodeWaitForEvent:event value:7];
    glass_frame::pass(cb, scene.offscreen, true, nil, 1, 0);
    [cb encodeWaitForEvent:event value:5];
    glass_frame::pass(cb, scene.offscreen, false, nil, 1, 0);
    const size_t jobs = jobCount();
    const uint64_t drawn = draws();
    [cb commit];
    [cb waitUntilCompleted];
    EXPECT_EQ(cb.status, MTLCommandBufferStatusCompleted) << cb.error.description.UTF8String;
    EXPECT_EQ(jobCount() - jobs, 1u);
    EXPECT_EQ(draws() - drawn, 2u);
}

}  // namespace
