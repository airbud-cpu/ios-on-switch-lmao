#!/usr/bin/env python3
"""Install an image from //:image's folder (out/sd) as files on the card's FAT32 volume, without a partition.

    bazel run //install:image_to_fat -- "/Volumes/SWITCH SD" --gib 19            the plan, nothing written
    bazel run //install:image_to_fat -- "/Volumes/SWITCH SD" --gib 19 --yes      do it
    bazel run //install:image_to_fat -- --gib 19 --prepare                       only the container, for the emulator

For cards with no room for an iOS partition (a FAT32 volume and an emuMMC partition filling them) and owners who will
not repartition. The container is written into a file on the Mac, fitted to --gib with apfs_tool and checked with
fsck_apfs, then copied onto the FAT32 volume as /IOS/DISK.000, .001, ... below FAT32's 4 GiB file limit and read back.
NativeSwitchBlock finds a card with no GPT and these files, and makes their clusters the iOS disk
(drivers/NativeSwitchBlock/SwitchSdFileDisk.h). The boot files go where //:image_to_card puts them. Nothing outside
/IOS, switchroot/ios and the hekate entry is written, and nothing is written as root. --prepare leaves the fitted
container in CACHE; `bazel run //tools/emu:check -- --sd fat:<that file>` boots it, and the next --yes for the same
image and size copies those very bytes.
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

if __package__ in (None, ''):
    sys.path.insert(0, str(Path(os.path.abspath(__file__)).parents[2]))
from tools.install import card as cards, direct, direct_stream as streams, host, progress

BLOCK = 4096
PART_BYTES = 4092 << 20
COPY_BYTES = 8 << 20
SPARE_BYTES = 512 << 20
F_NOCACHE = 48
DISK_DIR = 'IOS'
CACHE = Path.home() / 'Library/Caches/switch-ios/fat-disk.img'
PREPARED = CACHE.with_suffix('.json')


def part_name(index: int) -> str:
    return f'DISK.{index:03d}'


def measure(tool: str, path: Path) -> tuple[int, int]:
    blocks, minimum, _, _ = map(int, host.run(tool, str(path), '0').split())
    return blocks, minimum


def identity(stream: streams.Stream, m, size: int) -> dict:
    """What a prepared container was made from: the image's chunk hashes and the size it was fitted to."""
    return {'image': hashlib.sha256(repr((m.container_uuid, m.extents, m.hashes)).encode()).hexdigest(), 'bytes': size}


def prepared(want: dict) -> bool:
    if not CACHE.is_file() or not PREPARED.is_file() or CACHE.stat().st_size != want['bytes']:
        return False
    have = json.loads(PREPARED.read_text())
    return {k: have.get(k) for k in want} == want and have.get('mtime') == CACHE.stat().st_mtime_ns


def build(args: argparse.Namespace, m, stream: streams.Stream, size: int, log: host.Log) -> None:
    CACHE.parent.mkdir(parents=True, exist_ok=True)
    PREPARED.unlink(missing_ok=True)
    CACHE.unlink(missing_ok=True)
    fd = os.open(CACHE, os.O_RDWR | os.O_CREAT, 0o644)
    try:
        os.ftruncate(fd, size)
        with progress.step('write: container', m.write_bytes):
            written = streams.install(m, stream, fd, size, progress.advance)
    finally:
        os.close(fd)
    log(f'container: {written} bytes into {CACHE}')
    blocks, minimum = measure(args.apfs_tool, CACHE)
    want = size // BLOCK
    if minimum > want:
        raise host.HostError(f'the container fits down to {minimum * BLOCK >> 20} MiB, more than --gib gives')
    if blocks != want:
        host.run(args.apfs_tool, str(CACHE), '0', str(want), log=log)
        if measure(args.apfs_tool, CACHE)[0] != want:
            raise host.HostError(f'apfs_tool did not fit the container to {want} blocks')
    log(f'fit: {blocks} -> {want} blocks (it fits down to {minimum})')
    fsck(CACHE, log)
    PREPARED.write_text(json.dumps({**identity(stream, m, size), 'mtime': CACHE.stat().st_mtime_ns}))


def fsck(path: Path, log: host.Log) -> None:
    out = host.run('hdiutil', 'attach', '-nomount', '-noverify', '-noautofsck', '-imagekey',
                   'diskimage-class=CRawDiskImage', str(path))
    dev = out.split()[0]
    try:
        raw = '/dev/r' + dev.removeprefix('/dev/')
        result = subprocess.run(['fsck_apfs', '-n', raw], capture_output=True, text=True)
    finally:
        host.run('hdiutil', 'detach', dev)
    tail = (result.stdout.strip().splitlines() or ['?'])[-1]
    if result.returncode or 'appears to be OK' not in tail:
        raise host.HostError(f'fsck_apfs -n: {tail}')
    log(f'fsck_apfs: {tail}')


def copy_part(source: int, at: int, n: int, target: Path) -> str:
    digest = hashlib.sha256()
    fd = os.open(target, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
    try:
        done = 0
        while done < n:
            data = os.pread(source, min(COPY_BYTES, n - done), at + done)
            os.write(fd, data)
            digest.update(data)
            done += len(data)
            progress.advance(len(data))
        os.fsync(fd)
    finally:
        os.close(fd)
    return digest.hexdigest()


def read_back(target: Path) -> str:
    digest = hashlib.sha256()
    fd = os.open(target, os.O_RDONLY)
    try:
        import fcntl

        fcntl.fcntl(fd, F_NOCACHE, 1)
        while data := os.read(fd, COPY_BYTES):
            digest.update(data)
            progress.advance(len(data))
    finally:
        os.close(fd)
    return digest.hexdigest()


def to_card(root: Path, size: int, boot: list[tuple[str, bytes]], out: Path, log: host.Log) -> None:
    disk = root / DISK_DIR
    if disk.exists():
        shutil.rmtree(disk)
    disk.mkdir()
    source = os.open(CACHE, os.O_RDONLY)
    sums = []
    try:
        with progress.step('copy: card', size):
            for i, at in enumerate(range(0, size, PART_BYTES)):
                sums.append(copy_part(source, at, min(PART_BYTES, size - at), disk / part_name(i)))
    finally:
        os.close(source)
    host.run('sync')
    with progress.step('verify: card', size):
        for i, want in enumerate(sums):
            if read_back(disk / part_name(i)) != want:
                raise host.HostError(f'{DISK_DIR}/{part_name(i)} reads back different from what was written')
    for name, data in boot:
        direct.replace(root / cards.BOOT_ENTRY / name, data)
    for relative in (cards.INI, cards.ICON):
        if (out / relative).is_file():
            direct.replace(root / relative, (out / relative).read_bytes())
    host.run('sync')
    log(f'card: {len(sums)} files in /{DISK_DIR}, read back; {len(boot)} boot files into {cards.BOOT_ENTRY}/')


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('card', nargs='?', help="the FAT32 volume's mount point")
    parser.add_argument('--gib', type=int, required=True, help='the iOS disk size in GiB')
    parser.add_argument('--out', default=str(Path(os.environ.get('BUILD_WORKSPACE_DIRECTORY', '.')) / 'out/sd'))
    parser.add_argument('--image')
    parser.add_argument('--apfs-tool', default=os.environ.get('SWITCH_APFS_TOOL'))
    parser.add_argument('--log', default=str(Path.home() / 'Library/Logs/switch-ios/fat_disk.log'))
    parser.add_argument('--boot-only', action='store_true', help='only the boot files, after a kernel-only change')
    parser.add_argument('--prepare', action='store_true', help='only make the fitted container on the Mac')
    parser.add_argument('--yes', action='store_true')
    args = parser.parse_args()
    if not args.card and not args.prepare:
        parser.error('name the card, or --prepare')
    log = host.Log(args.log)
    args.apfs_tool = direct.resolve_tool(args.apfs_tool)
    root, out = Path(args.card or os.devnull), Path(args.out)
    size = args.gib << 30
    try:
        name, m = direct.image(out, args.image)
        stream = streams.Stream(out / cards.BOOT_ENTRY, m)
    except (host.HostError, streams.StreamError) as e:
        log(f'fat_disk: {e}')
        return 1
    try:
        boot = streams.boot_files(stream, m)
        if m.minimum_bytes > size and not args.boot_only:
            raise host.HostError(f'{name} needs at least {m.minimum_bytes >> 20} MiB; --gib {args.gib} is less')
        if args.prepare:
            if not prepared(identity(stream, m, size)):
                build(args, m, stream, size, log)
            log(f'prepared: {name} fitted to {args.gib} GiB in {CACHE}')
            return 0
        if not root.is_dir() or not os.path.ismount(root):
            raise host.HostError(f'{root} is not a mounted volume')
        if args.boot_only:
            if not (root / DISK_DIR / part_name(0)).is_file():
                raise host.HostError(f'{root} has no /{DISK_DIR} disk to boot: install it first')
            log(f'plan: {len(boot)} boot files of {name} into {cards.BOOT_ENTRY}/')
            if args.yes:
                for file_name, data in boot:
                    direct.replace(root / cards.BOOT_ENTRY / file_name, data)
                host.run('sync')
                log('boot files written')
            return 0
        old = sum(f.stat().st_size for f in (root / DISK_DIR).glob('DISK.*')) if (root / DISK_DIR).is_dir() else 0
        free = shutil.disk_usage(root).free + old
        if size + SPARE_BYTES > free:
            need = (size + SPARE_BYTES) >> 20
            raise host.HostError(f'{root} has {free >> 20} MiB for the disk; --gib {args.gib} needs {need}')
        parts = (size + PART_BYTES - 1) // PART_BYTES
        log(f'plan: {name} fitted to {args.gib} GiB, as /{DISK_DIR}/DISK.000..{parts - 1:03d} on {root} '
            f'({free >> 20} MiB free for it); boot files into {cards.BOOT_ENTRY}/')
        if not args.yes:
            log('dry run: add --yes to write')
            return 0
        start = time.monotonic()
        if not prepared(identity(stream, m, size)):
            build(args, m, stream, size, log)
        to_card(root, size, boot, out, log)
        PREPARED.unlink(missing_ok=True)
        CACHE.unlink(missing_ok=True)
        log(f'done in {time.monotonic() - start:.0f} s')
        return 0
    except (host.HostError, streams.StreamError) as e:
        log(f'fat_disk: {e}')
        return 1
    finally:
        stream.close()


if __name__ == '__main__':
    sys.exit(main())
