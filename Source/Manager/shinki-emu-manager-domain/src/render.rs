use shinki_emu_manager_core::{
    RENDER_PRESET_HEIGHTS, RenderPreference, RenderSupport, SurfaceRecord,
};
use shinki_emu_manager_ui_slint::{ChoiceViewModel, RenderViewModel, tr};
const RENDER_UNSUPPORTED: &str = "SHINKI_EMU_RENDER_EXTENT_UNSUPPORTED";
fn aspect_extent(
    support: Option<&RenderSupport>,
    logical_hint: Option<(u32, u32)>,
) -> Option<(u32, u32)> {
    logical_hint
        .filter(|&(width, height)| width > 0 && height > 0)
        .or_else(|| support.and_then(|support| support.default))
        .filter(|&(width, height)| width > 0 && height > 0)
}

fn preset_aspect(support: Option<&RenderSupport>, logical_hint: Option<(u32, u32)>) -> f64 {
    aspect_extent(support, logical_hint).map_or(16.0 / 9.0, |(width, height)| {
        f64::from(width) / f64::from(height)
    })
}

fn fit_aspect(window: (u32, u32), logical: (u32, u32)) -> (u32, u32) {
    let (width, height) = (u64::from(window.0), u64::from(window.1));
    let (logical_width, logical_height) = (u64::from(logical.0), u64::from(logical.1));
    if width * logical_height > height * logical_width {
        (
            (height * logical_width / logical_height).max(1) as u32,
            window.1,
        )
    } else {
        (
            window.0,
            (width * logical_height / logical_width).max(1) as u32,
        )
    }
}

fn scaled(width: f64, height: f64, scale: f64) -> (u32, u32) {
    (
        (width * scale).round().max(1.0) as u32,
        (height * scale).round().max(1.0) as u32,
    )
}

fn fit_into(support: &RenderSupport, (width, height): (u32, u32)) -> (u32, u32) {
    let (w, h) = (f64::from(width), f64::from(height));
    let (width, height) = if width > support.max.0 || height > support.max.1 {
        let scale = (f64::from(support.max.0) / w).min(f64::from(support.max.1) / h);
        scaled(w, h, scale)
    } else if width < support.min.0 || height < support.min.1 {
        let scale = (f64::from(support.min.0) / w).max(f64::from(support.min.1) / h);
        scaled(w, h, scale)
    } else {
        (width, height)
    };
    (
        width.clamp(support.min.0, support.max.0),
        height.clamp(support.min.1, support.max.1),
    )
}

pub fn resolve_render_extent(
    support: Option<&RenderSupport>,
    pref: &RenderPreference,
    window: (u32, u32),
    logical_hint: Option<(u32, u32)>,
) -> Result<Option<(u32, u32)>, String> {
    let Some(support) = support else {
        return Ok(None);
    };
    let extent = match *pref {
        RenderPreference::Default => return Ok(None),
        RenderPreference::Custom { width, height } => {
            return if support.contains((width, height)) {
                Ok(Some((width, height)))
            } else {
                Err(RENDER_UNSUPPORTED.into())
            };
        }
        RenderPreference::Preset { height } => {
            let ratio = preset_aspect(Some(support), logical_hint);
            ((f64::from(height) * ratio).round().max(1.0) as u32, height)
        }
        RenderPreference::Adaptive => {
            if window.0 == 0 || window.1 == 0 {
                return Ok(None);
            }
            aspect_extent(Some(support), logical_hint)
                .filter(|_| support.preserve_aspect)
                .map_or(window, |logical| fit_aspect(window, logical))
        }
    };
    Ok(Some(fit_into(support, extent)))
}

pub fn validate_for(
    support: Option<&RenderSupport>,
    pref: &RenderPreference,
) -> Result<(), String> {
    pref.validate()?;
    if let RenderPreference::Custom { width, height } = *pref
        && !support.is_some_and(|support| support.contains((width, height)))
    {
        return Err(RENDER_UNSUPPORTED.into());
    }
    Ok(())
}

fn render_mode(pref: Option<&RenderPreference>, game_scope: bool) -> String {
    match pref {
        None if !game_scope => "adaptive".into(),
        None | Some(RenderPreference::Default) => "default".into(),
        Some(RenderPreference::Adaptive) => "adaptive".into(),
        Some(RenderPreference::Preset { height }) => format!("preset-{height}"),
        Some(RenderPreference::Custom { .. }) => "custom".into(),
    }
}

/// `default` means "follow the emulator default" in game scope and "core native" in emulator scope.
pub fn render_view(
    support: Option<&RenderSupport>,
    pref: Option<&RenderPreference>,
    last_surface: Option<&SurfaceRecord>,
    game_scope: bool,
) -> RenderViewModel {
    let note = last_surface
        .map(|surface| {
            tr!(
                "上次实际生效 {width}×{height}",
                width = surface.raster_width,
                height = surface.raster_height
            )
        })
        .unwrap_or_default();
    let Some(support) = support else {
        return RenderViewModel {
            note,
            ..RenderViewModel::default()
        };
    };
    let ratio = preset_aspect(
        Some(support),
        last_surface.map(|surface| (surface.logical_width, surface.logical_height)),
    );
    let choice = |id: String, label: String| ChoiceViewModel { id, label };
    let default = choice(
        "default".into(),
        if game_scope {
            tr!("默认（跟随模拟器设置）")
        } else {
            tr!("核心原生")
        }
        .into(),
    );
    let adaptive = choice("adaptive".into(), tr!("适应窗口").into());
    let mut options = if game_scope {
        vec![default, adaptive]
    } else {
        vec![adaptive, default]
    };
    for height in RENDER_PRESET_HEIGHTS {
        let width = (f64::from(height) * ratio).round() as u32;
        if width <= support.max.0 && height <= support.max.1 {
            options.push(choice(
                format!("preset-{height}"),
                format!("{height}p · {width}×{height}"),
            ));
        }
    }
    options.push(choice("custom".into(), tr!("自定义…").into()));
    let (custom_width, custom_height) = match pref {
        Some(RenderPreference::Custom { width, height }) => (*width as i32, *height as i32),
        _ => (0, 0),
    };
    RenderViewModel {
        supported: true,
        options,
        mode: render_mode(pref, game_scope),
        custom_width,
        custom_height,
        min: format!("{}×{}", support.min.0, support.min.1),
        max: format!("{}×{}", support.max.0, support.max.1),
        note,
        error: String::new(),
    }
}

/// Game override, then core preference, then adaptive sizing.
pub fn effective(
    game: Option<RenderPreference>,
    default: impl FnOnce() -> Result<Option<RenderPreference>, String>,
) -> Result<RenderPreference, String> {
    match game {
        Some(pref) => Ok(pref),
        None => Ok(default()?.unwrap_or(RenderPreference::Adaptive)),
    }
}
