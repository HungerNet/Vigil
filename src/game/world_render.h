#pragma once
// Vigil game layer — Suspect Highlight (in-world outlines drawn inside RenderGlobal.renderEntities)
// and over-head markers. Both are drawn by Vigil in world space; nothing in the game (nametags,
// teams, the tab list) is modified.

#include "highlight.h"

#include <jni.h>

#include <functional>

// Returns true and fills `style` when `entityId` should be highlighted.
using HighlightQuery = std::function<bool(int entityId, HighlightStyle& style)>;

bool TryResolveHitboxJni(JNIEnv* env, jobject mcObj);
bool HitboxJniReady();
bool TryInstallRenderGlobalHook(JNIEnv* env, jobject mcObj, jobject classLoader);
bool IsRenderGlobalHookInstalled();
void RenderSuspectHighlights(JNIEnv* env, jobject mcObj, const HighlightQuery& query);
