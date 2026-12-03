// SPDX-License-Identifier: BSD-2-Clause-Patent
// 24B119's release-buffer notification (IOMobileFramebuffer notification type 7). IOMobileGraphicsFamily owns all of
// it: the user client's own registerNotificationPort keeps the type 7 port, EnableNotifications (selector 72) queues the
// client on the framebuffer's type 7 list, the client's stop takes it off, and the family's sender
// (native_legacy_relbuf_notify) sends {swap id, time1, time2} to every client on that list. A J181's display pipe calls
// the sender from its event a millisecond before each frame boundary, for the swap about to latch, with that
// boundary as both times. Nothing here registers, filters or keeps clients.
//
// QuartzCore's side (24B119): with SupportRelbufInfoCb published, Core Animation's display timer fires 500 us before its
// vsync time T, and IOMFBDisplay::wait_for_relbuf_info(T) returns at once when the newest notification's time1 plus
// 750 us is past T; otherwise it blocks until T. The times are mach_absolute_time: relbuf_info_callback subtracts the
// sleep offset only on an always-on device (CADeviceSupportsAndromeda), which a J181 is not.
#pragma once
#include <stdint.h>

namespace switch_relbuf_info {

constexpr uint64_t kFreshUs = 750;

// Core Animation's T for a frame is the Presentation_time this driver reports for the swap that latched at the frame
// end before it: the frame end plus the presentation lead. A swap seen latched at frame end shownAt therefore
// releases the buffer before it at that same time.
inline uint64_t releasedAt(uint64_t shownAt, uint64_t presentationLead)
{
    return shownAt + presentationLead;
}

}  // namespace switch_relbuf_info
