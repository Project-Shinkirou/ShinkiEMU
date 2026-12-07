use std::{ffi::c_void, ptr::NonNull};

use raw_window_handle::{
    OhosDisplayHandle, OhosNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
};

pub(super) struct NativeWindow {
    ptr: NonNull<c_void>,
    release: unsafe extern "C" fn(*mut c_void),
}

impl NativeWindow {
    /// The pointer must be null or own a native reference released by `release`.
    pub(super) unsafe fn from_acquired(
        ptr: *mut c_void,
        release: unsafe extern "C" fn(*mut c_void),
    ) -> Option<Self> {
        Some(Self {
            ptr: NonNull::new(ptr)?,
            release,
        })
    }

    pub(super) fn as_ptr(&self) -> *mut c_void {
        self.ptr.as_ptr()
    }

    pub(super) fn handles(&self) -> (RawDisplayHandle, RawWindowHandle) {
        (
            OhosDisplayHandle::new().into(),
            OhosNdkWindowHandle::new(self.ptr).into(),
        )
    }
}

impl Drop for NativeWindow {
    fn drop(&mut self) {
        unsafe { (self.release)(self.ptr.as_ptr()) };
    }
}

/// Returns software mode for an explicit override, an initialization error,
/// or an unwinding panic from EGL/WGPU initialization.
pub(super) fn initialize_gpu<T>(
    choice: &str,
    software_override: Option<&str>,
    wgpu_backend: Option<&str>,
    init: impl FnOnce() -> Result<T, String>,
) -> Result<Option<T>, String> {
    if choice == "software"
        || software_override == Some("1")
        || wgpu_backend.is_some_and(|value| value.trim().eq_ignore_ascii_case("software"))
    {
        return Ok(None);
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(init))
        .map_err(|panic| {
            panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap_or("GPU initialization panicked")
                .to_owned()
        })?
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, ptr};

    #[test]
    fn gpu_selection_and_fallback() {
        assert_eq!(initialize_gpu("auto", None, None, || Ok(7)), Ok(Some(7)));
        assert_eq!(
            initialize_gpu("gl", None, Some("gl"), || Ok(7)),
            Ok(Some(7))
        );
        for (choice, force, backend) in [
            ("software", None, None),
            ("auto", Some("1"), None),
            ("auto", None, Some("Software")),
        ] {
            assert_eq!(
                initialize_gpu::<()>(choice, force, backend, || unreachable!()),
                Ok(None)
            );
        }
        assert_eq!(
            initialize_gpu::<()>("auto", None, None, || Err("no EGL adapter".into())),
            Err("no EGL adapter".into())
        );
        assert_eq!(
            initialize_gpu::<()>("auto", None, None, || panic!("EGL validation failed")),
            Err("EGL validation failed".into())
        );
    }

    #[test]
    fn native_window_rejects_null_and_releases_exactly_once() {
        unsafe extern "C" fn release(ptr: *mut c_void) {
            let count = unsafe { &*ptr.cast::<Cell<u32>>() };
            count.set(count.get() + 1);
        }

        assert!(unsafe { NativeWindow::from_acquired(ptr::null_mut(), release) }.is_none());
        let count = Cell::new(0_u32);
        let ptr = ptr::from_ref(&count).cast_mut().cast();
        let owner = unsafe { NativeWindow::from_acquired(ptr, release) }.unwrap();
        let (display, window) = owner.handles();
        assert!(matches!(display, RawDisplayHandle::Ohos(_)));
        assert!(matches!(window, RawWindowHandle::OhosNdk(handle)
            if handle.native_window.as_ptr() == owner.as_ptr() && owner.as_ptr() == ptr));
        assert_eq!(count.get(), 0);
        drop(owner);
        assert_eq!(count.get(), 1);
    }
}
