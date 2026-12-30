// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/journal.rs
// Amac: USN gunlugu sayfalari ve kontrol noktalarini dogrular.
// Modul - Rust
// Version: 0.1.0
// Aciklama: MFT cursor ile journal USN cursor farkli kontratlardir.
// Bagimli Oldugu Katman: NTFS Record Decoder

use crate::record::decode_records;
use crate::Record;
use std::io;

pub(crate) const FILE_CREATE: u32 = 0x0000_0100;
pub(crate) const FILE_DELETE: u32 = 0x0000_0200;
pub(crate) const RENAME_OLD_NAME: u32 = 0x0000_1000;
pub(crate) const RENAME_NEW_NAME: u32 = 0x0000_2000;
pub(crate) const HARD_LINK_CHANGE: u32 = 0x0001_0000;
pub(crate) const REPARSE_POINT_CHANGE: u32 = 0x0010_0000;
pub(crate) const CLOSE: u32 = 0x8000_0000;

const CURSOR_BYTES: usize = 8;
const JOURNAL_V0_BYTES: usize = 56;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// In-memory cursor for the currently open volume and journal instance.
/// This is not a restart token or a durable volume identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JournalCheckpoint {
    pub journal_id: u64,
    pub next_usn: i64,
}

#[derive(Clone, Copy)]
pub(crate) struct JournalInfo {
    pub id: u64,
    pub first: i64,
    pub next: i64,
    pub lowest_valid: i64,
}

impl JournalInfo {
    pub(crate) fn checkpoint(self) -> JournalCheckpoint {
        JournalCheckpoint {
            journal_id: self.id,
            next_usn: self.next,
        }
    }

    // @dev-id TDS-JOURNAL-001
    // @purpose Reject cursor reuse after journal recreation or truncation.
    // @reason A continued scan across a gap could retain removed names.
    pub(crate) fn validate(self, checkpoint: JournalCheckpoint) -> io::Result<()> {
        if checkpoint.journal_id != self.id
            || checkpoint.next_usn < self.first.max(self.lowest_valid)
            || checkpoint.next_usn > self.next
        {
            return Err(invalid("journal checkpoint invalid; rebuild required"));
        }
        Ok(())
    }
}

fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(
        bytes[offset..offset + 8]
            .try_into()
            .expect("validated field"),
    )
}

fn i64_at(bytes: &[u8], offset: usize) -> i64 {
    i64::from_le_bytes(
        bytes[offset..offset + 8]
            .try_into()
            .expect("validated field"),
    )
}

pub(crate) fn decode_info(bytes: &[u8]) -> io::Result<JournalInfo> {
    if bytes.len() < JOURNAL_V0_BYTES {
        return Err(invalid("truncated USN journal information"));
    }
    let info = JournalInfo {
        id: u64_at(bytes, 0),
        first: i64_at(bytes, 8),
        next: i64_at(bytes, 16),
        lowest_valid: i64_at(bytes, 24),
    };
    let max_usn = i64_at(bytes, 32);
    if info.first < 0
        || info.lowest_valid < 0
        || info.next < info.first.max(info.lowest_valid)
        || max_usn < info.next
    {
        return Err(invalid("invalid USN journal bounds"));
    }
    Ok(info)
}

pub(crate) struct JournalRecord {
    pub record: Record,
    pub reason: u32,
}

pub(crate) struct JournalPage {
    pub next_usn: i64,
    pub records: Vec<JournalRecord>,
}

// @dev-id TDS-JOURNAL-002
// @purpose Check signed USN cursor and strictly ordered V2 journal records.
// @reason MFT enumeration cursors are not journal offsets.
// @contract A header-only stationary page is valid only at journal tail.
pub(crate) fn decode_page(bytes: &[u8], start: i64) -> io::Result<JournalPage> {
    if bytes.len() < CURSOR_BYTES || start < 0 {
        return Err(invalid("invalid USN journal page header"));
    }
    let next_usn = i64_at(bytes, 0);
    if next_usn < start {
        return Err(invalid("USN journal cursor moved backwards"));
    }

    let mut records = Vec::new();
    let mut previous = None;
    decode_records(&bytes[CURSOR_BYTES..], |record, reason| {
        if reason == 0
            || record.usn < start
            || record.usn >= next_usn
            || previous.is_some_and(|usn| record.usn <= usn)
        {
            return Err(invalid("invalid USN journal record order or reason"));
        }
        previous = Some(record.usn);
        records.push(JournalRecord { record, reason });
        Ok(())
    })?;
    Ok(JournalPage { next_usn, records })
}

pub(crate) trait JournalSource {
    fn query(&mut self) -> io::Result<JournalInfo>;
    fn read(&mut self, checkpoint: JournalCheckpoint) -> io::Result<JournalPage>;
}

#[cfg(test)]
mod tests;
