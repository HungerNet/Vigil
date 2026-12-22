#include "rust_engine.h"

#include "vigil_rs.h"

#include <algorithm>
#include <cstddef>
#include <cstring>
#include <filesystem>

namespace vigil::shadow {

using namespace vigil::detection;

namespace {

// The digests' own step (digest.cpp), over the layout description (vigil-ffi abi.rs `layout`).
std::uint64_t foldAll(const std::vector<std::uint64_t>& v) {
    std::uint64_t h = 1469598103934665603ull;
    for (std::uint64_t x : v) {
        h = (h ^ x) * 1099511628211ull;
        h ^= h >> 32;
    }
    return h;
}

#define VR_SIZE(T) v.push_back(sizeof(T)); v.push_back(alignof(T))
#define VR_AT(T, f) v.push_back(offsetof(T, f))

std::uint64_t localLayoutDigest() {
    std::vector<std::uint64_t> v;
    VR_SIZE(VigilRsStr);
    VR_AT(VigilRsStr, ptr); VR_AT(VigilRsStr, len);
    VR_SIZE(VigilRsPlayerFrame);
    VR_AT(VigilRsPlayerFrame, entity_id); VR_AT(VigilRsPlayerFrame, held_item); VR_AT(VigilRsPlayerFrame, swing_progress);
    VR_AT(VigilRsPlayerFrame, hurt_time); VR_AT(VigilRsPlayerFrame, potion_speed); VR_AT(VigilRsPlayerFrame, potion_slowness);
    VR_AT(VigilRsPlayerFrame, potion_jump_boost); VR_AT(VigilRsPlayerFrame, potion_count); VR_AT(VigilRsPlayerFrame, block_below);
    VR_AT(VigilRsPlayerFrame, block_above_head); VR_AT(VigilRsPlayerFrame, ping_ms); VR_AT(VigilRsPlayerFrame, yaw);
    VR_AT(VigilRsPlayerFrame, pitch); VR_AT(VigilRsPlayerFrame, health); VR_AT(VigilRsPlayerFrame, pos);
    VR_AT(VigilRsPlayerFrame, move_speed_attribute); VR_AT(VigilRsPlayerFrame, uuid); VR_AT(VigilRsPlayerFrame, name);
    VR_AT(VigilRsPlayerFrame, is_local); VR_AT(VigilRsPlayerFrame, is_teammate); VR_AT(VigilRsPlayerFrame, server_position);
    VR_AT(VigilRsPlayerFrame, on_ground); VR_AT(VigilRsPlayerFrame, sprinting); VR_AT(VigilRsPlayerFrame, sneaking);
    VR_AT(VigilRsPlayerFrame, using_item); VR_AT(VigilRsPlayerFrame, blocking); VR_AT(VigilRsPlayerFrame, invisible);
    VR_AT(VigilRsPlayerFrame, riding); VR_AT(VigilRsPlayerFrame, in_water); VR_AT(VigilRsPlayerFrame, in_lava);
    VR_AT(VigilRsPlayerFrame, on_ladder); VR_AT(VigilRsPlayerFrame, in_web); VR_AT(VigilRsPlayerFrame, dead);
    VR_AT(VigilRsPlayerFrame, swing_in_progress); VR_AT(VigilRsPlayerFrame, potions_known); VR_AT(VigilRsPlayerFrame, potion_particles);
    VR_AT(VigilRsPlayerFrame, sprint_modifier); VR_AT(VigilRsPlayerFrame, wall_near); VR_AT(VigilRsPlayerFrame, wall_mask);
    VR_AT(VigilRsPlayerFrame, burning); VR_AT(VigilRsPlayerFrame, tab_known); VR_AT(VigilRsPlayerFrame, tab_listed);
    VR_SIZE(VigilRsFrame);
    VR_AT(VigilRsFrame, tick); VR_AT(VigilRsFrame, time_ms); VR_AT(VigilRsFrame, skipped_ticks); VR_AT(VigilRsFrame, context);
    VR_AT(VigilRsFrame, world_changed); VR_AT(VigilRsFrame, context_detail); VR_AT(VigilRsFrame, players);
    VR_AT(VigilRsFrame, player_count); VR_AT(VigilRsFrame, chat); VR_AT(VigilRsFrame, chat_count);
    VR_SIZE(VigilRsBuffer);
    VR_AT(VigilRsBuffer, ptr); VR_AT(VigilRsBuffer, len);
    VR_SIZE(VigilRsWStr);
    VR_AT(VigilRsWStr, ptr); VR_AT(VigilRsWStr, len);
    // ABI 4 (RUST_PLAN P7A).
    VR_SIZE(VigilRsIdentityHost);
    VR_AT(VigilRsIdentityHost, context); VR_AT(VigilRsIdentityHost, config); VR_AT(VigilRsIdentityHost, fetch);
    VR_AT(VigilRsIdentityHost, log); VR_AT(VigilRsIdentityHost, tap); VR_AT(VigilRsIdentityHost, clock);
    VR_AT(VigilRsIdentityHost, pause_ms);
    // ABI 5 (RUST_PLAN P7C).
    VR_SIZE(VigilRsUiHost);
    VR_AT(VigilRsUiHost, context); VR_AT(VigilRsUiHost, query); VR_AT(VigilRsUiHost, action); VR_AT(VigilRsUiHost, fonts);
    VR_SIZE(VigilRsUiState);
    VR_AT(VigilRsUiState, frames); VR_AT(VigilRsUiState, open); VR_AT(VigilRsUiState, close_finished);
    VR_AT(VigilRsUiState, text_input_active); VR_AT(VigilRsUiState, cursor);
    return foldAll(v);
}

#undef VR_SIZE
#undef VR_AT

VigilRsStr str(const std::string& s) { return {reinterpret_cast<const std::uint8_t*>(s.data()), s.size()}; }

std::uint8_t b(bool v) { return v ? 1 : 0; }

// A path as this host opens it: std::filesystem interprets the narrow string (ANSI code page) and
// opens the resulting UTF-16 name. That name is what the Rust engine gets.
std::wstring wideOf(const std::string& path) {
    if (path.empty()) return {};
    return std::filesystem::path(path).wstring();
}

VigilRsWStr wstr(const std::wstring& w) {
    static_assert(sizeof(wchar_t) == sizeof(std::uint16_t), "UTF-16 wchar_t (Windows)");
    return {reinterpret_cast<const std::uint16_t*>(w.data()), w.size()};
}

std::string take(VigilRsBuffer& buf) {
    std::string out;
    if (buf.ptr) out.assign(reinterpret_cast<const char*>(buf.ptr), buf.len);
    vigil_rs_buffer_free(buf);
    buf = VigilRsBuffer{};
    return out;
}

}  // namespace

struct RustEngine::Impl {
    VigilRsEngine* engine = nullptr;
    // Marshalling buffers, reused every frame.
    std::vector<VigilRsPlayerFrame> players;
    std::vector<VigilRsStr> chat;

    ~Impl() {
        if (engine) vigil_rs_engine_free(engine);
    }
};

RustEngine::RustEngine() : impl_(std::make_unique<Impl>()) {}

VigilRsEngine* RustEngine::handle() const { return impl_->engine; }
RustEngine::~RustEngine() = default;

bool RustEngine::check(int st, const char* what) {
    if (st == VIGIL_RS_OK) return true;
    std::string msg;
    if (impl_->engine) {
        msg.assign(512, '\0');
        const std::size_t n = vigil_rs_engine_message(impl_->engine, reinterpret_cast<std::uint8_t*>(msg.data()), msg.size());
        msg.resize(std::min(n, msg.size()));
    }
    if (st == VIGIL_RS_PANICKED || st == VIGIL_RS_POISONED) {
        panicked_ = true;
        failure_ = std::string("the Rust engine panicked in ") + what + " (caught; the game is unaffected): " + msg;
    } else {
        failure_ = std::string("the Rust engine refused ") + what + ": " + msg;
    }
    return false;
}

bool checkRustLibrary(std::string& failure, std::uint32_t& abi, std::string& buildInfo) {
    abi = vigil_rs_abi_version();
    const VigilRsStr info = vigil_rs_build_info();
    buildInfo.assign(reinterpret_cast<const char*>(info.ptr), info.len);
    if (abi != VIGIL_RS_ABI_VERSION) {
        failure = "C ABI version " + std::to_string(abi) + ", this build expects " + std::to_string(VIGIL_RS_ABI_VERSION);
        return false;
    }
    if (vigil_rs_layout_digest() != localLayoutDigest()) {
        failure = "the C and Rust declarations of the boundary structs differ (layout digest)";
        return false;
    }
    if (vigil_rs_panic_unwinds() != 1) {
        failure = "the Rust library was built with panic = \"abort\"; a panic could not be caught";
        return false;
    }
    return true;
}

bool RustEngine::create() {
    destroy();
    failure_.clear();
    panicked_ = false;
    if (!checkRustLibrary(failure_, abi_, buildInfo_)) return false;
    if (!check(vigil_rs_engine_new(&impl_->engine), "engine creation") || !impl_->engine) {
        if (failure_.empty()) failure_ = "the Rust engine could not be created";
        return false;
    }
    exists_ = true;
    return true;
}

void RustEngine::destroy() {
    if (impl_->engine) vigil_rs_engine_free(impl_->engine);
    impl_->engine = nullptr;
    exists_ = false;
}

bool RustEngine::checkSchema(const ConfigSchema& schema) {
    const std::string doc = schemaToJson(schema, 2);
    return check(vigil_rs_engine_check_schema(impl_->engine, str(doc)), "the engine schema");
}

bool RustEngine::setConfig(const EngineConfig& config) {
    const std::string doc = configToJson(config, -1);
    return check(vigil_rs_engine_set_config(impl_->engine, str(doc)), "a configuration document");
}

bool RustEngine::setPaths(const std::string& historyPath, const std::string& marksPath, const std::string& journalDirectory) {
    const std::wstring h = wideOf(historyPath), m = wideOf(marksPath), j = wideOf(journalDirectory);
    return check(vigil_rs_engine_set_paths(impl_->engine, wstr(h), wstr(m), wstr(j)), "the file paths");
}

bool RustEngine::editMarks(const MarkEdit& e) {
    // The record of vigil_rs.h (vigil-ffi handle.rs decode_edit).
    std::string rec;
    auto u32 = [&rec](std::uint32_t v) { rec.append(reinterpret_cast<const char*>(&v), 4); };
    auto text = [&](const std::string& t) {
        u32(static_cast<std::uint32_t>(t.size()));
        rec += t;
    };
    u32(e.op);
    text(e.key);
    text(e.name);
    rec.push_back(e.on ? 1 : 0);
    u32(static_cast<std::uint32_t>(e.reasons.size()));
    for (const std::string& r : e.reasons) text(r);
    rec.append(reinterpret_cast<const char*>(&e.confidence), 4);
    text(e.note);
    u32(e.kind);
    text(e.knownKey);
    return check(vigil_rs_engine_edit_marks(impl_->engine, str(rec)), "a marks edit");
}

bool RustEngine::parity(std::uint32_t kind, const std::string& arg, std::string& out) {
    VigilRsBuffer buf{};
    const int st = vigil_rs_engine_parity(impl_->engine, kind, str(arg), &buf);
    if (!check(st, "a parity readout")) {
        vigil_rs_buffer_free(buf);
        return false;
    }
    out = take(buf);
    return true;
}

bool RustEngine::flushHistory() { return check(vigil_rs_engine_flush_history(impl_->engine), "a history flush"); }

bool RustEngine::resetSession(double nowMs) {
    return check(vigil_rs_engine_reset_session(impl_->engine, nowMs), "a session reset");
}

bool RustEngine::worldChanged() { return check(vigil_rs_engine_world_changed(impl_->engine), "a world change"); }

namespace {

// The frame as at the ABI, pointing into `players`, `chat` and `f` (RustEngine::frame, the JNI shadow's S4).
VigilRsFrame abiFrame(const WorldFrame& f, std::vector<VigilRsPlayerFrame>& players, std::vector<VigilRsStr>& chat) {
    struct {
        std::vector<VigilRsPlayerFrame>& players;
        std::vector<VigilRsStr>& chat;
    } m{players, chat};
    m.players.resize(f.players.size());
    for (std::size_t i = 0; i < f.players.size(); ++i) {
        const PlayerFrame& p = f.players[i];
        VigilRsPlayerFrame& o = m.players[i];
        o.entity_id = p.entityId;
        o.held_item = p.heldItem;
        o.swing_progress = p.swingProgress;
        o.hurt_time = p.hurtTime;
        o.potion_speed = p.potions.speed;
        o.potion_slowness = p.potions.slowness;
        o.potion_jump_boost = p.potions.jumpBoost;
        o.potion_count = p.potions.count;
        o.block_below = p.blockBelow;
        o.block_above_head = p.blockAboveHead;
        o.ping_ms = p.pingMs;
        o.yaw = p.yaw;
        o.pitch = p.pitch;
        o.health = p.health;
        o.pos[0] = p.pos.x;
        o.pos[1] = p.pos.y;
        o.pos[2] = p.pos.z;
        o.move_speed_attribute = p.moveSpeedAttribute;
        o.uuid = str(p.uuid);
        o.name = str(p.name);
        o.is_local = b(p.isLocal);
        o.is_teammate = b(p.isTeammate);
        o.server_position = b(p.serverPosition);
        o.on_ground = b(p.onGround);
        o.sprinting = b(p.sprinting);
        o.sneaking = b(p.sneaking);
        o.using_item = b(p.usingItem);
        o.blocking = b(p.blocking);
        o.invisible = b(p.invisible);
        o.riding = b(p.riding);
        o.in_water = b(p.inWater);
        o.in_lava = b(p.inLava);
        o.on_ladder = b(p.onLadder);
        o.in_web = b(p.inWeb);
        o.dead = b(p.dead);
        o.swing_in_progress = b(p.swingInProgress);
        o.potions_known = b(p.potionsKnown);
        o.potion_particles = b(p.potionParticles);
        o.sprint_modifier = b(p.sprintModifier);
        o.wall_near = b(p.wallNear);
        o.wall_mask = p.wallMask;
        o.burning = b(p.burning);
        o.tab_known = b(p.tabKnown);
        o.tab_listed = b(p.tabListed);
    }
    m.chat.resize(f.chat.size());
    for (std::size_t i = 0; i < f.chat.size(); ++i) m.chat[i] = str(f.chat[i]);
    VigilRsFrame frame{};
    frame.tick = f.tick;
    frame.time_ms = f.timeMs;
    frame.skipped_ticks = f.skippedTicks;
    frame.context = static_cast<std::uint8_t>(f.context);
    frame.world_changed = b(f.worldChanged);
    frame.context_detail = str(f.contextDetail);
    frame.players = m.players.empty() ? nullptr : m.players.data();
    frame.player_count = m.players.size();
    frame.chat = m.chat.empty() ? nullptr : m.chat.data();
    frame.chat_count = m.chat.size();
    return frame;
}

}  // namespace

void withAbiFrame(const WorldFrame& f, void (*use)(const void* abiFrame, void* context), void* context) {
    std::vector<VigilRsPlayerFrame> players;
    std::vector<VigilRsStr> chat;
    const VigilRsFrame frame = abiFrame(f, players, chat);
    use(&frame, context);
}

bool RustEngine::frame(const WorldFrame& f) {
    Impl& m = *impl_;
    const VigilRsFrame frame = abiFrame(f, m.players, m.chat);
    return check(vigil_rs_engine_frame(m.engine, &frame), "a frame");
}

bool RustEngine::digest(std::uint32_t kind, std::uint64_t slot, std::uint64_t& out) {
    return check(vigil_rs_engine_digest(impl_->engine, kind, slot, &out), "a digest");
}

bool RustEngine::takeLog(std::vector<LogLine>& out, std::uint64_t& dropped) {
    out.clear();
    dropped = 0;
    VigilRsBuffer buf{};
    if (!check(vigil_rs_engine_take_log(impl_->engine, &buf), "the log queue")) return false;
    const std::string bytes = take(buf);
    // u64 dropped, u32 count, then channel and message as u32 length + bytes (vigil-ffi handle.rs).
    std::size_t at = 0;
    auto get = [&](void* dst, std::size_t n) {
        if (bytes.size() - at < n) return false;
        std::memcpy(dst, bytes.data() + at, n);
        at += n;
        return true;
    };
    auto text = [&](std::string& s) {
        std::uint32_t n = 0;
        if (!get(&n, 4) || bytes.size() - at < n) return false;
        s.assign(bytes.data() + at, n);
        at += n;
        return true;
    };
    std::uint32_t count = 0;
    if (!get(&dropped, 8) || !get(&count, 4)) { failure_ = "the Rust engine's log queue was malformed"; return false; }
    for (std::uint32_t i = 0; i < count; ++i) {
        LogLine l;
        if (!text(l.channel) || !text(l.message)) { failure_ = "the Rust engine's log queue was malformed"; return false; }
        out.push_back(std::move(l));
    }
    return true;
}

bool RustEngine::query(std::uint32_t kind, std::uint64_t arg, std::string& out) {
    VigilRsBuffer buf{};
    const int st = vigil_rs_engine_query(impl_->engine, kind, arg, &buf);
    if (!check(st, "a runtime query")) {
        vigil_rs_buffer_free(buf);
        return false;
    }
    out = take(buf);
    return true;
}

bool rustDeclaration(std::string& document, std::string& failure) {
    std::uint32_t abi = 0;
    std::string info;
    if (!checkRustLibrary(failure, abi, info)) return false;
    VigilRsBuffer buf{};
    if (vigil_rs_schema_document(&buf) != VIGIL_RS_OK) {
        vigil_rs_buffer_free(buf);
        failure = "the Rust library did not give its declaration";
        return false;
    }
    document = take(buf);
    return true;
}

bool rustWarns(std::size_t index, double value) {
    std::uint8_t shows = 0;
    if (index > 0xffffffffu) return false;
    return vigil_rs_schema_warns(static_cast<std::uint32_t>(index), value, &shows) == VIGIL_RS_OK && shows == 1;
}

std::string RustEngine::dump() {
    VigilRsBuffer buf{};
    if (vigil_rs_engine_dump(impl_->engine, &buf) != VIGIL_RS_OK) {
        vigil_rs_buffer_free(buf);
        return {};
    }
    return take(buf);
}

bool RustEngine::selftestPanic() { return check(vigil_rs_engine_selftest_panic(impl_->engine), "a self-test"); }

}  // namespace vigil::shadow
