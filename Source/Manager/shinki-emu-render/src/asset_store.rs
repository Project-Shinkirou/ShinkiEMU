//! Private, disposable cache of final straight RGBA8 texels. A cache miss
//! (including corrupt data, quota or I/O failure) must not change rendering.
use super::{AssetFilter, DecodedAssetScale};
use shinki_emu_filter::PreparedFilter;
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

type Key = blake3::Hash;
// Bump for changes to bundled models, color/alpha handling or shader semantics.
const REVISION: &[u8] = b"shinki-rgba8-srgb-asset-v1";
const MAGIC: &[u8; 8] = b"SHKRGBA1";
const HEADER: usize = 8 + 32 + 32;
const MOBILE: bool = cfg!(any(
    target_os = "android",
    target_os = "ios",
    target_env = "ohos"
));
const MEMORY: usize = if MOBILE { 16 << 20 } else { 64 << 20 };
const DISK: u64 = if MOBILE { 256 << 20 } else { 1024 << 20 };
const MAX_ENTRY: usize = if MOBILE { 16 << 20 } else { 64 << 20 };

pub(super) struct Store {
    root: PathBuf,
    prefix: blake3::Hasher,
    recent: VecDeque<(Key, Vec<u8>)>,
    bytes: usize,
}

impl Store {
    pub fn open(
        filter: &AssetFilter,
        chain: &PreparedFilter,
        device: &wgpu::Device,
    ) -> Option<Self> {
        let root = (filter.options.asset_cache_directory)()?;
        let mut prefix = blake3::Hasher::new();
        prefix.update(REVISION);
        prefix.update(&chain.model_digest());
        let gpu = device.adapter_info();
        prefix.update(
            format!(
                "{:?}:{}:{}:{}",
                gpu.backend, gpu.vendor, gpu.device, gpu.driver_info
            )
            .as_bytes(),
        );
        prefix.update(&serde_json::to_vec(&filter.settings).ok()?);
        Some(Self {
            root,
            prefix,
            recent: VecDeque::new(),
            bytes: 0,
        })
    }

    pub fn key(&self, asset: &DecodedAssetScale, size: (u32, u32)) -> Option<Key> {
        let len = u64::from(size.0) * u64::from(size.1) * 4;
        if len > MAX_ENTRY as u64 {
            return None;
        }
        let mut h = self.prefix.clone();
        for n in [
            asset.source.width,
            asset.source.height,
            size.0,
            size.1,
            asset.flags,
        ] {
            h.update(&n.to_le_bytes());
        }
        h.update(asset.pixels.as_slice());
        Some(h.finalize())
    }

    fn path(&self, key: Key) -> PathBuf {
        self.root.join(format!("{}.sru", key.to_hex()))
    }

    fn remember(&mut self, key: Key, data: Vec<u8>) {
        while self.bytes + data.len() > MEMORY {
            let Some((_, old)) = self.recent.pop_front() else {
                return;
            };
            self.bytes -= old.len();
        }
        self.bytes += data.len();
        self.recent.push_back((key, data));
    }

    pub fn load(&mut self, key: Key, len: usize) -> Option<(&[u8], &'static str)> {
        if len > MAX_ENTRY {
            return None;
        }
        let tier = if let Some(i) = self.recent.iter().position(|(k, _)| *k == key) {
            let pair = self.recent.remove(i)?;
            self.recent.push_back(pair);
            "memory"
        } else {
            let path = self.path(key);
            let mut file = File::open(&path).ok()?;
            let total = usize::try_from(file.metadata().ok()?.len()).ok()?;
            if !(HEADER + 1..=HEADER + lz4_flex::block::get_maximum_output_size(len))
                .contains(&total)
            {
                return None;
            }
            let mut header = [0; HEADER];
            file.read_exact(&mut header).ok()?;
            if &header[..8] != MAGIC || &header[8..40] != key.as_bytes() {
                return None;
            }
            let mut compressed = vec![0; total - HEADER];
            file.read_exact(&mut compressed).ok()?;
            let mut pixels = vec![0; len];
            if lz4_flex::block::decompress_into(&compressed, &mut pixels).ok()? != len
                || &header[40..] != blake3::hash(&pixels).as_bytes()
            {
                return None;
            }
            self.remember(key, pixels);
            "disk"
        };
        Some((&self.recent.back()?.1, tier))
    }

    pub fn save(&mut self, key: Key, pixels: Vec<u8>) {
        if pixels.len() > MAX_ENTRY {
            return;
        }
        if let Err(error) = self.persist(key, &pixels) {
            tracing::debug!(%error,"Skipping persistent asset cache write");
        }
        self.remember(key, pixels);
    }

    fn persist(&self, key: Key, pixels: &[u8]) -> io::Result<()> {
        static WRITER: Mutex<()> = Mutex::new(());
        fs::create_dir_all(&self.root)?;
        let compressed = lz4_flex::block::compress(pixels);
        let mut tmp = tempfile::NamedTempFile::new_in(&self.root)?;
        tmp.write_all(MAGIC)?;
        tmp.write_all(key.as_bytes())?;
        tmp.write_all(blake3::hash(pixels).as_bytes())?;
        tmp.write_all(&compressed)?;
        let _lock = WRITER.lock().unwrap_or_else(|p| p.into_inner());
        let path = self.path(key);
        trim(&self.root, &path, DISK - (HEADER + compressed.len()) as u64)?;
        tmp.persist(path)?;
        Ok(())
    }
}

// Evict oldest completed entries only. Never follow links or remove unrelated files.
fn trim(root: &Path, replace: &Path, budget: u64) -> io::Result<()> {
    let mut files = Vec::new();
    let mut used = 0u64;
    for item in fs::read_dir(root)? {
        let item = item?;
        let path = item.path();
        if path == replace
            || path.extension().is_none_or(|e| e != "sru")
            || !path.file_stem().is_some_and(|s| {
                s.to_str()
                    .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
            })
            || !item.file_type()?.is_file()
        {
            continue;
        }
        let meta = item.metadata()?;
        used = used.saturating_add(meta.len());
        files.push((
            meta.modified().unwrap_or(std::time::UNIX_EPOCH),
            meta.len(),
            path,
        ));
    }
    if used > budget {
        files.sort_unstable();
        for (_, len, path) in files {
            fs::remove_file(path)?;
            used -= len;
            if used <= budget {
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn store(root: &Path) -> Store {
        Store {
            root: root.into(),
            prefix: blake3::Hasher::new(),
            recent: VecDeque::new(),
            bytes: 0,
        }
    }
    #[test]
    fn memory_disk_corruption_and_repair() {
        let tmp = tempfile::tempdir().unwrap();
        let key = blake3::hash(b"image");
        let mut s = store(tmp.path());
        let data = vec![38; 8192];
        s.save(key, data.clone());
        assert_eq!(s.load(key, data.len()), Some((&data[..], "memory")));
        let mut fresh = store(tmp.path());
        assert_eq!(fresh.load(key, data.len()), Some((&data[..], "disk")));
        assert!(store(tmp.path()).load(key, data.len() - 4).is_none());
        let second = blake3::hash(b"different");
        fs::copy(s.path(key), s.path(second)).unwrap();
        assert!(store(tmp.path()).load(second, data.len()).is_none());
        let mut broken = fs::read(s.path(key)).unwrap();
        broken[40] ^= 1;
        fs::write(s.path(key), broken).unwrap();
        let mut other = store(tmp.path());
        assert!(other.load(key, data.len()).is_none());
        other.save(key, data.clone());
        assert_eq!(
            store(tmp.path()).load(key, data.len()),
            Some((&data[..], "disk"))
        );
        fs::write(s.path(key), b"truncated").unwrap();
        assert!(store(tmp.path()).load(key, data.len()).is_none());
    }
    #[test]
    fn trim_ignores_unrelated_files_and_write_failure_preserves_memory() {
        let tmp = tempfile::tempdir().unwrap();
        let key = blake3::hash(b"test");
        let mut s = store(tmp.path());
        s.save(key, vec![33; 64]);
        let other = tmp.path().join("other.sru");
        fs::write(&other, b"keep").unwrap();
        trim(tmp.path(), Path::new(""), 0).unwrap();
        assert!(!s.path(key).exists());
        assert_eq!(fs::read(&other).unwrap(), b"keep");
        let mut blocked = store(&other);
        blocked.save(key, vec![22; 64]);
        assert_eq!(blocked.load(key, 64).unwrap().1, "memory");
    }
    #[test]
    fn content_key_excludes_resource_name_and_tracks_coverage_and_dimensions() {
        let s = store(Path::new(""));
        let src = shinki_emu_abi::Extent {
            width: 3,
            height: 2,
        };
        let mut asset = DecodedAssetScale {
            source: src,
            target: src,
            resource: "one".into(),
            pixels: vec![8; 24].into(),
            flags: 1,
        };
        let first = s.key(&asset, (6, 4)).unwrap();
        asset.resource = "two".into();
        assert_eq!(s.key(&asset, (6, 4)), Some(first));
        assert_ne!(s.key(&asset, (8, 4)), Some(first));
        asset.flags = 2;
        assert_ne!(s.key(&asset, (6, 4)), Some(first));
        asset.flags = 1;
        asset.pixels = vec![9; 24].into();
        assert_ne!(s.key(&asset, (6, 4)), Some(first));
    }
}
