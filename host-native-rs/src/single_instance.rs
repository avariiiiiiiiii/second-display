//! Single-instance guard: a named mutex, like the C# `SingleInstance`.

use crate::win::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};

const MUTEX_NAME: &[u16] = &[
    b'G' as u16, b'l' as u16, b'o' as u16, b'b' as u16, b'a' as u16, b'l' as u16, b'\\' as u16,
    b'S' as u16, b'e' as u16, b'c' as u16, b'o' as u16, b'n' as u16, b'd' as u16,
    b'D' as u16, b'i' as u16, b's' as u16, b'p' as u16, b'l' as u16, b'a' as u16, b'y' as u16,
    b'H' as u16, b'o' as u16, b's' as u16, b't' as u16, 0,
];

pub struct SingleInstance {
    handle: HANDLE,
}

impl SingleInstance {
    /// Returns `None` if another instance already holds the mutex.
    pub fn acquire() -> Option<Self> {
        unsafe {
            let handle = crate::win::CreateMutexW(
                std::ptr::null_mut(),
                1,
                MUTEX_NAME.as_ptr(),
            );
            if handle.is_null() {
                return None;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                return None;
            }
            Some(Self { handle })
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}
