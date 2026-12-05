use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::Mutex;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;
use crate::index::{IndexedFile, METADATA_INDEX_SCHEMA_VERSION};

const ETAG_VALUE: &str = "\"metadata-1\"";
const DATA_FILES: [(&str, &[u8]); 3] = [
    (
        "compatibility.json",
        br#"{"schema":"shinki.emu.compatibility.v4","generated_at_unix_ms":1,"entries":[]}"#,
    ),
    (
        "presets.json",
        br#"{"schema":"shinki.emu.presets.v1","entries":[]}"#,
    ),
    (
        "cores.json",
        br#"{"schema":"shinki.emu.cores.v1","entries":[]}"#,
    ),
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct Request {
    path: String,
    if_none_match: Option<String>,
}

struct Fixture {
    base_url: String,
    certificate_pem: Vec<u8>,
    requests: Arc<Mutex<Vec<Request>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Fixture {
    fn client(&self) -> MetadataSyncClient {
        let certificate = reqwest::Certificate::from_pem(&self.certificate_pem).unwrap();
        MetadataSyncClient::with_builder(
            &self.base_url,
            reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .no_proxy()
                .tls_certs_only([certificate]),
        )
        .unwrap()
    }

    fn repository_client(&self, base_url: &str) -> CoreRepositorySyncClient {
        let certificate = reqwest::Certificate::from_pem(&self.certificate_pem).unwrap();
        CoreRepositorySyncClient::with_builder(
            base_url,
            reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .no_proxy()
                .tls_certs_only([certificate]),
        )
        .unwrap()
    }

    fn take_requests(&self) -> Vec<Request> {
        std::mem::take(&mut *self.requests.lock())
    }
}

fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn index_bytes() -> Vec<u8> {
    let index = MetadataIndex {
        schema: METADATA_INDEX_SCHEMA_VERSION.into(),
        generated_at_unix_ms: 1_700_000_000_000,
        source_commit: "0123456789abcdef0123456789abcdef01234567".into(),
        files: DATA_FILES
            .iter()
            .map(|(path, bytes)| IndexedFile {
                path: (*path).into(),
                sha256: sha256(bytes),
                size: bytes.len() as u64,
            })
            .collect(),
    };
    serde_json::to_vec(&index).unwrap()
}

async fn spawn_server(routes: BTreeMap<String, Vec<u8>>) -> Fixture {
    spawn_server_with_redirects(routes, BTreeMap::new()).await
}

async fn spawn_server_with_redirects(
    routes: BTreeMap<String, Vec<u8>>,
    redirects: BTreeMap<String, String>,
) -> Fixture {
    if tokio_rustls::rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider().install_default();
    }
    let certified = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let certificate_pem = certified.cert.pem().into_bytes();
    let key = tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer::from(
        certified.signing_key.serialize_der(),
    );
    let config = tokio_rustls::rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(vec![certified.cert.der().clone()], key.into())
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let routes = Arc::new(routes);
    let redirects = Arc::new(redirects);
    let log = requests.clone();
    let task = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            let routes = routes.clone();
            let redirects = redirects.clone();
            let log = log.clone();
            tokio::spawn(async move {
                let Ok(mut stream) = acceptor.accept(stream).await else {
                    return;
                };
                let mut head = Vec::new();
                while !head.windows(4).any(|window| window == b"\r\n\r\n") {
                    let mut chunk = [0_u8; 1024];
                    match stream.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(count) => head.extend_from_slice(&chunk[..count]),
                    }
                    assert!(head.len() <= 16 * 1024);
                }
                let head = String::from_utf8(head).unwrap();
                let mut lines = head.lines();
                let path = lines
                    .next()
                    .and_then(|line| line.split(' ').nth(1))
                    .unwrap()
                    .to_owned();
                let if_none_match = lines.find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("if-none-match")
                        .then(|| value.trim().to_owned())
                });
                log.lock().push(Request {
                    path: path.clone(),
                    if_none_match: if_none_match.clone(),
                });
                let (status, body, extra): (&str, &[u8], String) =
                    if let Some(location) = redirects.get(&path) {
                        ("302 Found", b"", format!("Location: {location}\r\n"))
                    } else if path.ends_with("/index.json")
                        && if_none_match.as_deref() == Some(ETAG_VALUE)
                    {
                        ("304 Not Modified", b"", String::new())
                    } else if let Some(body) = routes.get(&path) {
                        ("200 OK", body, String::new())
                    } else {
                        ("404 Not Found", b"", String::new())
                    };
                let header = format!(
                    "HTTP/1.1 {status}\r\nETag: {ETAG_VALUE}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n",
                    body.len()
                );
                if stream.write_all(header.as_bytes()).await.is_ok()
                    && stream.write_all(body).await.is_ok()
                {
                    let _ = stream.shutdown().await;
                }
            });
        }
    });
    Fixture {
        base_url: format!("https://localhost:{port}/v1/"),
        certificate_pem,
        requests,
        task,
    }
}

fn routes(tamper: Option<&str>) -> BTreeMap<String, Vec<u8>> {
    let mut routes = BTreeMap::from([("/v1/index.json".to_owned(), index_bytes())]);
    for (path, bytes) in DATA_FILES {
        let mut body = bytes.to_vec();
        if tamper == Some(path) {
            body[0] = b' ';
        }
        routes.insert(format!("/v1/{path}"), body);
    }
    routes
}

fn paths(requests: &[Request]) -> Vec<&str> {
    requests
        .iter()
        .map(|request| request.path.as_str())
        .collect()
}

#[tokio::test]
async fn first_sync_downloads_index_and_verified_files_then_etag_yields_unchanged() {
    let fixture = spawn_server(routes(None)).await;
    let client = fixture.client();

    let outcome = client.sync(None, &BTreeMap::new()).await.unwrap();
    let SyncOutcome::Updated { index, etag, files } = outcome else {
        panic!("expected Updated");
    };
    assert_eq!(index.files.len(), 3);
    assert_eq!(etag.as_deref(), Some(ETAG_VALUE));
    let expected: Vec<(String, Vec<u8>)> = DATA_FILES
        .iter()
        .map(|(path, bytes)| ((*path).to_owned(), bytes.to_vec()))
        .collect();
    assert_eq!(files, expected);
    assert_eq!(
        paths(&fixture.take_requests()),
        [
            "/v1/index.json",
            "/v1/compatibility.json",
            "/v1/presets.json",
            "/v1/cores.json"
        ]
    );

    let cached: BTreeMap<String, String> = index
        .files
        .iter()
        .map(|file| (file.path.clone(), file.sha256.clone()))
        .collect();
    let outcome = client.sync(etag.as_deref(), &cached).await.unwrap();
    assert_eq!(outcome, SyncOutcome::Unchanged);
    assert_eq!(
        fixture.take_requests(),
        [Request {
            path: "/v1/index.json".into(),
            if_none_match: Some(ETAG_VALUE.into()),
        }]
    );
}

#[tokio::test]
async fn changed_index_downloads_only_files_whose_hash_differs() {
    let fixture = spawn_server(routes(None)).await;
    let cached = BTreeMap::from([
        ("compatibility.json".to_owned(), sha256(DATA_FILES[0].1)),
        ("presets.json".to_owned(), "0".repeat(64)),
        ("cores.json".to_owned(), sha256(DATA_FILES[2].1)),
    ]);
    let outcome = fixture
        .client()
        .sync(Some("\"stale\""), &cached)
        .await
        .unwrap();
    let SyncOutcome::Updated { files, .. } = outcome else {
        panic!("expected Updated");
    };
    assert_eq!(
        files,
        [("presets.json".to_owned(), DATA_FILES[1].1.to_vec())]
    );
    assert_eq!(
        paths(&fixture.take_requests()),
        ["/v1/index.json", "/v1/presets.json"]
    );
}

#[tokio::test]
async fn tampered_file_is_rejected_with_hash_mismatch() {
    let fixture = spawn_server(routes(Some("presets.json"))).await;
    let error = fixture
        .client()
        .sync(None, &BTreeMap::new())
        .await
        .unwrap_err();
    assert!(matches!(&error, MetadataError::HashMismatch(path) if path == "presets.json"));
    assert!(
        error
            .to_string()
            .starts_with("SHINKI_EMU_METADATA_HASH_MISMATCH")
    );
}

#[tokio::test]
async fn oversized_file_is_rejected_with_hash_mismatch() {
    let mut routes = routes(None);
    routes
        .get_mut("/v1/cores.json")
        .unwrap()
        .extend_from_slice(b"     ");
    let fixture = spawn_server(routes).await;
    let error = fixture
        .client()
        .sync(None, &BTreeMap::new())
        .await
        .unwrap_err();
    assert!(matches!(&error, MetadataError::HashMismatch(path) if path == "cores.json"));
}

#[tokio::test]
async fn missing_index_is_a_network_error() {
    let fixture = spawn_server(BTreeMap::new()).await;
    let error = fixture
        .client()
        .sync(None, &BTreeMap::new())
        .await
        .unwrap_err();
    assert!(matches!(&error, MetadataError::Network(detail) if detail == "http-404"));
}

#[test]
fn base_url_must_be_https_directory_without_credentials() {
    let timeout = Duration::from_secs(3);
    for url in [
        "http://metadata.example.test/v1/",
        "https://metadata.example.test/v1",
        "https://user:pass@metadata.example.test/v1/",
        "https://metadata.example.test/v1/?x=1",
        "https://metadata.example.test/v1/#frag",
        "not a url",
    ] {
        assert!(
            matches!(
                MetadataSyncClient::new(url, timeout),
                Err(MetadataError::InvalidRequest("base_url"))
            ),
            "{url}"
        );
    }
}

const REPOSITORY: &[u8] = br#"{"schema":"shinki.emu.core_repository.v2","entries":[]}"#;

fn repository_routes(
    directory: &str,
    bytes: &[u8],
    increment_size: bool,
) -> BTreeMap<String, Vec<u8>> {
    let mut index = parse_metadata_index(&index_bytes()).unwrap();
    let cores = index
        .files
        .iter_mut()
        .find(|file| file.path == CORE_REPOSITORY_FILE)
        .unwrap();
    cores.size = bytes.len() as u64 + u64::from(increment_size);
    cores.sha256 = sha256(bytes);
    BTreeMap::from([
        (
            format!("{directory}/index.json"),
            serde_json::to_vec(&index).unwrap(),
        ),
        (format!("{directory}/cores.json"), bytes.to_vec()),
    ])
}

#[tokio::test]
async fn third_party_sync_reads_only_indexed_cores_and_isolates_cache_by_source() {
    let mut routes = repository_routes("/v1", REPOSITORY, false);
    routes.extend(repository_routes("/another", REPOSITORY, false));
    let fixture = spawn_server(routes).await;
    let primary = fixture.repository_client(fixture.base_url.trim_end_matches('/'));
    let CoreRepositorySyncOutcome::Updated { etag, snapshot } =
        primary.sync(None, None).await.unwrap()
    else {
        panic!("first sync did not produce a snapshot");
    };
    assert_eq!(snapshot.source, fixture.base_url);
    assert_eq!(
        paths(&fixture.take_requests()),
        ["/v1/index.json", "/v1/cores.json"]
    );
    assert_eq!(
        primary
            .sync(etag.as_deref(), Some(&snapshot))
            .await
            .unwrap(),
        CoreRepositorySyncOutcome::Unchanged,
    );
    assert_eq!(
        fixture.take_requests(),
        [Request {
            path: "/v1/index.json".into(),
            if_none_match: etag.clone(),
        }]
    );
    assert_eq!(
        primary.sync(None, Some(&snapshot)).await.unwrap(),
        CoreRepositorySyncOutcome::Updated {
            etag: etag.clone(),
            snapshot: snapshot.clone()
        },
    );
    assert_eq!(paths(&fixture.take_requests()), ["/v1/index.json"]);
    // A matching ETag alone cannot supply a catalog after the cache was removed.
    assert!(matches!(
        primary.sync(etag.as_deref(), None).await.unwrap(),
        CoreRepositorySyncOutcome::Updated { .. }
    ));
    assert_eq!(
        fixture.take_requests(),
        [
            Request {
                path: "/v1/index.json".into(),
                if_none_match: None
            },
            Request {
                path: "/v1/cores.json".into(),
                if_none_match: None
            },
        ]
    );

    let secondary = fixture.repository_client(&fixture.base_url.replace("/v1/", "/another/"));
    assert!(
        matches!(secondary.sync(etag.as_deref(), Some(&snapshot)).await.unwrap(),
        CoreRepositorySyncOutcome::Updated { snapshot, .. } if snapshot.source == secondary.base_url())
    );
    assert_eq!(
        fixture.take_requests(),
        [
            Request {
                path: "/another/index.json".into(),
                if_none_match: None
            },
            Request {
                path: "/another/cores.json".into(),
                if_none_match: None
            },
        ]
    );
}

#[tokio::test]
async fn third_party_sync_never_fetches_unindexed_cores() {
    let mut routes = repository_routes("/v1", REPOSITORY, false);
    let mut index = parse_metadata_index(routes.get("/v1/index.json").unwrap()).unwrap();
    index
        .files
        .retain(|entry| entry.path != CORE_REPOSITORY_FILE);
    routes.insert("/v1/index.json".into(), serde_json::to_vec(&index).unwrap());
    let fixture = spawn_server(routes).await;
    let client = fixture.repository_client(&fixture.base_url);
    assert!(matches!(
        client.sync(None, None).await,
        Err(MetadataError::SchemaMismatch("index.cores.json"))
    ));
    assert_eq!(paths(&fixture.take_requests()), ["/v1/index.json"]);
}

#[tokio::test]
async fn third_party_sync_rejects_tampering_and_cached_index_size_mismatch() {
    let mut routes = repository_routes("/v1", REPOSITORY, false);
    routes.get_mut("/v1/cores.json").unwrap()[0] = b' ';
    let fixture = spawn_server(routes).await;
    let client = fixture.repository_client(&fixture.base_url);
    assert!(matches!(client.sync(None, None).await,
        Err(MetadataError::HashMismatch(path)) if path == CORE_REPOSITORY_FILE));

    let fixture = spawn_server(repository_routes("/v1", REPOSITORY, true)).await;
    let client = fixture.repository_client(&fixture.base_url);
    let cached = CoreRepositorySnapshot {
        source: fixture.base_url.clone(),
        sha256: sha256(REPOSITORY),
        size: REPOSITORY.len() as u64,
        repository: parse_core_repository(REPOSITORY).unwrap(),
    };
    assert!(matches!(client.sync(None, Some(&cached)).await,
        Err(MetadataError::HashMismatch(path)) if path == CORE_REPOSITORY_FILE));
    assert_eq!(
        paths(&fixture.take_requests()),
        ["/v1/index.json", "/v1/cores.json"]
    );
}

#[tokio::test]
async fn third_party_sync_rejects_cross_origin_assets_even_with_official_attribution() {
    let repository = serde_json::to_vec(&serde_json::json!({
        "schema": crate::CORE_REPOSITORY_SCHEMA,
        "entries": [{
            "plugin_id": "demo.fvp", "version": "0.2.0", "abi": "shinki.emu.native.c.v3",
            "platform": "windows-x86_64", "size": 1, "sha256": "a".repeat(64),
            "url": "https://github.com/Project-Shinkirou/Demo/releases/download/demo-v0.2.0/core.zip",
            "release_tag": "demo-v0.2.0", "license": "MIT", "repo": "https://github.com/Project-Shinkirou/Demo",
            "runtime": {
                "display_name": "Demo", "target": "x86_64-pc-windows-msvc", "android_context": "optional",
                "implementations": [{"plugin_id": "demo.fvp", "family_id": "fvp"}],
            },
        }],
    })).unwrap();
    assert!(parse_core_repository(&repository).is_ok());
    let fixture = spawn_server(repository_routes("/v1", &repository, false)).await;
    assert!(matches!(
        fixture
            .repository_client(&fixture.base_url)
            .sync(None, None)
            .await,
        Err(MetadataError::SchemaMismatch("runtime_release.url"))
    ));
}

#[tokio::test]
async fn third_party_sync_checks_each_redirect_and_stops_after_five() {
    let other = spawn_server(repository_routes("/v1", REPOSITORY, false)).await;
    let mut redirects = BTreeMap::from([
        ("/v1/index.json".into(), "/hop1".into()),
        ("/cross/index.json".into(), "/cross/hop1".into()),
        (
            "/cross/hop1".into(),
            format!("{}index.json", other.base_url),
        ),
        ("/excess/index.json".into(), "/excess/hop1".into()),
        (
            "/catalog-cross/cores.json".into(),
            format!("{}cores.json", other.base_url),
        ),
    ]);
    for hop in 1..5 {
        redirects.insert(format!("/hop{hop}"), format!("/hop{}", hop + 1));
    }
    for hop in 1..=5 {
        redirects.insert(
            format!("/excess/hop{hop}"),
            format!("/excess/hop{}", hop + 1),
        );
    }
    let mut routes = repository_routes("/v1", REPOSITORY, false);
    let index = routes.remove("/v1/index.json").unwrap();
    routes.insert("/hop5".into(), index);
    routes.extend(repository_routes("/catalog-cross", REPOSITORY, false));
    let fixture = spawn_server_with_redirects(routes, redirects).await;
    let client = fixture.repository_client(&fixture.base_url);
    assert!(client.sync(None, None).await.is_ok());
    assert_eq!(
        paths(&fixture.take_requests()),
        [
            "/v1/index.json",
            "/hop1",
            "/hop2",
            "/hop3",
            "/hop4",
            "/hop5",
            "/v1/cores.json"
        ]
    );

    let cross = fixture.repository_client(&fixture.base_url.replace("/v1/", "/cross/"));
    assert!(matches!(
        cross.sync(None, None).await,
        Err(MetadataError::Network(_))
    ));
    assert_eq!(
        paths(&fixture.take_requests()),
        ["/cross/index.json", "/cross/hop1"]
    );
    assert!(other.take_requests().is_empty());

    let cross_catalog =
        fixture.repository_client(&fixture.base_url.replace("/v1/", "/catalog-cross/"));
    assert!(matches!(
        cross_catalog.sync(None, None).await,
        Err(MetadataError::Network(_))
    ));
    assert_eq!(
        paths(&fixture.take_requests()),
        ["/catalog-cross/index.json", "/catalog-cross/cores.json"]
    );
    assert!(other.take_requests().is_empty());

    let excess = fixture.repository_client(&fixture.base_url.replace("/v1/", "/excess/"));
    assert!(matches!(
        excess.sync(None, None).await,
        Err(MetadataError::Network(_))
    ));
    assert_eq!(
        paths(&fixture.take_requests()),
        [
            "/excess/index.json",
            "/excess/hop1",
            "/excess/hop2",
            "/excess/hop3",
            "/excess/hop4",
            "/excess/hop5"
        ]
    );
}
