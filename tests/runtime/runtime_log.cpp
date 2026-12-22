// RUST_PLAN.md P9 (P9_PLAN.md D10, G8): the Rust log writer that core/log forwards to in Vigil.dll
// produces the C++ writer's files and in-memory lines byte for byte (apart from the time stamps), with the
// same rotation; and the Rust data folder is the C++ one, VIGIL_DATA_DIR override included.
//
// Usage: runtime_log <work folder>   (emptied and reused; nothing else is touched)

#include "core/log.h"
#include "core/paths.h"
#include "shadow/rust_log.h"

#include <windows.h>

#include <cstdio>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <string>
#include <vector>

namespace fs = std::filesystem;

namespace {

int g_failures = 0;

void check(bool ok, const std::string& what) {
    if (!ok) {
        ++g_failures;
        std::printf("FAIL: %s\n", what.c_str());
    }
}

std::string readFile(const fs::path& p) {
    std::ifstream in(p, std::ios::binary);
    return std::string(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
}

// A log file without its time stamps ("YYYY-MM-DD HH:MM:SS" at the start of every line).
std::string withoutStamps(const std::string& text, bool& wellFormed) {
    std::string out;
    std::size_t at = 0;
    while (at < text.size()) {
        std::size_t end = text.find('\n', at);
        if (end == std::string::npos) end = text.size();
        const std::string line = text.substr(at, end - at);
        if (line.size() < 19 || line[4] != '-' || line[7] != '-' || line[10] != ' ' || line[13] != ':' ||
            line[16] != ':') {
            wellFormed = false;
        }
        out += line.size() >= 19 ? line.substr(19) : line;
        out += '\n';
        at = end + 1;
    }
    return out;
}

// What one writer leaves behind: every channel file (stamps removed), the rotated file's size, the
// in-memory lines (their "HH:MM:SS" removed).
struct Result {
    std::vector<std::string> files;
    std::uintmax_t oldSize = 0;
    std::vector<std::string> recent;
    bool wellFormed = true;
};

const char* const kChannels[] = {"vigil", "runtime", "engine", "big"};

Result run(const fs::path& dir) {
    std::error_code ec;
    fs::remove_all(dir, ec);
    vigil::log::init(dir.string());
    check(vigil::log::directory() == dir.string(), "directory() is the folder given to init");
    // A channel already above 4 MB rotates before its next line.
    { std::ofstream(dir / "big.log", std::ios::binary) << std::string(4u * 1024u * 1024u + 1u, 'x'); }
    vigil::log::write("vigil", "runtime 1.0 loaded");
    vigil::log::writef("runtime", "a %d %s line", 42, "formatted");
    vigil::log::write("engine", std::string("bytes \xff\x01 and \xc3\xa9", 14));
    vigil::log::write("vigil", "");
    vigil::log::write(nullptr, "no channel: dropped");
    vigil::log::write("big", "after rotation");
    for (int i = 0; i < 205; ++i) vigil::log::writef("runtime", "line %d", i);

    Result r;
    for (const char* ch : kChannels) {
        r.files.push_back(withoutStamps(readFile(dir / (std::string(ch) + ".log")), r.wellFormed));
    }
    r.oldSize = fs::file_size(dir / "big.log.old", ec);
    for (const std::string& line : vigil::log::recent(1000)) r.recent.push_back(line.size() >= 8 ? line.substr(8) : line);
    check(vigil::log::recent(3).size() == 3, "recent(3) gives 3 lines");
    vigil::log::init("");
    return r;
}

void setEnv(const wchar_t* value) { SetEnvironmentVariableW(L"VIGIL_DATA_DIR", value); }

}  // namespace

int main(int argc, char** argv) {
    if (argc < 2) {
        std::printf("usage: runtime_log <work folder>\n");
        return 2;
    }
    const fs::path work = fs::absolute(argv[1]);

    // The data folder: the override, an empty override, none (both read the same known folder).
    setEnv(fs::path(work / "data").wstring().c_str());
    check(vigil::paths::dataDirectory("") == (work / "data").string(), "C++ honours VIGIL_DATA_DIR");
    check(vigil::shadow::rustDataDirectory("") == (work / "data").string(), "Rust honours VIGIL_DATA_DIR");
    setEnv(L"");
    check(vigil::shadow::rustDataDirectory("D:\\dll") == vigil::paths::dataDirectory("D:\\dll"),
          "an empty VIGIL_DATA_DIR is ignored by both");
    setEnv(nullptr);
    check(vigil::shadow::rustDataDirectory("D:\\dll") == vigil::paths::dataDirectory("D:\\dll"),
          "without VIGIL_DATA_DIR both use the known folder");
    check(vigil::paths::dataDirectory("").size() > 6, "the known folder is found");

    // The log: the C++ writer, then the Rust writer through the sink.
    const Result cpp = run(work / "cpp");
    vigil::shadow::installRustLog();
    const Result rust = run(work / "rust");
    vigil::log::setSink(nullptr);

    check(cpp.wellFormed && rust.wellFormed, "every file line starts with a time stamp");
    for (std::size_t i = 0; i < cpp.files.size(); ++i) {
        check(cpp.files[i] == rust.files[i], std::string("the same ") + kChannels[i] + ".log");
    }
    check(!cpp.files[0].empty() && cpp.files[0].find("  runtime 1.0 loaded\n") == 0, "vigil.log has its lines");
    check(cpp.oldSize == 4u * 1024u * 1024u + 1u && rust.oldSize == cpp.oldSize, "both rotate above 4 MB");
    check(cpp.recent.size() == 200 && cpp.recent == rust.recent, "the same 200 newest lines");
    check(!rust.recent.empty() && rust.recent.back() == "  runtime  line 204", "lines are \"HH:MM:SS  channel  message\"");

    std::error_code ec;
    fs::remove_all(work, ec);
    std::printf("runtime_log: %d failure(s)\n", g_failures);
    return g_failures == 0 ? 0 : 1;
}
