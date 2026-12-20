import re
import struct
import tempfile
import unittest
from pathlib import Path

from tools.emu import fatcard


class Card:
    """Reads the card through its descriptor, as QEMU does."""

    def __init__(self, path: Path) -> None:
        self.extents, at = [], 0
        for count, name, offset in re.findall(r'RW (\d+) FLAT "(.+)" (\d+)', path.read_text()):
            self.extents.append((at, int(count), path.parent / name, int(offset)))
            at += int(count)
        self.sectors = at

    def read(self, sector: int, count: int) -> bytes:
        out = b''
        while count:
            first, length, name, offset = next(e for e in self.extents if e[0] <= sector < e[0] + e[1])
            take = min(count, first + length - sector)
            with name.open('rb') as f:
                f.seek((offset + sector - first) * 512)
                out += f.read(take * 512).ljust(take * 512, b'\0')
            sector, count = sector + take, count - take
        return out


class FatCardTest(unittest.TestCase):
    def test_the_files_chains_give_back_the_container(self):
        clusters = 90
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            container = root / 'container.img'
            container.write_bytes(b''.join(struct.pack('<I', n) * 16384 for n in range(clusters)))
            args = root / 'bootargs.txt'
            args.write_text('-v\n')
            card = Card(fatcard.card_for_run(container, root / 'run', {'switchroot/ios/bootargs.txt': args}))
            self.assertEqual(card.sectors, fatcard.CARD_SECTORS)
            head = card.read(0, 2)
            self.assertNotEqual(head[512:520], b'EFI PART')
            first = struct.unpack_from('<I', head, 454)[0]
            boot = card.read(first, 1)
            reserved, fats = struct.unpack_from('<HB', boot, 14)
            fat_sectors, root_cluster = struct.unpack_from('<I', boot, 36)[0], struct.unpack_from('<I', boot, 44)[0]
            data = first + reserved + fats * fat_sectors

            def chain(cluster: int) -> list[int]:
                seen = []
                while cluster < 0x0FFFFFF8:
                    seen.append(cluster)
                    link = card.read(first + reserved + cluster // 128, 1)
                    cluster = struct.unpack_from('<I', link, cluster % 128 * 4)[0] & 0x0FFFFFFF
                return seen

            def content(cluster: int) -> bytes:
                return b''.join(card.read(data + (c - 2) * 128, 128) for c in chain(cluster))

            def entry(directory: int, name: bytes) -> tuple[int, int]:
                listing = content(directory)
                at = next(i for i in range(0, len(listing), 32) if listing[i : i + 11] == name)
                high, low, size = struct.unpack_from('<H4xHI', listing, at + 20)
                return high << 16 | low, size

            disk, size = entry(entry(root_cluster, b'IOS        ')[0], b'DISK    000')
            self.assertEqual(size, container.stat().st_size)
            self.assertNotEqual(chain(disk), list(range(disk, disk + clusters)))
            self.assertEqual(content(disk), container.read_bytes())

    def test_fragments_cover_the_container_without_overlap(self):
        clusters = 352256
        placed = fatcard.fragments(clusters)
        self.assertEqual(sum(count for _, _, count in placed), clusters)
        self.assertLess(len(placed), 4096)
        self.assertTrue(any(count == 1 for _, _, count in placed))
        used = sorted((card, count) for card, _, count in placed)
        for (a, n), (b, _) in zip(used, used[1:], strict=False):
            self.assertLessEqual(a + n, b)


if __name__ == '__main__':
    unittest.main()
