#include "diagnostics.h"

#include "json.h"
#include "settings.h"

#include <algorithm>
#include <cmath>
#include <fstream>
#include <iterator>

namespace vigil::diagnostics {

Switches parse(const std::string& configText) {
    Switches out;
    json::Value root;
    if (!json::parse(configText, root) || !root.isObject()) return out;
    const json::Value& values = root.get("settings");
    for (const auto& kv : values.members()) {
        const json::Value& v = kv.second;
        if (kv.first == kRuntimeKey) {
            // Settings::load: a boolean is stored as is; a number goes through Setting::set (Int, 0-2, step 1).
            if (v.isBool()) out.runtime = v.asBool() ? Runtime::Cpp : Runtime::Default;
            else if (v.isNumber() && std::isfinite(v.asNumber())) {
                const double n = std::clamp(std::round(v.asNumber()), 0.0, 2.0);
                out.runtime = static_cast<Runtime>(static_cast<int>(n));
            }
        } else if (kv.first == kJniShadowKey || kv.first == kRecordTapeKey) {
            bool b;
            if (v.isBool()) b = v.asBool();
            else if (v.isNumber()) b = v.asNumber() != 0.0;
            else continue;
            (kv.first == kJniShadowKey ? out.jniShadow : out.recordTape) = b;
        }
    }
    return out;
}

Switches read(const std::string& configPath) {
    std::ifstream in(configPath, std::ios::binary);
    if (!in) return {};
    return parse(std::string(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>()));
}

void registerSettings(Settings& S) {
    S.addInt(kRuntimeKey, "Runtime", 0, {0.0, 2.0, 1.0, 0, ""},
             "Which runtime drives the game integration: 0 = this release's default, 1 = C++, 2 = Rust. Read at start.");
    S.addBool(kJniShadowKey, "JNI shadow", true,
              "Let the Rust adapter read the game beside the C++ one and compare (Status, Diagnostics). Read at start.");
    S.addBool(kRecordTapeKey, "Record the runtime tape", false,
              "Record the runtime's boundary to the tapes folder (at most 10 minutes or 256 MB; contains names and "
              "chat). Read at start.");
}

}  // namespace vigil::diagnostics
