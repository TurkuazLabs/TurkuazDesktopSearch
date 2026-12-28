// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/theme.rs
// Amac: Saf tema cozumleyicisi ve surumlu tercih sozlesmesi.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05b gorunum yonetimi.
// Bagimli Oldugu Katman: Application

//! Platform-independent theme policy. No operating-system calls or filesystem access.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
    Turkuaz,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    Auto,
    Light,
    Dark,
    Turkuaz,
}

impl Selection {
    pub const ALL: [Self; 4] = [Self::Auto, Self::Light, Self::Dark, Self::Turkuaz];

    pub fn index(self) -> usize {
        match self {
            Self::Auto => 0,
            Self::Light => 1,
            Self::Dark => 2,
            Self::Turkuaz => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoMethod {
    Time,
    System,
}

impl AutoMethod {
    pub const ALL: [Self; 2] = [Self::Time, Self::System];

    pub fn index(self) -> usize {
        match self {
            Self::Time => 0,
            Self::System => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemTheme {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Minute(u16);

impl Minute {
    pub fn from_hm(hour: u16, minute: u16) -> Option<Self> {
        if hour < 24 && minute < 60 {
            Some(Self(hour * 60 + minute))
        } else {
            None
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let bytes = value.as_bytes();
        if bytes.len() != 5
            || bytes[2] != b':'
            || ![0, 1, 3, 4].iter().all(|&i| bytes[i].is_ascii_digit())
        {
            return None;
        }
        let pair = |i: usize| u16::from(bytes[i] - b'0') * 10 + u16::from(bytes[i + 1] - b'0');
        Self::from_hm(pair(0), pair(3))
    }

    pub fn display(self) -> String {
        format!("{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferences {
    pub selection: Selection,
    pub method: AutoMethod,
    light_start: Minute,
    dark_start: Minute,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            selection: Selection::Auto,
            method: AutoMethod::Time,
            light_start: Minute(420),
            dark_start: Minute(1140),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolution {
    pub theme: Theme,
    pub fallback: bool,
}

impl Preferences {
    pub fn with_schedule(mut self, light: Minute, dark: Minute) -> Option<Self> {
        if light == dark {
            return None;
        }
        self.light_start = light;
        self.dark_start = dark;
        Some(self)
    }

    pub fn schedule(self) -> (Minute, Minute) {
        (self.light_start, self.dark_start)
    }

    // @dev-id TDS-THEME-001
    // @purpose Resolve settings using supplied local minute and normalized OS preference.
    // @reason Keep automatic and manual theme behavior deterministic and testable.
    // @contract Explicit selections override all automatic inputs; unavailable system theme falls back to time.
    pub fn resolve(self, now: Minute, system: Option<SystemTheme>) -> Resolution {
        let time_theme = || {
            let is_light = if self.light_start < self.dark_start {
                now >= self.light_start && now < self.dark_start
            } else {
                now >= self.light_start || now < self.dark_start
            };
            if is_light {
                Theme::Light
            } else {
                Theme::Dark
            }
        };
        let (theme, fallback) = match self.selection {
            Selection::Light => (Theme::Light, false),
            Selection::Dark => (Theme::Dark, false),
            Selection::Turkuaz => (Theme::Turkuaz, false),
            Selection::Auto => match (self.method, system) {
                (AutoMethod::Time, _) => (time_theme(), false),
                (AutoMethod::System, Some(SystemTheme::Light)) => (Theme::Light, false),
                (AutoMethod::System, Some(SystemTheme::Dark)) => (Theme::Dark, false),
                (AutoMethod::System, None) => (time_theme(), true),
            },
        };
        Resolution { theme, fallback }
    }

    // Version 1: bits 0..1 selection, 2 method, 3..13 light minute,
    // 14..24 dark minute, 25..31 schema version. One atomic DWORD setting.
    const SCHEMA: u32 = 1;
    const MINUTE_MASK: u32 = 0x7ff;

    pub fn encode(self) -> u32 {
        (Self::SCHEMA << 25)
            | ((u32::from(self.dark_start.0)) << 14)
            | ((u32::from(self.light_start.0)) << 3)
            | ((self.method.index() as u32) << 2)
            | self.selection.index() as u32
    }

    pub fn decode(value: u32) -> Option<Self> {
        if value >> 25 != Self::SCHEMA {
            return None;
        }
        let light = ((value >> 3) & Self::MINUTE_MASK) as u16;
        let dark = ((value >> 14) & Self::MINUTE_MASK) as u16;
        if light >= 1440 || dark >= 1440 {
            return None;
        }
        let preferences = Self {
            selection: Selection::ALL[(value & 3) as usize],
            method: AutoMethod::ALL[((value >> 2) & 1) as usize],
            ..Self::default()
        };
        preferences.with_schedule(Minute(light), Minute(dark))
    }
}

/// Semantic RGB colors pinned to the project's reviewed design baseline.
/// The numbers are sRGB hex, not the Win32 BGR COLORREF representation.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub background: u32,
    pub surface: u32,
    pub surface_muted: u32,
    pub text: u32,
    pub text_muted: u32,
    pub primary: u32,
    pub on_primary: u32,
    pub border: u32,
    pub focus: u32,
}

impl Theme {
    pub fn palette(self) -> Palette {
        match self {
            Self::Light => Palette {
                background: 0xF8FAFC,
                surface: 0xFFFFFF,
                surface_muted: 0xF1F5F9,
                text: 0x0F172A,
                text_muted: 0x475569,
                primary: 0x0F766E,
                on_primary: 0xFFFFFF,
                border: 0x64748B,
                focus: 0x115E59,
            },
            Self::Dark => Palette {
                background: 0x0F172A,
                surface: 0x1E293B,
                surface_muted: 0x334155,
                text: 0xF8FAFC,
                text_muted: 0xCBD5E1,
                primary: 0x5EEAD4,
                on_primary: 0x042F2E,
                border: 0x94A3B8,
                focus: 0x5EEAD4,
            },
            Self::Turkuaz => Palette {
                background: 0xE9FBF9,
                surface: 0xFFFFFF,
                surface_muted: 0xCCFBF1,
                text: 0x115E59,
                text_muted: 0x475569,
                primary: 0x0F766E,
                on_primary: 0xFFFFFF,
                border: 0x0F766E,
                focus: 0x115E59,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(value: &str) -> Minute {
        Minute::parse(value).unwrap()
    }

    #[test]
    fn normalized_resolution_contract() {
        // Values mapped to the reviewed 18-case policy contract, without distributing its source file.
        let cases = [
            (
                "before-light",
                Selection::Auto,
                AutoMethod::Time,
                "06:59",
                "07:00",
                "19:00",
                None,
                Theme::Dark,
                false,
            ),
            (
                "light-start",
                Selection::Auto,
                AutoMethod::Time,
                "07:00",
                "07:00",
                "19:00",
                None,
                Theme::Light,
                false,
            ),
            (
                "before-dark",
                Selection::Auto,
                AutoMethod::Time,
                "18:59",
                "07:00",
                "19:00",
                None,
                Theme::Light,
                false,
            ),
            (
                "dark-start",
                Selection::Auto,
                AutoMethod::Time,
                "19:00",
                "07:00",
                "19:00",
                None,
                Theme::Dark,
                false,
            ),
            (
                "midnight",
                Selection::Auto,
                AutoMethod::Time,
                "00:00",
                "07:00",
                "19:00",
                None,
                Theme::Dark,
                false,
            ),
            (
                "custom-start",
                Selection::Auto,
                AutoMethod::Time,
                "08:15",
                "08:15",
                "20:45",
                None,
                Theme::Light,
                false,
            ),
            (
                "custom-end",
                Selection::Auto,
                AutoMethod::Time,
                "20:45",
                "08:15",
                "20:45",
                None,
                Theme::Dark,
                false,
            ),
            (
                "wrap-before",
                Selection::Auto,
                AutoMethod::Time,
                "19:59",
                "20:00",
                "06:00",
                None,
                Theme::Dark,
                false,
            ),
            (
                "wrap-start",
                Selection::Auto,
                AutoMethod::Time,
                "20:00",
                "20:00",
                "06:00",
                None,
                Theme::Light,
                false,
            ),
            (
                "wrap-midnight",
                Selection::Auto,
                AutoMethod::Time,
                "00:00",
                "20:00",
                "06:00",
                None,
                Theme::Light,
                false,
            ),
            (
                "wrap-end",
                Selection::Auto,
                AutoMethod::Time,
                "06:00",
                "20:00",
                "06:00",
                None,
                Theme::Dark,
                false,
            ),
            (
                "manual-light",
                Selection::Light,
                AutoMethod::Time,
                "23:00",
                "07:00",
                "19:00",
                Some(SystemTheme::Dark),
                Theme::Light,
                false,
            ),
            (
                "manual-dark",
                Selection::Dark,
                AutoMethod::System,
                "12:00",
                "07:00",
                "19:00",
                Some(SystemTheme::Light),
                Theme::Dark,
                false,
            ),
            (
                "manual-turkuaz",
                Selection::Turkuaz,
                AutoMethod::System,
                "23:00",
                "07:00",
                "19:00",
                Some(SystemTheme::Dark),
                Theme::Turkuaz,
                false,
            ),
            (
                "os-light",
                Selection::Auto,
                AutoMethod::System,
                "23:00",
                "07:00",
                "19:00",
                Some(SystemTheme::Light),
                Theme::Light,
                false,
            ),
            (
                "os-dark",
                Selection::Auto,
                AutoMethod::System,
                "12:00",
                "07:00",
                "19:00",
                Some(SystemTheme::Dark),
                Theme::Dark,
                false,
            ),
            (
                "os-unavailable-light",
                Selection::Auto,
                AutoMethod::System,
                "12:00",
                "07:00",
                "19:00",
                None,
                Theme::Light,
                true,
            ),
            (
                "os-unavailable-dark",
                Selection::Auto,
                AutoMethod::System,
                "23:00",
                "07:00",
                "19:00",
                None,
                Theme::Dark,
                true,
            ),
        ];
        for (name, selection, method, now, light, dark, system, theme, fallback) in cases {
            let prefs = Preferences {
                selection,
                method,
                ..Preferences::default()
            }
            .with_schedule(time(light), time(dark))
            .unwrap();
            assert_eq!(
                prefs.resolve(time(now), system),
                Resolution { theme, fallback },
                "{name}"
            );
        }
    }

    #[test]
    fn rejects_invalid_minutes_and_equal_schedule() {
        for value in [
            "24:00",
            "19:60",
            "7:00",
            "07:0",
            "-1:00",
            "12:ab",
            "１２:00",
        ] {
            assert!(Minute::parse(value).is_none(), "{value}");
        }
        assert!(Preferences::default()
            .with_schedule(time("07:00"), time("07:00"))
            .is_none());
        assert!(Minute::from_hm(u16::MAX, 0).is_none());
        assert_eq!(time("08:05").display(), "08:05");
    }

    #[test]
    fn preference_encoding_roundtrips_and_rejects_bad_schema() {
        for selection in Selection::ALL {
            for method in AutoMethod::ALL {
                let prefs = Preferences {
                    selection,
                    method,
                    ..Preferences::default()
                }
                .with_schedule(time("20:15"), time("06:45"))
                .unwrap();
                assert_eq!(Preferences::decode(prefs.encode()), Some(prefs));
            }
        }
        assert_eq!(Preferences::decode(0), None);
        assert_eq!(Preferences::decode(u32::MAX), None);
        assert_eq!(Preferences::decode(1 << 25), None);
        let defaults = Preferences::default();
        assert_eq!(defaults.schedule(), (time("07:00"), time("19:00")));
        assert_eq!(defaults.selection, Selection::Auto);
        assert_eq!(defaults.method, AutoMethod::Time);
    }

    fn luminance(rgb: u32) -> f64 {
        let channel = |shift| {
            let value = f64::from((rgb >> shift) & 0xffu32) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn semantic_text_and_focus_contrast() {
        for theme in [Theme::Light, Theme::Dark, Theme::Turkuaz] {
            let p = theme.palette();
            for bg in [p.background, p.surface, p.surface_muted] {
                assert!(contrast(p.text, bg) >= 4.5, "{theme:?}");
                assert!(contrast(p.text_muted, bg) >= 4.5, "{theme:?}");
                assert!(contrast(p.border, bg) >= 3.0, "{theme:?}");
                assert!(contrast(p.focus, bg) >= 3.0, "{theme:?}");
            }
            assert!(contrast(p.primary, p.on_primary) >= 4.5, "{theme:?}");
        }
    }
}
