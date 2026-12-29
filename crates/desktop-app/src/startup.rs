// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/startup.rs
// Amac: Tek native pencerenin sade baslangic yukleme gorunumu.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.14 belirsiz ilerleme; tarama motoru veya dosya I/O yok.
// Bagimli Oldugu Katman: Presentation | Native Windows

use crate::{native::*, text};
use std::time::Instant;

pub struct StartupScreen {
    label: Hwnd,
    started: Option<Instant>,
    frame: usize,
}

impl StartupScreen {
    pub fn new(hwnd: Hwnd, instance: Handle) -> Option<Self> {
        let label = child(
            hwnd,
            instance,
            "STATIC",
            text::LOADING_FRAMES[0],
            0,
            SS_CENTER,
        );
        if label.is_null() {
            return None;
        }
        // SAFETY: This child belongs to the creating UI thread.
        unsafe { ShowWindow(label, SW_HIDE) };
        Some(Self {
            label,
            started: None,
            frame: 0,
        })
    }

    pub fn active(&self) -> bool {
        self.started.is_some()
    }

    pub fn begin(&mut self) {
        self.started = Some(Instant::now());
        self.frame = 0;
        set_text(self.label, text::LOADING_FRAMES[0]);
        // SAFETY: Live UI child; only the message thread changes visibility.
        unsafe { ShowWindow(self.label, SW_SHOW) };
    }

    pub fn finish(&mut self) {
        self.started = None;
        // SAFETY: Live UI child.
        unsafe { ShowWindow(self.label, SW_HIDE) };
    }

    pub fn layout(&self, width: i32, height: i32, cancel: Hwnd) {
        let y = (height / 2 - 42).max(10);
        // SAFETY: Both controls are live children on this UI thread.
        unsafe {
            MoveWindow(self.label, 16, y, (width - 32).max(1), 28, 1);
            MoveWindow(cancel, (width - 100) / 2, y + 42, 100, 30, 1);
        }
    }

    pub fn refresh(&mut self, cancelled: bool) {
        let Some(started) = self.started else {
            return;
        };
        if cancelled {
            if self.frame != usize::MAX {
                self.frame = usize::MAX;
                set_text(self.label, text::CANCELLING);
            }
            return;
        }
        let frame = ((started.elapsed().as_millis() / 350) % 3) as usize;
        if frame != self.frame {
            self.frame = frame;
            set_text(self.label, text::LOADING_FRAMES[frame]);
        }
    }
}
