// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/access.rs
// Amac: Dizin girdilerini ve sonuc dosyasi erisimini dogrular.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.15 ad kabul ve salt okunur dosya denetimi.
// Bagimli Oldugu Katman: Filesystem | Search Core

use super::is_reparse;
use std::ffi::OsStr;
use std::fs::OpenOptions;
use std::path::Path;
use turkuaz_search_core::{valid_windows_component, MAX_COMPONENT_UNITS};

// @dev-id TDS-SEC-015
// @purpose Reject ambiguous directory entries before path-based I/O.
// @contract Input is the single leaf returned by DirEntry::file_name.
pub(super) fn admitted_name(name: &OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    let mut units = [0; MAX_COMPONENT_UNITS];
    let mut length = 0;
    for unit in name.encode_utf16() {
        if length == units.len() {
            return false;
        }
        units[length] = unit;
        length += 1;
    }
    valid_windows_component(&units[..length])
}

// @dev-id TDS-SEC-016
// @purpose Preserve read authorization without reading file content.
// @contract Windows opens the final entry itself and checks handle metadata.
// Ancestor checks remain separate and cannot prevent all rename races.
pub(super) fn readable_file(path: &Path) -> bool {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    options
        .open(path)
        .and_then(|file| file.metadata())
        .is_ok_and(|meta| meta.is_file() && !is_reparse(&meta))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_entry_policy_matches_windows_result_contract() {
        for name in ["NUL.txt", "aux", "COM¹", "file:stream", "a.", "a ", ".."] {
            assert!(!admitted_name(OsStr::new(name)));
        }
        for name in ["Çözüm.xlsx", "a b", "nulled.txt", ".gitignore"] {
            assert!(admitted_name(OsStr::new(name)));
        }
    }
}
