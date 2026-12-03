// SPDX-License-Identifier: MIT
// DEVELOPMENT: Core Animation's own per-pass log. With its CA_PRINT_OFFSCREENS debug option on, QuartzCore writes one
// line for every destination it prepares (CA::OGL::Context::prepare_destination_, the count its FrameUpdate signpost
// reports), with the reasons the pass is offscreen; a pass onto or straight after a memoryless surface prints only under
// CA_PRINT_MEMORYLESS_OFFSCREENS as well. The options are found by name: an option's index differs between QuartzCore
// builds (CA_DISABLE_DETACHED is 21 on 21H461 and 22 on 24B119). QuartzCore logs the line as a private string, which a
// log archive holds as <private>: the lines are read in the process, by a log hook, and written again in the clear.
#pragma once
#include <cstring>

namespace gm20b {

struct CADebugOptions {
    const char *(*name)(unsigned index);   // CAGetDebugOptionEnvVariableName: null past the table's end
    void (*set)(unsigned index, bool on);  // CASetDebugOption
};

inline constexpr unsigned kNoCADebugOption = ~0u;
// More options than any QuartzCore has had (300 on 24B119): where a table with no end stops being read
inline constexpr unsigned kCADebugOptionLimit = 4096;

inline unsigned caDebugOption(const CADebugOptions &ca, const char *wanted)
{
    for (unsigned i = 0; i < kCADebugOptionLimit; ++i) {
        const char *name = ca.name(i);
        if (!name)
            return kNoCADebugOption;
        if (strcmp(name, wanted) == 0)
            return i;
    }
    return kNoCADebugOption;
}

// Both options on or off. False, with neither touched, when this QuartzCore's table lacks one of them.
inline bool caPassLog(const CADebugOptions &ca, bool on)
{
    const unsigned offscreens = caDebugOption(ca, "CA_PRINT_OFFSCREENS");
    const unsigned memoryless = caDebugOption(ca, "CA_PRINT_MEMORYLESS_OFFSCREENS");
    if (offscreens == kNoCADebugOption || memoryless == kNoCADebugOption)
        return false;
    // the memoryless option only widens what the other prints: it is set while the other is off
    if (on) {
        ca.set(memoryless, true);
        ca.set(offscreens, true);
    } else {
        ca.set(offscreens, false);
        ca.set(memoryless, false);
    }
    return true;
}

// Core Animation's compute paths over imageblocks, which the Switch's cache patch turns on for 24B119
// (switch_ui_scale_sites_24B119.h, QuartzCore), by Apple's own options for them: the blur chain's and the variable
// blur pyramid's. QuartzCore reads each option where it chooses the path, so the next frame takes the other one. False,
// with neither touched, when this QuartzCore's table lacks one of them.
inline bool caComputePaths(const CADebugOptions &ca, bool on)
{
    const unsigned chain = caDebugOption(ca, "CA_DISABLE_COMPUTE_BLUR");
    const unsigned pyramid = caDebugOption(ca, "CA_DISABLE_COMPUTE_DOWNSAMPLE_BLUR");
    if (chain == kNoCADebugOption || pyramid == kNoCADebugOption)
        return false;
    ca.set(chain, !on);
    ca.set(pyramid, !on);
    return true;
}

// Whether a log message is a pass line: "[<render>][RENDER" or "[<render>][COMPUTE", as prepare_destination_ begins one
inline bool caPassLine(const char *text)
{
    if (*text != '[')
        return false;
    ++text;
    if (*text < '0' || *text > '9')
        return false;
    while (*text >= '0' && *text <= '9')
        ++text;
    if (text[0] != ']' || text[1] != '[')
        return false;
    return strncmp(text + 2, "RENDER", 6) == 0 || strncmp(text + 2, "COMPUTE", 7) == 0;
}

}  // namespace gm20b
