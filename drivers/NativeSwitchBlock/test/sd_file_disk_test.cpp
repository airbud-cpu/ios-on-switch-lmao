#include <gtest/gtest.h>

#include <map>
#include <vector>

#include "../SwitchSdFat.h"
#include "../SwitchSdFileDisk.h"
#include "bazel/testing/require.h"

namespace {

// A card of 512-byte sectors, unwritten ones zero; an MBR, one FAT32 partition, /IOS with two DISK files.
struct Card {
    std::map<uint64_t, std::vector<uint8_t>> sectors;

    uint8_t *at(uint64_t lba)
    {
        auto &s = sectors[lba];
        s.resize(512);
        return s.data();
    }

    static void le16(uint8_t *p, uint32_t v)
    {
        p[0] = static_cast<uint8_t>(v);
        p[1] = static_cast<uint8_t>(v >> 8);
    }

    static void le32(uint8_t *p, uint32_t v)
    {
        le16(p, v & 0xffff);
        le16(p + 2, v >> 16);
    }

    static bool read(void *context, uint64_t lba, uint8_t out[512])
    {
        auto *card = static_cast<Card *>(context);
        const auto it = card->sectors.find(lba);
        memset(out, 0, 512);
        if (it != card->sectors.end())
            memcpy(out, it->second.data(), 512);
        return true;
    }
};

constexpr uint64_t kPart = 2048, kReserved = 32, kFatSectors = 64, kSpc = 8;
constexpr uint64_t kData = kPart + kReserved + 2 * kFatSectors;

uint64_t clusterLba(uint32_t c)
{
    return kData + (c - 2) * kSpc;
}

void link(Card &card, uint32_t c, uint32_t next)
{
    Card::le32(card.at(kPart + kReserved + c / 128) + (c % 128) * 4, next);
}

void entry(uint8_t *e, const char name[11], uint32_t cluster, uint32_t size, bool directory)
{
    memcpy(e, name, 11);
    e[11] = directory ? 0x10 : 0x20;
    Card::le16(e + 20, cluster >> 16);
    Card::le16(e + 26, cluster & 0xffff);
    Card::le32(e + 28, size);
}

Card makeCard()
{
    Card card;
    uint8_t *mbr = card.at(0);
    mbr[446 + 4] = 0x0c;
    Card::le32(mbr + 446 + 8, kPart);
    Card::le32(mbr + 446 + 12, 1 << 20);
    mbr[510] = 0x55;
    mbr[511] = 0xaa;
    uint8_t *bpb = card.at(kPart);
    Card::le16(bpb + 11, 512);
    bpb[13] = kSpc;
    Card::le16(bpb + 14, kReserved);
    bpb[16] = 2;
    Card::le32(bpb + 32, 1 << 20);
    Card::le32(bpb + 36, kFatSectors);
    Card::le32(bpb + 44, 2);
    memcpy(bpb + 82, "FAT32   ", 8);
    bpb[510] = 0x55;
    bpb[511] = 0xaa;
    link(card, 2, 0x0fffffff);
    link(card, 3, 0x0fffffff);
    entry(card.at(clusterLba(2)), "IOS        ", 3, 0, true);
    // DISK.000: clusters 4, 5, 9 (12 KiB of data + a half cluster); DISK.001: cluster 10, right after 9.
    link(card, 4, 5);
    link(card, 5, 9);
    link(card, 9, 0x0fffffff);
    link(card, 10, 0x0fffffff);
    uint8_t *dir = card.at(clusterLba(3));
    entry(dir, "DISK    000", 4, (2 * kSpc + 4) * 512, false);
    entry(dir + 32, "DISK    001", 10, kSpc * 512, false);
    return card;
}

}  // namespace

TEST(SdFileDisk, FindsTheFilesAndJoinsAdjacentClustersAcrossThem)
{
    Card card = makeCard();
    static SwitchSdFat fat;
    fat = {};
    fat.readSector = Card::read;
    fat.context = &card;
    fat.cachedSector = UINT64_MAX;
    REQUIRE(fat.mount(1 << 21));
    SwitchSdFatEntry dir, first, second, missing;
    REQUIRE(fat.find(fat.rootCluster, "IOS        ", &dir) && dir.directory);
    REQUIRE(fat.find(dir.cluster, "DISK    000", &first) && !first.directory);
    REQUIRE(fat.find(dir.cluster, "DISK    001", &second));
    EXPECT_FALSE(fat.find(dir.cluster, "DISK    002", &missing));

    static SwitchSdFileDisk disk;
    disk = {};
    for (const SwitchSdFatEntry &file : {first, second}) {
        uint64_t left = file.size / 512;
        REQUIRE(fat.chain(file.cluster, 16, [&](uint32_t cluster) {
            const uint64_t n = left < kSpc ? left : kSpc;
            left -= n;
            return disk.append(fat.clusterSector(cluster), n);
        }));
        EXPECT_EQ(left, 0u);
    }
    ASSERT_EQ(disk.count, 3u);
    EXPECT_EQ(disk.sectors, 28u);
    uint64_t at = 0, n = 0;
    REQUIRE(disk.map(0, 28, &at, &n));
    EXPECT_EQ(at, clusterLba(4));
    EXPECT_EQ(n, 16u);
    REQUIRE(disk.map(16, 28, &at, &n));
    EXPECT_EQ(at, clusterLba(9));
    EXPECT_EQ(n, 4u);
    REQUIRE(disk.map(20, 28, &at, &n));
    EXPECT_EQ(at, clusterLba(10));
    EXPECT_EQ(n, 8u);
    EXPECT_FALSE(disk.map(28, 1, &at, &n));
    EXPECT_TRUE(disk.owns(clusterLba(9), 4));
    EXPECT_FALSE(disk.owns(clusterLba(9) + 3, 2));
    EXPECT_FALSE(disk.owns(clusterLba(6), 1));
}

TEST(SdFileDisk, RefusesLoopingChainsAndOtherVolumes)
{
    Card card = makeCard();
    link(card, 5, 4);
    static SwitchSdFat fat;
    fat = {};
    fat.readSector = Card::read;
    fat.context = &card;
    fat.cachedSector = UINT64_MAX;
    REQUIRE(fat.mount(1 << 21));
    unsigned visits = 0;
    EXPECT_FALSE(fat.chain(4, 100, [&](uint32_t) { return ++visits < 1000; }));
    EXPECT_LE(visits, 100u);

    Card exfat = makeCard();
    memcpy(exfat.at(kPart) + 82, "EXFAT   ", 8);
    fat = {};
    fat.readSector = Card::read;
    fat.context = &exfat;
    fat.cachedSector = UINT64_MAX;
    EXPECT_FALSE(fat.mount(1 << 21));
}

TEST(SdFileDisk, OwnsCommandsSpanningRunsThatAreNeighboursOnTheCard)
{
    static SwitchSdFileDisk disk;
    disk = {};
    REQUIRE(disk.append(1000, 8));
    REQUIRE(disk.append(5000, 8));
    REQUIRE(disk.append(992, 8));
    EXPECT_EQ(disk.count, 3u);
    EXPECT_TRUE(disk.owns(992, 16));
    EXPECT_TRUE(disk.owns(996, 12));
    EXPECT_FALSE(disk.owns(996, 13));
    EXPECT_FALSE(disk.owns(4999, 2));
}
