// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/lib.rs
// Amac: NTFS kayit kontratini tanimlar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Platformlar arasi guvenli kayit parseri; Windows'a ozel I/O.
// Bagimli Oldugu Katman: Standard Library

//! Read-only NTFS metadata enumeration, separate from the search core.
//!
//! Records are sensitive, untrusted metadata, not authorized user-visible paths.
//! File references are meaningful only within the current opened volume session.

#![deny(unsafe_code)]

#[cfg(any(windows, test))]
mod journal;
#[cfg(any(windows, test))]
mod live;
#[cfg(any(windows, test))]
mod path;
#[cfg(any(windows, test))]
mod publication;
mod record;
#[cfg(any(windows, test))]
mod snapshot;
#[cfg(any(windows, test))]
mod verification;
pub use record::{decode_batch, Batch, FileReference, Record};

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows;
#[cfg(windows)]
pub use journal::JournalCheckpoint;
#[cfg(windows)]
pub use live::{DeltaLimits, LiveEntryRef, RefreshStatus};
#[cfg(windows)]
pub use path::{CandidateComponent, CandidateError, CandidatePath, PathLimits};
#[cfg(windows)]
pub use publication::{PublicationError, PublicationLimits, PublishedResults};
#[cfg(windows)]
pub use verification::VerificationError;
#[cfg(windows)]
pub use windows::{LiveNtfsIndex, NtfsEnumerator};

use std::io;

/// An explicitly selected drive letter, never an arbitrary device or UNC path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DriveLetter(u8);

impl DriveLetter {
    pub fn new(letter: char) -> io::Result<Self> {
        if !letter.is_ascii_alphabetic() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected an ASCII drive letter",
            ));
        }
        Ok(Self(letter.to_ascii_uppercase() as u8))
    }

    pub fn as_char(self) -> char {
        char::from(self.0)
    }

    #[cfg(any(windows, test))]
    fn device_path(self) -> [u16; 7] {
        // \\.\X: followed by one UTF-16 NUL.
        [92, 92, 46, 92, u16::from(self.0), 58, 0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_drive_letter_and_builds_only_volume_path() {
        let drive = DriveLetter::new('d').unwrap();
        assert_eq!(drive.as_char(), 'D');
        assert_eq!(drive.device_path(), [92, 92, 46, 92, 68, 58, 0]);
    }

    #[test]
    fn rejects_non_drive_characters() {
        for letter in ['/', '\\', ':', '.', '1', '\0', 'Ç'] {
            assert_eq!(
                DriveLetter::new(letter).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
        }
    }
}
