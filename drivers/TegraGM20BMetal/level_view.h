// SPDX-License-Identifier: MIT
// A kernel's texture slot where m2v binds one level of the texture alone (PackKernelEntry::kindLevel): an element of a
// storage slot's level views, through which the function stores into the level it chooses (metal2vulkan
// lower/texture/slot.rs). The driver binds the chain's header of that level (Device::levelViewTic), NVK's descriptor
// of the view m2v makes: RES_VIEW_MIN and MAX_MIP_LEVEL name the level a store through it lands in.
#pragma once
#include "resources.h"

namespace gm20b {

// A one-level texture's level 0 is its own header
inline bool bindsOneLevel(const Texture &t, int level)
{
    return level >= 0 && (t.chain != nullptr || level > 0);
}

// Why a dispatch has no header of level `level` alone of `t`, the texture it reads or stores for the slot's `bound`;
// null where it has one
inline const char *levelViewRefusal(const Texture &t, const Texture *bound, uint32_t level, bool asArray)
{
    if (&t != bound || !t.chain || t.zeta || t.sampled || t.xrPlanes || t.converted() || asArray || t.layers != 1 ||
        t.samples != 1 || t.type != fx::kTexTwoD)
        return "a kernel's view of one level of a texture that is not a plain 2D chain";
    if (level >= t.chain->layout.levels)
        return "a kernel's view of a level its texture does not hold";
    return nullptr;
}

}  // namespace gm20b
