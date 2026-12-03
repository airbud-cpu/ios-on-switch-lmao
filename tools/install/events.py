"""The device's file-event log, left as the device wrote it when the Mac has had its volumes.

iPadOS's fseventsd keeps its log in the volume's .fseventsd. macOS's own fseventsd adds log files of its own there,
named by the Mac's event counter, when it unmounts a volume macOS mounted by itself in /Volumes; it adds none to a
nobrowse mount. silence() and restore() take such a mount over: fseventsd writes nothing where it finds no_log.
"""

import contextlib
from pathlib import Path

DIRECTORY = '.fseventsd'
NO_LOG = 'no_log'


def silence(root: str | Path) -> list[Path]:
    """Tell macOS's fseventsd to add nothing when it unmounts `root`; return what was added, relative to the root."""
    directory = Path(root) / DIRECTORY
    added = []
    try:
        if not directory.is_dir():
            directory.mkdir()
            added.append(Path(DIRECTORY))
        marker = directory / NO_LOG
        if not marker.exists():
            marker.touch()
            added.insert(0, Path(DIRECTORY) / NO_LOG)
    except OSError:
        pass
    return added


def restore(root: str | Path, added: list[Path]) -> None:
    """Remove exactly what silence() added, the marker before a directory that held nothing else."""
    for relative in added:
        path = Path(root) / relative
        with contextlib.suppress(OSError):
            path.rmdir() if path.is_dir() else path.unlink()
