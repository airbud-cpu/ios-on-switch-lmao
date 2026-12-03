// SPDX-License-Identifier: MIT
// What a Control Center shaped frame (glass_frame.h) does to the render server's submission path, a row per thing such
// frames add: how many of its encoders the submit worker encoded ahead of its commit and what stopped the rest
// (TegraGM20BMetalPipeline.mm), how its early schedule came out (TegraGM20BMetalSchedule.mm tryEarlySchedule), the kernel
// calls its commit and its worker made, and what the commit and waitUntilScheduled cost the committing thread. Settled
// rows wait for the worker before the commit, so what they report is the code's and not the host's speed; paced rows
// record a pass every 120 us as Core Animation does and are printed only. The table goes to glass_frame.txt.
#include "glass_frame.h"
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

std::atomic<pthread_t> gCommitter{nullptr};
std::atomic<uint64_t> gCommitterCalls{0}, gOtherCalls{0};

// kernel_model::arriving: every call into the kernel, by whether the committing thread made it
int countCall(uint32_t, const void *)
{
    (pthread_equal(pthread_self(), gCommitter.load(std::memory_order_relaxed)) ? gCommitterCalls : gOtherCalls)
        .fetch_add(1, std::memory_order_relaxed);
    return KERN_SUCCESS;
}

struct Row {
    const char *name;
    Features features;
};

struct Frame {
    int encoders = 0, ahead = 0;
    uint32_t stopped = 0, veto = 0, givenBack = 0;
    int early = -1;  // gm20b::EarlyOutcome its queue head's try came out as
    size_t jobsRecording = 0, jobs = 0, promises = 0;
    uint64_t committerCalls = 0, otherCalls = 0;
    double commitUs = 0, waitUs = 0;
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

// One frame as backboardd's render thread makes it: enqueued before its first encoder, a completed handler, committed
// and waited for scheduled. `settled`: the worker has encoded ahead all it will before the commit.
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
    void (^paced)(void) = nil;
    if (!settled)
        paced = ^{
            std::this_thread::sleep_for(kPace);
        };
    glass_frame::record(cb, scene, features, number, paced);
    if (settled)
        (void)scale_frames::waitAhead(cb);
    const size_t jobs1 = jobCount(), promises0 = promiseMakes();
    const uint64_t mine0 = gCommitterCalls, other0 = gOtherCalls;
    const auto committing = Clock::now();
    [cb commit];
    const auto committed = Clock::now();
    [cb waitUntilScheduled];
    f.waitUs = us(Clock::now() - committed);
    f.commitUs = us(committed - committing);
    f.committerCalls = gCommitterCalls - mine0;
    [cb waitUntilCompleted];
    EXPECT_EQ(cb.status, MTLCommandBufferStatusCompleted) << cb.error.description.UTF8String;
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
    std::vector<double> commit, wait;
    for (const Frame &each : made) {
        commit.push_back(each.commitUs);
        wait.push_back(each.waitUs);
    }
    char out[512];
    snprintf(out, sizeof out,
             "%-10s %-7s encoders %3d ahead %3d stopped %-8s veto %-8s given back %-8s early %-7s jobs %zu (+%zu "
             "recording) promises %zu calls %llu committing %llu worker; commit %.0f us, waitUntilScheduled %.0f us\n",
             name, settled ? "settled" : "paced", f.encoders, f.ahead, vetoNames(f.stopped).c_str(),
             vetoNames(f.veto).c_str(), vetoNames(f.givenBack).c_str(), f.early < 0 ? "none" : kEarly[f.early], f.jobs,
             f.jobsRecording, f.promises, (unsigned long long)f.committerCalls, (unsigned long long)f.otherCalls,
             median(commit), median(wait));
    return out;
}

const Row kRows[] = {
    {"chain", {}},
    {"heap", {.heap = true}},
    {"backdrop", {.backdrop = true}},
    {"mips", {.mips = true}},
    {"xr", {.xr = true}},
    {"xr-written", {.xrWritten = true}},
    {"signal", {.signal = true}},
    {"wait", {.wait = true}},
    {"all", {.heap = true, .backdrop = true, .mips = true, .xr = true, .signal = true, .wait = true}},
};

TEST(GM20BFacadeGlassFrame, WhatAControlCenterShapedFrameMeets)
{
    {
        std::lock_guard<std::mutex> l(kernel_model::callLock);
        kernel_model::model.kernelEvents = true;
    }
    ASSERT_TRUE(glass_frame::opened().device != nil);
    ASSERT_TRUE(((SwitchMetalTexture *)glass_frame::scene().xr)->_raw.standIn != nullptr)
        << "the pack's conversion state gives BGR10_XR its stand-in";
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
        }
    char rates[4096];
    const size_t n = metal_frame_rates(rates, sizeof rates);
    printf("%.*s\n", int(n), rates);
    kernel_model::arriving.store(nullptr);
}

}  // namespace
