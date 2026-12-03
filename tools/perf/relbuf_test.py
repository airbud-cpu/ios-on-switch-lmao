"""Release-buffer notifications in a recorder ring: sent, heard, fresh, and what the render thread waited."""

import unittest

from tools.perf import compositor, ktrace, relbuf
from tools.perf.compositor_test import parsed
from tools.perf.dumps_test import event, tick

RENDER, FRAME_INFO, DISPLAY = 100, 200, 900
THREADS = {
    RENDER: (69, 'backboardd', compositor.RENDER),
    FRAME_INFO: (69, 'backboardd', 'com.apple.coreanimation.frameinfo'),
    DISPLAY: (0, 'kernel_task', 'AppleCLCD'),
}
PERIOD = 16.667


def frame(n: int, heard: bool) -> list[bytes]:
    """Return one frame: the frame end at n periods, T 0.65 ms after it, the render thread up 0.442 ms before T."""
    end = n * PERIOD
    t = end + 0.65
    out = [event(end + 0.05, ktrace.RELBUF, (n, tick(t), 0), DISPLAY)]
    if heard:
        out.append(event(end + 0.1, relbuf.CA_RELBUF, (n, tick(t), tick(t)), FRAME_INFO))
        out.append(event(t + 0.01, relbuf.CA_VSYNC, (n, tick(t), 320000), RENDER))
    else:
        out.append(event(t - 0.44, relbuf.CVWAIT | ktrace.FUNC_START, (), RENDER))
        out.append(event(t, relbuf.CVWAIT | ktrace.FUNC_END, (), RENDER))
        out.append(event(t + 0.01, relbuf.CA_VSYNC, (n, tick(t), 320000), RENDER))
    return out


class RelbufTest(unittest.TestCase):
    def test_heard_notifications_leave_no_wait(self):
        ring = parsed([raw for n in range(1, 5) for raw in frame(n, heard=True)])
        text = '\n'.join(relbuf.lines(ring, THREADS, tick(0), tick(100)))
        self.assertIn('sent 4 (0 failed), Core Animation heard 4, over 4 vsync callbacks, each p50 10 us', text)
        self.assertIn('the render thread never waited for it in 4 frames', text)
        self.assertIn('fresh at 4 vsync callbacks, 750 us inside the 750 us limit (p50); stale or missing at 0', text)

    def test_unheard_notifications_cost_each_frame_its_wait(self):
        ring = parsed([raw for n in range(1, 5) for raw in frame(n, heard=False)])
        text = '\n'.join(relbuf.lines(ring, THREADS, tick(0), tick(100)))
        self.assertIn('sent 4 (0 failed), Core Animation heard 0, over 4 vsync callbacks, each p50 10 us', text)
        self.assertIn('waited for it before 4 of 4 frames, p50 440 us', text)

    def test_without_the_key_it_is_not_offered(self):
        events = []
        for n in range(1, 5):
            t = n * PERIOD + 0.65
            events.append(event(t + 0.06, relbuf.CA_VSYNC, (n, tick(t), 320000), RENDER))
        text = '\n'.join(relbuf.lines(parsed(events), THREADS, tick(0), tick(100)))
        self.assertIn('not offered; Core Animation never waits for it, and its vsync callback runs p50 60 us', text)
        self.assertNotIn('sent', text)

    def test_a_ring_without_the_render_server_says_nothing(self):
        ring = parsed([event(1, ktrace.MACH_SCHED, (0, 5), 4)])
        self.assertEqual(relbuf.lines(ring, {}, tick(0), tick(10)), [])


if __name__ == '__main__':
    unittest.main()
