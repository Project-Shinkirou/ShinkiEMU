use crate::{PatchError, PatchErrorKind, buffer, error::check_cancelled};
use shinki_emu_abi as abi;
use std::{borrow::Cow, ffi::c_void, io::Write, sync::atomic::AtomicBool};

/// Synchronous native-only handler. It must not reenter Lua or retain input.
/// The input and returned output are each limited to 64 MiB.
/// The handler owns its JSON arguments so a worker can queue them without copying.
pub type PatchTransform<'a> =
    dyn FnMut(&str, &[u8], Cow<'static, [u8]>, &AtomicBool) -> Result<Vec<u8>, PatchError> + 'a;

pub(crate) fn missing_core() -> PatchError {
    PatchError::new(
        PatchErrorKind::TransformCoreMissing,
        "select an installed core for this patch",
    )
}

pub(crate) fn validate_operation(operation: &[u8]) -> Result<(), PatchError> {
    if operation.is_empty()
        || operation.len() > abi::MAX_PATCH_OPERATION_BYTES
        || !operation.iter().all(u8::is_ascii_graphic)
    {
        return Err(PatchError::new(
            PatchErrorKind::InvalidRequest,
            "transform operation must be 1–64 printable non-space ASCII bytes",
        ));
    }
    Ok(())
}

pub(crate) fn parameters(args: &mlua::Value) -> Result<Cow<'static, [u8]>, PatchError> {
    let invalid_object = || {
        PatchError::new(
            PatchErrorKind::InvalidRequest,
            "transform arguments must be a JSON object",
        )
    };
    match args {
        mlua::Value::Nil => Ok(Cow::Borrowed(b"{}")),
        mlua::Value::Table(_) => {
            let mut bytes = buffer::BoundedWriter::with_limit(abi::MAX_PATCH_PARAMETERS_BYTES);
            serde_json::to_writer(&mut bytes, args).map_err(parameter_error)?;
            let bytes = bytes.finish();
            if bytes.first() != Some(&b'{') {
                return Err(invalid_object());
            }
            Ok(Cow::Owned(bytes))
        }
        _ => Err(invalid_object()),
    }
}

fn parameter_error(error: serde_json::Error) -> PatchError {
    let kind = match error.io_error_kind() {
        Some(std::io::ErrorKind::FileTooLarge) => PatchErrorKind::Bounds,
        Some(std::io::ErrorKind::OutOfMemory) => PatchErrorKind::Memory,
        _ => PatchErrorKind::InvalidRequest,
    };
    PatchError::with_source(
        kind,
        "cannot encode transform arguments as bounded JSON",
        error,
    )
}

struct Sink<'a> {
    output: buffer::BoundedWriter,
    cancelled: &'a AtomicBool,
    failure: Option<PatchError>,
}

unsafe extern "C" fn write_output(context: *mut c_void, bytes: abi::Bytes) -> abi::Status {
    // SAFETY: the transform contract calls the writer synchronously on this
    // thread and does not retain it or its context.
    let sink = unsafe { &mut *context.cast::<Sink<'_>>() };
    if sink.failure.is_some() {
        return abi::INVALID_STATE;
    }
    if let Err(error) = check_cancelled(sink.cancelled) {
        sink.failure = Some(error);
        return abi::CANCELLED;
    }
    if let Err(error) = buffer::bounded(bytes.len) {
        sink.failure = Some(error);
        return abi::CAPACITY;
    }
    let Ok(bytes) = (unsafe { bytes.as_slice(buffer::MAX_NATIVE_BYTES) }) else {
        sink.failure = Some(PatchError::new(
            PatchErrorKind::TransformFailed,
            "core supplied invalid transform output",
        ));
        return abi::INVALID_ARGUMENT;
    };
    match sink.output.write_all(bytes) {
        Ok(()) => abi::OK,
        Err(error) => {
            let kind = if error.kind() == std::io::ErrorKind::OutOfMemory {
                PatchErrorKind::Memory
            } else {
                PatchErrorKind::Bounds
            };
            sink.failure = Some(PatchError::with_source(
                kind,
                "cannot buffer transform output",
                error,
            ));
            abi::CAPACITY
        }
    }
}

/// Invoke a trusted core's validated patch-transform extension. Output chunks
/// are assembled into one owned buffer and discarded on any failure.
///
/// # Safety
/// `extension` must be obtained from a live trusted core obeying the ABI's
/// synchronous borrowing contract. The caller must keep the core initialized
/// and loaded on its owner thread for the duration of this call.
/// `parameters` must encode a UTF-8 JSON object.
pub unsafe fn invoke_patch_transform(
    extension: abi::PatchTransformV1,
    operation: &str,
    input: &[u8],
    parameters: &[u8],
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, PatchError> {
    check_cancelled(cancelled)?;
    validate_operation(operation.as_bytes())?;
    buffer::bounded(input.len())?;
    if parameters.len() > abi::MAX_PATCH_PARAMETERS_BYTES {
        return Err(PatchError::new(
            PatchErrorKind::Bounds,
            "transform arguments exceed 1 MiB",
        ));
    }
    let transform = extension.transform.ok_or_else(|| {
        PatchError::new(
            PatchErrorKind::TransformFailed,
            "core has an invalid patch transform table",
        )
    })?;
    let mut sink = Sink {
        output: buffer::BoundedWriter::new(),
        cancelled,
        failure: None,
    };
    let mut diagnostic = abi::Error::default();
    let status = unsafe {
        transform(
            abi::Bytes::new(operation.as_bytes()),
            abi::Bytes::new(input),
            abi::Bytes::new(parameters),
            (&raw mut sink).cast(),
            Some(write_output),
            &mut diagnostic,
        )
    };
    check_cancelled(cancelled)?;
    if let Some(error) = sink.failure {
        return Err(error);
    }
    if status == abi::OK {
        return Ok(sink.output.finish());
    }
    let kind = match status {
        abi::UNSUPPORTED => PatchErrorKind::TransformUnsupported,
        abi::INVALID_ARGUMENT => PatchErrorKind::InvalidRequest,
        abi::NO_MATCH => PatchErrorKind::UnsupportedInput,
        abi::CAPACITY => PatchErrorKind::Bounds,
        abi::CANCELLED => PatchErrorKind::Cancelled,
        _ => PatchErrorKind::TransformFailed,
    };
    let code = diagnostic
        .code
        .get(..diagnostic.code_len as usize)
        .and_then(|code| std::str::from_utf8(code).ok())
        .filter(|code| {
            !code.is_empty()
                && code
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        })
        .unwrap_or("SHINKI_EMU_CORE_ERROR");
    Err(PatchError::new(
        kind,
        format!("core transform {operation} returned {code} (status {status})"),
    ))
}
