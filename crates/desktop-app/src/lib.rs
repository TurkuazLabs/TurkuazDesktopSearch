// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/lib.rs
// Amac: Kullanici yetkisinde sinirli klasor taramasi.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05 masaustu adayi.
// Bagimli Oldugu Katman: Search core / Filesystem

//! Scoped, non-privileged folder catalogue. No dependency on the raw NTFS adapter.

#![forbid(unsafe_code)]

use std::fs::{self, File, Metadata};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use turkuaz_search_core::SearchIndex;

pub const ENTRY_LIMIT: usize = 250_000;
pub const RESULT_LIMIT: usize = 200;
const DEPTH_LIMIT: usize = 64;

#[derive(Debug, PartialEq, Eq)]
pub enum ScanError {
    InvalidRoot,
    UnreadableRoot,
    Cancelled,
    Limit,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ScanStats {
    pub indexed: usize,
    pub skipped: usize,
}

pub struct FolderIndex {
    root: PathBuf,
    canonical_root: PathBuf,
    index: SearchIndex,
    stats: ScanStats,
}

fn is_reparse(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn normal_root(root: &Path) -> bool {
    if !root.is_absolute() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        if !matches!(
            root.components().next(),
            Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_))
        ) {
            return false;
        }
        use std::os::windows::ffi::OsStrExt;
        if root.components().any(|part| {
            matches!(part, Component::Normal(name) if name.encode_wide().any(|unit| unit == b':' as u16))
        }) {
            return false;
        }
    }
    !root.components().any(|part| matches!(part, Component::ParentDir))
}

// Reject links/reparse points on every component, including the selected root.
// Paths are checked again during disclosure; this is not an atomic handle walk.
fn no_reparse(path: &Path) -> bool {
    path.ancestors().filter(|p| p.has_root()).all(|p| {
        fs::symlink_metadata(p).is_ok_and(|metadata| !is_reparse(&metadata))
    })
}

fn within(path: &Path, root: &Path) -> bool {
    fs::canonicalize(path).is_ok_and(|actual| actual.starts_with(root))
}

fn cancelled(cancel: &AtomicBool) -> bool {
    cancel.load(Ordering::Relaxed)
}

impl FolderIndex {
    /// Builds a bounded in-memory catalogue only after an explicit root selection.
    /// Cancellation or capacity exhaustion discards the unfinished catalogue.
    // @dev-id TDS-FOLDER-001
    // @purpose Index only an explicitly selected directory with caller permissions.
    // @reason Avoid publishing globally privileged or incomplete metadata.
    // @contract No file content reads, no writes, no reparse traversal.
    pub fn scan(root: &Path, cancel: &AtomicBool) -> Result<Self, ScanError> {
        Self::scan_with_limit(root, cancel, ENTRY_LIMIT)
    }

    fn scan_with_limit(
        root: &Path,
        cancel: &AtomicBool,
        limit: usize,
    ) -> Result<Self, ScanError> {
        if cancelled(cancel) {
            return Err(ScanError::Cancelled);
        }
        if !normal_root(root) || !no_reparse(root) {
            return Err(ScanError::InvalidRoot);
        }
        let canonical_root = fs::canonicalize(root).map_err(|_| ScanError::UnreadableRoot)?;
        let root_entries = fs::read_dir(root).map_err(|_| ScanError::UnreadableRoot)?;
        let mut index = SearchIndex::new();
        let mut stats = ScanStats::default();
        let mut visited = 0;
        // Depth-first traversal bounds the number of live ReadDir handles.
        let mut dirs = vec![root_entries];
        while !dirs.is_empty() {
            if cancelled(cancel) {
                return Err(ScanError::Cancelled);
            }
            let Some(entry) = dirs.last_mut().and_then(Iterator::next) else {
                dirs.pop();
                continue;
            };
            if visited == limit {
                return Err(ScanError::Limit);
            }
            visited += 1;
            let Ok(entry) = entry else {
                stats.skipped += 1;
                continue;
            };
            let path = entry.path();
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                stats.skipped += 1;
                continue;
            };
            if is_reparse(&metadata) || !no_reparse(&path) || !within(&path, &canonical_root) {
                stats.skipped += 1;
                continue;
            }
            if metadata.is_dir() {
                if dirs.len() >= DEPTH_LIMIT {
                    stats.skipped += 1;
                    continue;
                }
                match fs::read_dir(&path) {
                    Ok(children) => dirs.push(children),
                    Err(_) => {
                        stats.skipped += 1;
                        continue;
                    }
                }
            } else if !metadata.is_file() {
                stats.skipped += 1;
                continue;
            }
            if index.insert(path) {
                stats.indexed += 1;
            }
        }
        if cancelled(cancel) {
            return Err(ScanError::Cancelled);
        }
        Ok(Self {
            root: root.to_path_buf(),
            canonical_root,
            index,
            stats,
        })
    }

    pub fn stats(&self) -> &ScanStats {
        &self.stats
    }

    /// Returns at most RESULT_LIMIT paths, rechecking visibility before disclosure.
    /// Never uses the global NTFS metadata catalogue.
    // @dev-id TDS-FOLDER-002
    // @purpose Recheck paths using the same unprivileged identity at query time.
    // @reason Cached filenames can become inaccessible, deleted or redirected.
    // @contract Best-effort current-user check; not an ACL service or atomic security boundary.
    pub fn search(&self, query: &str, cancel: &AtomicBool) -> Vec<PathBuf> {
        if !no_reparse(&self.root)
            || fs::canonicalize(&self.root).ok().as_ref() != Some(&self.canonical_root)
        {
            return Vec::new();
        }
        let paths = self.index.search_where(query, RESULT_LIMIT, |path| {
            !cancelled(cancel) && self.visible(path)
        });
        if cancelled(cancel) {
            return Vec::new();
        }
        paths.into_iter().map(Path::to_path_buf).collect()
    }

    fn visible(&self, path: &Path) -> bool {
        if !path.starts_with(&self.root)
            || !no_reparse(path)
            || !within(path, &self.canonical_root)
        {
            return false;
        }
        let Some(parent) = path.parent() else {
            return false;
        };
        // Require directory-list access from the selected root through the parent.
        if parent
            .ancestors()
            .take_while(|p| p.starts_with(&self.root))
            .any(|dir| fs::read_dir(dir).is_err())
        {
            return false;
        }
        let Ok(metadata) = fs::symlink_metadata(path) else {
            return false;
        };
        if is_reparse(&metadata) {
            return false;
        }
        if metadata.is_dir() {
            fs::read_dir(path).is_ok()
        } else {
            metadata.is_file() && File::open(path).is_ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "tds-fixture-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn scoped_results_recheck_deleted_paths() {
        let fixture = Fixture::new();
        let nested = fixture.0.join("nested");
        fs::create_dir(&nested).unwrap();
        let path = nested.join("Sample.TXT");
        fs::write(&path, b"fixture").unwrap();
        let cancel = AtomicBool::new(false);
        let index = FolderIndex::scan(&fixture.0, &cancel).unwrap();
        assert_eq!(index.stats().indexed, 2);
        assert_eq!(index.search("sample", &cancel), vec![path.clone()]);
        fs::remove_file(&path).unwrap();
        assert!(index.search("sample", &cancel).is_empty());
        assert!(index.search("", &cancel).is_empty());
    }

    #[test]
    fn cancellation_and_limit_discard_catalogue() {
        let fixture = Fixture::new();
        fs::write(fixture.0.join("sample"), b"fixture").unwrap();
        assert!(matches!(
            FolderIndex::scan(&fixture.0, &AtomicBool::new(true)),
            Err(ScanError::Cancelled)
        ));
        assert!(matches!(
            FolderIndex::scan_with_limit(&fixture.0, &AtomicBool::new(false), 0),
            Err(ScanError::Limit)
        ));
    }

    #[test]
    fn rejects_relative_and_parent_paths() {
        assert!(!normal_root(Path::new("relative")));
        let fixture = Fixture::new();
        assert!(!normal_root(&fixture.0.join("..")));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_root_and_skips_linked_subtree() {
        use std::os::unix::fs::symlink;
        let fixture = Fixture::new();
        let outside = Fixture::new();
        fs::write(outside.0.join("secret-fixture.txt"), b"fixture").unwrap();
        let link = fixture.0.join("link");
        symlink(&outside.0, &link).unwrap();
        let cancel = AtomicBool::new(false);
        assert!(matches!(
            FolderIndex::scan(&link, &cancel),
            Err(ScanError::InvalidRoot)
        ));
        let index = FolderIndex::scan(&fixture.0, &cancel).unwrap();
        assert_eq!(index.stats().skipped, 1);
        assert!(index.search("secret", &cancel).is_empty());
    }
}
