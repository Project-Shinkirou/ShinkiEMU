use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::Path,
    sync::{Arc, OnceLock},
};

use file_rotate::{ContentLimit, FileRotate, compression::Compression, suffix::AppendCount};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tracing::{
    Event, Level, Metadata, Subscriber,
    callsite::{Callsite, Identifier},
    field::{Field, FieldSet, Visit},
    metadata::Kind,
};
use tracing_subscriber::{
    EnvFilter, Layer, Registry, reload,
    layer::{Context, SubscriberExt},
};

pub const FILE_NAME: &str = "shinkiemu.jsonl";
pub const SCHEMA: &str = "shinki.emu.log_event.v1";
pub const ARCHIVES: usize = 8;

#[derive(Clone)]
struct Log(Arc<Mutex<FileRotate<AppendCount>>>);

#[derive(Serialize)]
struct Record<'a> {
    schema: &'static str,
    timestamp: String,
    level: &'static str,
    target: &'a str,
    event: &'a str,
    fields: BTreeMap<String, Value>,
}

static FILTER: OnceLock<reload::Handle<EnvFilter, Registry>> = OnceLock::new();

pub(crate) fn level_is_configurable() -> bool {
    FILTER.get().is_some() && std::env::var_os("RUST_LOG").is_none()
}

pub(crate) fn valid_level(level: &str) -> bool {
    matches!(level, "error" | "warn" | "info" | "debug" | "trace")
}

pub(crate) fn set_level(level: &str) -> Result<(), String> {
    if !valid_level(level) || !level_is_configurable() {
        return Err("SHINKI_EMU_LOG_LEVEL_UNAVAILABLE".into());
    }
    FILTER
        .get()
        .ok_or("SHINKI_EMU_LOG_LEVEL_UNAVAILABLE")?
        .reload(EnvFilter::new(level))
        .map_err(|error| error.to_string())
}

pub fn install(directory: &Path, filter: &str) -> Result<(), Box<dyn std::error::Error>> {
    let (filter, handle) = reload::Layer::new(EnvFilter::try_new(filter)?);
    fs::create_dir_all(directory)?;
    let log = Log(Arc::new(Mutex::new(FileRotate::new(
        directory.join(FILE_NAME),
        AppendCount::new(ARCHIVES),
        ContentLimit::BytesSurpassed(16 * 1024 * 1024),
        Compression::None,
        None,
    ))));
    let console = cfg!(not(any(target_os = "android", target_env = "ohos"))).then(|| {
        use std::io::IsTerminal;
        tracing_subscriber::fmt::layer()
            .compact()
            .with_ansi(io::stdout().is_terminal())
            .with_writer(io::stdout)
    });
    let dispatch = tracing::Dispatch::new(
        tracing_subscriber::registry()
            .with(filter)
            .with(console)
            .with(log.clone()),
    );
    tracing::dispatcher::set_global_default(dispatch.clone())?;
    let _ = FILTER.set(handle);
    shinki_emu_manager_core::set_diagnostic_enabled(move |level, target| {
        dispatch.enabled(&native_metadata(level, target))
    });
    let native_log = log.clone();
    shinki_emu_manager_core::set_diagnostic_emit(move |record| {
        native_log.write_record(
            record.level,
            &record.target,
            &record.event,
            record.fields,
            cfg!(not(any(target_os = "android", target_env = "ohos"))),
        );
    });
    shinki_emu_manager_core::set_diagnostic_flush(move || {
        let _ = log.0.lock().flush();
        let _ = io::stdout().flush();
    });
    Ok(())
}

impl Log {
    fn write(&self, level: Level, target: &str, event: &str, fields: BTreeMap<String, Value>) {
        self.write_record(level, target, event, fields, false);
    }

    fn write_record(
        &self,
        level: Level,
        target: &str,
        event: &str,
        mut fields: BTreeMap<String, Value>,
        mirror_stdout: bool,
    ) {
        for (name, value) in &mut fields {
            if private_field(name) {
                *value = Value::String("[redacted]".into());
            } else if let Some(text) = value.as_str()
                && let Some(redacted) = redact_locations(text)
            {
                *value = Value::String(redacted);
            }
        }
        let timestamp = OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .unwrap_or_default();
        let sanitized_event = redact_locations(event);
        let sanitized_event = sanitized_event.as_deref().unwrap_or(event);
        let record = Record {
            schema: SCHEMA,
            timestamp: timestamp.clone(),
            level: level.as_str(),
            target,
            event: sanitized_event,
            fields,
        };
        if let Ok(mut line) = serde_json::to_vec(&record) {
            line.push(b'\n');
            let _ = self.0.lock().write_all(&line);
        }
        if mirror_stdout {
            let mut out = io::stdout().lock();
            let _ = write!(out, "{timestamp} {:>5} {target}: {sanitized_event}", level.as_str());
            for (name, value) in &record.fields {
                let _ = write!(out, " {name}={value}");
            }
            let _ = writeln!(out);
        }
    }
}

impl<S: Subscriber> Layer<S> for Log {
    fn on_event(&self, event: &Event<'_>, _context: Context<'_, S>) {
        let metadata = event.metadata();
        let mut fields = Fields::default();
        event.record(&mut fields);
        let name = fields
            .0
            .remove("event")
            .or_else(|| fields.0.remove("message"));
        self.write(
            *metadata.level(),
            metadata.target(),
            name.as_ref()
                .and_then(Value::as_str)
                .unwrap_or(metadata.name()),
            fields.0,
        );
    }
}

#[derive(Default)]
struct Fields(BTreeMap<String, Value>);

impl Visit for Fields {
    fn record_bool(&mut self, field: &Field, value: bool) {
        self.0.insert(field.name().into(), value.into());
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.0.insert(field.name().into(), value.into());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.0.insert(field.name().into(), value.into());
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.0.insert(field.name().into(), value.into());
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name().into(), value.into());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.record_str(field, &format!("{value:?}"));
    }

    fn record_error(&mut self, field: &Field, _: &(dyn std::error::Error + 'static)) {
        self.record_str(field, "[redacted]");
    }
}

fn private_field(name: &str) -> bool {
    name.split(|character: char| !character.is_ascii_alphanumeric())
        .any(|part| {
            matches!(
                part.to_ascii_lowercase().as_str(),
                "payload"
                    | "secret"
                    | "password"
                    | "token"
                    | "handle"
                    | "bytecode"
                    | "content"
                    | "commercial"
                    | "path"
                    | "root"
            )
        })
}

/// 只把绝对位置本身替换为 `[path]`。消息里的逻辑资源路径与错误原因保留，
/// 这样脚本路径之外的可操作信息不会随整条字段一起消失。
fn redact_locations(text: &str) -> Option<String> {
    let mut redacted = String::with_capacity(text.len());
    let mut rest = text;
    let mut changed = false;
    while let Some((start, end)) = location_span(rest) {
        redacted.push_str(&rest[..start]);
        redacted.push_str("[path]");
        changed = true;
        rest = &rest[end..];
    }
    if !changed {
        return None;
    }
    redacted.push_str(rest);
    Some(redacted)
}

fn location_span(text: &str) -> Option<(usize, usize)> {
    let start = location_start(text)?;
    Some((start, location_end(text, start)))
}

fn location_start(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        let byte = *byte;
        if byte == b':'
            && bytes.get(index + 1) == Some(&b'/')
            && bytes.get(index + 2) == Some(&b'/')
        {
            let mut start = index;
            while start > 0 {
                let previous = bytes[start - 1];
                if previous.is_ascii_alphanumeric() || matches!(previous, b'+' | b'-' | b'.') {
                    start -= 1;
                } else {
                    break;
                }
            }
            if start < index && bytes[start].is_ascii_alphabetic() {
                return Some(start);
            }
        }
        if !is_boundary(bytes, index) {
            continue;
        }
        if byte.is_ascii_alphabetic()
            && bytes.get(index + 1) == Some(&b':')
            && matches!(bytes.get(index + 2), Some(&b'\\') | Some(&b'/'))
        {
            return Some(index);
        }
        if byte == b'\\' && bytes.get(index + 1) == Some(&b'\\') {
            return Some(index);
        }
        if matches!(byte, b'/' | b'\\') && is_rooted_path(text, index) {
            return Some(index);
        }
    }
    None
}

/// 绝对位置在出现前不能紧接名称字符，否则 `http://` 的 scheme 或相对路径
/// 的中间段会被当成绝对路径起点。
fn is_boundary(bytes: &[u8], index: usize) -> bool {
    match index.checked_sub(1).map(|previous| bytes[previous]) {
        None => true,
        Some(previous) => !(previous.is_ascii_alphanumeric() || matches!(previous, b'/' | b'\\')),
    }
}

/// 单分隔符起始的路径要再出现一个分隔符才算绝对位置。这样 `e:tag{/chgmsg}`
/// 这类标签名不会被误判成文件路径。
fn is_rooted_path(text: &str, index: usize) -> bool {
    let token = &text[index..token_end(text, index)];
    token.len() > 1 && token[1..].contains(['/', '\\'])
}

fn location_end(text: &str, start: usize) -> usize {
    let mut end = token_end(text, start);
    loop {
        let mut next = end;
        let mut spaces = 0;
        for character in text[next..].chars() {
            if character != ' ' {
                break;
            }
            spaces += 1;
            next += character.len_utf8();
        }
        let candidate = token_end(text, next);
        let token = &text[next..candidate];
        // 目录名可以含空格；只有后续词还像路径时才继续吞并。
        if spaces == 0 || token.is_empty() || !token.contains(['/', '\\']) {
            return end;
        }
        end = candidate;
    }
}

fn token_end(text: &str, index: usize) -> usize {
    text[index..]
        .find(is_token_break)
        .map_or(text.len(), |offset| index + offset)
}

fn is_token_break(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | '|' | '<' | '>' | '='
        )
}

struct NativeCallsite;
static NATIVE: NativeCallsite = NativeCallsite;

impl Callsite for NativeCallsite {
    fn set_interest(&self, _: tracing::subscriber::Interest) {}

    fn metadata(&self) -> &Metadata<'_> {
        static METADATA: Metadata<'static> = native_metadata(Level::INFO, "shinki_emu::core");
        &METADATA
    }
}

const fn native_metadata(level: Level, target: &str) -> Metadata<'_> {
    Metadata::new(
        "native core diagnostic",
        target,
        level,
        None,
        None,
        None,
        FieldSet::new(&[], Identifier(&NATIVE)),
        Kind::EVENT,
    )
}

#[cfg(test)]
mod level_tests {
    use super::*;

    #[test]
    fn reloading_changes_the_filter_used_by_native_diagnostics() {
        let (filter, handle) = reload::Layer::new(EnvFilter::new("info"));
        let dispatch = tracing::Dispatch::new(Registry::default().with(filter));
        let debug = native_metadata(Level::DEBUG, "shinki_emu::core");
        let info = native_metadata(Level::INFO, "shinki_emu::core");

        assert!(!dispatch.enabled(&debug));
        assert!(dispatch.enabled(&info));
        handle.reload(EnvFilter::new("debug")).unwrap();
        assert!(dispatch.enabled(&debug));
        handle.reload(EnvFilter::new("warn")).unwrap();
        assert!(!dispatch.enabled(&info));
    }

    #[test]
    fn redaction_keeps_the_actionable_message_text() {
        let message = "include 读取 C:\\Games\\Title\\system\\dmm.lua 失败: IO 错误: not found: system/dmm.lua";
        assert_eq!(
            redact_locations(message).unwrap(),
            "include 读取 [path] 失败: IO 错误: not found: system/dmm.lua"
        );
        assert_eq!(redact_locations("not found: sound/sysse/none.ogg"), None);
        assert_eq!(redact_locations("state transition failed"), None);
    }

    #[test]
    fn redaction_covers_absolute_paths_with_spaces_and_urls() {
        assert_eq!(
            redact_locations("open C:\\Program Files\\Title\\system\\a.lua failed").unwrap(),
            "open [path] failed"
        );
        assert_eq!(
            redact_locations("GET https://example.invalid/pack").unwrap(),
            "GET [path]"
        );
        assert_eq!(
            redact_locations("read /opt/title/system/a.lua failed").unwrap(),
            "read [path] failed"
        );
        assert_eq!(redact_locations("e:tag{/chgmsg}"), None);
    }
}
