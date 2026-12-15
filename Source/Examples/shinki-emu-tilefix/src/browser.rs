// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;
use wasm_bindgen::prelude::*;
thread_local! {pub(super) static TILE:RefCell<[u8;12]>=const{RefCell::new([0;12])};}
unsafe extern "C" fn cancelled(_: *mut c_void, _: u64) -> u32 {
    0
}
unsafe extern "C" fn emit(_: *mut c_void, _: *const abi::LogRecord) {}
unsafe extern "C" fn flush(_: *mut c_void) {}
fn checked(status: abi::Status) -> Result<(), JsValue> {
    if status == abi::OK {
        Ok(())
    } else {
        Err(format!("Tilefix status {status}").into())
    }
}
#[wasm_bindgen]
pub struct TileSession {
    api: abi::CoreApi,
    handle: abi::Session,
}
#[wasm_bindgen]
impl TileSession {
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: &[u8]) -> Result<Self, JsValue> {
        TILE.set(bytes.try_into().map_err(|_| "invalid TILE length")?);
        // SAFETY: all handles and output storage are local to this Worker.
        unsafe {
            let api = abi::query_core(shinki_emu_query).map_err(|_| "ABI mismatch")?;
            let mut error = abi::Error::default();
            let sink = abi::Diagnostics {
                header: abi::Header::of::<abi::Diagnostics>(),
                context: ptr::null_mut(),
                emit: Some(emit),
                flush: Some(flush),
            };
            checked(api.initialize.unwrap()(&sink, &mut error))?;
            let mut req: abi::OpenRequest = std::mem::zeroed();
            req.header = abi::Header::of::<abi::OpenRequest>();
            req.host.header = abi::Header::of::<abi::HostServices>();
            req.host.cancellation.is_cancelled = Some(cancelled);
            req.game_path = abi::Bytes::new(b"/game");
            req.session_epoch = 1;
            let mut result = std::mem::MaybeUninit::uninit();
            checked(api.open.unwrap()(&req, result.as_mut_ptr(), &mut error))?;
            Ok(Self {
                api,
                handle: result.assume_init().session,
            })
        }
    }
    pub fn pixels(&self) -> Result<Vec<u8>, JsValue> {
        unsafe {
            let mut result = std::mem::MaybeUninit::uninit();
            checked(self.api.frame.unwrap()(
                self.handle,
                Default::default(),
                result.as_mut_ptr(),
                &mut abi::Error::default(),
            ))?;
            let lease =
                abi::CpuFrame::adopt(result.assume_init(), 1).map_err(|_| "invalid lease")?;
            Ok(lease.pixels().to_vec())
        }
    }
    pub fn flip(&self) -> Result<(), JsValue> {
        unsafe {
            let mut event: abi::InputEvent = std::mem::zeroed();
            event.kind = abi::INPUT_KEY;
            event.pressed = 1;
            event.physical_key = abi::Bytes::new(b"Space");
            checked(self.api.input.unwrap()(
                self.handle,
                &event,
                1,
                &mut abi::Error::default(),
            ))
        }
    }
}
impl Drop for TileSession {
    fn drop(&mut self) {
        unsafe {
            self.api.close.unwrap()(self.handle, &mut abi::Error::default());
        }
    }
}
