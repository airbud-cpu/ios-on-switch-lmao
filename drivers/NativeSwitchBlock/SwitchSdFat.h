// SPDX-License-Identifier: BSD-2-Clause-Patent
// Just enough FAT32 to find the file disk (SwitchSdFileDisk.h): the MBR's FAT32 partition, 8.3 names in a directory,
// and a file's cluster chain. Read only; every chain walk is bounded by the volume's cluster count.
#pragma once

#include <stddef.h>
#include <stdint.h>
#include <string.h>

constexpr uint32_t kSwitchSdFatEnd = 0x0ffffff8u;

inline uint32_t switchSdFatLe16(const uint8_t *p)
{
    return p[0] | static_cast<uint32_t>(p[1]) << 8;
}

inline uint32_t switchSdFatLe32(const uint8_t *p)
{
    return switchSdFatLe16(p) | switchSdFatLe16(p + 2) << 16;
}

struct SwitchSdFatEntry {
    uint32_t cluster = 0, size = 0;
    bool directory = false;
};

using SwitchSdFatRead = bool (*)(void *context, uint64_t lba, uint8_t sector[512]);

struct SwitchSdFat {
    SwitchSdFatRead readSector = nullptr;
    void *context = nullptr;
    uint64_t capacity = 0, fatStart = 0, dataStart = 0;
    uint32_t sectorsPerCluster = 0, rootCluster = 0, clusterCount = 0;
    uint64_t cachedSector = UINT64_MAX;
    uint8_t cache[512] = {};
    uint8_t sector[512] = {};

    bool read(uint64_t lba, uint8_t out[512]) { return readSector(context, lba, out); }

    bool mount(uint64_t cardSectors)
    {
        capacity = cardSectors;
        if (!read(0, sector) || sector[510] != 0x55 || sector[511] != 0xaa)
            return false;
        uint8_t mbr[64];
        memcpy(mbr, sector + 446, sizeof(mbr));
        for (unsigned i = 0; i < 4; ++i) {
            const uint8_t *entry = mbr + 16 * i;
            const uint64_t first = switchSdFatLe32(entry + 8), count = switchSdFatLe32(entry + 12);
            if ((entry[4] == 0x0b || entry[4] == 0x0c) && first && count && first + count <= capacity &&
                mountAt(first, count))
                return true;
        }
        return false;
    }

    bool mountAt(uint64_t first, uint64_t count)
    {
        if (!read(first, sector) || sector[510] != 0x55 || sector[511] != 0xaa || switchSdFatLe16(sector + 11) != 512 ||
            memcmp(sector + 82, "FAT32   ", 8))
            return false;
        const uint32_t spc = sector[13], reserved = switchSdFatLe16(sector + 14), fats = sector[16];
        const uint32_t fatSectors = switchSdFatLe32(sector + 36), total = switchSdFatLe32(sector + 32);
        if (!spc || (spc & (spc - 1)) || !reserved || !fats || !fatSectors || total > count)
            return false;
        const uint64_t data = static_cast<uint64_t>(reserved) + static_cast<uint64_t>(fats) * fatSectors;
        if (data >= total)
            return false;
        sectorsPerCluster = spc;
        fatStart = first + reserved;
        dataStart = first + data;
        clusterCount = static_cast<uint32_t>((total - data) / spc);
        rootCluster = switchSdFatLe32(sector + 44);
        return valid(rootCluster);
    }

    bool valid(uint32_t cluster) const { return cluster >= 2 && cluster - 2 < clusterCount; }

    uint64_t clusterSector(uint32_t cluster) const
    {
        return dataStart + static_cast<uint64_t>(cluster - 2) * sectorsPerCluster;
    }

    // The FAT's entry for `cluster`; 0 on a read error (never a valid next link).
    uint32_t next(uint32_t cluster)
    {
        const uint64_t at = fatStart + static_cast<uint64_t>(cluster) / 128;
        if (at != cachedSector) {
            if (!read(at, cache))
                return 0;
            cachedSector = at;
        }
        return switchSdFatLe32(cache + (cluster % 128) * 4) & 0x0fffffffu;
    }

    // Calls visit(cluster) for each of the chain's clusters, at most `limit`; false on a broken or looping chain.
    template <typename Visit>
    bool chain(uint32_t first, uint32_t limit, Visit &&visit)
    {
        uint32_t cluster = first, seen = 0;
        while (valid(cluster)) {
            if (seen++ == limit || seen > clusterCount || !visit(cluster))
                return false;
            cluster = next(cluster);
        }
        return cluster >= kSwitchSdFatEnd;
    }

    // `name` is the 11-byte 8.3 directory form ("IOS        ", "DISK    000").
    bool find(uint32_t directory, const char name[11], SwitchSdFatEntry *found)
    {
        bool done = false, hit = false;
        chain(directory, clusterCount, [&](uint32_t cluster) {
            for (uint32_t s = 0; s < sectorsPerCluster && !done; ++s) {
                if (!read(clusterSector(cluster) + s, sector))
                    return false;
                for (unsigned e = 0; e < 512 && !done; e += 32) {
                    const uint8_t *entry = sector + e;
                    if (!entry[0]) {
                        done = true;
                    } else if (entry[0] != 0xe5 && entry[11] != 0x0f && !(entry[11] & 0x08) &&
                               !memcmp(entry, name, 11)) {
                        found->cluster = switchSdFatLe16(entry + 20) << 16 | switchSdFatLe16(entry + 26);
                        found->size = switchSdFatLe32(entry + 28);
                        found->directory = (entry[11] & 0x10) != 0;
                        done = hit = true;
                    }
                }
            }
            return !done;
        });
        return hit;
    }
};
