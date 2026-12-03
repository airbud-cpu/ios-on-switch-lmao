"""The compositor's frames and the clocks in a flight-recorder ring (ringframes.py, ringclocks.py).

No capture from the device holds these tracepoints yet, so the rings here are made the way the kernel writes them.
"""

import unittest
from typing import ClassVar

from tools.perf import ktrace, ringclocks, ringframes
from tools.perf.source import TICK_HZ

RENDER = 100
CHANNEL = 5


def tick(ms: float) -> int:
    return 10_000_000_000 + int(ms * TICK_HZ / 1000)


def ev(ms: float, debugid: int, args: tuple, tid: int = RENDER) -> ktrace.Event:
    return ktrace.Event(tick(ms), (*args, 0, 0, 0, 0)[:4], tid, debugid, 0)


def ptimer(ms: float) -> int:
    """Return a PTIMER stamp that the earliest pass placing it puts at `ms` on the ring's clock."""
    return int(tick(ms) * 1e9 / TICK_HZ * ktrace.PTIMER_PER_NS)


def one_frame() -> list[ktrace.Event]:
    job = 10 << 32 | 1 << 16 | CHANNEL
    return [
        ev(0, ktrace.VSYNC, (40,)),
        ev(2, ktrace.SUBMIT, (CHANNEL, 10, 1)),
        ev(4, ktrace.SWAP, (7, 99, 0, 41)),
        ev(5, ktrace.PRESENT, (3, 7, 99, 1)),
        ev(6, ktrace.GPU_JOB, (job, ptimer(3.5), ptimer(6))),
        ev(7, ktrace.PRESENT_DONE, (3, 0)),
        ev(7.1, ktrace.FLIP, (0x1000,)),
        ev(16.7, ktrace.LATCH, (0x1000, 1)),
        ev(16.8, ktrace.FRAME_TICKET, (7, 99, 1, 3)),
    ]


class RingFramesTest(unittest.TestCase):
    def test_a_frame_lists_its_gpu_jobs_and_points_from_its_swap(self):
        ring = ktrace.Ring(0, one_frame())
        text = '\n'.join(ringframes.lines(ring, tick(0), tick(20), tick(20), {99: 105}))
        self.assertIn('frames: 1 swapped in the window', text)
        self.assertIn('swap 99 at -16.0 ms: vsync -4.0; 1 GPU jobs, 2.50 ms, 105 passes (FrameUpdate)', text)
        self.assertIn('ch 5 #10 kicked -2.0 ran -0.5..+2.0 (2.50 ms)', text)
        self.assertIn('present +1.0, done +3.0, flip +3.1, latch +12.7, on screen +12.8', text)

    def test_jobs_go_to_the_swap_after_their_kick(self):
        events = one_frame()
        second = 11 << 32 | 1 << 16 | CHANNEL
        events += [
            ev(18, ktrace.SUBMIT, (CHANNEL, 11, 1)),
            ev(20, ktrace.SWAP, (8, 100, 0, 42)),
            ev(21, ktrace.GPU_JOB, (second, ptimer(19), ptimer(20.5))),
        ]
        events.sort(key=lambda e: e.ts)
        got = {f.swap_id: [s.last for s in f.jobs] for f in ringframes.frames(events)}
        self.assertEqual(got, {99: [10], 100: [11]})

    def test_a_ring_without_the_tracepoints_says_its_kernel_had_none(self):
        ring = ktrace.Ring(0, [ev(1, ktrace.MACH_SCHED, (0, 1))])
        self.assertIn('no frame timeline or GPU job tracepoints', ringframes.lines(ring, 0, tick(5), tick(5))[0])


class RingClocksTest(unittest.TestCase):
    HEAD: ClassVar[dict[str, str]] = {'cpu_khz': '1020000', 'gpu_khz': '768000', 'emc_khz': '1600000', 'sfi': '1'}

    def test_the_first_change_names_the_state_before_it_and_the_header_the_rest(self):
        ring = ktrace.Ring(
            0,
            [
                ev(10, ktrace.CLOCK, (0, 1020000, 1785000)),
                ev(12, ktrace.CLOCK, (3, 1, 0)),
            ],
        )
        text = '\n'.join(ringclocks.lines(ring, self.HEAD, tick(0), tick(20)))
        self.assertIn('clocks at the window start: CPU 1785 MHz, GPU 768 MHz, memory 1600 MHz, SFI off', text)
        self.assertIn('clock changes (ms before the trigger): CPU 1020 MHz -10.0, SFI on -8.0', text)

    def test_a_window_after_the_changes_starts_where_they_left_it(self):
        ring = ktrace.Ring(0, [ev(10, ktrace.CLOCK, (0, 1020000, 1785000))])
        text = '\n'.join(ringclocks.lines(ring, self.HEAD, tick(15), tick(20)))
        self.assertIn('CPU 1020 MHz', text)
        self.assertIn('no change in the window', text)

    def test_the_cpus_interaction_rung_reads_as_its_own_rate(self):
        ring = ktrace.Ring(0, [ev(10, ktrace.CLOCK, (0, 1963500, 1785000)), ev(12, ktrace.CLOCK, (1, 921600, 768000))])
        text = '\n'.join(ringclocks.lines(ring, self.HEAD, tick(0), tick(20)))
        self.assertIn('clock changes (ms before the trigger): CPU 1963.5 MHz -10.0, GPU 921.6 MHz -8.0', text)

    def test_an_older_kernel_says_it_recorded_no_clocks(self):
        self.assertIn('not recorded', ringclocks.lines(ktrace.Ring(0, []), {}, 0, 1)[0])


class SlowPacingReasonTest(unittest.TestCase):
    def test_the_new_reason_has_its_name(self):
        self.assertEqual(ktrace.REASONS[5], 'slow pacing')


if __name__ == '__main__':
    unittest.main()
