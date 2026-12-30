// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/search-core/src/compact.rs
// Amac: Kompakt dosya adi ve kimlik indeksini yonetir.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Ayrik sicak arama anahtarlari ve ortak ad alanlari.
// Bagimli Oldugu Katman: Standard Library

use std::collections::TryReserveError;
use std::fmt;
use std::mem::size_of;

// USN_RECORD_V2 uses a 16-bit byte length for UTF-16 names.
const MAX_NAME_UNITS: usize = u16::MAX as usize / 2;

/// Explicit logical size limits for a single volume-session index.
/// Allocation capacity may exceed logical lengths due to vector growth.
#[derive(Clone, Copy)]
pub struct IndexLimits {
    pub max_records: u32,
    pub max_name_units: u32,
    pub max_folded_bytes: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IndexLimit {
    Records,
    Name,
    NamePool,
    FoldedPool,
}

#[derive(Debug)]
pub enum IndexError {
    Limit(IndexLimit),
    Allocation(TryReserveError),
}

impl fmt::Display for IndexError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Limit(limit) => write!(formatter, "index limit exceeded: {limit:?}"),
            Self::Allocation(_) => formatter.write_str("index allocation failed"),
        }
    }
}

impl std::error::Error for IndexError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Allocation(error) => Some(error),
            Self::Limit(_) => None,
        }
    }
}

impl From<TryReserveError> for IndexError {
    fn from(error: TryReserveError) -> Self {
        Self::Allocation(error)
    }
}

// Cold metadata and hot search keys are separate to reduce scan traffic.
// Each cumulative end offset also defines the following entry's start.
struct Metadata {
    file: u64,
    parent: u64,
    attributes: u32,
    name_end: u32,
}

struct SearchKey {
    folded_end: u32,
    grams: u32,
}

/// Raw catalogue entry borrowed from one immutable volume-session index.
/// It is not a resolved path, durable identity, or authorized search result.
pub struct EntryRef<'a> {
    pub ordinal: usize,
    pub file: u64,
    pub parent: u64,
    pub attributes: u32,
    pub name: &'a [u16],
}

/// Outcome of a bounded streaming match traversal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MatchVisit {
    Complete,
    Stopped,
    Cancelled,
}

/// Immutable file-name index scoped to one caller-selected volume session.
/// Duplicate references and insertion order are retained, not conflated.
#[derive(Default)]
pub struct VolumeIndex {
    metadata: Vec<Metadata>,
    keys: Vec<SearchKey>,
    names: Vec<u16>,
    folded_names: String,
}

/// Builder for one volume session. Only complete, successful enumerations
/// should be published by an adapter. No filesystem access or authorization.
pub struct VolumeIndexBuilder {
    limits: IndexLimits,
    index: VolumeIndex,
    scratch: String,
}

fn checked_end(
    length: usize,
    additional: usize,
    max: u32,
    limit: IndexLimit,
) -> Result<u32, IndexError> {
    length
        .checked_add(additional)
        .and_then(|end| u32::try_from(end).ok())
        .filter(|end| *end <= max)
        .ok_or(IndexError::Limit(limit))
}

// @dev-id TDS-INDEX-002
// @purpose Reject most nonmatching names using a compact bigram mask.
// @reason Keep a scan's hot data small and avoid needless string comparisons.
// @contract A true byte substring always has a subset of the name's bigrams;
// collisions only add candidates, which must still pass exact matching.
fn gram_mask(bytes: &[u8]) -> u32 {
    bytes.windows(2).fold(0, |mask, pair| {
        let bit = ((u32::from(pair[0]) * 31) ^ (u32::from(pair[1]) * 17)) & 31;
        mask | (1_u32 << bit)
    })
}

impl VolumeIndexBuilder {
    pub fn new(limits: IndexLimits) -> Self {
        Self {
            limits,
            index: VolumeIndex::default(),
            scratch: String::new(),
        }
    }

    /// Copy exact UTF-16 name units, full references and attributes into
    /// shared pools. Names are raw metadata, not path components.
    ///
    /// Returns the insertion ordinal. A rejected entry does not change
    /// logical index content, though reserved capacity may have grown.
    // @dev-id TDS-INDEX-003
    // @purpose Check bounds and reserve all storage before inserting a record.
    // @reason Keep offsets valid and prevent partially appended records.
    // @contract Raw names remain exact; only the search key is lossy.
    pub fn push(
        &mut self,
        file: u64,
        parent: u64,
        attributes: u32,
        name: &[u16],
    ) -> Result<usize, IndexError> {
        if name.len() > MAX_NAME_UNITS {
            return Err(IndexError::Limit(IndexLimit::Name));
        }
        let ordinal = self.index.metadata.len();
        checked_end(ordinal, 1, self.limits.max_records, IndexLimit::Records)?;
        let name_end = checked_end(
            self.index.names.len(),
            name.len(),
            self.limits.max_name_units,
            IndexLimit::NamePool,
        )?;

        self.scratch.clear();
        if name.iter().all(|unit| *unit <= 0x7f) {
            self.scratch.try_reserve(name.len())?;
            self.scratch.extend(
                name.iter()
                    .map(|unit| char::from((*unit as u8).to_ascii_lowercase())),
            );
        } else {
            // Match the baseline's Unicode lowercase semantics (including
            // context-sensitive lowercase), not per-code-unit lowercase.
            self.scratch = String::from_utf16_lossy(name).to_lowercase();
        }
        let folded_end = checked_end(
            self.index.folded_names.len(),
            self.scratch.len(),
            self.limits.max_folded_bytes,
            IndexLimit::FoldedPool,
        )?;
        let grams = gram_mask(self.scratch.as_bytes());

        self.index.metadata.try_reserve(1)?;
        self.index.keys.try_reserve(1)?;
        self.index.names.try_reserve(name.len())?;
        self.index.folded_names.try_reserve(self.scratch.len())?;
        self.index.names.extend_from_slice(name);
        self.index.folded_names.push_str(&self.scratch);
        self.index.metadata.push(Metadata {
            file,
            parent,
            attributes,
            name_end,
        });
        self.index.keys.push(SearchKey { folded_end, grams });
        Ok(ordinal)
    }

    /// Consume the builder. The caller is responsible for complete input.
    pub fn finish(self) -> VolumeIndex {
        self.index
    }
}

impl VolumeIndex {
    pub fn len(&self) -> usize {
        self.metadata.len()
    }

    pub fn is_empty(&self) -> bool {
        self.metadata.is_empty()
    }

    /// Get one entry by insertion ordinal, without copying its raw name.
    pub fn get(&self, ordinal: usize) -> Option<EntryRef<'_>> {
        let meta = self.metadata.get(ordinal)?;
        let start = if ordinal == 0 {
            0
        } else {
            self.metadata[ordinal - 1].name_end as usize
        };
        Some(EntryRef {
            ordinal,
            file: meta.file,
            parent: meta.parent,
            attributes: meta.attributes,
            name: &self.names[start..meta.name_end as usize],
        })
    }

    /// Case-insensitive substring matching in insertion order. Like the
    /// baseline, Unicode lowercase is not locale-specific case folding.
    /// Empty queries and a zero limit return no records.
    // @dev-id TDS-SEARCH-002
    // @purpose Bound exact name matching with a safe candidate prefilter.
    // @reason Avoid searching cold metadata and copying names or full paths.
    // @contract Bigram collisions cannot bypass exact verification.
    pub fn search(&self, query: &str, limit: usize) -> Vec<EntryRef<'_>> {
        self.search_where(query, limit, |_| true)
    }

    /// Filter exact matches before counting them toward the result limit.
    /// Intended for catalogue overlays, not filesystem authorization.
    pub fn search_where(
        &self,
        query: &str,
        limit: usize,
        mut include: impl FnMut(&EntryRef<'_>) -> bool,
    ) -> Vec<EntryRef<'_>> {
        if query.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut results = Vec::new();
        self.visit_matches(
            query,
            || false,
            |entry| {
                if include(&entry) {
                    results.push(entry);
                }
                results.len() < limit
            },
        );
        results
    }

    /// Visit raw exact matches without collecting a candidate vector.
    /// Return false from the visitor to stop. Cancellation is checked even
    /// when there are no matches, at most 256 records apart.
    // @dev-id TDS-SEARCH-003
    // @purpose Stream exact candidates to a bounded consumer.
    // @reason Avoid allocating or prematurely limiting unverified matches.
    // @contract Raw metadata only; no filesystem authorization here.
    pub fn visit_matches<'a>(
        &'a self,
        query: &str,
        mut cancelled: impl FnMut() -> bool,
        mut visit: impl FnMut(EntryRef<'a>) -> bool,
    ) -> MatchVisit {
        if cancelled() {
            return MatchVisit::Cancelled;
        }
        if query.is_empty() {
            return MatchVisit::Complete;
        }
        let folded = query.to_lowercase();
        let grams = gram_mask(folded.as_bytes());
        let mut start = 0;
        for (ordinal, key) in self.keys.iter().enumerate() {
            if ordinal % 256 == 0 && cancelled() {
                return MatchVisit::Cancelled;
            }
            let end = key.folded_end as usize;
            if key.grams & grams == grams && self.folded_names[start..end].contains(folded.as_str())
            {
                let entry = self.get(ordinal).expect("index invariant");
                if !visit(entry) {
                    return MatchVisit::Stopped;
                }
            }
            start = end;
        }
        if cancelled() {
            MatchVisit::Cancelled
        } else {
            MatchVisit::Complete
        }
    }

    /// Estimated owned storage from vector/string capacities plus the
    /// index value itself. Excludes allocator overhead, RSS and build scratch.
    pub fn allocated_bytes(&self) -> usize {
        size_of::<Self>()
            + self.metadata.capacity() * size_of::<Metadata>()
            + self.keys.capacity() * size_of::<SearchKey>()
            + self.names.capacity() * size_of::<u16>()
            + self.folded_names.capacity()
    }
}

#[cfg(test)]
mod tests;
