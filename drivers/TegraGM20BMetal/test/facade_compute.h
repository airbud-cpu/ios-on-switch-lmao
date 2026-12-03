// SPDX-License-Identifier: MIT
// Compute on the facade over the kernel model (facade_harness.h): a library of `kKernels` kernel functions, each
// in the pack for one threadgroup shape of its own (kernel i: i + 1 threads wide), so the facade names each function's AIR
// and keys its states as on the device.
#pragma once
#include "facade_harness.h"
#include "made_metallib.h"
#include "../compute_key.h"
#include "../metallib.h"
#include <string>
#include <vector>

// A function of no device's library: what another device's function is to the facade
@interface HarnessFunction : NSObject {
@public
    NSString *_name;
}
@end
@implementation HarnessFunction

- (NSString *)name
{
    return _name;
}

- (MTLFunctionType)functionType
{
    return MTLFunctionTypeKernel;
}

@end

namespace harness {

constexpr uint32_t kKernels = 8;
// The usage bit Core Animation gives a surface its blur kernels write through imageblock slices, with no ShaderWrite
// (24B119 CA::OGL::MetalContext::create_surface_with_properties 0x1843eaac8, for a BlurStateCompute's surfaces;
// heap_classes.h kBlockWritesOnly). Its variable blur's pyramid gets ShaderWrite (0x1843eaab0).
constexpr MTLTextureUsage kBlockWritesUsage = MTLTextureUsage(0x10000);
constexpr uint8_t kKernelSeed = 0x40;

inline std::string kernelName(uint32_t i)
{
    return "k" + std::to_string(i);
}

inline std::string kernelLibrary()
{
    std::vector<std::string> names;
    for (uint32_t i = 0; i < kKernels; i++)
        names.push_back(kernelName(i));
    return made_metallib::universal(names, kKernelSeed, 0xEE, std::vector<uint8_t>(kKernels, 2));
}

// QMDV01_07's CTA_THREAD_DIMENSION0-2 (clb1c0qmd.h, bits 592-639): words 18 (high half) and 19
constexpr uint32_t kThreadsWord = 18;

// Kernel i's pack record for a state made with `maxThreads` and no constants, dispatched i + 1 threads wide: its QMD names
// the shape, the field a launch is told apart by
inline gm20b::PackKernel kernelRecord(uint32_t i, uint32_t maxThreads)
{
    gm20b::AirHash air;
    air.fill(uint8_t(kKernelSeed + i));
    const uint32_t threads[3] = {i + 1, 1, 1};
    const std::string key = gm20b::computeKey(air, "", maxThreads, false, threads, "", "", "");
    gm20b::PackKernel k = {};
    k.keyHash = gm20b::computeKeyHash(key);
    k.regionWord = -1;
    k.qmd[kThreadsWord] = (i + 1) << 16;
    k.qmd[kThreadsWord + 1] = 1 | 1 << 16;
    return k;
}

// Kernel `i`'s compute state's answers as the pack holds them (PackComputeFacts), so its creation asks no compiler
inline gm20b::PackComputeFacts kernelFacts(uint32_t i, uint32_t maxThreads)
{
    gm20b::AirHash air;
    air.fill(uint8_t(kKernelSeed + i));
    const std::string key = gm20b::computeStateKey(air, "", maxThreads, false);
    return {gm20b::Pack::fnv(key.data(), key.size()), 1024, 32, 0, 0};
}

// Kernel 0's record as Core Animation's compute blur dispatches a kernel: `threads` a threadgroup, made for a `block`
// imageblock, reading BGRA8 texture 0 and writing BGRA8 texture 1
inline gm20b::PackKernel blurRecord(uint32_t maxThreads, const uint32_t threads[3], const uint32_t block[2])
{
    gm20b::AirHash air;
    air.fill(kKernelSeed);
    const gm20b::BoundTexture bound[2] = {{0, MTLPixelFormatBGRA8Unorm, MTLTextureType2D, 1, 1, {2, 3, 4, 5}},
                                          {1, MTLPixelFormatBGRA8Unorm, MTLTextureType2D, 1, 1, {2, 3, 4, 5}}};
    gm20b::PackKernel k = {};
    k.keyHash = gm20b::computeKeyHash(gm20b::computeKey(air, "", maxThreads, false, threads, "",
                                                        gm20b::computeTextures(bound, 2), "", false,
                                                        gm20b::computeImageblock(block)));
    k.regionWord = -1;
    k.qmd[kThreadsWord] = threads[0] << 16;
    k.qmd[kThreadsWord + 1] = threads[1] | threads[2] << 16;
    k.entries = 2;
    k.setBytes = 32;
    for (uint8_t i = 0; i < 2; ++i)
        k.entry[i] = {uint16_t(16 * i), uint8_t(gm20b::KernelTexture), i, 0};
    k.readOnlyEntries = 1u << 0;
    return k;
}

inline uint32_t kernelOfQmd(const uint32_t *qmd)
{
    return (qmd[kThreadsWord] >> 16) - 1;
}

// The compute launches (NVB1C0_SEND_PCAS_A on the compute subchannel) of every job submitted from `first` on
inline uint32_t computeLaunches(size_t first)
{
    constexpr uint32_t kCompute = 1, kSendPcasA = 0x02b4;
    uint32_t n = 0;
    for (size_t j = first; j < kernel_model::model.jobs.size(); ++j) {
        const std::vector<uint32_t> &w = kernel_model::model.jobs[j].words;
        for (size_t i = 0; i < w.size();) {
            const uint32_t h = w[i++], op = h >> 29, count = (h >> 16) & 0x1fff, sub = (h >> 13) & 7,
                           method = (h & 0xfff) << 2;
            if (op == 4)
                continue;
            for (uint32_t k = 0; k < count && i < w.size(); ++k, ++i) {
                const uint32_t m = op == 1 ? method + 4 * k : op == 5 ? method + (k ? 4 : 0) : method;
                n += sub == kCompute && m == kSendPcasA;
            }
        }
    }
    return n;
}

}  // namespace harness
