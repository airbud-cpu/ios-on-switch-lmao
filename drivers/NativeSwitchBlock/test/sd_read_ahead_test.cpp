// SwitchSdReadAhead.h against a model of the card and the queue: every read answered from the buffer is checked against
// what the card holds once every write queued before that read has run.
#include <gtest/gtest.h>

#include <cstdint>
#include <deque>
#include <functional>
#include <random>
#include <vector>

#include "../SwitchSdReadAhead.h"

namespace {

constexpr uint64_t kFirst = 32768;  // the partition's first sector
constexpr uint64_t kSectors = 8192;
constexpr uint64_t kEnd = kFirst + kSectors;
constexpr uint32_t kRead = 16;  // 8 KiB, what the FAT walk reads

// The queue is run first in, first out, which is one of the orders the real one allows (it never lets a request pass a
// write it overlaps). A sector's value is the number of the write that last wrote it, and until one has, a value of
// its own: bytes from the wrong place are wrong bytes.
struct Model {
    Model()
    {
        for (uint32_t i = 0; i < kSectors; ++i)
            card[i] = queued[i] = 0x40000000u + i;
    }

    SwitchSdReadAhead ahead;
    std::vector<uint32_t> card = std::vector<uint32_t>(kSectors);
    std::vector<uint32_t> queued = std::vector<uint32_t>(kSectors);  // the card once every queued write has run
    std::vector<uint32_t> buffer = std::vector<uint32_t>(kSwitchSdAheadSectors);
    uint32_t lastWrite = 0;

    struct Request {
        bool write, fill;
        uint64_t at;
        uint32_t n;
        uint32_t version;
        std::vector<uint32_t> expected;  // a read: what it must return
    };

    std::deque<Request> queue;
    Request held = {};  // the read a fill was made from

    bool locked = false;
    std::function<void()> duringCopy;  // run once, while a read's bytes are being copied out of the buffer
    std::function<void()> afterFill;   // run once, as a fill's completion drops the lock with the buffer handed on
    bool present = true;
    bool refuseSubmits = false;
    bool failFills = false;
    unsigned commands = 0, fromBuffer = 0, wrong = 0, failed = 0, completed = 0;

    std::vector<uint32_t> expect(uint64_t at, uint32_t n) const
    {
        return {queued.begin() + static_cast<long>(at - kFirst), queued.begin() + static_cast<long>(at - kFirst + n)};
    }

    void complete(const Request &read, const std::vector<uint32_t> &got, bool ok)
    {
        EXPECT_FALSE(locked);
        ++completed;
        if (!ok)
            ++failed;
        else if (got != read.expected)
            ++wrong;
    }

    struct ReadOps {
        Model &m;
        Request read;
        std::vector<uint32_t> got;

        void lock()
        {
            EXPECT_FALSE(m.locked);
            m.locked = true;
        }

        void unlock()
        {
            EXPECT_TRUE(m.locked);
            m.locked = false;
        }

        bool usable() const
        {
            EXPECT_TRUE(m.locked);
            return m.present;
        }

        bool copyOut(uint64_t from, uint32_t bytes)
        {
            EXPECT_FALSE(m.locked);
            if (m.duringCopy) {
                const std::function<void()> then = m.duringCopy;
                m.duringCopy = nullptr;
                then();
            }
            got.assign(m.buffer.begin() + static_cast<long>(from / 512),
                       m.buffer.begin() + static_cast<long>((from + bytes) / 512));
            return true;
        }

        void answered(bool copied)
        {
            ++m.fromBuffer;
            m.complete(read, got, copied);
        }

        void hold()
        {
            EXPECT_TRUE(m.locked);
            m.held = read;
        }

        bool submitFill(uint32_t sectors)
        {
            EXPECT_FALSE(m.locked);
            if (m.refuseSubmits)
                return false;
            m.queue.push_back({false, true, read.at, sectors, 0, {}});
            return true;
        }

        void unhold()
        {}
    };

    struct FilledOps {
        Model &m;
        std::vector<uint32_t> got;

        Request takeFill() const
        {
            return m.held;
        }

        bool submitAlone(const Request &read)
        {
            EXPECT_FALSE(m.locked);
            if (m.refuseSubmits)
                return false;
            m.queue.push_back(read);
            return true;
        }

        void lock()
        {
            EXPECT_FALSE(m.locked);
            m.locked = true;
        }

        void unlock()
        {
            m.locked = false;
            if (m.afterFill) {
                const std::function<void()> then = m.afterFill;
                m.afterFill = nullptr;
                then();
            }
        }

        bool copyFill(const Request &read)
        {
            EXPECT_FALSE(m.locked);
            got.assign(m.buffer.begin(), m.buffer.begin() + read.n);
            return true;
        }

        void answerFill(const Request &read, bool copied)
        {
            m.complete(read, got, copied);
        }
    };

    // doAsyncReadWrite for a read of the partition.
    SwitchSdAheadRead read(uint64_t at, uint32_t n)
    {
        const Request request = {false, false, at, n, 0, expect(at, n)};
        const SwitchSdAheadRead how = switchSdAheadRead(ahead, at, n, kEnd, ReadOps{*this, request, {}});
        if (how == SwitchSdAheadRead::kAlone)
            queue.push_back(request);
        return how;
    }

    // enqueueLocked for a write to the partition.
    void write(uint64_t at, uint32_t n)
    {
        ++lastWrite;
        for (uint32_t i = 0; i < n; ++i)
            queued[at - kFirst + i] = lastWrite;
        queue.push_back({true, false, at, n, lastWrite, {}});
        ahead.end();
    }

    // The worker: every queued request, in order.
    void run()
    {
        while (!queue.empty()) {
            const Request r = queue.front();
            queue.pop_front();
            ++commands;
            if (r.write) {
                for (uint32_t i = 0; i < r.n; ++i)
                    card[r.at - kFirst + i] = r.version;
            } else if (r.fill) {
                const bool ok = !failFills;
                if (ok)
                    std::copy_n(card.begin() + static_cast<long>(r.at - kFirst), r.n, buffer.begin());
                switchSdAheadFilled(ahead, ok, FilledOps{*this, {}});
            } else {
                complete(r,
                         {card.begin() + static_cast<long>(r.at - kFirst),
                          card.begin() + static_cast<long>(r.at - kFirst + r.n)},
                         true);
            }
        }
    }

    // syncLocked, as suspend() runs it: every queued write, and what is queued ahead of the last of them.
    void sync()
    {
        size_t through = 0;
        for (size_t i = 0; i < queue.size(); ++i) {
            if (queue[i].write)
                through = i + 1;
        }
        std::deque<Request> later(queue.begin() + static_cast<long>(through), queue.end());
        queue.resize(through);
        run();
        queue = later;
    }

    // drainQueueLocked: stop and shutdown fail what is queued.
    void drain()
    {
        ahead.end();
        while (!queue.empty()) {
            const Request r = queue.front();
            queue.pop_front();
            if (r.fill)
                switchSdAheadFilled(ahead, false, FilledOps{*this, {}});
            else if (!r.write)
                complete(r, {}, false);
        }
    }

    // The card in another machine while this one sleeps.
    void editElsewhere(uint64_t at, uint32_t n)
    {
        ++lastWrite;
        for (uint32_t i = 0; i < n; ++i)
            card[at - kFirst + i] = queued[at - kFirst + i] = lastWrite;
    }

    // Sequential reads from `at` until one has been answered from the buffer; the sector after the last.
    uint64_t walkUntilBuffered(uint64_t at)
    {
        const unsigned before = fromBuffer;
        while (fromBuffer == before && at + kRead <= kEnd) {
            read(at, kRead);
            run();
            at += kRead;
        }
        EXPECT_GT(fromBuffer, before);
        return at;
    }
};

}  // namespace

TEST(SdReadAhead, ARunOfSequentialReadsFillsTheBuffer)
{
    Model m;
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        EXPECT_EQ(m.read(kFirst + i * kRead, kRead), SwitchSdAheadRead::kAlone);
    EXPECT_EQ(m.read(kFirst + kSwitchSdAheadRun * kRead, kRead), SwitchSdAheadRead::kQueued);
    EXPECT_EQ(m.ahead.state, SwitchSdAheadState::kFilling);
    m.run();
    EXPECT_EQ(m.ahead.state, SwitchSdAheadState::kValid);
    EXPECT_EQ(m.read(kFirst + (kSwitchSdAheadRun + 1) * kRead, kRead), SwitchSdAheadRead::kAnswered);
    EXPECT_EQ(m.wrong + m.failed, 0u);
}

// The FAT walk: after the reads that set the run, every 32 reads cost one command.
TEST(SdReadAhead, AWalkCostsOneCommandInThirtyTwo)
{
    Model m;
    const unsigned reads = kSwitchSdAheadRun + 10 * (kSwitchSdAheadSectors / kRead);
    for (unsigned i = 0; i < reads; ++i) {
        m.read(kFirst + i * kRead, kRead);
        m.run();
    }
    EXPECT_EQ(m.commands, kSwitchSdAheadRun + 10u);
    EXPECT_EQ(m.completed, reads);
    EXPECT_EQ(m.wrong + m.failed, 0u);
}

TEST(SdReadAhead, AReadElsewhereStartsTheRunAgain)
{
    Model m;
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        m.read(kFirst + i * kRead, kRead);
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        EXPECT_EQ(m.read(kFirst + 4000 + i * kRead, kRead), SwitchSdAheadRead::kAlone);
    EXPECT_EQ(m.read(kFirst + 4000 + kSwitchSdAheadRun * kRead, kRead), SwitchSdAheadRead::kQueued);
}

// Capture 34's directory records: one sector, the next four, then a jump. The queue already merges the four; a fill
// there reads 256 KiB to answer 1 KiB.
TEST(SdReadAhead, DirectoryRecordsNeverFill)
{
    Model m;
    for (uint64_t record = kFirst; record + 5 <= kEnd; record += 640) {
        for (uint32_t i = 0; i < 5; ++i)
            EXPECT_EQ(m.read(record + i, 1), SwitchSdAheadRead::kAlone);
    }
}

TEST(SdReadAhead, ALargeReadIsNeverExtended)
{
    Model m;
    const uint32_t large = kSwitchSdAheadMaxRead + 8;
    for (unsigned i = 0; i < kSwitchSdAheadRun + 4; ++i)
        EXPECT_EQ(m.read(kFirst + i * large, large), SwitchSdAheadRead::kAlone);
    EXPECT_EQ(m.read(kFirst + (kSwitchSdAheadRun + 4) * large, kSwitchSdAheadMaxRead), SwitchSdAheadRead::kAlone);
    EXPECT_EQ(m.ahead.run, 0u);
}

TEST(SdReadAhead, AFillStopsAtThePartitionsEnd)
{
    Model m;
    const uint64_t last = kEnd - 3 * kRead;
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        m.read(last - (kSwitchSdAheadRun - i) * kRead, kRead);
    EXPECT_EQ(m.read(last, kRead), SwitchSdAheadRead::kQueued);
    EXPECT_EQ(m.queue.back().n, 3 * kRead);
}

TEST(SdReadAhead, OneFillAtATimeAndNothingAnsweredWhileItFills)
{
    Model m;
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        m.read(kFirst + i * kRead, kRead);
    const uint64_t at = kFirst + kSwitchSdAheadRun * kRead;
    ASSERT_EQ(m.read(at, kRead), SwitchSdAheadRead::kQueued);
    EXPECT_EQ(m.read(at + kRead, kRead), SwitchSdAheadRead::kAlone);
    EXPECT_EQ(m.read(at + 2 * kRead, kRead), SwitchSdAheadRead::kAlone);
    m.run();
    EXPECT_EQ(m.read(at + 3 * kRead, kRead), SwitchSdAheadRead::kAnswered);
    EXPECT_EQ(m.wrong + m.failed, 0u);
}

TEST(SdReadAhead, TheBufferAnswersOnlyWhatLiesWhollyInsideIt)
{
    Model m;
    const uint64_t next = m.walkUntilBuffered(kFirst);
    const uint64_t last = m.ahead.lba + m.ahead.sectors - kRead;
    EXPECT_EQ(m.read(last, kRead), SwitchSdAheadRead::kAnswered);
    EXPECT_EQ(m.read(last + 1, kRead), SwitchSdAheadRead::kAlone);
    EXPECT_EQ(m.read(m.ahead.lba - 1, kRead), SwitchSdAheadRead::kAlone);
    (void)next;
}

// A write queued before the fill is on the card before the fill reads it.
TEST(SdReadAhead, AWriteQueuedBeforeTheFillIsInItsBytes)
{
    Model m;
    const uint64_t at = kFirst + kSwitchSdAheadRun * kRead;
    m.write(at + kRead, kRead);
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        m.read(kFirst + i * kRead, kRead);
    ASSERT_EQ(m.read(at, kRead), SwitchSdAheadRead::kQueued);
    ASSERT_TRUE(m.queue.front().write);
    m.run();
    EXPECT_EQ(m.read(at + kRead, kRead), SwitchSdAheadRead::kAnswered);
    EXPECT_EQ(m.wrong + m.failed, 0u);
}

// A write queued behind the fill runs after it: the fill's bytes are right for the read it was made from, which was
// queued first, and for nobody after.
TEST(SdReadAhead, AWriteQueuedWhileTheFillWaitsLeavesNothingToAnswerFrom)
{
    Model m;
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        m.read(kFirst + i * kRead, kRead);
    const uint64_t at = kFirst + kSwitchSdAheadRun * kRead;
    ASSERT_EQ(m.read(at, kRead), SwitchSdAheadRead::kQueued);
    m.write(at, 2 * kRead);
    EXPECT_EQ(m.ahead.state, SwitchSdAheadState::kFillingDead);
    m.run();
    EXPECT_EQ(m.ahead.state, SwitchSdAheadState::kEmpty);
    EXPECT_EQ(m.read(at + kRead, kRead), SwitchSdAheadRead::kAlone);
    m.run();
    EXPECT_EQ(m.wrong + m.failed, 0u);
}

TEST(SdReadAhead, AnyWriteToThePartitionEndsTheBuffer)
{
    Model m;
    const uint64_t next = m.walkUntilBuffered(kFirst);
    m.write(kEnd - kRead, kRead);
    EXPECT_EQ(m.read(next, kRead), SwitchSdAheadRead::kAlone);
    m.run();
    EXPECT_EQ(m.wrong + m.failed, 0u);
}

// The card may spend the sleep in another machine. Wake hooks run with every core up, so a read can arrive while the
// driver is still bringing the card back.
TEST(SdReadAhead, NothingFromBeforeASleepAnswersAfterIt)
{
    Model m;
    const uint64_t next = m.walkUntilBuffered(kFirst);
    m.ahead.sleep();
    m.editElsewhere(next, 4 * kRead);
    EXPECT_EQ(m.read(next, kRead), SwitchSdAheadRead::kAlone);
    EXPECT_EQ(m.read(next + kRead, kRead), SwitchSdAheadRead::kAlone);
    m.ahead.wake();
    EXPECT_EQ(m.read(next + 2 * kRead, kRead), SwitchSdAheadRead::kAlone);
    m.run();
    EXPECT_EQ(m.completed - m.fromBuffer, kSwitchSdAheadRun + 4u);
    EXPECT_EQ(m.wrong + m.failed, 0u);
}

// A fill still queued when the card goes to sleep runs after the wake and reads the card as it is then. Its bytes are
// right for its own read; the buffer stays ended.
TEST(SdReadAhead, AFillThatSleptInTheQueueAnswersOnlyItsOwnRead)
{
    Model m;
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        m.read(kFirst + i * kRead, kRead);
    m.run();
    const uint64_t at = kFirst + kSwitchSdAheadRun * kRead;
    ASSERT_EQ(m.read(at, kRead), SwitchSdAheadRead::kQueued);
    m.ahead.sleep();
    m.editElsewhere(at, 4 * kRead);
    m.held.expected = m.expect(at, kRead);
    m.ahead.wake();
    m.run();
    EXPECT_EQ(m.ahead.state, SwitchSdAheadState::kEmpty);
    EXPECT_EQ(m.read(at + kRead, kRead), SwitchSdAheadRead::kAlone);
    m.run();
    EXPECT_EQ(m.wrong + m.failed, 0u);
}

TEST(SdReadAhead, NoFillStartsWhileTheCardSleeps)
{
    Model m;
    m.ahead.sleep();
    for (unsigned i = 0; i <= kSwitchSdAheadRun + 2; ++i)
        EXPECT_EQ(m.read(kFirst + i * kRead, kRead), SwitchSdAheadRead::kAlone);
}

// Stop and shutdown fail everything queued, a fill among it.
TEST(SdReadAhead, ADrainedQueueEndsTheBufferAndFailsTheFillsRead)
{
    Model m;
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        m.read(kFirst + i * kRead, kRead);
    m.run();
    ASSERT_EQ(m.read(kFirst + kSwitchSdAheadRun * kRead, kRead), SwitchSdAheadRead::kQueued);
    m.drain();
    EXPECT_EQ(m.ahead.state, SwitchSdAheadState::kEmpty);
    EXPECT_EQ(m.failed, 1u);

    Model valid;
    const uint64_t next = valid.walkUntilBuffered(kFirst);
    valid.drain();
    EXPECT_EQ(valid.read(next, kRead), SwitchSdAheadRead::kAlone);
}

// verifyFilesCard: the partition no longer matches what the boot found.
TEST(SdReadAhead, AnOfflinePartitionIsNeverAnsweredFromTheBuffer)
{
    Model m;
    const uint64_t next = m.walkUntilBuffered(kFirst);
    m.ahead.end();
    m.present = false;
    EXPECT_EQ(m.read(next, kRead), SwitchSdAheadRead::kAlone);
    m.present = true;
    EXPECT_EQ(m.read(next + kRead, kRead), SwitchSdAheadRead::kAlone);
}

// A walk that writes every few reads: each write ends the buffer, and a fill straight after each would read 256 KiB
// for the two or three reads before the next.
TEST(SdReadAhead, AWriteStartsTheRunAgain)
{
    Model m;
    uint64_t at = m.walkUntilBuffered(kFirst);
    const unsigned before = m.commands;
    for (unsigned i = 0; i < 30; ++i) {
        if (i % 3 == 0)
            m.write(kEnd - kRead, kRead);
        EXPECT_EQ(m.read(at, kRead), SwitchSdAheadRead::kAlone);
        at += kRead;
        m.run();
    }
    EXPECT_EQ(m.commands - before, 40u);
    EXPECT_EQ(m.wrong + m.failed, 0u);
}

// The buffer's memory is freed after released(): not under a read that is still copying out of it.
TEST(SdReadAhead, ABufferIsNotReleasedUnderACopy)
{
    Model m;
    const uint64_t next = m.walkUntilBuffered(kFirst);
    bool released = true;
    m.duringCopy = [&] {
        released = m.ahead.released();
        EXPECT_EQ(m.ahead.state, SwitchSdAheadState::kValid);
    };
    EXPECT_EQ(m.read(next, kRead), SwitchSdAheadRead::kAnswered);
    EXPECT_FALSE(released);
    EXPECT_TRUE(m.ahead.released());
    EXPECT_EQ(m.wrong + m.failed, 0u);
}

TEST(SdReadAhead, AReleasedBufferAnswersNothingAndTheRunStartsAgain)
{
    Model m;
    const uint64_t next = m.walkUntilBuffered(kFirst);
    EXPECT_TRUE(m.ahead.released());
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        EXPECT_EQ(m.read(next + i * kRead, kRead), SwitchSdAheadRead::kAlone);
    EXPECT_EQ(m.read(next + kSwitchSdAheadRun * kRead, kRead), SwitchSdAheadRead::kQueued);
}

// The copy runs outside the queue's lock, which every page-in's submit and every pick of the worker take. So others
// run meanwhile: a write that ends the buffer, and a reader far enough into a run to ask for a fill, which would put
// the card's DMA on the bytes being copied.
TEST(SdReadAhead, NoFillStartsOverBytesBeingCopiedOut)
{
    Model m;
    const uint64_t next = m.walkUntilBuffered(kFirst);
    const uint64_t elsewhere = kFirst + 4000;
    unsigned fills = 0;
    m.duringCopy = [&] {
        m.write(next, kRead);
        for (unsigned i = 0; i <= kSwitchSdAheadRun; ++i)
            fills += m.read(elsewhere + i * kRead, kRead) == SwitchSdAheadRead::kQueued;
        m.run();
    };
    EXPECT_EQ(m.read(next, kRead), SwitchSdAheadRead::kAnswered);
    EXPECT_EQ(fills, 0u);
    EXPECT_EQ(m.ahead.pins, 0u);
    EXPECT_EQ(m.wrong + m.failed, 0u);
    EXPECT_EQ(m.read(elsewhere + (kSwitchSdAheadRun + 1) * kRead, kRead), SwitchSdAheadRead::kQueued);
}

// The moment a fill's completion hands the buffer on, another thread's read can be at the buffer's end with a run
// behind it, and its fill takes the place of the one just ended while the first fill's read is still to be completed.
TEST(SdReadAhead, AFillStartedAsTheLastEndsDoesNotTakeItsRead)
{
    Model m;
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        m.read(kFirst + i * kRead, kRead);
    const uint64_t at = kFirst + kSwitchSdAheadRun * kRead;
    ASSERT_EQ(m.read(at, kRead), SwitchSdAheadRead::kQueued);
    for (uint64_t next = at + kRead; next < at + kSwitchSdAheadSectors; next += kRead)
        ASSERT_EQ(m.read(next, kRead), SwitchSdAheadRead::kAlone);
    const unsigned reads = kSwitchSdAheadRun + kSwitchSdAheadSectors / kRead + 1;
    m.afterFill = [&] {
        EXPECT_EQ(m.read(at + kSwitchSdAheadSectors, kRead), SwitchSdAheadRead::kQueued);
    };
    m.run();
    EXPECT_EQ(m.completed, reads);
    EXPECT_EQ(m.wrong + m.failed, 0u);
}

// A fill reads 256 KiB for a read that asked for 8: an error anywhere in it is not that read's. It goes to the card
// again by itself, and only an error of its own fails it.
TEST(SdReadAhead, AFailedFillSendsItsReadToTheCardAlone)
{
    Model m;
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        m.read(kFirst + i * kRead, kRead);
    m.run();
    const unsigned before = m.commands;
    m.failFills = true;
    ASSERT_EQ(m.read(kFirst + kSwitchSdAheadRun * kRead, kRead), SwitchSdAheadRead::kQueued);
    m.run();
    EXPECT_EQ(m.commands - before, 2u);
    EXPECT_EQ(m.completed, kSwitchSdAheadRun + 1);
    EXPECT_EQ(m.ahead.state, SwitchSdAheadState::kEmpty);
    EXPECT_EQ(m.wrong + m.failed, 0u);
}

// The next read of the run would otherwise send the same 256 KiB command straight back at whatever failed.
TEST(SdReadAhead, AFailedFillStartsTheRunAgain)
{
    Model m;
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        m.read(kFirst + i * kRead, kRead);
    m.failFills = true;
    const uint64_t at = kFirst + kSwitchSdAheadRun * kRead;
    ASSERT_EQ(m.read(at, kRead), SwitchSdAheadRead::kQueued);
    m.run();
    for (unsigned i = 1; i < kSwitchSdAheadRun; ++i)
        EXPECT_EQ(m.read(at + i * kRead, kRead), SwitchSdAheadRead::kAlone);
    EXPECT_EQ(m.read(at + kSwitchSdAheadRun * kRead, kRead), SwitchSdAheadRead::kQueued);
}

// The same after a stop or shutdown, where the queue takes nothing more: the read fails with the fill.
TEST(SdReadAhead, AFailedFillWhoseReadIsRefusedFailsIt)
{
    Model m;
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        m.read(kFirst + i * kRead, kRead);
    m.run();
    ASSERT_EQ(m.read(kFirst + kSwitchSdAheadRun * kRead, kRead), SwitchSdAheadRead::kQueued);
    m.refuseSubmits = true;
    m.drain();
    EXPECT_EQ(m.failed, 1u);
    EXPECT_EQ(m.completed, kSwitchSdAheadRun + 1);
}

TEST(SdReadAhead, ARefusedFillLeavesTheReadToGoAlone)
{
    Model m;
    for (unsigned i = 0; i < kSwitchSdAheadRun; ++i)
        m.read(kFirst + i * kRead, kRead);
    m.refuseSubmits = true;
    EXPECT_EQ(m.read(kFirst + kSwitchSdAheadRun * kRead, kRead), SwitchSdAheadRead::kAlone);
    EXPECT_EQ(m.ahead.state, SwitchSdAheadState::kEmpty);
    m.refuseSubmits = false;
    m.run();
    EXPECT_EQ(m.wrong + m.failed, 0u);
}

// Reads, writes, sleeps with the card edited elsewhere, and the worker running or not, in a random order: whatever the
// buffer answers is what the card holds for that read.
TEST(SdReadAhead, NoOrderOfEventsMakesTheBufferAnswerWrongly)
{
    for (uint64_t seed = 1; seed <= 40; ++seed) {
        Model m;
        std::mt19937_64 random(seed);
        uint64_t at = kFirst;
        for (unsigned step = 0; step < 3000; ++step) {
            const unsigned what = static_cast<unsigned>(random() % 100);
            if (what < 80) {
                if (at + kRead > kEnd)
                    at = kFirst;
                m.read(at, kRead);
                at += kRead;
            } else if (what < 81) {
                at = kFirst + random() % (kSectors - 2 * kSwitchSdAheadSectors);
            } else if (what < 83) {
                m.write(kFirst + random() % (kSectors - 64), 1 + static_cast<uint32_t>(random() % 64));
            } else if (what < 84) {
                m.sync();
                m.ahead.sleep();
                if (random() % 2)
                    m.editElsewhere(kFirst + random() % (kSectors - 512), 512);
                for (Model::Request &r : m.queue) {
                    if (!r.write && !r.fill)
                        r.expected = m.expect(r.at, r.n);
                }
                if (m.ahead.filling())
                    m.held.expected = m.expect(m.held.at, m.held.n);
                if (random() % 2)
                    m.read(at, kRead);
                m.ahead.wake();
            } else {
                m.run();
            }
        }
        m.run();
        EXPECT_EQ(m.wrong, 0u) << "seed " << seed;
        EXPECT_EQ(m.failed, 0u) << "seed " << seed;
        EXPECT_GT(m.fromBuffer, 100u) << "seed " << seed;
    }
}
