#include <gmock/gmock.h>
#include <gtest/gtest.h>

#include <string>
#include <vector>

#include "bazel/testing/source_text.h"

using switch_ios::test::Between;
using switch_ios::test::SourceText;
using testing::Contains;
using testing::HasSubstr;
using testing::Not;

namespace {
std::vector<std::string> BandNames(const std::string &path)
{
    const std::string source = SourceText(path);
    const std::string block = Between(source, "static const char *const band_names[] = {", "};");
    std::vector<std::string> names;
    size_t pos = 0;
    while ((pos = block.find('"', pos)) != std::string::npos) {
        const size_t end = block.find('"', pos + 1);
        if (end == std::string::npos) {
            ADD_FAILURE() << "unterminated string literal in band_names of " << path;
            break;
        }
        names.push_back(block.substr(pos + 1, end - pos - 1));
        pos = end + 1;
    }
    return names;
}
}  // namespace

// SpringBoard's main thread blocks synchronously on CHSChronoServicesConnection during boot; clamping chronod to
// background CPU priority starves priority inheritance until watchdogd kills SpringBoard at 60 s.
TEST(SwitchBootBand, NeverThrottlesSpringBoardBootDependencies)
{
    for (const char *tree : {"../xnu-10063.141.1/osfmk/kern/switch_boot_band.c",
                             "../xnu-12377.121.6/osfmk/kern/switch_boot_band.c"}) {
        SCOPED_TRACE(tree);
        const std::vector<std::string> names = BandNames(tree);
        ASSERT_FALSE(names.empty());
        EXPECT_THAT(names, Not(Contains("chronod")));
        EXPECT_THAT(names, Not(Contains("SpringBoard")));
        EXPECT_THAT(names, Not(Contains("backboardd")));
        EXPECT_THAT(names, Contains("mobileassetd"));
        EXPECT_THAT(names, Contains("analyticsd"));
    }
}

TEST(SwitchBootBand, KeepsAsyncBootstrapTasksInXnu12377AndWidgetAppexCheck)
{
    const std::vector<std::string> names_27 = BandNames("../xnu-12377.121.6/osfmk/kern/switch_boot_band.c");
    EXPECT_THAT(names_27, Contains("switch-bootstrap"));
    EXPECT_THAT(names_27, Contains("dpkg"));

    for (const char *tree : {"../xnu-10063.141.1/osfmk/kern/switch_boot_band.c",
                             "../xnu-12377.121.6/osfmk/kern/switch_boot_band.c"}) {
        SCOPED_TRACE(tree);
        const std::string widget_fn =
            switch_ios::test::Body(SourceText(tree), "band_widget_extension(const char *path, const char *name)");
        EXPECT_THAT(widget_fn, HasSubstr("\".appex/\""));
    }
}
