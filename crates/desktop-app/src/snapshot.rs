// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/snapshot.rs
// Amac: Sinirli ve surumlu klasor indeks kaydi ve geri yukleme.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.06a yalniz bellek ici kodlama; diske yazmadan once kullanici korumasi gerekir.
// Bagimli Oldugu Katman: Scoped Folder Catalogue | Search Core

use super::{
    cancelled, no_reparse, results, root_shape, FolderIndex, RootShape, ScanStats, ENTRY_LIMIT,
};
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use turkuaz_search_core::{SearchIndex, MAX_RELATIVE_UNITS};

const MAGIC: &[u8; 8] = b"TDSFOLD\0";
const VERSION: u16 = 1;
const MAX_SCOPE_UNITS: usize = 32767;
pub const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;
const MAX_ABSOLUTE_UNITS: usize = 32 * 1024 * 1024;
const COUNT_OFFSET: usize = 12;
const CHECKSUM_BYTES: usize = 4;

/// Independently acquired filesystem identity of the selected directory.
/// The caller must obtain it from a trusted OS handle and recheck it across
/// the scan, creation and restore operations. Never accept the identity from
/// the serialized data, a user-supplied string, or the cache filename.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SnapshotBinding {
    pub volume_serial: u64,
    pub file_id: [u8; 16],
}

impl SnapshotBinding {
    fn valid(self) -> bool {
        self.volume_serial != 0 && self.file_id != [0; 16]
    }
}

/// Deliberately name-free errors; no paths or cache payloads in diagnostics.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SnapshotError {
    Cancelled,
    InvalidScope,
    ScopeMismatch,
    InvalidFormat,
    UnsupportedVersion,
    Checksum,
    Limit,
    Allocation,
    Unavailable,
}

impl std::fmt::Display for SnapshotError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "folder snapshot: {self:?}")
    }
}

impl std::error::Error for SnapshotError {}

fn check_cancel(cancel: &AtomicBool) -> Result<(), SnapshotError> {
    if cancelled(cancel) {
        Err(SnapshotError::Cancelled)
    } else {
        Ok(())
    }
}

fn scope_units(path: &Path) -> Result<Vec<u16>, SnapshotError> {
    #[cfg(windows)]
    let units: Vec<u16> = {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str().encode_wide().collect()
    };
    #[cfg(not(windows))]
    let units: Vec<u16> = path
        .to_str()
        .ok_or(SnapshotError::InvalidScope)?
        .encode_utf16()
        .collect();
    if units.is_empty() || units.len() > MAX_SCOPE_UNITS || units.contains(&0) {
        return Err(SnapshotError::InvalidScope);
    }
    Ok(units)
}

fn verified_scope(root: &Path) -> Result<std::path::PathBuf, SnapshotError> {
    if root_shape(root) != Some(RootShape::Disk) || !no_reparse(root) {
        return Err(SnapshotError::InvalidScope);
    }
    let canonical = fs::canonicalize(root).map_err(|_| SnapshotError::Unavailable)?;
    drop(fs::read_dir(root).map_err(|_| SnapshotError::Unavailable)?);
    Ok(canonical)
}

fn reserve(bytes: &mut Vec<u8>, extra: usize) -> Result<(), SnapshotError> {
    if bytes
        .len()
        .checked_add(extra)
        .is_none_or(|n| n > MAX_SNAPSHOT_BYTES)
    {
        return Err(SnapshotError::Limit);
    }
    bytes
        .try_reserve(extra)
        .map_err(|_| SnapshotError::Allocation)
}

fn put_units(bytes: &mut Vec<u8>, units: &[u16]) -> Result<(), SnapshotError> {
    let len = u16::try_from(units.len()).map_err(|_| SnapshotError::Limit)?;
    reserve(bytes, 2 + units.len() * 2)?;
    bytes.extend_from_slice(&len.to_le_bytes());
    for unit in units {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    Ok(())
}

fn add_absolute_units(
    total: &mut usize,
    root_len: usize,
    path_len: usize,
) -> Result<(), SnapshotError> {
    *total = total
        .checked_add(root_len + 1 + path_len)
        .filter(|n| *n <= MAX_ABSOLUTE_UNITS)
        .ok_or(SnapshotError::Limit)?;
    Ok(())
}

// CRC-32/ISO-HDLC (accidental corruption only, not cryptographic authentication).
const fn crc_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut index = 0;
    while index < table.len() {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 != 0 {
                (value >> 1) ^ 0xedb88320
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}
const CRC_TABLE: [u32; 256] = crc_table();

fn checksum(bytes: &[u8], cancel: &AtomicBool) -> Result<u32, SnapshotError> {
    let mut crc = u32::MAX;
    for chunk in bytes.chunks(64 * 1024) {
        check_cancel(cancel)?;
        for byte in chunk {
            crc = (crc >> 8) ^ CRC_TABLE[((crc ^ u32::from(*byte)) & 0xff) as usize];
        }
    }
    check_cancel(cancel)?;
    Ok(!crc)
}

struct Reader<'a> {
    remaining: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], SnapshotError> {
        let (head, rest) = self
            .remaining
            .split_at_checked(len)
            .ok_or(SnapshotError::InvalidFormat)?;
        self.remaining = rest;
        Ok(head)
    }

    fn u16(&mut self) -> Result<u16, SnapshotError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> Result<u32, SnapshotError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn units(&mut self, maximum: usize) -> Result<Vec<u16>, SnapshotError> {
        let len = usize::from(self.u16()?);
        if len == 0 || len > maximum {
            return Err(SnapshotError::InvalidFormat);
        }
        let raw = self.take(len * 2)?;
        let mut units = Vec::new();
        units
            .try_reserve_exact(len)
            .map_err(|_| SnapshotError::Allocation)?;
        units.extend(
            raw.chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]])),
        );
        Ok(units)
    }
}

impl FolderIndex {
    /// Encode sensitive candidate names in a bounded, versioned binary buffer.
    /// No disk I/O here. The future storage adapter must protect this buffer
    /// for the current user and independently verify the supplied root binding.
    // @dev-id TDS-CACHE-001
    // @purpose Snapshot relative path candidates and bind them to the selected root.
    // @reason Fast restart without retraversing every directory on restore.
    // @contract Cache data is stale/untrusted, never a permission or a live journal.
    pub fn encode_snapshot(
        &self,
        binding: SnapshotBinding,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, SnapshotError> {
        check_cancel(cancel)?;
        if !binding.valid() || self.cached {
            // Do not perpetuate stale cache data as a newly scanned snapshot.
            return Err(SnapshotError::InvalidScope);
        }
        if verified_scope(&self.root)? != self.canonical_root {
            return Err(SnapshotError::ScopeMismatch);
        }
        let root = scope_units(&self.root)?;
        let canonical = scope_units(&self.canonical_root)?;
        let mut bytes = Vec::new();
        reserve(&mut bytes, 40)?;
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&VERSION.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes()); // patched row count
        bytes.extend_from_slice(&binding.volume_serial.to_le_bytes());
        bytes.extend_from_slice(&binding.file_id);
        put_units(&mut bytes, &root)?;
        put_units(&mut bytes, &canonical)?;
        let mut count = 0u32;
        let mut absolute_units = 0;
        for path in self.index.paths() {
            check_cancel(cancel)?;
            let Some(relative) = results::relative_units(&self.root, path) else {
                // The normal folder result contract already omits these names.
                continue;
            };
            if count as usize == ENTRY_LIMIT {
                return Err(SnapshotError::Limit);
            }
            add_absolute_units(&mut absolute_units, root.len(), relative.len())?;
            put_units(&mut bytes, &relative)?;
            count += 1;
        }
        bytes[COUNT_OFFSET..COUNT_OFFSET + 4].copy_from_slice(&count.to_le_bytes());
        let crc = checksum(&bytes, cancel)?;
        reserve(&mut bytes, CHECKSUM_BYTES)?;
        bytes.extend_from_slice(&crc.to_le_bytes());
        if verified_scope(&self.root)? != self.canonical_root {
            return Err(SnapshotError::ScopeMismatch);
        }
        check_cancel(cancel)?;
        Ok(bytes)
    }

    /// Restore only to an explicitly selected, independently bound current root.
    /// Every row is revalidated structurally before insertion and the existing
    /// search path still performs current filesystem permission checks.
    // @dev-id TDS-CACHE-002
    // @purpose Reject invalid or mismatched snapshots before publishing any catalogue.
    // @reason Persisted names cannot select their own scope or grant access.
    // @contract No partial result; no automatic rescan or disk write in this codec.
    pub fn restore_snapshot(
        root: &Path,
        binding: SnapshotBinding,
        bytes: &[u8],
        cancel: &AtomicBool,
    ) -> Result<Self, SnapshotError> {
        check_cancel(cancel)?;
        if !binding.valid() {
            return Err(SnapshotError::InvalidScope);
        }
        if bytes.len() > MAX_SNAPSHOT_BYTES {
            return Err(SnapshotError::Limit);
        }
        let split = bytes
            .len()
            .checked_sub(CHECKSUM_BYTES)
            .ok_or(SnapshotError::InvalidFormat)?;
        let (body, stored_crc) = bytes.split_at(split);
        if checksum(body, cancel)? != u32::from_le_bytes(stored_crc.try_into().unwrap()) {
            return Err(SnapshotError::Checksum);
        }
        let canonical_root = verified_scope(root)?;
        let root_units = scope_units(root)?;
        let mut reader = Reader { remaining: body };
        if reader.take(MAGIC.len())? != MAGIC {
            return Err(SnapshotError::InvalidFormat);
        }
        if reader.u16()? != VERSION {
            return Err(SnapshotError::UnsupportedVersion);
        }
        if reader.u16()? != 0 {
            return Err(SnapshotError::UnsupportedVersion);
        }
        let count = reader.u32()? as usize;
        if count > ENTRY_LIMIT {
            return Err(SnapshotError::Limit);
        }
        if reader.take(8)? != binding.volume_serial.to_le_bytes()
            || reader.take(16)? != binding.file_id
            || reader.units(MAX_SCOPE_UNITS)? != root_units
            || reader.units(MAX_SCOPE_UNITS)? != scope_units(&canonical_root)?
        {
            return Err(SnapshotError::ScopeMismatch);
        }
        let mut index = SearchIndex::new();
        let mut absolute_units = 0;
        for _ in 0..count {
            check_cancel(cancel)?;
            let relative = reader.units(MAX_RELATIVE_UNITS)?;
            add_absolute_units(&mut absolute_units, root_units.len(), relative.len())?;
            let path =
                results::display_path(root, &relative).ok_or(SnapshotError::InvalidFormat)?;
            if !index.insert(path) {
                return Err(SnapshotError::InvalidFormat);
            }
        }
        if !reader.remaining.is_empty() {
            return Err(SnapshotError::InvalidFormat);
        }
        if verified_scope(root)? != canonical_root {
            return Err(SnapshotError::ScopeMismatch);
        }
        check_cancel(cancel)?;
        Ok(Self {
            root: root.to_path_buf(),
            canonical_root,
            stats: ScanStats {
                indexed: index.len(),
                skipped: 0,
            },
            cached: true,
            index,
        })
    }
}

#[cfg(test)]
mod tests;
