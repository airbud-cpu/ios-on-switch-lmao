"""The CPU, GPU and memory clocks and the interactive SFI overlay across a flight-recorder window.

The drivers trace a clock only when it changes (kernel/switch/include/switch/recorder_clock.h): each event carries the
value before it, so the first event of a clock in the ring says what it was from the ring's start. A clock that never
changed in the ring stood all along at the value the capture's header names (cpu_khz, gpu_khz, emc_khz, sfi). Zero is a
value no driver reported yet.
"""

from __future__ import annotations

from tools.perf import ktrace
from tools.perf.source import TICK_HZ

HEADER_KEYS = ('cpu_khz', 'gpu_khz', 'emc_khz', 'sfi')


def _value(clock: int, value: int) -> str:
    if clock == 3:
        return 'on' if value else 'off'
    return f'{value / 1000:.0f} MHz' if value else '?'


def changes(events: list[ktrace.Event]) -> list[tuple[int, int, int, int]]:
    """Return each clock change in the ring: (time, clock, value, value before)."""
    return [
        (e.ts, e.args[0], e.args[1], e.args[2])
        for e in events
        if e.id == ktrace.CLOCK and e.args[0] < len(ktrace.CLOCKS)
    ]


def state_at(moves: list[tuple[int, int, int, int]], head: dict[str, str], t: int) -> list[int | None]:
    """Return each clock's value at mach time t.

    That is the last change before t, else the value before the first change after it, else the header's value.
    """
    out: list[int | None] = []
    for clock, key in enumerate(HEADER_KEYS):
        mine = [m for m in moves if m[1] == clock]
        before = [m for m in mine if m[0] <= t]
        if before:
            out.append(before[-1][2])
        elif mine:
            out.append(mine[0][3])
        elif key in head:
            try:
                out.append(int(head[key]))
            except ValueError:
                out.append(None)
        else:
            out.append(None)
    return out


def lines(ring: ktrace.Ring, head: dict[str, str], lo: int, hi: int) -> list[str]:
    """Return the clocks at the window's start and each change inside it, in ms before hi."""
    moves = changes(ring.events)
    if not moves and not any(k in head for k in HEADER_KEYS):
        return ['clocks: not recorded (a kernel built before the recorder traced them)']
    start = state_at(moves, head, lo)
    text = ', '.join(
        f'{name} {_value(c, v) if v is not None else "?"}'
        for c, (name, v) in enumerate(zip(ktrace.CLOCKS, start, strict=True))
    )
    inside = [m for m in moves if lo < m[0] <= hi]
    out = [f'clocks at the window start: {text}' + ('' if inside else '; no change in the window')]
    if inside:
        out.append(
            'clock changes (ms before the trigger): '
            + ', '.join(
                f'{ktrace.CLOCKS[c]} {_value(c, v)} {(t - hi) * 1000 / TICK_HZ:+.1f}' for t, c, v, _ in inside[-24:]
            )
            + (f' (the last 24 of {len(inside)})' if len(inside) > 24 else '')
        )
    return out
