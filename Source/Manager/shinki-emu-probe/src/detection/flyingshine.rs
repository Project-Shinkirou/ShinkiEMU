use super::*;

const MAX_PACK_ENTRIES: u64 = 1_000_000;

impl<T: DetectionTree> Scan<'_, T> {
    /// FlyingShine DSF releases ship a `script.pd` PackOnly/PackPlus container
    /// beside the CG, BGM, SE and voice packs. Validate the header and index
    /// bounds without decoding any packaged resource.
    pub(super) fn flyingshine_pack(
        &mut self,
        root: &Path,
        files: &[PathBuf],
    ) -> DetectionResult<()> {
        let Some(path) = files.iter().find(|path| {
            path.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("script.pd"))
        }) else {
            return Ok(());
        };
        let Some(mut source) = self.open(&root.join(path), 0)? else {
            return Ok(());
        };
        if source.length < 0x34 {
            return Ok(());
        }
        let mut header = [0u8; 0x34];
        self.read_at(&mut source, 0, &mut header)?;
        let format = match &header[..8] {
            b"PackOnly" => "packonly",
            b"PackPlus" => "packplus",
            _ => return Ok(()),
        };
        let count = u64::from(u32::from_le_bytes(header[0x2c..0x30].try_into().unwrap()));
        let index = u64::from(u32::from_le_bytes(header[0x30..0x34].try_into().unwrap()));
        let Some(index_end) = count
            .checked_mul(0x30)
            .and_then(|bytes| index.checked_add(bytes))
        else {
            return Ok(());
        };
        if count == 0 || count > MAX_PACK_ENTRIES || index < 0x34 || index_end > source.length {
            return Ok(());
        }
        self.matched("flyingshine-dsf", format)
    }
}
