// SPDX-License-Identifier: BSD-2-Clause-Patent
// 24B119 IOMobileFramebufferRelbufInfo (notification type 7, EnableNotifications selector 72): delivers each retired
// swap's swapId and mach_absolute_time latch timestamp via sendAsyncResult64WithOptions(..., kIOUserNotifyOptionCanDrop)
// so QuartzCore's IOMFBDisplay satisfies swap_wait immediately without polling and stays synchronized with DC A
// frame-end retirement.
#pragma once
#include <stddef.h>
#include <stdint.h>

namespace switch_relbuf_info {

constexpr uint32_t kNotificationType = 7;
constexpr uint32_t kEnableNotificationsSelector = 72;
constexpr uint32_t kPayloadWords = 5;
constexpr unsigned kMaxClients = 32;

inline void packPayload(uint32_t swapId, uint64_t time1, uint64_t time2, uint64_t out[kPayloadWords])
{
    out[0] = swapId;
    out[1] = static_cast<uint32_t>(time1);
    out[2] = static_cast<uint32_t>(time1 >> 32);
    out[3] = static_cast<uint32_t>(time2);
    out[4] = static_cast<uint32_t>(time2 >> 32);
}

inline bool isNotificationCall(uint32_t selector, const uint64_t *scalarInput, uint32_t scalarInputCount)
{
    return selector == kEnableNotificationsSelector && scalarInput && scalarInputCount >= 3 &&
           scalarInput[2] == kNotificationType;
}

template <typename ClientPtr, typename Port, typename TaskPtr> struct Table {
    struct Entry {
        ClientPtr client = nullptr;
        TaskPtr task = nullptr;
        Port port = Port{};
        uint64_t callback = 0;
        uint64_t refCon = 0;
        bool enabled = false;
    };

    struct ReadyEntry {
        Port port = Port{};
        uint64_t callback = 0;
        uint64_t refCon = 0;
        TaskPtr task = nullptr;
    };

    struct ReadySnapshot {
        ReadyEntry entries[kMaxClients] = {};
        unsigned count = 0;
    };

    Entry entries[kMaxClients] = {};
    ReadySnapshot snapshots[2] = {};
    uint32_t activeSnapshot = 0;
    uint32_t readyCount = 0;
    uint32_t snapshotReaders[2] = {};

    static void pauseWait()
    {
#if defined(__aarch64__)
        __asm__ volatile("yield" ::: "memory");
#else
        __asm__ volatile("" ::: "memory");
#endif
    }

    void publishSnapshot()
    {
        const uint32_t next = 1u - __atomic_load_n(&activeSnapshot, __ATOMIC_RELAXED);
        while (__atomic_load_n(&snapshotReaders[next], __ATOMIC_SEQ_CST) != 0u)
            pauseWait();
        ReadySnapshot &dst = snapshots[next];
        unsigned n = 0;
        for (const Entry &e : entries) {
            if (e.client && e.enabled && e.port != Port{} && e.callback)
                dst.entries[n++] = {e.port, e.callback, e.refCon, e.task};
        }
        dst.count = n;
        __atomic_store_n(&activeSnapshot, next, __ATOMIC_SEQ_CST);
        __atomic_store_n(&readyCount, n, __ATOMIC_RELEASE);
    }

    Entry *find(ClientPtr client)
    {
        if (!client)
            return nullptr;
        for (Entry &e : entries) {
            if (e.client == client)
                return &e;
        }
        return nullptr;
    }

    bool attach(ClientPtr client, TaskPtr task)
    {
        if (!client)
            return false;
        if (Entry *existing = find(client)) {
            existing->task = task;
            publishSnapshot();
            return true;
        }
        for (Entry &e : entries) {
            if (!e.client) {
                e = {};
                e.client = client;
                e.task = task;
                publishSnapshot();
                return true;
            }
        }
        return false;
    }

    bool registerPort(ClientPtr client, Port port, Port &replacedPort)
    {
        replacedPort = Port{};
        Entry *e = find(client);
        if (!e)
            return false;
        replacedPort = e->port;
        e->port = port;
        if (port == Port{})
            e->enabled = false;
        publishSnapshot();
        return true;
    }

    bool setEnabled(ClientPtr client, uint64_t callback, uint64_t refCon)
    {
        Entry *e = find(client);
        if (!e)
            return false;
        if (callback) {
            e->callback = callback;
            e->refCon = refCon;
            e->enabled = true;
        } else {
            e->callback = 0;
            e->refCon = 0;
            e->enabled = false;
        }
        publishSnapshot();
        return true;
    }

    bool detach(ClientPtr client, Port &ownedPort)
    {
        ownedPort = Port{};
        Entry *e = find(client);
        if (!e)
            return false;
        ownedPort = e->port;
        *e = {};
        publishSnapshot();
        return true;
    }

    bool anyReady() const
    {
        return __atomic_load_n(&readyCount, __ATOMIC_ACQUIRE) != 0u;
    }

    // Lock-free reader path: pins the active snapshot epoch so concurrent writers never overwrite it or release a
    // detached/replaced Mach notification port while delivery is in flight.
    template <typename Fn> unsigned forEachReady(Fn &&fn)
    {
        uint32_t idx = 0;
        for (;;) {
            idx = __atomic_load_n(&activeSnapshot, __ATOMIC_ACQUIRE);
            __atomic_fetch_add(&snapshotReaders[idx], 1u, __ATOMIC_SEQ_CST);
            if (__atomic_load_n(&activeSnapshot, __ATOMIC_SEQ_CST) == idx)
                break;
            __atomic_fetch_sub(&snapshotReaders[idx], 1u, __ATOMIC_RELEASE);
        }
        const ReadySnapshot &snap = snapshots[idx];
        const unsigned count = snap.count;
        for (unsigned i = 0; i < count; ++i) {
            const ReadyEntry &e = snap.entries[i];
            fn(e.port, e.callback, e.refCon, e.task);
        }
        __atomic_fetch_sub(&snapshotReaders[idx], 1u, __ATOMIC_RELEASE);
        return count;
    }

    bool hasActiveReaders() const
    {
        return __atomic_load_n(&snapshotReaders[0], __ATOMIC_SEQ_CST) != 0u ||
               __atomic_load_n(&snapshotReaders[1], __ATOMIC_SEQ_CST) != 0u;
    }

    // Caller holds the writer lock after mutating/publishing: drains readers on the previous snapshot before
    // unlocking and releasing a replaced or detached Mach notification port.
    void drainPreviousSnapshot() const
    {
        const uint32_t prev = 1u - __atomic_load_n(&activeSnapshot, __ATOMIC_RELAXED);
        while (__atomic_load_n(&snapshotReaders[prev], __ATOMIC_SEQ_CST) != 0u)
            pauseWait();
    }
};

}  // namespace switch_relbuf_info
