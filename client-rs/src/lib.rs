//! Native Rust Android client library for SecondDisplay.
//!
//! Features:
//! - Pure native Rust implementation with zero external crates.
//! - Direct NDK hardware video decoding (AMediaCodec -> ANativeWindow).
//! - Dedicated decode + async outbound input threads with bounded drop-oldest video queue.
//! - JNI callback forwarding for stream READY dimensions and cursor overlay updates.

pub mod decoder;
pub mod ndk;
pub mod protocol;

use decoder::{Decoder, FeedStatus};
use ndk::*;
use protocol::{
    parse_cursor_slice, parse_ready, parse_video_slice, read_packet_into, write_hello, write_key,
    write_touch,
};
use std::collections::VecDeque;
use std::ffi::{c_void, CString};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

struct CallbackBridge {
    vm: JavaVm,
    obj: *mut c_void,
    on_ready_id: *mut c_void,
    on_cursor_id: *mut c_void,
}

unsafe impl Send for CallbackBridge {}
unsafe impl Sync for CallbackBridge {}

impl CallbackBridge {
    unsafe fn from_jni(env: JniEnv, callback_obj: *mut c_void) -> Option<Self> {
        if callback_obj.is_null() {
            return None;
        }
        let vm = jni_get_java_vm(env)?;
        let cls = jni_get_object_class(env, callback_obj);
        if cls.is_null() {
            return None;
        }
        let ready_name = CString::new("onReady").unwrap();
        let ready_sig = CString::new("(II)V").unwrap();
        let on_ready_id = jni_get_method_id(env, cls, ready_name.as_ptr(), ready_sig.as_ptr());

        let cursor_name = CString::new("onCursor").unwrap();
        let cursor_sig = CString::new("(ZIIII[B)V").unwrap();
        let on_cursor_id = jni_get_method_id(env, cls, cursor_name.as_ptr(), cursor_sig.as_ptr());

        jni_delete_local_ref(env, cls);

        if jni_exception_check(env) {
            jni_exception_clear(env);
            return None;
        }
        if on_ready_id.is_null() || on_cursor_id.is_null() {
            return None;
        }

        let global_obj = jni_new_global_ref(env, callback_obj);
        if global_obj.is_null() {
            return None;
        }

        Some(Self {
            vm,
            obj: global_obj,
            on_ready_id,
            on_cursor_id,
        })
    }

    unsafe fn call_on_ready(&self, env: JniEnv, width: i32, height: i32) {
        let args = [
            JValue { i: width },
            JValue { i: height },
        ];
        jni_call_void_method_a(env, self.obj, self.on_ready_id, args.as_ptr());
        if jni_exception_check(env) {
            jni_exception_clear(env);
        }
    }

    unsafe fn call_on_cursor(
        &self,
        env: JniEnv,
        visible: bool,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        bgra: Option<&[u8]>,
    ) {
        let arr = match bgra {
            Some(bytes) if !bytes.is_empty() => {
                let a = jni_new_byte_array(env, bytes.len() as i32);
                if !a.is_null() {
                    jni_set_byte_array_region(
                        env,
                        a,
                        0,
                        bytes.len() as i32,
                        bytes.as_ptr() as *const i8,
                    );
                }
                a
            }
            _ => std::ptr::null_mut(),
        };

        let args = [
            JValue { z: if visible { 1 } else { 0 } },
            JValue { i: x },
            JValue { i: y },
            JValue { i: w },
            JValue { i: h },
            JValue { l: arr },
        ];
        jni_call_void_method_a(env, self.obj, self.on_cursor_id, args.as_ptr());
        if !arr.is_null() {
            jni_delete_local_ref(env, arr);
        }
        if jni_exception_check(env) {
            jni_exception_clear(env);
        }
    }

    unsafe fn release(self, env: JniEnv) {
        jni_delete_global_ref(env, self.obj);
    }
}

struct QueuedFrame {
    pts_micros: i64,
    data: Vec<u8>,
}

struct DecodeState {
    window: Option<*mut ANativeWindow>,
    stream_dims: Option<(u32, u32)>,
    refresh_rate: u32,
    generation: u64,
    codec_active: bool,
    frames: VecDeque<QueuedFrame>,
    saw_keyframe: bool,
    last_frame_in: Option<Instant>,
}

unsafe impl Send for DecodeState {}

enum OutboundEvent {
    Touch {
        action: u8,
        pointer_id: u8,
        x: f32,
        y: f32,
    },
    Key {
        action: u8,
        key_code: u16,
        meta_state: u32,
        scan_code: u16,
    },
}

struct SendState {
    stream: Option<TcpStream>,
    queue: VecDeque<OutboundEvent>,
}

static RUNNING: AtomicBool = AtomicBool::new(false);
static CODEC_GEN: AtomicU64 = AtomicU64::new(0);
static DECODE_THREAD_RUNNING: AtomicBool = AtomicBool::new(false);
static SEND_THREAD_RUNNING: AtomicBool = AtomicBool::new(false);

static DECODE_LOCK: Mutex<DecodeState> = Mutex::new(DecodeState {
    window: None,
    stream_dims: None,
    refresh_rate: 60,
    generation: 0,
    codec_active: false,
    frames: VecDeque::new(),
    saw_keyframe: false,
    last_frame_in: None,
});
static DECODE_CV: Condvar = Condvar::new();
static SURFACE_IDLE_CV: Condvar = Condvar::new();

static SEND_LOCK: Mutex<SendState> = Mutex::new(SendState {
    stream: None,
    queue: VecDeque::new(),
});
static SEND_CV: Condvar = Condvar::new();

static READ_STREAM_LOCK: Mutex<Option<TcpStream>> = Mutex::new(None);
static CALLBACK_LOCK: Mutex<Option<CallbackBridge>> = Mutex::new(None);

fn abort_active_stream() {
    if let Ok(mut guard) = READ_STREAM_LOCK.lock() {
        if let Some(s) = guard.take() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
    if let Ok(mut guard) = SEND_LOCK.lock() {
        if let Some(s) = guard.stream.take() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

fn ensure_helper_threads() {
    if !DECODE_THREAD_RUNNING.swap(true, Ordering::SeqCst) {
        thread::Builder::new()
            .name("NativeDecode".into())
            .spawn(decode_loop)
            .expect("spawn NativeDecode");
    }
    if !SEND_THREAD_RUNNING.swap(true, Ordering::SeqCst) {
        thread::Builder::new()
            .name("NativeSend".into())
            .spawn(outbound_send_loop)
            .expect("spawn NativeSend");
    }
}

#[no_mangle]
pub unsafe extern "C" fn Java_com_seconddisplay_client_NativeClient_nativeSetSurface(
    env: *mut c_void,
    _class: *mut c_void,
    surface: *mut c_void,
) {
    let new_win = if !surface.is_null() {
        let w = ANativeWindow_fromSurface(env, surface);
        if w.is_null() { None } else { Some(w) }
    } else {
        None
    };

    let mut guard = DECODE_LOCK.lock().unwrap();
    let old_win = guard.window.take();
    guard.window = new_win;
    guard.generation = guard.generation.wrapping_add(1);
    CODEC_GEN.store(guard.generation, Ordering::SeqCst);
    DECODE_CV.notify_all();

    if new_win.is_none() {
        while guard.codec_active {
            guard = SURFACE_IDLE_CV.wait(guard).unwrap();
        }
    }
    drop(guard);

    if let Some(old) = old_win {
        ANativeWindow_release(old);
    }

    if let Some(win) = new_win {
        alog_info!("Native ANativeWindow acquired: {:p}", win);
    } else {
        alog_info!("Native Surface released");
    }
}

#[no_mangle]
pub unsafe extern "C" fn Java_com_seconddisplay_client_NativeClient_nativeStart(
    env: *mut c_void,
    _class: *mut c_void,
    width: i32,
    height: i32,
    density: i32,
    refresh: i32,
    callback: *mut c_void,
) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        alog_warn!("Native client already running — restarting");
        RUNNING.store(false, Ordering::SeqCst);
        abort_active_stream();
        DECODE_CV.notify_all();
        SEND_CV.notify_all();
        thread::sleep(Duration::from_millis(100));
        RUNNING.store(true, Ordering::SeqCst);
    }

    let jni_env = env as JniEnv;
    let bridge = CallbackBridge::from_jni(jni_env, callback);
    {
        let mut cb_guard = CALLBACK_LOCK.lock().unwrap();
        if let Some(old) = cb_guard.take() {
            old.release(jni_env);
        }
        *cb_guard = bridge;
    }

    {
        let mut d = DECODE_LOCK.lock().unwrap();
        d.refresh_rate = refresh.max(30) as u32;
    }

    ensure_helper_threads();

    thread::Builder::new()
        .name("NativeStream".into())
        .spawn(move || {
            alog_info!("Native stream loop started");
            run_client_loop(width as u32, height as u32, density as u32, refresh.max(30) as u32);
            RUNNING.store(false, Ordering::SeqCst);
            alog_info!("Native stream loop finished");
        })
        .expect("failed to spawn NativeStream");
}

#[no_mangle]
pub unsafe extern "C" fn Java_com_seconddisplay_client_NativeClient_nativeStop(
    env: *mut c_void,
    _class: *mut c_void,
) {
    RUNNING.store(false, Ordering::SeqCst);
    abort_active_stream();

    {
        let mut d = DECODE_LOCK.lock().unwrap();
        d.stream_dims = None;
        d.frames.clear();
        d.saw_keyframe = false;
        d.generation = d.generation.wrapping_add(1);
        CODEC_GEN.store(d.generation, Ordering::SeqCst);
    }
    DECODE_CV.notify_all();

    {
        let mut s = SEND_LOCK.lock().unwrap();
        s.queue.clear();
    }
    SEND_CV.notify_all();

    if let Ok(mut cb_guard) = CALLBACK_LOCK.lock() {
        if let Some(cb) = cb_guard.take() {
            cb.release(env as JniEnv);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn Java_com_seconddisplay_client_NativeClient_nativeSendTouch(
    _env: *mut c_void,
    _class: *mut c_void,
    action: i8,
    pointer_id: i8,
    x: f32,
    y: f32,
) {
    if !RUNNING.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(mut s) = SEND_LOCK.lock() {
        if s.queue.len() >= 256 {
            s.queue.pop_front();
        }
        s.queue.push_back(OutboundEvent::Touch {
            action: action as u8,
            pointer_id: pointer_id as u8,
            x,
            y,
        });
        SEND_CV.notify_one();
    }
}

#[no_mangle]
pub unsafe extern "C" fn Java_com_seconddisplay_client_NativeClient_nativeSendKey(
    _env: *mut c_void,
    _class: *mut c_void,
    action: i8,
    key_code: i32,
    meta_state: i32,
    scan_code: i32,
) {
    if !RUNNING.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(mut s) = SEND_LOCK.lock() {
        if s.queue.len() >= 256 {
            s.queue.pop_front();
        }
        s.queue.push_back(OutboundEvent::Key {
            action: action as u8,
            key_code: key_code as u16,
            meta_state: meta_state as u32,
            scan_code: scan_code as u16,
        });
        SEND_CV.notify_one();
    }
}

fn outbound_send_loop() {
    loop {
        let mut guard = SEND_LOCK.lock().unwrap();
        while guard.queue.is_empty() || guard.stream.is_none() {
            guard = SEND_CV.wait(guard).unwrap();
        }
        let ev = guard.queue.pop_front();
        let mut stream = guard.stream.as_ref().and_then(|s| s.try_clone().ok());
        drop(guard);

        if let (Some(ev), Some(ref mut sock)) = (ev, stream.as_mut()) {
            let res = match ev {
                OutboundEvent::Touch {
                    action,
                    pointer_id,
                    x,
                    y,
                } => write_touch(sock, action, pointer_id, x, y),
                OutboundEvent::Key {
                    action,
                    key_code,
                    meta_state,
                    scan_code,
                } => write_key(sock, action, key_code, meta_state, scan_code),
            };
            if res.is_err() {
                abort_active_stream();
            }
        }
    }
}

fn decode_loop() {
    let mut dec = Decoder::new();
    let mut active_gen = 0u64;
    let mut last_output = Instant::now();

    loop {
        let mut guard = DECODE_LOCK.lock().unwrap();
        loop {
            if !RUNNING.load(Ordering::SeqCst)
                || guard.window.is_none()
                || guard.stream_dims.is_none()
                || guard.generation != active_gen
            {
                if dec.is_running() {
                    guard.codec_active = true;
                    drop(guard);
                    dec.stop();
                    guard = DECODE_LOCK.lock().unwrap();
                    guard.codec_active = false;
                    SURFACE_IDLE_CV.notify_all();
                }

                if RUNNING.load(Ordering::SeqCst) {
                    if let (Some(win), Some((w, h))) = (guard.window, guard.stream_dims) {
                        let refresh = guard.refresh_rate;
                        let target_gen = guard.generation;
                        drop(guard);
                        if dec.init(w, h, win, refresh) {
                            guard = DECODE_LOCK.lock().unwrap();
                            if guard.generation == target_gen && RUNNING.load(Ordering::SeqCst) {
                                active_gen = target_gen;
                                guard.codec_active = true;
                                guard.saw_keyframe = false;
                                guard.last_frame_in = None;
                                last_output = Instant::now();
                            } else {
                                drop(guard);
                                dec.stop();
                                guard = DECODE_LOCK.lock().unwrap();
                                guard.codec_active = false;
                                SURFACE_IDLE_CV.notify_all();
                                continue;
                            }
                        } else {
                            thread::sleep(Duration::from_millis(200));
                            guard = DECODE_LOCK.lock().unwrap();
                            continue;
                        }
                    }
                }
            }

            if !dec.is_running() || !RUNNING.load(Ordering::SeqCst) {
                guard = DECODE_CV.wait(guard).unwrap();
                continue;
            }

            if guard.frames.is_empty() {
                // Periodically drain even with no new frames: a decoded frame can become ready
                // after the last feed, and waiting for the next packet would show it late.
                let (ng, _) = DECODE_CV
                    .wait_timeout(guard, Duration::from_millis(10))
                    .unwrap();
                guard = ng;
                if guard.frames.is_empty() {
                    if guard.generation == active_gen && dec.is_running() {
                        let stalled = guard.saw_keyframe
                            && guard
                                .last_frame_in
                                .map(|t| t.elapsed() < Duration::from_secs(2))
                                .unwrap_or(false)
                            && last_output.elapsed() > Duration::from_secs(5);
                        drop(guard);
                        if dec.drain() > 0 {
                            last_output = Instant::now();
                        }
                        if stalled {
                            alog_warn!("Native decoder stalled (>5s without output) — reconnecting");
                            abort_active_stream();
                        }
                        guard = DECODE_LOCK.lock().unwrap();
                    }
                    continue;
                }
            }
            break;
        }

        let frame = guard.frames.pop_front().unwrap();
        let my_gen = active_gen;
        drop(guard);

        let mut rendered = 0usize;
        let status = dec.feed(
            &frame.data,
            frame.pts_micros,
            &RUNNING,
            &CODEC_GEN,
            my_gen,
            &mut rendered,
        );
        if rendered > 0 {
            last_output = Instant::now();
        }
        if status == FeedStatus::Stalled {
            alog_warn!("Native decoder input stalled — reconnecting");
            abort_active_stream();
        }
    }
}

fn run_client_loop(screen_w: u32, screen_h: u32, density: u32, refresh: u32) {
    let mut header_buf = [0u8; 5];
    let mut pkt_buf = Vec::<u8>::with_capacity(128 * 1024);
    let mut last_cursor_bgra = Vec::<u8>::new();

    // Attach this thread once for zero-overhead JNI callbacks.
    let vm_opt = CALLBACK_LOCK.lock().unwrap().as_ref().map(|cb| cb.vm);
    let jni_env_opt = vm_opt.and_then(|vm| unsafe { jni_attach_current_thread(vm) });

    while RUNNING.load(Ordering::SeqCst) {
        alog_info!("Connecting to host 127.0.0.1:27315...");
        let mut stream = match TcpStream::connect("127.0.0.1:27315") {
            Ok(s) => s,
            Err(e) => {
                alog_warn!("TCP connect failed: {e}, retrying in 1s...");
                thread::sleep(Duration::from_millis(1000));
                continue;
            }
        };

        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));

        if write_hello(&mut stream, screen_w, screen_h, density, refresh).is_err() {
            alog_error!("Failed to write HELLO packet");
            thread::sleep(Duration::from_millis(500));
            continue;
        }

        let ty = match read_packet_into(&mut stream, &mut header_buf, &mut pkt_buf) {
            Ok(ty) => ty,
            Err(e) => {
                alog_error!("Failed to read READY: {e}");
                thread::sleep(Duration::from_millis(500));
                continue;
            }
        };

        if ty != protocol::READY {
            alog_error!("Expected READY packet (0x02), got 0x{ty:02X}");
            thread::sleep(Duration::from_millis(500));
            continue;
        }

        let ready = match parse_ready(&pkt_buf) {
            Some(r) => r,
            None => {
                alog_error!("Invalid READY payload size");
                thread::sleep(Duration::from_millis(500));
                continue;
            }
        };

        alog_info!(
            "Server READY: {}x{} @ {}Hz (codec={})",
            ready.width,
            ready.height,
            ready.refresh_rate,
            ready.codec
        );

        last_cursor_bgra.clear();

        if let Some(env) = jni_env_opt {
            if let Ok(cb_guard) = CALLBACK_LOCK.lock() {
                if let Some(ref cb) = *cb_guard {
                    unsafe { cb.call_on_ready(env, ready.width as i32, ready.height as i32) };
                }
            }
        }

        if let Ok(clone) = stream.try_clone() {
            *READ_STREAM_LOCK.lock().unwrap() = Some(clone);
        }
        if let Ok(clone) = stream.try_clone() {
            let mut s = SEND_LOCK.lock().unwrap();
            s.queue.clear();
            s.stream = Some(clone);
            SEND_CV.notify_all();
        }

        {
            let mut d = DECODE_LOCK.lock().unwrap();
            d.stream_dims = Some((ready.width, ready.height));
            d.frames.clear();
            d.saw_keyframe = false;
            d.last_frame_in = None;
            d.generation = d.generation.wrapping_add(1);
            CODEC_GEN.store(d.generation, Ordering::SeqCst);
            DECODE_CV.notify_all();
        }

        while RUNNING.load(Ordering::SeqCst) {
            let pkt_type = match read_packet_into(&mut stream, &mut header_buf, &mut pkt_buf) {
                Ok(ty) => ty,
                Err(e) => {
                    alog_warn!("Stream read ended or timed out: {e}");
                    break;
                }
            };

            match pkt_type {
                protocol::VIDEO => {
                    if let Some((pts_micros, keyframe, data)) = parse_video_slice(&pkt_buf) {
                        let mut d = DECODE_LOCK.lock().unwrap();
                        d.last_frame_in = Some(Instant::now());
                        if keyframe {
                            d.saw_keyframe = true;
                            d.frames.clear();
                        }
                        if d.frames.len() >= 2 {
                            d.frames.pop_front();
                        }
                        d.frames.push_back(QueuedFrame {
                            pts_micros,
                            data: data.to_vec(),
                        });
                        DECODE_CV.notify_one();
                    }
                }
                protocol::CURSOR => {
                    if let Some((hdr, bgra)) = parse_cursor_slice(&pkt_buf) {
                        let shape_changed =
                            !bgra.is_empty() && bgra != last_cursor_bgra.as_slice();
                        if shape_changed {
                            last_cursor_bgra.clear();
                            last_cursor_bgra.extend_from_slice(bgra);
                        }
                        if let Some(env) = jni_env_opt {
                            if let Ok(cb_guard) = CALLBACK_LOCK.lock() {
                                if let Some(ref cb) = *cb_guard {
                                    unsafe {
                                        cb.call_on_cursor(
                                            env,
                                            hdr.visible,
                                            hdr.x,
                                            hdr.y,
                                            hdr.width,
                                            hdr.height,
                                            if shape_changed { Some(bgra) } else { None },
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                protocol::PING => {}
                _ => {}
            }
        }

        abort_active_stream();
        {
            let mut d = DECODE_LOCK.lock().unwrap();
            d.stream_dims = None;
            d.frames.clear();
            d.generation = d.generation.wrapping_add(1);
            CODEC_GEN.store(d.generation, Ordering::SeqCst);
            DECODE_CV.notify_all();
        }

        if RUNNING.load(Ordering::SeqCst) {
            alog_info!("Disconnected from host, reconnecting in 1s...");
            thread::sleep(Duration::from_millis(1000));
        }
    }

    if let (Some(vm), Some(_)) = (vm_opt, jni_env_opt) {
        unsafe { jni_detach_current_thread(vm) };
    }
}
