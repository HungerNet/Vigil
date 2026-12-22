#pragma once
// Vigil game layer — Suspect Highlight (in-world outlines drawn inside RenderGlobal.renderEntities)
// and over-head markers. Both are drawn by Vigil in world space; nothing in the game (nametags,
// teams, the tab list) is modified.

#include "highlight.h"
#include "../shadow/jni_shadow.h"

#include <jni.h>

#include <functional>

// Returns true and fills `style` when `entityId` should be highlighted.
using HighlightQuery = std::function<bool(int entityId, HighlightStyle& style)>;

bool TryResolveHitboxJni(JNIEnv* env, jobject mcObj);
bool HitboxJniReady();
bool TryInstallRenderGlobalHook(JNIEnv* env, jobject mcObj, jobject classLoader);
bool IsRenderGlobalHookInstalled();
// The live JNI shadow's S7 (P9_PLAN.md §4.3): with a probe the pass also records its answers (per entity
// asked: id, drawn, marker) and its reads (partial ticks, viewer; per entity drawn: id, interpolated
// position, yaw, relative box and, for a marker, the view angles). It draws exactly as without.
struct HighlightProbe {
    int asked = 0;
    vigil::jshadow::Readout answers;
    vigil::jshadow::Readout reads;
};
void RenderSuspectHighlights(JNIEnv* env, jobject mcObj, const HighlightQuery& query, HighlightProbe* probe = nullptr);
