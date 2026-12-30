// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/results.rs
// Amac: Ortak goreli sonuc bicimini secili klasor ve sorguya baglar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05f guncel istek sonucu, ham NTFS erisimi yok.
// Bagimli Oldugu Katman: Search Core | Desktop Folder Backend

use std::path::{Component, Path, PathBuf};
use turkuaz_search_core::{
    valid_relative_path, valid_windows_component, CaseMode, NameQuery, RelativePaths,
    MAX_QUERY_UNITS, MAX_RELATIVE_UNITS, PATH_SEPARATOR,
};

/// Name-free search failures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchError {
    Cancelled,
    InvalidQuery,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum EntryFilter {
    #[default]
    Any,
    Files,
    Folders,
}

/// Raw text plus the independent controls, captured before starting a worker.
#[derive(Clone, Eq, PartialEq)]
pub struct SearchRequest {
    text: String,
    kind: EntryFilter,
    case: CaseMode,
    literal: bool,
    pub(crate) row_limit: usize,
}

impl SearchRequest {
    pub fn new(text: impl Into<String>, kind: EntryFilter, case: CaseMode) -> Self {
        Self {
            text: text.into(),
            kind,
            case,
            literal: false,
            row_limit: super::RESULT_LIMIT,
        }
    }

    pub(crate) fn literal(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            kind: EntryFilter::Any,
            case: CaseMode::Unicode,
            literal: true,
            row_limit: super::RESULT_LIMIT,
        }
    }

    /// Bind a member query to the unused rows of the original request.
    // @dev-id TDS-SEARCH-017
    // @purpose Stop probing candidates when the shared result list is full.
    // @contract Never widen the original limit or issue a zero-capacity query.
    pub fn remaining_rows(&self, published: usize) -> Option<Self> {
        if published >= self.row_limit {
            return None;
        }
        let mut member = self.clone();
        member.row_limit -= published;
        Some(member)
    }

    pub fn is_empty(&self) -> bool {
        if self.literal {
            self.text.is_empty()
        } else {
            self.kind == EntryFilter::Any && self.text.trim().is_empty()
        }
    }

    /// Validate the request before scheduling an expensive initial scan.
    pub fn validate(&self) -> Result<(), SearchError> {
        self.compile().map(|_| ())
    }

    pub(crate) fn compile(&self) -> Result<(NameQuery, EntryFilter), SearchError> {
        if self.text.encode_utf16().count() > MAX_QUERY_UNITS {
            return Err(SearchError::InvalidQuery);
        }
        let name = if self.literal {
            NameQuery::literal(&self.text)
        } else if self.kind != EntryFilter::Any && self.text.trim().is_empty() {
            NameQuery::parse("*", self.case)
        } else {
            NameQuery::parse(&self.text, self.case)
        }
        .map_err(|_| SearchError::InvalidQuery)?;
        let kind = if name.requires_file() {
            if self.kind == EntryFilter::Folders {
                return Err(SearchError::InvalidQuery);
            }
            EntryFilter::Files
        } else {
            self.kind
        };
        Ok((name, kind))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryKind {
    File,
    Folder,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisplayRow {
    pub path: PathBuf,
    pub kind: EntryKind,
}

/// Owned result of the existing local folder backend, with its captured scope.
/// The common path type is structural, not a privilege or identity proof.
/// No public constructor accepts arbitrary backend messages.
pub struct ScopedSearchResults {
    root: PathBuf,
    request: SearchRequest,
    paths: RelativePaths,
    kinds: Vec<EntryKind>,
    limited: bool,
}

impl ScopedSearchResults {
    pub(crate) fn new(
        root: PathBuf,
        request: SearchRequest,
        paths: RelativePaths,
        kinds: Vec<EntryKind>,
        limited: bool,
    ) -> Self {
        Self {
            root,
            request,
            paths,
            kinds,
            limited,
        }
    }

    /// True if a result, work or relative-unit budget stopped this batch.
    /// It does not report rejected candidate counts.
    pub fn is_limited(&self) -> bool {
        self.limited
    }

    pub fn relative_paths(&self) -> &[Vec<u16>] {
        self.paths.paths()
    }

    pub fn display_rows_for_request(
        &self,
        root: &Path,
        request: &SearchRequest,
    ) -> Option<Vec<DisplayRow>> {
        let paths = self.display_for_request(root, request)?;
        if paths.len() != self.kinds.len() {
            return None;
        }
        Some(
            paths
                .into_iter()
                .zip(self.kinds.iter().copied())
                .map(|(path, kind)| DisplayRow { path, kind })
                .collect(),
        )
    }

    /// Rebind whole relative rows only to the current selected scope/query.
    /// Display only; a future file action must reauthorize under the user.
    // @dev-id TDS-UI-002
    // @purpose Reject old scope/query results and reconstruct only bounded relative paths.
    // @reason A serialized path cannot select its own root or escape the selected folder.
    // @contract Native GUI also rejects cancelled worker replies; no filesystem access here.
    pub fn display_for(&self, root: &Path, query: &str) -> Option<Vec<PathBuf>> {
        self.display_for_request(root, &SearchRequest::literal(query))
    }

    pub fn display_for_request(
        &self,
        root: &Path,
        request: &SearchRequest,
    ) -> Option<Vec<PathBuf>> {
        if root != self.root.as_path() || request != &self.request || !super::normal_root(root) {
            return None;
        }
        self.paths
            .paths()
            .iter()
            .map(|path| display_path(root, path))
            .collect()
    }
}

/// Encode only ordinary components, preserving exact UTF-16 on Windows.
/// The Windows client deliberately omits names outside the common contract.
pub(crate) fn relative_units(root: &Path, path: &Path) -> Option<Vec<u16>> {
    let relative = path.strip_prefix(root).ok()?;
    let mut result = Vec::new();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return None;
        };
        #[cfg(windows)]
        let units: Vec<u16> = {
            use std::os::windows::ffi::OsStrExt;
            name.encode_wide().collect()
        };
        #[cfg(not(windows))]
        let units: Vec<u16> = name.to_str()?.encode_utf16().collect();
        if !valid_windows_component(&units)
            || result.len() + units.len() + usize::from(!result.is_empty()) > MAX_RELATIVE_UNITS
        {
            return None;
        }
        if !result.is_empty() {
            result.push(PATH_SEPARATOR);
        }
        result.extend(units);
    }
    valid_relative_path(&result).then_some(result)
}

pub(crate) fn display_path(root: &Path, relative: &[u16]) -> Option<PathBuf> {
    if !valid_relative_path(relative) {
        return None;
    }
    let mut path = root.to_path_buf();
    for units in relative.split(|unit| *unit == PATH_SEPARATOR) {
        #[cfg(windows)]
        let name = {
            use std::os::windows::ffi::OsStringExt;
            std::ffi::OsString::from_wide(units)
        };
        #[cfg(not(windows))]
        let name = String::from_utf16(units).ok()?;
        // The shared contract rejects drive prefixes, separators, aliases and
        // traversal. Append components individually, never join a raw path.
        path.push(name);
    }
    path.starts_with(root).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_rebinding_rejects_escape_and_rootless_input() {
        let root = std::env::temp_dir().join("tds-synthetic-scope");
        let outside = root.with_file_name("other-synthetic-scope").join("file");
        assert!(relative_units(&root, &outside).is_none());
        assert!(relative_units(&root, &root).is_none());
        for path in [
            "..\\outside",
            "C:\\outside",
            "\\outside",
            "NUL.txt",
            "a:stream",
        ] {
            assert!(display_path(&root, &path.encode_utf16().collect::<Vec<_>>()).is_none());
        }
        let path = root.join("dir").join("Çözüm.txt");
        let relative = relative_units(&root, &path).unwrap();
        assert_eq!(display_path(&root, &relative), Some(path));
    }
}
