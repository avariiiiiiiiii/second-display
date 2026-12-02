//! Android NDK FFI bindings for MediaCodec, NativeWindow, JNI, and Logging.
//!
//! Zero dependencies: calls libmediandk.so, libandroid.so, liblog.so, and JNI directly.

#![allow(non_camel_case_types, non_snake_case, dead_code)]

use std::ffi::{c_char, c_void};

pub const ANDROID_LOG_INFO: i32 = 4;
pub const ANDROID_LOG_WARN: i32 = 5;
pub const ANDROID_LOG_ERROR: i32 = 6;

pub const AMEDIA_OK: i32 = 0;
pub const AMEDIACODEC_INFO_OUTPUT_BUFFERS_CHANGED: isize = -3;
pub const AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED: isize = -2;
pub const AMEDIACODEC_INFO_TRY_AGAIN_LATER: isize = -1;

pub const AMEDIACODEC_BUFFER_FLAG_CODEC_CONFIG: u32 = 2;
pub const AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM: u32 = 4;

#[repr(C)]
pub struct AMediaCodec {
    _unused: [u8; 0],
}

#[repr(C)]
pub struct AMediaFormat {
    _unused: [u8; 0],
}

#[repr(C)]
pub struct ANativeWindow {
    _unused: [u8; 0],
}

#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct AMediaCodecBufferInfo {
    pub offset: i32,
    pub size: i32,
    pub presentationTimeUs: i64,
    pub flags: u32,
}

#[link(name = "log")]
extern "C" {
    pub fn __android_log_print(
        prio: i32,
        tag: *const c_char,
        fmt: *const c_char,
        ...
    ) -> i32;
}

#[link(name = "android")]
extern "C" {
    pub fn ANativeWindow_fromSurface(env: *mut c_void, surface: *mut c_void) -> *mut ANativeWindow;
    pub fn ANativeWindow_release(window: *mut ANativeWindow);
}

#[link(name = "mediandk")]
extern "C" {
    pub fn AMediaCodec_createDecoderByType(mime_type: *const c_char) -> *mut AMediaCodec;
    pub fn AMediaCodec_configure(
        codec: *mut AMediaCodec,
        format: *const AMediaFormat,
        surface: *mut ANativeWindow,
        crypto: *mut c_void,
        flags: u32,
    ) -> i32;
    pub fn AMediaCodec_start(codec: *mut AMediaCodec) -> i32;
    pub fn AMediaCodec_stop(codec: *mut AMediaCodec) -> i32;
    pub fn AMediaCodec_delete(codec: *mut AMediaCodec) -> i32;
    pub fn AMediaCodec_flush(codec: *mut AMediaCodec) -> i32;

    pub fn AMediaCodec_dequeueInputBuffer(codec: *mut AMediaCodec, timeoutUs: i64) -> isize;
    pub fn AMediaCodec_getInputBuffer(codec: *mut AMediaCodec, idx: usize, out_size: *mut usize) -> *mut u8;
    pub fn AMediaCodec_queueInputBuffer(
        codec: *mut AMediaCodec,
        idx: usize,
        offset: usize,
        size: usize,
        pts: u64,
        flags: u32,
    ) -> i32;

    pub fn AMediaCodec_dequeueOutputBuffer(
        codec: *mut AMediaCodec,
        info: *mut AMediaCodecBufferInfo,
        timeoutUs: i64,
    ) -> isize;
    pub fn AMediaCodec_releaseOutputBuffer(codec: *mut AMediaCodec, idx: usize, render: bool) -> i32;

    pub fn AMediaFormat_new() -> *mut AMediaFormat;
    pub fn AMediaFormat_delete(format: *mut AMediaFormat) -> i32;
    pub fn AMediaFormat_setString(format: *mut AMediaFormat, name: *const c_char, value: *const c_char);
    pub fn AMediaFormat_setInt32(format: *mut AMediaFormat, name: *const c_char, value: i32);
    pub fn AMediaFormat_setBuffer(
        format: *mut AMediaFormat,
        name: *const c_char,
        data: *const c_void,
        size: usize,
    );
}

// ------------------------------------------------------------------------- JNI
// Slot indices verified against NDK r27 jni.h (struct JNINativeInterface / JNIInvokeInterface).

pub type JniEnv = *mut *const *const c_void;
pub type JavaVm = *mut *const *const c_void;

pub const JNI_OK: i32 = 0;

#[repr(C)]
#[derive(Copy, Clone)]
pub union JValue {
    pub z: u8,
    pub i: i32,
    pub l: *mut c_void,
    pub _pad: u64,
}

unsafe fn env_slot<F: Copy>(env: JniEnv, index: usize) -> F {
    let table = *env;
    let ptr = *table.add(index);
    std::mem::transmute_copy(&ptr)
}

unsafe fn vm_slot<F: Copy>(vm: JavaVm, index: usize) -> F {
    let table = *vm;
    let ptr = *table.add(index);
    std::mem::transmute_copy(&ptr)
}

pub unsafe fn jni_get_java_vm(env: JniEnv) -> Option<JavaVm> {
    type Fn = unsafe extern "C" fn(JniEnv, *mut JavaVm) -> i32;
    let f: Fn = env_slot(env, 219);
    let mut vm: JavaVm = std::ptr::null_mut();
    if f(env, &mut vm) == JNI_OK && !vm.is_null() {
        Some(vm)
    } else {
        None
    }
}

pub unsafe fn jni_attach_current_thread(vm: JavaVm) -> Option<JniEnv> {
    type Fn = unsafe extern "C" fn(JavaVm, *mut JniEnv, *mut c_void) -> i32;
    let f: Fn = vm_slot(vm, 4);
    let mut env: JniEnv = std::ptr::null_mut();
    if f(vm, &mut env, std::ptr::null_mut()) == JNI_OK && !env.is_null() {
        Some(env)
    } else {
        None
    }
}

pub unsafe fn jni_detach_current_thread(vm: JavaVm) {
    type Fn = unsafe extern "C" fn(JavaVm) -> i32;
    let f: Fn = vm_slot(vm, 5);
    let _ = f(vm);
}

pub unsafe fn jni_new_global_ref(env: JniEnv, obj: *mut c_void) -> *mut c_void {
    type Fn = unsafe extern "C" fn(JniEnv, *mut c_void) -> *mut c_void;
    let f: Fn = env_slot(env, 21);
    f(env, obj)
}

pub unsafe fn jni_delete_global_ref(env: JniEnv, obj: *mut c_void) {
    type Fn = unsafe extern "C" fn(JniEnv, *mut c_void);
    let f: Fn = env_slot(env, 22);
    f(env, obj);
}

pub unsafe fn jni_delete_local_ref(env: JniEnv, obj: *mut c_void) {
    type Fn = unsafe extern "C" fn(JniEnv, *mut c_void);
    let f: Fn = env_slot(env, 23);
    f(env, obj);
}

pub unsafe fn jni_get_object_class(env: JniEnv, obj: *mut c_void) -> *mut c_void {
    type Fn = unsafe extern "C" fn(JniEnv, *mut c_void) -> *mut c_void;
    let f: Fn = env_slot(env, 31);
    f(env, obj)
}

pub unsafe fn jni_get_method_id(
    env: JniEnv,
    cls: *mut c_void,
    name: *const c_char,
    sig: *const c_char,
) -> *mut c_void {
    type Fn = unsafe extern "C" fn(JniEnv, *mut c_void, *const c_char, *const c_char) -> *mut c_void;
    let f: Fn = env_slot(env, 33);
    f(env, cls, name, sig)
}

pub unsafe fn jni_call_void_method_a(
    env: JniEnv,
    obj: *mut c_void,
    method_id: *mut c_void,
    args: *const JValue,
) {
    type Fn = unsafe extern "C" fn(JniEnv, *mut c_void, *mut c_void, *const JValue);
    let f: Fn = env_slot(env, 63);
    f(env, obj, method_id, args);
}

pub unsafe fn jni_new_byte_array(env: JniEnv, len: i32) -> *mut c_void {
    type Fn = unsafe extern "C" fn(JniEnv, i32) -> *mut c_void;
    let f: Fn = env_slot(env, 176);
    f(env, len)
}

pub unsafe fn jni_set_byte_array_region(
    env: JniEnv,
    arr: *mut c_void,
    start: i32,
    len: i32,
    buf: *const i8,
) {
    type Fn = unsafe extern "C" fn(JniEnv, *mut c_void, i32, i32, *const i8);
    let f: Fn = env_slot(env, 208);
    f(env, arr, start, len, buf);
}

pub unsafe fn jni_exception_check(env: JniEnv) -> bool {
    type Fn = unsafe extern "C" fn(JniEnv) -> u8;
    let f: Fn = env_slot(env, 228);
    f(env) != 0
}

pub unsafe fn jni_exception_clear(env: JniEnv) {
    type Fn = unsafe extern "C" fn(JniEnv);
    let f: Fn = env_slot(env, 17);
    f(env);
}

#[macro_export]
macro_rules! alog_info {
    ($($arg:tt)*) => {
        let s = format!($($arg)*);
        let c_str = std::ffi::CString::new(s).unwrap_or_default();
        let tag = std::ffi::CString::new("SecondDisplayNative").unwrap();
        let fmt = std::ffi::CString::new("%s").unwrap();
        #[allow(unused_unsafe)]
        unsafe {
            $crate::ndk::__android_log_print($crate::ndk::ANDROID_LOG_INFO, tag.as_ptr(), fmt.as_ptr(), c_str.as_ptr());
        }
    };
}

#[macro_export]
macro_rules! alog_warn {
    ($($arg:tt)*) => {
        let s = format!($($arg)*);
        let c_str = std::ffi::CString::new(s).unwrap_or_default();
        let tag = std::ffi::CString::new("SecondDisplayNative").unwrap();
        let fmt = std::ffi::CString::new("%s").unwrap();
        #[allow(unused_unsafe)]
        unsafe {
            $crate::ndk::__android_log_print($crate::ndk::ANDROID_LOG_WARN, tag.as_ptr(), fmt.as_ptr(), c_str.as_ptr());
        }
    };
}

#[macro_export]
macro_rules! alog_error {
    ($($arg:tt)*) => {
        let s = format!($($arg)*);
        let c_str = std::ffi::CString::new(s).unwrap_or_default();
        let tag = std::ffi::CString::new("SecondDisplayNative").unwrap();
        let fmt = std::ffi::CString::new("%s").unwrap();
        #[allow(unused_unsafe)]
        unsafe {
            $crate::ndk::__android_log_print($crate::ndk::ANDROID_LOG_ERROR, tag.as_ptr(), fmt.as_ptr(), c_str.as_ptr());
        }
    };
}
