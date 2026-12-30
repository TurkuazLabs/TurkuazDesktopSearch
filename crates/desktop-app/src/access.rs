// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/access.rs
// Amac: Dizin girdilerini ve sonuc dosyasi erisimini dogrular.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.15 ad kabul ve salt okunur dosya denetimi.
// Bagimli Oldugu Katman: Filesystem | Search Core

use super::{is_reparse, EntryFilter, EntryKind};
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

#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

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
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    options
        .open(path)
        .and_then(|file| file.metadata())
        .is_ok_and(|meta| meta.is_file() && !is_reparse(&meta))
}

// @dev-id TDS-SEC-017
// @purpose Verify directory-list permission without enumerating children on Windows.
// @contract Inspect the opened directory, rejecting substituted files and links.
#[cfg(windows)]
fn listable(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_LIST_DIRECTORY: u32 = 0x0001;
    const FILE_READ_ATTRIBUTES: u32 = 0x0080;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    OpenOptions::new()
        .read(true)
        .access_mode(FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .and_then(|directory| directory.metadata())
        .is_ok_and(|meta| meta.is_dir() && !is_reparse(&meta))
}

#[cfg(not(windows))]
fn listable(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir() && !is_reparse(&meta))
        && std::fs::read_dir(path).is_ok()
}

// @dev-id TDS-SEC-018
// @purpose Stop at the first inaccessible directory before probing any child.
// @contract Caller has already validated relative syntax and session root.
pub(super) fn authorized_kind(root: &Path, path: &Path, filter: EntryFilter) -> Option<EntryKind> {
    let parent = path.parent()?.strip_prefix(root).ok()?;
    let mut directory = root.to_path_buf();
    if !listable(&directory) {
        return None;
    }
    for component in parent.components() {
        let std::path::Component::Normal(name) = component else {
            return None;
        };
        directory.push(name);
        if !listable(&directory) {
            return None;
        }
    }
    let meta = std::fs::symlink_metadata(path).ok()?;
    if is_reparse(&meta) {
        return None;
    }
    if meta.is_dir() && filter != EntryFilter::Files && listable(path) {
        Some(EntryKind::Folder)
    } else if meta.is_file() && filter != EntryFilter::Folders && readable_file(path) {
        Some(EntryKind::File)
    } else {
        None
    }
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
