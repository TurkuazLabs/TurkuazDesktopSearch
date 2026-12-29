// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/search-core/src/lib.rs
// Amac: Bellekte dosya adi aramasi saglar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Platformdan bagimsiz temel ve kompakt arama motoru.
// Bagimli Oldugu Katman: Standard Library

//! In-memory file-name search. No filesystem I/O.

#![forbid(unsafe_code)]

mod compact;
mod query;
mod relative;
pub use query::{CaseMode, NameQuery, QueryError, MAX_QUERY_UNITS};
pub use compact::{
    EntryRef, IndexError, IndexLimit, IndexLimits, MatchVisit, VolumeIndex, VolumeIndexBuilder,
};

pub use relative::{
    valid_relative_path, valid_windows_component, RelativePathError, RelativePaths,
    MAX_COMPONENT_UNITS, MAX_RELATIVE_DEPTH, MAX_RELATIVE_UNITS, MAX_RESULT_ROWS, MAX_RESULT_UNITS,
    PATH_SEPARATOR,
};

use std::path::{Path, PathBuf};

struct Entry {
    path: PathBuf,
    folded_name: String,
}

/// A caller-populated, insertion-ordered file-name index.
#[derive(Default)]
pub struct SearchIndex {
    entries: Vec<Entry>,
}

impl SearchIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a path with a final name component; retains duplicate entries.
    ///
    /// Returns false for paths without a final name, such as a filesystem root.
    // @dev-id TDS-INDEX-001
    // @purpose Preserve the original path while preparing a searchable name.
    // @reason Matching normalization must not change the path returned to a caller.
    // @contract No filesystem access; invalid Unicode is lossy only in the match key.
    pub fn insert(&mut self, path: PathBuf) -> bool {
        let Some(name) = path.file_name() else {
            return false;
        };
        let folded_name = name.to_string_lossy().to_lowercase();
        self.entries.push(Entry { path, folded_name });
        true
    }

    /// Enumerate caller-owned paths in insertion order for a scoped snapshot.
    /// Paths remain sensitive metadata; this is not an authorization decision.
    pub fn paths(&self) -> impl ExactSizeIterator<Item = &Path> {
        self.entries.iter().map(|entry| entry.path.as_path())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Finds a case-insensitive substring in final path components.
    ///
    /// Uses Unicode lowercase matching, not locale-specific case folding.
    /// An empty query or zero limit returns no results.
    // @dev-id TDS-SEARCH-001
    // @purpose Bound the result count for incremental desktop search.
    // @reason Avoid returning an unbounded collection during empty or broad searches.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&Path> {
        self.search_where(query, limit, |_| true)
    }

    /// Filters matching paths before applying the result limit. The caller owns authorization.
    pub fn search_where(
        &self,
        query: &str,
        limit: usize,
        mut visible: impl FnMut(&Path) -> bool,
    ) -> Vec<&Path> {
        if query.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut results = Vec::new();
        self.visit_matches(
            query,
            || false,
            |path| {
                if visible(path) {
                    results.push(path);
                }
                results.len() < limit
            },
        );
        results
    }

    /// Visit compiled filename matches in insertion order, without filesystem I/O.
    pub fn visit_query<'a>(
        &'a self,
        query: &NameQuery,
        mut cancelled: impl FnMut() -> bool,
        mut visit: impl FnMut(&'a Path) -> bool,
    ) -> MatchVisit {
        if cancelled() {
            return MatchVisit::Cancelled;
        }
        if query.is_empty() {
            return MatchVisit::Complete;
        }
        for (ordinal, entry) in self.entries.iter().enumerate() {
            if ordinal % 256 == 0 && cancelled() {
                return MatchVisit::Cancelled;
            }
            if query.matches(&entry.path, &entry.folded_name) && !visit(&entry.path) {
                return MatchVisit::Stopped;
            }
        }
        if cancelled() {
            MatchVisit::Cancelled
        } else {
            MatchVisit::Complete
        }
    }

    /// Stream path matches without allocating a raw result vector. Cancellation
    /// is polled even when there are no exact matches.
    pub fn visit_matches<'a>(
        &'a self,
        query: &str,
        mut cancelled: impl FnMut() -> bool,
        mut visit: impl FnMut(&'a Path) -> bool,
    ) -> MatchVisit {
        if cancelled() {
            return MatchVisit::Cancelled;
        }
        if query.is_empty() {
            return MatchVisit::Complete;
        }
        let folded = query.to_lowercase();
        for (ordinal, entry) in self.entries.iter().enumerate() {
            if ordinal % 256 == 0 && cancelled() {
                return MatchVisit::Cancelled;
            }
            if entry.folded_name.contains(&folded) && !visit(&entry.path) {
                return MatchVisit::Stopped;
            }
        }
        if cancelled() {
            MatchVisit::Cancelled
        } else {
            MatchVisit::Complete
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_case_insensitively_and_preserves_path() {
        let path = PathBuf::from("docs").join("FATURA.PDF");
        let mut index = SearchIndex::new();
        assert!(index.insert(path.clone()));
        assert_eq!(index.search("fatura", 10), vec![path.as_path()]);
    }

    #[test]
    fn matches_only_final_component() {
        let mut index = SearchIndex::new();
        index.insert(PathBuf::from("invoice").join("photo.jpg"));
        assert!(index.search("invoice", 10).is_empty());
    }

    #[test]
    fn stops_at_result_limit_in_insertion_order() {
        let first = PathBuf::from("alpha.txt");
        let mut index = SearchIndex::new();
        index.insert(first.clone());
        index.insert(PathBuf::from("alpha2.txt"));
        assert_eq!(index.search("alpha", 1), vec![first.as_path()]);
    }

    #[test]
    fn visibility_filter_precedes_limit() {
        let mut index = SearchIndex::new();
        index.insert(PathBuf::from("hidden.txt"));
        index.insert(PathBuf::from("visible.txt"));
        assert_eq!(
            index.search_where("txt", 1, |path| path == Path::new("visible.txt")),
            vec![Path::new("visible.txt")]
        );
    }

    #[test]
    fn empty_query_and_zero_limit_return_nothing() {
        let mut index = SearchIndex::new();
        index.insert(PathBuf::from("sample.txt"));
        assert!(index.search("", 10).is_empty());
        assert!(index.search("sample", 0).is_empty());
    }

    #[test]
    fn matches_unicode_lowercase() {
        let path = PathBuf::from("ÇÖZÜM.txt");
        let mut index = SearchIndex::new();
        index.insert(path.clone());
        assert_eq!(index.search("çözüm", 10), vec![path.as_path()]);
    }

    #[test]
    fn path_visitor_is_cancellable_without_matches_and_stops_early() {
        let mut index = SearchIndex::new();
        for _ in 0..1024 {
            index.insert(PathBuf::from("sample.txt"));
        }
        let mut polls = 0;
        assert_eq!(
            index.visit_matches(
                "absent",
                || {
                    polls += 1;
                    polls >= 3
                },
                |_| panic!("unexpected match"),
            ),
            MatchVisit::Cancelled
        );
        assert_eq!(
            index.visit_matches("sample", || false, |_| false),
            MatchVisit::Stopped
        );
    }

    #[test]
    fn rejects_empty_path_and_tracks_entry_count() {
        let mut index = SearchIndex::new();
        assert!(index.is_empty());
        assert!(!index.insert(PathBuf::new()));
        assert!(index.insert(PathBuf::from("sample.txt")));
        assert_eq!(index.len(), 1);
        assert!(!index.is_empty());
    }
}
