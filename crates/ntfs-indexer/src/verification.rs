// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/verification.rs
// Amac: Native kimlik ve erisim denetiminin saf karar kurallarini tanimlar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05d yetki siniri; dosya sistemi I/O yok.
// Bagimli Oldugu Katman: NTFS Path Candidate

use crate::{path::CandidateError, FileReference};

pub(crate) const DIRECTORY: u32 = 0x10;
pub(crate) const REPARSE_POINT: u32 = 0x400;

#[derive(Clone, Copy)]
pub(crate) struct Identity {
    pub(crate) volume_serial: u64,
    pub(crate) file: FileReference,
    pub(crate) attributes: u32,
    pub(crate) links: u32,
}

/// Internal, name-free verification failures. Do not return per-candidate
/// errors or denial counts across a privilege boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VerificationError {
    UnboundRoot,
    InvalidVolumeRoot,
    NotNormalUser,
    Candidate(CandidateError),
    AccessDenied,
    OpenFailed,
    MetadataUnavailable,
    IdentityMismatch,
    ReparsePoint,
    TypeMismatch,
    AmbiguousHardLink,
    Cancelled,
    Allocation,
}

impl From<CandidateError> for VerificationError {
    fn from(error: CandidateError) -> Self {
        Self::Candidate(error)
    }
}

impl std::fmt::Display for VerificationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "NTFS native verification rejected: {self:?}")
    }
}

impl std::error::Error for VerificationError {}

// @dev-id TDS-VERIFY-001
// @purpose Compare the current handle identity with the expected full reference.
// @reason Reject replaced objects, wrong volumes, reparses and ambiguous file links.
// @contract No path/name comparison can replace this check; no authorization on its own.
pub(crate) fn check_identity(
    actual: Identity,
    volume_serial: u64,
    file: FileReference,
    directory: bool,
) -> Result<(), VerificationError> {
    if actual.volume_serial != volume_serial || actual.file != file {
        return Err(VerificationError::IdentityMismatch);
    }
    if actual.attributes & REPARSE_POINT != 0 {
        return Err(VerificationError::ReparsePoint);
    }
    if (actual.attributes & DIRECTORY != 0) != directory {
        return Err(VerificationError::TypeMismatch);
    }
    if !directory && actual.links != 1 {
        return Err(VerificationError::AmbiguousHardLink);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> Identity {
        Identity {
            volume_serial: 0x1122334455667788,
            file: FileReference(0x0003_0000_0000_0042),
            attributes: 0x20,
            links: 1,
        }
    }

    #[test]
    fn exact_full_identity_and_volume_checked() {
        let expected = file();
        assert_eq!(
            check_identity(expected, expected.volume_serial, expected.file, false),
            Ok(())
        );
        assert_eq!(
            check_identity(
                expected,
                expected.volume_serial ^ (1 << 40),
                expected.file,
                false
            ),
            Err(VerificationError::IdentityMismatch)
        );
        assert_eq!(
            check_identity(
                expected,
                expected.volume_serial,
                FileReference(expected.file.0 ^ (1 << 48)),
                false
            ),
            Err(VerificationError::IdentityMismatch)
        );
    }

    #[test]
    fn reparse_type_and_link_count_fail_closed() {
        let expected = file();
        let check = |actual, directory| {
            check_identity(actual, expected.volume_serial, expected.file, directory)
        };
        assert_eq!(
            check(
                Identity {
                    attributes: REPARSE_POINT,
                    ..expected
                },
                false
            ),
            Err(VerificationError::ReparsePoint)
        );
        assert_eq!(
            check(
                Identity {
                    attributes: DIRECTORY,
                    ..expected
                },
                false
            ),
            Err(VerificationError::TypeMismatch)
        );
        assert_eq!(check(expected, true), Err(VerificationError::TypeMismatch));
        for links in [0, 2, u32::MAX] {
            assert_eq!(
                check(Identity { links, ..expected }, false),
                Err(VerificationError::AmbiguousHardLink)
            );
        }
        assert_eq!(
            check(
                Identity {
                    attributes: DIRECTORY,
                    links: 2,
                    ..expected
                },
                true
            ),
            Ok(())
        );
    }

    #[test]
    fn failure_surface_is_name_free() {
        // Exercise every cross-platform error contract; native use is Windows-only.
        let errors = [
            VerificationError::UnboundRoot,
            VerificationError::InvalidVolumeRoot,
            VerificationError::NotNormalUser,
            VerificationError::from(CandidateError::Cycle),
            VerificationError::AccessDenied,
            VerificationError::OpenFailed,
            VerificationError::MetadataUnavailable,
            VerificationError::IdentityMismatch,
            VerificationError::ReparsePoint,
            VerificationError::TypeMismatch,
            VerificationError::AmbiguousHardLink,
            VerificationError::Cancelled,
            VerificationError::Allocation,
        ];
        for error in errors {
            assert!(error
                .to_string()
                .starts_with("NTFS native verification rejected:"));
        }
    }
}
