use super::LibraryController;
use shinki_emu_manager_ui_slint::tr;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct ImportBatch {
    ids: BTreeSet<String>,
    pub added: usize,
}
impl ImportBatch {
    pub fn record(&mut self, ids: impl IntoIterator<Item = String>, added: bool) {
        self.ids.extend(ids);
        self.added += usize::from(added);
    }
}
impl LibraryController {
    pub fn select_import(&mut self, batch: &ImportBatch) -> bool {
        let Some(id) = batch.ids.first() else {
            return false;
        };
        self.select(id);
        true
    }
}
pub fn import_progress(directories: usize, games: usize) -> String {
    tr!(
        "正在导入游戏目录：已检查 {directories} 个目录，识别 {games} 部作品…",
        directories = directories,
        games = games
    )
}
#[derive(Default, Clone)]
pub struct ScanSummary {
    pub found: usize,
    pub added: usize,
    pub skipped: usize,
    pub io_errors: usize,
    pub limited: bool,
    pub warnings: usize,
}

impl ScanSummary {
    pub fn incomplete(&self) -> bool {
        self.limited || self.skipped != 0 || self.io_errors != 0 || self.warnings != 0
    }

    pub fn summary(&self) -> String {
        let mut lines = vec![
            tr!(
                "上次扫描：识别 {found} 部，新增 {added} 部。",
                found = self.found,
                added = self.added
            )
            .to_string(),
        ];
        if self.limited {
            lines.push(tr!("部分目录未遍历，请检查扫描深度。").to_string());
        }
        if self.skipped > 0 {
            lines.push(tr!("跳过 {count} 个候选项。", count = self.skipped).to_string());
        }
        if self.io_errors > 0 {
            lines.push(
                tr!(
                    "读取失败 {count} 项，请检查目录权限。",
                    count = self.io_errors
                )
                .to_string(),
            );
        }
        if self.warnings > 0 {
            lines.push(tr!("导入警告 {count} 条，请查看日志。", count = self.warnings).to_string());
        }
        lines.join("\n")
    }
}

/// A recognized location with no previous identities creates exactly one
/// record. Missing evidence can update existing rows but never creates one.
pub fn needs_record(
    ids: &[String],
    detections: &[shinki_emu_probe::detection::EngineDetection],
) -> bool {
    ids.is_empty() && !detections.is_empty()
}
