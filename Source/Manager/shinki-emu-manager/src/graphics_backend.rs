use shinki_emu_manager_core::Library;

const BACKEND_KEY: &str = "graphics.backend";
const PENDING_KEY: &str = "graphics.pending_backend";
const AUTO: &str = "auto";

#[derive(Clone, Copy)]
pub(super) struct Platform(&'static str);

impl Platform {
    pub(super) const CURRENT: Self = if cfg!(target_env = "ohos") {
        Self("ohos")
    } else {
        Self(std::env::consts::OS)
    };

    pub(super) fn choices(self) -> &'static [&'static str] {
        match self.0 {
            "windows" => &[AUTO, "dx12", "vulkan"],
            "linux" => &[AUTO, "vulkan", "gl"],
            "android" => &[AUTO, "vulkan"],
            "ohos" => &[AUTO, "software"],
            _ => &[AUTO],
        }
    }

    #[cfg(not(target_env = "ohos"))]
    pub(super) fn backends(self, choice: &str) -> (wgpu::Backends, bool) {
        use wgpu::Backends as B;
        match choice {
            "dx12" => (B::DX12, false),
            "vulkan" => (B::VULKAN, false),
            "gl" if self.0 == "linux" => (B::GL, false),
            _ => match self.0 {
                "windows" => (B::DX12, true),
                "linux" | "android" => (B::VULKAN, true),
                "macos" | "ios" => (B::METAL, false),
                _ => (B::PRIMARY, false),
            },
        }
    }
}

#[derive(Debug)]
pub(super) struct Launch {
    pub(super) choice: &'static str,
    pub(super) overridden: bool,
    pub(super) recovered: bool,
    pub(super) armed: bool,
}

impl Launch {
    #[cfg(not(target_env = "ohos"))]
    pub(super) fn backends(
        &self,
        platform: Platform,
        environment: wgpu::Backends,
    ) -> (wgpu::Backends, bool) {
        if self.overridden {
            (environment, false)
        } else {
            platform.backends(self.choice)
        }
    }

    pub(super) fn begin(
        library: Option<&mut Library>,
        platform: Platform,
        overridden: bool,
    ) -> Result<Self, String> {
        let mut launch = Self {
            choice: AUTO,
            overridden,
            recovered: false,
            armed: false,
        };
        if overridden || platform.choices().len() == 1 {
            return Ok(launch);
        }
        let Some(library) = library else {
            return Ok(launch);
        };
        let stored = library
            .app_state::<String>(BACKEND_KEY)
            .map_err(|e| e.to_string())?;
        let pending = library
            .app_state::<String>(PENDING_KEY)
            .map_err(|e| e.to_string())?;
        if let (Some(choice), Some(_)) =
            (stored.as_deref().filter(|choice| *choice != AUTO), &pending)
        {
            tracing::warn!(
                backend = choice,
                "Recovering from an interrupted graphics startup"
            );
            save(library, AUTO)?;
            clear_pending(library)?;
            launch.recovered = true;
        } else if let Some(choice) = platform
            .choices()
            .iter()
            .copied()
            .find(|choice| *choice != AUTO && Some(*choice) == stored.as_deref())
        {
            library
                .set_app_state(PENDING_KEY, choice)
                .map_err(|e| e.to_string())?;
            launch.choice = choice;
            launch.armed = true;
        } else if pending.is_some() {
            clear_pending(library)?;
        }
        Ok(launch)
    }
}

pub(super) fn save(library: &mut Library, choice: &str) -> Result<(), String> {
    library
        .set_app_state(BACKEND_KEY, choice)
        .map_err(|e| e.to_string())
}

pub(super) fn clear_pending(library: &mut Library) -> Result<(), String> {
    library
        .remove_app_state(PENDING_KEY)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(target_env = "ohos"))]
    fn native_defaults_and_valid_choices() {
        use wgpu::Backends as B;
        for (os, backend, fallback, choices) in [
            ("windows", B::DX12, true, &["auto", "dx12", "vulkan"][..]),
            ("linux", B::VULKAN, true, &["auto", "vulkan", "gl"][..]),
            ("android", B::VULKAN, true, &["auto", "vulkan"][..]),
            ("macos", B::METAL, false, &["auto"][..]),
            ("ios", B::METAL, false, &["auto"][..]),
        ] {
            let platform = Platform(os);
            assert_eq!(platform.backends(AUTO), (backend, fallback));
            assert_eq!(platform.choices(), choices);
        }
        assert_eq!(Platform("ohos").choices(), [AUTO, "software"]);
        assert_eq!(Platform("windows").backends("vulkan"), (B::VULKAN, false));
        assert_eq!(Platform("linux").backends("gl"), (B::GL, false));
        assert_eq!(Platform("android").backends("gl"), (B::VULKAN, true));
        assert_eq!(Platform("windows").backends("dx12"), (B::DX12, false));
    }

    #[test]
    fn android_uses_auto_for_a_persisted_gl_choice() {
        let mut library = Library::in_memory().unwrap();
        save(&mut library, "gl").unwrap();
        let platform = Platform("android");
        assert!(!platform.choices().contains(&"gl"));
        let launch = Launch::begin(Some(&mut library), platform, false).unwrap();
        assert_eq!(launch.choice, AUTO);
        assert!(!launch.armed);
        #[cfg(not(target_env = "ohos"))]
        assert_eq!(
            launch.backends(platform, wgpu::Backends::GL),
            (wgpu::Backends::VULKAN, true)
        );
    }

    #[test]
    fn environment_override_preserves_preference_and_pending_marker() {
        let mut library = Library::in_memory().unwrap();
        save(&mut library, "vulkan").unwrap();
        let platform = Platform("windows");
        assert!(
            Launch::begin(Some(&mut library), platform, false)
                .unwrap()
                .armed
        );
        let launch = Launch::begin(Some(&mut library), platform, true).unwrap();
        assert!(launch.overridden);
        assert!(!launch.armed && !launch.recovered);
        #[cfg(not(target_env = "ohos"))]
        assert_eq!(
            launch.backends(platform, wgpu::Backends::DX12),
            (wgpu::Backends::DX12, false)
        );
        assert_eq!(
            library.app_state::<String>(BACKEND_KEY).unwrap().as_deref(),
            Some("vulkan")
        );
        assert_eq!(
            library.app_state::<String>(PENDING_KEY).unwrap().as_deref(),
            Some("vulkan")
        );
    }

    #[test]
    fn watchdog_clears_after_a_frame_and_recovers_an_interrupted_launch() {
        let mut library = Library::in_memory().unwrap();
        let platform = Platform("linux");
        save(&mut library, "vulkan").unwrap();
        let launch = Launch::begin(Some(&mut library), platform, false).unwrap();
        assert_eq!(launch.choice, "vulkan");
        assert!(launch.armed && !launch.recovered);
        clear_pending(&mut library).unwrap();

        let launch = Launch::begin(Some(&mut library), platform, false).unwrap();
        assert!(launch.armed && !launch.recovered);
        let launch = Launch::begin(Some(&mut library), platform, false).unwrap();
        assert_eq!(launch.choice, AUTO);
        assert!(launch.recovered && !launch.armed);
        assert_eq!(
            library.app_state::<String>(BACKEND_KEY).unwrap().as_deref(),
            Some(AUTO)
        );
        assert_eq!(library.app_state::<String>(PENDING_KEY).unwrap(), None);
        assert!(
            !Launch::begin(Some(&mut library), platform, false)
                .unwrap()
                .recovered
        );
    }
}
