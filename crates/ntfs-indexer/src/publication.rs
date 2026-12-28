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
use turkuaz_search_core::MatchVisit;

const MAX_QUERY_BYTES: usize = 1024;
const MAX_RESULTS: usize = 1000;
const MAX_CANDIDATES: usize = 10_000;
const MAX_RESULT_UNITS: usize = 1024 * 1024;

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
            && (1..=MAX_RESULTS).contains(&self.max_results)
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
    paths: Vec<Vec<u16>>,
}

impl PublishedResults {
    pub fn paths(&self) -> &[Vec<u16>] {
        &self.paths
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
    let mut paths = Vec::new();
    let mut units = 0;
    let mut examined = 0;
    let mut failure = Ok(());
    let outcome = catalogue
        .visit_matches(
            query,
            || cancel.load(Ordering::Relaxed),
            |entry| {
                let mut attempt = || {
                    check_cancel(cancel)?;
                    examined += 1;
                    let candidate = match catalogue.resolve_candidate(
                        root,
                        FileReference(entry.file),
                        limits.path,
                    ) {
                        Ok(candidate) => candidate,
                        Err(error) => return candidate_failure(error),
                    };
                    if let Err(error) = verify(&candidate) {
                        return verification_failure(error);
                    }
                    check_cancel(cancel)?;
                    // Do not allocate path data until native verification has passed.
                    if candidate.relative_units() > limits.max_result_units - units {
                        // Stop without exposing whether this bound or another was hit.
                        examined = limits.max_candidates;
                        return Ok(());
                    }
                    let path = candidate
                        .relative_utf16()
                        .map_err(|_| PublicationError::Unavailable)?;
                    paths
                        .try_reserve(1)
                        .map_err(|_| PublicationError::Unavailable)?;
                    units += path.len();
                    paths.push(path);
                    Ok(())
                };
                failure = attempt();
                failure.is_ok()
                    && examined < limits.max_candidates
                    && paths.len() < limits.max_results
            },
        )
        .map_err(|_| PublicationError::Unavailable)?;
    failure?;
    if outcome == MatchVisit::Cancelled {
        return Err(PublicationError::Cancelled);
    }
    check_cancel(cancel)?;
    Ok(PublishedResults { paths })
}
