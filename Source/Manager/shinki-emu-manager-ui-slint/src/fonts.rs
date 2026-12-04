//! Bundled CJK UI fonts. The Manager shows Simplified Chinese and Japanese
//! text whatever the system has installed, so both Noto Sans faces ship in
//! the binary as Han/kana fallbacks. The platform supplies the default font
//! and the first glyph fallback. For Han, platform lookup and bundled fallback
//! order follow the Manager's UI language. On OpenHarmony, the bundled faces
//! also supply the generic UI fonts if Fontique finds no platform UI font.

use std::{cell::OnceCell, sync::Arc};

use slint::fontique_011::{
    fontique::{Blob, Collection, FallbackKey, FamilyId, GenericFamily, Script},
    shared_collection,
};

use crate::i18n::Locale;

static NOTO_SANS_SC: &[u8] = include_bytes!("../../../../Assets/Fonts/NotoSansSC-Variable.ttf");
static NOTO_SANS_JP: &[u8] = include_bytes!("../../../../Assets/Fonts/NotoSansJP-Variable.ttf");
const HAN: Script = Script::from_bytes(*b"Hani");
const KANA: [Script; 2] = [Script::from_bytes(*b"Hira"), Script::from_bytes(*b"Kana")];
const UI_GENERICS: [GenericFamily; 3] = [
    GenericFamily::SansSerif,
    GenericFamily::SystemUi,
    GenericFamily::UiSansSerif,
];

struct SystemFallbacks {
    han_sc: Vec<FamilyId>,
    han_jp: Vec<FamilyId>,
    kana: [Vec<FamilyId>; 2],
}

impl SystemFallbacks {
    fn discover(collection: &mut Collection) -> Self {
        let mut candidates = |script, language| {
            let mut families: Vec<_> = collection.fallback_families((script, language)).collect();
            families.retain(|id| {
                collection.family_name(*id).is_some_and(|name| {
                    // On Apple platforms Last Resort draws placeholders for missing glyphs.
                    !matches!(name.trim_start_matches('.'), "LastResort" | "Last Resort")
                })
            });
            families
        };
        Self {
            han_sc: candidates(HAN, "zh-CN"),
            han_jp: candidates(HAN, "ja"),
            kana: KANA.map(|script| candidates(script, "ja")),
        }
    }
}

struct Families {
    sc: Vec<FamilyId>,
    jp: Vec<FamilyId>,
    system: SystemFallbacks,
    supply_ui_generics: bool,
}

thread_local! {
    // Fontique family IDs belong to the Slint context on this UI thread.
    static FAMILIES: OnceCell<Families> = const { OnceCell::new() };
}

/// Orders the CJK fallback chain for `locale`, registering the bundled faces
/// on first use. Needs an installed Slint platform.
pub(crate) fn apply(locale: Locale) {
    apply_families(locale, cfg!(target_env = "ohos"));
}

fn apply_families(locale: Locale, can_supply_ui_generics: bool) {
    let mut collection = shared_collection();
    FAMILIES.with(|families| {
        let families = families.get_or_init(|| {
            let system = SystemFallbacks::discover(&mut collection);
            let supply_ui_generics = can_supply_ui_generics
                && UI_GENERICS
                    .iter()
                    .all(|family| collection.generic_families(*family).next().is_none());
            let mut register = |data: &'static [u8]| {
                collection
                    .register_fonts(Blob::new(Arc::new(data)), None)
                    .into_iter()
                    .map(|(family, _)| family)
                    .collect()
            };
            Families {
                sc: register(NOTO_SANS_SC),
                jp: register(NOTO_SANS_JP),
                system,
                supply_ui_generics,
            }
        });
        let (first, second, system_han) = match locale {
            Locale::Ja => (&families.jp, &families.sc, &families.system.han_jp),
            Locale::ZhCn | Locale::En => (&families.sc, &families.jp, &families.system.han_sc),
        };
        let ordered = || first.iter().chain(second).copied();
        if families.supply_ui_generics {
            for generic in UI_GENERICS {
                collection.set_generic_families(generic, ordered());
            }
        }
        set_fallbacks(&mut collection, HAN, system_han, ordered());
        for (script, system_kana) in KANA.into_iter().zip(&families.system.kana) {
            set_fallbacks(
                &mut collection,
                script,
                system_kana,
                families.jp.iter().copied(),
            );
        }
    });
}

fn set_fallbacks(
    collection: &mut Collection,
    script: Script,
    system: &[FamilyId],
    bundled: impl Iterator<Item = FamilyId>,
) {
    let mut families = system
        .iter()
        .copied()
        .chain(bundled.filter(|family| !system.contains(family)))
        .peekable();
    if families.peek().is_some() {
        collection.set_fallbacks(FallbackKey::new(script, None), families);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use i_slint_core::{graphics::FontRequest, window::WindowInner};
    use slint::{
        fontique_011::fontique::CollectionOptions,
        platform::{
            Platform, WindowAdapter,
            software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
        },
    };
    use std::rc::Rc;

    struct SoftwarePlatform(Rc<MinimalSoftwareWindow>);

    impl Platform for SoftwarePlatform {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn software_manager_starts_without_system_fonts() {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(SoftwarePlatform(window.clone()))).unwrap();
        let context = WindowInner::from_pub(window.window()).context();
        context.font_context().borrow_mut().collection = Collection::new(CollectionOptions {
            shared: true,
            system_fonts: false,
        });
        let request = FontRequest {
            family: Some("Roboto".into()),
            ..Default::default()
        };
        let match_font = || {
            let mut fonts = context.font_context().borrow_mut();
            let parley = &mut **fonts;
            request.query_fontique(&mut parley.collection, &mut parley.source_cache)
        };

        assert!(match_font().is_none());
        let system_han = {
            let mut collection = shared_collection();
            // Seed a discoverable family to exercise system-first without relying
            // on any fonts installed on the test runner.
            let family = collection.register_fonts(Blob::new(Arc::new(NOTO_SANS_JP)), None)[0].0;
            collection.set_fallbacks((HAN, "zh-CN"), std::iter::once(family));
            family
        };
        apply_families(Locale::ZhCn, true);
        let sc = match_font().expect("bundled default font").family.0;
        assert_eq!(
            shared_collection()
                .fallback_families(HAN)
                .collect::<Vec<_>>(),
            [system_han, sc]
        );
        let _manager = crate::ManagerWindow::new().unwrap();
        const WIDTH: usize = 360;
        const HEIGHT: usize = 780;
        window.set_size(slint::PhysicalSize::new(WIDTH as u32, HEIGHT as u32));
        let mut pixels = vec![slint::Rgb8Pixel::default(); WIDTH * HEIGHT];
        assert!(window.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, WIDTH);
        }));
        assert!(pixels.iter().any(|pixel| *pixel != pixels[0]));

        apply_families(Locale::Ja, true);
        let jp = match_font().expect("bundled Japanese UI font").family.0;
        assert_ne!(sc, jp);
        assert_eq!(shared_collection().fallback_families(HAN).next(), Some(jp));
    }
}
