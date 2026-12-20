//! Operation codes of the `jni` and `vm` channels. A C++ `…V` call and a Rust `…A` call of the same
//! function are the same operation: the tape compares what was called, not how the arguments travelled.

pub mod jni {
    pub const FIND_CLASS: u16 = 1;
    pub const GET_OBJECT_CLASS: u16 = 2;
    pub const GET_METHOD_ID: u16 = 3;
    pub const GET_STATIC_METHOD_ID: u16 = 4;
    pub const GET_FIELD_ID: u16 = 5;
    pub const GET_STATIC_FIELD_ID: u16 = 6;
    pub const CALL_OBJECT_METHOD: u16 = 7;
    pub const CALL_BOOLEAN_METHOD: u16 = 8;
    pub const CALL_INT_METHOD: u16 = 9;
    pub const CALL_FLOAT_METHOD: u16 = 10;
    pub const CALL_DOUBLE_METHOD: u16 = 11;
    pub const CALL_VOID_METHOD: u16 = 12;
    pub const CALL_STATIC_OBJECT_METHOD: u16 = 13;
    pub const CALL_STATIC_INT_METHOD: u16 = 14;
    pub const CALL_STATIC_VOID_METHOD: u16 = 15;
    pub const NEW_OBJECT: u16 = 16;
    pub const GET_OBJECT_FIELD: u16 = 17;
    pub const GET_BOOLEAN_FIELD: u16 = 18;
    pub const GET_INT_FIELD: u16 = 19;
    pub const GET_FLOAT_FIELD: u16 = 20;
    pub const GET_DOUBLE_FIELD: u16 = 21;
    pub const GET_STATIC_OBJECT_FIELD: u16 = 22;
    pub const SET_OBJECT_FIELD: u16 = 23;
    pub const NEW_GLOBAL_REF: u16 = 24;
    pub const DELETE_GLOBAL_REF: u16 = 25;
    pub const DELETE_LOCAL_REF: u16 = 26;
    pub const NEW_LOCAL_REF: u16 = 27;
    pub const NEW_WEAK_GLOBAL_REF: u16 = 28;
    pub const DELETE_WEAK_GLOBAL_REF: u16 = 29;
    pub const IS_SAME_OBJECT: u16 = 30;
    pub const IS_INSTANCE_OF: u16 = 31;
    pub const EXCEPTION_CHECK: u16 = 32;
    pub const EXCEPTION_CLEAR: u16 = 33;
    pub const EXCEPTION_OCCURRED: u16 = 34;
    pub const NEW_STRING_UTF: u16 = 35;
    pub const GET_STRING_UTF_CHARS: u16 = 36;
    pub const RELEASE_STRING_UTF_CHARS: u16 = 37;
    pub const GET_ARRAY_LENGTH: u16 = 38;
    pub const GET_OBJECT_ARRAY_ELEMENT: u16 = 39;
    pub const DEFINE_CLASS: u16 = 40;
    pub const REGISTER_NATIVES: u16 = 41;
    pub const PUSH_LOCAL_FRAME: u16 = 42;
    pub const POP_LOCAL_FRAME: u16 = 43;
    /// A JNI function outside the 43 was called through the proxy (never, unless the code changed).
    pub const UNEXPECTED: u16 = 99;

    pub const NAMES: [&str; 44] = [
        "?",
        "FindClass",
        "GetObjectClass",
        "GetMethodID",
        "GetStaticMethodID",
        "GetFieldID",
        "GetStaticFieldID",
        "CallObjectMethod",
        "CallBooleanMethod",
        "CallIntMethod",
        "CallFloatMethod",
        "CallDoubleMethod",
        "CallVoidMethod",
        "CallStaticObjectMethod",
        "CallStaticIntMethod",
        "CallStaticVoidMethod",
        "NewObject",
        "GetObjectField",
        "GetBooleanField",
        "GetIntField",
        "GetFloatField",
        "GetDoubleField",
        "GetStaticObjectField",
        "SetObjectField",
        "NewGlobalRef",
        "DeleteGlobalRef",
        "DeleteLocalRef",
        "NewLocalRef",
        "NewWeakGlobalRef",
        "DeleteWeakGlobalRef",
        "IsSameObject",
        "IsInstanceOf",
        "ExceptionCheck",
        "ExceptionClear",
        "ExceptionOccurred",
        "NewStringUTF",
        "GetStringUTFChars",
        "ReleaseStringUTFChars",
        "GetArrayLength",
        "GetObjectArrayElement",
        "DefineClass",
        "RegisterNatives",
        "PushLocalFrame",
        "PopLocalFrame",
    ];

    pub fn name(op: u16) -> &'static str {
        NAMES.get(op as usize).copied().unwrap_or(if op == UNEXPECTED { "Unexpected" } else { "?" })
    }

    /// Reference management and exception bookkeeping: may be reordered by a port without changing
    /// behaviour (P9_PLAN.md §4.2). The comparison of P9 is stricter (every call in order); this set is
    /// what the hygiene report and the shadow's allow list use.
    pub fn bookkeeping(op: u16) -> bool {
        matches!(
            op,
            DELETE_LOCAL_REF
                | NEW_LOCAL_REF
                | DELETE_GLOBAL_REF
                | NEW_GLOBAL_REF
                | NEW_WEAK_GLOBAL_REF
                | DELETE_WEAK_GLOBAL_REF
                | EXCEPTION_CHECK
                | EXCEPTION_CLEAR
                | EXCEPTION_OCCURRED
                | PUSH_LOCAL_FRAME
                | POP_LOCAL_FRAME
                | RELEASE_STRING_UTF_CHARS
        )
    }

    /// Functions JNI allows while an exception is pending.
    pub fn allowed_with_exception(op: u16) -> bool {
        matches!(
            op,
            EXCEPTION_CHECK
                | EXCEPTION_CLEAR
                | EXCEPTION_OCCURRED
                | DELETE_LOCAL_REF
                | DELETE_GLOBAL_REF
                | DELETE_WEAK_GLOBAL_REF
                | PUSH_LOCAL_FRAME
                | POP_LOCAL_FRAME
                | RELEASE_STRING_UTF_CHARS
        )
    }
}

pub mod vm {
    pub const GET_CREATED_JAVA_VMS: u16 = 1;
    pub const ATTACH_CURRENT_THREAD: u16 = 2;
    pub const GET_ENV: u16 = 3;
    pub const DETACH_CURRENT_THREAD: u16 = 4;

    pub fn name(op: u16) -> &'static str {
        match op {
            GET_CREATED_JAVA_VMS => "JNI_GetCreatedJavaVMs",
            ATTACH_CURRENT_THREAD => "AttachCurrentThread",
            GET_ENV => "GetEnv",
            DETACH_CURRENT_THREAD => "DetachCurrentThread",
            _ => "?",
        }
    }
}

/// Operation names of the other channels, kept with their codes in [`crate::taps`].
pub fn op_name(tag: u8, op: u16) -> String {
    use crate::tape::tag as t;
    match tag {
        t::JNI => jni::name(op).to_string(),
        t::VM => vm::name(op).to_string(),
        _ => crate::taps::name(tag, op).map_or_else(|| format!("#{op}"), str::to_string),
    }
}
