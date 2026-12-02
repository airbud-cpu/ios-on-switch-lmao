// SPDX-License-Identifier: BSD-2-Clause-Patent
#pragma once
#include <stdint.h>

class SwitchFrameMiss {
public:
    static constexpr uint64_t kRearmUs = 400000;
    static constexpr uint32_t kSteady30HzFrames = 6;
    static constexpr uint32_t kSteady24HzFrames = 8;

    bool present(uint64_t nowUs, uint64_t periodUs, uint64_t gapUs)
    {
        const bool hadLast = hasLast;
        const uint64_t last = lastUs;
        const uint64_t before = prevFrames;
        hasLast = true;
        lastUs = nowUs;
        prevFrames = 0;
        if (!hadLast || nowUs <= last || !periodUs) {
            resetHitch();
            return false;
        }
        const uint64_t us = nowUs - last;
        if (us >= gapUs) {
            resetHitch();
            return false;
        }
        const uint64_t frames = (us + periodUs / 2) / periodUs;
        prevFrames = frames;
        if (frames <= 1) {
            resetHitch();
            return false;
        }
        if (frames == 2) {
            if (steadyTwoRun < kSteady30HzFrames)
                ++steadyTwoRun;
            if (steadyTwoRun >= kSteady30HzFrames)
                inHitch = false;
        } else {
            steadyTwoRun = 0;
        }
        if ((before == 3 && frames == 2) || (before == 2 && frames == 3)) {
            if (steady32Run < kSteady24HzFrames)
                ++steady32Run;
            if (steady32Run >= kSteady24HzFrames)
                inHitch = false;
        } else {
            steady32Run = 0;
        }
        if (before == 1 || frames >= 4) {
            inHitch = true;
            lastHintUs = nowUs;
            return true;
        }
        if (inHitch && nowUs - lastHintUs >= kRearmUs) {
            lastHintUs = nowUs;
            return true;
        }
        return false;
    }

private:
    void resetHitch()
    {
        inHitch = false;
        steadyTwoRun = 0;
        steady32Run = 0;
    }

    uint64_t lastUs = 0;
    uint64_t lastHintUs = 0;
    uint64_t prevFrames = 0;
    uint32_t steadyTwoRun = 0;
    uint32_t steady32Run = 0;
    bool hasLast = false;
    bool inHitch = false;
};
