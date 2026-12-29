// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/source.rs
// Amac: Secilen konumun izin, tur ve oturum kimligini denetler.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.08 harici ve ag klasorleri icin gecici indeks.
// Bagimli Oldugu Katman: Win32 | Folder Backend

use crate::{cache_store, native::disk_drive_type};
use std::ffi::c_void;
use std::fs::{File, Metadata, OpenOptions};
use std::os::windows::{fs::MetadataExt, fs::OpenOptionsExt, io::AsRawHandle};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use turkuaz_desktop_search::{
    plain_path_metadata, root_shape, RootShape, ScanError, SnapshotBinding,
};

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;
const READ_ATTRIBUTES: u32 = 0x80;
const SHARE_ALL: u32 = 7;
const OPEN_DIRECTORY_NO_REPARSE: u32 = 0x0220_0000;
const REPARSE: u32 = 0x400;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceKind {
    Fixed,
    Removable,
    Optical,
    Network,
}

fn admit(kind: SourceKind, allow_network: bool) -> Result<SourceKind, ScanError> {
    if kind == SourceKind::Network && !allow_network {
        Err(ScanError::NetworkDisabled)
    } else {
        Ok(kind)
    }
}

fn drive_kind(code: u32) -> Result<SourceKind, ScanError> {
    match code {
        DRIVE_FIXED => Ok(SourceKind::Fixed),
        DRIVE_REMOVABLE => Ok(SourceKind::Removable),
        DRIVE_CDROM => Ok(SourceKind::Optical),
        DRIVE_REMOTE => Ok(SourceKind::Network),
        _ => Err(ScanError::InvalidRoot),
    }
}

// @dev-id TDS-SOURCE-001
// @purpose Admit only an explicitly selected ordinary drive or share.
// @reason UNC and mapped drives require an opt-in before directory I/O.
// @contract Classification and all identity checks belong to a worker.
pub fn classify(root: &Path, allow_network: bool) -> Result<SourceKind, ScanError> {
    let kind = match root_shape(root) {
        Some(RootShape::Network) => SourceKind::Network,
        Some(RootShape::Disk) => drive_kind(disk_drive_type(root).ok_or(ScanError::InvalidRoot)?)?,
        None => return Err(ScanError::InvalidRoot),
    };
    admit(kind, allow_network)
}

#[repr(C)]
#[derive(Default)]
struct FileInformation {
    attributes: u32,
    creation: [u32; 2],
    access: [u32; 2],
    write: [u32; 2],
    volume_serial: u32,
    size_high: u32,
    size_low: u32,
    links: u32,
    index_high: u32,
    index_low: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetFileInformationByHandle(handle: *mut c_void, info: *mut FileInformation) -> i32;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Identity {
    Full(SnapshotBinding),
    Legacy { volume: u32, file: u64 },
}

fn plain_directory(metadata: &Metadata) -> bool {
    metadata.is_dir() && metadata.file_attributes() & REPARSE == 0
}

fn plain_chain(root: &Path) -> bool {
    plain_path_metadata(root).is_ok_and(|metadata| plain_directory(&metadata))
}

fn identity(handle: &File) -> Result<Identity, ScanError> {
    if !handle
        .metadata()
        .is_ok_and(|metadata| plain_directory(&metadata))
    {
        return Err(ScanError::UnreadableRoot);
    }
    if let Ok(binding) = cache_store::binding_for_handle(handle) {
        return Ok(Identity::Full(binding));
    }
    // Legacy file identity is session-only and never written to snapshots.
    let mut info = FileInformation::default();
    // SAFETY: Live directory handle and the documented 13-DWORD output layout.
    let ok = unsafe { GetFileInformationByHandle(handle.as_raw_handle(), &mut info) };
    let file = (u64::from(info.index_high) << 32) | u64::from(info.index_low);
    if ok == 0 || info.volume_serial == 0 || file == 0 || info.attributes & REPARSE != 0 {
        return Err(ScanError::UnreadableRoot);
    }
    Ok(Identity::Legacy {
        volume: info.volume_serial,
        file,
    })
}

fn root_identity(root: &Path) -> Result<Identity, ScanError> {
    if !plain_chain(root) {
        return Err(ScanError::UnreadableRoot);
    }
    let handle = OpenOptions::new()
        .access_mode(READ_ATTRIBUTES)
        .share_mode(SHARE_ALL)
        .custom_flags(OPEN_DIRECTORY_NO_REPARSE)
        .open(root)
        .map_err(|_| ScanError::UnreadableRoot)?;
    let id = identity(&handle)?;
    if !plain_chain(root) {
        return Err(ScanError::UnreadableRoot);
    }
    Ok(id)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceSession {
    pub kind: SourceKind,
    identity: Identity,
    allow_network: bool,
}

impl SourceSession {
    pub fn open(root: &Path, allow_network: bool, cancel: &AtomicBool) -> Result<Self, ScanError> {
        Self::open_admitted(root, allow_network, false, cancel)
    }

    pub fn open_fixed(root: &Path, cancel: &AtomicBool) -> Result<Self, ScanError> {
        Self::open_admitted(root, false, true, cancel)
    }

    fn open_admitted(
        root: &Path,
        allow_network: bool,
        fixed_only: bool,
        cancel: &AtomicBool,
    ) -> Result<Self, ScanError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(ScanError::Cancelled);
        }
        let kind = classify(root, allow_network)?;
        // Check the admitted source class before any directory identity I/O.
        // A drive may have been remapped since the initial enumeration.
        if fixed_only && kind != SourceKind::Fixed {
            return Err(ScanError::InvalidRoot);
        }
        let identity = root_identity(root)?;
        let session = Self {
            kind,
            identity,
            allow_network,
        };
        session.verify(root, cancel)?;
        Ok(session)
    }

    pub fn transient_only(self) -> bool {
        self.kind != SourceKind::Fixed
    }

    // @dev-id TDS-SOURCE-002
    // @purpose Recheck source class and session identity before/after filesystem work.
    // @reason Disconnect, remap or replacement must invalidate the old catalogue.
    // @contract Best-effort identity check; not race-free or a network authentication boundary.
    pub fn verify(self, root: &Path, cancel: &AtomicBool) -> Result<(), ScanError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(ScanError::Cancelled);
        }
        if classify(root, self.allow_network)? != self.kind
            || root_identity(root).ok() != Some(self.identity)
        {
            return Err(ScanError::UnreadableRoot);
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(ScanError::Cancelled);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn drive_policy_rejects_unknown_and_requires_network_opt_in() {
        for code in [0, 1, 6, 99] {
            assert_eq!(drive_kind(code), Err(ScanError::InvalidRoot));
        }
        for (code, expected) in [
            (2, SourceKind::Removable),
            (3, SourceKind::Fixed),
            (5, SourceKind::Optical),
        ] {
            assert_eq!(admit(drive_kind(code).unwrap(), false), Ok(expected));
        }
        assert_eq!(
            admit(drive_kind(4).unwrap(), false),
            Err(ScanError::NetworkDisabled)
        );
        assert_eq!(admit(drive_kind(4).unwrap(), true), Ok(SourceKind::Network));
        let path = Path::new(r"\\example.invalid\documents");
        assert_eq!(classify(path, false), Err(ScanError::NetworkDisabled));
        assert_eq!(classify(path, true), Ok(SourceKind::Network));
    }

    #[test]
    fn automatic_fixed_source_refuses_network_before_identity_and_cancelled_input() {
        let root = Path::new(r"\\example.invalid\documents");
        let cancel = AtomicBool::new(false);
        assert_eq!(
            SourceSession::open_fixed(root, &cancel),
            Err(ScanError::NetworkDisabled)
        );
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            SourceSession::open_fixed(root, &cancel),
            Err(ScanError::Cancelled)
        );
    }

    #[test]
    fn nonfixed_sources_are_always_transient_and_legacy_abi_is_bounded() {
        assert_eq!(std::mem::size_of::<FileInformation>(), 52);
        for kind in [
            SourceKind::Fixed,
            SourceKind::Removable,
            SourceKind::Optical,
            SourceKind::Network,
        ] {
            let source = SourceSession {
                kind,
                identity: Identity::Legacy { volume: 1, file: 1 },
                allow_network: true,
            };
            assert_eq!(source.transient_only(), kind != SourceKind::Fixed);
        }
    }

    #[test]
    fn fixed_session_rejects_replaced_root_and_cancellation() {
        let root = std::env::temp_dir().join(format!("tds-source-fixture-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let cancel = AtomicBool::new(false);
        let session = SourceSession::open(&root, false, &cancel).unwrap();
        assert_eq!(session.kind, SourceKind::Fixed);
        assert!(session.verify(&root, &cancel).is_ok());
        let moved = root.with_extension("old");
        fs::rename(&root, &moved).unwrap();
        fs::create_dir(&root).unwrap();
        assert_eq!(
            session.verify(&root, &cancel),
            Err(ScanError::UnreadableRoot)
        );
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(session.verify(&root, &cancel), Err(ScanError::Cancelled));
        fs::remove_dir(&root).unwrap();
        fs::remove_dir(&moved).unwrap();
    }
}
