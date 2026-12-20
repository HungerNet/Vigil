//! The slots of `JNINativeInterface_` (JDK 21 `jni.h`, 235 pointers), in order: generated from the JDK's
//! header once and checked both ways (P9_PLAN.md §4.1, V1): `tests/jni/jni_slots.inc` must equal this table
//! (`vigil-jni` test `slots_match_include`), and the C++ test `jni_layout` checks the include's indices
//! against `offsetof` in the JDK's own header.

pub const SLOT_COUNT: usize = 235;

/// Every slot's name, by index.
pub const SLOT_NAMES: [&str; SLOT_COUNT] = [
    "reserved0",
    "reserved1",
    "reserved2",
    "reserved3",
    "GetVersion",
    "DefineClass",
    "FindClass",
    "FromReflectedMethod",
    "FromReflectedField",
    "ToReflectedMethod",
    "GetSuperclass",
    "IsAssignableFrom",
    "ToReflectedField",
    "Throw",
    "ThrowNew",
    "ExceptionOccurred",
    "ExceptionDescribe",
    "ExceptionClear",
    "FatalError",
    "PushLocalFrame",
    "PopLocalFrame",
    "NewGlobalRef",
    "DeleteGlobalRef",
    "DeleteLocalRef",
    "IsSameObject",
    "NewLocalRef",
    "EnsureLocalCapacity",
    "AllocObject",
    "NewObject",
    "NewObjectV",
    "NewObjectA",
    "GetObjectClass",
    "IsInstanceOf",
    "GetMethodID",
    "CallObjectMethod",
    "CallObjectMethodV",
    "CallObjectMethodA",
    "CallBooleanMethod",
    "CallBooleanMethodV",
    "CallBooleanMethodA",
    "CallByteMethod",
    "CallByteMethodV",
    "CallByteMethodA",
    "CallCharMethod",
    "CallCharMethodV",
    "CallCharMethodA",
    "CallShortMethod",
    "CallShortMethodV",
    "CallShortMethodA",
    "CallIntMethod",
    "CallIntMethodV",
    "CallIntMethodA",
    "CallLongMethod",
    "CallLongMethodV",
    "CallLongMethodA",
    "CallFloatMethod",
    "CallFloatMethodV",
    "CallFloatMethodA",
    "CallDoubleMethod",
    "CallDoubleMethodV",
    "CallDoubleMethodA",
    "CallVoidMethod",
    "CallVoidMethodV",
    "CallVoidMethodA",
    "CallNonvirtualObjectMethod",
    "CallNonvirtualObjectMethodV",
    "CallNonvirtualObjectMethodA",
    "CallNonvirtualBooleanMethod",
    "CallNonvirtualBooleanMethodV",
    "CallNonvirtualBooleanMethodA",
    "CallNonvirtualByteMethod",
    "CallNonvirtualByteMethodV",
    "CallNonvirtualByteMethodA",
    "CallNonvirtualCharMethod",
    "CallNonvirtualCharMethodV",
    "CallNonvirtualCharMethodA",
    "CallNonvirtualShortMethod",
    "CallNonvirtualShortMethodV",
    "CallNonvirtualShortMethodA",
    "CallNonvirtualIntMethod",
    "CallNonvirtualIntMethodV",
    "CallNonvirtualIntMethodA",
    "CallNonvirtualLongMethod",
    "CallNonvirtualLongMethodV",
    "CallNonvirtualLongMethodA",
    "CallNonvirtualFloatMethod",
    "CallNonvirtualFloatMethodV",
    "CallNonvirtualFloatMethodA",
    "CallNonvirtualDoubleMethod",
    "CallNonvirtualDoubleMethodV",
    "CallNonvirtualDoubleMethodA",
    "CallNonvirtualVoidMethod",
    "CallNonvirtualVoidMethodV",
    "CallNonvirtualVoidMethodA",
    "GetFieldID",
    "GetObjectField",
    "GetBooleanField",
    "GetByteField",
    "GetCharField",
    "GetShortField",
    "GetIntField",
    "GetLongField",
    "GetFloatField",
    "GetDoubleField",
    "SetObjectField",
    "SetBooleanField",
    "SetByteField",
    "SetCharField",
    "SetShortField",
    "SetIntField",
    "SetLongField",
    "SetFloatField",
    "SetDoubleField",
    "GetStaticMethodID",
    "CallStaticObjectMethod",
    "CallStaticObjectMethodV",
    "CallStaticObjectMethodA",
    "CallStaticBooleanMethod",
    "CallStaticBooleanMethodV",
    "CallStaticBooleanMethodA",
    "CallStaticByteMethod",
    "CallStaticByteMethodV",
    "CallStaticByteMethodA",
    "CallStaticCharMethod",
    "CallStaticCharMethodV",
    "CallStaticCharMethodA",
    "CallStaticShortMethod",
    "CallStaticShortMethodV",
    "CallStaticShortMethodA",
    "CallStaticIntMethod",
    "CallStaticIntMethodV",
    "CallStaticIntMethodA",
    "CallStaticLongMethod",
    "CallStaticLongMethodV",
    "CallStaticLongMethodA",
    "CallStaticFloatMethod",
    "CallStaticFloatMethodV",
    "CallStaticFloatMethodA",
    "CallStaticDoubleMethod",
    "CallStaticDoubleMethodV",
    "CallStaticDoubleMethodA",
    "CallStaticVoidMethod",
    "CallStaticVoidMethodV",
    "CallStaticVoidMethodA",
    "GetStaticFieldID",
    "GetStaticObjectField",
    "GetStaticBooleanField",
    "GetStaticByteField",
    "GetStaticCharField",
    "GetStaticShortField",
    "GetStaticIntField",
    "GetStaticLongField",
    "GetStaticFloatField",
    "GetStaticDoubleField",
    "SetStaticObjectField",
    "SetStaticBooleanField",
    "SetStaticByteField",
    "SetStaticCharField",
    "SetStaticShortField",
    "SetStaticIntField",
    "SetStaticLongField",
    "SetStaticFloatField",
    "SetStaticDoubleField",
    "NewString",
    "GetStringLength",
    "GetStringChars",
    "ReleaseStringChars",
    "NewStringUTF",
    "GetStringUTFLength",
    "GetStringUTFChars",
    "ReleaseStringUTFChars",
    "GetArrayLength",
    "NewObjectArray",
    "GetObjectArrayElement",
    "SetObjectArrayElement",
    "NewBooleanArray",
    "NewByteArray",
    "NewCharArray",
    "NewShortArray",
    "NewIntArray",
    "NewLongArray",
    "NewFloatArray",
    "NewDoubleArray",
    "GetBooleanArrayElements",
    "GetByteArrayElements",
    "GetCharArrayElements",
    "GetShortArrayElements",
    "GetIntArrayElements",
    "GetLongArrayElements",
    "GetFloatArrayElements",
    "GetDoubleArrayElements",
    "ReleaseBooleanArrayElements",
    "ReleaseByteArrayElements",
    "ReleaseCharArrayElements",
    "ReleaseShortArrayElements",
    "ReleaseIntArrayElements",
    "ReleaseLongArrayElements",
    "ReleaseFloatArrayElements",
    "ReleaseDoubleArrayElements",
    "GetBooleanArrayRegion",
    "GetByteArrayRegion",
    "GetCharArrayRegion",
    "GetShortArrayRegion",
    "GetIntArrayRegion",
    "GetLongArrayRegion",
    "GetFloatArrayRegion",
    "GetDoubleArrayRegion",
    "SetBooleanArrayRegion",
    "SetByteArrayRegion",
    "SetCharArrayRegion",
    "SetShortArrayRegion",
    "SetIntArrayRegion",
    "SetLongArrayRegion",
    "SetFloatArrayRegion",
    "SetDoubleArrayRegion",
    "RegisterNatives",
    "UnregisterNatives",
    "MonitorEnter",
    "MonitorExit",
    "GetJavaVM",
    "GetStringRegion",
    "GetStringUTFRegion",
    "GetPrimitiveArrayCritical",
    "ReleasePrimitiveArrayCritical",
    "GetStringCritical",
    "ReleaseStringCritical",
    "NewWeakGlobalRef",
    "DeleteWeakGlobalRef",
    "ExceptionCheck",
    "NewDirectByteBuffer",
    "GetDirectBufferAddress",
    "GetDirectBufferCapacity",
    "GetObjectRefType",
    "GetModule",
    "IsVirtualThread",
];

/// The index of a slot by name, at compile time (an unknown name fails the build), so the indices the proxy
/// and `RawJni` call come from [`SLOT_NAMES`] alone and V1 checks them.
pub const fn find(name: &str) -> usize {
    let n = name.as_bytes();
    let mut i = 0;
    while i < SLOT_COUNT {
        let s = SLOT_NAMES[i].as_bytes();
        if s.len() == n.len() {
            let mut j = 0;
            while j < n.len() && s[j] == n[j] {
                j += 1;
            }
            if j == n.len() {
                return i;
            }
        }
        i += 1;
    }
    panic!("no such JNI slot")
}

/// The index of each slot.
#[allow(non_upper_case_globals, dead_code)]
pub mod idx {
    use super::find;
    pub const reserved0: usize = find("reserved0");
    pub const reserved1: usize = find("reserved1");
    pub const reserved2: usize = find("reserved2");
    pub const reserved3: usize = find("reserved3");
    pub const GetVersion: usize = find("GetVersion");
    pub const DefineClass: usize = find("DefineClass");
    pub const FindClass: usize = find("FindClass");
    pub const FromReflectedMethod: usize = find("FromReflectedMethod");
    pub const FromReflectedField: usize = find("FromReflectedField");
    pub const ToReflectedMethod: usize = find("ToReflectedMethod");
    pub const GetSuperclass: usize = find("GetSuperclass");
    pub const IsAssignableFrom: usize = find("IsAssignableFrom");
    pub const ToReflectedField: usize = find("ToReflectedField");
    pub const Throw: usize = find("Throw");
    pub const ThrowNew: usize = find("ThrowNew");
    pub const ExceptionOccurred: usize = find("ExceptionOccurred");
    pub const ExceptionDescribe: usize = find("ExceptionDescribe");
    pub const ExceptionClear: usize = find("ExceptionClear");
    pub const FatalError: usize = find("FatalError");
    pub const PushLocalFrame: usize = find("PushLocalFrame");
    pub const PopLocalFrame: usize = find("PopLocalFrame");
    pub const NewGlobalRef: usize = find("NewGlobalRef");
    pub const DeleteGlobalRef: usize = find("DeleteGlobalRef");
    pub const DeleteLocalRef: usize = find("DeleteLocalRef");
    pub const IsSameObject: usize = find("IsSameObject");
    pub const NewLocalRef: usize = find("NewLocalRef");
    pub const EnsureLocalCapacity: usize = find("EnsureLocalCapacity");
    pub const AllocObject: usize = find("AllocObject");
    pub const NewObject: usize = find("NewObject");
    pub const NewObjectV: usize = find("NewObjectV");
    pub const NewObjectA: usize = find("NewObjectA");
    pub const GetObjectClass: usize = find("GetObjectClass");
    pub const IsInstanceOf: usize = find("IsInstanceOf");
    pub const GetMethodID: usize = find("GetMethodID");
    pub const CallObjectMethod: usize = find("CallObjectMethod");
    pub const CallObjectMethodV: usize = find("CallObjectMethodV");
    pub const CallObjectMethodA: usize = find("CallObjectMethodA");
    pub const CallBooleanMethod: usize = find("CallBooleanMethod");
    pub const CallBooleanMethodV: usize = find("CallBooleanMethodV");
    pub const CallBooleanMethodA: usize = find("CallBooleanMethodA");
    pub const CallByteMethod: usize = find("CallByteMethod");
    pub const CallByteMethodV: usize = find("CallByteMethodV");
    pub const CallByteMethodA: usize = find("CallByteMethodA");
    pub const CallCharMethod: usize = find("CallCharMethod");
    pub const CallCharMethodV: usize = find("CallCharMethodV");
    pub const CallCharMethodA: usize = find("CallCharMethodA");
    pub const CallShortMethod: usize = find("CallShortMethod");
    pub const CallShortMethodV: usize = find("CallShortMethodV");
    pub const CallShortMethodA: usize = find("CallShortMethodA");
    pub const CallIntMethod: usize = find("CallIntMethod");
    pub const CallIntMethodV: usize = find("CallIntMethodV");
    pub const CallIntMethodA: usize = find("CallIntMethodA");
    pub const CallLongMethod: usize = find("CallLongMethod");
    pub const CallLongMethodV: usize = find("CallLongMethodV");
    pub const CallLongMethodA: usize = find("CallLongMethodA");
    pub const CallFloatMethod: usize = find("CallFloatMethod");
    pub const CallFloatMethodV: usize = find("CallFloatMethodV");
    pub const CallFloatMethodA: usize = find("CallFloatMethodA");
    pub const CallDoubleMethod: usize = find("CallDoubleMethod");
    pub const CallDoubleMethodV: usize = find("CallDoubleMethodV");
    pub const CallDoubleMethodA: usize = find("CallDoubleMethodA");
    pub const CallVoidMethod: usize = find("CallVoidMethod");
    pub const CallVoidMethodV: usize = find("CallVoidMethodV");
    pub const CallVoidMethodA: usize = find("CallVoidMethodA");
    pub const CallNonvirtualObjectMethod: usize = find("CallNonvirtualObjectMethod");
    pub const CallNonvirtualObjectMethodV: usize = find("CallNonvirtualObjectMethodV");
    pub const CallNonvirtualObjectMethodA: usize = find("CallNonvirtualObjectMethodA");
    pub const CallNonvirtualBooleanMethod: usize = find("CallNonvirtualBooleanMethod");
    pub const CallNonvirtualBooleanMethodV: usize = find("CallNonvirtualBooleanMethodV");
    pub const CallNonvirtualBooleanMethodA: usize = find("CallNonvirtualBooleanMethodA");
    pub const CallNonvirtualByteMethod: usize = find("CallNonvirtualByteMethod");
    pub const CallNonvirtualByteMethodV: usize = find("CallNonvirtualByteMethodV");
    pub const CallNonvirtualByteMethodA: usize = find("CallNonvirtualByteMethodA");
    pub const CallNonvirtualCharMethod: usize = find("CallNonvirtualCharMethod");
    pub const CallNonvirtualCharMethodV: usize = find("CallNonvirtualCharMethodV");
    pub const CallNonvirtualCharMethodA: usize = find("CallNonvirtualCharMethodA");
    pub const CallNonvirtualShortMethod: usize = find("CallNonvirtualShortMethod");
    pub const CallNonvirtualShortMethodV: usize = find("CallNonvirtualShortMethodV");
    pub const CallNonvirtualShortMethodA: usize = find("CallNonvirtualShortMethodA");
    pub const CallNonvirtualIntMethod: usize = find("CallNonvirtualIntMethod");
    pub const CallNonvirtualIntMethodV: usize = find("CallNonvirtualIntMethodV");
    pub const CallNonvirtualIntMethodA: usize = find("CallNonvirtualIntMethodA");
    pub const CallNonvirtualLongMethod: usize = find("CallNonvirtualLongMethod");
    pub const CallNonvirtualLongMethodV: usize = find("CallNonvirtualLongMethodV");
    pub const CallNonvirtualLongMethodA: usize = find("CallNonvirtualLongMethodA");
    pub const CallNonvirtualFloatMethod: usize = find("CallNonvirtualFloatMethod");
    pub const CallNonvirtualFloatMethodV: usize = find("CallNonvirtualFloatMethodV");
    pub const CallNonvirtualFloatMethodA: usize = find("CallNonvirtualFloatMethodA");
    pub const CallNonvirtualDoubleMethod: usize = find("CallNonvirtualDoubleMethod");
    pub const CallNonvirtualDoubleMethodV: usize = find("CallNonvirtualDoubleMethodV");
    pub const CallNonvirtualDoubleMethodA: usize = find("CallNonvirtualDoubleMethodA");
    pub const CallNonvirtualVoidMethod: usize = find("CallNonvirtualVoidMethod");
    pub const CallNonvirtualVoidMethodV: usize = find("CallNonvirtualVoidMethodV");
    pub const CallNonvirtualVoidMethodA: usize = find("CallNonvirtualVoidMethodA");
    pub const GetFieldID: usize = find("GetFieldID");
    pub const GetObjectField: usize = find("GetObjectField");
    pub const GetBooleanField: usize = find("GetBooleanField");
    pub const GetByteField: usize = find("GetByteField");
    pub const GetCharField: usize = find("GetCharField");
    pub const GetShortField: usize = find("GetShortField");
    pub const GetIntField: usize = find("GetIntField");
    pub const GetLongField: usize = find("GetLongField");
    pub const GetFloatField: usize = find("GetFloatField");
    pub const GetDoubleField: usize = find("GetDoubleField");
    pub const SetObjectField: usize = find("SetObjectField");
    pub const SetBooleanField: usize = find("SetBooleanField");
    pub const SetByteField: usize = find("SetByteField");
    pub const SetCharField: usize = find("SetCharField");
    pub const SetShortField: usize = find("SetShortField");
    pub const SetIntField: usize = find("SetIntField");
    pub const SetLongField: usize = find("SetLongField");
    pub const SetFloatField: usize = find("SetFloatField");
    pub const SetDoubleField: usize = find("SetDoubleField");
    pub const GetStaticMethodID: usize = find("GetStaticMethodID");
    pub const CallStaticObjectMethod: usize = find("CallStaticObjectMethod");
    pub const CallStaticObjectMethodV: usize = find("CallStaticObjectMethodV");
    pub const CallStaticObjectMethodA: usize = find("CallStaticObjectMethodA");
    pub const CallStaticBooleanMethod: usize = find("CallStaticBooleanMethod");
    pub const CallStaticBooleanMethodV: usize = find("CallStaticBooleanMethodV");
    pub const CallStaticBooleanMethodA: usize = find("CallStaticBooleanMethodA");
    pub const CallStaticByteMethod: usize = find("CallStaticByteMethod");
    pub const CallStaticByteMethodV: usize = find("CallStaticByteMethodV");
    pub const CallStaticByteMethodA: usize = find("CallStaticByteMethodA");
    pub const CallStaticCharMethod: usize = find("CallStaticCharMethod");
    pub const CallStaticCharMethodV: usize = find("CallStaticCharMethodV");
    pub const CallStaticCharMethodA: usize = find("CallStaticCharMethodA");
    pub const CallStaticShortMethod: usize = find("CallStaticShortMethod");
    pub const CallStaticShortMethodV: usize = find("CallStaticShortMethodV");
    pub const CallStaticShortMethodA: usize = find("CallStaticShortMethodA");
    pub const CallStaticIntMethod: usize = find("CallStaticIntMethod");
    pub const CallStaticIntMethodV: usize = find("CallStaticIntMethodV");
    pub const CallStaticIntMethodA: usize = find("CallStaticIntMethodA");
    pub const CallStaticLongMethod: usize = find("CallStaticLongMethod");
    pub const CallStaticLongMethodV: usize = find("CallStaticLongMethodV");
    pub const CallStaticLongMethodA: usize = find("CallStaticLongMethodA");
    pub const CallStaticFloatMethod: usize = find("CallStaticFloatMethod");
    pub const CallStaticFloatMethodV: usize = find("CallStaticFloatMethodV");
    pub const CallStaticFloatMethodA: usize = find("CallStaticFloatMethodA");
    pub const CallStaticDoubleMethod: usize = find("CallStaticDoubleMethod");
    pub const CallStaticDoubleMethodV: usize = find("CallStaticDoubleMethodV");
    pub const CallStaticDoubleMethodA: usize = find("CallStaticDoubleMethodA");
    pub const CallStaticVoidMethod: usize = find("CallStaticVoidMethod");
    pub const CallStaticVoidMethodV: usize = find("CallStaticVoidMethodV");
    pub const CallStaticVoidMethodA: usize = find("CallStaticVoidMethodA");
    pub const GetStaticFieldID: usize = find("GetStaticFieldID");
    pub const GetStaticObjectField: usize = find("GetStaticObjectField");
    pub const GetStaticBooleanField: usize = find("GetStaticBooleanField");
    pub const GetStaticByteField: usize = find("GetStaticByteField");
    pub const GetStaticCharField: usize = find("GetStaticCharField");
    pub const GetStaticShortField: usize = find("GetStaticShortField");
    pub const GetStaticIntField: usize = find("GetStaticIntField");
    pub const GetStaticLongField: usize = find("GetStaticLongField");
    pub const GetStaticFloatField: usize = find("GetStaticFloatField");
    pub const GetStaticDoubleField: usize = find("GetStaticDoubleField");
    pub const SetStaticObjectField: usize = find("SetStaticObjectField");
    pub const SetStaticBooleanField: usize = find("SetStaticBooleanField");
    pub const SetStaticByteField: usize = find("SetStaticByteField");
    pub const SetStaticCharField: usize = find("SetStaticCharField");
    pub const SetStaticShortField: usize = find("SetStaticShortField");
    pub const SetStaticIntField: usize = find("SetStaticIntField");
    pub const SetStaticLongField: usize = find("SetStaticLongField");
    pub const SetStaticFloatField: usize = find("SetStaticFloatField");
    pub const SetStaticDoubleField: usize = find("SetStaticDoubleField");
    pub const NewString: usize = find("NewString");
    pub const GetStringLength: usize = find("GetStringLength");
    pub const GetStringChars: usize = find("GetStringChars");
    pub const ReleaseStringChars: usize = find("ReleaseStringChars");
    pub const NewStringUTF: usize = find("NewStringUTF");
    pub const GetStringUTFLength: usize = find("GetStringUTFLength");
    pub const GetStringUTFChars: usize = find("GetStringUTFChars");
    pub const ReleaseStringUTFChars: usize = find("ReleaseStringUTFChars");
    pub const GetArrayLength: usize = find("GetArrayLength");
    pub const NewObjectArray: usize = find("NewObjectArray");
    pub const GetObjectArrayElement: usize = find("GetObjectArrayElement");
    pub const SetObjectArrayElement: usize = find("SetObjectArrayElement");
    pub const NewBooleanArray: usize = find("NewBooleanArray");
    pub const NewByteArray: usize = find("NewByteArray");
    pub const NewCharArray: usize = find("NewCharArray");
    pub const NewShortArray: usize = find("NewShortArray");
    pub const NewIntArray: usize = find("NewIntArray");
    pub const NewLongArray: usize = find("NewLongArray");
    pub const NewFloatArray: usize = find("NewFloatArray");
    pub const NewDoubleArray: usize = find("NewDoubleArray");
    pub const GetBooleanArrayElements: usize = find("GetBooleanArrayElements");
    pub const GetByteArrayElements: usize = find("GetByteArrayElements");
    pub const GetCharArrayElements: usize = find("GetCharArrayElements");
    pub const GetShortArrayElements: usize = find("GetShortArrayElements");
    pub const GetIntArrayElements: usize = find("GetIntArrayElements");
    pub const GetLongArrayElements: usize = find("GetLongArrayElements");
    pub const GetFloatArrayElements: usize = find("GetFloatArrayElements");
    pub const GetDoubleArrayElements: usize = find("GetDoubleArrayElements");
    pub const ReleaseBooleanArrayElements: usize = find("ReleaseBooleanArrayElements");
    pub const ReleaseByteArrayElements: usize = find("ReleaseByteArrayElements");
    pub const ReleaseCharArrayElements: usize = find("ReleaseCharArrayElements");
    pub const ReleaseShortArrayElements: usize = find("ReleaseShortArrayElements");
    pub const ReleaseIntArrayElements: usize = find("ReleaseIntArrayElements");
    pub const ReleaseLongArrayElements: usize = find("ReleaseLongArrayElements");
    pub const ReleaseFloatArrayElements: usize = find("ReleaseFloatArrayElements");
    pub const ReleaseDoubleArrayElements: usize = find("ReleaseDoubleArrayElements");
    pub const GetBooleanArrayRegion: usize = find("GetBooleanArrayRegion");
    pub const GetByteArrayRegion: usize = find("GetByteArrayRegion");
    pub const GetCharArrayRegion: usize = find("GetCharArrayRegion");
    pub const GetShortArrayRegion: usize = find("GetShortArrayRegion");
    pub const GetIntArrayRegion: usize = find("GetIntArrayRegion");
    pub const GetLongArrayRegion: usize = find("GetLongArrayRegion");
    pub const GetFloatArrayRegion: usize = find("GetFloatArrayRegion");
    pub const GetDoubleArrayRegion: usize = find("GetDoubleArrayRegion");
    pub const SetBooleanArrayRegion: usize = find("SetBooleanArrayRegion");
    pub const SetByteArrayRegion: usize = find("SetByteArrayRegion");
    pub const SetCharArrayRegion: usize = find("SetCharArrayRegion");
    pub const SetShortArrayRegion: usize = find("SetShortArrayRegion");
    pub const SetIntArrayRegion: usize = find("SetIntArrayRegion");
    pub const SetLongArrayRegion: usize = find("SetLongArrayRegion");
    pub const SetFloatArrayRegion: usize = find("SetFloatArrayRegion");
    pub const SetDoubleArrayRegion: usize = find("SetDoubleArrayRegion");
    pub const RegisterNatives: usize = find("RegisterNatives");
    pub const UnregisterNatives: usize = find("UnregisterNatives");
    pub const MonitorEnter: usize = find("MonitorEnter");
    pub const MonitorExit: usize = find("MonitorExit");
    pub const GetJavaVM: usize = find("GetJavaVM");
    pub const GetStringRegion: usize = find("GetStringRegion");
    pub const GetStringUTFRegion: usize = find("GetStringUTFRegion");
    pub const GetPrimitiveArrayCritical: usize = find("GetPrimitiveArrayCritical");
    pub const ReleasePrimitiveArrayCritical: usize = find("ReleasePrimitiveArrayCritical");
    pub const GetStringCritical: usize = find("GetStringCritical");
    pub const ReleaseStringCritical: usize = find("ReleaseStringCritical");
    pub const NewWeakGlobalRef: usize = find("NewWeakGlobalRef");
    pub const DeleteWeakGlobalRef: usize = find("DeleteWeakGlobalRef");
    pub const ExceptionCheck: usize = find("ExceptionCheck");
    pub const NewDirectByteBuffer: usize = find("NewDirectByteBuffer");
    pub const GetDirectBufferAddress: usize = find("GetDirectBufferAddress");
    pub const GetDirectBufferCapacity: usize = find("GetDirectBufferCapacity");
    pub const GetObjectRefType: usize = find("GetObjectRefType");
    pub const GetModule: usize = find("GetModule");
    pub const IsVirtualThread: usize = find("IsVirtualThread");
}
