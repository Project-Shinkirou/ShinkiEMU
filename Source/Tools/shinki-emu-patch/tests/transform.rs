use shinki_emu_abi as abi;
use shinki_emu_patch::{
    PatchErrorKind, PatchMode, PatchRequest, apply, apply_with_transform, has_backup,
    invoke_patch_transform,
};
use std::{
    borrow::Cow,
    ffi::c_void,
    fs,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

unsafe extern "C" fn convert(
    operation: abi::Bytes,
    input: abi::Bytes,
    params: abi::Bytes,
    sink: *mut c_void,
    write: Option<abi::PatchWrite>,
    _: *mut abi::Error,
) -> abi::Status {
    let (Ok(operation), Ok(input), Ok(params), Some(write)) = (
        unsafe { operation.text(64) },
        unsafe { input.as_slice(4) },
        unsafe { params.as_slice(64) },
        write,
    ) else {
        return abi::INVALID_ARGUMENT;
    };
    match operation {
        "reverse-v1" if params == b"{\"append\":\"*\"}" => {
            for &byte in input.iter().rev().chain(&[42]) {
                let status = unsafe { write(sink, abi::Bytes::new(&[byte])) };
                if status != abi::OK {
                    return status;
                }
            }
            abi::OK
        }
        "oversized-v1" => {
            let _ = unsafe {
                write(
                    sink,
                    abi::Bytes {
                        data: std::ptr::null(),
                        len: 64 * 1024 * 1024 + 1,
                    },
                )
            };
            // Even a provider that ignores the sink error cannot publish its output.
            abi::OK
        }
        _ => {
            let _ = unsafe { write(sink, abi::Bytes::new(b"partial")) };
            abi::UNSUPPORTED
        }
    }
}

const API: abi::PatchTransformV1 = abi::PatchTransformV1 {
    header: abi::PatchTransformV1::HEADER,
    transform: Some(convert),
};

fn transform(
    operation: &str,
    input: &[u8],
    params: Cow<'static, [u8]>,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, shinki_emu_patch::PatchError> {
    // SAFETY: the local synthetic table obeys the synchronous borrowing ABI.
    unsafe { invoke_patch_transform(API, operation, input, &params, cancelled) }
}

fn request(root: &Path, mode: PatchMode, transform: &str) -> PatchRequest {
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("data.bin"), [1, 0, 255, 2]).unwrap();
    let script = root.join("recipe.luau");
    fs::write(
        &script,
        format!(
            r#"
        return {{id="synthetic",version=1,title="Synthetic transform",apply=function(ctx)
            local source = ctx.open("source", "data.bin")
            local input = source:read(0, source:size())
            local output = ctx.create("data.bin")
            output:write(0, buffer.fromstring("staged"))
            local result = {transform}
            output:write(0, result)
            output:truncate(buffer.len(result))
            output:close()
            return {{plugin_id="synthetic",configuration={{}}}}
        end}}
    "#
        ),
    )
    .unwrap();
    PatchRequest {
        script,
        patch: source.clone(),
        source,
        mode,
    }
}

#[test]
fn native_chunks_form_a_luau_buffer_and_generic_recipes_still_run() {
    for (expression, native, expected) in [
        (
            "ctx.transform('reverse-v1', input, {append='*'})",
            true,
            [2, 255, 0, 1, 42].as_slice(),
        ),
        ("input", false, [1, 0, 255, 2].as_slice()),
    ] {
        let root = tempfile::tempdir().unwrap();
        let output = root.path().join("output");
        let request = request(
            root.path(),
            PatchMode::NewDirectory {
                output: output.clone(),
            },
            expression,
        );
        let cancelled = Arc::new(AtomicBool::new(false));
        if native {
            let mut transform = transform;
            apply_with_transform(request, &[], None, cancelled, |_| {}, Some(&mut transform))
                .unwrap();
        } else {
            apply(request, cancelled, |_| {}).unwrap();
        }
        assert_eq!(fs::read(output.join("data.bin")).unwrap(), expected);
        assert_eq!(
            fs::read(root.path().join("source/data.bin")).unwrap(),
            [1, 0, 255, 2]
        );
    }
}

#[test]
fn failed_or_retired_transforms_leave_in_place_source_unchanged() {
    for (expression, handler, kind) in [
        (
            "ctx.transform('reverse-v1', input, {append='*'})",
            false,
            PatchErrorKind::TransformCoreMissing,
        ),
        (
            "ctx.transform('unsupported', input)",
            true,
            PatchErrorKind::TransformUnsupported,
        ),
        (
            "ctx.transform('oversized-v1', input)",
            true,
            PatchErrorKind::Bounds,
        ),
        (
            "ctx.transform('reverse-v1', input, {value=string.rep('x', 1048577)})",
            true,
            PatchErrorKind::Bounds,
        ),
        (
            "ctx.transform('reverse-v1', input, {1})",
            true,
            PatchErrorKind::InvalidRequest,
        ),
        (
            "ctx.transform('op' .. string.char(0), input)",
            true,
            PatchErrorKind::InvalidRequest,
        ),
        (
            "ctx.musica_embed('key.toml', {}, {}, 'scripts')",
            false,
            PatchErrorKind::Script,
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let request = request(root.path(), PatchMode::InPlace, expression);
        let mut transform = transform;
        let error = apply_with_transform(
            request,
            &[],
            None,
            Arc::new(AtomicBool::new(false)),
            |_| {},
            handler.then_some(&mut transform as &mut shinki_emu_patch::PatchTransform<'_>),
        )
        .err()
        .unwrap();
        assert_eq!(error.kind(), kind);
        assert!(error.rolled_back());
        assert_eq!(
            fs::read(root.path().join("source/data.bin")).unwrap(),
            [1, 0, 255, 2]
        );
        assert!(!has_backup(&root.path().join("source")).unwrap());
        assert!(
            !root
                .path()
                .join("source/.shinki/patch-result.json")
                .exists()
        );
    }
}
