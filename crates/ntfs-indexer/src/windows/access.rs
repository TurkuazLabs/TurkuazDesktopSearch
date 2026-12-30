// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/windows/access.rs
// Amac: Disk kokunu ve handle-goreli NTFS adayini Windows API ile denetler.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05d ayni disk oturumu, salt-okunur ve yetki sinirli dogrulama.
// Bagimli Oldugu Katman: Windows Native API | NTFS Verification Policy

use crate::path::{valid_component, CandidatePath};
use crate::verification::{check_identity, Identity, VerificationError, DIRECTORY};
use crate::{DriveLetter, FileReference};
use std::ffi::c_void;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

type Result<T> = std::result::Result<T, VerificationError>;
const SHARE_READ_WRITE: u32 = 3;
const SHARE_ALL: u32 = 7;
const READ_ATTRIBUTES: u32 = 0x80;
const READ_DATA_OR_LIST: u32 = 1;
const TRAVERSE: u32 = 0x20;
const SYNCHRONIZE: u32 = 0x0010_0000;
const DIRECTORY_FILE: u32 = 1;
const NON_DIRECTORY_FILE: u32 = 0x40;
const SYNCHRONOUS_IO_NONALERT: u32 = 0x20;
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const BACKUP_SEMANTICS: u32 = 0x0200_0000;
const OBJ_CASE_INSENSITIVE: u32 = 0x40;
const OBJ_DONT_REPARSE: u32 = 0x1000;
const STATUS_ACCESS_DENIED: i32 = 0xc0000022u32 as i32;
const TOKEN_QUERY: u32 = 8;
const ERROR_NO_TOKEN: i32 = 1008;
const FILE_ID_INFO_CLASS: u32 = 18;

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *const u16,
}

#[repr(C)]
struct ObjectAttributes {
    length: u32,
    root_directory: RawHandle,
    object_name: *mut UnicodeString,
    attributes: u32,
    security_descriptor: *mut c_void,
    security_qos: *mut c_void,
}

#[repr(C)]
struct IoStatusBlock {
    status_or_pointer: isize,
    information: usize,
}

#[repr(C)]
#[derive(Default)]
struct ByHandleInfo {
    attributes: u32,
    times: [u32; 6],
    volume_serial_low: u32,
    size_high: u32,
    size_low: u32,
    links: u32,
    index_high: u32,
    index_low: u32,
}

#[repr(C)]
#[derive(Default)]
struct FileIdInfo {
    volume_serial: u64,
    id: [u8; 16],
}

#[repr(C)]
struct FileIdDescriptor {
    size: u32,
    kind: u32,
    id: [u64; 2],
}

#[repr(C)]
struct MandatoryLabel {
    sid: *mut c_void,
    attributes: u32,
}

#[link(name = "ntdll")]
extern "system" {
    fn NtOpenFile(
        handle: *mut RawHandle,
        desired_access: u32,
        attributes: *mut ObjectAttributes,
        status: *mut IoStatusBlock,
        share_access: u32,
        open_options: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetVolumeNameForVolumeMountPointW(mount: *const u16, volume: *mut u16, size: u32) -> i32;
    fn GetFinalPathNameByHandleW(handle: RawHandle, path: *mut u16, size: u32, flags: u32) -> u32;
    fn GetFileInformationByHandle(handle: RawHandle, info: *mut ByHandleInfo) -> i32;
    fn GetFileInformationByHandleEx(
        handle: RawHandle,
        class: u32,
        info: *mut c_void,
        size: u32,
    ) -> i32;
    fn OpenFileById(
        volume_hint: RawHandle,
        id: *mut FileIdDescriptor,
        access: u32,
        share: u32,
        security: *mut c_void,
        flags: u32,
    ) -> RawHandle;
    fn GetCurrentProcess() -> RawHandle;
    fn GetCurrentThread() -> RawHandle;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: RawHandle, access: u32, token: *mut RawHandle) -> i32;
    fn OpenThreadToken(
        thread: RawHandle,
        access: u32,
        open_as_self: i32,
        token: *mut RawHandle,
    ) -> i32;
    fn GetTokenInformation(
        token: RawHandle,
        class: u32,
        buffer: *mut c_void,
        size: u32,
        returned: *mut u32,
    ) -> i32;
    fn IsValidSid(sid: *mut c_void) -> i32;
    fn GetSidSubAuthorityCount(sid: *mut c_void) -> *mut u8;
    fn GetSidSubAuthority(sid: *mut c_void, sub_authority: u32) -> *mut u32;
}

fn valid_handle(handle: RawHandle) -> bool {
    !handle.is_null() && handle != -1isize as RawHandle
}

fn cancelled(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(VerificationError::Cancelled)
    } else {
        Ok(())
    }
}

/// Contains only a successful same-volume root probe, never an access grant.
pub(super) struct RootBinding {
    guid: Vec<u16>,
    identity: Identity,
}

impl RootBinding {
    pub(super) fn reference(&self) -> FileReference {
        self.identity.file
    }
}

fn normalize_guid_root(units: &[u16]) -> Result<Vec<u16>> {
    // Only the OS's strict volume GUID root form is accepted. A final path
    // for any other directory, device or network path cannot be used as root.
    let text = String::from_utf16(units).map_err(|_| VerificationError::InvalidVolumeRoot)?;
    let bytes = text.as_bytes();
    if !matches!(bytes.len(), 48 | 49)
        || !bytes[..11].eq_ignore_ascii_case(br"\\?\Volume{")
        || bytes[47] != b'}'
        || (bytes.len() == 49 && bytes[48] != b'\\')
    {
        return Err(VerificationError::InvalidVolumeRoot);
    }
    for (index, byte) in bytes[11..47].iter().enumerate() {
        if if matches!(index, 8 | 13 | 18 | 23) {
            *byte != b'-'
        } else {
            !byte.is_ascii_hexdigit()
        } {
            return Err(VerificationError::InvalidVolumeRoot);
        }
    }
    let mut guid: Vec<_> = text[..48].to_ascii_lowercase().encode_utf16().collect();
    guid.push(u16::from(b'\\'));
    Ok(guid)
}

fn volume_guid(drive: DriveLetter) -> Result<Vec<u16>> {
    let root = [drive.as_char() as u16, 58, 92, 0];
    let mut buffer = [0u16; 64];
    // SAFETY: NUL-terminated root and fixed initialized output array.
    if unsafe {
        GetVolumeNameForVolumeMountPointW(root.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32)
    } == 0
    {
        return Err(VerificationError::InvalidVolumeRoot);
    }
    let length = buffer
        .iter()
        .position(|&unit| unit == 0)
        .ok_or(VerificationError::InvalidVolumeRoot)?;
    normalize_guid_root(&buffer[..length])
}

fn final_guid(handle: &OwnedHandle) -> Result<Vec<u16>> {
    let mut buffer = [0u16; 64];
    // SAFETY: Live handle and output buffer. VOLUME_NAME_GUID, normalized path.
    let length = unsafe {
        GetFinalPathNameByHandleW(
            handle.as_raw_handle(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            1,
        )
    } as usize;
    if length == 0 || length >= buffer.len() {
        return Err(VerificationError::InvalidVolumeRoot);
    }
    normalize_guid_root(&buffer[..length])
}

fn identity(handle: &OwnedHandle) -> Result<Identity> {
    let mut legacy = ByHandleInfo::default();
    let mut extended = FileIdInfo::default();
    // SAFETY: Live handle and writable initialized C-layout structures.
    if unsafe { GetFileInformationByHandle(handle.as_raw_handle(), &mut legacy) } == 0
        || unsafe {
            GetFileInformationByHandleEx(
                handle.as_raw_handle(),
                FILE_ID_INFO_CLASS,
                (&mut extended as *mut FileIdInfo).cast(),
                size_of::<FileIdInfo>() as u32,
            )
        } == 0
    {
        return Err(VerificationError::MetadataUnavailable);
    }
    Ok(Identity {
        volume_serial: extended.volume_serial,
        file: FileReference((u64::from(legacy.index_high) << 32) | u64::from(legacy.index_low)),
        attributes: legacy.attributes,
        links: legacy.links,
    })
}

// @dev-id TDS-VERIFY-002
// @purpose Open exactly one validated component relative to a live directory handle.
// @reason Avoid string-path traversal and parent replacement between opens.
// @contract No write/delete rights, no backup intent, no following reparse points.
fn open_native(
    parent: Option<&OwnedHandle>,
    name: &[u16],
    directory: bool,
    require_read_access: bool,
) -> Result<OwnedHandle> {
    if name.is_empty() || (parent.is_some() && !valid_component(name)) {
        return Err(VerificationError::OpenFailed);
    }
    let byte_length = name
        .len()
        .checked_mul(2)
        .and_then(|len| u16::try_from(len).ok())
        .ok_or(VerificationError::OpenFailed)?;
    let mut name = UnicodeString {
        length: byte_length,
        maximum_length: byte_length,
        buffer: name.as_ptr(),
    };
    let mut attributes = ObjectAttributes {
        length: size_of::<ObjectAttributes>() as u32,
        root_directory: parent.map_or(null_mut(), AsRawHandle::as_raw_handle),
        object_name: &mut name,
        attributes: if parent.is_some() {
            OBJ_DONT_REPARSE
        } else {
            OBJ_CASE_INSENSITIVE
        },
        security_descriptor: null_mut(),
        security_qos: null_mut(),
    };
    let mut status = IoStatusBlock {
        status_or_pointer: 0,
        information: 0,
    };
    let mut raw = null_mut();
    let access = READ_ATTRIBUTES
        | SYNCHRONIZE
        | if require_read_access {
            READ_DATA_OR_LIST | if directory { TRAVERSE } else { 0 }
        } else {
            0
        };
    let options = OPEN_REPARSE_POINT
        | SYNCHRONOUS_IO_NONALERT
        | if directory {
            DIRECTORY_FILE
        } else {
            NON_DIRECTORY_FILE
        };
    // SAFETY: Live parent (if present), validated single relative component or
    // internal absolute GUID root, initialized native structures. Synchronous
    // existing-object open, no FILE_OPEN_FOR_BACKUP_INTENT or write rights.
    let result = unsafe {
        NtOpenFile(
            &mut raw,
            access,
            &mut attributes,
            &mut status,
            SHARE_READ_WRITE,
            options,
        )
    };
    if result != 0 || !valid_handle(raw) {
        return Err(if result == STATUS_ACCESS_DENIED {
            VerificationError::AccessDenied
        } else {
            VerificationError::OpenFailed
        });
    }
    // SAFETY: Successful native open transfers a new exclusively owned handle.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

fn open_guid_root(guid: &[u16], read_access: bool) -> Result<OwnedHandle> {
    let mut native = normalize_guid_root(guid)?;
    // Win32 \\?\ becomes the NT namespace \??\. No caller-provided absolute path.
    native[1] = u16::from(b'?');
    open_native(None, &native, true, read_access)
}

fn open_root_by_id(hint: &OwnedHandle, file: FileReference) -> Result<OwnedHandle> {
    let mut id = FileIdDescriptor {
        size: size_of::<FileIdDescriptor>() as u32,
        kind: 0,
        id: [file.0, 0],
    };
    // SAFETY: Live volume hint, initialized FILE_ID_DESCRIPTOR (FileIdType).
    // This is only a root metadata probe, NEVER an access authorization.
    let raw = unsafe {
        OpenFileById(
            hint.as_raw_handle(),
            &mut id,
            READ_ATTRIBUTES,
            SHARE_ALL,
            null_mut(),
            BACKUP_SEMANTICS | OPEN_REPARSE_POINT,
        )
    };
    if !valid_handle(raw) {
        return Err(VerificationError::InvalidVolumeRoot);
    }
    // SAFETY: The successful Windows call returned a new owned handle.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

// @dev-id TDS-VERIFY-003
// @purpose Cross-check the drive GUID root with a root reopened using the original volume handle.
// @reason A drive letter, a serial alone or an assumed root record number is not a binding.
// @contract Reject on unavailable/mismatched root; never grants user access.
pub(super) fn bind_root(drive: DriveLetter, volume_hint: &OwnedHandle) -> Result<RootBinding> {
    let guid = volume_guid(drive)?;
    let root = open_guid_root(&guid, false)?;
    let expected = identity(&root)?;
    check_identity(expected, expected.volume_serial, expected.file, true)?;
    if expected.file.0 == 0 || final_guid(&root)? != guid {
        return Err(VerificationError::InvalidVolumeRoot);
    }
    let same_volume = open_root_by_id(volume_hint, expected.file)?;
    check_identity(
        identity(&same_volume)?,
        expected.volume_serial,
        expected.file,
        true,
    )?;
    if final_guid(&same_volume)? != guid || volume_guid(drive)? != guid {
        return Err(VerificationError::InvalidVolumeRoot);
    }
    Ok(RootBinding {
        guid,
        identity: expected,
    })
}

// Token shape is deliberately narrow: no impersonation, no elevated token,
// low/medium integrity only. This is NOT a broker or requester-token protocol.
fn normal_user() -> bool {
    // SAFETY: Pseudo process/thread handles are borrowed. Successful token
    // opens are converted to OwnedHandle and closed, including rejected tokens.
    unsafe {
        let mut thread_token = null_mut();
        if OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &mut thread_token) != 0 {
            if valid_handle(thread_token) {
                drop(OwnedHandle::from_raw_handle(thread_token));
            }
            return false;
        }
        if std::io::Error::last_os_error().raw_os_error() != Some(ERROR_NO_TOKEN) {
            return false;
        }
        let mut process_token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut process_token) == 0
            || !valid_handle(process_token)
        {
            return false;
        }
        let token = OwnedHandle::from_raw_handle(process_token);
        let mut elevation = 0u32;
        let mut length = 0u32;
        if GetTokenInformation(
            token.as_raw_handle(),
            20,
            (&mut elevation as *mut u32).cast(),
            4,
            &mut length,
        ) == 0
            || length != 4
            || elevation != 0
        {
            return false;
        }
        // Aligned storage for TOKEN_MANDATORY_LABEL and the SID it points to.
        let mut buffer = [0usize; 32];
        length = 0;
        if GetTokenInformation(
            token.as_raw_handle(),
            25,
            buffer.as_mut_ptr().cast(),
            size_of::<[usize; 32]>() as u32,
            &mut length,
        ) == 0
            || (length as usize) < size_of::<MandatoryLabel>()
        {
            return false;
        }
        let label = &*buffer.as_ptr().cast::<MandatoryLabel>();
        if label.sid.is_null() || IsValidSid(label.sid) == 0 {
            return false;
        }
        let count = GetSidSubAuthorityCount(label.sid);
        if count.is_null() || *count == 0 {
            return false;
        }
        let rid = GetSidSubAuthority(label.sid, u32::from(*count) - 1);
        !rid.is_null() && (0x1000..=0x2000).contains(&*rid)
    }
}

pub(super) fn require_normal_user() -> Result<()> {
    if normal_user() {
        Ok(())
    } else {
        Err(VerificationError::NotNormalUser)
    }
}

fn walk(
    root: OwnedHandle,
    expected: Identity,
    candidate: &CandidatePath<'_>,
    cancel: &AtomicBool,
) -> Result<()> {
    cancelled(cancel)?;
    check_identity(
        identity(&root).map_err(|_| VerificationError::InvalidVolumeRoot)?,
        expected.volume_serial,
        candidate.root(),
        true,
    )
    .map_err(|_| VerificationError::InvalidVolumeRoot)?;
    if expected.file != candidate.root() {
        return Err(VerificationError::InvalidVolumeRoot);
    }
    let mut handles = Vec::new();
    handles
        .try_reserve_exact(candidate.components().len() + 1)
        .map_err(|_| VerificationError::Allocation)?;
    handles.push(root);
    for component in candidate.components() {
        cancelled(cancel)?;
        let directory = component.attributes & DIRECTORY != 0;
        let handle = open_native(handles.last(), component.name, directory, true)?;
        check_identity(
            identity(&handle)?,
            expected.volume_serial,
            component.file,
            directory,
        )?;
        handles.push(handle);
    }
    // Retain the ancestor handles with no delete sharing throughout the walk.
    // Recheck observed metadata before returning. ACLs can still change;
    // this is a verification at access time, not an irrevocable access grant.
    for (component, handle) in candidate.components().iter().zip(&handles[1..]) {
        cancelled(cancel)?;
        check_identity(
            identity(handle)?,
            expected.volume_serial,
            component.file,
            component.attributes & DIRECTORY != 0,
        )?;
    }
    check_identity(
        identity(&handles[0]).map_err(|_| VerificationError::InvalidVolumeRoot)?,
        expected.volume_serial,
        candidate.root(),
        true,
    )
    .map_err(|_| VerificationError::InvalidVolumeRoot)?;
    cancelled(cancel)
}

pub(super) fn verify_current_user(
    binding: &RootBinding,
    candidate: &CandidatePath<'_>,
    cancel: &AtomicBool,
) -> Result<()> {
    cancelled(cancel)?;
    require_normal_user()?;
    let root =
        open_guid_root(&binding.guid, true).map_err(|_| VerificationError::InvalidVolumeRoot)?;
    if final_guid(&root)? != binding.guid {
        return Err(VerificationError::InvalidVolumeRoot);
    }
    walk(root, binding.identity, candidate, cancel)?;
    require_normal_user()?;
    cancelled(cancel)
}

#[cfg(test)]
mod tests;
