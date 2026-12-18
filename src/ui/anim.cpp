// Vigil UI — the global motion level (anim.h). Defined in widgets.cpp until P7C-1 removed the C++
// interface's widgets; moved here unchanged, as the launcher's motion (motion.h) and the UI fixtures
// read it (P7C_COMPLETION_PLAN.md §10).
#include "anim.h"

#include <algorithm>

namespace vigil::ui {

namespace {
float g_motion = 1.f;
}
float motionLevel() { return g_motion; }
void setMotionLevel(float m) { g_motion = std::clamp(m, 0.f, 1.f); }

}  // namespace vigil::ui
