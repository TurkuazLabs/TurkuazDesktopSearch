// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/cache_store.rs
// Amac: Windows kullanici baglaminda sifreli klasor snapshot depolama.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.06b acik secim, DPAPI, native kok kimligi ve sinirli dosya I/O.
// Bagimli Oldugu Katman: Folder Snapshot | Win32 API

use crate::native::{fixed_drive, normal_token};
use std::ffi::{c_void, OsString};
use std::fs::{self, Metadata, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use turkuaz_desktop_search::{
    plain_path_metadata, root_shape, FolderIndex, RootShape, ScanError, ScopedSearchResults,
    SearchError, SearchRequest, SnapshotBinding, MAX_SNAPSHOT_BYTES,
};

const CACHE_FILE: &str = "folder-v1.dpapi";
const VENDOR_DIR: &str = "TurkuazLabs";
const APP_DIR: &str = "TurkuazDesktopSearch";
const MAX_CIPHER_BYTES: usize = MAX_SNAPSHOT_BYTES + 1024 * 1024;
const PROTECT_UI_FORBIDDEN: u32 = 1;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_READ_ATTRIBUTES: u32 = 0x80;
const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_ALL: u32 = 7;
const FILE_ID_INFO_CLASS: u32 = 18;
const MAX_KNOWN_PATH_UNITS: usize = 32767;
const ENTROPY: &[u8] = b"TurkuazDesktopSearch/FolderSnapshot/V1";
static TEMP_SEQUENCE: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CacheError {
    Unavailable,
    Invalid,
    Cancelled,
}

type CacheResult<T> = Result<T, CacheError>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CacheMode {
    Transient,
    LoadOrBuild,
    Refresh,
}

impl CacheMode {
    pub fn from_selection(index: Option<usize>) -> Self {
        match index {
            Some(1) => Self::LoadOrBuild,
            Some(2) => Self::Refresh,
            _ => Self::Transient,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CacheStatus {
    Disabled,
    Restored,
    Saved,
    NotSaved,
}

pub struct ScanOutcome {
    pub index: FolderIndex,
    pub cache: CacheStatus,
    pub binding: Option<SnapshotBinding>,
}

fn check_cancel(cancel: &AtomicBool) -> CacheResult<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(CacheError::Cancelled)
    } else {
        Ok(())
    }
}

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const FOLDER_ID_LOCAL_APP_DATA: Guid = Guid {
    data1: 0xf1b32785,
    data2: 0x6fba,
    data3: 0x4fcf,
    data4: [0x9d, 0x55, 0x7b, 0x8e, 0x7f, 0x15, 0x70, 0x91],
};

#[repr(C)]
struct DataBlob {
    size: u32,
    data: *mut u8,
}

#[repr(C)]
#[derive(Default)]
struct FileIdInfo {
    volume_serial: u64,
    file_id: [u8; 16],
}

#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        input: *mut DataBlob,
        description: *const u16,
        entropy: *mut DataBlob,
        reserved: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        output: *mut DataBlob,
    ) -> i32;
    fn CryptUnprotectData(
        input: *mut DataBlob,
        description: *mut *mut u16,
        entropy: *mut DataBlob,
        reserved: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        output: *mut DataBlob,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
    fn GetFileInformationByHandleEx(
        file: *mut c_void,
        class: u32,
        info: *mut c_void,
        size: u32,
    ) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
    fn CoUninitialize();
    fn CoTaskMemFree(memory: *mut c_void);
}

#[link(name = "shell32")]
extern "system" {
    fn SHGetKnownFolderPath(
        id: *const Guid,
        flags: u32,
        token: *mut c_void,
        path: *mut *mut u16,
    ) -> i32;
}

struct DpapiOutput(DataBlob);

impl Drop for DpapiOutput {
    fn drop(&mut self) {
        if !self.0.data.is_null() {
            // SAFETY: DPAPI returned this allocation; LocalFree is its documented deallocator.
            unsafe { LocalFree(self.0.data.cast()) };
        }
    }
}

struct ComGuard;

impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: Created only after a successful matching CoInitializeEx on this thread.
        unsafe { CoUninitialize() };
    }
}

struct KnownPath(*mut u16);

impl Drop for KnownPath {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Shell returned this allocation using the COM task allocator.
            unsafe { CoTaskMemFree(self.0.cast()) };
        }
    }
}

// @dev-id TDS-CACHE-003
// @purpose Use noninteractive DPAPI with the current user's protection scope.
// @reason File names and selected roots are sensitive; do not write plaintext.
// @contract No machine-wide flag, no external key, bounded output; plaintext is still sensitive in RAM.
fn crypt(input: &mut [u8], encrypt: bool) -> CacheResult<Vec<u8>> {
    let (input_limit, output_limit) = if encrypt {
        (MAX_SNAPSHOT_BYTES, MAX_CIPHER_BYTES)
    } else {
        (MAX_CIPHER_BYTES, MAX_SNAPSHOT_BYTES)
    };
    if input.is_empty() || input.len() > input_limit {
        return Err(CacheError::Invalid);
    }
    let mut source = DataBlob {
        size: input.len() as u32,
        data: input.as_mut_ptr(),
    };
    let mut entropy_bytes = ENTROPY.to_vec();
    let mut entropy = DataBlob {
        size: entropy_bytes.len() as u32,
        data: entropy_bytes.as_mut_ptr(),
    };
    let mut output = DpapiOutput(DataBlob {
        size: 0,
        data: null_mut(),
    });
    // SAFETY: Both input buffers and structs stay alive through the synchronous API.
    // The OS allocates output; DpapiOutput owns it on every return path.
    let success = unsafe {
        if encrypt {
            CryptProtectData(
                &mut source,
                null(),
                &mut entropy,
                null_mut(),
                null_mut(),
                PROTECT_UI_FORBIDDEN,
                &mut output.0,
            )
        } else {
            CryptUnprotectData(
                &mut source,
                null_mut(),
                &mut entropy,
                null_mut(),
                null_mut(),
                PROTECT_UI_FORBIDDEN,
                &mut output.0,
            )
        }
    };
    let len = output.0.size as usize;
    if success == 0 || output.0.data.is_null() || len == 0 || len > output_limit {
        return Err(CacheError::Invalid);
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|_| CacheError::Unavailable)?;
    // SAFETY: Successful DPAPI call returned len readable bytes at this pointer.
    bytes.extend_from_slice(unsafe { std::slice::from_raw_parts(output.0.data, len) });
    Ok(bytes)
}

struct Encrypted(Vec<u8>);

fn protect(mut plain: Vec<u8>) -> CacheResult<Encrypted> {
    crypt(&mut plain, true).map(Encrypted)
}

fn unprotect(mut cipher: Encrypted) -> CacheResult<Vec<u8>> {
    crypt(&mut cipher.0, false)
}

fn local_app_data() -> CacheResult<PathBuf> {
    // SAFETY: A worker thread initializes COM before the known-folder call.
    // S_OK and S_FALSE both need a matching uninitialize; reject failures.
    if unsafe { CoInitializeEx(null_mut(), 0) } < 0 {
        return Err(CacheError::Unavailable);
    }
    let _com = ComGuard;
    let mut path = KnownPath(null_mut());
    // SAFETY: Fixed known-folder GUID, current-user token, writable pointer.
    if unsafe { SHGetKnownFolderPath(&FOLDER_ID_LOCAL_APP_DATA, 0, null_mut(), &mut path.0) } < 0
        || path.0.is_null()
    {
        return Err(CacheError::Unavailable);
    }
    // SAFETY: Successful shell call returns a NUL-terminated UTF-16 string.
    // Refuse an empty or overlong path.
    let mut len = 0;
    while len <= MAX_KNOWN_PATH_UNITS && unsafe { *path.0.add(len) } != 0 {
        len += 1;
    }
    if len == 0 || len > MAX_KNOWN_PATH_UNITS {
        return Err(CacheError::Invalid);
    }
    // SAFETY: The terminated allocation remains owned by KnownPath.
    let result = PathBuf::from(OsString::from_wide(unsafe {
        std::slice::from_raw_parts(path.0, len)
    }));
    check_directory(&result)?;
    Ok(result)
}

fn plain(metadata: &Metadata) -> bool {
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
}

fn check_directory(path: &Path) -> CacheResult<()> {
    if root_shape(path) != Some(RootShape::Disk)
        || !fixed_drive(path)
        || !plain_path_metadata(path).is_ok_and(|metadata| metadata.is_dir())
    {
        return Err(CacheError::Invalid);
    }
    Ok(())
}

// @dev-id TDS-CACHE-004
// @purpose Bind the selected folder to its full native identity, not a cache-supplied ID.
// @reason A drive letter or path can be reused by a different directory.
// @contract No content or write rights; same-user best-effort checks, not an ACL broker.
pub(crate) fn root_binding(root: &Path) -> CacheResult<SnapshotBinding> {
    check_directory(root)?;
    let handle = OpenOptions::new()
        .read(true)
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_ALL)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(root)
        .map_err(|_| CacheError::Unavailable)?;
    let binding = binding_for_handle(&handle)?;
    check_directory(root)?;
    Ok(binding)
}

pub(crate) fn binding_for_handle(handle: &fs::File) -> CacheResult<SnapshotBinding> {
    let metadata = handle.metadata().map_err(|_| CacheError::Unavailable)?;
    if !metadata.is_dir() || !plain(&metadata) {
        return Err(CacheError::Invalid);
    }
    let mut info = FileIdInfo::default();
    // SAFETY: Directory handle is alive, output is the documented FILE_ID_INFO layout.
    let success = unsafe {
        GetFileInformationByHandleEx(
            handle.as_raw_handle(),
            FILE_ID_INFO_CLASS,
            (&mut info as *mut FileIdInfo).cast(),
            std::mem::size_of::<FileIdInfo>() as u32,
        )
    };
    if success == 0 || info.volume_serial == 0 || info.file_id == [0; 16] {
        return Err(CacheError::Unavailable);
    }
    Ok(SnapshotBinding {
        volume_serial: info.volume_serial,
        file_id: info.file_id,
    })
}

struct Store {
    directory: PathBuf,
    binding: SnapshotBinding,
}

impl Store {
    fn at(directory: PathBuf) -> CacheResult<Self> {
        let binding = root_binding(&directory)?;
        Ok(Self { directory, binding })
    }

    // @dev-id TDS-CACHE-006
    // @purpose Keep reads, writes and removals bound to the opened cache directory.
    // @reason A same-name replacement must not redirect an existing Store operation.
    // @contract Native identity rechecks, not an atomic path authorization boundary.
    fn verify(&self) -> CacheResult<()> {
        if root_binding(&self.directory)? != self.binding {
            return Err(CacheError::Invalid);
        }
        Ok(())
    }

    fn locate(create: bool) -> CacheResult<Option<Self>> {
        let mut directory = local_app_data()?;
        for component in [VENDOR_DIR, APP_DIR] {
            check_directory(&directory)?;
            directory.push(component);
            match fs::symlink_metadata(&directory) {
                Ok(metadata) if metadata.is_dir() && plain(&metadata) => {}
                Ok(_) => return Err(CacheError::Invalid),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    if !create {
                        return Ok(None);
                    }
                    match fs::create_dir(&directory) {
                        Ok(()) => {}
                        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                        Err(_) => return Err(CacheError::Unavailable),
                    }
                }
                Err(_) => return Err(CacheError::Unavailable),
            }
            check_directory(&directory)?;
        }
        Self::at(directory).map(Some)
    }

    fn target(&self) -> CacheResult<(PathBuf, bool)> {
        self.verify()?;
        let path = self.directory.join(CACHE_FILE);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_file() && plain(&metadata) => Ok((path, true)),
            Ok(_) => Err(CacheError::Invalid),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok((path, false)),
            Err(_) => Err(CacheError::Unavailable),
        }
    }

    fn read(&self, cancel: &AtomicBool) -> CacheResult<Option<Encrypted>> {
        check_cancel(cancel)?;
        let (path, exists) = self.target()?;
        if !exists {
            return Ok(None);
        }
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(|_| CacheError::Unavailable)?;
        let metadata = file.metadata().map_err(|_| CacheError::Unavailable)?;
        if !metadata.is_file() || !plain(&metadata) || metadata.len() > MAX_CIPHER_BYTES as u64 {
            return Err(CacheError::Invalid);
        }
        let mut bytes = Vec::new();
        file.take(MAX_CIPHER_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| CacheError::Unavailable)?;
        if bytes.is_empty() || bytes.len() > MAX_CIPHER_BYTES {
            return Err(CacheError::Invalid);
        }
        self.verify()?;
        check_cancel(cancel)?;
        Ok(Some(Encrypted(bytes)))
    }

    // @dev-id TDS-CACHE-005
    // @purpose Replace only the application cache after a complete encrypted write.
    // @reason Retain the previous snapshot on pre-commit failures and avoid plaintext files.
    // @contract Exclusive same-directory temporary file; no elevated use or arbitrary target.
    fn write(&self, encrypted: &Encrypted, cancel: &AtomicBool) -> CacheResult<()> {
        check_cancel(cancel)?;
        if encrypted.0.is_empty() || encrypted.0.len() > MAX_CIPHER_BYTES {
            return Err(CacheError::Invalid);
        }
        let (target, _) = self.target()?;
        let temporary = self.directory.join(format!(
            "folder-v1-{}-{}.tmp",
            std::process::id(),
            TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(&temporary)
            .map_err(|_| CacheError::Unavailable)?;
        let mut cleanup = TemporaryFile {
            path: Some(temporary),
            binding: self.binding,
        };
        let written = file.write_all(&encrypted.0).and_then(|()| file.sync_all());
        drop(file);
        written.map_err(|_| CacheError::Unavailable)?;
        check_cancel(cancel)?;
        self.target()?;
        let path = cleanup.path.as_ref().ok_or(CacheError::Invalid)?;
        if !fs::symlink_metadata(path)
            .is_ok_and(|metadata| metadata.is_file() && plain(&metadata))
        {
            return Err(CacheError::Invalid);
        }
        check_cancel(cancel)?;
        fs::rename(path, target).map_err(|_| CacheError::Unavailable)?;
        cleanup.path = None;
        Ok(())
    }

    fn remove(&self, cancel: &AtomicBool) -> CacheResult<()> {
        check_cancel(cancel)?;
        let (path, exists) = self.target()?;
        if exists {
            self.verify()?;
            check_cancel(cancel)?;
            fs::remove_file(path).map_err(|_| CacheError::Unavailable)?;
        }
        Ok(())
    }
}

struct TemporaryFile {
    path: Option<PathBuf>,
    binding: SnapshotBinding,
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        if let Some(path) = &self.path {
            if path
                .parent()
                .is_some_and(|parent| root_binding(parent).ok() == Some(self.binding))
                && fs::symlink_metadata(path)
                    .is_ok_and(|metadata| metadata.is_file() && plain(&metadata))
            {
                let _ = fs::remove_file(path);
            }
        }
    }
}

fn try_restore(
    root: &Path,
    cancel: &AtomicBool,
) -> CacheResult<Option<(FolderIndex, SnapshotBinding)>> {
    check_cancel(cancel)?;
    let binding = root_binding(root)?;
    let Some(store) = Store::locate(false)? else {
        return Ok(None);
    };
    let Some(encrypted) = store.read(cancel)? else {
        return Ok(None);
    };
    let bytes = unprotect(encrypted)?;
    check_cancel(cancel)?;
    let index = FolderIndex::restore_snapshot(root, binding, &bytes, cancel)
        .map_err(|_| CacheError::Invalid)?;
    if root_binding(root)? != binding {
        return Err(CacheError::Invalid);
    }
    check_cancel(cancel)?;
    Ok(Some((index, binding)))
}

fn try_save(index: &FolderIndex, binding: SnapshotBinding, cancel: &AtomicBool) -> CacheResult<()> {
    check_cancel(cancel)?;
    if root_binding(index.root())? != binding {
        return Err(CacheError::Invalid);
    }
    let bytes = index
        .encode_snapshot(binding, cancel)
        .map_err(|_| CacheError::Invalid)?;
    if root_binding(index.root())? != binding {
        return Err(CacheError::Invalid);
    }
    let encrypted = protect(bytes)?;
    check_cancel(cancel)?;
    let store = Store::locate(true)?.ok_or(CacheError::Unavailable)?;
    if root_binding(index.root())? != binding {
        return Err(CacheError::Invalid);
    }
    store.write(&encrypted, cancel)
}

/// Existing scanner entry point, with explicit opt-in modes only.
pub fn scan(root: &Path, mode: CacheMode, cancel: &AtomicBool) -> Result<ScanOutcome, ScanError> {
    if mode == CacheMode::Transient {
        return FolderIndex::scan(root, cancel).map(|index| ScanOutcome {
            index,
            cache: CacheStatus::Disabled,
            binding: None,
        });
    }
    if !normal_token() {
        return Err(ScanError::UnreadableRoot);
    }
    if mode == CacheMode::LoadOrBuild {
        if let Ok(Some((index, binding))) = try_restore(root, cancel) {
            return Ok(ScanOutcome {
                index,
                cache: CacheStatus::Restored,
                binding: Some(binding),
            });
        }
    }
    if check_cancel(cancel).is_err() {
        return Err(ScanError::Cancelled);
    }
    let binding = root_binding(root).ok();
    let index = FolderIndex::scan(root, cancel)?;
    let cache = if binding.is_some_and(|binding| try_save(&index, binding, cancel).is_ok()) {
        CacheStatus::Saved
    } else {
        CacheStatus::NotSaved
    };
    if check_cancel(cancel).is_err() {
        return Err(ScanError::Cancelled);
    }
    Ok(ScanOutcome {
        index,
        cache,
        binding: None,
    })
}

/// A restored catalogue must still refer to the same native directory when searched.
pub fn search(
    index: &FolderIndex,
    binding: Option<SnapshotBinding>,
    request: &SearchRequest,
    cancel: &AtomicBool,
) -> Result<ScopedSearchResults, SearchError> {
    let check = || {
        if cancel.load(Ordering::Relaxed) {
            return Err(SearchError::Cancelled);
        }
        if (index.is_cached() && binding.is_none())
            || binding.is_some_and(|expected| root_binding(index.root()).ok() != Some(expected))
        {
            return Err(SearchError::Unavailable);
        }
        Ok(())
    };
    check()?;
    let results = index.search_request(request, cancel)?;
    check()?;
    Ok(results)
}

pub fn remove_saved(cancel: &AtomicBool) -> CacheResult<()> {
    check_cancel(cancel)?;
    if !normal_token() {
        return Err(CacheError::Unavailable);
    }
    if let Some(store) = Store::locate(false)? {
        store.remove(cancel)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
