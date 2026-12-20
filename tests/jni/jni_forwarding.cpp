// V2 (P9_PLAN.md §4.1): the recording proxy forwards every JNI function Vigil uses unchanged.
//
// A checking fake JNI (its own function table) logs every argument it receives and answers fixed results.
// One script of calls — through the C++ convenience wrappers (so the `…V` functions with a va_list) and
// through the `…A` functions — runs twice: on the fake directly, and on the proxy around it while a tape
// records. Both runs must give the same fake log and the same results, for every argument type (jboolean
// to jdouble, objects and nulls) and the exception state. Then the tape itself is read back: the proxy
// must have decoded the va_list arguments exactly (a float read as 32 bits instead of the promoted double
// is caught here; P9_PLAN.md §7).

#include "../../src/shadow/vigil_tape.h"

#include <jni.h>

#include <cstdarg>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <map>
#include <string>
#include <vector>

namespace {

std::vector<std::string> g_log;
std::map<jmethodID, std::string> g_sigs;
bool g_pending = false;
int g_next_mid = 1;
char g_utf[] = "h\xc3\xa9llo";

jobject O(uintptr_t v) { return reinterpret_cast<jobject>(v); }
std::string H(const void* p) {
    char b[32];
    std::snprintf(b, sizeof b, "%#llx", static_cast<unsigned long long>(reinterpret_cast<uintptr_t>(p)));
    return b;
}
std::string F(double v) {
    char b[64];
    std::snprintf(b, sizeof b, "%.17g", v);
    return b;
}
void Log(std::string s) { g_log.push_back(std::move(s)); }

// The parameter types of a signature: one letter per parameter (L for objects and arrays).
std::string Params(const std::string& sig) {
    std::string out;
    for (size_t i = 1; i < sig.size() && sig[i] != ')'; ++i) {
        bool array = false;
        while (sig[i] == '[') {
            array = true;
            ++i;
        }
        if (sig[i] == 'L') i = sig.find(';', i);
        out.push_back(array || sig[i] == ';' ? 'L' : sig[i]);
    }
    return out;
}

std::string ArgsV(jmethodID mid, va_list ap) {
    std::string s;
    for (char t : Params(g_sigs[mid])) {
        switch (t) {
            case 'Z': case 'B': case 'C': case 'S': case 'I': s += " " + std::to_string(va_arg(ap, int)); break;
            case 'J': s += " " + std::to_string(va_arg(ap, jlong)); break;
            case 'F': case 'D': s += " " + F(va_arg(ap, double)); break;
            default: s += " " + H(va_arg(ap, jobject)); break;
        }
    }
    return s;
}
std::string ArgsA(jmethodID mid, const jvalue* a) {
    std::string s;
    int i = 0;
    for (char t : Params(g_sigs[mid])) {
        const jvalue& v = a[i++];
        switch (t) {
            case 'Z': s += " " + std::to_string(v.z); break;
            case 'B': s += " " + std::to_string(v.b); break;
            case 'C': s += " " + std::to_string(v.c); break;
            case 'S': s += " " + std::to_string(v.s); break;
            case 'I': s += " " + std::to_string(v.i); break;
            case 'J': s += " " + std::to_string(v.j); break;
            case 'F': s += " " + F(v.f); break;
            case 'D': s += " " + F(v.d); break;
            default: s += " " + H(v.l); break;
        }
    }
    return s;
}

// ── The fake ────────────────────────────────────────────────────────────────────────────────────

jclass JNICALL FindClass(JNIEnv*, const char* n) { Log(std::string("FindClass ") + n); return static_cast<jclass>(O(0x100)); }
jclass JNICALL GetObjectClass(JNIEnv*, jobject o) { Log("GetObjectClass " + H(o)); return static_cast<jclass>(O(0x108)); }
jmethodID Mid(const char* kind, jclass c, const char* n, const char* s) {
    Log(std::string(kind) + " " + H(c) + " " + n + " " + s);
    if (std::strcmp(n, "missing") == 0) return nullptr;
    auto m = reinterpret_cast<jmethodID>(static_cast<uintptr_t>(0x1000 + 8 * g_next_mid++));
    g_sigs[m] = s;
    return m;
}
jmethodID JNICALL GetMethodID(JNIEnv*, jclass c, const char* n, const char* s) { return Mid("GetMethodID", c, n, s); }
jmethodID JNICALL GetStaticMethodID(JNIEnv*, jclass c, const char* n, const char* s) { return Mid("GetStaticMethodID", c, n, s); }
jfieldID JNICALL GetFieldID(JNIEnv*, jclass c, const char* n, const char* s) {
    Log("GetFieldID " + H(c) + " " + n + " " + s);
    return reinterpret_cast<jfieldID>(static_cast<uintptr_t>(0x2000 + std::strlen(n)));
}
jfieldID JNICALL GetStaticFieldID(JNIEnv*, jclass c, const char* n, const char* s) {
    Log("GetStaticFieldID " + H(c) + " " + n + " " + s);
    return reinterpret_cast<jfieldID>(static_cast<uintptr_t>(0x3000 + std::strlen(n)));
}

#define FAMILY(Name, T, result)                                                                               \
    T JNICALL Name##V(JNIEnv*, jobject o, jmethodID m, va_list ap) {                                         \
        Log(#Name "V " + H(o) + " " + H(m) + ArgsV(m, ap));                                                   \
        return result;                                                                                        \
    }                                                                                                         \
    T JNICALL Name##A(JNIEnv*, jobject o, jmethodID m, const jvalue* a) {                                    \
        Log(#Name "A " + H(o) + " " + H(m) + ArgsA(m, a));                                                    \
        return result;                                                                                        \
    }
#define VFAMILY(Name)                                                                                          \
    void JNICALL Name##V(JNIEnv*, jobject o, jmethodID m, va_list ap) {                                      \
        Log(#Name "V " + H(o) + " " + H(m) + ArgsV(m, ap));                                                   \
        if (g_sigs[m] == "()V") g_pending = true; /* the throwing method */                                  \
    }                                                                                                         \
    void JNICALL Name##A(JNIEnv*, jobject o, jmethodID m, const jvalue* a) {                                 \
        Log(#Name "A " + H(o) + " " + H(m) + ArgsA(m, a));                                                    \
    }
FAMILY(CallObjectMethod, jobject, O(0x5000))
FAMILY(CallBooleanMethod, jboolean, JNI_TRUE)
FAMILY(CallIntMethod, jint, -123456789)
FAMILY(CallFloatMethod, jfloat, 3.1415927f)
FAMILY(CallDoubleMethod, jdouble, -2.718281828459045)
VFAMILY(CallVoidMethod)
#define SFAMILY(Name, T, result)                                                                              \
    T JNICALL Name##V(JNIEnv*, jclass o, jmethodID m, va_list ap) {                                          \
        Log(#Name "V " + H(o) + " " + H(m) + ArgsV(m, ap));                                                   \
        return result;                                                                                        \
    }                                                                                                         \
    T JNICALL Name##A(JNIEnv*, jclass o, jmethodID m, const jvalue* a) {                                     \
        Log(#Name "A " + H(o) + " " + H(m) + ArgsA(m, a));                                                    \
        return result;                                                                                        \
    }
SFAMILY(CallStaticObjectMethod, jobject, O(0x5100))
SFAMILY(CallStaticIntMethod, jint, 7)
SFAMILY(NewObject, jobject, O(0x5200))
void JNICALL CallStaticVoidMethodV(JNIEnv*, jclass o, jmethodID m, va_list ap) { Log("CallStaticVoidMethodV " + H(o) + " " + H(m) + ArgsV(m, ap)); }
void JNICALL CallStaticVoidMethodA(JNIEnv*, jclass o, jmethodID m, const jvalue* a) { Log("CallStaticVoidMethodA " + H(o) + " " + H(m) + ArgsA(m, a)); }

jobject JNICALL GetObjectField(JNIEnv*, jobject o, jfieldID f) { Log("GetObjectField " + H(o) + " " + H(f)); return O(0x6000); }
jboolean JNICALL GetBooleanField(JNIEnv*, jobject o, jfieldID f) { Log("GetBooleanField " + H(o) + " " + H(f)); return JNI_FALSE; }
jint JNICALL GetIntField(JNIEnv*, jobject o, jfieldID f) { Log("GetIntField " + H(o) + " " + H(f)); return INT32_MIN; }
jfloat JNICALL GetFloatField(JNIEnv*, jobject o, jfieldID f) { Log("GetFloatField " + H(o) + " " + H(f)); return -0.0f; }
jdouble JNICALL GetDoubleField(JNIEnv*, jobject o, jfieldID f) { Log("GetDoubleField " + H(o) + " " + H(f)); return 1e300; }
jobject JNICALL GetStaticObjectField(JNIEnv*, jclass c, jfieldID f) { Log("GetStaticObjectField " + H(c) + " " + H(f)); return nullptr; }
void JNICALL SetObjectField(JNIEnv*, jobject o, jfieldID f, jobject v) { Log("SetObjectField " + H(o) + " " + H(f) + " " + H(v)); }

jobject JNICALL NewGlobalRef(JNIEnv*, jobject o) { Log("NewGlobalRef " + H(o)); return O(0x7000); }
void JNICALL DeleteGlobalRef(JNIEnv*, jobject o) { Log("DeleteGlobalRef " + H(o)); }
void JNICALL DeleteLocalRef(JNIEnv*, jobject o) { Log("DeleteLocalRef " + H(o)); }
jobject JNICALL NewLocalRef(JNIEnv*, jobject o) { Log("NewLocalRef " + H(o)); return O(0x7100); }
jweak JNICALL NewWeakGlobalRef(JNIEnv*, jobject o) { Log("NewWeakGlobalRef " + H(o)); return O(0x7200); }
void JNICALL DeleteWeakGlobalRef(JNIEnv*, jweak o) { Log("DeleteWeakGlobalRef " + H(o)); }
jboolean JNICALL IsSameObject(JNIEnv*, jobject a, jobject b) { Log("IsSameObject " + H(a) + " " + H(b)); return a == b; }
jboolean JNICALL IsInstanceOf(JNIEnv*, jobject o, jclass c) { Log("IsInstanceOf " + H(o) + " " + H(c)); return JNI_TRUE; }

jboolean JNICALL ExceptionCheck(JNIEnv*) { Log(std::string("ExceptionCheck ") + (g_pending ? "1" : "0")); return g_pending; }
void JNICALL ExceptionClear(JNIEnv*) { Log("ExceptionClear"); g_pending = false; }
jthrowable JNICALL ExceptionOccurred(JNIEnv*) { Log("ExceptionOccurred"); return g_pending ? static_cast<jthrowable>(O(0x8000)) : nullptr; }

jstring JNICALL NewStringUTF(JNIEnv*, const char* s) { Log(std::string("NewStringUTF ") + (s ? s : "(null)")); return static_cast<jstring>(O(0x9000)); }
const char* JNICALL GetStringUTFChars(JNIEnv*, jstring s, jboolean* copy) {
    Log("GetStringUTFChars " + H(s) + (copy ? " copy" : " nocopy"));
    if (copy) *copy = JNI_TRUE;
    return g_utf;
}
void JNICALL ReleaseStringUTFChars(JNIEnv*, jstring s, const char* c) { Log("ReleaseStringUTFChars " + H(s) + (c == g_utf ? " same" : " other")); }
jsize JNICALL GetArrayLength(JNIEnv*, jarray a) { Log("GetArrayLength " + H(a)); return 3; }
jobject JNICALL GetObjectArrayElement(JNIEnv*, jobjectArray a, jsize i) { Log("GetObjectArrayElement " + H(a) + " " + std::to_string(i)); return O(0xA000 + 8 * static_cast<uintptr_t>(i)); }
jclass JNICALL DefineClass(JNIEnv*, const char* n, jobject l, const jbyte* b, jsize len) {
    Log(std::string("DefineClass ") + n + " " + H(l) + " " + std::to_string(len) + " " + std::to_string(b[0]) + " " + std::to_string(b[len - 1]));
    return static_cast<jclass>(O(0xB000));
}
jint JNICALL RegisterNatives(JNIEnv*, jclass c, const JNINativeMethod* m, jint n) {
    std::string s = "RegisterNatives " + H(c);
    for (jint i = 0; i < n; ++i) s += std::string(" ") + m[i].name + m[i].signature + " " + H(m[i].fnPtr);
    Log(s);
    return 0;
}
jint JNICALL PushLocalFrame(JNIEnv*, jint c) { Log("PushLocalFrame " + std::to_string(c)); return c > 100 ? -1 : 0; }
jobject JNICALL PopLocalFrame(JNIEnv*, jobject r) { Log("PopLocalFrame " + H(r)); return O(0xC000); }

JNINativeInterface_ MakeTable() {
    JNINativeInterface_ t{};
#define SET(n) t.n = n
    SET(FindClass); SET(GetObjectClass); SET(GetMethodID); SET(GetStaticMethodID); SET(GetFieldID); SET(GetStaticFieldID);
    SET(CallObjectMethodV); SET(CallObjectMethodA); SET(CallBooleanMethodV); SET(CallBooleanMethodA);
    SET(CallIntMethodV); SET(CallIntMethodA); SET(CallFloatMethodV); SET(CallFloatMethodA);
    SET(CallDoubleMethodV); SET(CallDoubleMethodA); SET(CallVoidMethodV); SET(CallVoidMethodA);
    SET(CallStaticObjectMethodV); SET(CallStaticObjectMethodA); SET(CallStaticIntMethodV); SET(CallStaticIntMethodA);
    SET(CallStaticVoidMethodV); SET(CallStaticVoidMethodA); SET(NewObjectV); SET(NewObjectA);
    SET(GetObjectField); SET(GetBooleanField); SET(GetIntField); SET(GetFloatField); SET(GetDoubleField);
    SET(GetStaticObjectField); SET(SetObjectField);
    SET(NewGlobalRef); SET(DeleteGlobalRef); SET(DeleteLocalRef); SET(NewLocalRef); SET(NewWeakGlobalRef); SET(DeleteWeakGlobalRef);
    SET(IsSameObject); SET(IsInstanceOf); SET(ExceptionCheck); SET(ExceptionClear); SET(ExceptionOccurred);
    SET(NewStringUTF); SET(GetStringUTFChars); SET(ReleaseStringUTFChars); SET(GetArrayLength); SET(GetObjectArrayElement);
    SET(DefineClass); SET(RegisterNatives); SET(PushLocalFrame); SET(PopLocalFrame);
#undef SET
    return t;
}

void JNICALL NativeTick(JNIEnv*, jclass) {}

// ── The script ──────────────────────────────────────────────────────────────────────────────────

std::vector<std::string> Script(JNIEnv* env) {
    std::vector<std::string> r;
    auto R = [&](const std::string& s) { r.push_back(s); };
    g_pending = false;
    g_next_mid = 1;
    g_sigs.clear();
    jclass cls = env->FindClass("net/minecraft/client/Minecraft");
    R(H(cls));
    R(H(env->GetObjectClass(O(0x20))));
    const char* all = "(ZBCSIJFDLjava/lang/Object;[I)";
    jmethodID mo = env->GetMethodID(cls, "o", (std::string(all) + "Ljava/lang/Object;").c_str());
    jmethodID mz = env->GetMethodID(cls, "z", (std::string(all) + "Z").c_str());
    jmethodID mi = env->GetMethodID(cls, "i", (std::string(all) + "I").c_str());
    jmethodID mf = env->GetMethodID(cls, "f", "(FF)F");
    jmethodID md = env->GetMethodID(cls, "d", "(DFD)D");
    jmethodID mv = env->GetMethodID(cls, "v", "(Ljava/lang/String;)V");
    jmethodID mthrow = env->GetMethodID(cls, "t", "()V");
    jmethodID so = env->GetStaticMethodID(cls, "so", "(J)Ljava/lang/Object;");
    jmethodID si = env->GetStaticMethodID(cls, "si", "(SC)I");
    jmethodID sv = env->GetStaticMethodID(cls, "sv", "(B)V");
    jmethodID ctor = env->GetMethodID(cls, "<init>", "(IZ)V");
    R(H(env->GetMethodID(cls, "missing", "()V")));
    jfieldID f1 = env->GetFieldID(cls, "posX", "D");
    jfieldID f2 = env->GetStaticFieldID(cls, "theMinecraft", "Lnet/minecraft/client/Minecraft;");
    R(H(mo) + H(mz) + H(f1) + H(f2));

    const jobject obj = O(0x30), arr = O(0x38);
    R(H(env->CallObjectMethod(obj, mo, JNI_TRUE, static_cast<jbyte>(-2), static_cast<jchar>(0xFFFF), static_cast<jshort>(-3),
                              static_cast<jint>(-4), static_cast<jlong>(-5000000000LL), 1.5f, 2.25, nullptr, arr)));
    R(std::to_string(env->CallBooleanMethod(obj, mz, JNI_FALSE, static_cast<jbyte>(127), static_cast<jchar>(65), static_cast<jshort>(32767),
                                            static_cast<jint>(INT32_MAX), static_cast<jlong>(INT64_MIN), -0.0f, 1e-310, obj, nullptr)));
    R(std::to_string(env->CallIntMethod(obj, mi, JNI_TRUE, static_cast<jbyte>(-128), static_cast<jchar>(0), static_cast<jshort>(-32768),
                                        static_cast<jint>(INT32_MIN), static_cast<jlong>(INT64_MAX), 3.4028235e38f, -1.0 / 3.0, arr, obj)));
    R(F(env->CallFloatMethod(obj, mf, 0.1f, -16777217.0f)));
    R(F(env->CallDoubleMethod(obj, md, 0.1, 0.30000001f, 5e-324)));
    env->CallVoidMethod(obj, mv, O(0x40));
    R(H(env->CallStaticObjectMethod(cls, so, static_cast<jlong>(42))));
    R(std::to_string(env->CallStaticIntMethod(cls, si, static_cast<jshort>(-1), static_cast<jchar>(0x1234))));
    env->CallStaticVoidMethod(cls, sv, static_cast<jbyte>(-1));
    R(H(env->NewObject(cls, ctor, 9, JNI_TRUE)));

    jvalue a[10];
    a[0].z = JNI_TRUE; a[1].b = -7; a[2].c = 0xABCD; a[3].s = -9; a[4].i = 11; a[5].j = -12; a[6].f = 0.1f; a[7].d = -0.2;
    a[8].l = obj; a[9].l = nullptr;
    R(H(env->CallObjectMethodA(obj, mo, a)));
    R(std::to_string(env->CallBooleanMethodA(obj, mz, a)));
    R(std::to_string(env->CallIntMethodA(obj, mi, a)));
    jvalue ff[2]; ff[0].f = 2.5f; ff[1].f = -1e-45f;
    R(F(env->CallFloatMethodA(obj, mf, ff)));
    jvalue dd[3]; dd[0].d = 1.0; dd[1].f = 7.0f; dd[2].d = -0.0;
    R(F(env->CallDoubleMethodA(obj, md, dd)));
    jvalue sv1[1]; sv1[0].l = nullptr;
    env->CallVoidMethodA(obj, mv, sv1);
    jvalue so1[1]; so1[0].j = -1;
    R(H(env->CallStaticObjectMethodA(cls, so, so1)));
    jvalue si1[2]; si1[0].s = 5; si1[1].c = 6;
    R(std::to_string(env->CallStaticIntMethodA(cls, si, si1)));
    jvalue sb[1]; sb[0].b = 3;
    env->CallStaticVoidMethodA(cls, sv, sb);
    jvalue ct[2]; ct[0].i = -1; ct[1].z = JNI_FALSE;
    R(H(env->NewObjectA(cls, ctor, ct)));

    R(H(env->GetObjectField(obj, f1)));
    R(std::to_string(env->GetBooleanField(obj, f1)));
    R(std::to_string(env->GetIntField(obj, f1)));
    R(F(env->GetFloatField(obj, f1)));
    R(F(env->GetDoubleField(obj, f1)));
    R(H(env->GetStaticObjectField(cls, f2)));
    env->SetObjectField(obj, f1, nullptr);
    env->SetObjectField(obj, f1, arr);

    jobject g = env->NewGlobalRef(obj);
    R(H(g));
    env->DeleteGlobalRef(g);
    env->DeleteLocalRef(obj);
    R(H(env->NewLocalRef(arr)));
    jweak w = env->NewWeakGlobalRef(obj);
    R(H(w));
    env->DeleteWeakGlobalRef(w);
    R(std::to_string(env->IsSameObject(obj, obj)) + std::to_string(env->IsSameObject(obj, nullptr)));
    R(std::to_string(env->IsInstanceOf(obj, cls)));

    R(std::to_string(env->ExceptionCheck()));
    env->CallVoidMethod(obj, mthrow);
    R(std::to_string(env->ExceptionCheck()));
    R(H(env->ExceptionOccurred()));
    env->ExceptionClear();
    R(std::to_string(env->ExceptionCheck()));

    jstring s = env->NewStringUTF("Vigil \xc3\xa9");
    R(H(s));
    jboolean copy = JNI_FALSE;
    const char* c = env->GetStringUTFChars(s, &copy);
    R(std::string(c) + std::to_string(copy));
    env->ReleaseStringUTFChars(s, c);
    const char* c2 = env->GetStringUTFChars(s, nullptr);
    env->ReleaseStringUTFChars(s, c2);
    R(std::to_string(env->GetArrayLength(static_cast<jarray>(arr))));
    R(H(env->GetObjectArrayElement(static_cast<jobjectArray>(arr), 2)));
    const jbyte bytes[] = {static_cast<jbyte>(0xCA), static_cast<jbyte>(0xFE), 0, 1, static_cast<jbyte>(0xBE)};
    R(H(env->DefineClass("VigilShim", O(0x48), bytes, static_cast<jsize>(sizeof bytes))));
    JNINativeMethod nm[2] = {{const_cast<char*>("nativeTick"), const_cast<char*>("()V"), reinterpret_cast<void*>(&NativeTick)},
                             {const_cast<char*>("nativeOther"), const_cast<char*>("(I)Z"), nullptr}};
    R(std::to_string(env->RegisterNatives(cls, nm, 2)));
    R(std::to_string(env->PushLocalFrame(16)) + std::to_string(env->PushLocalFrame(1000)));
    R(H(env->PopLocalFrame(obj)));
    R(H(env->PopLocalFrame(nullptr)));
    return r;
}

std::string Join(const std::vector<std::string>& v) {
    std::string s;
    for (const auto& x : v) s += x + "\n";
    return s;
}

}  // namespace

int main(int argc, char** argv) {
    const std::filesystem::path work = argc > 1 ? argv[1] : std::filesystem::temp_directory_path() / "vigil-jni-forwarding";
    std::filesystem::create_directories(work);
    int failures = 0;
    auto Check = [&](bool ok, const char* what) {
        if (!ok) {
            std::printf("FAIL %s\n", what);
            ++failures;
        }
    };

    static JNINativeInterface_ table = MakeTable();
    JNIEnv_ fake{};
    fake.functions = &table;

    g_log.clear();
    const auto direct = Script(&fake);
    const auto direct_log = g_log;

    const auto tape = (work / "forwarding.vtape").wstring();
    const std::string header = "{\"test\": \"jni_forwarding\"}";
    Check(vigil_rs_tape_start(reinterpret_cast<const uint16_t*>(tape.c_str()), tape.size(), reinterpret_cast<const uint8_t*>(header.data()),
                              header.size(), 1ull << 30, 600000) == 0,
          "tape start");
    auto* proxy = reinterpret_cast<JNIEnv*>(vigil_rs_jni_wrap(reinterpret_cast<uintptr_t>(&fake)));
    Check(proxy != &fake, "wrap returns a proxy while recording");
    Check(vigil_rs_jni_unwrap(reinterpret_cast<uintptr_t>(proxy)) == reinterpret_cast<uintptr_t>(&fake), "unwrap");
    g_log.clear();
    const auto proxied = Script(proxy);
    const auto proxied_log = g_log;
    vigil_rs_tape_stop();
    Check(vigil_rs_jni_wrap(reinterpret_cast<uintptr_t>(&fake)) == reinterpret_cast<uintptr_t>(&fake), "no proxy without a recording");

    Check(direct == proxied, "results through the proxy equal the direct results");
    Check(direct_log == proxied_log, "the fake received the same calls and arguments through the proxy");
    if (direct_log != proxied_log) {
        for (size_t i = 0; i < std::max(direct_log.size(), proxied_log.size()); ++i) {
            const std::string a = i < direct_log.size() ? direct_log[i] : "(none)";
            const std::string b = i < proxied_log.size() ? proxied_log[i] : "(none)";
            if (a != b) {
                std::printf("  first difference at %zu:\n    direct  %s\n    proxied %s\n", i, a.c_str(), b.c_str());
                break;
            }
        }
    }

    // The tape: the decoded values (P9_PLAN.md §7: a va_list float read as 32 bits).
    std::ifstream in(work / "forwarding.vtape", std::ios::binary);
    const std::string bytes((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
    VigilRsTapeBuffer buf{};
    Check(vigil_rs_tape_dump(reinterpret_cast<const uint8_t*>(bytes.data()), bytes.size(), &buf) == 0, "tape dump");
    const std::string dump(reinterpret_cast<const char*>(buf.ptr), buf.len);
    vigil_rs_tape_buffer_free(buf);
    std::ofstream(work / "forwarding.txt", std::ios::binary) << "direct log:\n" << Join(direct_log) << "\ntape:\n" << dump;
    const char* expected[] = {
        // CallObjectMethod via va_list: Z B C S I J F D L(null) L
        "> jni CallObjectMethod @4 m1 true b-2 c65535 s-3 -4 -5000000000L 1.5f 2.25 null @5",
        // the A form of the same method
        "> jni CallObjectMethod @4 m1 true b-7 c43981 s-9 11 -12L 0.1f -0.2 @4 null",
        "> jni CallFloatMethod @4 m4 0.1f -16777216.0f",
        "> jni CallDoubleMethod @4 m5 0.1 0.3f 5e-324",
        "> jni CallFloatMethod @4 m4 2.5f -1e-45f",
        "< jni 3.1415927f",
        "< jni -2.718281828459045",
        "> jni DefineClass \"VigilShim\" @20 \"\\xca\\xfe\\x00\\x01\\xbe\"",
        "> jni RegisterNatives",
        "\"nativeTick\" \"()V\"",
        "< jni true",
    };
    for (const char* e : expected) {
        if (dump.find(e) == std::string::npos) {
            std::printf("FAIL the tape lacks: %s\n", e);
            ++failures;
        }
    }
    std::printf("jni_forwarding: %zu calls, %zu results, %d failures (log: %s)\n", direct_log.size(), direct.size(), failures,
                (work / "forwarding.txt").string().c_str());
    return failures == 0 ? 0 : 1;
}
