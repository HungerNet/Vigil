#pragma once
/* Vigil — the C ABI of the Rust engine (vigil_rs.lib; RUST_PLAN.md §6.1, P4_PLAN.md §3.2).
 *
 * Hand-written twin of rust/crates/vigil-ffi/src/abi.rs (no binding generator: the workspace has no
 * third-party dependencies). The two are kept in step by
 *   - VIGIL_RS_ABI_VERSION, bumped whenever a function, a struct or a meaning changes, and
 *   - vigil_rs_layout_digest(): a digest of every struct's size, alignment and field offsets,
 *     which the host recomputes with sizeof/alignof/offsetof (rust_engine.cpp) before using anything.
 *
 * Ownership: inputs are borrowed for the duration of a call; nothing is freed across the boundary.
 * An engine handle is released with vigil_rs_engine_free; every buffer (a dump, a query or parity
 * record, queued log messages, a document) with vigil_rs_buffer_free.
 *
 * ABI 2 (RUST_PLAN.md P5, P5_PLAN.md 3.3): the primary role. vigil_rs_engine_set_paths makes the
 * engine the writer of the user's files; the host read its state through a view and pushed the marks
 * the user edited (both removed in ABI 8), and writes its queued log messages
 * (vigil_rs_engine_take_log). Every ABI 1 function is unchanged.
 *
 * ABI 3 (RUST_PLAN.md P6, P6_PLAN.md 3.4): the services (utilities and identity tools) behind their
 * own handle, run beside the C++ services in shadow mode. vigil_rs_services_run takes a services
 * script (src/shadow/services_script.h) and returns one result line per event; the whole script is
 * parsed first, so a refused script changes nothing. No struct changed: the layout digest is ABI 2's.
 * Every ABI 2 function is unchanged.
 * ABI 4 (RUST_PLAN.md P7A, P7_PLAN.md 3.9): the services switch — the Rust identity service, threaded,
 * behind its own handle with the host's callbacks (below). VigilRsIdentityHost joins the layout digest.
 * Every ABI 3 function and struct is unchanged.
 * ABI 5 (RUST_PLAN.md P7C, P7C_PLAN.md 2.5): the interface - the Rust UI (pages, HUD, shell) behind its own
 * handle, with the host's callbacks (below). VigilRsUiHost and VigilRsUiState join the layout digest. Every
 * ABI 4 function and struct is unchanged.
 * ABI 6 (RUST_PLAN.md P7C-1, P7C_COMPLETION_PLAN.md 3.2): the C++ interface removed - the world highlight's
 * colors come from the Rust theme (vigil_rs_theme_highlight), and two interface commands (16 fixed tick cost,
 * 17 resume). No struct changed: the layout digest is ABI 5's. Every ABI 5 function is unchanged.
 * ABI 7 (RUST_PLAN.md P7D, P7D_PLAN.md 3.1): the runtime reads the Rust engine - its queries
 * (vigil_rs_engine_query: the state, the alerts after a sequence, the players), the engine's declaration
 * without a handle (vigil_rs_schema_document, vigil_rs_schema_warns) and a sixth digest kind (extras: the
 * match tracker, the session start, the marks load state, the stall). No struct changed: the layout
 * digest is ABI 6's. Every ABI 6 function is unchanged.
 * ABI 8 (RUST_PLAN.md P7D completion, P7D_COMPLETION_PLAN.md 3.1): the C++ engine model and its view are
 * gone. Removed: vigil_rs_engine_view, vigil_rs_engine_set_user_marks (the C++ host's copy of the marks)
 * and the shadow role's vigil_rs_engine_set_marks / vigil_rs_engine_load_history. Added:
 * vigil_rs_engine_edit_marks (one marks edit, the interface's own) and vigil_rs_engine_parity (the
 * validation tools' readouts of the engine). No struct changed: the layout digest is ABI 7's.
 * Threading: one handle, one thread at a time (except the identity handle). Every function that does work catches panics: a
 * panic returns VIGIL_RS_PANICKED and poisons the handle (later calls return VIGIL_RS_POISONED). */

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define VIGIL_RS_ABI_VERSION 8u

#define VIGIL_RS_OK 0
#define VIGIL_RS_REFUSED 1   /* null pointer, bad document or frame: nothing changed */
#define VIGIL_RS_PANICKED 2  /* a panic was caught; the engine is poisoned */
#define VIGIL_RS_POISONED 3  /* an earlier call panicked; nothing was done */

/* Digest kinds (vigil-detection/src/digest.rs; the C++ twins, src/shadow/digest.*, went with the view at the
 * P7D completion). */
#define VIGIL_RS_DIGEST_PULSE 1u
#define VIGIL_RS_DIGEST_SWEEP_SLOTS 2u
#define VIGIL_RS_DIGEST_SWEEP 3u
#define VIGIL_RS_DIGEST_MARKS 4u
#define VIGIL_RS_DIGEST_CONFIG 5u
#define VIGIL_RS_DIGEST_EXTRAS 6u /* ABI 7 */

/* ABI 7 query kinds (vigil_rs_engine_query; the records are decoded by src/shadow/engine_queries.cpp). */
#define VIGIL_RS_QUERY_STATE 1u
#define VIGIL_RS_QUERY_ALERTS 2u
#define VIGIL_RS_QUERY_PLAYERS 3u

/* ABI 8 marks edits (vigil_rs_engine_edit_marks) and the kinds of a mark added by name. */
#define VIGIL_RS_EDIT_WATCH 1u
#define VIGIL_RS_EDIT_CONFIRM 2u
#define VIGIL_RS_EDIT_UNCONFIRM 3u
#define VIGIL_RS_EDIT_EXEMPT 4u
#define VIGIL_RS_EDIT_NOTE 5u
#define VIGIL_RS_EDIT_REASONS 6u
#define VIGIL_RS_EDIT_REMOVE 7u
#define VIGIL_RS_EDIT_ADD_BY_NAME 8u
#define VIGIL_RS_MARK_WATCH 0u
#define VIGIL_RS_MARK_CONFIRM 1u
#define VIGIL_RS_MARK_EXEMPT 2u

/* ABI 8 parity readouts (vigil_rs_engine_parity). */
#define VIGIL_RS_PARITY_SUMMARY 1u
#define VIGIL_RS_PARITY_RECORDS 2u
#define VIGIL_RS_PARITY_ENGINE 3u

typedef struct VigilRsEngine VigilRsEngine; /* opaque */

typedef struct VigilRsStr {
    const uint8_t* ptr; /* may be null when len is 0 */
    size_t len;
} VigilRsStr;

/* detection::PlayerFrame, flat. Booleans are 0 / 1 bytes. */
typedef struct VigilRsPlayerFrame {
    int32_t entity_id;
    int32_t held_item;
    int32_t swing_progress;
    int32_t hurt_time;
    int32_t potion_speed;
    int32_t potion_slowness;
    int32_t potion_jump_boost;
    int32_t potion_count;
    int32_t block_below;
    int32_t block_above_head;
    int32_t ping_ms;
    float yaw;
    float pitch;
    float health;
    double pos[3];
    double move_speed_attribute;
    VigilRsStr uuid;
    VigilRsStr name;
    uint8_t is_local;
    uint8_t is_teammate;
    uint8_t server_position;
    uint8_t on_ground;
    uint8_t sprinting;
    uint8_t sneaking;
    uint8_t using_item;
    uint8_t blocking;
    uint8_t invisible;
    uint8_t riding;
    uint8_t in_water;
    uint8_t in_lava;
    uint8_t on_ladder;
    uint8_t in_web;
    uint8_t dead;
    uint8_t swing_in_progress;
    uint8_t potions_known;
    uint8_t potion_particles;
    uint8_t sprint_modifier;
    uint8_t wall_near;
    uint8_t wall_mask;
    uint8_t burning;
    uint8_t tab_known;
    uint8_t tab_listed;
} VigilRsPlayerFrame;

/* detection::WorldFrame, flat. `context` is a GameContext value (0-4). */
typedef struct VigilRsFrame {
    int64_t tick;
    double time_ms;
    int32_t skipped_ticks;
    uint8_t context;
    uint8_t world_changed;
    VigilRsStr context_detail;
    const VigilRsPlayerFrame* players;
    size_t player_count;
    const VigilRsStr* chat;
    size_t chat_count;
} VigilRsFrame;

/* A UTF-16 range: a Windows path exactly as the host opens it (std::filesystem::path::wstring()). */
typedef struct VigilRsWStr {
    const uint16_t* ptr; /* may be null when len is 0 */
    size_t len;
} VigilRsWStr;

/* A Rust-owned buffer; release with vigil_rs_buffer_free. */
typedef struct VigilRsBuffer {
    uint8_t* ptr;
    size_t len;
} VigilRsBuffer;

uint32_t vigil_rs_abi_version(void);
uint64_t vigil_rs_layout_digest(void);
VigilRsStr vigil_rs_build_info(void);
uint32_t vigil_rs_panic_unwinds(void);

int32_t vigil_rs_engine_new(VigilRsEngine** out);
void vigil_rs_engine_free(VigilRsEngine* engine);
int32_t vigil_rs_engine_check_schema(VigilRsEngine* engine, VigilRsStr schema_document);
int32_t vigil_rs_engine_set_config(VigilRsEngine* engine, VigilRsStr config_document);
int32_t vigil_rs_engine_reset_session(VigilRsEngine* engine, double now_ms);
int32_t vigil_rs_engine_world_changed(VigilRsEngine* engine);
int32_t vigil_rs_engine_frame(VigilRsEngine* engine, const VigilRsFrame* frame);
int32_t vigil_rs_engine_digest(VigilRsEngine* engine, uint32_t kind, uint64_t slot, uint64_t* out);
int32_t vigil_rs_engine_dump(VigilRsEngine* engine, VigilRsBuffer* out);
void vigil_rs_buffer_free(VigilRsBuffer buffer);
size_t vigil_rs_engine_message(VigilRsEngine* engine, uint8_t* buf, size_t cap);
/* ABI 2: the primary role. */
int32_t vigil_rs_engine_set_paths(VigilRsEngine* engine, VigilRsWStr history_path, VigilRsWStr marks_path, VigilRsWStr journal_directory);
int32_t vigil_rs_engine_flush_history(VigilRsEngine* engine);
int32_t vigil_rs_engine_take_log(VigilRsEngine* engine, VigilRsBuffer* out);
/* Test entry (tests/shadow_tests.cpp, tools/shadow): panics inside the guard. Never called by the DLL. */
int32_t vigil_rs_engine_selftest_panic(VigilRsEngine* engine);

/* ABI 3: the services. */
typedef struct VigilRsServices VigilRsServices; /* opaque */
int32_t vigil_rs_services_new(VigilRsServices** out);
void vigil_rs_services_free(VigilRsServices* services);
int32_t vigil_rs_services_run(VigilRsServices* services, VigilRsStr script, VigilRsBuffer* out);
size_t vigil_rs_services_message(VigilRsServices* services, uint8_t* buf, size_t cap);
/* Test entry (tests/services_tests.cpp): panics inside the guard. Never called by the DLL. */
int32_t vigil_rs_services_selftest_panic(VigilRsServices* services);

/* ABI 4: the Rust identity service drives (RUST_PLAN.md P7A, P7_PLAN.md 3.3). The threaded service
 * calls the host back: `config` (the settings a section reads; answer with
 * vigil_rs_identity_config_put), `fetch` (one HTTPS GET; answer with vigil_rs_fetch_put), `log` (an
 * "identity" log line), `tap` (every section: its services-script event, result and view lines) and
 * `clock` (epoch milliseconds; null: the system clock). Any callback may be null. They are called from
 * any thread; `config`, `clock` and `tap` under the service's lock (they must not call the service);
 * none may throw. Unlike the other handles, an identity handle is used by several threads at once.
 * vigil_rs_identity_free never waits for the worker: a request in flight completes (calling `fetch`'s
 * caller and `log` afterwards), so the callbacks' context must outlive it. */
typedef struct VigilRsIdentity VigilRsIdentity;                    /* opaque */
typedef struct VigilRsIdentityConfigOut VigilRsIdentityConfigOut;  /* opaque, valid during `config` */
typedef struct VigilRsFetchOut VigilRsFetchOut;                    /* opaque, valid during `fetch` */
typedef struct VigilRsIdentityHost {
    void* context;
    void (*config)(void* context, VigilRsIdentityConfigOut* out);
    void (*fetch)(void* context, VigilRsStr url, VigilRsFetchOut* out);
    void (*log)(void* context, VigilRsStr line);
    void (*tap)(void* context, VigilRsStr event, VigilRsStr result, VigilRsStr view);
    double (*clock)(void* context);
    uint32_t pause_ms;
} VigilRsIdentityHost;
void vigil_rs_identity_config_put(VigilRsIdentityConfigOut* out, uint8_t skin_denick, uint8_t auto_lookup, uint8_t number_denick,
                                  uint8_t announce, VigilRsStr bordic_key);
void vigil_rs_fetch_put(VigilRsFetchOut* out, uint8_t ok, int32_t status, VigilRsStr body, VigilRsStr error);
int32_t vigil_rs_identity_new(const VigilRsIdentityHost* host, VigilRsIdentity** out);
void vigil_rs_identity_free(VigilRsIdentity* identity);
int32_t vigil_rs_identity_observe(const VigilRsIdentity* identity, VigilRsStr key, VigilRsStr name, VigilRsStr uuid, VigilRsStr textures);
int32_t vigil_rs_identity_request(const VigilRsIdentity* identity, VigilRsStr key);
int32_t vigil_rs_identity_chat(const VigilRsIdentity* identity, VigilRsStr line);
int32_t vigil_rs_identity_reset(const VigilRsIdentity* identity);
int32_t vigil_rs_identity_stop(const VigilRsIdentity* identity); /* joins the worker */
int32_t vigil_rs_identity_take(const VigilRsIdentity* identity, VigilRsBuffer* out);   /* u32 count, then u32 length + bytes each */
int32_t vigil_rs_identity_view(const VigilRsIdentity* identity, VigilRsBuffer* out);   /* the full view */
int32_t vigil_rs_identity_digest(const VigilRsIdentity* identity, uint64_t* out);      /* everything (id.final) */
int32_t vigil_rs_identity_status(const VigilRsIdentity* identity); /* OK; POISONED; PANICKED: the worker panicked (then poisoned) */
size_t vigil_rs_identity_message(const VigilRsIdentity* identity, uint8_t* buf, size_t cap);
/* Test entry: 0 panics inside this call; 1 makes the worker panic on its next job. Never called by the DLL. */
int32_t vigil_rs_identity_selftest_panic(const VigilRsIdentity* identity, uint32_t place);

/* ABI 5: the Rust interface (RUST_PLAN.md P7C, P7C_PLAN.md 2.5). The host answers `query` with a wire
 * record (vigil-app/src/wire.rs; a u32 length and the bytes per field) through vigil_rs_out_put, and
 * performs `action`s (settings writes, report, folders, new session, trace, log, identity request,
 * activity). Both are called only from inside a vigil_rs_ui_* call, on its thread; they must not
 * throw or call the interface. `fonts` are the four faces (Regular, Medium, SemiBold, Display
 * SemiBold), valid for the life of the process (module resources). One thread uses the handle (the
 * game's client thread, which also runs the engine and renders). A panic poisons the interface and
 * restores the GL state a frame in progress saved. */
typedef struct VigilRsUi VigilRsUi;   /* opaque */
typedef struct VigilRsOut VigilRsOut; /* opaque, valid during `query` */
typedef struct VigilRsUiHost {
    void* context;
    void (*query)(void* context, uint32_t kind, VigilRsStr arg, VigilRsOut* out);
    int32_t (*action)(void* context, uint32_t kind, VigilRsStr arg, double number);
    VigilRsStr fonts[4];
} VigilRsUiHost;
typedef struct VigilRsUiState {
    uint64_t frames;
    uint8_t open;
    uint8_t close_finished;
    uint8_t text_input_active;
    uint8_t cursor; /* 0 arrow, 1 hand, 2 text, 3 resize */
} VigilRsUiState;
void vigil_rs_out_put(VigilRsOut* out, VigilRsStr data);
int32_t vigil_rs_ui_new(const VigilRsUiHost* host, VigilRsUi** out);
void vigil_rs_ui_free(VigilRsUi* ui);
/* One frame. `engine`: the running engine (null: none); the marks edits of the frame are applied to it
 * afterwards (a panic there poisons the engine, not the interface). */
int32_t vigil_rs_ui_render(VigilRsUi* ui, VigilRsEngine* engine, uint64_t generation, int32_t width, int32_t height, double now_ms,
                           uint32_t in_game_hud);
/* 1 move (a, b), 2 button (a button, b down, c, d), 3 wheel (f), 4 char (a), 5 key (a vk, b down, c ctrl, d shift). */
int32_t vigil_rs_ui_input(VigilRsUi* ui, uint32_t kind, int32_t a, int32_t b, int32_t c, int32_t d, double f);
/* 1 open, 2 request close, 3 force close, 4 acknowledge closed, 5 focus player, 6 open to, 7 open search,
 * 8 preview option, 9 activation, 10 notify, 11 release graphics, 12 preview framebuffer, 13 records folder,
 * 14 initialize, 15 the labels' wall clock (s1 epoch ms; the preview harness only), and since ABI 6:
 * 16 fixed tick cost (s1 "1": the pages show it as 0; the preview harness's references only), 17 resume (a
 * fresh interface that replaced a failed one: the alerts and the match briefing the engine already has
 * are not announced again). Trace kinds: 1 focus, 2 search results (arg: the query), 3 navigation state,
 * 4 labels. */
int32_t vigil_rs_ui_command(VigilRsUi* ui, uint32_t kind, VigilRsStr s1, VigilRsStr s2, VigilRsStr s3, VigilRsStr s4);
int32_t vigil_rs_ui_state(VigilRsUi* ui, VigilRsUiState* out);
/* Test harness probes: 1 focus, 2 search results for `arg`, 3 navigation state (text, a Rust-owned buffer). */
int32_t vigil_rs_ui_trace(VigilRsUi* ui, VigilRsEngine* engine, uint32_t kind, VigilRsStr arg, VigilRsBuffer* out);
size_t vigil_rs_ui_message(const VigilRsUi* ui, uint8_t* buf, size_t cap);
/* Test entry: 1 the next frame panics after GL begin; 2 next input; 3 next command; 4 the next marks
 * application (poisons the engine). Never called by the DLL. */
int32_t vigil_rs_ui_selftest_panic(VigilRsUi* ui, uint32_t place);

/* ABI 6 (RUST_PLAN.md P7C-1, P7C_COMPLETION_PLAN.md 3.2): the world highlight's colors, from the interface's
 * theme (the library's, kept current by the interface's frames): the severity color for `confidence`
 * (0..100) and the verdict color, each 0xRRGGBB (channels rounded from 0..1). No handle: it works while no
 * interface exists (the default theme until one applied the settings). Refused (null out) or panicked:
 * nothing written. Any thread; it reads the theme under its lock. */
int32_t vigil_rs_theme_highlight(float confidence, uint32_t* severity_rgb, uint32_t* verdict_rgb);

/* ABI 7 (RUST_PLAN.md P7D, P7D_PLAN.md 3.1): what the runtime reads of the engine, as a little-endian
 * record in a Rust-owned buffer (text: u32 length + bytes). VIGIL_RS_QUERY_STATE (arg ignored): u64 alert
 * sequence, u64 match count, f64 match start, f64 last frame time, u8 in match, u8 marks read-only, text
 * marks load note. VIGIL_RS_QUERY_ALERTS: the alerts with a sequence after `arg`, oldest first - u32 count,
 * then each: u64 seq, text player key, text name, i32 check, text check name, f32 confidence, u32 n + n
 * texts reasons, u8 confirmed, u8 watched. VIGIL_RS_QUERY_PLAYERS (arg ignored): every session record in
 * session order - u32 count, then each: text key, text name, i32 entity id, u8 present, u8 local, u8
 * participant, u8 in this game, f32 suspicion, f32 peak suspicion, i32 scenes seen, i32 prior detections,
 * u8 watched, u8 confirmed, u8 exempt, text the mark's first reason. An unknown kind or a null out is
 * refused (an empty buffer); a panic poisons the engine. */
int32_t vigil_rs_engine_query(VigilRsEngine* engine, uint32_t kind, uint64_t arg, VigilRsBuffer* out);
/* The engine's declaration (the vigil-engine-schema document, byte for byte what schemaToJson(schema, 2)
 * writes for it) in a Rust-owned buffer. No handle; any thread. */
int32_t vigil_rs_schema_document(VigilRsBuffer* out);
/* Whether parameter `index`'s warning shows at `value` (*shows 1 or 0). Refused for a parameter without a
 * warning or a null `shows` (nothing written). No handle; any thread. */
int32_t vigil_rs_schema_warns(uint32_t index, double value, uint8_t* shows);

/* ABI 8 (RUST_PLAN.md P7D completion, P7D_COMPLETION_PLAN.md 3.1): one marks edit, exactly the interface's
 * (vigil-app state::apply_edits; the engine saves the marks file when it has paths). The record, little-
 * endian (text: u32 length + bytes): u32 op (VIGIL_RS_EDIT_*), text key, text name, u8 on, u32 n + n texts
 * reasons, f32 confidence, text note, u32 kind (VIGIL_RS_MARK_*, for ADD_BY_NAME), text known key. Every
 * field is present for every op; an unknown op or kind, a short record or trailing bytes is refused and
 * changes nothing. A panic poisons the engine. */
int32_t vigil_rs_engine_edit_marks(VigilRsEngine* engine, VigilRsStr edit);
/* The validation tools' readouts (VigilParity, VigilShadow), in a Rust-owned buffer.
 * VIGIL_RS_PARITY_SUMMARY: vigil-parity's summary line for the label `arg` (text with its newline).
 * VIGIL_RS_PARITY_RECORDS (arg ignored): i32 profiles captured, i32 round-trip failures, text profile lines,
 * i32 players with history, text prior lines - the records part of vigil-parity's sinks.
 * VIGIL_RS_PARITY_ENGINE (arg ignored): the full dump's first line (the engine's flags: tick, time,
 * context, phase, scene, active, recording, stalled, monitoring), with its newline. An unknown kind or a
 * null out is refused (an empty buffer); a panic poisons the engine. */
int32_t vigil_rs_engine_parity(VigilRsEngine* engine, uint32_t kind, VigilRsStr arg, VigilRsBuffer* out);
#ifdef __cplusplus
}
#endif
