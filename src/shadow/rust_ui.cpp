#include "rust_ui.h"

#include "rust_engine.h"
#include "vigil_rs.h"
#include "vigil_runtime_abi.h"

#include "../core/log.h"
#include "../core/settings.h"
#include "../identity/identity.h"
#include "resources.h"
#include "../utilities/utilities.h"
#include "core/version.h"

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <cstring>
#include <filesystem>

namespace vigil::shadow {

namespace {

bool g_referenceMode = false;

// The answers' format (vigil-app/src/wire.rs): every field a little-endian u32 length and its bytes;
// numbers are fields of fixed size.
struct Wire {
    std::string d;
    Wire& bytes(const void* p, std::size_t n) {
        const std::uint32_t len = static_cast<std::uint32_t>(n);
        d.append(reinterpret_cast<const char*>(&len), 4);
        d.append(static_cast<const char*>(p), n);
        return *this;
    }
    Wire& str(const std::string& s) { return bytes(s.data(), s.size()); }
    Wire& f64(double v) { return bytes(&v, 8); }
    Wire& u64(std::uint64_t v) { return bytes(&v, 8); }
    Wire& i32(std::int32_t v) { return bytes(&v, 4); }
    Wire& b(bool v) {
        const char c = v ? 1 : 0;
        return bytes(&c, 1);
    }
    Wire& count(std::size_t n) { return u64(static_cast<std::uint64_t>(n)); }
};

// Reads the arguments the interface sends (the same format).
struct Reader {
    const std::uint8_t* p;
    std::size_t n, at = 0;
    bool ok = true;
    std::string field() {
        if (!ok || n - at < 4) { ok = false; return {}; }
        std::uint32_t len = 0;
        std::memcpy(&len, p + at, 4);
        if (n - at - 4 < len) { ok = false; return {}; }
        std::string s(reinterpret_cast<const char*>(p + at + 4), len);
        at += 4 + len;
        return s;
    }
    std::uint64_t u64() {
        const std::string f = field();
        std::uint64_t v = 0;
        if (f.size() == 8) std::memcpy(&v, f.data(), 8); else ok = false;
        return v;
    }
    std::int32_t i32() {
        const std::string f = field();
        std::int32_t v = 0;
        if (f.size() == 4) std::memcpy(&v, f.data(), 4); else ok = false;
        return v;
    }
};

VigilRsStr str(const std::string& s) { return {reinterpret_cast<const std::uint8_t*>(s.data()), s.size()}; }

// Paths go to the interface as UTF-8 (this host keeps them as narrow ANSI strings, which the
// interface's std paths could not read for a name outside ASCII) and come back the same way.
std::string toUtf8Path(const std::string& narrow) {
    if (narrow.empty()) return {};
    try {
        const auto u8 = std::filesystem::path(narrow).u8string();
        return std::string(u8.begin(), u8.end());
    } catch (...) {
        return narrow;
    }
}

std::string fromUtf8Path(const std::string& utf8) {
    if (utf8.empty()) return {};
    try {
        return std::filesystem::u8path(utf8).string();
    } catch (...) {
        return utf8;
    }
}

HMODULE thisModule() {
    HMODULE m = nullptr;
    GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                       reinterpret_cast<LPCSTR>(&thisModule), &m);
    return m;
}

// A font resource of this module (RCDATA 201–204, assets/resources.h); valid for the process.
VigilRsStr fontResource(int id) {
    HMODULE mod = thisModule();
    HRSRC res = FindResourceA(mod, MAKEINTRESOURCEA(id), MAKEINTRESOURCEA(10) /*RT_RCDATA*/);
    if (!res) return {nullptr, 0};
    HGLOBAL data = LoadResource(mod, res);
    const DWORD size = SizeofResource(mod, res);
    const void* ptr = data ? LockResource(data) : nullptr;
    if (!ptr || !size) return {nullptr, 0};
    return {static_cast<const std::uint8_t*>(ptr), size};
}

int typeOf(SettingType t) {
    switch (t) {
        case SettingType::Bool: return 0;
        case SettingType::Int: return 1;
        case SettingType::Float: return 2;
        case SettingType::Choice: return 3;
        case SettingType::Key: return 4;
        case SettingType::Text: return 5;
    }
    return 0;
}

int stateOf(ui::EngineInfo::State s) { return static_cast<int>(s); }
int stateOf(ui::ServicesInfo::State s) { return static_cast<int>(s); }

void profile(Wire& w, const identity::Profile& p) {
    w.str(p.key).str(p.name).str(p.uuid).i32(p.uuidVersion).b(p.nicked);
    w.str(p.textures.skinUrl).str(p.textures.skinHash).str(p.textures.profileId).str(p.textures.profileName);
    w.i32(static_cast<int>(p.skin)).i32(static_cast<int>(p.skinLookup)).str(p.realName).str(p.realUuid).str(p.skinNote);
    w.i32(static_cast<int>(p.numberLookup)).str(p.finalsNumber).str(p.bedsNumber).b(p.finalsChecked).b(p.bedsChecked);
    w.count(p.candidates.size());
    for (const auto& c : p.candidates) w.str(c);
    w.str(p.numberNote).f64(p.updatedMs);
}

Setting* settingAt(Reader& r) {
    const std::uint64_t index = r.u64();
    const std::string key = r.field();
    if (!r.ok) return nullptr;
    const auto& all = Settings::instance().all();
    if (index < all.size() && all[static_cast<std::size_t>(index)]->key == key) return all[static_cast<std::size_t>(index)].get();
    return Settings::instance().find(key);
}

}  // namespace

struct RustUi::Impl {
    VigilRsUi* ui = nullptr;
    ui::Host* host = nullptr;
    std::string marksPath;
    VigilRsUiHost cb{};

    ~Impl() {
        if (ui) vigil_rs_ui_free(ui);
    }

    std::string answer(std::uint32_t kind, const std::string& arg) {
        Wire w;
        Reader r{reinterpret_cast<const std::uint8_t*>(arg.data()), arg.size()};
        auto& S = Settings::instance();
        switch (kind) {
            case 1: {   // the declarations
                w.count(S.all().size());
                for (const auto& sp : S.all()) {
                    const Setting& s = *sp;
                    w.str(s.key).str(s.label).str(s.tooltip).str(s.warning).str(s.group).i32(typeOf(s.type));
                    w.f64(s.range.min).f64(s.range.max).f64(s.range.step).i32(s.range.decimals).str(s.range.unit ? s.range.unit : "");
                    w.count(s.choices.size());
                    for (const auto& c : s.choices) w.str(c);
                    w.b(s.advanced).b(s.deferred).f64(s.def).str(s.textDef);
                }
                break;
            }
            case 2: {   // the values
                w.u64(S.revision()).count(S.all().size());
                for (const auto& sp : S.all()) w.f64(sp->value).str(sp->text).b(sp->warningActive());
                break;
            }
            case 3: w.u64(S.revision()); break;
            case 10: {
                const ui::RuntimeStatus st = host ? host->runtimeStatus() : ui::RuntimeStatus{};
                w.b(st.hosted).f64(st.uptimeSec).b(st.jvmAttached).b(st.clientPump).f64(st.pumpsPerSecond).b(st.presentHook);
                w.i32(st.presentSlots).f64(st.framesPerSecond).b(st.inputHook).b(st.menuHost).b(st.worldHook).b(st.worldHookWanted);
                w.b(st.samplerResolved).count(st.signals.size());
                for (const auto& sg : st.signals) w.str(sg.name).b(sg.available).str(sg.feeds);
                w.b(st.hypixel).str(st.server).b(st.chatReader).i32(st.chatLines).str(toUtf8Path(st.dataDir));
                w.str(st.runtimeVersion).str(st.runtimeBuild).i32(st.bindingsTotal).i32(st.bindingsMissing).i32(st.bindingsObfuscated);
                w.count(st.bindingNotes.size());
                for (const auto& n : st.bindingNotes) w.str(n);
                const ui::EngineInfo& e = st.engine;
                w.i32(stateOf(e.state)).str(e.reason).u64(e.restarts).str(e.buildInfo).u64(e.abi).u64(e.frames).u64(e.queries);
                w.f64(e.hostAvgMicros).f64(e.hostPeakMicros);
                const ui::ServicesInfo& v = st.services;
                w.i32(stateOf(v.state)).str(v.reason).u64(v.restarts).u64(v.calls).u64(v.sections).u64(v.viewChecks).u64(v.requests);
                w.f64(v.avgMicros).f64(v.peakMicros).str(v.buildInfo).u64(v.abi);
                const ui::InterfaceInfo& i = st.iface;
                w.str(i.mode).str(i.reason).u64(i.frames).f64(i.avgMicros).f64(i.peakMicros);
                break;
            }
            case 11: {
                const ui::TraceInfo ti = host ? host->traceInfo() : ui::TraceInfo{};
                w.b(ti.supported).b(ti.active).str(toUtf8Path(ti.path)).i32(ti.frames).u64(ti.bytes).str(ti.stopReason);
                break;
            }
            case 12: w.str(host ? toUtf8Path(host->dataDirectory()) : std::string()); break;
            case 13: w.b(host && host->connectedToHypixel()); break;
            case 14: w.str(host ? host->signalSummary() : std::string()); break;
            case 15: {
                ui::FaceTexture f;
                if (!host || !host->playerFace(arg, f) || !f.texture) return {};
                w.u64(f.texture).f64(f.u0).f64(f.v0).f64(f.u1).f64(f.v1).f64(f.hu0).f64(f.hv0).f64(f.hu1).f64(f.hv1);
                break;
            }
            case 16: w.str(toUtf8Path(marksPath)); break;
            case 17:
                if (g_referenceMode) w.str("1.0-reference").str("reference");
                else w.str(VIGIL_VERSION_STRING).str(VIGIL_BUILD_ID);
                break;
            case 18: {
                const std::int32_t n = r.i32();
                const auto lines = log::recent(static_cast<std::size_t>(n > 0 ? n : 0));
                w.count(lines.size());
                for (const auto& l : lines) {
                    // Each line starts "HH:MM:SS  " (core/log).
                    if (g_referenceMode && l.size() >= 8 && l[2] == ':' && l[5] == ':') w.str("00:00:00" + l.substr(8));
                    else w.str(l);
                }
                break;
            }
            case 20: {
                identity::Profile p;
                if (!identity::Service::instance().find(arg, p)) return {};
                profile(w, p);
                break;
            }
            case 21: {
                identity::Profile p;
                if (!identity::Service::instance().findByName(arg, p)) return {};
                profile(w, p);
                break;
            }
            case 22: {
                const auto list = identity::Service::instance().nicked();
                w.count(list.size());
                for (const auto& p : list) profile(w, p);
                break;
            }
            case 23: {
                const identity::ServiceStats st = identity::Service::instance().stats();
                w.i32(st.requests).i32(st.failures).i32(st.pending).str(st.lastError).f64(st.lastRequestMs);
                break;
            }
            case 30: {
                const std::int32_t which = r.i32(), max = r.i32();
                const auto list = which < 0 ? utilities::Activity::instance().recent(max)
                                           : utilities::Activity::instance().recent(static_cast<utilities::Kind>(which & 3), max);
                w.count(list.size());
                for (const auto& e : list) w.f64(e.timeMs).i32(static_cast<int>(e.kind)).str(e.text).b(e.highlight);
                break;
            }
            case 31: w.i32(utilities::Activity::instance().count(static_cast<utilities::Kind>(r.i32() & 3))); break;
            case 32: {
                const utilities::LiveState l = utilities::liveState();
                w.b(l.hosted).b(l.hypixel).b(l.chatReader).b(l.bedwarsPregame).str(l.mode).i32(l.queueMaxParty).b(l.quickBuyOpen);
                break;
            }
            case 19: {
                // The live JNI shadow's Diagnostics row (P9_PLAN.md §4.3): empty when none started.
                VigilRsBuffer buf{};
                if (vigil_rs_jshadow_report(&buf) != 0) return {};
                std::string bytes(reinterpret_cast<const char*>(buf.ptr), buf.len);
                vigil_rs_buffer_free(buf);
                return bytes;
            }
            default: return {};
        }
        return w.d;
    }

    std::int32_t perform(std::uint32_t kind, const std::string& arg, double number) {
        Reader r{reinterpret_cast<const std::uint8_t*>(arg.data()), arg.size()};
        switch (kind) {
            case 1: { if (Setting* s = settingAt(r)) { s->set(number); return 1; } return 0; }
            case 2: {
                Setting* s = settingAt(r);
                const std::string text = r.field();
                if (!s || !r.ok) return 0;
                s->setText(text);
                return 1;
            }
            case 3: { if (Setting* s = settingAt(r)) { s->reset(); return 1; } return 0; }
            case 10: if (host) host->reportPlayer(arg); return 1;
            case 11: if (host) host->openFolder(fromUtf8Path(arg)); return 1;
            case 12: if (host) host->newSession(); return 1;
            case 13: return host && host->setTraceRecording(number != 0.0) ? 1 : 0;
            case 14: {
                const std::string channel = r.field(), message = r.field();
                if (r.ok) log::write(channel.c_str(), message);
                return 1;
            }
            case 20: identity::Service::instance().requestSkinLookup(arg); return 1;
            case 21: {
                const std::int32_t k = r.i32();
                const std::string text = r.field();
                if (!r.ok) return 0;
                utilities::Activity::instance().add(static_cast<utilities::Kind>(k & 3), text);
                return 1;
            }
            default: return 0;
        }
    }

    // The callbacks: never throw into Rust.
    static void queryCb(void* ctx, std::uint32_t kind, VigilRsStr arg, VigilRsOut* out) {
        try {
            auto* self = static_cast<Impl*>(ctx);
            const std::string a(reinterpret_cast<const char*>(arg.ptr), arg.ptr ? arg.len : 0);
            const std::string ans = self->answer(kind, a);
            vigil_rs_out_put(out, str(ans));
        } catch (...) {
        }
    }
    static std::int32_t actionCb(void* ctx, std::uint32_t kind, VigilRsStr arg, double number) {
        try {
            auto* self = static_cast<Impl*>(ctx);
            const std::string a(reinterpret_cast<const char*>(arg.ptr), arg.ptr ? arg.len : 0);
            return self->perform(kind, a, number);
        } catch (...) {
            return 0;
        }
    }
};

RustUi::RustUi() : impl_(std::make_unique<Impl>()) {}
RustUi::~RustUi() = default;

bool RustUi::check(int st, const char* what) {
    if (st == VIGIL_RS_OK) return true;
    panicked_ = st == VIGIL_RS_PANICKED || st == VIGIL_RS_POISONED;
    std::string msg;
    if (impl_->ui) {
        msg.resize(vigil_rs_ui_message(impl_->ui, nullptr, 0));
        if (!msg.empty()) vigil_rs_ui_message(impl_->ui, reinterpret_cast<std::uint8_t*>(msg.data()), msg.size());
    }
    failure_ = std::string(what) + (st == VIGIL_RS_PANICKED ? " panicked" : st == VIGIL_RS_POISONED ? ": the interface is poisoned" : " was refused") +
               (msg.empty() ? "" : " (" + msg + ")");
    return false;
}

bool RustUi::create(ui::Host* host, const std::string& marksPath) {
    destroy();
    std::uint32_t abi = 0;
    std::string build;
    if (!checkRustLibrary(failure_, abi, build)) return false;
    impl_->host = host;
    impl_->marksPath = marksPath;
    impl_->cb.context = impl_.get();
    impl_->cb.query = &Impl::queryCb;
    impl_->cb.action = &Impl::actionCb;
    const int ids[4] = {VIGIL_RES_FONT_REGULAR, VIGIL_RES_FONT_MEDIUM, VIGIL_RES_FONT_SEMIBOLD, VIGIL_RES_FONT_DISPLAY};
    for (int i = 0; i < 4; ++i) impl_->cb.fonts[i] = fontResource(ids[i]);
    if (!check(vigil_rs_ui_new(&impl_->cb, &impl_->ui), "creating the interface") || !impl_->ui) {
        if (failure_.empty()) failure_ = "the Rust interface could not be created";
        destroy();
        return false;
    }
    if (!command(14)) {
        destroy();
        return false;
    }
    return true;
}

void RustUi::destroy() {
    if (impl_->ui) vigil_rs_ui_free(impl_->ui);
    impl_->ui = nullptr;
}

bool RustUi::exists() const { return impl_->ui != nullptr; }

bool RustUi::render(VigilRsEngine* engine, std::uint64_t generation, int width, int height, double nowMs, bool inGameHud) {
    if (!impl_->ui) return false;
    return check(vigil_rs_ui_render(impl_->ui, engine, generation, width, height, nowMs, inGameHud ? 1u : 0u), "a frame of the interface");
}

bool RustUi::input(std::uint32_t kind, int a, int b, int c, int d, double f) {
    if (!impl_->ui) return false;
    return check(vigil_rs_ui_input(impl_->ui, kind, a, b, c, d, f), "input to the interface");
}

bool RustUi::command(std::uint32_t kind, const std::string& s1, const std::string& s2, const std::string& s3, const std::string& s4) {
    if (!impl_->ui) return false;
    return check(vigil_rs_ui_command(impl_->ui, kind, str(s1), str(s2), str(s3), str(s4)), "a command to the interface");
}

bool RustUi::state(State& out) {
    if (!impl_->ui) return false;
    VigilRsUiState st{};
    if (!check(vigil_rs_ui_state(impl_->ui, &st), "the interface's state")) return false;
    out.frames = st.frames;
    out.open = st.open != 0;
    out.closeFinished = st.close_finished != 0;
    out.textInputActive = st.text_input_active != 0;
    out.cursor = st.cursor;
    return true;
}

std::string RustUi::trace(VigilRsEngine* engine, std::uint32_t kind, const std::string& arg) {
    if (!impl_->ui) return {};
    VigilRsBuffer buf{};
    if (!check(vigil_rs_ui_trace(impl_->ui, engine, kind, str(arg), &buf), "a trace of the interface")) return {};
    std::string out;
    if (buf.ptr) out.assign(reinterpret_cast<const char*>(buf.ptr), buf.len);
    vigil_rs_buffer_free(buf);
    return out;
}

bool RustUi::selftestPanic(std::uint32_t place) {
    if (!impl_->ui) return false;
    return vigil_rs_ui_selftest_panic(impl_->ui, place) == VIGIL_RS_OK;
}

void RustUi::setReferenceMode(bool on) { g_referenceMode = on; }

}  // namespace vigil::shadow
