//! Hardware MediaCodec decoder wrapper using Android NDK.
//!
//! Feeds Annex-B HEVC packets directly to AMediaCodec and renders directly
//! to the provided ANativeWindow with zero Java copies.

use crate::ndk::*;
use crate::{alog_error, alog_info};
use std::ffi::CString;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

#[derive(Copy, Clone, Eq, PartialEq)]
pub enum FeedStatus {
    Ok,
    Aborted,
    Stalled,
}

pub struct Decoder {
    codec: *mut AMediaCodec,
    window: *mut ANativeWindow,
    width: u32,
    height: u32,
    running: bool,
}

unsafe impl Send for Decoder {}
unsafe impl Sync for Decoder {}

impl Decoder {
    pub const fn new() -> Self {
        Self {
            codec: ptr::null_mut(),
            window: ptr::null_mut(),
            width: 0,
            height: 0,
            running: false,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn init(
        &mut self,
        width: u32,
        height: u32,
        window: *mut ANativeWindow,
        refresh_rate: u32,
    ) -> bool {
        self.stop();

        if window.is_null() || width == 0 || height == 0 {
            alog_error!("Decoder init skipped: invalid window or dimensions ({width}x{height})");
            return false;
        }

        unsafe {
            let mime = CString::new("video/hevc").unwrap();
            let codec = AMediaCodec_createDecoderByType(mime.as_ptr());
            if codec.is_null() {
                alog_error!("Failed to create AMediaCodec for video/hevc");
                return false;
            }

            let format = AMediaFormat_new();
            let k_mime = CString::new("mime").unwrap();
            let k_width = CString::new("width").unwrap();
            let k_height = CString::new("height").unwrap();
            let k_low_latency = CString::new("low-latency").unwrap();
            let k_qti_ll = CString::new("vendor.qti-ext-dec-low-latency.enable").unwrap();
            let k_priority = CString::new("priority").unwrap();
            let k_op_rate = CString::new("operating-rate").unwrap();

            AMediaFormat_setString(format, k_mime.as_ptr(), mime.as_ptr());
            AMediaFormat_setInt32(format, k_width.as_ptr(), width as i32);
            AMediaFormat_setInt32(format, k_height.as_ptr(), height as i32);
            AMediaFormat_setInt32(format, k_low_latency.as_ptr(), 1);
            AMediaFormat_setInt32(format, k_qti_ll.as_ptr(), 1);
            AMediaFormat_setInt32(format, k_priority.as_ptr(), 0);
            // The Kotlin reference used KEY_OPERATING_RATE=480 to let the codec run flat out.
            // A low hint makes the decoder pace itself instead of rendering each frame as it
            // arrives, which adds latency to a live stream.
            let _ = refresh_rate;
            AMediaFormat_setInt32(format, k_op_rate.as_ptr(), 480);

            let status = AMediaCodec_configure(codec, format, window, ptr::null_mut(), 0);
            AMediaFormat_delete(format);

            if status != AMEDIA_OK {
                alog_error!("AMediaCodec_configure failed: {status}");
                AMediaCodec_delete(codec);
                return false;
            }

            let status = AMediaCodec_start(codec);
            if status != AMEDIA_OK {
                alog_error!("AMediaCodec_start failed: {status}");
                AMediaCodec_delete(codec);
                return false;
            }

            self.codec = codec;
            self.window = window;
            self.width = width;
            self.height = height;
            self.running = true;

            alog_info!("Hardware AMediaCodec HEVC initialized: {width}x{height}");
            true
        }
    }

    pub fn feed(
        &mut self,
        data: &[u8],
        pts_us: i64,
        running_flag: &AtomicBool,
        gen_flag: &AtomicU64,
        my_gen: u64,
        rendered_out: &mut usize,
    ) -> FeedStatus {
        if !self.running || self.codec.is_null() {
            return FeedStatus::Stalled;
        }

        unsafe {
            // Render what has already been decoded before queueing another frame. Otherwise the
            // codec's input buffers fill up while decoded outputs sit unrendered, and we end up
            // showing a frame several buffers behind the one just received (100+ ms at 30 fps).
            *rendered_out += self.drain_with_timeout(0);

            let mut idx: isize = -1;
            let mut attempts = 0u32;
            while running_flag.load(Ordering::SeqCst) && gen_flag.load(Ordering::SeqCst) == my_gen {
                idx = AMediaCodec_dequeueInputBuffer(self.codec, 10_000);
                if idx >= 0 {
                    break;
                }
                *rendered_out += self.drain();
                attempts += 1;
                if attempts >= 200 {
                    return FeedStatus::Stalled;
                }
            }

            if !running_flag.load(Ordering::SeqCst) || gen_flag.load(Ordering::SeqCst) != my_gen {
                return FeedStatus::Aborted;
            }
            if idx < 0 {
                return FeedStatus::Stalled;
            }

            let mut out_size: usize = 0;
            let buf = AMediaCodec_getInputBuffer(self.codec, idx as usize, &mut out_size);
            if buf.is_null() || out_size < data.len() {
                alog_error!("Input buffer null or too small ({out_size} < {})", data.len());
                return FeedStatus::Stalled;
            }

            ptr::copy_nonoverlapping(data.as_ptr(), buf, data.len());

            let status = AMediaCodec_queueInputBuffer(
                self.codec,
                idx as usize,
                0,
                data.len(),
                pts_us as u64,
                0,
            );
            if status != AMEDIA_OK {
                alog_error!("AMediaCodec_queueInputBuffer failed: {status}");
                return FeedStatus::Stalled;
            }

            // Wait briefly for this frame's output instead of leaving it for the next feed.
            // The wait is shorter than a frame interval, so it cannot throttle the stream.
            *rendered_out += self.drain_with_timeout(8_000);
            FeedStatus::Ok
        }
    }

    /// Drains all currently ready decoded frames to ANativeWindow and returns count rendered.
    pub fn drain(&mut self) -> usize {
        self.drain_with_timeout(0)
    }

    /// Same as `drain`, but the first dequeue may wait up to `timeout_us` microseconds for a
    /// decoded frame. Subsequent frames are taken non-blocking.
    pub fn drain_with_timeout(&mut self, timeout_us: i64) -> usize {
        if !self.running || self.codec.is_null() {
            return 0;
        }

        let mut rendered = 0usize;
        unsafe {
            let mut info = AMediaCodecBufferInfo::default();
            let mut wait = timeout_us;
            loop {
                let idx = AMediaCodec_dequeueOutputBuffer(self.codec, &mut info, wait);
                wait = 0;
                if idx >= 0 {
                    AMediaCodec_releaseOutputBuffer(self.codec, idx as usize, true);
                    rendered += 1;
                } else if idx == AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED
                    || idx == AMEDIACODEC_INFO_OUTPUT_BUFFERS_CHANGED
                {
                    continue;
                } else {
                    break;
                }
            }
        }
        rendered
    }

    pub fn stop(&mut self) {
        if !self.codec.is_null() {
            unsafe {
                if self.running {
                    AMediaCodec_stop(self.codec);
                }
                AMediaCodec_delete(self.codec);
            }
            self.codec = ptr::null_mut();
            self.window = ptr::null_mut();
            self.running = false;
            alog_info!("AMediaCodec decoder stopped");
        }
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        self.stop();
    }
}
