use super::{Body, CANCELLED, MAX_CORE_REDIRECTS, core_redirect_allowed, initial_release_url};
use crate::platform::android::call_activity;
use bytes::Bytes;
use jni::{
    Env, jni_sig, jni_str,
    objects::{JObject, JString, JValue},
    refs::LoaderContext,
};
use reqwest::Url;
use shinki_emu_metadata::CoreCatalogEntry;
use tokio::sync::{mpsc, oneshot};

const NETWORK: &str = "SHINKI_EMU_CORE_DOWNLOAD_NETWORK";
const REDIRECT: &str = "SHINKI_EMU_CORE_DOWNLOAD_REDIRECT";

pub(super) async fn open(entry: CoreCatalogEntry) -> Result<(Option<u64>, Body), String> {
    let origin = initial_release_url(&entry)?;
    let (headers, opened) = oneshot::channel();
    let (chunks, reader) = mpsc::channel(2);
    tokio::task::spawn_blocking(move || {
        let mut headers = Some(headers);
        if let Err(error) = read_response(origin, &mut headers, &chunks) {
            if let Some(headers) = headers {
                let _ = headers.send(Err(error));
            } else {
                let _ = chunks.blocking_send(Err(error));
            }
        }
    });
    let length = opened.await.map_err(|_| NETWORK.to_owned())??;
    let stream = futures_util::stream::unfold(reader, |mut reader| async {
        reader.recv().await.map(|chunk| (chunk, reader))
    });
    Ok((length, Box::pin(stream)))
}

type Headers = Option<oneshot::Sender<Result<Option<u64>, String>>>;
type Chunks = mpsc::Sender<Result<Bytes, String>>;

fn read_response(origin: Url, headers: &mut Headers, chunks: &Chunks) -> Result<(), String> {
    call_activity("coreDownload", |env, activity| {
        let result = (|| {
            let class = LoaderContext::FromObject(activity).find_class(
                env,
                jni_str!("org/shinkirou/shinkiemu/ShinkiCoreConnection"),
                false,
            )?;
            let mut url = origin.clone();
            for hop in 0..=MAX_CORE_REDIRECTS {
                if chunks.is_closed() {
                    return Ok(Err(CANCELLED.into()));
                }
                let java_url = env.new_string(url.as_str())?;
                let connection = env.new_object(
                    &class,
                    jni_sig!("(Ljava/lang/String;)V"),
                    &[JValue::Object(&java_url)],
                )?;
                let result = response(env, &connection, &url, headers, chunks);
                // Java exceptions can contain the signed redirect URL.
                if result.is_err() {
                    env.exception_clear();
                }
                let closed = env.call_method(&connection, jni_str!("close"), jni_sig!("()V"), &[]);
                let next = result?;
                if next.is_ok() {
                    closed?;
                }
                match next {
                    Ok(Some(next))
                        if hop < MAX_CORE_REDIRECTS && core_redirect_allowed(&origin, &next) =>
                    {
                        url = next;
                    }
                    Ok(Some(_)) => return Ok(Err(REDIRECT.into())),
                    Ok(None) => return Ok(Ok(())),
                    Err(error) => return Ok(Err(error)),
                }
            }
            Ok(Err(REDIRECT.into()))
        })();
        if env.exception_check() {
            env.exception_clear();
        }
        result
    })
    .map_err(|_| NETWORK.to_owned())?
}

fn response(
    env: &mut Env<'_>,
    connection: &JObject<'_>,
    url: &Url,
    headers: &mut Headers,
    chunks: &Chunks,
) -> jni::errors::Result<Result<Option<Url>, String>> {
    let status = env
        .call_method(connection, jni_str!("status"), jni_sig!("()I"), &[])?
        .i()?;
    if matches!(status, 301 | 302 | 303 | 307 | 308) {
        let location = env
            .call_method(
                connection,
                jni_str!("location"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        if location.as_raw().is_null() {
            return Ok(Err(REDIRECT.into()));
        }
        let location = env.cast_local::<JString>(location)?.try_to_string(env)?;
        return Ok(url.join(&location).map(Some).map_err(|_| REDIRECT.into()));
    }
    if !(200..300).contains(&status) {
        return Ok(Err(format!("{NETWORK}: http-{status}")));
    }
    let length = env
        .call_method(connection, jni_str!("length"), jni_sig!("()J"), &[])?
        .j()?;
    let Some(headers) = headers.take() else {
        return Ok(Err(NETWORK.into()));
    };
    if headers.send(Ok(u64::try_from(length).ok())).is_err() {
        return Ok(Err(CANCELLED.into()));
    }
    let buffer = env.new_byte_array(64 * 1024)?;
    // A dropped receiver ends the worker after the current read or timeout.
    while !chunks.is_closed() {
        let length = env
            .call_method(
                connection,
                jni_str!("read"),
                jni_sig!("([B)I"),
                &[JValue::Object(&buffer)],
            )?
            .i()?;
        if length < 0 {
            return Ok(Ok(None));
        }
        let mut bytes = vec![0i8; length as usize];
        buffer.get_region(env, 0, &mut bytes)?;
        let bytes = Bytes::from(bytes.into_iter().map(i8::cast_unsigned).collect::<Vec<_>>());
        if chunks.blocking_send(Ok(bytes)).is_err() {
            break;
        }
    }
    Ok(Err(CANCELLED.into()))
}
