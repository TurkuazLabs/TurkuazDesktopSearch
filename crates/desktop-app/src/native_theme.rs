// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/native_theme.rs
// Amac: Windows gorunum renkleri ve kullanici tercihlerini uyarlar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05b Windows tema adaptoru.
// Bagimli Oldugu Katman: Windows API

use crate::native::{get_text, wide, GetClientRect, Handle, Hwnd, Rect, SendMessageW};
use std::cell::RefCell;
use std::ffi::c_void;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use turkuaz_desktop_search::theme::{Minute, Palette, Preferences, SystemTheme, Theme};

const SETTINGS_KEY: &str = "Software\\TurkuazLabs\\TurkuazDesktopSearch";
const SETTINGS_VALUE: &str = "AppearanceV1";
const PERSONALIZE_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
const PERSONALIZE_VALUE: &str = "AppsUseLightTheme";

pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SYSCOLORCHANGE: u32 = 0x0015;
pub const WM_SETTINGCHANGE: u32 = 0x001a;
pub const WM_TIMECHANGE: u32 = 0x001e;
pub const WM_DRAWITEM: u32 = 0x002b;
pub const WM_MEASUREITEM: u32 = 0x002c;
pub const WM_NCDESTROY: u32 = 0x0082;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_CTLCOLORLISTBOX: u32 = 0x0134;
pub const WM_CTLCOLORSTATIC: u32 = 0x0138;
pub const BS_OWNERDRAW: u32 = 0x000b;

#[repr(C)]
struct DrawItem {
    control_type: u32,
    control_id: u32,
    item_id: u32,
    item_action: u32,
    item_state: u32,
    item_window: Hwnd,
    dc: Handle,
    rect: Rect,
    item_data: usize,
}

#[repr(C)]
struct MeasureItem {
    control_type: u32,
    control_id: u32,
    item_id: u32,
    item_width: u32,
    item_height: u32,
    item_data: usize,
}

#[repr(C)]
struct HighContrast {
    size: u32,
    flags: u32,
    scheme: *mut u16,
}

#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        key: Handle,
        subkey: *const u16,
        value: *const u16,
        flags: u32,
        value_type: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
    fn RegSetKeyValueW(
        key: Handle,
        subkey: *const u16,
        value: *const u16,
        value_type: u32,
        data: *const c_void,
        size: u32,
    ) -> i32;
    #[cfg(test)]
    fn RegDeleteKeyW(key: Handle, subkey: *const u16) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(time: *mut u16);
}

#[link(name = "user32")]
extern "system" {
    fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, flags: u32) -> i32;
    fn GetSysColor(index: i32) -> u32;
    fn GetClassNameW(hwnd: Hwnd, name: *mut u16, size: i32) -> i32;
    fn GetSysColorBrush(index: i32) -> Handle;
    fn FillRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
    fn FrameRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
    fn DrawFocusRect(dc: Handle, rect: *const Rect) -> i32;
    fn DrawTextW(dc: Handle, text: *const u16, count: i32, rect: *mut Rect, format: u32) -> i32;
    fn RedrawWindow(hwnd: Hwnd, rect: *const Rect, region: Handle, flags: u32) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: u32) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
    fn SetTextColor(dc: Handle, color: u32) -> u32;
    fn SetBkColor(dc: Handle, color: u32) -> u32;
    fn SetBkMode(dc: Handle, mode: i32) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: Hwnd, attribute: u32, value: *const c_void, size: u32) -> i32;
}

fn current_user() -> Handle {
    // HKEY_CURRENT_USER is a predefined, sign-extended pseudo-handle.
    0x80000001u32 as i32 as isize as Handle
}

fn read_dword(key: &str, value: &str) -> Option<u32> {
    let mut data = 0u32;
    let mut size = 4u32;
    // SAFETY: Predefined current-user key, NUL-terminated strings, writable DWORD.
    let status = unsafe {
        RegGetValueW(
            current_user(),
            wide(key).as_ptr(),
            wide(value).as_ptr(),
            0x00000010,
            null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    (status == 0 && size == 4).then_some(data)
}

fn write_dword(key: &str, value: &str, data: u32) -> bool {
    // SAFETY: Writes one DWORD into the explicitly named current-user settings key.
    unsafe {
        RegSetKeyValueW(
            current_user(),
            wide(key).as_ptr(),
            wide(value).as_ptr(),
            4,
            (&data as *const u32).cast(),
            4,
        ) == 0
    }
}

pub fn load_preferences() -> Preferences {
    read_dword(SETTINGS_KEY, SETTINGS_VALUE)
        .and_then(Preferences::decode)
        .unwrap_or_default()
}

// @dev-id TDS-THEME-002
// @purpose Store only the current user's versioned appearance preference.
// @reason Theme changes must not persist indexed paths or other user data.
// @contract A single validated DWORD write; no elevation or network.
pub fn save_preferences(preferences: Preferences) -> bool {
    write_dword(SETTINGS_KEY, SETTINGS_VALUE, preferences.encode())
}

pub fn os_theme() -> Option<SystemTheme> {
    // Supported as a best-effort adapter; an absent or unexpected value uses time fallback.
    match read_dword(PERSONALIZE_KEY, PERSONALIZE_VALUE) {
        Some(0) => Some(SystemTheme::Dark),
        Some(1) => Some(SystemTheme::Light),
        _ => None,
    }
}

pub fn local_minute() -> Minute {
    let mut time = [0u16; 8]; // SYSTEMTIME: hour at index 4, minute at index 5.
                              // SAFETY: Eight writable u16 fields have the documented SYSTEMTIME layout.
    unsafe { GetLocalTime(time.as_mut_ptr()) };
    Minute::from_hm(time[4], time[5]).unwrap_or_else(|| Minute::from_hm(0, 0).unwrap())
}

pub fn use_system_colors() -> bool {
    let mut contrast = HighContrast {
        size: std::mem::size_of::<HighContrast>() as u32,
        flags: 0,
        scheme: null_mut(),
    };
    // SAFETY: Correct HIGHCONTRAST buffer and documented SPI_GETHIGHCONTRAST action.
    let success = unsafe {
        SystemParametersInfoW(
            0x0042,
            contrast.size,
            (&mut contrast as *mut HighContrast).cast(),
            0,
        )
    };
    success == 0 || contrast.flags & 1 != 0
}

fn colorref(rgb: u32) -> u32 {
    ((rgb & 0xff) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 0xff)
}

struct Brush(Handle);

impl Brush {
    fn new(rgb: u32) -> Option<Self> {
        // SAFETY: Creates an exclusively owned GDI brush from a COLORREF.
        let handle = unsafe { CreateSolidBrush(colorref(rgb)) };
        if handle.is_null() {
            None
        } else {
            Some(Self(handle))
        }
    }
}

impl Drop for Brush {
    fn drop(&mut self) {
        // SAFETY: Only this owner deletes this non-stock brush. It is not selected into a DC.
        unsafe { DeleteObject(self.0) };
    }
}

pub struct Paint {
    palette: Palette,
    background: Brush,
    surface: Brush,
    muted: Brush,
    primary: Brush,
    border: Brush,
    focus: Brush,
}

impl Paint {
    pub fn new(theme: Theme) -> Option<Self> {
        let palette = theme.palette();
        Some(Self {
            background: Brush::new(palette.background)?,
            surface: Brush::new(palette.surface)?,
            muted: Brush::new(palette.surface_muted)?,
            primary: Brush::new(palette.primary)?,
            border: Brush::new(palette.border)?,
            focus: Brush::new(palette.focus)?,
            palette,
        })
    }

    /// Called only for recognized native control-color messages on the window thread.
    pub fn control_color(&self, dc: Handle, surface: bool, disabled: bool) -> isize {
        let (background, brush) = if surface {
            (self.palette.surface, self.surface.0)
        } else {
            (self.palette.background, self.background.0)
        };
        let text = if disabled {
            self.palette.text_muted
        } else {
            self.palette.text
        };
        // SAFETY: The caller supplies the live message DC. The brush outlives painting.
        unsafe {
            SetTextColor(dc, colorref(text));
            SetBkColor(dc, colorref(background));
            SetBkMode(dc, if surface { 2 } else { 1 });
        }
        brush as isize
    }

    pub fn erase(&self, hwnd: Hwnd, dc: Handle) -> bool {
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: A live window/DC and initialized rectangle; FillRect does not retain it.
        unsafe {
            GetClientRect(hwnd, &mut rect) != 0 && FillRect(dc, &rect, self.background.0) != 0
        }
    }
}

// Native paint can reenter during SendMessage/MoveWindow while View is
// mutably borrowed. Keep the render snapshot separate and release the cell
// borrow before making any native calls. Rc keeps brushes alive for the draw.
thread_local! {
    static RENDER: RefCell<Option<(Hwnd, Rc<Paint>)>> = const { RefCell::new(None) };
    static RETIRED: RefCell<Vec<Rc<Paint>>> = const { RefCell::new(Vec::new()) };
}

pub fn paint_for(hwnd: Hwnd) -> Option<Rc<Paint>> {
    RENDER.with(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|(owner, _)| *owner == hwnd)
            .map(|(_, paint)| Rc::clone(paint))
    })
}

pub fn apply_theme(hwnd: Hwnd, theme: Option<Theme>) -> Option<Theme> {
    let next = theme.and_then(Paint::new).map(Rc::new);
    let active = theme.filter(|_| next.is_some());
    let old = RENDER.with(|slot| slot.replace(next.map(|paint| (hwnd, paint))));
    let brush = paint_for(hwnd).map(|paint| paint.background.0);
    // Restore the menu brush before releasing the previous palette.
    if !crate::menu::set_background(hwnd, brush) {
        let rejected = RENDER.with(|slot| slot.replace(old));
        // A failed menu brush update leaves the previous render state live.
        if let Some((_, paint)) = rejected {
            // A partially changed native menu could still reference this brush.
            RETIRED.with(|slot| slot.borrow_mut().push(paint));
        }
        return None;
    }
    redraw(hwnd, active);
    drop(old);
    active
}

pub fn clear_theme(hwnd: Hwnd) {
    RENDER.with(|slot| {
        if slot
            .borrow()
            .as_ref()
            .is_some_and(|(owner, _)| *owner == hwnd)
        {
            slot.replace(None);
        }
    });
    RETIRED.with(|slot| slot.borrow_mut().clear());
}

pub fn is_edit(hwnd: Hwnd) -> bool {
    let mut name = [0u16; 32];
    // SAFETY: The control message supplies a live HWND and writable buffer.
    let len = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
    len > 0 && String::from_utf16_lossy(&name[..len as usize]).eq_ignore_ascii_case("Edit")
}

pub fn name_width(width: i32) -> i32 {
    (width * 2 / 5).clamp(150, 420)
}

pub fn redraw(hwnd: Hwnd, theme: Option<Theme>) {
    let dark = i32::from(theme == Some(Theme::Dark));
    // SAFETY: Live window and four-byte BOOL. Older Windows may reject this
    // optional title-bar attribute; the system title bar then stays unchanged.
    unsafe {
        DwmSetWindowAttribute(hwnd, 20, (&dark as *const i32).cast(), 4);
        RedrawWindow(hwnd, null(), null_mut(), 0x0485);
    }
}

/// # Safety
/// lparam is the live MEASUREITEMSTRUCT supplied by WM_MEASUREITEM.
pub unsafe fn measure(lparam: isize) -> bool {
    if lparam == 0 {
        return false;
    }
    // SAFETY: Win32 supplies the writable structure for this synchronous message.
    let item = unsafe { &mut *(lparam as *mut MeasureItem) };
    match item.control_type {
        1 => {
            let Some((label, top, _)) = crate::menu::label(item.item_data) else {
                return false;
            };
            item.item_height = if top { 24 } else { 28 };
            item.item_width = label.encode_utf16().count() as u32 * 10 + if top { 14 } else { 52 };
        }
        2 | 3 => item.item_height = 26,
        _ => return false,
    }
    true
}

fn list_units(hwnd: Hwnd, index: u32, combo: bool) -> Option<Vec<u16>> {
    if index == u32::MAX {
        return None;
    }
    let (length, read) = if combo {
        (0x0149, 0x0148)
    } else {
        (0x018a, 0x0189)
    };
    // SAFETY: Native string controls copy a string into a buffer sized by the
    // preceding synchronous length query; both calls use the same UI thread.
    unsafe {
        let size = SendMessageW(hwnd, length, index as usize, 0);
        if !(0..=32767).contains(&size) {
            return None;
        }
        let mut units = vec![0u16; size as usize + 1];
        let copied = SendMessageW(hwnd, read, index as usize, units.as_mut_ptr() as isize);
        if copied < 0 || copied > size {
            return None;
        }
        units.truncate(copied as usize);
        Some(units)
    }
}

/// # Safety
/// lparam must be the live DRAWITEMSTRUCT supplied by WM_DRAWITEM.
pub unsafe fn draw_item(paint: Option<&Paint>, lparam: isize) -> bool {
    if lparam == 0 {
        return false;
    }
    // SAFETY: Synchronous native draw message.
    let item = unsafe { &*(lparam as *const DrawItem) };
    if item.control_type == 4 {
        return unsafe { draw_button(paint, lparam) };
    }
    if !matches!(item.control_type, 1..=3) || item.dc.is_null() {
        return false;
    }
    let selected = item.item_state & 0x0001 != 0;
    let disabled = item.item_state & 0x0006 != 0;
    let focused = item.item_state & 0x0010 != 0 && item.item_state & 0x0200 == 0;
    let (background, foreground, border) = unsafe {
        if let Some(p) = paint {
            if selected && !disabled {
                (p.primary.0, colorref(p.palette.on_primary), p.focus.0)
            } else {
                let bg = if item.control_type == 1 {
                    p.background.0
                } else {
                    p.surface.0
                };
                (
                    bg,
                    colorref(if disabled {
                        p.palette.text_muted
                    } else {
                        p.palette.text
                    }),
                    p.border.0,
                )
            }
        } else {
            let bg = if selected {
                13
            } else if item.control_type == 1 {
                4
            } else {
                5
            };
            let fg = if disabled {
                17
            } else if selected {
                14
            } else if item.control_type == 1 {
                7
            } else {
                8
            };
            (GetSysColorBrush(bg), GetSysColor(fg), GetSysColorBrush(8))
        }
    };
    // SAFETY: All drawing uses only the message DC and live brushes. No file
    // access, shell association lookups, or mutable View borrowing in paint.
    unsafe {
        FillRect(item.dc, &item.rect, background);
        let old_mode = SetBkMode(item.dc, 1);
        let old_color = SetTextColor(item.dc, foreground);
        let mut rect = item.rect;
        rect.left += 8;
        rect.right -= 8;
        if item.control_type == 1 {
            if let Some((label, top, popup)) = crate::menu::label(item.item_data) {
                if !top {
                    if item.item_state & 0x0008 != 0 {
                        let mut mark = rect;
                        mark.right = mark.left + 20;
                        DrawTextW(item.dc, wide("✓").as_ptr(), -1, &mut mark, 0x0024);
                    }
                    rect.left += 24;
                    if popup {
                        let mut arrow = rect;
                        arrow.left = arrow.right - 12;
                        DrawTextW(item.dc, wide("›").as_ptr(), -1, &mut arrow, 0x0026);
                        rect.right -= 18;
                    }
                }
                let prefix = if item.item_state & 0x0100 != 0 {
                    0x00100000
                } else {
                    0
                };
                DrawTextW(
                    item.dc,
                    wide(label).as_ptr(),
                    -1,
                    &mut rect,
                    0x0024 | prefix,
                );
            }
        } else if let Some(units) =
            list_units(item.item_window, item.item_id, item.control_type == 3)
        {
            if item.control_type == 2 {
                let path = PathBuf::from(std::ffi::OsString::from_wide(&units));
                let x = rect.left;
                let y = rect.top + 6;
                // Theme-aware paper/folder glyph; type was verified by the
                // backend, not inferred from the extension.
                let mut glyph = Rect {
                    left: x + 2,
                    top: y,
                    right: x + 15,
                    bottom: y + 15,
                };
                if item.item_data == 1 {
                    glyph.top += 4;
                    let tab = Rect {
                        left: x + 2,
                        top: y + 1,
                        right: x + 9,
                        bottom: y + 5,
                    };
                    FillRect(item.dc, &tab, border);
                }
                FrameRect(item.dc, &glyph, border);
                let split = item.rect.left + name_width(item.rect.right - item.rect.left);
                let mut name = Rect {
                    left: x + 25,
                    right: split - 8,
                    ..rect
                };
                let mut location = Rect {
                    left: split + 8,
                    ..rect
                };
                let name_units: Vec<u16> = path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                let location_units: Vec<u16> = path
                    .parent()
                    .unwrap_or(&path)
                    .as_os_str()
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                DrawTextW(item.dc, name_units.as_ptr(), -1, &mut name, 0x8824);
                DrawTextW(item.dc, location_units.as_ptr(), -1, &mut location, 0x8824);
            } else {
                DrawTextW(
                    item.dc,
                    units.as_ptr(),
                    units.len() as i32,
                    &mut rect,
                    0x8824,
                );
            }
        }
        SetTextColor(item.dc, old_color);
        SetBkMode(item.dc, old_mode);
        if focused {
            DrawFocusRect(item.dc, &item.rect);
        }
    }
    true
}

/// # Safety
/// lparam must be the live DRAWITEMSTRUCT supplied by WM_DRAWITEM.
unsafe fn draw_button(paint: Option<&Paint>, lparam: isize) -> bool {
    if lparam == 0 {
        return false;
    }
    // SAFETY: The window procedure calls this only for synchronous WM_DRAWITEM.
    let item = unsafe { &*(lparam as *const DrawItem) };
    if item.control_type != 4 || item.dc.is_null() || item.item_window.is_null() {
        return false;
    }
    let disabled = item.item_state & 0x0004 != 0;
    let pressed = item.item_state & 0x0001 != 0;
    let hot = item.item_state & 0x0040 != 0;
    let focused = item.item_state & 0x0010 != 0 && item.item_state & 0x0200 == 0;
    let label = wide(&get_text(item.item_window));
    let mut rect = item.rect;
    // SAFETY: All DC and window handles come from the current draw message.
    // Native system brushes are borrowed; owned brushes live in Paint.
    unsafe {
        let (background, foreground, border, focus) = if let Some(p) = paint {
            let (brush, text) = if disabled {
                (p.muted.0, p.palette.text_muted)
            } else if pressed {
                (p.primary.0, p.palette.on_primary)
            } else if hot {
                (p.muted.0, p.palette.text)
            } else {
                (p.surface.0, p.palette.text)
            };
            (brush, colorref(text), p.border.0, p.focus.0)
        } else {
            let (bg, fg) = if disabled {
                (15, 17)
            } else if pressed {
                (13, 14)
            } else {
                (15, 18)
            };
            (
                GetSysColorBrush(bg),
                GetSysColor(fg),
                GetSysColorBrush(6),
                GetSysColorBrush(8),
            )
        };
        FillRect(item.dc, &rect, background);
        FrameRect(item.dc, &rect, border);
        let old_mode = SetBkMode(item.dc, 1);
        let old_color = SetTextColor(item.dc, foreground);
        let flags = 0x0025
            | if item.item_state & 0x0100 != 0 {
                0x00100000
            } else {
                0
            };
        DrawTextW(item.dc, label.as_ptr(), -1, &mut rect, flags);
        SetTextColor(item.dc, old_color);
        SetBkMode(item.dc, old_mode);
        if focused {
            rect.left += 3;
            rect.top += 3;
            rect.right -= 3;
            rect.bottom -= 3;
            if rect.right > rect.left && rect.bottom > rect.top {
                FrameRect(item.dc, &rect, focus);
                DrawFocusRect(item.dc, &rect);
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_palette_brushes_and_abi() {
        assert_eq!(colorref(0x123456), 0x563412);
        assert_eq!(std::mem::size_of::<Rect>(), 16);
        assert_eq!(
            std::mem::size_of::<DrawItem>(),
            if cfg!(target_pointer_width = "64") {
                64
            } else {
                48
            }
        );
        assert_eq!(
            std::mem::size_of::<HighContrast>(),
            if cfg!(target_pointer_width = "64") {
                16
            } else {
                12
            }
        );
        for theme in [Theme::Light, Theme::Dark, Theme::Turkuaz] {
            assert!(Paint::new(theme).is_some());
        }
    }

    #[test]
    fn isolated_registry_roundtrip() {
        let key = format!("Software\\TurkuazDesktopSearch-Test-{}", std::process::id());
        let value = Preferences::default().encode();
        let written = write_dword(&key, SETTINGS_VALUE, value);
        let read = read_dword(&key, SETTINGS_VALUE);
        // SAFETY: Deletes only the isolated per-test key, never the real preferences.
        let removed = unsafe { RegDeleteKeyW(current_user(), wide(&key).as_ptr()) };
        assert!(written);
        assert_eq!(
            read.and_then(Preferences::decode),
            Some(Preferences::default())
        );
        assert_eq!(removed, 0);
    }
}

// Test a real GDI paint callback on a memory bitmap, not just color tokens.
#[cfg(test)]
pub fn assert_dark_pixel(draw: impl FnOnce(Handle) -> isize) {
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(dc: Handle) -> Handle;
        fn CreateBitmap(
            width: i32,
            height: i32,
            planes: u32,
            bits: u32,
            data: *const c_void,
        ) -> Handle;
        fn SelectObject(dc: Handle, object: Handle) -> Handle;
        fn GetPixel(dc: Handle, x: i32, y: i32) -> u32;
        fn DeleteDC(dc: Handle) -> i32;
    }
    // SAFETY: Own the temporary bitmap and DC. Restore the previous object
    // before freeing them. The draw callback receives only this live DC.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        assert!(!dc.is_null());
        let bitmap = CreateBitmap(32, 32, 1, 32, null());
        assert!(!bitmap.is_null());
        let previous = SelectObject(dc, bitmap);
        assert!(!previous.is_null());
        let result = draw(dc);
        let pixel = GetPixel(dc, 5, 5);
        SelectObject(dc, previous);
        DeleteObject(bitmap);
        DeleteDC(dc);
        assert_eq!(result, 1);
        assert_eq!(pixel, colorref(Theme::Dark.palette().background));
    }
}
