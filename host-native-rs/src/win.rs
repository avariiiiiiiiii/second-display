//! Direct Win32 and COM FFI definitions — ZERO external dependencies.
//! Replaces windows-rs completely.

#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, dead_code)]

use std::ffi::c_void;

pub type BOOL = i32;
pub type DWORD = u32;
pub type HRESULT = i32;
pub type ULONG = u32;
pub type UINT = u32;
pub type LONG = i32;
pub type WORD = u16;
pub type USHORT = u16;
pub type HANDLE = *mut c_void;
pub type HWND = *mut c_void;
pub type HDC = *mut c_void;
pub type HMONITOR = *mut c_void;

#[repr(transparent)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct LPARAM(pub isize);

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct SIZE {
    pub cx: i32,
    pub cy: i32,
}

#[repr(transparent)]
#[derive(Copy, Clone, Debug)]
pub struct PCWSTR(pub *const u16);

impl PCWSTR {
    pub const fn null() -> Self {
        PCWSTR(std::ptr::null())
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

impl GUID {
    pub const fn from_u128(uuid: u128) -> Self {
        let d1 = (uuid >> 96) as u32;
        let d2 = (uuid >> 80) as u16;
        let d3 = (uuid >> 64) as u16;
        let b = uuid.to_be_bytes();
        Self {
            data1: d1,
            data2: d2,
            data3: d3,
            data4: [b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]],
        }
    }
}

pub const fn fourcc_guid(fcc: &[u8; 4]) -> GUID {
    let c = (fcc[0] as u32)
        | ((fcc[1] as u32) << 8)
        | ((fcc[2] as u32) << 16)
        | ((fcc[3] as u32) << 24);
    GUID {
        data1: c,
        data2: 0x0000,
        data3: 0x0010,
        data4: [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71],
    }
}

// ------------------------------------------------------------------ COM base

pub trait ComInterface {
    const IID: GUID;
}

#[repr(transparent)]
pub struct ComPtr<T: ComInterface> {
    pub(crate) ptr: *mut c_void,
    _marker: std::marker::PhantomData<T>,
}

unsafe impl<T: ComInterface> Send for ComPtr<T> {}
unsafe impl<T: ComInterface> Sync for ComPtr<T> {}

impl<T: ComInterface> ComPtr<T> {
    pub const fn null() -> Self {
        Self {
            ptr: std::ptr::null_mut(),
            _marker: std::marker::PhantomData,
        }
    }

    pub unsafe fn from_raw(ptr: *mut c_void) -> Self {
        Self {
            ptr,
            _marker: std::marker::PhantomData,
        }
    }

    pub fn is_null(&self) -> bool {
        self.ptr.is_null()
    }

    pub fn as_raw(&self) -> *mut c_void {
        self.ptr
    }

    pub fn into_raw(mut self) -> *mut c_void {
        let p = self.ptr;
        self.ptr = std::ptr::null_mut();
        p
    }

    #[inline]
    pub unsafe fn vtbl_slot<F>(&self, slot: usize) -> F {
        unsafe {
            let vtbl = *(self.ptr as *const *const usize);
            let fn_ptr = *vtbl.add(slot);
            std::mem::transmute_copy(&fn_ptr)
        }
    }

    pub unsafe fn from_raw_addref(ptr: *mut c_void) -> Self {
        if !ptr.is_null() {
            unsafe {
                type AddRefFn = unsafe extern "system" fn(*mut c_void) -> u32;
                let vtbl = *(ptr as *const *const usize);
                let fn_ptr = *vtbl.add(1);
                let f: AddRefFn = std::mem::transmute_copy(&fn_ptr);
                f(ptr);
            }
        }
        Self {
            ptr,
            _marker: std::marker::PhantomData,
        }
    }

    pub fn cast<U: ComInterface>(&self) -> Result<ComPtr<U>> {
        if self.ptr.is_null() {
            return Err(WinResultError(E_POINTER));
        }
        let mut out: *mut c_void = std::ptr::null_mut();
        unsafe {
            type QiFn = unsafe extern "system" fn(
                *mut c_void,
                *const GUID,
                *mut *mut c_void,
            ) -> HRESULT;
            let f: QiFn = self.vtbl_slot(0);
            let hr = f(self.ptr, &U::IID, &mut out);
            if hr >= 0 && !out.is_null() {
                Ok(ComPtr::from_raw(out))
            } else {
                Err(WinResultError(hr))
            }
        }
    }
}

pub unsafe fn raw_release(ptr: *mut c_void) {
    if !ptr.is_null() {
        unsafe {
            type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
            let vtbl = *(ptr as *const *const usize);
            let fn_ptr = *vtbl.add(2);
            let f: ReleaseFn = std::mem::transmute_copy(&fn_ptr);
            f(ptr);
        }
    }
}

impl<T: ComInterface> Clone for ComPtr<T> {
    fn clone(&self) -> Self {
        if !self.ptr.is_null() {
            unsafe {
                type AddRefFn = unsafe extern "system" fn(*mut c_void) -> u32;
                let f: AddRefFn = self.vtbl_slot(1);
                f(self.ptr);
            }
        }
        Self {
            ptr: self.ptr,
            _marker: std::marker::PhantomData,
        }
    }
}

impl<T: ComInterface> Drop for ComPtr<T> {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
                let f: ReleaseFn = self.vtbl_slot(2);
                f(self.ptr);
            }
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct WinResultError(pub HRESULT);

impl WinResultError {
    pub fn code(&self) -> HRESULT {
        self.0
    }
}

impl std::fmt::Display for WinResultError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HRESULT 0x{:08X}", self.0 as u32)
    }
}

impl std::error::Error for WinResultError {}

pub type Result<T> = std::result::Result<T, WinResultError>;

pub fn check_hr(hr: HRESULT) -> Result<()> {
    if hr >= 0 {
        Ok(())
    } else {
        Err(WinResultError(hr))
    }
}

// Common HRESULT codes
pub const S_OK: HRESULT = 0;
pub const S_FALSE: HRESULT = 1;
pub const E_POINTER: HRESULT = 0x80004003u32 as i32;
pub const E_FAIL: HRESULT = 0x80004005u32 as i32;
pub const DXGI_ERROR_WAIT_TIMEOUT: HRESULT = 0x887A0027u32 as i32;
pub const DXGI_ERROR_ACCESS_LOST: HRESULT = 0x887A0026u32 as i32;
pub const DXGI_ERROR_ACCESS_DENIED: HRESULT = 0x887A002Bu32 as i32;
pub const MF_E_TRANSFORM_NEED_MORE_INPUT: HRESULT = 0xC00D6D72u32 as i32;
pub const MF_E_NO_EVENTS_AVAILABLE: HRESULT = 0xC00D3E80u32 as i32;
pub const ERROR_ALREADY_EXISTS: DWORD = 183;

// ------------------------------------------------------------------ DXGI & D3D11

pub const DXGI_FORMAT_UNKNOWN: u32 = 0;
pub const DXGI_FORMAT_B8G8R8A8_UNORM: u32 = 87;
pub const DXGI_FORMAT_NV12: u32 = 103;

pub const D3D_DRIVER_TYPE_UNKNOWN: u32 = 0;
pub const D3D11_SDK_VERSION: u32 = 7;
pub const D3D_FEATURE_LEVEL_10_1: u32 = 0xa100;
pub const D3D_FEATURE_LEVEL_11_0: u32 = 0xb000;
pub const D3D_FEATURE_LEVEL_11_1: u32 = 0xb100;

pub const D3D11_USAGE_DEFAULT: u32 = 0;
pub const D3D11_USAGE_STAGING: u32 = 3;
pub const D3D11_BIND_SHADER_RESOURCE: u32 = 0x08;
pub const D3D11_BIND_RENDER_TARGET: u32 = 0x20;
pub const D3D11_CPU_ACCESS_READ: u32 = 0x20000;
pub const D3D11_MAP_READ: u32 = 1;
pub const D3D11_CREATE_DEVICE_BGRA_SUPPORT: u32 = 0x20;
pub const D3D11_CREATE_DEVICE_VIDEO_SUPPORT: u32 = 0x800;

pub const D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE: u32 = 0;
pub const D3D11_VIDEO_USAGE_OPTIMAL_SPEED: u32 = 1;
pub const D3D11_VPIV_DIMENSION_TEXTURE2D: u32 = 1;
pub const D3D11_VPOV_DIMENSION_TEXTURE2D: u32 = 1;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct DXGI_RATIONAL {
    pub Numerator: u32,
    pub Denominator: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct DXGI_SAMPLE_DESC {
    pub Count: u32,
    pub Quality: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct D3D11_TEXTURE2D_DESC {
    pub Width: u32,
    pub Height: u32,
    pub MipLevels: u32,
    pub ArraySize: u32,
    pub Format: u32,
    pub SampleDesc: DXGI_SAMPLE_DESC,
    pub Usage: u32,
    pub BindFlags: u32,
    pub CPUAccessFlags: u32,
    pub MiscFlags: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct D3D11_MAPPED_SUBRESOURCE {
    pub pData: *mut c_void,
    pub RowPitch: u32,
    pub DepthPitch: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct DXGI_OUTDUPL_POINTER_POSITION {
    pub Position: POINT,
    pub Visible: BOOL,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct DXGI_OUTDUPL_FRAME_INFO {
    pub LastPresentTime: i64,
    pub LastMouseUpdateTime: i64,
    pub AccumulatedFrames: u32,
    pub RectsCoalesced: BOOL,
    pub ProtectedContentMaskedOut: BOOL,
    pub PointerPosition: DXGI_OUTDUPL_POINTER_POSITION,
    pub TotalMetadataBufferSize: u32,
    pub PointerShapeBufferSize: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct DXGI_OUTDUPL_POINTER_SHAPE_INFO {
    pub Type: u32,
    pub Width: u32,
    pub Height: u32,
    pub Pitch: u32,
    pub HotSpot: POINT,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct DXGI_OUTPUT_DESC {
    pub DeviceName: [u16; 32],
    pub DesktopCoordinates: RECT,
    pub AttachedToDesktop: BOOL,
    pub Rotation: u32,
    pub Monitor: HMONITOR,
}

impl Default for DXGI_OUTPUT_DESC {
    fn default() -> Self {
        Self {
            DeviceName: [0; 32],
            DesktopCoordinates: RECT::default(),
            AttachedToDesktop: 0,
            Rotation: 0,
            Monitor: std::ptr::null_mut(),
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
    pub InputFrameFormat: u32,
    pub InputFrameRate: DXGI_RATIONAL,
    pub InputWidth: u32,
    pub InputHeight: u32,
    pub OutputFrameRate: DXGI_RATIONAL,
    pub OutputWidth: u32,
    pub OutputHeight: u32,
    pub Usage: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct D3D11_VIDEO_PROCESSOR_COLOR_SPACE {
    pub _bitfield: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct D3D11_TEX2D_VPIV {
    pub MipSlice: u32,
    pub ArraySlice: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
    pub FourCC: u32,
    pub ViewDimension: u32,
    pub Texture2D: D3D11_TEX2D_VPIV,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct D3D11_TEX2D_VPOV {
    pub MipSlice: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
    pub ViewDimension: u32,
    pub Texture2D: D3D11_TEX2D_VPOV,
}

#[repr(C)]
#[derive(Default)]
pub struct D3D11_VIDEO_PROCESSOR_STREAM {
    pub Enable: BOOL,
    pub OutputIndex: u32,
    pub InputFrameOrField: u32,
    pub PastFrames: u32,
    pub FutureFrames: u32,
    pub ppPastSurfaces: *mut *mut c_void,
    pub pInputSurface: *mut c_void,
    pub ppFutureSurfaces: *mut *mut c_void,
    pub ppPastSurfacesRight: *mut *mut c_void,
    pub pInputSurfaceRight: *mut c_void,
    pub ppFutureSurfacesRight: *mut *mut c_void,
}

// GUIDs
pub const IID_IUnknown: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
pub const IID_IDXGIFactory1: GUID = GUID::from_u128(0x770aae78_f26f_4dba_a829_253c83d1b387);
pub const IID_IDXGIAdapter1: GUID = GUID::from_u128(0x29038f61_3839_4626_91fd_086879011a05);
pub const IID_IDXGIOutput: GUID = GUID::from_u128(0xae02eedb_c735_4690_8d52_5a8dc20213aa);
pub const IID_IDXGIOutput1: GUID = GUID::from_u128(0x00cddea8_939b_4b83_a340_a685226666cc);
pub const IID_IDXGIOutputDuplication: GUID = GUID::from_u128(0x191cfac3_a341_470d_b26e_a864f428319c);
pub const IID_IDXGIResource: GUID = GUID::from_u128(0x035f3ab4_482e_4e50_b41f_8a7f8bd8960b);
pub const IID_ID3D11Device: GUID = GUID::from_u128(0xdb6f6ddb_ac77_4e88_8253_819df9bbf140);
pub const IID_ID3D11DeviceContext: GUID = GUID::from_u128(0xc0bfa960_7739_476e_8664_1ac8deed556b);
pub const IID_ID3D11Multithread: GUID = GUID::from_u128(0x9b7e4e00_342c_4106_a19f_4f2704f689f0);
pub const IID_ID3D11Texture2D: GUID = GUID::from_u128(0x6f15aaf2_d208_4e89_9ab4_489535d34f9c);
pub const IID_ID3D11VideoDevice: GUID = GUID::from_u128(0x10ec4d5b_975a_4689_b9e4_d0aac30fe333);
pub const IID_ID3D11VideoContext: GUID = GUID::from_u128(0x61f21c45_3c0e_4a74_9cea_67100d9ad5e4);
pub const IID_ID3D11VideoProcessor: GUID = GUID::from_u128(0x16106276_091c_4641_956a_4b0f6328056d);
pub const IID_ID3D11VideoProcessorEnumerator: GUID = GUID::from_u128(0x31627037_53ab_4200_9061_60fad9abfe46);
pub const IID_ID3D11VideoProcessorInputView: GUID = GUID::from_u128(0x11ec4a59_3801_4de5_83af_7a390396b656);
pub const IID_ID3D11VideoProcessorOutputView: GUID = GUID::from_u128(0xa3f611e4_a159_4327_85b6_652c922008da);

pub const IID_IMFTransform: GUID = GUID::from_u128(0xbf94c121_5b05_4e6f_8000_ba598961414d);
pub const IID_IMFMediaEventGenerator: GUID = GUID::from_u128(0x2cd0bd52_bcd5_4b89_b62c_eadc0c031e7d);
pub const IID_IMFMediaEvent: GUID = GUID::from_u128(0xdf5943f4_6232_4d16_a3af_52ef5ff588d6);
pub const IID_IMFActivate: GUID = GUID::from_u128(0x7fee9e4f_4485_44a2_9596_2e8032f0fb8d);
pub const IID_IMFAttributes: GUID = GUID::from_u128(0x2cd2d928_9d76_4d4b_9370_8788c73189bb);
pub const IID_IMFMediaType: GUID = GUID::from_u128(0x44065831_61b1_4fab_8688_49e164ed10d8);
pub const IID_IMFSample: GUID = GUID::from_u128(0xc40a00f2_b93a_4d80_ae8c_5a1c634f58e4);
pub const IID_IMFMediaBuffer: GUID = GUID::from_u128(0x04563556_0739_47e2_8124_174aec142ec6);
pub const IID_IMF2DBuffer: GUID = GUID::from_u128(0x7dc9d5f9_9ed9_44ec_9bbf_0600bb589fbb);
pub const IID_IMFDXGIDeviceManager: GUID = GUID::from_u128(0xeb533d1a_2db1_4e44_89c8_35930268297b);
pub const IID_IMFShutdown: GUID = GUID::from_u128(0x97ec2ea4_0e42_4937_97ac_9d6d328824e1);

pub const MFT_CATEGORY_VIDEO_ENCODER: GUID = GUID::from_u128(0xf79eac7d_e545_4387_bdee_d647d7bde42a);
pub const MF_LOW_LATENCY: GUID = GUID::from_u128(0x9c27891a_ed7a_40e1_88e8_b22727a024ee);
pub const MF_TRANSFORM_ASYNC_UNLOCK: GUID = GUID::from_u128(0xe5666d6b_3422_4eb6_a421_da7db1f8e207);
pub const MEDIATYPE_Video: GUID = fourcc_guid(b"vids");
pub const MFVideoFormat_NV12: GUID = fourcc_guid(b"NV12");
pub const MFVideoFormat_HEVC: GUID = fourcc_guid(b"HEVC");
pub const MF_MT_MAJOR_TYPE: GUID = GUID::from_u128(0x48eba18e_f8c9_4687_bf11_0a74c9f96a8f);
pub const MF_MT_SUBTYPE: GUID = GUID::from_u128(0xf7e34c9a_42e8_4714_b74b_cb29d72c35e5);
pub const MF_MT_AVG_BITRATE: GUID = GUID::from_u128(0x20332624_fb0d_4d9e_bd0d_cbf6786c102e);
pub const MF_MT_INTERLACE_MODE: GUID = GUID::from_u128(0xe2724bb8_e676_4806_b4b2_a8d6efb44ccd);
pub const MF_MT_FRAME_SIZE: GUID = GUID::from_u128(0x1652c33d_d6b2_4012_b834_72030849a37d);
pub const MF_MT_FRAME_RATE: GUID = GUID::from_u128(0xc459a2e8_3d2c_4e44_b132_fee5156c7bb0);
pub const MF_MT_PIXEL_ASPECT_RATIO: GUID = GUID::from_u128(0xc6376a1e_8d0a_4027_be45_6d9a0ad39bb6);

// COM Interface tag structs
pub struct IUnknownTag;
impl ComInterface for IUnknownTag { const IID: GUID = IID_IUnknown; }
pub type IUnknown = ComPtr<IUnknownTag>;

pub struct IDXGIFactory1Tag;
impl ComInterface for IDXGIFactory1Tag { const IID: GUID = IID_IDXGIFactory1; }
pub type IDXGIFactory1 = ComPtr<IDXGIFactory1Tag>;

pub struct IDXGIAdapter1Tag;
impl ComInterface for IDXGIAdapter1Tag { const IID: GUID = IID_IDXGIAdapter1; }
pub type IDXGIAdapter1 = ComPtr<IDXGIAdapter1Tag>;

pub struct IDXGIOutputTag;
impl ComInterface for IDXGIOutputTag { const IID: GUID = IID_IDXGIOutput; }
pub type IDXGIOutput = ComPtr<IDXGIOutputTag>;

pub struct IDXGIOutput1Tag;
impl ComInterface for IDXGIOutput1Tag { const IID: GUID = IID_IDXGIOutput1; }
pub type IDXGIOutput1 = ComPtr<IDXGIOutput1Tag>;

pub struct IDXGIOutputDuplicationTag;
impl ComInterface for IDXGIOutputDuplicationTag { const IID: GUID = IID_IDXGIOutputDuplication; }
pub type IDXGIOutputDuplication = ComPtr<IDXGIOutputDuplicationTag>;

pub struct IDXGIResourceTag;
impl ComInterface for IDXGIResourceTag { const IID: GUID = IID_IDXGIResource; }
pub type IDXGIResource = ComPtr<IDXGIResourceTag>;

pub struct ID3D11DeviceTag;
impl ComInterface for ID3D11DeviceTag { const IID: GUID = IID_ID3D11Device; }
pub type ID3D11Device = ComPtr<ID3D11DeviceTag>;

pub struct ID3D11DeviceContextTag;
impl ComInterface for ID3D11DeviceContextTag { const IID: GUID = IID_ID3D11DeviceContext; }
pub type ID3D11DeviceContext = ComPtr<ID3D11DeviceContextTag>;

pub struct ID3D11MultithreadTag;
impl ComInterface for ID3D11MultithreadTag { const IID: GUID = IID_ID3D11Multithread; }
pub type ID3D11Multithread = ComPtr<ID3D11MultithreadTag>;

pub struct ID3D11Texture2DTag;
impl ComInterface for ID3D11Texture2DTag { const IID: GUID = IID_ID3D11Texture2D; }
pub type ID3D11Texture2D = ComPtr<ID3D11Texture2DTag>;

pub struct ID3D11VideoDeviceTag;
impl ComInterface for ID3D11VideoDeviceTag { const IID: GUID = IID_ID3D11VideoDevice; }
pub type ID3D11VideoDevice = ComPtr<ID3D11VideoDeviceTag>;

pub struct ID3D11VideoContextTag;
impl ComInterface for ID3D11VideoContextTag { const IID: GUID = IID_ID3D11VideoContext; }
pub type ID3D11VideoContext = ComPtr<ID3D11VideoContextTag>;

pub struct ID3D11VideoProcessorTag;
impl ComInterface for ID3D11VideoProcessorTag { const IID: GUID = IID_ID3D11VideoProcessor; }
pub type ID3D11VideoProcessor = ComPtr<ID3D11VideoProcessorTag>;

pub struct ID3D11VideoProcessorEnumeratorTag;
impl ComInterface for ID3D11VideoProcessorEnumeratorTag { const IID: GUID = IID_ID3D11VideoProcessorEnumerator; }
pub type ID3D11VideoProcessorEnumerator = ComPtr<ID3D11VideoProcessorEnumeratorTag>;

pub struct ID3D11VideoProcessorInputViewTag;
impl ComInterface for ID3D11VideoProcessorInputViewTag { const IID: GUID = IID_ID3D11VideoProcessorInputView; }
pub type ID3D11VideoProcessorInputView = ComPtr<ID3D11VideoProcessorInputViewTag>;

pub struct ID3D11VideoProcessorOutputViewTag;
impl ComInterface for ID3D11VideoProcessorOutputViewTag { const IID: GUID = IID_ID3D11VideoProcessorOutputView; }
pub type ID3D11VideoProcessorOutputView = ComPtr<ID3D11VideoProcessorOutputViewTag>;

pub struct IMFTransformTag;
impl ComInterface for IMFTransformTag { const IID: GUID = IID_IMFTransform; }
pub type IMFTransform = ComPtr<IMFTransformTag>;

pub struct IMFMediaEventGeneratorTag;
impl ComInterface for IMFMediaEventGeneratorTag { const IID: GUID = IID_IMFMediaEventGenerator; }
pub type IMFMediaEventGenerator = ComPtr<IMFMediaEventGeneratorTag>;

pub struct IMFShutdownTag;
impl ComInterface for IMFShutdownTag { const IID: GUID = IID_IMFShutdown; }
pub type IMFShutdown = ComPtr<IMFShutdownTag>;

pub struct IMFMediaEventTag;
impl ComInterface for IMFMediaEventTag { const IID: GUID = IID_IMFMediaEvent; }
pub type IMFMediaEvent = ComPtr<IMFMediaEventTag>;

pub struct IMFActivateTag;
impl ComInterface for IMFActivateTag { const IID: GUID = IID_IMFActivate; }
pub type IMFActivate = ComPtr<IMFActivateTag>;

pub struct IMFAttributesTag;
impl ComInterface for IMFAttributesTag { const IID: GUID = IID_IMFAttributes; }
pub type IMFAttributes = ComPtr<IMFAttributesTag>;

pub struct IMFMediaTypeTag;
impl ComInterface for IMFMediaTypeTag { const IID: GUID = IID_IMFMediaType; }
pub type IMFMediaType = ComPtr<IMFMediaTypeTag>;

pub struct IMFSampleTag;
impl ComInterface for IMFSampleTag { const IID: GUID = IID_IMFSample; }
pub type IMFSample = ComPtr<IMFSampleTag>;

pub struct IMFMediaBufferTag;
impl ComInterface for IMFMediaBufferTag { const IID: GUID = IID_IMFMediaBuffer; }
pub type IMFMediaBuffer = ComPtr<IMFMediaBufferTag>;

pub struct IMF2DBufferTag;
impl ComInterface for IMF2DBufferTag { const IID: GUID = IID_IMF2DBuffer; }
pub type IMF2DBuffer = ComPtr<IMF2DBufferTag>;

pub struct IMFDXGIDeviceManagerTag;
impl ComInterface for IMFDXGIDeviceManagerTag { const IID: GUID = IID_IMFDXGIDeviceManager; }
pub type IMFDXGIDeviceManager = ComPtr<IMFDXGIDeviceManagerTag>;

// ----------------------------------------------------------- Interface methods

impl IDXGIFactory1 {
    pub fn EnumAdapters1(&self, adapter: u32) -> Result<IDXGIAdapter1> {
        let mut out: *mut c_void = std::ptr::null_mut();
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT;
            let f: Fn = self.vtbl_slot(12);
            let hr = f(self.ptr, adapter, &mut out);
            check_hr(hr)?;
            Ok(IDXGIAdapter1::from_raw(out))
        }
    }
}

impl IDXGIAdapter1 {
    pub fn EnumOutputs(&self, output: u32) -> Result<IDXGIOutput> {
        let mut out: *mut c_void = std::ptr::null_mut();
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT;
            let f: Fn = self.vtbl_slot(7);
            let hr = f(self.ptr, output, &mut out);
            check_hr(hr)?;
            Ok(IDXGIOutput::from_raw(out))
        }
    }
}

impl IDXGIOutput {
    pub fn GetDesc(&self) -> Result<DXGI_OUTPUT_DESC> {
        let mut desc = DXGI_OUTPUT_DESC::default();
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut DXGI_OUTPUT_DESC) -> HRESULT;
            let f: Fn = self.vtbl_slot(7);
            let hr = f(self.ptr, &mut desc);
            check_hr(hr)?;
            Ok(desc)
        }
    }
}

impl IDXGIOutput1 {
    pub fn DuplicateOutput(&self, device: &ID3D11Device) -> Result<IDXGIOutputDuplication> {
        let mut out: *mut c_void = std::ptr::null_mut();
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
            let f: Fn = self.vtbl_slot(22);
            let hr = f(self.ptr, device.ptr, &mut out);
            check_hr(hr)?;
            Ok(IDXGIOutputDuplication::from_raw(out))
        }
    }
}

impl IDXGIOutputDuplication {
    pub fn AcquireNextFrame(
        &self,
        timeout_ms: u32,
        info: &mut DXGI_OUTDUPL_FRAME_INFO,
        resource: &mut Option<IDXGIResource>,
    ) -> Result<()> {
        let mut res_raw: *mut c_void = std::ptr::null_mut();
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                u32,
                *mut DXGI_OUTDUPL_FRAME_INFO,
                *mut *mut c_void,
            ) -> HRESULT;
            let f: Fn = self.vtbl_slot(8);
            let hr = f(self.ptr, timeout_ms, info, &mut res_raw);
            if hr >= 0 && !res_raw.is_null() {
                *resource = Some(IDXGIResource::from_raw(res_raw));
            } else {
                *resource = None;
            }
            check_hr(hr)
        }
    }

    pub fn GetFramePointerShape(
        &self,
        buffer_size: u32,
        buffer: *mut c_void,
        required_size: &mut u32,
        info: &mut DXGI_OUTDUPL_POINTER_SHAPE_INFO,
    ) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                u32,
                *mut c_void,
                *mut u32,
                *mut DXGI_OUTDUPL_POINTER_SHAPE_INFO,
            ) -> HRESULT;
            let f: Fn = self.vtbl_slot(11);
            check_hr(f(self.ptr, buffer_size, buffer, required_size, info))
        }
    }

    pub fn ReleaseFrame(&self) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void) -> HRESULT;
            let f: Fn = self.vtbl_slot(14);
            check_hr(f(self.ptr))
        }
    }
}

impl ID3D11Multithread {
    pub fn SetMultithreadProtected(&self, b_protect: bool) -> bool {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, BOOL) -> BOOL;
            let f: Fn = self.vtbl_slot(5);
            f(self.ptr, if b_protect { 1 } else { 0 }) != 0
        }
    }
}

impl ID3D11Device {
    pub fn CreateTexture2D(
        &self,
        desc: &D3D11_TEXTURE2D_DESC,
        _data: Option<*const c_void>,
        out: Option<&mut Option<ID3D11Texture2D>>,
    ) -> Result<()> {
        let mut tex_raw: *mut c_void = std::ptr::null_mut();
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                *const D3D11_TEXTURE2D_DESC,
                *const c_void,
                *mut *mut c_void,
            ) -> HRESULT;
            let f: Fn = self.vtbl_slot(5);
            let hr = f(self.ptr, desc, std::ptr::null(), &mut tex_raw);
            check_hr(hr)?;
            if let Some(o) = out {
                if !tex_raw.is_null() {
                    *o = Some(ID3D11Texture2D::from_raw(tex_raw));
                } else {
                    *o = None;
                }
            } else if !tex_raw.is_null() {
                // If caller didn't take ownership, release it
                raw_release(tex_raw);
            }
            Ok(())
        }
    }
}

impl ID3D11DeviceContext {
    pub fn CopyResource(&self, dst: &ID3D11Texture2D, src: &ID3D11Texture2D) {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void);
            let f: Fn = self.vtbl_slot(47);
            f(self.ptr, dst.ptr, src.ptr);
        }
    }

    pub fn Map(
        &self,
        resource: &ID3D11Texture2D,
        subresource: u32,
        map_type: u32,
        map_flags: u32,
        mapped: Option<&mut D3D11_MAPPED_SUBRESOURCE>,
    ) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                u32,
                u32,
                u32,
                *mut D3D11_MAPPED_SUBRESOURCE,
            ) -> HRESULT;
            let f: Fn = self.vtbl_slot(14);
            let m_ptr = match mapped {
                Some(m) => m as *mut _,
                None => std::ptr::null_mut(),
            };
            check_hr(f(self.ptr, resource.ptr, subresource, map_type, map_flags, m_ptr))
        }
    }

    pub fn Unmap(&self, resource: &ID3D11Texture2D, subresource: u32) {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut c_void, u32);
            let f: Fn = self.vtbl_slot(15);
            f(self.ptr, resource.ptr, subresource);
        }
    }
}

impl ID3D11VideoDevice {
    pub fn CreateVideoProcessorEnumerator(
        &self,
        desc: &D3D11_VIDEO_PROCESSOR_CONTENT_DESC,
    ) -> Result<ID3D11VideoProcessorEnumerator> {
        let mut out: *mut c_void = std::ptr::null_mut();
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                *const D3D11_VIDEO_PROCESSOR_CONTENT_DESC,
                *mut *mut c_void,
            ) -> HRESULT;
            let f: Fn = self.vtbl_slot(10);
            check_hr(f(self.ptr, desc, &mut out))?;
            Ok(ID3D11VideoProcessorEnumerator::from_raw(out))
        }
    }

    pub fn CreateVideoProcessor(
        &self,
        enumerator: &ID3D11VideoProcessorEnumerator,
        rate_index: u32,
    ) -> Result<ID3D11VideoProcessor> {
        let mut out: *mut c_void = std::ptr::null_mut();
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                u32,
                *mut *mut c_void,
            ) -> HRESULT;
            let f: Fn = self.vtbl_slot(4);
            check_hr(f(self.ptr, enumerator.ptr, rate_index, &mut out))?;
            Ok(ID3D11VideoProcessor::from_raw(out))
        }
    }

    pub fn CreateVideoProcessorInputView(
        &self,
        resource: &ID3D11Texture2D,
        enumerator: &ID3D11VideoProcessorEnumerator,
        desc: &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
        out: Option<&mut Option<ID3D11VideoProcessorInputView>>,
    ) -> Result<()> {
        let mut view: *mut c_void = std::ptr::null_mut();
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *mut c_void,
                *const D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
                *mut *mut c_void,
            ) -> HRESULT;
            let f: Fn = self.vtbl_slot(8);
            check_hr(f(self.ptr, resource.ptr, enumerator.ptr, desc, &mut view))?;
            if let Some(o) = out {
                *o = if !view.is_null() {
                    Some(ID3D11VideoProcessorInputView::from_raw(view))
                } else {
                    None
                };
            }
            Ok(())
        }
    }

    pub fn CreateVideoProcessorOutputView(
        &self,
        resource: &ID3D11Texture2D,
        enumerator: &ID3D11VideoProcessorEnumerator,
        desc: &D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC,
        out: Option<&mut Option<ID3D11VideoProcessorOutputView>>,
    ) -> Result<()> {
        let mut view: *mut c_void = std::ptr::null_mut();
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *mut c_void,
                *const D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC,
                *mut *mut c_void,
            ) -> HRESULT;
            let f: Fn = self.vtbl_slot(9);
            check_hr(f(self.ptr, resource.ptr, enumerator.ptr, desc, &mut view))?;
            if let Some(o) = out {
                *o = if !view.is_null() {
                    Some(ID3D11VideoProcessorOutputView::from_raw(view))
                } else {
                    None
                };
            }
            Ok(())
        }
    }
}

impl ID3D11VideoContext {
    pub fn VideoProcessorSetOutputColorSpace(
        &self,
        processor: &ID3D11VideoProcessor,
        space: &D3D11_VIDEO_PROCESSOR_COLOR_SPACE,
    ) {
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *const D3D11_VIDEO_PROCESSOR_COLOR_SPACE,
            );
            let f: Fn = self.vtbl_slot(15);
            f(self.ptr, processor.ptr, space);
        }
    }

    pub fn VideoProcessorSetStreamFrameFormat(
        &self,
        processor: &ID3D11VideoProcessor,
        stream_index: u32,
        format: u32,
    ) {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut c_void, u32, u32);
            let f: Fn = self.vtbl_slot(27);
            f(self.ptr, processor.ptr, stream_index, format);
        }
    }

    pub fn VideoProcessorSetStreamColorSpace(
        &self,
        processor: &ID3D11VideoProcessor,
        stream_index: u32,
        space: &D3D11_VIDEO_PROCESSOR_COLOR_SPACE,
    ) {
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                u32,
                *const D3D11_VIDEO_PROCESSOR_COLOR_SPACE,
            );
            let f: Fn = self.vtbl_slot(28);
            f(self.ptr, processor.ptr, stream_index, space);
        }
    }

    pub fn VideoProcessorSetStreamSourceRect(
        &self,
        processor: &ID3D11VideoProcessor,
        stream_index: u32,
        enable: bool,
        rect: Option<&RECT>,
    ) {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut c_void, u32, BOOL, *const RECT);
            let f: Fn = self.vtbl_slot(30);
            let r_ptr = match rect {
                Some(r) => r as *const _,
                None => std::ptr::null(),
            };
            f(self.ptr, processor.ptr, stream_index, if enable { 1 } else { 0 }, r_ptr);
        }
    }

    pub fn VideoProcessorSetStreamDestRect(
        &self,
        processor: &ID3D11VideoProcessor,
        stream_index: u32,
        enable: bool,
        rect: Option<&RECT>,
    ) {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut c_void, u32, BOOL, *const RECT);
            let f: Fn = self.vtbl_slot(31);
            let r_ptr = match rect {
                Some(r) => r as *const _,
                None => std::ptr::null(),
            };
            f(self.ptr, processor.ptr, stream_index, if enable { 1 } else { 0 }, r_ptr);
        }
    }

    pub fn VideoProcessorBlt(
        &self,
        processor: &ID3D11VideoProcessor,
        output_view: &ID3D11VideoProcessorOutputView,
        output_frame: u32,
        streams: &[D3D11_VIDEO_PROCESSOR_STREAM],
    ) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *mut c_void,
                u32,
                u32,
                *const D3D11_VIDEO_PROCESSOR_STREAM,
            ) -> HRESULT;
            let f: Fn = self.vtbl_slot(53);
            check_hr(f(
                self.ptr,
                processor.ptr,
                output_view.ptr,
                output_frame,
                streams.len() as u32,
                streams.as_ptr(),
            ))
        }
    }
}

// ----------------------------------------------------------- Media Foundation

pub const MF_VERSION: u32 = 0x00020070;
pub const MFT_ENUM_FLAG_HARDWARE: u32 = 0x00000004;
pub const MFT_ENUM_FLAG_ALL: u32 = 0x0000003F;
pub const MFT_ENUM_FLAG_SORTANDFILTER: u32 = 0x00000040;
pub const MFT_MESSAGE_COMMAND_FLUSH: u32 = 0x0;
pub const MFT_MESSAGE_SET_D3D_MANAGER: u32 = 0x2;
pub const MFT_MESSAGE_NOTIFY_BEGIN_STREAMING: u32 = 0x10000000;
pub const MFT_MESSAGE_NOTIFY_END_STREAMING: u32 = 0x10000001;
pub const MFT_MESSAGE_NOTIFY_START_OF_STREAM: u32 = 0x10000003;
pub const MFT_MESSAGE_NOTIFY_END_OF_STREAM: u32 = 0x10000002;
pub const METRANSFORM_NEED_INPUT: u32 = 601;
pub const METRANSFORM_HAVE_OUTPUT: u32 = 602;
pub const MFVIDEO_INTERLACE_PROGRESSIVE: u32 = 2;
pub const MF_EVENT_FLAG_NO_WAIT: u32 = 0x1;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct MFT_REGISTER_TYPE_INFO {
    pub guidMajorType: GUID,
    pub guidSubtype: GUID,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct MFT_OUTPUT_STREAM_INFO {
    pub dwFlags: u32,
    pub cbSize: u32,
    pub cbAlignment: u32,
}

#[repr(C)]
pub struct MFT_OUTPUT_DATA_BUFFER {
    pub dwStreamID: u32,
    pub pSample: *mut c_void,
    pub dwStatus: u32,
    pub pEvents: *mut c_void,
}

impl IMFTransform {
    pub fn GetOutputStreamInfo(&self, stream_id: u32) -> Result<MFT_OUTPUT_STREAM_INFO> {
        let mut info = MFT_OUTPUT_STREAM_INFO::default();
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                u32,
                *mut MFT_OUTPUT_STREAM_INFO,
            ) -> HRESULT;
            let f: Fn = self.vtbl_slot(7);
            check_hr(f(self.ptr, stream_id, &mut info))?;
            Ok(info)
        }
    }

    pub fn GetAttributes(&self) -> Result<IMFAttributes> {
        let mut out: *mut c_void = std::ptr::null_mut();
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
            let f: Fn = self.vtbl_slot(8);
            check_hr(f(self.ptr, &mut out))?;
            Ok(IMFAttributes::from_raw(out))
        }
    }

    pub fn SetInputType(
        &self,
        stream_id: u32,
        media_type: &IMFMediaType,
        flags: u32,
    ) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, u32, *mut c_void, u32) -> HRESULT;
            let f: Fn = self.vtbl_slot(15);
            check_hr(f(self.ptr, stream_id, media_type.ptr, flags))
        }
    }

    pub fn SetOutputType(
        &self,
        stream_id: u32,
        media_type: &IMFMediaType,
        flags: u32,
    ) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, u32, *mut c_void, u32) -> HRESULT;
            let f: Fn = self.vtbl_slot(16);
            check_hr(f(self.ptr, stream_id, media_type.ptr, flags))
        }
    }

    pub fn ProcessMessage(&self, msg: u32, param: usize) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, u32, usize) -> HRESULT;
            let f: Fn = self.vtbl_slot(23);
            check_hr(f(self.ptr, msg, param))
        }
    }

    pub fn ProcessInput(&self, stream_id: u32, sample: &IMFSample, flags: u32) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, u32, *mut c_void, u32) -> HRESULT;
            let f: Fn = self.vtbl_slot(24);
            check_hr(f(self.ptr, stream_id, sample.ptr, flags))
        }
    }

    pub fn ProcessOutput(
        &self,
        flags: u32,
        buffers: &mut [MFT_OUTPUT_DATA_BUFFER],
        status: &mut u32,
    ) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                u32,
                u32,
                *mut MFT_OUTPUT_DATA_BUFFER,
                *mut u32,
            ) -> HRESULT;
            let f: Fn = self.vtbl_slot(25);
            check_hr(f(
                self.ptr,
                flags,
                buffers.len() as u32,
                buffers.as_mut_ptr(),
                status,
            ))
        }
    }
}

impl IMFAttributes {
    pub fn SetUINT32(&self, key: &GUID, val: u32) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *const GUID, u32) -> HRESULT;
            let f: Fn = self.vtbl_slot(21);
            check_hr(f(self.ptr, key, val))
        }
    }

    pub fn SetUINT64(&self, key: &GUID, val: u64) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *const GUID, u64) -> HRESULT;
            let f: Fn = self.vtbl_slot(22);
            check_hr(f(self.ptr, key, val))
        }
    }

    pub fn SetGUID(&self, key: &GUID, val: &GUID) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *const GUID, *const GUID) -> HRESULT;
            let f: Fn = self.vtbl_slot(24);
            check_hr(f(self.ptr, key, val))
        }
    }
}

impl IMFMediaType {
    pub fn SetUINT32(&self, key: &GUID, val: u32) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *const GUID, u32) -> HRESULT;
            let f: Fn = self.vtbl_slot(21);
            check_hr(f(self.ptr, key, val))
        }
    }

    pub fn SetUINT64(&self, key: &GUID, val: u64) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *const GUID, u64) -> HRESULT;
            let f: Fn = self.vtbl_slot(22);
            check_hr(f(self.ptr, key, val))
        }
    }

    pub fn SetGUID(&self, key: &GUID, val: &GUID) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *const GUID, *const GUID) -> HRESULT;
            let f: Fn = self.vtbl_slot(24);
            check_hr(f(self.ptr, key, val))
        }
    }
}

impl IMFSample {
    pub fn GetSampleTime(&self) -> Result<i64> {
        let mut time = 0i64;
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut i64) -> HRESULT;
            let f: Fn = self.vtbl_slot(35);
            check_hr(f(self.ptr, &mut time))?;
            Ok(time)
        }
    }

    pub fn SetSampleTime(&self, time: i64) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, i64) -> HRESULT;
            let f: Fn = self.vtbl_slot(36);
            check_hr(f(self.ptr, time))
        }
    }

    pub fn SetSampleDuration(&self, duration: i64) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, i64) -> HRESULT;
            let f: Fn = self.vtbl_slot(38);
            check_hr(f(self.ptr, duration))
        }
    }

    pub fn ConvertToContiguousBuffer(&self) -> Result<IMFMediaBuffer> {
        let mut out: *mut c_void = std::ptr::null_mut();
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
            let f: Fn = self.vtbl_slot(41);
            check_hr(f(self.ptr, &mut out))?;
            Ok(IMFMediaBuffer::from_raw(out))
        }
    }

    pub fn AddBuffer(&self, buffer: &IMFMediaBuffer) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT;
            let f: Fn = self.vtbl_slot(42);
            check_hr(f(self.ptr, buffer.ptr))
        }
    }
}

impl IMFMediaBuffer {
    pub fn Lock(
        &self,
        ptr: &mut *mut u8,
        max_len: Option<&mut u32>,
        cur_len: Option<&mut u32>,
    ) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(
                *mut c_void,
                *mut *mut u8,
                *mut u32,
                *mut u32,
            ) -> HRESULT;
            let f: Fn = self.vtbl_slot(3);
            let max_p = match max_len {
                Some(m) => m as *mut _,
                None => std::ptr::null_mut(),
            };
            let cur_p = match cur_len {
                Some(c) => c as *mut _,
                None => std::ptr::null_mut(),
            };
            check_hr(f(self.ptr, ptr as *mut _, max_p, cur_p))
        }
    }

    pub fn Unlock(&self) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void) -> HRESULT;
            let f: Fn = self.vtbl_slot(4);
            check_hr(f(self.ptr))
        }
    }

    pub fn SetCurrentLength(&self, len: u32) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, u32) -> HRESULT;
            let f: Fn = self.vtbl_slot(6);
            check_hr(f(self.ptr, len))
        }
    }
}

impl IMF2DBuffer {
    pub fn GetContiguousLength(&self) -> Result<u32> {
        let mut len = 0u32;
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT;
            let f: Fn = self.vtbl_slot(7);
            check_hr(f(self.ptr, &mut len))?;
            Ok(len)
        }
    }
}

impl IMFMediaEventGenerator {
    pub fn GetEvent(&self, flags: u32) -> Result<IMFMediaEvent> {
        let mut out: *mut c_void = std::ptr::null_mut();
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT;
            let f: Fn = self.vtbl_slot(3);
            check_hr(f(self.ptr, flags, &mut out))?;
            Ok(IMFMediaEvent::from_raw(out))
        }
    }
}

impl IMFShutdown {
    pub fn Shutdown(&self) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void) -> HRESULT;
            let f: Fn = self.vtbl_slot(3);
            check_hr(f(self.ptr))
        }
    }
}

impl IMFMediaEvent {
    pub fn GetType(&self) -> Result<u32> {
        let mut ty = 0u32;
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT;
            let f: Fn = self.vtbl_slot(33);
            check_hr(f(self.ptr, &mut ty))?;
            Ok(ty)
        }
    }
}

impl IMFActivate {
    pub fn ActivateObject<U: ComInterface>(&self) -> Result<ComPtr<U>> {
        let mut out: *mut c_void = std::ptr::null_mut();
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
            let f: Fn = self.vtbl_slot(33);
            check_hr(f(self.ptr, &U::IID, &mut out))?;
            Ok(ComPtr::from_raw(out))
        }
    }
}

impl IMFDXGIDeviceManager {
    pub fn ResetDevice(&self, device: &ID3D11Device, reset_token: u32) -> Result<()> {
        unsafe {
            type Fn = unsafe extern "system" fn(*mut c_void, *mut c_void, u32) -> HRESULT;
            let f: Fn = self.vtbl_slot(7);
            check_hr(f(self.ptr, device.ptr, reset_token))
        }
    }
}

// ------------------------------------------------------------- Display & GDI

pub const MONITORINFOF_PRIMARY: u32 = 0x1;
pub const CDS_UPDATEREGISTRY: u32 = 0x00000001;
pub const CDS_SET_PRIMARY: u32 = 0x00000010;
pub const CDS_DETACH: u32 = 0x00000008;
pub const DISP_CHANGE_SUCCESSFUL: i32 = 0;
pub const ENUM_CURRENT_SETTINGS: u32 = 0xFFFFFFFF;
pub const DM_POSITION: u32 = 0x00000020;
pub const DM_PELSWIDTH: u32 = 0x00080000;
pub const DM_PELSHEIGHT: u32 = 0x00100000;
pub const DM_DISPLAYFREQUENCY: u32 = 0x00400000;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct MONITORINFO {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct MONITORINFOEXW {
    pub monitorInfo: MONITORINFO,
    pub szDevice: [u16; 32],
}

impl Default for MONITORINFOEXW {
    fn default() -> Self {
        Self {
            monitorInfo: MONITORINFO::default(),
            szDevice: [0; 32],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct DISPLAY_DEVICEW {
    pub cb: u32,
    pub DeviceName: [u16; 32],
    pub DeviceString: [u16; 128],
    pub StateFlags: u32,
    pub DeviceID: [u16; 128],
    pub DeviceKey: [u16; 128],
}

impl Default for DISPLAY_DEVICEW {
    fn default() -> Self {
        Self {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            DeviceName: [0; 32],
            DeviceString: [0; 128],
            StateFlags: 0,
            DeviceID: [0; 128],
            DeviceKey: [0; 128],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct DEVMODEW {
    pub dmDeviceName: [u16; 32],
    pub dmSpecVersion: u16,
    pub dmDriverVersion: u16,
    pub dmSize: u16,
    pub dmDriverExtra: u16,
    pub dmFields: u32,
    pub dmPosition: POINT,
    pub dmDisplayOrientation: u32,
    pub dmDisplayFixedOutput: u32,
    pub dmColor: i16,
    pub dmDuplex: i16,
    pub dmYResolution: i16,
    pub dmTTOption: i16,
    pub dmCollate: i16,
    pub dmFormName: [u16; 32],
    pub dmLogPixels: u16,
    pub dmBitsPerPel: u32,
    pub dmPelsWidth: u32,
    pub dmPelsHeight: u32,
    pub dmDisplayFlags: u32,
    pub dmDisplayFrequency: u32,
    pub dmICMMethod: u32,
    pub dmICMIntent: u32,
    pub dmMediaType: u32,
    pub dmDitherType: u32,
    pub dmReserved1: u32,
    pub dmReserved2: u32,
    pub dmPanningWidth: u32,
    pub dmPanningHeight: u32,
}

impl Default for DEVMODEW {
    fn default() -> Self {
        let mut dm: Self = unsafe { std::mem::zeroed() };
        dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        dm
    }
}

pub type MONITORENUMPROC = unsafe extern "system" fn(
    HMONITOR,
    HDC,
    *mut RECT,
    LPARAM,
) -> BOOL;

// ------------------------------------------------------------- User & Input

pub const INPUT_MOUSE: u32 = 0;
pub const INPUT_KEYBOARD: u32 = 1;
pub const MOUSEEVENTF_MOVE: u32 = 0x0001;
pub const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
pub const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
pub const MOUSEEVENTF_WHEEL: u32 = 0x0800;
pub const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;
pub const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;
pub const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
pub const KEYEVENTF_KEYUP: u32 = 0x0002;
pub const KEYEVENTF_SCANCODE: u32 = 0x0008;

pub const SM_XVIRTUALSCREEN: i32 = 76;
pub const SM_YVIRTUALSCREEN: i32 = 77;
pub const SM_CXVIRTUALSCREEN: i32 = 78;
pub const SM_CYVIRTUALSCREEN: i32 = 79;
pub const HIGH_PRIORITY_CLASS: u32 = 0x00000080;

// ------------------------------------------------------------- tray icon

/// NOTIFYICONDATAW - the shell's notification-area icon structure.
/// Layout verified with the compiler (tools/print_tray_layouts.cpp): the field order and sizes
/// come from shellapi.h, x64 offsets are cbSize=0, hWnd=8, uID=16, uFlags=20, uCallbackMessage=24,
/// hIcon=32, szTip=40 (128 WCHAR), dwState=296, dwStateMask=300, szInfo=304 (256 WCHAR),
/// uVersion=816, szInfoTitle=820 (64 WCHAR), dwInfoFlags=948, guidItem=952, hBalloonIcon=968.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct NOTIFYICONDATAW {
    pub cbSize: u32,
    pub hWnd: HWND,
    pub uID: u32,
    pub uFlags: u32,
    pub uCallbackMessage: u32,
    pub hIcon: HANDLE,
    pub szTip: [u16; 128],
    pub dwState: u32,
    pub dwStateMask: u32,
    pub szInfo: [u16; 256],
    pub uTimeout: u32,
    pub szInfoTitle: [u16; 64],
    pub dwInfoFlags: u32,
    pub guidItem: GUID,
    pub hBalloonIcon: HANDLE,
}

impl Default for NOTIFYICONDATAW {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

/// WNDCLASSEXW - the window class of the hidden message window.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct WNDCLASSEXW {
    pub cbSize: u32,
    pub style: u32,
    pub lpfnWndProc: WNDPROC,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HANDLE,
    pub hIcon: HANDLE,
    pub hCursor: HANDLE,
    pub hbrBackground: HANDLE,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: HANDLE,
}

impl Default for WNDCLASSEXW {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

pub type WNDPROC = Option<
    unsafe extern "system" fn(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize,
>;

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: usize,
    pub lParam: isize,
    pub time: u32,
    pub pt: POINT,
}

pub const NIM_ADD: u32 = 0x00000000;
pub const NIM_MODIFY: u32 = 0x00000001;
pub const NIM_DELETE: u32 = 0x00000002;
pub const NIM_SETVERSION: u32 = 0x00000004;

pub const NIF_MESSAGE: u32 = 0x00000001;
pub const NIF_ICON: u32 = 0x00000002;
pub const NIF_TIP: u32 = 0x00000004;

pub const NOTIFYICON_VERSION_4: u32 = 4;

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_CONTEXTMENU: u32 = 0x007B;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_RBUTTONUP: u32 = 0x0205;

pub const MF_STRING: u32 = 0x0000;
pub const MF_SEPARATOR: u32 = 0x0800;
pub const MF_CHECKED: u32 = 0x0008;

pub const TPM_RIGHTBUTTON: u32 = 0x0002;
pub const TPM_RETURNCMD: u32 = 0x0100;
pub const TPM_NONOTIFY: u32 = 0x0080;

pub const IMAGE_ICON: u32 = 1;
pub const LR_LOADFROMFILE: u32 = 0x0010;
pub const LR_DEFAULTSIZE: u32 = 0x0040;

pub const IDI_APPLICATION: *const u16 = 32512 as *const u16;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct MOUSEINPUT {
    pub dx: i32,
    pub dy: i32,
    pub mouseData: u32,
    pub dwFlags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct KEYBDINPUT {
    pub wVk: u16,
    pub wScan: u16,
    pub dwFlags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub union INPUT_0 {
    pub mi: MOUSEINPUT,
    pub ki: KEYBDINPUT,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct INPUT {
    pub r#type: u32,
    pub Anonymous: INPUT_0,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct SYSTEMTIME {
    pub wYear: u16,
    pub wMonth: u16,
    pub wDayOfWeek: u16,
    pub wDay: u16,
    pub wHour: u16,
    pub wMinute: u16,
    pub wSecond: u16,
    pub wMilliseconds: u16,
}

// ----------------------------------------------------------- System APIs

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn CreateMutexW(
        lpMutexAttributes: *mut c_void,
        bInitialOwner: BOOL,
        lpName: *const u16,
    ) -> HANDLE;
    pub fn CloseHandle(hObject: HANDLE) -> BOOL;
    pub fn GetLastError() -> DWORD;
    pub fn AttachConsole(dwProcessId: DWORD) -> BOOL;
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn SetPriorityClass(hProcess: HANDLE, dwPriorityClass: DWORD) -> BOOL;
    pub fn GetLocalTime(lpSystemTime: *mut SYSTEMTIME);
    pub fn GetModuleHandleW(lpModuleName: *const u16) -> HANDLE;
    pub fn PeekNamedPipe(
        hNamedPipe: HANDLE,
        lpBuffer: *mut c_void,
        nBufferSize: DWORD,
        lpBytesRead: *mut DWORD,
        lpTotalBytesAvail: *mut DWORD,
        lpBytesLeftThisMessage: *mut DWORD,
    ) -> BOOL;
}

#[link(name = "ole32")]
unsafe extern "system" {
    pub fn CoInitializeEx(pvReserved: *mut c_void, dwCoInit: DWORD) -> HRESULT;
    pub fn CoUninitialize();
    pub fn CoTaskMemFree(pv: *const c_void);
}

pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

#[link(name = "user32")]
unsafe extern "system" {
    pub fn SetProcessDpiAwarenessContext(value: isize) -> BOOL;
    pub fn SendInput(cInputs: UINT, pInputs: *const INPUT, cbSize: i32) -> UINT;
    pub fn GetSystemMetrics(nIndex: i32) -> i32;
    pub fn EnumDisplayMonitors(
        hdc: HDC,
        lprcClip: *const RECT,
        lpfnEnum: Option<MONITORENUMPROC>,
        dwData: LPARAM,
    ) -> BOOL;
    pub fn GetMonitorInfoW(hMonitor: HMONITOR, lpmi: *mut MONITORINFOEXW) -> BOOL;
    pub fn EnumDisplayDevicesW(
        lpDevice: *const u16,
        iDevNum: DWORD,
        lpDisplayDevice: *mut DISPLAY_DEVICEW,
        dwFlags: DWORD,
    ) -> BOOL;
    pub fn EnumDisplaySettingsExW(
        lpszDeviceName: *const u16,
        iModeNum: DWORD,
        lpDevMode: *mut DEVMODEW,
        dwFlags: DWORD,
    ) -> BOOL;
    pub fn ChangeDisplaySettingsExW(
        lpszDeviceName: *const u16,
        lpDevMode: *const DEVMODEW,
        hwnd: HWND,
        dwflags: DWORD,
        lParam: *mut c_void,
    ) -> LONG;
    pub fn OpenDesktopA(
        lpszDesktop: *const u8,
        dwFlags: DWORD,
        fInherit: BOOL,
        dwDesiredAccess: DWORD,
    ) -> *mut c_void;
    pub fn SetThreadDesktop(hDesktop: *mut c_void) -> BOOL;
    pub fn CloseDesktop(hDesktop: *mut c_void) -> BOOL;

    // ---- tray icon ----
    pub fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(
        dwExStyle: DWORD,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: DWORD,
        x: i32,
        y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: HANDLE,
        hInstance: HANDLE,
        lpParam: *mut c_void,
    ) -> HWND;
    pub fn DefWindowProcW(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize;
    pub fn DestroyWindow(hwnd: HWND) -> BOOL;
    pub fn GetMessageW(lpMsg: *mut MSG, hwnd: HWND, wmsgFilterMin: u32, wmsgFilterMax: u32) -> BOOL;
    pub fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(lpMsg: *const MSG) -> isize;
    pub fn PostQuitMessage(nExitCode: i32);
    pub fn LoadImageW(
        hinst: HANDLE,
        name: *const u16,
        type_: u32,
        cx: i32,
        cy: i32,
        fuLoad: u32,
    ) -> HANDLE;
    pub fn DestroyIcon(hIcon: HANDLE) -> BOOL;
    pub fn GetCursorPos(lpPoint: *mut POINT) -> BOOL;
    pub fn SetForegroundWindow(hWnd: HWND) -> BOOL;
    pub fn CreatePopupMenu() -> HANDLE;
    pub fn AppendMenuW(hMenu: HANDLE, uFlags: u32, uIDNewItem: usize, lpNewItem: *const u16) -> BOOL;
    pub fn TrackPopupMenuEx(
        hmenu: HANDLE,
        uFlags: u32,
        x: i32,
        y: i32,
        hwnd: HWND,
        lptpm: *const c_void,
    ) -> u32;
    pub fn DestroyMenu(hMenu: HANDLE) -> BOOL;
}

#[link(name = "shell32")]
unsafe extern "system" {
    pub fn Shell_NotifyIconW(dwMessage: u32, lpData: *const NOTIFYICONDATAW) -> BOOL;
}

pub const DESKTOP_READOBJECTS: u32 = 0x0001;
pub const DESKTOP_WRITEOBJECTS: u32 = 0x0080;
pub const DESKTOP_SWITCHDESKTOP: u32 = 0x0100;

#[link(name = "dxgi")]
unsafe extern "system" {
    pub fn CreateDXGIFactory1(riid: *const GUID, ppFactory: *mut *mut c_void) -> HRESULT;
}

#[link(name = "d3d11")]
unsafe extern "system" {
    pub fn D3D11CreateDevice(
        pAdapter: *mut c_void,
        DriverType: u32,
        Software: *mut c_void,
        Flags: u32,
        pFeatureLevels: *const u32,
        FeatureLevels: u32,
        SDKVersion: u32,
        ppDevice: *mut *mut c_void,
        pFeatureLevel: *mut u32,
        ppImmediateContext: *mut *mut c_void,
    ) -> HRESULT;
}

#[link(name = "mfplat")]
unsafe extern "system" {
    pub fn MFStartup(Version: u32, dwFlags: u32) -> HRESULT;
    pub fn MFTEnumEx(
        guidCategory: GUID,
        Flags: u32,
        pInputType: *const MFT_REGISTER_TYPE_INFO,
        pOutputType: *const MFT_REGISTER_TYPE_INFO,
        pppMFTActivate: *mut *mut *mut c_void,
        pnumMFTActivate: *mut u32,
    ) -> HRESULT;
    pub fn MFCreateMediaType(ppMFType: *mut *mut c_void) -> HRESULT;
    pub fn MFCreateMemoryBuffer(cbMaxLength: DWORD, ppBuffer: *mut *mut c_void) -> HRESULT;
    pub fn MFCreateSample(ppIMFSample: *mut *mut c_void) -> HRESULT;
    pub fn MFCreateDXGIDeviceManager(
        pResetToken: *mut UINT,
        ppDeviceManager: *mut *mut c_void,
    ) -> HRESULT;
    pub fn MFCreateDXGISurfaceBuffer(
        riid: *const GUID,
        punkSurface: *mut c_void,
        uSubresourceIndex: UINT,
        fBottomUpWhenLinear: BOOL,
        ppBuffer: *mut *mut c_void,
    ) -> HRESULT;
}

/// Wide string literal macro: w!("text") -> &[u16] null-terminated.
#[macro_export]
macro_rules! w {
    ($s:expr) => {{
        const S: &str = concat!($s, "\0");
        const W: &[u16] = &$crate::win::utf16_literal(S);
        W.as_ptr()
    }};
}

pub const fn utf16_literal<const N: usize>(s: &str) -> [u16; N] {
    let bytes = s.as_bytes();
    let mut out = [0u16; N];
    let mut i = 0;
    while i < bytes.len() && i < N {
        out[i] = bytes[i] as u16;
        i += 1;
    }
    out
}
