// SPDX-License-Identifier: BSD-2-Clause-Patent
// The iOS root kept as files on the card's FAT32 volume (/IOS/DISK.000, .001, ...) instead of a partition: their
// clusters, in file order, are one disk. Cards whose FAT32 volume fills everything but the emuMMC partition have no room
// for a partition of their own, and repartitioning would risk what is already on them.
#pragma once

#include <stddef.h>
#include <stdint.h>

constexpr uint32_t kSwitchSdFileDiskMaxFiles = 64;
constexpr uint32_t kSwitchSdFileDiskMaxRuns = 4096;

// `sectors` card sectors from `card`, holding the disk's sectors from `disk`.
struct SwitchSdRun {
    uint64_t disk = 0, card = 0, sectors = 0;
};

struct SwitchSdFileDisk {
    SwitchSdRun runs[kSwitchSdFileDiskMaxRuns];
    uint32_t count = 0;
    uint64_t sectors = 0, lowest = UINT64_MAX, highest = 0;

    bool present() const { return count != 0; }

    // Appends `n` sectors at card sector `card` to the end of the disk. Physically adjacent pieces, also across files,
    // join one run.
    bool append(uint64_t card, uint64_t n)
    {
        if (!n)
            return true;
        SwitchSdRun *last = count ? &runs[count - 1] : nullptr;
        if (last && last->card + last->sectors == card) {
            last->sectors += n;
        } else {
            if (count == kSwitchSdFileDiskMaxRuns)
                return false;
            runs[count++] = {sectors, card, n};
        }
        sectors += n;
        lowest = card < lowest ? card : lowest;
        highest = card + n > highest ? card + n : highest;
        return true;
    }

    // The run holding disk sector `lba` (binary search); nullptr past the end.
    const SwitchSdRun *find(uint64_t lba) const
    {
        uint32_t lo = 0, hi = count;
        while (lo < hi) {
            const uint32_t mid = lo + (hi - lo) / 2;
            if (runs[mid].disk + runs[mid].sectors <= lba)
                lo = mid + 1;
            else
                hi = mid;
        }
        return lo < count && runs[lo].disk <= lba ? &runs[lo] : nullptr;
    }

    // The card sector of disk sector `lba` and how many sectors from it stay contiguous, capped at `want`. False
    // outside the disk.
    bool map(uint64_t lba, uint64_t want, uint64_t *card, uint64_t *contiguous) const
    {
        const SwitchSdRun *run = find(lba);
        if (!run || !want)
            return false;
        const uint64_t into = lba - run->disk;
        const uint64_t room = run->sectors - into;
        *card = run->card + into;
        *contiguous = want < room ? want : room;
        return true;
    }

    // Whether card sectors [card, card + n) all belong to the disk: the only sectors of the card the root may touch.
    // Runs that are not neighbours in the disk may still be neighbours on the card, and a command may span them.
    bool owns(uint64_t card, uint64_t n) const
    {
        if (!n || card < lowest || n > highest - lowest || card > highest - n)
            return false;
        while (n) {
            uint64_t take = 0;
            for (uint32_t i = 0; i < count && !take; ++i) {
                if (card >= runs[i].card && card < runs[i].card + runs[i].sectors)
                    take = runs[i].card + runs[i].sectors - card;
            }
            if (!take)
                return false;
            if (take >= n)
                return true;
            card += take;
            n -= take;
        }
        return true;
    }
};
