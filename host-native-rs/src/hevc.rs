//! Hardware HEVC encoder via the Windows Media Foundation encoder MFT (QuickSync on Intel),
//! mirroring the C# `HevcEncoder`.
//!
//! Two input modes:
//!   * CPU: NV12 in memory (`submit_frame`) — used by the CPU path;
//!   * zero-copy: an NV12 D3D11 texture (`submit_texture`) — used by the GPU path. Requires the
//!     shared D3D11 device (the MFT gets an IMFDXGIDeviceManager).
//! Output: raw HEVC Annex-B access units via a callback, driven by the async MFT event loop.

use crate::logline;
use crate::win::{
    check_hr, CoTaskMemFree, MFCreateDXGIDeviceManager, MFCreateDXGISurfaceBuffer,
    MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample, MFStartup, MFTEnumEx,
    ID3D11Device, ID3D11Texture2D, IMF2DBuffer, IMFActivate, IMFAttributes,
    IMFDXGIDeviceManager, IMFMediaBuffer, IMFMediaEventGenerator, IMFMediaType, IMFSample,
    IMFTransform, IID_ID3D11Texture2D, MEDIATYPE_Video, METRANSFORM_HAVE_OUTPUT,
    METRANSFORM_NEED_INPUT, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_ALL, MFT_ENUM_FLAG_HARDWARE,
    MFT_ENUM_FLAG_SORTANDFILTER, MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_END_OF_STREAM, MFT_MESSAGE_NOTIFY_END_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER, MFT_OUTPUT_DATA_BUFFER,
    MFT_REGISTER_TYPE_INFO,
    MFVideoFormat_HEVC, MFVideoFormat_NV12, MFVIDEO_INTERLACE_PROGRESSIVE,
    MF_E_NO_EVENTS_AVAILABLE, MF_E_TRANSFORM_NEED_MORE_INPUT, MF_EVENT_FLAG_NO_WAIT,
    MF_LOW_LATENCY, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
    MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
    MF_TRANSFORM_ASYNC_UNLOCK, MF_VERSION,
};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

/// How long `dispose` waits for the event thread before detaching it.
const TEARDOWN_WAIT: Duration = Duration::from_millis(1500);

fn mf_startup() -> Result<(), String> {
    MF_INIT
        .get_or_init(|| unsafe { check_hr(MFStartup(MF_VERSION, 0)).map_err(|e| e.to_string()) })
        .clone()
}

static MF_INIT: OnceLock<Result<(), String>> = OnceLock::new();

fn pack(high: u32, low: u32) -> u64 {
    ((high as u64) << 32) | low as u64
}

struct SendTransform(IMFTransform);
unsafe impl Send for SendTransform {}
impl SendTransform {
    fn get(&self) -> &IMFTransform {
        &self.0
    }
}

struct SendEventGen(IMFMediaEventGenerator);
unsafe impl Send for SendEventGen {}
impl SendEventGen {
    fn get(&self) -> &IMFMediaEventGenerator {
        &self.0
    }
}

/// A D3D11 texture passed across the submit→event thread boundary.
struct SendTex(ID3D11Texture2D);
unsafe impl Send for SendTex {}

enum Input {
    Cpu(Vec<u8>),
    Tex(SendTex),
}

/// Bounded (cap 2), drop-oldest frame queue.
struct Queue {
    inner: Mutex<VecDeque<(Input, i64)>>,
    cv: Condvar,
}

impl Queue {
    fn new() -> Self {
        Self { inner: Mutex::new(VecDeque::with_capacity(3)), cv: Condvar::new() }
    }
    fn push(&self, item: (Input, i64)) {
        let mut q = self.inner.lock().unwrap();
        while q.len() >= 2 {
            q.pop_front();
        }
        q.push_back(item);
        self.cv.notify_one();
    }
    fn pop_timeout(&self, ms: u64) -> Option<(Input, i64)> {
        let mut q = self.inner.lock().unwrap();
        if q.is_empty() {
            let (nq, _) = self.cv.wait_timeout(q, Duration::from_millis(ms)).unwrap();
            q = nq;
        }
        q.pop_front()
    }
    fn wake(&self) {
        self.cv.notify_all();
    }
}

pub struct HevcEncoder {
    queue: Arc<Queue>,
    running: Arc<AtomicBool>,
    faulted: Arc<AtomicBool>,
    frame_duration_hns: i64,
    join: Option<std::thread::JoinHandle<()>>,
}

impl HevcEncoder {
    /// `d3d_device` = Some for zero-copy texture input (GPU path), None for CPU memory input.
    pub fn new(
        width: u32,
        height: u32,
        fps: u32,
        bitrate: u32,
        d3d_device: Option<&ID3D11Device>,
        on_frame: Arc<dyn Fn(&[u8], i64, bool) + Send + Sync>,
    ) -> Result<Self, String> {
        mf_startup()?;

        let out_info = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MEDIATYPE_Video,
            guidSubtype: MFVideoFormat_HEVC,
        };
        let mut activates: *mut *mut c_void = std::ptr::null_mut();
        let mut count: u32 = 0;
        unsafe {
            check_hr(MFTEnumEx(
                MFT_CATEGORY_VIDEO_ENCODER,
                MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
                std::ptr::null(),
                &out_info,
                &mut activates as *mut *mut *mut c_void as *mut *mut *mut c_void,
                &mut count,
            ))
            .map_err(|e| e.to_string())?;
        }
        if count == 0 || activates.is_null() {
            // Fall back to any (software) HEVC encoder if no hardware MFT exists.
            unsafe {
                check_hr(MFTEnumEx(
                    MFT_CATEGORY_VIDEO_ENCODER,
                    MFT_ENUM_FLAG_ALL | MFT_ENUM_FLAG_SORTANDFILTER,
                    std::ptr::null(),
                    &out_info,
                    &mut activates as *mut *mut *mut c_void as *mut *mut *mut c_void,
                    &mut count,
                ))
                .map_err(|e| e.to_string())?;
            }
        }
        if count == 0 || activates.is_null() {
            return Err("No HEVC encoder MFT found".into());
        }

        let activate = unsafe {
            let act_ptr = *activates;
            IMFActivate::from_raw_addref(act_ptr)
        };

        unsafe {
            for i in 0..count {
                let p = *activates.add(i as usize);
                crate::win::raw_release(p);
            }
            CoTaskMemFree(activates as *const c_void);
        }

        let transform: IMFTransform = activate
            .ActivateObject::<crate::win::IMFTransformTag>()
            .map_err(|e| e.to_string())?;

        let attrs: IMFAttributes = transform.GetAttributes().map_err(|e| e.to_string())?;
        let _ = attrs.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1);
        let _ = attrs.SetUINT32(&MF_LOW_LATENCY, 1);

        // Zero-copy: hand the shared D3D11 device to the MFT via an IMFDXGIDeviceManager.
        if let Some(dev) = d3d_device {
            let mut token = 0u32;
            let mut mgr_raw: *mut c_void = std::ptr::null_mut();
            unsafe {
                check_hr(MFCreateDXGIDeviceManager(&mut token, &mut mgr_raw)).map_err(|e| e.to_string())?;
            }
            let manager = unsafe { IMFDXGIDeviceManager::from_raw(mgr_raw) };
            manager.ResetDevice(dev, token).map_err(|e| e.to_string())?;
            transform
                .ProcessMessage(
                    MFT_MESSAGE_SET_D3D_MANAGER,
                    manager.as_raw() as usize,
                )
                .map_err(|e| e.to_string())?;
        }

        // Output (HEVC) then input (NV12).
        let out_type: IMFMediaType = unsafe {
            let mut p: *mut c_void = std::ptr::null_mut();
            check_hr(MFCreateMediaType(&mut p)).map_err(|e| e.to_string())?;
            IMFMediaType::from_raw(p)
        };
        out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MEDIATYPE_Video).map_err(|e| e.to_string())?;
        out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_HEVC).map_err(|e| e.to_string())?;
        out_type.SetUINT32(&MF_MT_AVG_BITRATE, bitrate).map_err(|e| e.to_string())?;
        let _ = out_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVIDEO_INTERLACE_PROGRESSIVE);
        out_type.SetUINT64(&MF_MT_FRAME_SIZE, pack(width, height)).map_err(|e| e.to_string())?;
        out_type.SetUINT64(&MF_MT_FRAME_RATE, pack(fps, 1)).map_err(|e| e.to_string())?;
        let _ = out_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1));
        transform.SetOutputType(0, &out_type, 0).map_err(|e| e.to_string())?;

        let in_type: IMFMediaType = unsafe {
            let mut p: *mut c_void = std::ptr::null_mut();
            check_hr(MFCreateMediaType(&mut p)).map_err(|e| e.to_string())?;
            IMFMediaType::from_raw(p)
        };
        in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MEDIATYPE_Video).map_err(|e| e.to_string())?;
        in_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12).map_err(|e| e.to_string())?;
        let _ = in_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVIDEO_INTERLACE_PROGRESSIVE);
        in_type.SetUINT64(&MF_MT_FRAME_SIZE, pack(width, height)).map_err(|e| e.to_string())?;
        in_type.SetUINT64(&MF_MT_FRAME_RATE, pack(fps, 1)).map_err(|e| e.to_string())?;
        let _ = in_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1));
        transform.SetInputType(0, &in_type, 0).map_err(|e| e.to_string())?;

        let osi = transform.GetOutputStreamInfo(0).map_err(|e| e.to_string())?;
        let provides_samples = (osi.dwFlags & (0x100 | 0x200)) != 0;
        let out_buffer_size = osi.cbSize.max(width * height * 2);

        let event_gen: IMFMediaEventGenerator =
            transform.cast::<crate::win::IMFMediaEventGeneratorTag>().map_err(|e| e.to_string())?;

        let _ = transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0);
        let _ = transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0);

        let queue = Arc::new(Queue::new());
        let running = Arc::new(AtomicBool::new(true));
        let faulted = Arc::new(AtomicBool::new(false));
        let frame_duration_hns = 10_000_000i64 / fps.max(1) as i64;

        logline!(
            "HEVC encoder: MF hardware encoder MFT ({count} found, {})",
            if d3d_device.is_some() { "zero-copy D3D11 input" } else { "CPU NV12 input" }
        );

        let q = Arc::clone(&queue);
        let run = Arc::clone(&running);
        let fault = Arc::clone(&faulted);
        let st = SendTransform(transform);
        let se = SendEventGen(event_gen);
        let join = std::thread::Builder::new()
            .name("HevcEncoderEvents".into())
            .spawn(move || {
                event_loop(st.get(), se.get(), &q, &run, &fault, frame_duration_hns, provides_samples, out_buffer_size, on_frame);
            })
            .map_err(|e| e.to_string())?;

        Ok(Self { queue, running, faulted, frame_duration_hns, join: Some(join) })
    }

    /// CPU input: NV12 bytes. Non-blocking (drop-oldest keeps latency minimal).
    pub fn submit_frame(&self, nv12: Vec<u8>, pts_micros: i64) {
        if !self.running.load(Ordering::SeqCst) {
            return;
        }
        self.queue.push((Input::Cpu(nv12), pts_micros));
    }

    /// Zero-copy input: an NV12 D3D11 texture (owned by the converter ring).
    pub fn submit_texture(&self, tex: ID3D11Texture2D, pts_micros: i64) {
        if !self.running.load(Ordering::SeqCst) {
            return;
        }
        self.queue.push((Input::Tex(SendTex(tex)), pts_micros));
    }

    pub fn faulted(&self) -> bool {
        self.faulted.load(Ordering::SeqCst)
    }

    pub fn frame_duration_hns(&self) -> i64 {
        self.frame_duration_hns
    }

    pub fn dispose(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        self.queue.wake();
        if let Some(j) = self.join.take() {
            let deadline = std::time::Instant::now() + TEARDOWN_WAIT;
            while !j.is_finished() && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            if j.is_finished() {
                let _ = j.join();
            } else {
                logline!(
                    "Encoder event thread still busy after {}ms — detaching it",
                    TEARDOWN_WAIT.as_millis()
                );
            }
        }
    }
}

impl Drop for HevcEncoder {
    fn drop(&mut self) {
        self.dispose();
    }
}

#[allow(clippy::too_many_arguments)]
fn event_loop(
    transform: &IMFTransform,
    event_gen: &IMFMediaEventGenerator,
    queue: &Queue,
    running: &AtomicBool,
    faulted: &AtomicBool,
    frame_duration_hns: i64,
    provides_samples: bool,
    out_buffer_size: u32,
    on_frame: Arc<dyn Fn(&[u8], i64, bool) + Send + Sync>,
) {
    while running.load(Ordering::SeqCst) {
        let ev = match event_gen.GetEvent(MF_EVENT_FLAG_NO_WAIT) {
            Ok(ev) => ev,
            Err(e) => {
                if e.code() == MF_E_NO_EVENTS_AVAILABLE {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                }
                logline!("Encoder event loop fault: {e:?} — flagging for restart");
                faulted.store(true, Ordering::SeqCst);
                return;
            }
        };
        let ty = ev.GetType().unwrap_or(0);

        if ty == METRANSFORM_NEED_INPUT {
            loop {
                if !running.load(Ordering::SeqCst) {
                    return;
                }
                if let Some((input, pts)) = queue.pop_timeout(500) {
                    let res = match input {
                        Input::Cpu(nv12) => feed_input(transform, &nv12, pts, frame_duration_hns),
                        Input::Tex(t) => feed_texture(transform, &t.0, pts, frame_duration_hns),
                    };
                    if let Err(e) = res {
                        logline!("Encoder ProcessInput failed: {e:?} — flagging for restart");
                        faulted.store(true, Ordering::SeqCst);
                        return;
                    }
                    break;
                }
            }
        } else if ty == METRANSFORM_HAVE_OUTPUT {
            if let Err(e) = drain_output(transform, provides_samples, out_buffer_size, &on_frame) {
                logline!("Encoder ProcessOutput failed: {e:?} — flagging for restart");
                faulted.store(true, Ordering::SeqCst);
                return;
            }
        }
    }
    let _ = transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
    let _ = transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
    let _ = transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
    let _ = transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, 0);
    if let Ok(shutdown) = transform.cast::<crate::win::IMFShutdownTag>() {
        let _ = shutdown.Shutdown();
    }
}

fn feed_input(
    transform: &IMFTransform,
    nv12: &[u8],
    pts_micros: i64,
    frame_duration_hns: i64,
) -> crate::win::Result<()> {
    unsafe {
        let mut b_raw: *mut c_void = std::ptr::null_mut();
        check_hr(MFCreateMemoryBuffer(nv12.len() as u32, &mut b_raw))?;
        let buffer = IMFMediaBuffer::from_raw(b_raw);
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut max_len = 0u32;
        buffer.Lock(&mut ptr, Some(&mut max_len), None)?;
        std::ptr::copy_nonoverlapping(nv12.as_ptr(), ptr, nv12.len());
        buffer.Unlock()?;
        buffer.SetCurrentLength(nv12.len() as u32)?;

        let mut s_raw: *mut c_void = std::ptr::null_mut();
        check_hr(MFCreateSample(&mut s_raw))?;
        let sample = IMFSample::from_raw(s_raw);
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(pts_micros * 10)?;
        sample.SetSampleDuration(frame_duration_hns)?;
        transform.ProcessInput(0, &sample, 0)
    }
}

/// Zero-copy: wrap the NV12 D3D11 texture as a surface-backed sample (no RAM copy).
fn feed_texture(
    transform: &IMFTransform,
    tex: &ID3D11Texture2D,
    pts_micros: i64,
    frame_duration_hns: i64,
) -> crate::win::Result<()> {
    unsafe {
        let mut b_raw: *mut c_void = std::ptr::null_mut();
        check_hr(MFCreateDXGISurfaceBuffer(
            &IID_ID3D11Texture2D,
            tex.as_raw(),
            0,
            0,
            &mut b_raw,
        ))?;
        let buffer = IMFMediaBuffer::from_raw(b_raw);
        let b2d: IMF2DBuffer = buffer.cast::<crate::win::IMF2DBufferTag>()?;
        let len = b2d.GetContiguousLength()?;
        buffer.SetCurrentLength(len)?;

        let mut s_raw: *mut c_void = std::ptr::null_mut();
        check_hr(MFCreateSample(&mut s_raw))?;
        let sample = IMFSample::from_raw(s_raw);
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(pts_micros * 10)?;
        sample.SetSampleDuration(frame_duration_hns)?;
        transform.ProcessInput(0, &sample, 0)
    }
}

fn drain_output(
    transform: &IMFTransform,
    provides_samples: bool,
    out_buffer_size: u32,
    on_frame: &Arc<dyn Fn(&[u8], i64, bool) + Send + Sync>,
) -> crate::win::Result<()> {
    unsafe {
        let sample_raw: *mut c_void = if provides_samples {
            std::ptr::null_mut()
        } else {
            let mut s_raw: *mut c_void = std::ptr::null_mut();
            check_hr(MFCreateSample(&mut s_raw))?;
            let s = IMFSample::from_raw(s_raw);
            let mut b_raw: *mut c_void = std::ptr::null_mut();
            check_hr(MFCreateMemoryBuffer(out_buffer_size, &mut b_raw))?;
            let b = IMFMediaBuffer::from_raw(b_raw);
            s.AddBuffer(&b)?;
            s.into_raw()
        };
        let mut odb = MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: 0,
            pSample: sample_raw,
            dwStatus: 0,
            pEvents: std::ptr::null_mut(),
        };
        let mut status = 0u32;
        let res = transform.ProcessOutput(0, std::slice::from_mut(&mut odb), &mut status);

        if !odb.pEvents.is_null() {
            let _ = crate::win::IUnknown::from_raw(odb.pEvents);
        }

        if let Err(e) = res {
            if !odb.pSample.is_null() {
                let _ = IMFSample::from_raw(odb.pSample);
            }
            if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT {
                return Ok(());
            }
            return Err(e);
        }

        if odb.pSample.is_null() {
            return Ok(());
        }

        let out_sample = IMFSample::from_raw(odb.pSample);
        let pts_micros = out_sample.GetSampleTime().unwrap_or(0) / 10;
        let contiguous = out_sample.ConvertToContiguousBuffer()?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut cur_len = 0u32;
        contiguous.Lock(&mut ptr, None, Some(&mut cur_len))?;
        let data = std::slice::from_raw_parts(ptr, cur_len as usize).to_vec();
        contiguous.Unlock()?;

        on_frame(&data, pts_micros, is_hevc_keyframe(&data));
        Ok(())
    }
}

fn is_hevc_keyframe(data: &[u8]) -> bool {
    let mut i = 0usize;
    while i + 5 < data.len() {
        let sc = if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            3
        } else if i + 3 < data.len() && data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 0 && data[i + 3] == 1 {
            4
        } else {
            0
        };
        if sc == 0 {
            i += 1;
            continue;
        }
        let nal_header = i + sc;
        if nal_header >= data.len() {
            break;
        }
        let nal_type = (data[nal_header] >> 1) & 0x3F;
        if matches!(nal_type, 19 | 20 | 32 | 33 | 34) {
            return true;
        }
        i = nal_header + 1;
    }
    false
}
