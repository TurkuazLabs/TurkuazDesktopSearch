// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/path.rs
// Amac: NTFS kimliklerinden sinirli aday yol zinciri cozumler.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05c ham metadata; yetkilendirme veya dosya I/O yok.
// Bagimli Oldugu Katman: Search Core | NTFS Live Catalogue

use crate::{live::LiveEntryRef, FileReference};
use std::io;
use std::mem::size_of;
use turkuaz_search_core::VolumeIndex;

const DIRECTORY: u32 = 0x10;
const REPARSE_POINT: u32 = 0x400;
const MAX_COMPONENT_UNITS: usize = 255;
const MAX_DEPTH: usize = 256;
const MAX_RELATIVE_UNITS: usize = 32760;
const SEPARATOR: u16 = b'\\' as u16;

/// Compact, sorted lookup of full references to base ordinals. The live
/// overlay must take precedence over this immutable lookup.
pub(crate) struct ReferenceLookup {
    entries: Vec<(u64, u32)>,
}

impl ReferenceLookup {
    // @dev-id TDS-PATH-001
    // @purpose Find parent records without scanning the complete name index.
    // @reason Resolve only matching paths while bounding the retained lookup.
    // @contract Full reference bits are preserved; duplicate identities reject the base.
    pub(crate) fn build(base: &VolumeIndex) -> io::Result<Self> {
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(base.len())
            .map_err(io::Error::other)?;
        for ordinal in 0..base.len() {
            let entry = base.get(ordinal).expect("valid base ordinal");
            let index = u32::try_from(ordinal)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "base ordinal overflow"))?;
            entries.push((entry.file, index));
        }
        entries.sort_unstable_by_key(|entry| entry.0);
        if entries.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "duplicate baseline identity; live index unsupported",
            ));
        }
        Ok(Self { entries })
    }

    pub(crate) fn ordinal(&self, file: FileReference) -> Option<usize> {
        self.entries
            .binary_search_by_key(&file.0, |entry| entry.0)
            .ok()
            .map(|index| self.entries[index].1 as usize)
    }

    pub(crate) fn allocated_bytes(&self) -> usize {
        size_of::<Self>() + self.entries.capacity() * size_of::<(u64, u32)>()
    }
}

/// Per-candidate resource limits, independent of the catalogue and display limit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PathLimits {
    pub max_depth: usize,
    pub max_relative_units: usize,
}

impl PathLimits {
    pub(crate) fn valid(self) -> bool {
        (1..=MAX_DEPTH).contains(&self.max_depth)
            && (1..=MAX_RELATIVE_UNITS).contains(&self.max_relative_units)
    }
}

impl Default for PathLimits {
    fn default() -> Self {
        Self {
            max_depth: 128,
            max_relative_units: MAX_RELATIVE_UNITS,
        }
    }
}

/// Name-free failures: never attach raw filenames to diagnostic errors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CandidateError {
    InvalidLimits,
    NotCaughtUp,
    CatalogueInvalid,
    InvalidRoot,
    RootIsNotResult,
    MissingReference,
    NonDirectoryParent,
    ReparsePoint,
    InvalidComponent,
    Cycle,
    DepthLimit,
    LengthLimit,
    Allocation,
}

impl std::fmt::Display for CandidateError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "NTFS path candidate rejected: {self:?}")
    }
}

impl std::error::Error for CandidateError {}

/// Raw component plus full identity; intended for a later handle-based verifier.
/// These are observed catalogue attributes, not current access permissions.
pub struct CandidateComponent<'a> {
    pub file: FileReference,
    pub attributes: u32,
    pub name: &'a [u16],
}

/// Untrusted volume-relative candidate, borrowed from one caught-up catalogue.
/// This is NOT an OS-verified path, an ACL decision, or a user-visible result.
/// Do not pass it to a shell, append it to CWD, or publish it to an unprivileged
/// client. A native verifier must bind the actual volume and root, open each
/// component under the requesting user's token and verify the identities.
pub struct CandidatePath<'a> {
    root: FileReference,
    components: Vec<CandidateComponent<'a>>,
    relative_units: usize,
}

impl<'a> CandidatePath<'a> {
    pub fn root(&self) -> FileReference {
        self.root
    }

    /// In root-to-leaf order, excluding the separately supplied root record.
    pub fn components(&self) -> &[CandidateComponent<'a>] {
        &self.components
    }

    pub fn relative_units(&self) -> usize {
        self.relative_units
    }

    /// Serialize exact UTF-16 units separated by one backslash. No drive,
    /// leading separator, namespace prefix or terminating NUL is inserted.
    /// Prefer verifying the individual components rather than opening this
    /// combined string. Actual native-path length constraints are additional.
    pub fn relative_utf16(&self) -> Result<Vec<u16>, CandidateError> {
        let mut path = Vec::new();
        path.try_reserve_exact(self.relative_units)
            .map_err(|_| CandidateError::Allocation)?;
        for (index, component) in self.components.iter().enumerate() {
            if index != 0 {
                path.push(SEPARATOR);
            }
            path.extend_from_slice(component.name);
        }
        Ok(path)
    }
}

fn ascii_eq(units: &[u16], ascii: &[u8]) -> bool {
    units.len() == ascii.len()
        && units.iter().zip(ascii).all(|(&unit, &byte)| {
            u8::try_from(unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(&byte))
        })
}

fn reserved_device(name: &[u16]) -> bool {
    // Device aliases remain special when followed by an extension. Conservatively
    // reject whitespace before the extension and legacy console/clock aliases.
    let mut stem = name
        .split(|unit| *unit == u16::from(b'.'))
        .next()
        .unwrap_or_default();
    while stem.last() == Some(&u16::from(b' ')) {
        stem = &stem[..stem.len() - 1];
    }
    let fixed: &[&[u8]] = &[
        b"CON", b"PRN", b"AUX", b"NUL", b"CONIN$", b"CONOUT$", b"CLOCK$",
    ];
    fixed.iter().any(|alias| ascii_eq(stem, alias))
        || (stem.len() == 4
            && (ascii_eq(&stem[..3], b"COM") || ascii_eq(&stem[..3], b"LPT"))
            && matches!(stem[3], 0x30..=0x39 | 0x00b9 | 0x00b2 | 0x00b3))
}

pub(crate) fn valid_component(name: &[u16]) -> bool {
    if name.is_empty()
        || name.len() > MAX_COMPONENT_UNITS
        || matches!(name.last().copied(), Some(0x20 | 0x2e))
        || name.iter().any(|&unit| {
            matches!(
                unit,
                0..=31 | 0x7f..=0x9f | 0x22 | 0x2a | 0x2f | 0x3a | 0x3c | 0x3e | 0x3f | 0x5c | 0x7c
            )
        })
        || std::char::decode_utf16(name.iter().copied()).any(|unit| unit.is_err())
    {
        return false;
    }
    !reserved_device(name)
}

// @dev-id TDS-PATH-002
// @purpose Build a bounded, exact-name parent chain toward an explicitly supplied root.
// @reason Reject ambiguous and unsafe metadata before any future native access check.
// @contract Only raw relative candidates; no implicit root inference, IO, or authorization.
pub(crate) fn resolve<'a>(
    root: FileReference,
    file: FileReference,
    limits: PathLimits,
    mut lookup: impl FnMut(FileReference) -> Option<LiveEntryRef<'a>>,
) -> Result<CandidatePath<'a>, CandidateError> {
    if !limits.valid() {
        return Err(CandidateError::InvalidLimits);
    }
    if root == file {
        return Err(CandidateError::RootIsNotResult);
    }
    // The caller must have established the full root identity on this same
    // volume session. The self-parent record is an additional conservative check,
    // never a way to discover a root or establish volume provenance.
    let root_entry = lookup(root).ok_or(CandidateError::InvalidRoot)?;
    if root.0 == 0
        || root_entry.file != root.0
        || root_entry.parent != root.0
        || root_entry.attributes & DIRECTORY == 0
        || root_entry.attributes & REPARSE_POINT != 0
    {
        return Err(CandidateError::InvalidRoot);
    }

    let mut components: Vec<CandidateComponent<'a>> = Vec::new();
    let mut total = 0usize;
    let mut current = file;
    while current != root {
        if components.iter().any(|component| component.file == current) {
            return Err(CandidateError::Cycle);
        }
        if components.len() >= limits.max_depth {
            return Err(CandidateError::DepthLimit);
        }
        let entry = lookup(current)
            .filter(|entry| entry.file == current.0)
            .ok_or(CandidateError::MissingReference)?;
        if entry.attributes & REPARSE_POINT != 0 {
            return Err(CandidateError::ReparsePoint);
        }
        if !components.is_empty() && entry.attributes & DIRECTORY == 0 {
            return Err(CandidateError::NonDirectoryParent);
        }
        if !valid_component(entry.name) {
            return Err(CandidateError::InvalidComponent);
        }
        total = total
            .checked_add(entry.name.len())
            .and_then(|sum| sum.checked_add(usize::from(!components.is_empty())))
            .filter(|sum| *sum <= limits.max_relative_units)
            .ok_or(CandidateError::LengthLimit)?;
        components
            .try_reserve(1)
            .map_err(|_| CandidateError::Allocation)?;
        components.push(CandidateComponent {
            file: current,
            attributes: entry.attributes,
            name: entry.name,
        });
        current = FileReference(entry.parent);
    }
    components.reverse();
    Ok(CandidatePath {
        root,
        components,
        relative_units: total,
    })
}

#[cfg(test)]
mod tests;
