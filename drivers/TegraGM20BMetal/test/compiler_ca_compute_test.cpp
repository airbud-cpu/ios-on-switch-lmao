// SPDX-License-Identifier: MIT
// QuartzCore 24B119's compute kernels (testdata/ca_compute_24B119.corpus: its blur chain's, its variable blur pyramid's
// and its backdrop capture's, each at the threadgroup and imageblock size its caller sets) through the system shader
// compiler's engine, the translator alone: which of them this device makes, and what refuses the rest. A kernel's
// explicit imageblock is compiled for the encoder's size (setImageblockWidth:height:, compute_key.h's ib field), which
// the translator places in the threadgroup's shared memory.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include "TegraGM20BCompilerABI.h"
#include "compiler_requests.h"
#include "../compiler/compiler_engine.h"

#include <gtest/gtest.h>
#include <cstdio>
#include <map>

namespace {

#if SWITCH_CA_COMPUTE_KERNELS

// What refuses a kernel, by a part of the engine's reason; a kernel not named is made. The backdrop capture's kernel is
// one function specialized by a layer state's function constants, as a fragment state is (QuartzCore names each
// "Kbd..._<fragment spec>", get_compute_pipeline_descriptor 0x18449e208): the list names none of those states.
const std::map<std::string, std::string> kRefused = {
    {"backdrop_capture_compute_tile_lph", "NeedsInput(FunctionConstant"},
};

std::string functionOf(const std::string &line)
{
    const size_t at = line.find(" | k ") + 5;
    return line.substr(at, line.find(' ', at) - at);
}

struct CACompute : testing::Test {
    std::string root = compiler_test::systemRoot(getenv("SWITCH_QUARTZCORE"));
    compiler_test::Requests made{root, {}};
    switch_compiler::Engine engine;
    switch_compiler::SystemLibraries system{root};

    void SetUp() override
    {
        std::string why;
        ASSERT_TRUE(engine.open(0, {compiler_test::emptyPack(getenv("TEST_TMPDIR")), root, {}}, why)) << why;
    }

    int32_t compile(const std::string &line, std::string &why, std::string *key = nullptr)
    {
        const std::vector<gm20b::CompileRequest> asked = made.of({line});
        if (asked.size() != 1)
            return why = "the line makes " + std::to_string(asked.size()) + " requests", TegraGM20BCompileFailed;
        if (key)
            *key = asked[0].key;
        switch_compiler::Prepared p;
        if (!switch_compiler::prepare(gm20b::encodeRequest(asked[0]), 0, system, p, why))
            return TegraGM20BCompileFailed;
        std::string entry;
        return engine.compile(p, entry, why);
    }
};

TEST_F(CACompute, EachKernelIsMadeAtItsCallersImageblockSizeOrRefusedForItsNamedReason)
{
    const std::vector<std::string> lines = compiler_test::corpusLines(getenv("SWITCH_CA_COMPUTE"));
    ASSERT_GE(lines.size(), 30u);
    for (const std::string &line : lines) {
        const std::string function = functionOf(line);
        std::string why;
        const int32_t result = compile(line, why);
        fprintf(stderr, "ca-compute: %s %s %s\n", function.c_str(),
                result == TegraGM20BCompileMade      ? "made"
                : result == TegraGM20BCompileRefused ? "refused"
                                                     : "failed",
                why.c_str());
        const auto refused = kRefused.find(function);
        if (refused == kRefused.end()) {
            EXPECT_EQ(result, TegraGM20BCompileMade) << function << ": " << why;
        } else {
            EXPECT_EQ(result, TegraGM20BCompileRefused) << function << ": " << why;
            EXPECT_NE(why.find(refused->second), std::string::npos) << function << ": " << why;
        }
    }
}

TEST_F(CACompute, AKernelsKeyNamesItsImageblockSizeAndTheKernelIsNotMadeWithoutOne)
{
    const std::vector<std::string> lines = compiler_test::corpusLines(getenv("SWITCH_CA_COMPUTE"));
    ASSERT_FALSE(lines.empty());
    const std::string sized = lines[0];
    ASSERT_EQ(functionOf(sized), "blur_copy_compute");
    std::string why, key;
    EXPECT_EQ(compile(sized, why, &key), TegraGM20BCompileMade) << why;
    EXPECT_NE(key.find(" | smp= | ib=32,32"), std::string::npos) << key;

    std::string unsized = sized;
    const size_t at = unsized.find(" ib=32,32");
    ASSERT_NE(at, std::string::npos);
    unsized.erase(at, strlen(" ib=32,32"));
    EXPECT_EQ(compile(unsized, why, &key), TegraGM20BCompileRefused) << why;
    EXPECT_EQ(key.find(" | ib="), std::string::npos) << key;
}

#else

TEST(CACompute, TheKernelsAreQuartzCore24B119s)
{
    GTEST_SKIP() << "QuartzCore 21H461 has its own kernels, which this list does not name";
}

#endif

}  // namespace
