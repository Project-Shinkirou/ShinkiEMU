use std::{env, path::PathBuf};

use shinki_emu_filter::FilterOptions;
use shinki_emu_manager_ui_slint::tr;

pub fn configured_dxc_path() -> PathBuf {
    env::var_os("SHINKI_EMU_DXC_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let executable = crate::platform::program_file()
                .unwrap_or_else(|_| PathBuf::from("shinki-emu-manager"));
            shinki_emu_render::dxc_path_for_executable(&executable)
        })
}

pub fn options() -> FilterOptions {
    FilterOptions {
        asset_cache_directory: || {
            if env::var_os("SHINKI_EMU_DISABLE_ASSET_CACHE").is_some() {
                return None;
            }
            Some(crate::platform::data_dir().ok()?.join("cache").join("upscaled"))
        },
        model_directory: || Ok(crate::platform::data_dir()?.join("effects").join("models")),
        label: |label| match label {
            "外部 HLSL 效果" => tr!("外部 HLSL 效果"),
            "平滑放大" => tr!("平滑放大"),
            "锐化" => tr!("锐化"),
            "原版 Anime4K 修复" => tr!("原版 Anime4K 修复"),
            "原版 Anime4K 修复 + 2× 放大" => tr!("原版 Anime4K 修复 + 2× 放大"),
            _ => label,
        },
        model_error: |path, error| {
            if path.parent().is_some_and(|dir| dir.ends_with("realcugan-se")) {
                return format!("Real-CUGAN SE {} ({error})", path.display());
            }
            tr!(
                "无法加载 Real-ESRGAN 权重 {path}。请用 Assets/Effects/RealESRGAN/convert_srvgg.py 转换对应倍率的权重。详细信息：{error}",
                path = path.display(),
                error = error,
            )
        },
    }
}
