// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/general.rs
// Amac: Yetkili yerel sabit disklerin ortak genel arama oturumu.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.11 otomatik genel bellek katalogu, sinirli yayin.
// Bagimli Oldugu Katman: Application | Filesystem

use crate::{native::fixed_roots, source::SourceSession, watch};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use turkuaz_desktop_search::{
    DisplayRow, FolderIndex, ScanError, SearchError, SearchRequest, RESULT_LIMIT,
};

const TOTAL_ENTRIES: usize = 1_000_000;
const TOTAL_PATH_BYTES: usize = 128 * 1024 * 1024;
const TOTAL_RESULT_UNITS: usize = 256 * 1024;
const MAX_ROOTS: usize = 26;

struct Member {
    index: FolderIndex,
    session: SourceSession,
}

pub struct GeneralIndex {
    members: Vec<Member>,
    discovered: Vec<PathBuf>,
    partial: bool,
    check_drives: bool,
}

pub struct GeneralSearch {
    request: SearchRequest,
    paths: Vec<DisplayRow>,
    limited: bool,
}

impl GeneralSearch {
    pub fn display_for(self, request: &SearchRequest) -> Option<(Vec<DisplayRow>, bool)> {
        (&self.request == request).then_some((self.paths, self.limited))
    }
}

fn cancelled(cancel: &AtomicBool) -> bool {
    cancel.load(Ordering::Relaxed)
}

impl GeneralIndex {
    pub fn scan(cancel: &AtomicBool, progress: &AtomicUsize) -> Result<Self, ScanError> {
        Self::scan_roots(
            fixed_roots().ok_or(ScanError::UnreadableRoot)?,
            true,
            cancel,
            progress,
        )
    }

    // The injectable roots are for isolated native fixtures. The real
    // entrypoint always enumerates only mounted fixed drive letters.
    pub(super) fn scan_roots(
        roots: Vec<PathBuf>,
        check_drives: bool,
        cancel: &AtomicBool,
        progress: &AtomicUsize,
    ) -> Result<Self, ScanError> {
        if cancelled(cancel) {
            return Err(ScanError::Cancelled);
        }
        if roots.is_empty() || roots.len() > MAX_ROOTS {
            return Err(ScanError::UnreadableRoot);
        }
        let per_entries = TOTAL_ENTRIES / roots.len();
        let per_bytes = TOTAL_PATH_BYTES / roots.len();
        let mut members = Vec::new();
        let mut partial = false;
        for root in &roots {
            if cancelled(cancel) {
                return Err(ScanError::Cancelled);
            }
            let session = match SourceSession::open_fixed(root, cancel) {
                Ok(session) => session,
                Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
                _ => {
                    partial = true;
                    continue;
                }
            };
            let (index, limited) =
                match FolderIndex::scan_general(root, cancel, per_entries, per_bytes, progress) {
                    Ok(outcome) => outcome,
                    Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
                    Err(_) => {
                        partial = true;
                        continue;
                    }
                };
            match session.verify(root, cancel) {
                Ok(()) => {}
                Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
                Err(_) => {
                    partial = true;
                    continue;
                }
            }
            partial |= limited;
            members.push(Member { index, session });
        }
        if members.is_empty() {
            return Err(ScanError::UnreadableRoot);
        }
        let catalogue = Self {
            members,
            discovered: roots,
            partial,
            check_drives,
        };
        catalogue.verify(cancel)?;
        Ok(catalogue)
    }

    pub fn indexed(&self) -> usize {
        self.members.iter().map(|m| m.index.stats().indexed).sum()
    }

    pub fn partial(&self) -> bool {
        self.partial
    }

    pub fn verify(&self, cancel: &AtomicBool) -> Result<(), ScanError> {
        if cancelled(cancel) {
            return Err(ScanError::Cancelled);
        }
        if self.check_drives && fixed_roots().as_ref() != Some(&self.discovered) {
            return Err(ScanError::UnreadableRoot);
        }
        for member in &self.members {
            member.session.verify(member.index.root(), cancel)?;
        }
        Ok(())
    }

    pub fn search(
        &self,
        request: &SearchRequest,
        cancel: &AtomicBool,
    ) -> Result<GeneralSearch, SearchError> {
        request.validate()?;
        let check = || {
            self.verify(cancel).map_err(|e| match e {
                ScanError::Cancelled => SearchError::Cancelled,
                _ => SearchError::Unavailable,
            })
        };
        check()?;
        let mut paths = Vec::new();
        let mut units = 0usize;
        let mut limited = false;
        'members: for member in &self.members {
            if cancelled(cancel) {
                return Err(SearchError::Cancelled);
            }
            let Some(scoped) = request.remaining_rows(paths.len()) else {
                limited = true;
                break;
            };
            let batch = watch::search(&member.index, None, member.session, &scoped, cancel)?;
            limited |= batch.is_limited();
            let rows = batch
                .display_rows_for_request(member.index.root(), &scoped)
                .ok_or(SearchError::Unavailable)?;
            for row in rows {
                let len = row.path.as_os_str().encode_wide().count();
                if paths.len() == RESULT_LIMIT || len > TOTAL_RESULT_UNITS.saturating_sub(units) {
                    limited = true;
                    break 'members;
                }
                units += len;
                paths.push(row);
            }
        }
        check()?;
        Ok(GeneralSearch {
            request: request.clone(),
            paths,
            limited,
        })
    }
}
