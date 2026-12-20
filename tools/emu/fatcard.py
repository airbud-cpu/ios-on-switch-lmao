"""An emulated microSD card without a GPT: FAT32 and an emuMMC partition, iOS in /IOS/DISK.* on the FAT32 volume.

`--sd fat:CONTAINER` boots the container file `//install:image_to_fat -- ... --prepare` leaves. The FAT's own sectors
are a sparse image; the DISK files' clusters map onto the container, uncopied. They are laid out in shuffled fragments,
some of one cluster, so requests cross run ends on every boot.
"""

import random
import struct
import subprocess
from pathlib import Path

from tools.emu import sdcard

SECTOR = 512
CARD_SECTORS = (128 << 30) // SECTOR
FAT_FIRST = 32768
FAT_SECTORS = 127498240
CLUSTER_SECTORS = 128
CLUSTER_BYTES = CLUSTER_SECTORS * SECTOR
PART_BYTES = 4092 << 20
FIRST_DISK_CLUSTER = 4096
END = 0x0FFFFFFF
FRAGMENTS = 400


def mbr() -> bytes:
    out = bytearray(SECTOR)
    struct.pack_into('<B3sB3sII', out, 446, 0, b'\xfe\xff\xff', 0x0C, b'\xfe\xff\xff', FAT_FIRST, FAT_SECTORS)
    emummc = FAT_FIRST + FAT_SECTORS
    struct.pack_into(
        '<B3sB3sII', out, 462, 0, b'\xfe\xff\xff', 0xE0, b'\xfe\xff\xff', emummc, CARD_SECTORS - emummc
    )
    out[510:512] = b'\x55\xaa'
    return bytes(out)


def fragments(clusters: int, seed: int = 27) -> list[tuple[int, int, int]]:
    """Return the container's clusters as (card cluster, container cluster, count), in container order."""
    rng = random.Random(seed)
    cuts = {0, clusters, *(rng.randrange(clusters) for _ in range(min(FRAGMENTS, clusters)))}
    cuts |= {c + 1 for c in list(cuts)[: len(cuts) // 4] if c + 1 < clusters}
    edges = sorted(cuts)
    pieces = [(a, b - a) for a, b in zip(edges, edges[1:], strict=False)]
    order = list(range(len(pieces)))
    rng.shuffle(order)
    at, placed = FIRST_DISK_CLUSTER, {}
    for i in order:
        placed[i] = at
        at += pieces[i][1] + rng.randrange(2)
    return [(placed[i], start, count) for i, (start, count) in enumerate(pieces)]


class Volume:
    """The FAT32 volume's tables, edited in place in a sparse image mformat and mtools made."""

    def __init__(self, image: Path) -> None:
        self.file = image.open('r+b')
        boot = self.file.read(SECTOR)
        sectors, reserved, self.fats = struct.unpack_from('<BHB', boot, 13)
        if sectors != CLUSTER_SECTORS or boot[82:87] != b'FAT32':
            raise ValueError(f'{image}: not FAT32 with {CLUSTER_BYTES}-byte clusters')
        self.fat_bytes = struct.unpack_from('<I', boot, 36)[0] * SECTOR
        self.root = struct.unpack_from('<I', boot, 44)[0]
        self.fat_at = reserved * SECTOR
        self.data_sector = reserved + self.fats * self.fat_bytes // SECTOR

    def sector(self, cluster: int) -> int:
        return self.data_sector + (cluster - 2) * CLUSTER_SECTORS

    def chain(self, clusters: list[int]) -> None:
        for copy in range(self.fats):
            for cluster, following in zip(clusters, [*clusters[1:], END], strict=True):
                self.file.seek(self.fat_at + copy * self.fat_bytes + cluster * 4)
                self.file.write(struct.pack('<I', following))

    def directory(self, name: bytes) -> int:
        self.file.seek(self.sector(self.root) * SECTOR)
        data = self.file.read(CLUSTER_BYTES)
        for at in range(0, CLUSTER_BYTES, 32):
            if data[at : at + 11] == name and data[at + 11] & 0x10:
                return struct.unpack_from('<H', data, at + 20)[0] << 16 | struct.unpack_from('<H', data, at + 26)[0]
        raise ValueError(f'no {name} in the root directory')

    def entries(self, directory: int, files: list[tuple[bytes, int, int]]) -> None:
        self.file.seek(self.sector(directory) * SECTOR + 64)  # after . and ..
        for name, cluster, size in files:
            self.file.write(struct.pack('<11sB8xHIHI', name, 0x20, cluster >> 16, 0, cluster & 0xFFFF, size))


def disk_runs(container_bytes: int, volume: Volume) -> list[tuple[int, int, int]]:
    """Write the DISK files' chains and entries; return (card sector, container sector, sectors), by card sector."""
    placed = fragments(container_bytes // CLUSTER_BYTES)
    clusters = [card + i for card, _, count in placed for i in range(count)]
    per_file = PART_BYTES // CLUSTER_BYTES
    files = []
    for n, at in enumerate(range(0, len(clusters), per_file)):
        part = clusters[at : at + per_file]
        volume.chain(part)
        files.append((b'DISK    %03d' % n, part[0], len(part) * CLUSTER_BYTES))
    volume.entries(volume.directory(b'IOS        '), files)
    volume.file.flush()
    return sorted(
        (FAT_FIRST + volume.sector(card), start * CLUSTER_SECTORS, count * CLUSTER_SECTORS)
        for card, start, count in placed
    )


def descriptor(runs: list[tuple[int, int, int]], container: Path) -> str:
    """The card: the volume's image everywhere but the DISK files' clusters."""
    extents, cursor = [(FAT_FIRST, 'head.img', 0)], FAT_FIRST
    for card, start, count in runs:
        if card > cursor:
            extents.append((card - cursor, 'card-fat.img', cursor - FAT_FIRST))
        extents.append((count, container, start))
        cursor = card + count
    extents.append((CARD_SECTORS - cursor, 'card-fat.img', cursor - FAT_FIRST))
    lines = [f'RW {n} FLAT "{name}" {offset}' for n, name, offset in extents]
    header = ['# Disk DescriptorFile', 'version=1', 'CID=fffffffe', 'parentCID=ffffffff', 'createType="monolithicFlat"']
    return '\n'.join([*header, '# Extent description', *lines]) + '\n'


def card_for_run(container: Path, run: Path, files: dict[str, Path]) -> Path:
    container = container.resolve()
    size = container.stat().st_size
    if not size or size % CLUSTER_BYTES:
        raise SystemExit(f'{container}: {size} bytes are not whole clusters')
    run.mkdir(parents=True, exist_ok=True)
    (run / 'head.img').write_bytes(mbr().ljust(FAT_FIRST * SECTOR, b'\0'))
    fat = run / 'card-fat.img'
    with fat.open('wb') as f:
        f.truncate((CARD_SECTORS - FAT_FIRST) * SECTOR)
    mformat = [sdcard.mtool('mformat'), '-i', str(fat), '-F', '-T', str(FAT_SECTORS), '-h', '255', '-s', '63']
    mformat += ['-c', str(CLUSTER_SECTORS), '-H', str(FAT_FIRST), '-v', 'SWITCH SD', '::']
    subprocess.run(mformat, check=True, capture_output=True)
    subprocess.run([sdcard.mtool('mmd'), '-i', str(fat), '::/IOS'], check=True, capture_output=True)
    sdcard.copy_files(fat, files)
    volume = Volume(fat)
    try:
        runs = disk_runs(size, volume)
    finally:
        volume.file.close()
    card = run / 'card.vmdk'
    card.write_text(descriptor(runs, container))
    return card
