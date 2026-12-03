// SPDX-License-Identifier: MIT
// Core Animation's variable blur pyramid on the facade over the kernel model, call for call as 24B119's
// CA::OGL::MetalContext::create_variable_blur_mip_surface records it (facade_compute.h encodePyramid): one private
// mipmapped texture made to be rendered, sampled and written through imageblock slices, read at slot 0 and stored a
// level at a time through slot 1 in one encoder. The records name each level's view (pack.h kernelLevelView), which
// device_level_views_test.cpp holds to the headers the dispatch binds.
#include "facade_compute.h"

#include <gtest/gtest.h>
#include <string>
#include <vector>

namespace {

using namespace harness;

constexpr uint32_t kLevels = 4, kCopy = 1, kDown = 2;

id<MTLDevice> gDevice;
id<MTLComputePipelineState> gCopy, gDown;

id<MTLTexture> texture(uint32_t levels, MTLTextureUsage usage)
{
    MTLTextureDescriptor *d = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm
                                                                                 width:96
                                                                                height:64
                                                                             mipmapped:levels > 1];
    d.mipmapLevelCount = levels;
    d.storageMode = MTLStorageModePrivate;
    d.usage = usage;
    return [gDevice newTextureWithDescriptor:d];
}

id<MTLComputePipelineState> state(id<MTLLibrary> library, uint32_t kernel)
{
    MTLComputePipelineDescriptor *d = [MTLComputePipelineDescriptor new];
    d.computeFunction = [library newFunctionWithName:@(kernelName(kernel).c_str())];
    NSError *error = nil;
    id<MTLComputePipelineState> made =
        [gDevice newComputePipelineStateWithDescriptor:d options:MTLPipelineOptionNone reflection:nil error:&error];
    EXPECT_TRUE(made != nil) << (error.description.UTF8String ?: "");
    return made;
}

class FacadePyramid : public ::testing::Test {
protected:
    static void SetUpTestSuite()
    {
        const uint32_t maxThreads = uint32_t([MTLComputePipelineDescriptor new].maxTotalThreadsPerThreadgroup);
        std::vector<gm20b::PackKernel> kernels = {
            pyramidRecord(kCopy, maxThreads, kPyramidCopyThreads, kPyramidCopyBlock, 1, kLevels),
            pyramidRecord(kDown, maxThreads, kPyramidStepThreads, kPyramidStepBlock, kLevels, kLevels)};
        std::vector<gm20b::PackComputeFacts> facts = {kernelFacts(kCopy, maxThreads), kernelFacts(kDown, maxThreads)};
        gDevice = open(writePack(packKey(MTLPixelFormatBGRA8Unorm), kernels, facts));
        ASSERT_TRUE(gDevice != nil);
        metal_complete_states(dir().c_str());
        const std::string bytes = kernelLibrary();
        dispatch_data_t data =
            dispatch_data_create(bytes.data(), bytes.size(), nullptr, DISPATCH_DATA_DESTRUCTOR_DEFAULT);
        NSError *error = nil;
        id<MTLLibrary> library = [gDevice newLibraryWithData:data error:&error];
        ASSERT_TRUE(library != nil) << (error.description.UTF8String ?: "");
        gCopy = state(library, kCopy);
        gDown = state(library, kDown);
    }
};

struct Built {
    MTLCommandBufferStatus status;
    std::string path;
    uint32_t launched;
    size_t jobs;
};

Built build(id<MTLTexture> source, id<MTLTexture> pyramid, id<MTLBuffer> uniforms)
{
    const size_t jobs = kernel_model::model.jobs.size();
    id<MTLCommandBuffer> cb = [[gDevice newCommandQueue] commandBuffer];
    id<MTLComputeCommandEncoder> e = [cb computeCommandEncoder];
    encodePyramid(e, gCopy, gDown, source, pyramid, uniforms, [](PyramidCall, auto &&call) {
        call();
    });
    [e endEncoding];
    [cb commit];
    [cb waitUntilCompleted];
    NSString *path = [(id)cb valueForKey:@"switchMetalPath"];
    return {cb.status, path.UTF8String ?: "", computeLaunches(jobs), kernel_model::model.jobs.size() - jobs};
}

// A kernel's first dispatch in a shape asks for its record, which ends the worker's encoding ahead of the commit
// (facade_glass_frame_test.cpp AStatesFirstDispatchInAShapeIsAskedOnceAndLaterFramesAreWhole): every pyramid after the
// first is one job
TEST_F(FacadePyramid, ThePyramidIsBuiltByItsKernelsOnTheRawPath)
{
    ASSERT_TRUE(gCopy != nil && gDown != nil);
    id<MTLTexture> source = texture(1, MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead);
    id<MTLBuffer> uniforms = [gDevice newBufferWithLength:256 options:MTLResourceStorageModeShared];
    bool first = true;
    for (const MTLTextureUsage writes :
         {kBlockWritesUsage, kBlockWritesUsage, MTLTextureUsage(MTLTextureUsageShaderWrite)}) {
        SCOPED_TRACE(writes);
        id<MTLTexture> pyramid = texture(kLevels, MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead | writes);
        ASSERT_TRUE(pyramid != nil);
        const Built b = build(source, pyramid, uniforms);
        EXPECT_EQ(b.status, MTLCommandBufferStatusCompleted);
        EXPECT_EQ(b.path, "gm20b");
        EXPECT_EQ(b.launched, kLevels - 1) << "the base copy and a dispatch for each level from 2 on";
        if (!first)
            EXPECT_EQ(b.jobs, 1u);
        first = false;
    }
}

}  // namespace
