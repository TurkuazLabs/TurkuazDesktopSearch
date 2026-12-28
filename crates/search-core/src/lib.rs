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
pub use compact::{
    EntryRef, IndexError, IndexLimit, IndexLimits, MatchVisit, VolumeIndex, VolumeIndexBuilder,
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
        let folded_query = query.to_lowercase();
        self.entries
            .iter()
            .filter(|entry| entry.folded_name.contains(&folded_query))
            .map(|entry| entry.path.as_path())
            .filter(|path| visible(path))
            .take(limit)
            .collect()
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
    fn rejects_empty_path_and_tracks_entry_count() {
        let mut index = SearchIndex::new();
        assert!(index.is_empty());
        assert!(!index.insert(PathBuf::new()));
        assert!(index.insert(PathBuf::from("sample.txt")));
        assert_eq!(index.len(), 1);
        assert!(!index.is_empty());
    }
}
