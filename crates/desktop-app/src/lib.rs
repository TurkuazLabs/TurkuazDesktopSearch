// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/lib.rs
// Amac: Kullanici yetkisinde sinirli klasor taramasi.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05 masaustu adayi.
// Bagimli Oldugu Katman: Search core / Filesystem

//! Scoped, non-privileged folder catalogue. No dependency on the raw NTFS adapter.

#![forbid(unsafe_code)]

mod access;
mod changes;
mod results;
mod snapshot;
pub mod theme;
pub use changes::{decode_notifications, ChangeError, DirtyBatch, MAX_CHANGES, NOTIFY_BYTES};
pub use results::{
    DisplayRow, EntryFilter, EntryKind, ScopedSearchResults, SearchError, SearchRequest,
};
pub use snapshot::{SnapshotBinding, SnapshotError, MAX_SNAPSHOT_BYTES};
pub use turkuaz_search_core::CaseMode;

use std::fs::{self, Metadata};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use turkuaz_search_core::{MatchVisit, RelativePathError, RelativePaths, SearchIndex};

pub const ENTRY_LIMIT: usize = 250_000;
pub const RESULT_LIMIT: usize = 200;
pub const QUERY_LIMIT: usize = turkuaz_search_core::MAX_QUERY_UNITS;
const CANDIDATE_LIMIT: usize = 1024;
const RESULT_UNIT_LIMIT: usize = 256 * 1024;
const DEPTH_LIMIT: usize = 64;

#[derive(Debug, PartialEq, Eq)]
pub enum ScanError {
    InvalidRoot,
    NetworkDisabled,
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
    cached: bool,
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

/// Lexical classification only. Never contacts a drive or server.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RootShape {
    Disk,
    Network,
}

pub fn root_shape(root: &Path) -> Option<RootShape> {
    if !root.is_absolute()
        || root
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return None;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use std::path::Prefix;
        use turkuaz_search_core::valid_windows_component;

        let valid = |name: &std::ffi::OsStr| {
            valid_windows_component(&name.encode_wide().collect::<Vec<_>>())
        };
        let Component::Prefix(prefix) = root.components().next()? else {
            return None;
        };
        let shape = match prefix.kind() {
            Prefix::Disk(_) => RootShape::Disk,
            Prefix::UNC(server, share)
                if valid(server)
                    && valid(share)
                    && !["IPC$", "PIPE", "MAILSLOT"]
                        .iter()
                        .any(|name| share.eq_ignore_ascii_case(std::ffi::OsStr::new(name))) =>
            {
                RootShape::Network
            }
            _ => return None,
        };
        if root
            .components()
            .any(|part| matches!(part, Component::Normal(name) if !valid(name)))
        {
            return None;
        }
        Some(shape)
    }
    #[cfg(not(windows))]
    {
        Some(RootShape::Disk)
    }
}

fn normal_root(root: &Path) -> bool {
    root_shape(root).is_some()
}

/// Inspect ordinary ancestors before the leaf, stopping at the first failure.
/// The caller must separately admit the selected source and canonical scope.
// @dev-id TDS-FOLDER-003
// @purpose Refuse to inspect a known redirected descendant through a link.
// @reason Leaf-first checks can touch an unintended target before rejecting it.
// @contract Best-effort path checks, not an atomic handle-relative walk.
pub fn plain_path_metadata(path: &Path) -> std::io::Result<Metadata> {
    use std::io::{Error, ErrorKind};
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(Error::from(ErrorKind::InvalidInput));
    }
    let ancestors: Vec<_> = path.ancestors().filter(|p| p.has_root()).collect();
    for ancestor in ancestors.into_iter().rev() {
        let metadata = fs::symlink_metadata(ancestor)?;
        if is_reparse(&metadata) {
            return Err(Error::from(ErrorKind::PermissionDenied));
        }
        if ancestor == path {
            return Ok(metadata);
        }
        if !metadata.is_dir() {
            return Err(Error::from(ErrorKind::InvalidInput));
        }
    }
    Err(Error::from(ErrorKind::InvalidInput))
}

fn no_reparse(path: &Path) -> bool {
    plain_path_metadata(path).is_ok()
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

    /// The desktop worker admits network scopes only after explicit opt-in.
    pub fn scan_network(root: &Path, cancel: &AtomicBool) -> Result<Self, ScanError> {
        Self::scan_admitted(root, cancel, ENTRY_LIMIT, true)
    }

    fn scan_with_limit(root: &Path, cancel: &AtomicBool, limit: usize) -> Result<Self, ScanError> {
        Self::scan_admitted(root, cancel, limit, false)
    }

    fn scan_admitted(
        root: &Path,
        cancel: &AtomicBool,
        limit: usize,
        allow_network: bool,
    ) -> Result<Self, ScanError> {
        if cancelled(cancel) {
            return Err(ScanError::Cancelled);
        }
        match root_shape(root) {
            None => return Err(ScanError::InvalidRoot),
            Some(RootShape::Network) if !allow_network => return Err(ScanError::NetworkDisabled),
            _ => {}
        }
        if !no_reparse(root) {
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
            if !access::admitted_name(&entry.file_name()) {
                stats.skipped += 1;
                continue;
            }
            let path = entry.path();
            let Ok(metadata) = plain_path_metadata(&path) else {
                stats.skipped += 1;
                continue;
            };
            if !within(&path, &canonical_root) {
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
        if !no_reparse(root) || fs::canonicalize(root).ok().as_ref() != Some(&canonical_root) {
            return Err(ScanError::UnreadableRoot);
        }
        if cancelled(cancel) {
            return Err(ScanError::Cancelled);
        }
        Ok(Self {
            root: root.to_path_buf(),
            canonical_root,
            index,
            stats,
            cached: false,
        })
    }

    /// Builds a bounded, memory-only general-search candidate for one local root.
    /// Unlike a selected-folder scan, capacity exhaustion returns an explicitly
    /// partial catalogue rather than discarding results from the entire drive.
    /// The Windows caller must admit and verify the fixed-drive session before
    /// and after this operation. No raw volume access or persistence.
    // @dev-id TDS-GENERAL-001
    // @purpose Breadth-first candidate enumeration from the user's local roots.
    // @contract All disclosure still passes search_request's current-user checks.
    pub fn scan_general(
        root: &Path,
        cancel: &AtomicBool,
        max_entries: usize,
        max_path_bytes: usize,
        progress: &AtomicUsize,
    ) -> Result<(Self, bool), ScanError> {
        use std::collections::VecDeque;
        const MAX_FRONTIER: usize = 16_384;
        const MAX_FRONTIER_BYTES: usize = 8 * 1024 * 1024;
        if cancelled(cancel) {
            return Err(ScanError::Cancelled);
        }
        if root_shape(root) != Some(RootShape::Disk)
            || !no_reparse(root)
            || max_entries == 0
            || max_entries > 1_000_000
            || max_path_bytes == 0
            || max_path_bytes > 128 * 1024 * 1024
        {
            return Err(ScanError::InvalidRoot);
        }
        let canonical_root = fs::canonicalize(root).map_err(|_| ScanError::UnreadableRoot)?;
        let mut dirs = VecDeque::from([(root.to_path_buf(), 0usize)]);
        let mut queued_bytes = root.as_os_str().len();
        let mut used_bytes = 0usize;
        let mut visited = 0usize;
        let mut stats = ScanStats::default();
        let mut index = SearchIndex::new();
        let mut partial = false;

        // One directory handle at a time. Ordinary ancestor and canonical
        // checks precede directory traversal; enumerated names are candidates
        // only, not authorized results. Breadth first avoids descending into
        // one huge subtree before inspecting other top-level folders.
        'scan: while let Some((dir, depth)) = dirs.pop_front() {
            queued_bytes -= dir.as_os_str().len();
            if cancelled(cancel) {
                return Err(ScanError::Cancelled);
            }
            if !no_reparse(&dir) || !within(&dir, &canonical_root) {
                if depth == 0 {
                    return Err(ScanError::UnreadableRoot);
                }
                partial = true;
                stats.skipped += 1;
                continue;
            }
            let entries = match fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(_) if depth == 0 => return Err(ScanError::UnreadableRoot),
                Err(_) => {
                    stats.skipped += 1;
                    partial = true;
                    continue;
                }
            };
            for entry in entries {
                if cancelled(cancel) {
                    return Err(ScanError::Cancelled);
                }
                if visited == max_entries {
                    partial = true;
                    break 'scan;
                }
                visited += 1;
                progress.fetch_add(1, Ordering::Relaxed);
                let Ok(entry) = entry else {
                    stats.skipped += 1;
                    partial = true;
                    continue;
                };
                if !access::admitted_name(&entry.file_name()) {
                    stats.skipped += 1;
                    partial = true;
                    continue;
                }
                let Ok(metadata) = entry.metadata() else {
                    stats.skipped += 1;
                    partial = true;
                    continue;
                };
                if is_reparse(&metadata) || (!metadata.is_file() && !metadata.is_dir()) {
                    stats.skipped += 1;
                    partial = true;
                    continue;
                }
                let path = entry.path();
                let bytes = path.as_os_str().len();
                if bytes > max_path_bytes.saturating_sub(used_bytes) {
                    partial = true;
                    break 'scan;
                }
                if metadata.is_dir() {
                    if depth + 1 >= DEPTH_LIMIT
                        || dirs.len() >= MAX_FRONTIER
                        || bytes > MAX_FRONTIER_BYTES.saturating_sub(queued_bytes)
                    {
                        partial = true;
                        stats.skipped += 1;
                    } else {
                        queued_bytes += bytes;
                        dirs.push_back((path.clone(), depth + 1));
                    }
                }
                if index.insert(path) {
                    used_bytes += bytes;
                    stats.indexed += 1;
                }
            }
        }
        if cancelled(cancel) {
            return Err(ScanError::Cancelled);
        }
        if !no_reparse(root) || fs::canonicalize(root).ok().as_ref() != Some(&canonical_root) {
            return Err(ScanError::UnreadableRoot);
        }
        if cancelled(cancel) {
            return Err(ScanError::Cancelled);
        }
        Ok((
            Self {
                root: root.to_path_buf(),
                canonical_root,
                index,
                stats,
                cached: false,
            },
            partial,
        ))
    }

    /// Restored candidates can omit new paths; do not describe them as a live scan.
    pub fn is_cached(&self) -> bool {
        self.cached
    }

    pub fn stats(&self) -> &ScanStats {
        &self.stats
    }

    /// The exact explicitly selected root of this catalogue.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Return a request-scoped batch using the shared relative result contract.
    /// This is still the unprivileged folder backend, not raw NTFS access.
    // @dev-id TDS-FOLDER-002
    // @purpose Recheck paths using the same unprivileged identity at query time.
    // @reason Cached filenames can become inaccessible, deleted or redirected.
    // @contract Best-effort current-user check; not an ACL service or atomic security boundary.
    pub fn search_batch(
        &self,
        query: &str,
        cancel: &AtomicBool,
    ) -> Result<ScopedSearchResults, SearchError> {
        self.search_request(&SearchRequest::literal(query), cancel)
    }

    /// Execute the compiled name query under the current user and bind its
    /// result to all request options. Type is decided using current metadata.
    pub fn search_request(
        &self,
        request: &SearchRequest,
        cancel: &AtomicBool,
    ) -> Result<ScopedSearchResults, SearchError> {
        if cancelled(cancel) {
            return Err(SearchError::Cancelled);
        }
        let (query, kind) = request.compile()?;
        if !no_reparse(&self.root)
            || fs::canonicalize(&self.root).ok().as_ref() != Some(&self.canonical_root)
        {
            return Err(SearchError::Unavailable);
        }
        let mut paths = RelativePaths::default();
        let mut kinds = Vec::new();
        let mut examined = 0;
        let mut failed = false;
        let outcome = self.index.visit_query(
            &query,
            || cancelled(cancel),
            |path| {
                if cancelled(cancel) {
                    return false;
                }
                examined += 1;
                if let Some(relative) = results::relative_units(&self.root, path) {
                    if let Some(entry_kind) = self.visible(path, kind) {
                        if relative.len() > RESULT_UNIT_LIMIT - paths.total_units() {
                            return false;
                        }
                        match paths.try_push(relative) {
                            Ok(()) => kinds.push(entry_kind),
                            Err(RelativePathError::InvalidPath) => {}
                            Err(RelativePathError::Limit) => return false,
                            Err(RelativePathError::Allocation) => {
                                failed = true;
                                return false;
                            }
                        }
                    }
                }
                examined < CANDIDATE_LIMIT && paths.paths().len() < request.row_limit
            },
        );
        if cancelled(cancel) || outcome == MatchVisit::Cancelled {
            return Err(SearchError::Cancelled);
        }
        if failed
            || !no_reparse(&self.root)
            || fs::canonicalize(&self.root).ok().as_ref() != Some(&self.canonical_root)
        {
            return Err(SearchError::Unavailable);
        }
        Ok(ScopedSearchResults::new(
            self.root.clone(),
            request.clone(),
            paths,
            kinds,
            outcome == MatchVisit::Stopped,
        ))
    }

    /// Compatibility wrapper returning only the displayed paths of a valid batch.
    pub fn search(&self, query: &str, cancel: &AtomicBool) -> Vec<PathBuf> {
        self.search_batch(query, cancel)
            .ok()
            .and_then(|batch| batch.display_for(&self.root, query))
            .unwrap_or_default()
    }

    fn visible(&self, path: &Path, kind: EntryFilter) -> Option<EntryKind> {
        if !no_reparse(&self.root)
            || fs::canonicalize(&self.root).ok().as_ref() != Some(&self.canonical_root)
        {
            return None;
        }
        let entry = access::authorized_kind(&self.root, path, kind)?;
        (no_reparse(path) && within(path, &self.canonical_root)).then_some(entry)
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
    fn directory_probe_checks_scope_and_current_type() {
        let fixture = Fixture::new();
        let outside = Fixture::new();
        let folder = fixture.0.join("nested");
        fs::create_dir(&folder).unwrap();
        let probe = |path: &Path| access::authorized_kind(&fixture.0, path, EntryFilter::Folders);
        assert_eq!(probe(&folder), Some(EntryKind::Folder));
        assert_eq!(probe(&outside.0), None);
        fs::remove_dir(&folder).unwrap();
        fs::write(&folder, b"fixture").unwrap();
        assert_eq!(probe(&folder), None);
    }

    #[cfg(any(windows, unix))]
    #[test]
    fn directory_probe_rejects_link_at_leaf_and_parent() {
        let fixture = Fixture::new();
        let target = Fixture::new();
        let link = fixture.0.join("alias");
        fs::write(target.0.join("entry.txt"), b"fixture").unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(&target.0, &link).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target.0, &link).unwrap();
        let probe = |path: &Path| access::authorized_kind(&fixture.0, path, EntryFilter::Any);
        assert_eq!(probe(&link), None);
        assert_eq!(probe(&link.join("entry.txt")), None);
    }

    #[test]
    fn read_probe_requires_an_existing_regular_file() {
        let fixture = Fixture::new();
        let file = fixture.0.join("probe.txt");
        assert!(!access::readable_file(&fixture.0));
        assert!(!access::readable_file(&file));
        fs::write(&file, b"fixture").unwrap();
        assert!(access::readable_file(&file));
        fs::remove_file(&file).unwrap();
        assert!(!access::readable_file(&file));
    }

    #[cfg(windows)]
    #[test]
    fn read_probe_rejects_link_to_readable_file() {
        let fixture = Fixture::new();
        let target = fixture.0.join("target.txt");
        let link = fixture.0.join("link.txt");
        fs::write(&target, b"fixture").unwrap();
        assert!(access::readable_file(&target));
        std::os::windows::fs::symlink_file(&target, &link).unwrap();
        assert!(!access::readable_file(&link));
    }

    #[cfg(unix)]
    #[test]
    fn ambiguous_entries_never_enter_either_catalogue() {
        let fixture = Fixture::new();
        let denied = fixture.0.join("NUL.txt");
        fs::create_dir(&denied).unwrap();
        fs::write(denied.join("hidden.txt"), b"fixture").unwrap();
        fs::write(fixture.0.join("file:stream"), b"fixture").unwrap();
        fs::write(fixture.0.join("ordinary.txt"), b"fixture").unwrap();
        let cancel = AtomicBool::new(false);
        let progress = AtomicUsize::new(0);
        let scoped = FolderIndex::scan(&fixture.0, &cancel).unwrap();
        let (general, partial) =
            FolderIndex::scan_general(&fixture.0, &cancel, 10, 4096, &progress).unwrap();
        assert!(partial);
        assert_eq!(progress.load(Ordering::Relaxed), 3);
        for index in [scoped, general] {
            assert_eq!(index.stats().indexed, 1);
            assert_eq!(index.stats().skipped, 2);
            assert_eq!(index.search("ordinary", &cancel).len(), 1);
        }
    }

    #[test]
    fn plain_metadata_checks_root_and_regular_leaf() {
        let fixture = Fixture::new();
        let file = fixture.0.join("fixture.txt");
        fs::write(&file, b"fixture").unwrap();
        assert!(plain_path_metadata(&fixture.0).unwrap().is_dir());
        assert!(plain_path_metadata(&file).unwrap().is_file());
        assert!(plain_path_metadata(&file.join("child")).is_err());
        assert!(plain_path_metadata(Path::new("relative")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn redirected_missing_descendant_is_rejected_at_ancestor() {
        let fixture = Fixture::new();
        let outside = Fixture::new();
        let link = fixture.0.join("linked");
        std::os::unix::fs::symlink(&outside.0, &link).unwrap();
        // A leaf-first metadata probe reports NotFound on this missing leaf.
        // The ordinary-ancestor check must reject the link itself first.
        let error = plain_path_metadata(&link.join("missing.txt")).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn general_scan_publishes_partial_budget_and_rechecks_paths() {
        let fixture = Fixture::new();
        let first = fixture.0.join("one.txt");
        let second = fixture.0.join("two.txt");
        fs::write(&first, b"fixture").unwrap();
        fs::write(&second, b"fixture").unwrap();
        let cancel = AtomicBool::new(false);
        let progress = AtomicUsize::new(0);
        let (partial_index, partial) =
            FolderIndex::scan_general(&fixture.0, &cancel, 1, 4096, &progress).unwrap();
        assert!(partial);
        assert_eq!(partial_index.stats().indexed, 1);
        assert_eq!(progress.load(Ordering::Relaxed), 1);
        let (index, partial) =
            FolderIndex::scan_general(&fixture.0, &cancel, 10, 4096, &progress).unwrap();
        assert!(!partial);
        assert_eq!(index.search("txt", &cancel).len(), 2);
        fs::remove_file(&first).unwrap();
        assert_eq!(index.search("txt", &cancel), vec![second]);
        let (empty, partial) =
            FolderIndex::scan_general(&fixture.0, &cancel, 10, 1, &progress).unwrap();
        assert!(partial);
        assert_eq!(empty.stats().indexed, 0);
        cancel.store(true, Ordering::Relaxed);
        assert!(matches!(
            FolderIndex::scan_general(&fixture.0, &cancel, 10, 4096, &progress),
            Err(ScanError::Cancelled)
        ));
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
    fn scoped_batch_rejects_stale_root_and_query_and_roundtrips_unicode() {
        let fixture = Fixture::new();
        let nested = fixture.0.join("örnek");
        fs::create_dir(&nested).unwrap();
        let file = nested.join("ÇÖZÜM.txt");
        fs::write(&file, b"fixture").unwrap();
        let cancel = AtomicBool::new(false);
        let index = FolderIndex::scan(&fixture.0, &cancel).unwrap();
        let batch = index.search_batch("çözüm", &cancel).unwrap();
        assert_eq!(
            batch.relative_paths(),
            &["örnek\\ÇÖZÜM.txt".encode_utf16().collect::<Vec<_>>()]
        );
        assert_eq!(batch.display_for(index.root(), "çözüm"), Some(vec![file]));
        assert!(batch.display_for(&nested, "çözüm").is_none());
        assert!(batch.display_for(index.root(), "old").is_none());
        assert_eq!(
            index.search_batch("çözüm", &AtomicBool::new(true)).err(),
            Some(SearchError::Cancelled)
        );
        assert_eq!(
            index
                .search_batch(&"a".repeat(QUERY_LIMIT + 1), &cancel)
                .err(),
            Some(SearchError::InvalidQuery)
        );
    }

    #[test]
    fn candidate_budget_does_not_expose_unreadable_paths() {
        let fixture = Fixture::new();
        let path = fixture.0.join("allowed.txt");
        fs::write(&path, b"fixture").unwrap();
        let cancel = AtomicBool::new(false);
        let mut index = FolderIndex::scan(&fixture.0, &cancel).unwrap();
        // Synthetic stale index entries: denied/missing candidates are counted
        // against work, never returned, and cannot consume a visible row.
        index.index = SearchIndex::new();
        for _ in 0..CANDIDATE_LIMIT {
            index.index.insert(fixture.0.join("missing.txt"));
        }
        index.index.insert(path.clone());
        assert!(index.search("txt", &cancel).is_empty());
        index.index = SearchIndex::new();
        index.index.insert(fixture.0.join("missing.txt"));
        index.index.insert(path.clone());
        assert_eq!(index.search("txt", &cancel), vec![path]);
    }

    #[test]
    fn batch_rechecks_scope_availability() {
        let fixture = Fixture::new();
        let root = fixture.0.join("nested");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("sample.txt"), b"fixture").unwrap();
        let cancel = AtomicBool::new(false);
        let index = FolderIndex::scan(&root, &cancel).unwrap();
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            index.search_batch("sample", &cancel).err(),
            Some(SearchError::Unavailable)
        );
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
    #[test]
    fn advanced_extension_filters_only_current_regular_files() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let file = root.join("Fatura 2026.PDF");
        let folder = root.join("Fatura 2026 klasor.pdf");
        fs::write(&file, b"fixture").unwrap();
        fs::create_dir(&folder).unwrap();
        fs::write(root.join("Fatura 2025.xlsx"), b"fixture").unwrap();
        let cancel = AtomicBool::new(false);
        let index = FolderIndex::scan(root, &cancel).unwrap();
        let request = SearchRequest::new(
            "2026 fatura ext:pdf,xlsx",
            EntryFilter::Any,
            CaseMode::Unicode,
        );
        let batch = index.search_request(&request, &cancel).unwrap();
        assert_eq!(
            batch.display_for_request(root, &request),
            Some(vec![file.clone()])
        );
        assert!(!batch.is_limited());
        let ambiguous = SearchRequest::new("ext:pdf", EntryFilter::Folders, CaseMode::Unicode);
        assert!(matches!(
            index.search_request(&ambiguous, &cancel),
            Err(SearchError::InvalidQuery)
        ));
        // A saved candidate may change type after indexing. Do not infer type
        // from its extension or previous catalogue metadata.
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        let batch = index.search_request(&request, &cancel).unwrap();
        assert!(batch
            .display_for_request(root, &request)
            .unwrap()
            .is_empty());
        fs::remove_dir(&folder).unwrap();
        fs::write(&folder, b"fixture").unwrap();
        let batch = index.search_request(&request, &cancel).unwrap();
        assert_eq!(
            batch.display_for_request(root, &request),
            Some(vec![folder])
        );
    }

    #[test]
    fn type_only_query_and_filter_bound_results() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let file = root.join("İSTANBUL.txt");
        let dir = root.join("İSTANBUL");
        fs::write(&file, b"fixture").unwrap();
        fs::create_dir(&dir).unwrap();
        let cancel = AtomicBool::new(false);
        let index = FolderIndex::scan(root, &cancel).unwrap();
        let request = SearchRequest::new("istanbul", EntryFilter::Files, CaseMode::Turkish);
        let batch = index.search_request(&request, &cancel).unwrap();
        assert_eq!(batch.display_for_request(root, &request), Some(vec![file]));
        for other in [
            SearchRequest::new("istanbul", EntryFilter::Folders, CaseMode::Turkish),
            SearchRequest::new("istanbul", EntryFilter::Files, CaseMode::Unicode),
            SearchRequest::new("istanbul ", EntryFilter::Files, CaseMode::Turkish),
        ] {
            assert!(batch.display_for_request(root, &other).is_none());
        }
        assert!(batch.display_for(root, "istanbul").is_none());
        let only_folders = SearchRequest::new("", EntryFilter::Folders, CaseMode::Unicode);
        let batch = index.search_request(&only_folders, &cancel).unwrap();
        assert_eq!(
            batch.display_for_request(root, &only_folders),
            Some(vec![dir])
        );
        let empty = SearchRequest::new(" ", EntryFilter::Any, CaseMode::Unicode);
        assert!(index
            .search_request(&empty, &cancel)
            .unwrap()
            .relative_paths()
            .is_empty());
    }

    #[test]
    fn remaining_rows_count_only_authorized_matches_and_bind_the_batch() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let cancel = AtomicBool::new(false);
        let mut index = FolderIndex::scan(root, &cancel).unwrap();
        index.index.insert(root.join("sample-missing.txt"));
        for name in ["sample-a.txt", "sample-b.txt"] {
            let path = root.join(name);
            fs::write(&path, b"fixture").unwrap();
            index.index.insert(path);
        }
        let request = SearchRequest::literal("sample");
        assert!(request.remaining_rows(RESULT_LIMIT).is_none());
        assert!(request.remaining_rows(usize::MAX).is_none());
        let one = request.remaining_rows(RESULT_LIMIT - 1).unwrap();
        assert!(one.remaining_rows(1).is_none());
        let batch = index.search_request(&one, &cancel).unwrap();
        assert!(batch.is_limited());
        assert_eq!(batch.relative_paths().len(), 1);
        assert!(batch.display_for_request(root, &request).is_none());
        assert!(batch.display_for_request(root, &one).is_some());
        assert_eq!(index.search("sample", &cancel).len(), 2);
    }

    #[test]
    fn advanced_request_preserves_legacy_literal_behavior_and_reports_limit() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let file = root.join("2026-rapor.txt");
        fs::write(&file, b"fixture").unwrap();
        let cancel = AtomicBool::new(false);
        let mut index = FolderIndex::scan(root, &cancel).unwrap();
        assert!(index.search("rapor 2026", &cancel).is_empty());
        let request = SearchRequest::new("rapor 2026", EntryFilter::Any, CaseMode::Unicode);
        assert_eq!(
            index
                .search_request(&request, &cancel)
                .unwrap()
                .display_for_request(root, &request),
            Some(vec![file.clone()])
        );
        index.index = SearchIndex::new();
        for _ in 0..CANDIDATE_LIMIT {
            index.index.insert(root.join("missing-2026-rapor.txt"));
        }
        index.index.insert(file);
        let batch = index.search_request(&request, &cancel).unwrap();
        assert!(batch.is_limited());
        assert!(batch.relative_paths().is_empty());
        assert!(matches!(
            index.search_request(&request, &AtomicBool::new(true)),
            Err(SearchError::Cancelled)
        ));
    }
}

#[cfg(all(test, windows))]
mod root_shape_tests {
    use super::*;

    #[test]
    fn ordinary_unc_requires_explicit_admission_without_access() {
        let unc = Path::new(r"\\example.invalid\documents\reports");
        assert_eq!(root_shape(unc), Some(RootShape::Network));
        assert_eq!(
            FolderIndex::scan(unc, &AtomicBool::new(false)).err(),
            Some(ScanError::NetworkDisabled)
        );
    }

    #[test]
    fn device_namespaces_special_shares_and_traversal_are_rejected() {
        for raw in [
            r"\\.\C:\",
            r"\\?\UNC\example.invalid\documents",
            r"\\example.invalid\IPC$",
            r"\\example.invalid\pipe",
            r"\\example.invalid\documents\..\other",
            r"\\example.invalid\documents\file:stream",
            r"\\example.invalid\documents\.. ",
            r"\\example.invalid\documents\folder.",
            r"C:relative",
            r"C:\file:stream",
        ] {
            assert_eq!(root_shape(Path::new(raw)), None, "{raw}");
        }
        assert_eq!(
            root_shape(Path::new(r"E:\documents")),
            Some(RootShape::Disk)
        );
    }
}
