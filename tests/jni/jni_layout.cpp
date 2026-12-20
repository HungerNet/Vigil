// V1 (P9_PLAN.md §4.1): every function slot of the JDK's JNINativeInterface_ (jni.h, offsetof) is the slot
// vigil-jni calls, by name, and the table has the same size. A wrong slot cannot reach a JVM.

#include "../../src/shadow/vigil_tape.h"

#include <jni.h>

#include <cstddef>
#include <cstdio>

int main() {
    int failures = 0, checked = 0;
#define SLOT(name, index)                                                                                         \
    {                                                                                                             \
        const size_t at = offsetof(JNINativeInterface_, name) / sizeof(void*);                                    \
        const int32_t rust = vigil_rs_jni_slot_index(#name);                                                      \
        if (at != static_cast<size_t>(index) || rust != static_cast<int32_t>(index)) {                            \
            std::printf("FAIL %s: jni.h %zu, include %d, vigil-jni %d\n", #name, at, index, rust);                \
            ++failures;                                                                                           \
        }                                                                                                         \
        ++checked;                                                                                                \
    }
#include "jni_slots.inc"
#undef SLOT
    const size_t total = sizeof(JNINativeInterface_) / sizeof(void*);
    if (total != static_cast<size_t>(vigil_rs_jni_slot_count()) || total != static_cast<size_t>(checked)) {
        std::printf("FAIL table size: jni.h %zu, vigil-jni %d, include %d\n", total, vigil_rs_jni_slot_count(), checked);
        ++failures;
    }
    std::printf("jni_layout: %d slots checked, %d failures\n", checked, failures);
    return failures == 0 ? 0 : 1;
}
