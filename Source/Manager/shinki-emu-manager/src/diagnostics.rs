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
            if private_field(name) || value.as_str().is_some_and(private_location) {
                *value = Value::String("[redacted]".into());
            }
        }
        let timestamp = OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .unwrap_or_default();
        let sanitized_event = if private_location(event) {
            "[redacted]"
        } else {
            event
        };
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

fn private_location(text: &str) -> bool {
    text.starts_with(['/', '\\'])
        || text.contains("://")
        || text.as_bytes().windows(3).any(|bytes| {
            bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/')
        })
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
}
