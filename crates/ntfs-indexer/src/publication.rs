// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/publication.rs
// Amac: Yalniz dogrulanmis goreli arama sonuclarini sinirli olarak toplar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05e; ham adaylar ve red nedenleri aktarilmaz.
// Bagimli Oldugu Katman: NTFS Live Catalogue | Native Verification

use crate::live::LiveCatalogue;
use crate::path::{CandidateError, CandidatePath, PathLimits};
use crate::verification::VerificationError;
use crate::FileReference;
use std::sync::atomic::{AtomicBool, Ordering};
use turkuaz_search_core::{MatchVisit, RelativePaths, MAX_RESULT_ROWS, MAX_RESULT_UNITS};

const MAX_QUERY_BYTES: usize = 1024;
const MAX_CANDIDATES: usize = 10_000;

/// Logical bounds for one search; not quotas on total process memory or time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PublicationLimits {
    pub max_results: usize,
    pub max_candidates: usize,
    pub max_result_units: usize,
    pub path: PathLimits,
}

impl Default for PublicationLimits {
    fn default() -> Self {
        Self {
            max_results: 200,
            max_candidates: 1024,
            max_result_units: 256 * 1024,
            path: PathLimits::default(),
        }
    }
}

impl PublicationLimits {
    fn valid(self, query: &str) -> bool {
        query.len() <= MAX_QUERY_BYTES
            && (1..=MAX_RESULT_ROWS).contains(&self.max_results)
            && (1..=MAX_CANDIDATES).contains(&self.max_candidates)
            && (1..=MAX_RESULT_UNITS).contains(&self.max_result_units)
            && self.path.valid()
    }
}

/// Owned, verified-at-access-time paths relative to the bound volume root.
/// No file IDs, attributes, rejected names, counts or completion indicator.
/// The result may be truncated; a subsequent operation needs fresh access
/// checks and must use the same independently established volume context.
pub struct PublishedResults {
    paths: RelativePaths,
}

impl PublishedResults {
    pub fn paths(&self) -> &[Vec<u16>] {
        self.paths.paths()
    }

    /// Consume into the common structurally checked result shape. Retain
    /// the independently established volume/request context outside it.
    pub fn into_relative_paths(self) -> RelativePaths {
        self.paths
    }
}

/// Name-free request failures. Per-candidate failures are not returned.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PublicationError {
    InvalidRequest,
    Unavailable,
    Cancelled,
}

impl std::fmt::Display for PublicationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "NTFS result publication: {self:?}")
    }
}

impl std::error::Error for PublicationError {}

pub(crate) fn check_cancel(cancel: &AtomicBool) -> Result<(), PublicationError> {
    if cancel.load(Ordering::Relaxed) {
        Err(PublicationError::Cancelled)
    } else {
        Ok(())
    }
}

// Fatal failures discard every row. Ordinary missing, denied or ambiguous
// candidates are silently omitted; never return a denial count or reason.
fn candidate_failure(error: CandidateError) -> Result<(), PublicationError> {
    match error {
        CandidateError::InvalidLimits
        | CandidateError::NotCaughtUp
        | CandidateError::CatalogueInvalid
        | CandidateError::InvalidRoot
        | CandidateError::Allocation => Err(PublicationError::Unavailable),
        CandidateError::RootIsNotResult
        | CandidateError::MissingReference
        | CandidateError::NonDirectoryParent
        | CandidateError::ReparsePoint
        | CandidateError::InvalidComponent
        | CandidateError::Cycle
        | CandidateError::DepthLimit
        | CandidateError::LengthLimit => Ok(()),
    }
}

fn verification_failure(error: VerificationError) -> Result<(), PublicationError> {
    match error {
        VerificationError::UnboundRoot
        | VerificationError::InvalidVolumeRoot
        | VerificationError::NotNormalUser
        | VerificationError::Allocation => Err(PublicationError::Unavailable),
        VerificationError::Cancelled => Err(PublicationError::Cancelled),
        VerificationError::Candidate(error) => candidate_failure(error),
        VerificationError::AccessDenied
        | VerificationError::OpenFailed
        | VerificationError::MetadataUnavailable
        | VerificationError::IdentityMismatch
        | VerificationError::ReparsePoint
        | VerificationError::TypeMismatch
        | VerificationError::AmbiguousHardLink => Ok(()),
    }
}

struct Collector<'a> {
    catalogue: &'a LiveCatalogue,
    root: FileReference,
    limits: PublicationLimits,
    cancel: &'a AtomicBool,
    paths: RelativePaths,
    examined: usize,
    output_full: bool,
}

impl Collector<'_> {
    fn attempt(
        &mut self,
        file: FileReference,
        verify: &mut impl FnMut(&CandidatePath<'_>) -> Result<(), VerificationError>,
    ) -> Result<(), PublicationError> {
        check_cancel(self.cancel)?;
        self.examined += 1;
        let candidate = match self
            .catalogue
            .resolve_candidate(self.root, file, self.limits.path)
        {
            Ok(candidate) => candidate,
            Err(error) => return candidate_failure(error),
        };
        if let Err(error) = verify(&candidate) {
            return verification_failure(error);
        }
        check_cancel(self.cancel)?;
        // Do not allocate path data until native verification has passed.
        if candidate.relative_units() > self.limits.max_result_units - self.paths.total_units() {
            self.output_full = true;
            return Ok(());
        }
        let path = candidate
            .relative_utf16()
            .map_err(|_| PublicationError::Unavailable)?;
        self.paths
            .try_push(path)
            .map_err(|_| PublicationError::Unavailable)?;
        Ok(())
    }

    fn has_room(&self) -> bool {
        !self.output_full
            && self.examined < self.limits.max_candidates
            && self.paths.paths().len() < self.limits.max_results
    }
}

// @dev-id TDS-PUBLISH-001
// @purpose Bound and authorize each match before retaining a user-visible path.
// @reason A raw match limit can hide permitted rows; raw metadata is sensitive.
// @contract Crate-private verifier injection for synthetic tests; production
// uses only the native current-process verifier. No partial output on fatal error.
pub(crate) fn publish(
    catalogue: &LiveCatalogue,
    root: FileReference,
    query: &str,
    limits: PublicationLimits,
    cancel: &AtomicBool,
    mut verify: impl FnMut(&CandidatePath<'_>) -> Result<(), VerificationError>,
) -> Result<PublishedResults, PublicationError> {
    if !limits.valid(query) {
        return Err(PublicationError::InvalidRequest);
    }
    check_cancel(cancel)?;
    let mut collector = Collector {
        catalogue,
        root,
        limits,
        cancel,
        paths: RelativePaths::default(),
        examined: 0,
        output_full: false,
    };
    let mut failure = Ok(());
    let outcome = catalogue
        .visit_matches(
            query,
            || cancel.load(Ordering::Relaxed),
            |entry| {
                failure = collector.attempt(FileReference(entry.file), &mut verify);
                failure.is_ok() && collector.has_room()
            },
        )
        .map_err(|_| PublicationError::Unavailable)?;
    failure?;
    if outcome == MatchVisit::Cancelled {
        return Err(PublicationError::Cancelled);
    }
    check_cancel(cancel)?;
    Ok(PublishedResults {
        paths: collector.paths,
    })
}
