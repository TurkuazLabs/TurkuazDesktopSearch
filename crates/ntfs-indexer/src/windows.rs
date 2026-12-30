// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/windows.rs
// Amac: Windows NTFS kayitlarini salt okunur olarak getirir.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Salt okunur MFT ve USN gunlugu kontrol kodlari.
// Bagimli Oldugu Katman: Windows Kernel32

mod access;

use super::{decode_batch, Batch, DriveLetter, FileReference};
use crate::journal::{
    decode_info, decode_page, JournalCheckpoint, JournalInfo, JournalPage, JournalSource,
};
use crate::live::{DeltaLimits, LiveCatalogue, LiveEntryRef, RefreshStatus};
use crate::path::{CandidateError, CandidatePath, PathLimits};
use crate::publication::{self, PublicationError, PublicationLimits, PublishedResults};
use crate::verification::VerificationError;
use std::ffi::c_void;
use std::io;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::sync::atomic::AtomicBool;
use std::{ptr, slice};
use turkuaz_search_core::{IndexLimits, VolumeIndex};

const GENERIC_READ: u32 = 0x8000_0000;
const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_WRITE: u32 = 2;
const OPEN_EXISTING: u32 = 3;
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const FSCTL_ENUM_USN_DATA: u32 = 0x0009_00b3;
const FSCTL_READ_USN_JOURNAL: u32 = 0x0009_00bb;
const FSCTL_QUERY_USN_JOURNAL: u32 = 0x0009_00f4;
const ERROR_HANDLE_EOF: i32 = 38;
const BUFFER_BYTES: usize = 256 * 1024;

// MFT_ENUM_DATA_V0, as documented in winioctl.h.
#[repr(C)]
struct MftEnumData {
    start_file_reference_number: u64,
    low_usn: i64,
    high_usn: i64,
}

// READ_USN_JOURNAL_DATA_V0; no wait for new records.
#[repr(C)]
struct ReadJournalData {
    start_usn: i64,
    reason_mask: u32,
    return_only_on_close: u32,
    timeout: u64,
    bytes_to_wait_for: u64,
    journal_id: u64,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetVolumeInformationW(
        root: *const u16,
        volume_name: *mut u16,
        volume_name_size: u32,
        volume_serial: *mut u32,
        maximum_component_length: *mut u32,
        filesystem_flags: *mut u32,
        filesystem_name: *mut u16,
        filesystem_name_size: u32,
    ) -> i32;
    fn CreateFileW(
        name: *const u16,
        desired_access: u32,
        share_mode: u32,
        security_attributes: *mut c_void,
        creation_disposition: u32,
        flags: u32,
        template_file: RawHandle,
    ) -> RawHandle;
    fn DeviceIoControl(
        device: RawHandle,
        control_code: u32,
        input: *mut c_void,
        input_size: u32,
        output: *mut c_void,
        output_size: u32,
        bytes_returned: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
}

#[derive(Clone, Copy)]
enum State {
    Active(u64),
    Finished,
    Failed,
}

/// Synchronous, read-only enumeration of an explicitly selected NTFS volume.
///
/// Opening a volume may require administrator access. This library never
/// elevates privileges, creates a journal, starts a service, or scans
/// automatically. Results are sensitive metadata and MUST NOT be exposed to
/// an unprivileged client without an authorization layer.
pub struct NtfsEnumerator {
    drive: DriveLetter,
    handle: OwnedHandle,
    // Initialized, eight-byte-aligned storage reused across calls.
    buffer: Vec<u64>,
    state: State,
}

impl NtfsEnumerator {
    /// Open a local drive for read-only metadata operations.
    // @dev-id TDS-NTFS-002
    // @purpose Restrict the device path and access rights before enumeration.
    // @reason Avoid arbitrary device paths, network drives and write access.
    // @contract Explicit drive selection; no elevation or journal creation.
    pub fn open(drive: DriveLetter) -> io::Result<Self> {
        let root = [drive.as_char() as u16, 58, 92, 0];
        // SAFETY: root is a live, NUL-terminated UTF-16 drive root.
        let drive_type = unsafe { GetDriveTypeW(root.as_ptr()) };
        if !matches!(drive_type, DRIVE_FIXED | DRIVE_REMOVABLE) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "only local fixed or removable volumes are supported",
            ));
        }
        let mut filesystem_name = [0_u16; 32];
        // SAFETY: root is valid; the only non-null output names its full
        // initialized array; all other outputs are optional.
        let result = unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                filesystem_name.as_mut_ptr(),
                filesystem_name.len() as u32,
            )
        };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        if !filesystem_name.starts_with(&[78, 84, 70, 83, 0]) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "only NTFS volumes are supported",
            ));
        }

        let path = drive.device_path();
        // SAFETY: path is NUL-terminated and all optional pointers are null.
        // OPEN_EXISTING plus GENERIC_READ does not grant write access.
        let raw = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null_mut(),
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            )
        };
        if raw == -1_isize as RawHandle || raw.is_null() {
            return Err(io::Error::last_os_error());
        }

        // SAFETY: CreateFileW returned a new, valid, exclusively owned
        // handle; ownership is transferred once and closed by OwnedHandle.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        Ok(Self {
            drive,
            handle,
            buffer: vec![0; BUFFER_BYTES / size_of::<u64>()],
            state: State::Active(0),
        })
    }

    /// The selected drive, not a durable volume identity across remounts.
    pub fn drive(&self) -> DriveLetter {
        self.drive
    }

    /// Read one page. Only the OS's end-of-enumeration status returns None.
    ///
    /// Drop the enumerator to stop between pages. Calls are synchronous;
    /// in-flight kernel I/O cannot be cancelled through this API.
    /// After any error, discard the incomplete enumeration and reopen.
    // @dev-id TDS-NTFS-003
    // @purpose Advance enumeration only after complete page validation.
    // @reason Do not mistake incomplete or corrupt enumeration for success.
    // @contract A failed enumeration is terminal; the caller discards partial data.
    pub fn next_batch(&mut self) -> io::Result<Option<Batch>> {
        let cursor = match self.state {
            State::Active(cursor) => cursor,
            State::Finished => return Ok(None),
            State::Failed => {
                return Err(io::Error::other("enumeration previously failed"));
            }
        };
        match self.read_batch(cursor) {
            Ok(Some(batch)) => {
                self.state = State::Active(batch.next_cursor);
                Ok(Some(batch))
            }
            Ok(None) => {
                self.state = State::Finished;
                Ok(None)
            }
            Err(error) => {
                self.state = State::Failed;
                Err(error)
            }
        }
    }

    /// Consume a fresh enumeration into the compact index.
    ///
    /// A partial enumeration, I/O failure, capacity error or cancellation
    /// never returns a usable index. This is not a consistent filesystem
    /// snapshot or a permission-filtered catalogue.
    pub fn build_index(
        mut self,
        limits: IndexLimits,
        cancelled: impl FnMut() -> bool,
    ) -> io::Result<VolumeIndex> {
        if !matches!(self.state, State::Active(0)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "index requires a fresh enumeration",
            ));
        }
        super::snapshot::build_index(|| self.next_batch(), limits, cancelled)
    }

    /// Begin a tracked index on this exact open volume handle. Capture the
    /// journal cursor before enumeration and keep it for catch-up afterward.
    /// The returned object is not searchable until refresh reaches the tail.
    pub fn into_live_index(
        mut self,
        index_limits: IndexLimits,
        delta_limits: DeltaLimits,
        mut cancelled: impl FnMut() -> bool,
    ) -> io::Result<LiveNtfsIndex> {
        if !matches!(self.state, State::Active(0)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "live index requires a fresh enumeration",
            ));
        }
        let checkpoint = self.query()?.checkpoint();
        let base =
            super::snapshot::build_index(|| self.next_batch(), index_limits, &mut cancelled)?;
        self.query()?.validate(checkpoint)?;
        let catalogue = LiveCatalogue::new(base, checkpoint, delta_limits)?;
        Ok(LiveNtfsIndex {
            source: self,
            catalogue,
            bound_root: None,
        })
    }

    // Only fixed, read-only journal control codes and C-layout initialized
    // input structs are passed by the private JournalSource implementation.
    fn journal_control<T>(&mut self, code: u32, input: Option<&mut T>) -> io::Result<&[u8]> {
        let (input_ptr, input_size) = match input {
            Some(input) => (ptr::from_mut(input).cast::<c_void>(), size_of::<T>() as u32),
            None => (ptr::null_mut(), 0),
        };
        let mut returned = 0_u32;
        // SAFETY: live volume handle, initialized optional C-layout input,
        // and aligned initialized output buffer. Synchronous request;
        // pointers remain valid until it returns. The journal codes only read.
        let result = unsafe {
            DeviceIoControl(
                self.handle.as_raw_handle(),
                code,
                input_ptr,
                input_size,
                self.buffer.as_mut_ptr().cast(),
                BUFFER_BYTES as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        let returned = returned as usize;
        if returned > BUFFER_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "driver returned an invalid journal output length",
            ));
        }
        // SAFETY: byte length is checked against initialized allocation.
        Ok(unsafe { slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(), returned) })
    }

    fn read_batch(&mut self, cursor: u64) -> io::Result<Option<Batch>> {
        let mut input = MftEnumData {
            start_file_reference_number: cursor,
            low_usn: 0,
            high_usn: i64::MAX,
        };
        let mut returned = 0_u32;
        // SAFETY: the volume handle is live, the C-layout input is initialized,
        // the output points to BUFFER_BYTES of initialized aligned storage,
        // returned is writable, and this is synchronous (no overlapped pointer).
        // The sole control code enumerates metadata; it does not write the volume.
        let result = unsafe {
            DeviceIoControl(
                self.handle.as_raw_handle(),
                FSCTL_ENUM_USN_DATA,
                ptr::from_mut(&mut input).cast(),
                size_of::<MftEnumData>() as u32,
                self.buffer.as_mut_ptr().cast(),
                BUFFER_BYTES as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if result == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_HANDLE_EOF) {
                return Ok(None);
            }
            return Err(error);
        }
        let returned = returned as usize;
        if returned > BUFFER_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "driver returned an invalid output length",
            ));
        }
        // SAFETY: all buffer bytes are initialized; length is validated
        // against its allocation, and no mutable access occurs in decode_batch.
        let bytes = unsafe { slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(), returned) };
        decode_batch(bytes, cursor).map(Some)
    }
}

impl JournalSource for NtfsEnumerator {
    fn query(&mut self) -> io::Result<JournalInfo> {
        decode_info(self.journal_control::<()>(FSCTL_QUERY_USN_JOURNAL, None)?)
    }

    fn read(&mut self, checkpoint: JournalCheckpoint) -> io::Result<JournalPage> {
        let mut input = ReadJournalData {
            start_usn: checkpoint.next_usn,
            reason_mask: u32::MAX,
            return_only_on_close: 0,
            timeout: 0,
            bytes_to_wait_for: 0,
            journal_id: checkpoint.journal_id,
        };
        decode_page(
            self.journal_control(FSCTL_READ_USN_JOURNAL, Some(&mut input))?,
            checkpoint.next_usn,
        )
    }
}

/// An internal raw name catalogue attached to one open NTFS volume.
/// No background thread, persistence, automatic elevation or privilege broker.
pub struct LiveNtfsIndex {
    source: NtfsEnumerator,
    catalogue: LiveCatalogue,
    bound_root: Option<access::RootBinding>,
}

impl LiveNtfsIndex {
    /// Poll at most max_pages journal pages. Do not busy-loop at the tail.
    /// Any I/O, gap, malformed data or delta-limit error requires rebuilding.
    pub fn refresh(
        &mut self,
        max_pages: usize,
        cancelled: impl FnMut() -> bool,
    ) -> io::Result<RefreshStatus> {
        self.catalogue
            .refresh(&mut self.source, max_pages, cancelled)
    }

    /// Search only after a successful catch-up, as of the last known cursor.
    pub fn search(&self, query: &str, limit: usize) -> io::Result<Vec<LiveEntryRef<'_>>> {
        self.catalogue.search(query, limit)
    }

    /// Build only an untrusted relative candidate on the last caught-up catalogue.
    /// The caller must independently establish the full root reference on this
    /// exact opened volume. This does not perform native access or authorization;
    /// in particular it does not validate existing hard links or current ACLs.
    pub fn resolve_candidate(
        &self,
        root: FileReference,
        file: FileReference,
        limits: PathLimits,
    ) -> Result<CandidatePath<'_>, CandidateError> {
        self.catalogue.resolve_candidate(root, file, limits)
    }

    /// Bind a root to the original open volume using a GUID and a root
    /// reopened by full reference on that handle. Failure clears the binding.
    /// No privilege change; the probe is not an authorization decision.
    pub fn bind_root(&mut self) -> Result<FileReference, VerificationError> {
        self.bound_root = None;
        let binding = access::bind_root(self.source.drive, &self.source.handle)?;
        let reference = binding.reference();
        self.bound_root = Some(binding);
        Ok(reference)
    }

    /// Resolve a raw candidate using only the independently bound root.
    /// This still does NOT authorize publication.
    pub fn resolve_bound_candidate(
        &self,
        file: FileReference,
        limits: PathLimits,
    ) -> Result<CandidatePath<'_>, VerificationError> {
        let binding = self
            .bound_root
            .as_ref()
            .ok_or(VerificationError::UnboundRoot)?;
        Ok(self
            .catalogue
            .resolve_candidate(binding.reference(), file, limits)?)
    }

    /// Check a bounded candidate using the *current non-elevated process*
    /// token and handle-relative read access. Refuses any impersonation and
    /// elevated/high-integrity tokens. This is not a check for another user,
    /// a broker API, or a lasting access grant. Do not publish raw metadata.
    /// No content is read and no files are written; cancellation occurs
    /// between native opens/metadata checks, not during blocked kernel calls.
    pub fn verify_current_user_candidate(
        &self,
        file: FileReference,
        limits: PathLimits,
        cancel: &AtomicBool,
    ) -> Result<(), VerificationError> {
        access::require_normal_user()?;
        let binding = self
            .bound_root
            .as_ref()
            .ok_or(VerificationError::UnboundRoot)?;
        let candidate = self
            .catalogue
            .resolve_candidate(binding.reference(), file, limits)?;
        access::verify_current_user(binding, &candidate, cancel)
    }

    /// Search only for the current non-elevated process. Return owned relative
    /// UTF-16 paths after native verification, never raw candidate metadata.
    /// Results are bounded and best effort, not a cross-user broker response.
    pub fn search_current_user(
        &self,
        query: &str,
        limits: PublicationLimits,
        cancel: &AtomicBool,
    ) -> Result<PublishedResults, PublicationError> {
        access::require_normal_user().map_err(|_| PublicationError::Unavailable)?;
        let binding = self
            .bound_root
            .as_ref()
            .ok_or(PublicationError::Unavailable)?;
        let results = publication::publish(
            &self.catalogue,
            binding.reference(),
            query,
            limits,
            cancel,
            |candidate| access::verify_current_user(binding, candidate, cancel),
        )?;
        access::require_normal_user().map_err(|_| PublicationError::Unavailable)?;
        publication::check_cancel(cancel)?;
        Ok(results)
    }

    /// Estimated additional retained lookup storage, excluding allocator overhead.
    pub fn reference_lookup_bytes(&self) -> usize {
        self.catalogue.reference_lookup_bytes()
    }

    pub fn checkpoint(&self) -> Option<JournalCheckpoint> {
        self.catalogue.checkpoint()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    #[test]
    fn read_journal_data_v0_has_expected_abi() {
        assert_eq!(size_of::<ReadJournalData>(), 40);
        assert_eq!(offset_of!(ReadJournalData, start_usn), 0);
        assert_eq!(offset_of!(ReadJournalData, reason_mask), 8);
        assert_eq!(offset_of!(ReadJournalData, return_only_on_close), 12);
        assert_eq!(offset_of!(ReadJournalData, timeout), 16);
        assert_eq!(offset_of!(ReadJournalData, bytes_to_wait_for), 24);
        assert_eq!(offset_of!(ReadJournalData, journal_id), 32);
    }

    #[test]
    fn mft_enum_data_v0_has_expected_abi() {
        assert_eq!(size_of::<MftEnumData>(), 24);
        assert_eq!(offset_of!(MftEnumData, start_file_reference_number), 0);
        assert_eq!(offset_of!(MftEnumData, low_usn), 8);
        assert_eq!(offset_of!(MftEnumData, high_usn), 16);
    }
}
