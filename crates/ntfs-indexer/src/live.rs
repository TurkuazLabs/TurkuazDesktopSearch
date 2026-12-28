// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/live.rs
// Amac: USN degisikliklerini kompakt indeks uzerinde birlestirir.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Sinirli delta, checkpoint ve guvenli rebuild kontrati.
// Bagimli Oldugu Katman: Search Core | NTFS Journal

use crate::journal::{
    JournalCheckpoint, JournalPage, JournalRecord, JournalSource, CLOSE, FILE_CREATE, FILE_DELETE,
    HARD_LINK_CHANGE, RENAME_NEW_NAME, RENAME_OLD_NAME, REPARSE_POINT_CHANGE,
};
use crate::path::{self, CandidateError, CandidatePath, PathLimits, ReferenceLookup};
use crate::{FileReference, Record};
use std::collections::HashMap;
use std::io;
use turkuaz_search_core::{MatchVisit, VolumeIndex};

fn rebuild(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Maximum retained changes, including tombstones, since the baseline.
/// Pool limits are logical live lengths, not process-memory quotas.
#[derive(Clone, Copy)]
pub struct DeltaLimits {
    pub max_changed_files: usize,
    pub max_name_units: usize,
    pub max_folded_bytes: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RefreshStatus {
    CaughtUp,
    MorePending,
    AwaitingRename,
    Cancelled,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum State {
    Pending,
    Ready,
    Invalid,
}

/// Raw internal catalogue result. Never an authorized or resolved path.
pub struct LiveEntryRef<'a> {
    pub file: u64,
    pub parent: u64,
    pub attributes: u32,
    pub name: &'a [u16],
}

struct Edit {
    parent: u64,
    attributes: u32,
    name: Vec<u16>,
    folded: String,
}

enum Change {
    Present(Edit),
    Removed,
    AwaitingRename,
}

impl Change {
    fn sizes(&self) -> (usize, usize) {
        match self {
            Self::Present(edit) => (edit.name.len(), edit.folded.len()),
            Self::Removed | Self::AwaitingRename => (0, 0),
        }
    }
}

pub(crate) struct LiveCatalogue {
    base: VolumeIndex,
    references: ReferenceLookup,
    checkpoint: JournalCheckpoint,
    limits: DeltaLimits,
    edits: HashMap<u64, Change>,
    order: Vec<u64>,
    name_units: usize,
    folded_bytes: usize,
    awaiting: usize,
    state: State,
}

impl LiveCatalogue {
    pub(crate) fn new(
        base: VolumeIndex,
        checkpoint: JournalCheckpoint,
        limits: DeltaLimits,
    ) -> io::Result<Self> {
        // Retain a compact lookup instead of a transient duplicate HashSet.
        let references = ReferenceLookup::build(&base)?;
        Ok(Self {
            base,
            references,
            checkpoint,
            limits,
            edits: HashMap::new(),
            order: Vec::new(),
            name_units: 0,
            folded_bytes: 0,
            awaiting: 0,
            state: State::Pending,
        })
    }

    /// Cursor is observable only while a fully caught-up catalogue is available.
    pub(crate) fn checkpoint(&self) -> Option<JournalCheckpoint> {
        (self.state == State::Ready).then_some(self.checkpoint)
    }

    pub(crate) fn search(&self, query: &str, limit: usize) -> io::Result<Vec<LiveEntryRef<'_>>> {
        let mut results = Vec::new();
        self.visit_matches(
            if limit == 0 { "" } else { query },
            || false,
            |entry| {
                results.push(entry);
                results.len() < limit
            },
        )?;
        Ok(results)
    }

    /// Visit the same current entries as raw search, without pre-limiting
    /// matches or exposing shadowed base records to the consumer.
    pub(crate) fn visit_matches<'a>(
        &'a self,
        query: &str,
        mut cancelled: impl FnMut() -> bool,
        mut visit: impl FnMut(LiveEntryRef<'a>) -> bool,
    ) -> io::Result<MatchVisit> {
        if self.state == State::Invalid {
            return Err(rebuild("live catalogue invalid; rebuild required"));
        }
        if self.state != State::Ready {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "live catalogue is not ready; refresh or rebuild",
            ));
        }
        let outcome = self.base.visit_matches(query, &mut cancelled, |entry| {
            self.edits.contains_key(&entry.file)
                || visit(LiveEntryRef {
                    file: entry.file,
                    parent: entry.parent,
                    attributes: entry.attributes,
                    name: entry.name,
                })
        });
        if outcome != MatchVisit::Complete || query.is_empty() {
            return Ok(outcome);
        }
        let folded = query.to_lowercase();
        for (ordinal, file) in self.order.iter().enumerate() {
            if ordinal % 256 == 0 && cancelled() {
                return Ok(MatchVisit::Cancelled);
            }
            if let Change::Present(edit) = &self.edits[file] {
                if edit.folded.contains(folded.as_str())
                    && !visit(LiveEntryRef {
                        file: *file,
                        parent: edit.parent,
                        attributes: edit.attributes,
                        name: &edit.name,
                    })
                {
                    return Ok(MatchVisit::Stopped);
                }
            }
        }
        Ok(if cancelled() {
            MatchVisit::Cancelled
        } else {
            MatchVisit::Complete
        })
    }

    fn find(&self, file: FileReference) -> Option<LiveEntryRef<'_>> {
        if let Some(change) = self.edits.get(&file.0) {
            return match change {
                Change::Present(edit) => Some(LiveEntryRef {
                    file: file.0,
                    parent: edit.parent,
                    attributes: edit.attributes,
                    name: &edit.name,
                }),
                Change::Removed | Change::AwaitingRename => None,
            };
        }
        let entry = self.base.get(self.references.ordinal(file)?)?;
        Some(LiveEntryRef {
            file: entry.file,
            parent: entry.parent,
            attributes: entry.attributes,
            name: entry.name,
        })
    }

    /// Resolve against the same overlay used by search, never a stale base path.
    pub(crate) fn resolve_candidate(
        &self,
        root: FileReference,
        file: FileReference,
        limits: PathLimits,
    ) -> Result<CandidatePath<'_>, CandidateError> {
        match self.state {
            State::Ready => path::resolve(root, file, limits, |reference| self.find(reference)),
            State::Pending => Err(CandidateError::NotCaughtUp),
            State::Invalid => Err(CandidateError::CatalogueInvalid),
        }
    }

    pub(crate) fn reference_lookup_bytes(&self) -> usize {
        self.references.allocated_bytes()
    }

    // @dev-id TDS-JOURNAL-003
    // @purpose Publish only after validated journal catch-up.
    // @reason A partially replayed, rolled-over or reset journal is stale.
    // @contract Error is terminal; cancellation retains a private resumable cursor.
    pub(crate) fn refresh(
        &mut self,
        source: &mut impl JournalSource,
        max_pages: usize,
        cancelled: impl FnMut() -> bool,
    ) -> io::Result<RefreshStatus> {
        if self.state == State::Invalid {
            return Err(rebuild("live catalogue invalid; rebuild required"));
        }
        if max_pages == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "page budget must be nonzero",
            ));
        }
        self.state = State::Pending;
        let result = self.refresh_inner(source, max_pages, cancelled);
        if result.is_err() {
            self.state = State::Invalid;
        }
        result
    }

    fn refresh_inner(
        &mut self,
        source: &mut impl JournalSource,
        max_pages: usize,
        mut cancelled: impl FnMut() -> bool,
    ) -> io::Result<RefreshStatus> {
        if cancelled() {
            return Ok(RefreshStatus::Cancelled);
        }
        let mut info = source.query()?;
        info.validate(self.checkpoint)?;
        for _ in 0..max_pages {
            if cancelled() {
                return Ok(RefreshStatus::Cancelled);
            }
            if self.checkpoint.next_usn == info.next {
                return Ok(self.at_tail());
            }
            let page = source.read(self.checkpoint)?;
            if cancelled() {
                return Ok(RefreshStatus::Cancelled);
            }
            if page.next_usn <= self.checkpoint.next_usn {
                return Err(rebuild("journal stopped advancing before tail"));
            }
            // Revalidate old and proposed cursors on the same open handle.
            // Conservatively reject a trim during a read, even if the page
            // might have contained the trimmed records.
            info = source.query()?;
            info.validate(self.checkpoint)?;
            let next = JournalCheckpoint {
                journal_id: self.checkpoint.journal_id,
                next_usn: page.next_usn,
            };
            info.validate(next)?;
            self.apply(page)?;
            self.checkpoint = next;
            if cancelled() {
                return Ok(RefreshStatus::Cancelled);
            }
            if next.next_usn == info.next {
                return Ok(self.at_tail());
            }
        }
        Ok(RefreshStatus::MorePending)
    }

    fn at_tail(&mut self) -> RefreshStatus {
        if self.awaiting != 0 {
            return RefreshStatus::AwaitingRename;
        }
        self.state = State::Ready;
        RefreshStatus::CaughtUp
    }

    fn apply(&mut self, page: JournalPage) -> io::Result<()> {
        for event in page.records {
            self.apply_record(event)?;
        }
        Ok(())
    }

    // @dev-id TDS-JOURNAL-004
    // @purpose Apply unambiguous name changes and suppress obsolete base entries.
    // @reason USN flags accumulate; guessing a hard link or mixed rename is unsafe.
    // @contract Unmatched rename hides publication; ambiguous events require rebuild.
    fn apply_record(&mut self, event: JournalRecord) -> io::Result<()> {
        let JournalRecord { record, reason } = event;
        let file = record.file.0;
        if reason & HARD_LINK_CHANGE != 0 {
            return Err(rebuild("hard link change; rebuild required"));
        }
        if reason & REPARSE_POINT_CHANGE != 0 {
            return Err(rebuild("reparse point change; rebuild required"));
        }
        if reason & FILE_DELETE != 0 {
            return self.put(file, Change::Removed);
        }

        let old = reason & RENAME_OLD_NAME != 0;
        let new = reason & RENAME_NEW_NAME != 0;
        if old && new {
            let prior = self.edits.get(&file);
            let pending = matches!(prior, Some(Change::AwaitingRename));
            let repeated_close = reason & CLOSE != 0
                && matches!(prior, Some(Change::Present(edit))
                    if edit.parent == record.parent.0 && edit.name == record.name);
            if !pending && !repeated_close {
                return Err(rebuild("ambiguous accumulated rename; rebuild required"));
            }
            return self.upsert(record);
        }
        if old {
            if matches!(self.edits.get(&file), Some(Change::Removed)) {
                return Err(rebuild("deleted identity renamed; rebuild required"));
            }
            return self.put(file, Change::AwaitingRename);
        }
        if new {
            return self.upsert(record);
        }
        if reason & FILE_CREATE != 0 {
            match self.edits.get(&file) {
                Some(Change::AwaitingRename) => return Ok(()),
                Some(Change::Present(edit))
                    if edit.parent != record.parent.0 || edit.name != record.name =>
                {
                    return Err(rebuild("conflicting accumulated create; rebuild required"));
                }
                _ => {}
            }
            return self.upsert(record);
        }
        // Content/other metadata changes do not modify the name catalogue.
        // Attributes and ACL are not claimed current for metadata-only events.
        Ok(())
    }

    fn upsert(&mut self, record: Record) -> io::Result<()> {
        if matches!(self.edits.get(&record.file.0), Some(Change::Removed)) {
            return Err(rebuild(
                "deleted file identity reappeared; rebuild required",
            ));
        }
        let folded = String::from_utf16_lossy(&record.name).to_lowercase();
        self.put(
            record.file.0,
            Change::Present(Edit {
                parent: record.parent.0,
                attributes: record.attributes,
                name: record.name,
                folded,
            }),
        )
    }

    fn put(&mut self, file: u64, change: Change) -> io::Result<()> {
        let previous = self.edits.get(&file);
        let previous_sizes = previous.map_or((0, 0), Change::sizes);
        let sizes = change.sizes();
        let names = self
            .name_units
            .checked_sub(previous_sizes.0)
            .and_then(|value| value.checked_add(sizes.0))
            .filter(|value| *value <= self.limits.max_name_units)
            .ok_or_else(|| rebuild("delta name limit; rebuild required"))?;
        let folded = self
            .folded_bytes
            .checked_sub(previous_sizes.1)
            .and_then(|value| value.checked_add(sizes.1))
            .filter(|value| *value <= self.limits.max_folded_bytes)
            .ok_or_else(|| rebuild("delta folded limit; rebuild required"))?;
        let old_pending = matches!(previous, Some(Change::AwaitingRename));
        let new_pending = matches!(change, Change::AwaitingRename);

        if previous.is_none() {
            if self.edits.len() >= self.limits.max_changed_files {
                return Err(rebuild("delta record limit; rebuild required"));
            }
            self.edits.try_reserve(1).map_err(io::Error::other)?;
            self.order.try_reserve(1).map_err(io::Error::other)?;
            self.order.push(file);
        }
        self.edits.insert(file, change);
        self.name_units = names;
        self.folded_bytes = folded;
        if old_pending {
            self.awaiting -= 1;
        }
        if new_pending {
            self.awaiting += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
