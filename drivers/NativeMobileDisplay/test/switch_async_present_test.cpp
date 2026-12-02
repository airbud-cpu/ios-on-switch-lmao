// SPDX-License-Identifier: BSD-2-Clause-Patent
#include <gtest/gtest.h>

#include <atomic>
#include <cstdint>
#include <mutex>
#include <thread>
#include <vector>

#include "../SwitchAsyncPresent.h"
#include "../SwitchRelbufInfo.h"
#include "bazel/testing/source_text.h"

using switch_display::AsyncPresentPipeline;
using switch_display::AsyncPresentStage;
using switch_display::SpscQueue;
using switch_ios::test::Block;
using switch_ios::test::CodeText;
using switch_ios::test::SourceText;

namespace {

TEST(AsyncPresentPipeline, TwoSlotOverlapAndFullStateTransitions)
{
    AsyncPresentPipeline<uintptr_t> pipe;
    EXPECT_TRUE(pipe.canQueuePrepare());
    EXPECT_TRUE(pipe.canOffer());
    EXPECT_FALSE(pipe.busy());

    const uint64_t g0 = pipe.generation();
    const int s0 = pipe.queuePrepare(0x1000, 10, true);
    ASSERT_NE(s0, AsyncPresentPipeline<uintptr_t>::kNone);
    EXPECT_FALSE(pipe.canQueuePrepare());
    ASSERT_NE(pipe.preparingSlot(), nullptr);
    EXPECT_EQ(pipe.preparingSlot()->stage, AsyncPresentStage::Queued);

    EXPECT_TRUE(pipe.markPreparing(s0, g0));
    EXPECT_EQ(pipe.preparingSlot()->stage, AsyncPresentStage::Preparing);
    EXPECT_FALSE(pipe.markPreparing(s0, g0));
    EXPECT_TRUE(pipe.markPrepared(s0, g0, 4, true));
    EXPECT_TRUE(pipe.hasPrepared());
    EXPECT_EQ(pipe.preparingSlot()->directEntry, 4);

    const int flight0 = pipe.promotePreparedToInFlight();
    EXPECT_EQ(flight0, s0);
    EXPECT_TRUE(pipe.hasInFlight());
    EXPECT_FALSE(pipe.canOffer());
    EXPECT_TRUE(pipe.canQueuePrepare());
    EXPECT_EQ(pipe.inFlightSlot()->stage, AsyncPresentStage::Offered);

    // Swap N+1 prepares on the second slot while swap N is still in flight.
    const int s1 = pipe.queuePrepare(0x2000, 20, false);
    ASSERT_NE(s1, AsyncPresentPipeline<uintptr_t>::kNone);
    EXPECT_NE(s1, flight0);
    EXPECT_TRUE(pipe.ownsRequest(0x1000));
    EXPECT_TRUE(pipe.ownsRequest(0x2000));
    EXPECT_TRUE(pipe.markPrepared(s1, g0, 5, true));
    EXPECT_EQ(pipe.promotePreparedToInFlight(), AsyncPresentPipeline<uintptr_t>::kNone);

    // Swap N completes and latches; swap N+1 promotes immediately.
    EXPECT_TRUE(pipe.markInFlightCompleted());
    EXPECT_EQ(pipe.inFlightSlot()->stage, AsyncPresentStage::Completed);
    EXPECT_TRUE(pipe.markInFlightLatched());
    EXPECT_FALSE(pipe.hasInFlight());
    EXPECT_TRUE(pipe.canOffer());

    const int flight1 = pipe.promotePreparedToInFlight();
    EXPECT_EQ(flight1, s1);
    EXPECT_EQ(pipe.inFlightSlot()->request, 0x2000u);
    EXPECT_TRUE(pipe.markInFlightLatched());
    EXPECT_FALSE(pipe.busy());
}

TEST(AsyncPresentPipeline, DirectVisibleFastPathAndCancelDropsStaleWorkerResults)
{
    AsyncPresentPipeline<uintptr_t> pipe;
    const uint64_t g0 = pipe.generation();
    const int s0 = pipe.queuePrepare(0x1111, 1, true);
    ASSERT_NE(s0, AsyncPresentPipeline<uintptr_t>::kNone);
    EXPECT_TRUE(pipe.markPrepared(s0, g0, 3, true));
    EXPECT_TRUE(pipe.completePreparedDirectVisible());
    EXPECT_FALSE(pipe.busy());

    const int s1 = pipe.queuePrepare(0x2222, 2, true);
    ASSERT_NE(s1, AsyncPresentPipeline<uintptr_t>::kNone);
    const uint64_t g1 = pipe.cancelPreparing();
    EXPECT_GT(g1, g0);
    EXPECT_FALSE(pipe.hasPreparing());
    EXPECT_FALSE(pipe.markPrepared(s1, g0, 3, true));

    const int s2 = pipe.queuePrepare(0x3333, 3, true);
    ASSERT_NE(s2, AsyncPresentPipeline<uintptr_t>::kNone);
    EXPECT_FALSE(pipe.markPrepared(s2, g0, 3, true));
    EXPECT_TRUE(pipe.markPrepared(s2, g1, 3, true));
    const int flight = pipe.promotePreparedToInFlight();
    EXPECT_EQ(flight, s2);
    EXPECT_TRUE(pipe.markInFlightFailed());
    EXPECT_FALSE(pipe.busy());
}

TEST(AsyncPresentSpscQueue, WraparoundAndConcurrentProducerConsumer)
{
    SpscQueue<uint64_t, 8> q;
    EXPECT_TRUE(q.empty());
    for (uint64_t i = 0; i < 8; ++i)
        EXPECT_TRUE(q.push(i));
    EXPECT_FALSE(q.push(99));
    uint64_t out = 0;
    for (uint64_t i = 0; i < 8; ++i) {
        ASSERT_TRUE(q.pop(out));
        EXPECT_EQ(out, i);
    }
    EXPECT_FALSE(q.pop(out));

    constexpr uint64_t kCount = 50000;
    std::thread producer([&] {
        for (uint64_t i = 1; i <= kCount; ++i) {
            while (!q.push(i))
                std::this_thread::yield();
        }
    });
    uint64_t received = 0;
    std::thread consumer([&] {
        uint64_t v = 0;
        for (uint64_t expected = 1; expected <= kCount; ++expected) {
            while (!q.pop(v))
                std::this_thread::yield();
            EXPECT_EQ(v, expected);
            ++received;
        }
    });
    producer.join();
    consumer.join();
    EXPECT_EQ(received, kCount);
    EXPECT_TRUE(q.empty());
}

TEST(RelbufInfoConcurrency, LockFreeReadersNeverObserveReleasedPort)
{
    struct PortState {
        std::atomic<bool> alive{true};
    };

    switch_relbuf_info::Table<void *, PortState *, void *> table;
    std::mutex writerLock;
    std::atomic<bool> stop{false};
    std::atomic<uint64_t> deliveries{0};

    std::vector<std::thread> readers;
    for (int r = 0; r < 2; ++r) {
        readers.emplace_back([&] {
            while (!stop.load(std::memory_order_acquire)) {
                if (!table.anyReady()) {
                    std::this_thread::yield();
                    continue;
                }
                table.forEachReady([&](PortState *port, uint64_t cb, uint64_t, void *) {
                    EXPECT_TRUE(port->alive.load(std::memory_order_acquire));
                    EXPECT_NE(cb, 0u);
                    deliveries.fetch_add(1, std::memory_order_relaxed);
                });
            }
        });
    }

    std::vector<std::thread> writers;
    for (int w = 0; w < 2; ++w) {
        writers.emplace_back([&, w] {
            for (int iter = 0; iter < 500; ++iter) {
                void *client = reinterpret_cast<void *>(uintptr_t(0x10000 + w * 0x1000 + (iter % 12)));
                auto *p1 = new PortState();
                auto *p2 = new PortState();
                PortState *old = nullptr;
                {
                    std::lock_guard<std::mutex> guard(writerLock);
                    ASSERT_TRUE(table.attach(client, nullptr));
                    ASSERT_TRUE(table.registerPort(client, p1, old));
                    if (old)
                        table.drainPreviousSnapshot();
                    ASSERT_TRUE(table.setEnabled(client, 0x1234, static_cast<uint64_t>(iter)));
                }
                if (old) {
                    old->alive.store(false, std::memory_order_release);
                    delete old;
                }
                {
                    std::lock_guard<std::mutex> guard(writerLock);
                    ASSERT_TRUE(table.registerPort(client, p2, old));
                    if (old)
                        table.drainPreviousSnapshot();
                }
                if (old) {
                    old->alive.store(false, std::memory_order_release);
                    delete old;
                }
                {
                    std::lock_guard<std::mutex> guard(writerLock);
                    (void)table.detach(client, old);
                    if (old)
                        table.drainPreviousSnapshot();
                }
                if (old) {
                    old->alive.store(false, std::memory_order_release);
                    delete old;
                }
            }
        });
    }

    for (auto &t : writers)
        t.join();
    stop.store(true, std::memory_order_release);
    for (auto &t : readers)
        t.join();
    EXPECT_FALSE(table.anyReady());
    EXPECT_FALSE(table.hasActiveReaders());
}

TEST(LandscapeRunSource, ReevaluatesModeOnStartAndFrameEndWhenVideoIsPaused)
{
    const std::string src = SourceText("../SwitchLandscapeRunDisplay.h");
    const CodeText start = Block(src, "int landscapeRunStart(");
    EXPECT_TRUE(start.has("landscapeRunReevaluate();"));
    const CodeText fe = Block(src, "void landscapeRunFrameEnd()");
    EXPECT_TRUE(fe.has("landscapeRunReevaluate();"));
    const CodeText reeval = Block(src, "void landscapeRunReevaluate()");
    EXPECT_TRUE(reeval.has("planeLandscapeDecide(roles, width, height, d)"));
}

TEST(AsyncPresentDisplaySource, WarmFastPathAndFailureCancelHoldInvariants)
{
    const std::string asyncSrc = SourceText("../SwitchAsyncPresentDisplay.h");
    const CodeText warm = Block(asyncSrc, "bool tryWarmDirectPresent(");
    EXPECT_TRUE(warm.has("slotWorkerPending"));
    EXPECT_TRUE(warm.has("warmDirectSlot("));
    EXPECT_TRUE(
        warm.has("offerDirect(request, surface, memory, stride, allocation, width, height, tiled, kickAt, false, "
                 "&mapNeeded)"));
    const CodeText failed = Block(asyncSrc, "void handleAsyncOfferFailed(");
    EXPECT_TRUE(failed.before("untakeOffer(request);", "cancelAsyncPreparing();"));
    const CodeText dispatch = Block(asyncSrc, "bool dispatchPreparedResult()");
    EXPECT_TRUE(dispatch.has("res.directVisible || directSlotVisible(res.directEntry)"));
    EXPECT_TRUE(dispatch.has("pipelined && asyncPresent->preparedResult.directAllowed"));
    EXPECT_TRUE(dispatch.has("ScopedAsyncResultRefs resGuard{res};"));
    EXPECT_FALSE(dispatch.has("releaseAsyncResultRefs(res);"));
    const CodeText pipeline = Block(asyncSrc, "void tryPipelineNextSwap()");
    EXPECT_TRUE(pipeline.has("presentNotDue(request, true)"));
    EXPECT_TRUE(pipeline.has("warmDirectSlot("));
    EXPECT_TRUE(pipeline.has("pinnedDirectSlot("));
    const CodeText cancel = Block(asyncSrc, "void cancelAsyncPreparing()");
    EXPECT_TRUE(cancel.has("drainStaleResults();"));
    const CodeText drainWorker = Block(asyncSrc, "void drainPresentWorker()");
    EXPECT_TRUE(drainWorker.has("drainStaleResults();"));
    const CodeText stale = Block(asyncSrc, "void drainStaleResults()");
    EXPECT_TRUE(stale.has("AsyncPresentResult::kOfferFailed"));
    EXPECT_TRUE(stale.has("handleAsyncOfferFailed("));
    const CodeText idleRelease = Block(asyncSrc, "void scheduleIdleDirectReadRelease()");
    EXPECT_TRUE(idleRelease.before("publishDirectSlotPins();", "releaseIdleDirectReadsWorker();"));
    EXPECT_TRUE(idleRelease.has("slotWorkerPending"));
    const CodeText workerRun = Block(asyncSrc, "void presentWorkerRun()");
    EXPECT_TRUE(workerRun.before("work.kind == AsyncPresentWork::kOffer", "releaseIdleDirectReadsWorker();"));
}

}  // namespace
