// SPDX-License-Identifier: BSD-2-Clause-Patent
// Read-ahead for small sequential reads of the FAT partition (NativeSwitchBlock.cpp readFilesAhead).
//
// UVFSService reads that partition from the raw device, one small read at a time, each sent after the one before
// has returned: the queue never holds two to merge. A walk of the FAT in 8 KiB reads, or of a directory in single
// sectors, was one card command and one interrupt per read (capture 34 of 2 Dec: 1073 commands in 1.3 s). Once
// kSwitchSdAheadRun reads in a row have each continued from where the last ended, one command reads
// kSwitchSdAheadSectors into a buffer and the reads that fall inside it are copied from there.
//
// The run is that long because the other half of that traffic is directory records: one sector, then the next four
// queued together (which the queue merges by itself), then a jump. Filling on the third read made those 536 ms of card
// time into 850 (the captured requests replayed on 0.58 ms + 10 us per KiB); at eight it is 403 ms, and the FAT walks
// of captures 3, 4 and 12 go from 902 commands to 96.
//
// The buffer is good only while no write to the partition has been queued since its fill was: `writes` is the files
// window's SwitchSdWriteFence::submitted, which every queued write of that window raises under the queue's lock. The
// fill is a read in the queue like any other, so it returns what every write queued before it left on the card.
#pragma once

#include <stdint.h>

constexpr uint32_t kSwitchSdAheadSectors = 256 * 1024 / 512;
constexpr uint32_t kSwitchSdAheadMaxRead = 32 * 1024 / 512;
constexpr unsigned kSwitchSdAheadRun = 8;

struct SwitchSdReadAhead {
    uint64_t lba = 0;
    uint32_t sectors = 0;
    uint64_t writesAtFill = 0;
    bool valid = false;
    bool filling = false;
    uint64_t nextLba = 0;
    unsigned run = 0;

    bool holds(uint64_t at, uint32_t n, uint64_t writes) const
    {
        return valid && writesAtFill == writes && at >= lba && at + n <= lba + sectors;
    }

    // Counts the read into the run. The sectors to read from `at` in its place (it and what follows it, up to `end`,
    // the window's), or 0 to read it alone.
    uint32_t note(uint64_t at, uint32_t n, uint64_t end)
    {
        run = at == nextLba ? run + 1 : 0;
        nextLba = at + n;
        if (filling || n > kSwitchSdAheadMaxRead || run < kSwitchSdAheadRun)
            return 0;
        const uint64_t left = end - at;
        return left < kSwitchSdAheadSectors ? static_cast<uint32_t>(left) : kSwitchSdAheadSectors;
    }

    void began(uint64_t at, uint32_t n, uint64_t writes)
    {
        lba = at;
        sectors = n;
        writesAtFill = writes;
        valid = false;
        filling = true;
    }

    void ended(bool ok, uint64_t writes)
    {
        filling = false;
        valid = ok && writesAtFill == writes;
    }
};
