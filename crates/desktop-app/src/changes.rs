// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/changes.rs
// Amac: Sinirli klasor bildirimlerini dogrular ve etkilenen dizinleri uzlastirir.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.06c; tam disk taramasi veya yetki karari degildir.
// Bagimli Oldugu Katman: Folder Catalogue | Search Core

use super::{
    cancelled, is_reparse, no_reparse, results, FolderIndex, ScanStats, DEPTH_LIMIT, ENTRY_LIMIT,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use turkuaz_search_core::{valid_relative_path, SearchIndex};

pub const MAX_CHANGES: usize = 256;
const MAX_CHANGE_UNITS: usize = 256 * 1024;
pub const NOTIFY_BYTES: usize = 64 * 1024;
const MAX_VISITED: usize = 25_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChangeError {
    Cancelled,
    RefreshRequired,
}

type ChangeResult<T> = Result<T, ChangeError>;

#[derive(Default)]
pub struct DirtyBatch {
    paths: BTreeSet<Vec<u16>>,
    units: usize,
}

impl DirtyBatch {
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    pub fn insert(&mut self, path: Vec<u16>) -> ChangeResult<()> {
        if !valid_relative_path(&path) {
            return Err(ChangeError::RefreshRequired);
        }
        if self.paths.contains(&path) {
            return Ok(());
        }
        if self.paths.len() == MAX_CHANGES || path.len() > MAX_CHANGE_UNITS - self.units {
            return Err(ChangeError::RefreshRequired);
        }
        self.units += path.len();
        self.paths.insert(path);
        Ok(())
    }

    pub fn merge(&mut self, other: Self) -> ChangeResult<()> {
        for path in other.paths {
            self.insert(path)?;
        }
        Ok(())
    }
}

// @dev-id TDS-LIVE-FOLDER-001
// @purpose Validate an entire FILE_NOTIFY_INFORMATION completion before accepting names.
// @reason Zero-byte overflow, malformed offsets or unrecognized actions invalidate tracking.
// @contract Names are only dirty hints, never trusted operations or access grants.
pub fn decode_notifications(bytes: &[u8]) -> ChangeResult<DirtyBatch> {
    if bytes.is_empty() || bytes.len() > NOTIFY_BYTES {
        return Err(ChangeError::RefreshRequired);
    }
    let mut batch = DirtyBatch::default();
    let mut remaining = bytes;
    loop {
        if remaining.len() < 12 {
            return Err(ChangeError::RefreshRequired);
        }
        let word = |position: usize| {
            u32::from_le_bytes(remaining[position..position + 4].try_into().unwrap()) as usize
        };
        let next = word(0);
        let action = word(4);
        let name_len = word(8);
        if !(1..=5).contains(&action)
            || name_len == 0
            || name_len % 2 != 0
            || name_len > remaining.len() - 12
        {
            return Err(ChangeError::RefreshRequired);
        }
        let end = 12 + name_len;
        let name = remaining[12..end]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        batch.insert(name)?;
        if next == 0 {
            // The final record may have up to three bytes of alignment padding.
            if remaining.len() - end > 3 {
                return Err(ChangeError::RefreshRequired);
            }
            return Ok(batch);
        }
        if next % 4 != 0 || next < end || next - end > 3 || next >= remaining.len() {
            return Err(ChangeError::RefreshRequired);
        }
        remaining = &remaining[next..];
    }
}

fn check(cancel: &AtomicBool) -> ChangeResult<()> {
    if cancelled(cancel) {
        Err(ChangeError::Cancelled)
    } else {
        Ok(())
    }
}

fn io_error(_: std::io::Error) -> ChangeError {
    ChangeError::RefreshRequired
}

fn canonical(index: &FolderIndex, path: &Path) -> ChangeResult<PathBuf> {
    if !no_reparse(path) {
        return Err(ChangeError::RefreshRequired);
    }
    let resolved = fs::canonicalize(path).map_err(io_error)?;
    let relative = resolved
        .strip_prefix(&index.canonical_root)
        .map_err(|_| ChangeError::RefreshRequired)?;
    Ok(index.root.join(relative))
}

fn root_ok(index: &FolderIndex) -> ChangeResult<()> {
    if !no_reparse(&index.root)
        || fs::canonicalize(&index.root).ok().as_ref() != Some(&index.canonical_root)
    {
        return Err(ChangeError::RefreshRequired);
    }
    Ok(())
}

// Find the nearest still-existing ordinary parent. Canonicalize the parent
// and the currently existing target to resolve short/long name aliases.
// A missing old name is dealt with by comparing actual directory entries,
// not by trusting a notification's spelling or attempting a rename operation.
fn locate(
    index: &FolderIndex,
    path: &Path,
    cancel: &AtomicBool,
) -> ChangeResult<(PathBuf, Option<PathBuf>)> {
    let requested_parent = path.parent().ok_or(ChangeError::RefreshRequired)?;
    let relative_parent = requested_parent
        .strip_prefix(&index.root)
        .map_err(|_| ChangeError::RefreshRequired)?;
    if !no_reparse(&index.root) {
        return Err(ChangeError::RefreshRequired);
    }
    // Walk downward, stopping before a missing or redirected intermediate.
    let mut parent = index.root.clone();
    for part in relative_parent.components() {
        check(cancel)?;
        let child = parent.join(part.as_os_str());
        match fs::symlink_metadata(&child) {
            Ok(metadata) if metadata.is_dir() && !is_reparse(&metadata) => parent = child,
            Ok(_) => break,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(error) => return Err(io_error(error)),
        }
    }
    let actual_parent = canonical(index, &parent)?;
    let name = path
        .strip_prefix(&parent)
        .map_err(|_| ChangeError::RefreshRequired)?
        .components()
        .next()
        .ok_or(ChangeError::RefreshRequired)?;
    let target = parent.join(name.as_os_str());
    let actual_target = match fs::symlink_metadata(&target) {
        Ok(metadata) if !is_reparse(&metadata) => Some(canonical(index, &target)?),
        Ok(_) => None,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(io_error(error)),
    };
    if actual_target
        .as_ref()
        .is_some_and(|target| target.parent() != Some(actual_parent.as_path()))
    {
        return Err(ChangeError::RefreshRequired);
    }
    Ok((actual_parent, actual_target))
}

struct Work<'a> {
    index: &'a FolderIndex,
    cancel: &'a AtomicBool,
    visited: usize,
    limit: usize,
    additions: BTreeSet<PathBuf>,
    replaced: BTreeSet<PathBuf>,
}

impl Work<'_> {
    // Enumerate a single directory; descend only when its child tree is new or
    // explicitly dirty. Refuse ambiguous I/O rather than publish partial work.
    fn children(&mut self, parent: &Path) -> ChangeResult<BTreeMap<PathBuf, bool>> {
        check(self.cancel)?;
        if !no_reparse(parent) || !super::within(parent, &self.index.canonical_root) {
            return Err(ChangeError::RefreshRequired);
        }
        let mut children = BTreeMap::new();
        for entry in fs::read_dir(parent).map_err(io_error)? {
            check(self.cancel)?;
            if self.visited == self.limit {
                return Err(ChangeError::RefreshRequired);
            }
            self.visited += 1;
            let entry = entry.map_err(io_error)?;
            if !super::access::admitted_name(&entry.file_name()) {
                continue;
            }
            let path = entry.path();
            if !no_reparse(parent) {
                return Err(ChangeError::RefreshRequired);
            }
            let metadata = match fs::symlink_metadata(&path) {
                Ok(value) => value,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(io_error(error)),
            };
            if is_reparse(&metadata) || (!metadata.is_dir() && !metadata.is_file()) {
                continue;
            }
            if !super::within(&path, &self.index.canonical_root) {
                return Err(ChangeError::RefreshRequired);
            }
            let depth = path
                .strip_prefix(&self.index.root)
                .map_err(|_| ChangeError::RefreshRequired)?
                .components()
                .count();
            if depth > DEPTH_LIMIT || (metadata.is_dir() && depth == DEPTH_LIMIT) {
                continue;
            }
            if metadata.is_dir() && fs::read_dir(&path).is_err() {
                continue;
            }
            children.insert(path, metadata.is_dir());
        }
        Ok(children)
    }

    fn subtree(&mut self, path: PathBuf) -> ChangeResult<()> {
        let mut todo = vec![path];
        while let Some(dir) = todo.pop() {
            for (path, is_dir) in self.children(&dir)? {
                if is_dir {
                    todo.push(path.clone());
                }
                self.additions.insert(path);
            }
        }
        Ok(())
    }
}

impl FolderIndex {
    // @dev-id TDS-LIVE-FOLDER-002
    // @purpose Reconcile dirty parent listings and new/changed subtrees transactionally.
    // @reason Existing unaffected directory trees should not be walked again.
    // @contract An incomplete batch never replaces the original index; no snapshot freshness guarantee.
    pub fn reconcile(&self, batch: &DirtyBatch, cancel: &AtomicBool) -> ChangeResult<Self> {
        self.reconcile_with_limit(batch, cancel, MAX_VISITED)
    }

    fn reconcile_with_limit(
        &self,
        batch: &DirtyBatch,
        cancel: &AtomicBool,
        limit: usize,
    ) -> ChangeResult<Self> {
        check(cancel)?;
        root_ok(self)?;
        let mut parents: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
        for relative in &batch.paths {
            let path =
                results::display_path(&self.root, relative).ok_or(ChangeError::RefreshRequired)?;
            let (parent, target) = locate(self, &path, cancel)?;
            let targets = parents.entry(parent).or_default();
            if let Some(target) = target {
                targets.insert(target);
            }
        }
        let old: BTreeSet<&Path> = self.index.paths().collect();
        let mut work = Work {
            index: self,
            cancel,
            visited: 0,
            limit,
            additions: BTreeSet::new(),
            replaced: BTreeSet::new(),
        };
        let mut observed = BTreeMap::new();
        for (parent, targets) in parents {
            let listing = work.children(&parent)?;
            for (path, is_dir) in &listing {
                let replace = !old.contains(path.as_path()) || targets.contains(path);
                if replace {
                    work.replaced.insert(path.clone());
                    if *is_dir {
                        work.subtree(path.clone())?;
                    }
                }
                work.additions.insert(path.clone());
            }
            observed.insert(parent, listing);
        }

        drop(old);
        let mut index = SearchIndex::new();
        let mut included = BTreeSet::new();
        for path in self.index.paths() {
            check(cancel)?;
            let affected = path
                .ancestors()
                .take_while(|part| *part != self.root)
                .any(|part| {
                    if work.replaced.contains(part) {
                        return true;
                    }
                    part.parent()
                        .and_then(|parent| observed.get(parent))
                        .is_some_and(|listing| {
                            listing
                                .get(part)
                                .is_none_or(|is_dir| !*is_dir && part != path)
                        })
                });
            if !affected && included.insert(path) {
                index.insert(path.to_path_buf());
            }
        }
        for path in &work.additions {
            check(cancel)?;
            if included.insert(path.as_path()) {
                if index.len() == ENTRY_LIMIT {
                    return Err(ChangeError::RefreshRequired);
                }
                index.insert(path.clone());
            }
        }
        root_ok(self)?;
        check(cancel)?;
        Ok(Self {
            root: self.root.clone(),
            canonical_root: self.canonical_root.clone(),
            stats: ScanStats {
                indexed: index.len(),
                skipped: 0,
            },
            index,
            // An on-disk snapshot may have missed changes before monitoring began.
            cached: self.cached,
        })
    }
}

#[cfg(test)]
mod tests;
