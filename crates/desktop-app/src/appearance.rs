// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/appearance.rs
// Amac: Tek masaustu gorunum yoneticisi ve ayar kontrolleri.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05b tema secimi ve zamanlama.
// Bagimli Oldugu Katman: Presentation

use crate::{native::*, native_theme as nt, text};
use std::time::{Duration, Instant};
use turkuaz_desktop_search::theme::{AutoMethod, Minute, Preferences, Selection, Theme};

const THEME_CHOICE: usize = 201;
const METHOD_CHOICE: usize = 202;
const LIGHT_TIME: usize = 203;
const DARK_TIME: usize = 204;
const APPLY: usize = 205;
const RESET: usize = 206;
pub(crate) const CBN_SELCHANGE: usize = 1;
const CB_ADDSTRING: u32 = 0x0143;
const CB_GETCURSEL: u32 = 0x0147;
const CB_SETCURSEL: u32 = 0x014e;
const CBS_DROPDOWNLIST: u32 = 0x0003;
const REFRESH_INTERVAL: Duration = Duration::from_secs(1);

pub(crate) struct Combo(pub(crate) Hwnd);

impl Combo {
    pub(crate) fn new(hwnd: Hwnd, instance: Handle, id: usize, labels: &[&str]) -> Option<Self> {
        let control = child(
            hwnd,
            instance,
            "COMBOBOX",
            "",
            id,
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST,
        );
        if control.is_null() {
            return None;
        }
        for label in labels {
            // SAFETY: A standard combobox copies the synchronous NUL-terminated label.
            if unsafe { SendMessageW(control, CB_ADDSTRING, 0, wide(label).as_ptr() as isize) } < 0
            {
                return None;
            }
        }
        Some(Self(control))
    }

    pub(crate) fn select(&self, index: usize) {
        // SAFETY: Valid combo control and an index from the fixed option set.
        unsafe { SendMessageW(self.0, CB_SETCURSEL, index, 0) };
    }

    pub(crate) fn selected(&self) -> Option<usize> {
        // SAFETY: Standard combo query returns the selected index or CB_ERR.
        usize::try_from(unsafe { SendMessageW(self.0, CB_GETCURSEL, 0, 0) }).ok()
    }
}

pub struct Appearance {
    hwnd: Hwnd,
    choice_label: Hwnd,
    choice: Combo,
    method_label: Hwnd,
    method: Combo,
    light_label: Hwnd,
    light: Hwnd,
    dark_label: Hwnd,
    dark: Hwnd,
    apply: Hwnd,
    reset: Hwnd,
    info: Hwnd,
    preferences: Preferences,
    current: Option<Theme>,
    paint: Option<nt::Paint>,
    last_refresh: Option<Instant>,
    error: Option<&'static str>,
    info_text: String,
    settings_visible: bool,
}

impl Appearance {
    pub fn new(hwnd: Hwnd, instance: Handle, preferences: Preferences) -> Option<Self> {
        let choice_label = child(hwnd, instance, "STATIC", text::THEME, 0, 0);
        let choice = Combo::new(hwnd, instance, THEME_CHOICE, &text::THEME_OPTIONS)?;
        let method_label = child(hwnd, instance, "STATIC", text::AUTO_METHOD, 0, 0);
        let method = Combo::new(hwnd, instance, METHOD_CHOICE, &text::METHOD_OPTIONS)?;
        let light_label = child(hwnd, instance, "STATIC", text::LIGHT_START, 0, 0);
        let light = child(
            hwnd,
            instance,
            "EDIT",
            "",
            LIGHT_TIME,
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        );
        let dark_label = child(hwnd, instance, "STATIC", text::DARK_START, 0, 0);
        let dark = child(
            hwnd,
            instance,
            "EDIT",
            "",
            DARK_TIME,
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        );
        let apply = child(
            hwnd,
            instance,
            "BUTTON",
            text::APPLY_TIME,
            APPLY,
            WS_TABSTOP | nt::BS_OWNERDRAW,
        );
        let reset = child(
            hwnd,
            instance,
            "BUTTON",
            text::RESET_THEME,
            RESET,
            WS_TABSTOP | nt::BS_OWNERDRAW,
        );
        let info = child(hwnd, instance, "STATIC", "", 0, 0);
        if [
            choice_label,
            method_label,
            light_label,
            light,
            dark_label,
            dark,
            apply,
            reset,
            info,
        ]
        .iter()
        .any(|handle| handle.is_null())
        {
            return None;
        }
        // SAFETY: These are valid standard edit controls on the current UI thread.
        unsafe {
            SendMessageW(light, EM_SETLIMITTEXT, 5, 0);
            SendMessageW(dark, EM_SETLIMITTEXT, 5, 0);
        }
        let mut view = Self {
            hwnd,
            choice_label,
            choice,
            method_label,
            method,
            light_label,
            light,
            dark_label,
            dark,
            apply,
            reset,
            info,
            preferences,
            current: None,
            paint: None,
            last_refresh: None,
            error: None,
            info_text: String::new(),
            settings_visible: false,
        };
        view.sync_controls();
        view.refresh(true);
        view.set_settings_visible(false);
        Some(view)
    }

    fn sync_controls(&self) {
        self.choice.select(self.preferences.selection.index());
        self.method.select(self.preferences.method.index());
        let (light, dark) = self.preferences.schedule();
        set_text(self.light, &light.display());
        set_text(self.dark, &dark.display());
    }

    pub fn layout(&self, width: i32, height: i32) {
        let y = height - 126;
        // SAFETY: All control handles were created for this live native window.
        unsafe {
            MoveWindow(self.choice_label, 16, y + 4, 65, 22, 1);
            MoveWindow(self.choice.0, 84, y, 180, 150, 1);
            MoveWindow(self.method_label, 278, y + 4, 62, 22, 1);
            MoveWindow(self.method.0, 344, y, 220, 150, 1);
            MoveWindow(self.light_label, 16, y + 39, 58, 22, 1);
            MoveWindow(self.light, 78, y + 34, 58, 27, 1);
            MoveWindow(self.dark_label, 151, y + 39, 58, 22, 1);
            MoveWindow(self.dark, 213, y + 34, 58, 27, 1);
            MoveWindow(self.apply, 282, y + 34, 105, 27, 1);
            MoveWindow(self.reset, 399, y + 34, 165, 27, 1);
            MoveWindow(self.info, 16, y + 69, width - 32, 43, 1);
        }
    }

    fn persist(&mut self) {
        self.error = if cfg!(test) || nt::save_preferences(self.preferences) {
            None
        } else {
            Some(text::THEME_SAVE_ERROR)
        };
        self.refresh(true);
    }

    pub fn selection(&self) -> usize {
        self.preferences.selection.index()
    }

    pub fn method_index(&self) -> usize {
        self.preferences.method.index()
    }

    pub fn settings_visible(&self) -> bool {
        self.settings_visible
    }

    pub fn set_settings_visible(&mut self, visible: bool) {
        self.settings_visible = visible;
        // SAFETY: All controls belong to the current native window. Hidden
        // settings are removed from the ordinary search/tab workspace.
        unsafe {
            for control in [
                self.choice_label,
                self.choice.0,
                self.method_label,
                self.method.0,
                self.light_label,
                self.light,
                self.dark_label,
                self.dark,
                self.apply,
                self.reset,
                self.info,
            ] {
                ShowWindow(control, if visible { 8 } else { 0 });
            }
        }
    }

    pub fn select_theme(&mut self, index: usize) {
        if let Some(selection) = Selection::ALL.get(index) {
            self.preferences.selection = *selection;
            self.choice.select(index);
            self.persist();
        }
    }

    pub fn select_method(&mut self, index: usize) {
        if let Some(method) = AutoMethod::ALL.get(index) {
            self.preferences.method = *method;
            self.method.select(index);
            self.persist();
        }
    }

    pub fn reset_preferences(&mut self) {
        self.preferences = Preferences::default();
        self.sync_controls();
        self.persist();
    }

    pub fn command(&mut self, id: usize, notification: usize) -> bool {
        match (id, notification) {
            (THEME_CHOICE, CBN_SELCHANGE) => {
                if let Some(index) = self.choice.selected() {
                    self.select_theme(index);
                }
            }
            (METHOD_CHOICE, CBN_SELCHANGE) => {
                if let Some(index) = self.method.selected() {
                    self.select_method(index);
                }
            }
            (APPLY, 0) => {
                let light = Minute::parse(&get_text(self.light));
                let dark = Minute::parse(&get_text(self.dark));
                let schedule = light
                    .zip(dark)
                    .and_then(|(light, dark)| self.preferences.with_schedule(light, dark));
                if let Some(preferences) = schedule {
                    self.preferences = preferences;
                    self.persist();
                } else {
                    self.error = Some(text::THEME_TIME_ERROR);
                    self.refresh(true);
                }
            }
            (RESET, 0) => {
                self.reset_preferences();
            }
            _ => return false,
        }
        true
    }

    pub fn paint(&self) -> Option<&nt::Paint> {
        self.paint.as_ref()
    }

    pub fn is_input(&self, hwnd: Hwnd) -> bool {
        [self.choice.0, self.method.0, self.light, self.dark].contains(&hwnd)
    }

    // @dev-id TDS-THEME-003
    // @purpose Re-resolve from the local clock and OS setting without rebuilding controls.
    // @reason Clock changes, resume, system preference and high contrast must not clear search state.
    // @contract Repaint alone; actual data and keyboard focus remain owned by the existing window.
    pub fn refresh(&mut self, force: bool) {
        if !force
            && self
                .last_refresh
                .is_some_and(|time| time.elapsed() < REFRESH_INTERVAL)
        {
            return;
        }
        self.last_refresh = Some(Instant::now());
        let system = if self.preferences.selection == Selection::Auto
            && self.preferences.method == AutoMethod::System
        {
            nt::os_theme()
        } else {
            None
        };
        let resolution = self.preferences.resolve(nt::local_minute(), system);
        let system_colors = nt::use_system_colors();
        let target = (!system_colors).then_some(resolution.theme);
        if self.current != target {
            self.paint = target.and_then(nt::Paint::new);
            self.current = target.filter(|_| self.paint.is_some());
            nt::redraw(self.hwnd, self.current);
        } else if force {
            nt::redraw(self.hwnd, self.current);
        }
        let active = match self.current {
            Some(Theme::Light) => text::THEME_OPTIONS[1],
            Some(Theme::Dark) => text::THEME_OPTIONS[2],
            Some(Theme::Turkuaz) => text::THEME_OPTIONS[3],
            None => text::SYSTEM_COLORS,
        };
        let mut message = format!("{}: {}", text::ACTIVE_THEME, active);
        if resolution.fallback {
            message.push_str(text::THEME_FALLBACK);
        }
        if let Some(error) = self.error {
            message.push_str(" | ");
            message.push_str(error);
        }
        if self.info_text != message {
            set_text(self.info, &message);
            self.info_text = message;
        }
    }

}
