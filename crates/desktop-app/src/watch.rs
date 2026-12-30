// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/watch.rs
// Amac: Secili Windows klasoru icin sinirli degisiklik bildirimleri.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.06c overlapped watcher, iptal ve kayip bildirim kapisi.
// Bagimli Oldugu Katman: Win32 | Folder Catalogue

use crate::cache_store::{self, CacheMode, CacheStatus, ScanOutcome};
use crate::source::{SourceKind, SourceSession};
use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, SyncSender, TryRecvError},
    Arc,
};
use std::time::{Duration, Instant};
use turkuaz_desktop_search::{
    decode_notifications, ChangeError, DirtyBatch, FolderIndex, ScanError, ScopedSearchResults,
    SearchError, SearchRequest, SnapshotBinding, NOTIFY_BYTES,
};

const LIST_DIRECTORY: u32 = 1;
const READ_ATTRIBUTES: u32 = 0x80;
const SHARE_ALL: u32 = 7;
const BACKUP_SEMANTICS: u32 = 0x0200_0000;
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const OVERLAPPED_FLAG: u32 = 0x4000_0000;
const NAME_DIR_ATTRIBUTES_SECURITY: u32 = 0x0000_0107;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_TIMEOUT: u32 = 258;
const IO_PENDING: i32 = 997;
const QUEUE_CAPACITY: usize = 8;
const WAIT_MS: u32 = 50;
const POLL: Duration = Duration::from_millis(WAIT_MS as u64);
const START_TIMEOUT: Duration = Duration::from_secs(5);

#[repr(C)]
#[derive(Default)]
struct Overlapped {
    internal: usize,
    internal_high: usize,
    offset: u32,
    offset_high: u32,
    event: usize,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateEventW(
        attributes: *mut c_void,
        manual_reset: i32,
        initial: i32,
        name: *const u16,
    ) -> *mut c_void;
    fn ResetEvent(event: *mut c_void) -> i32;
    fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
    fn ReadDirectoryChangesW(
        handle: *mut c_void,
        buffer: *mut c_void,
        len: u32,
        subtree: i32,
        filter: u32,
        returned: *mut u32,
        overlapped: *mut Overlapped,
        completion: *mut c_void,
    ) -> i32;
    fn GetOverlappedResult(
        handle: *mut c_void,
        overlapped: *mut Overlapped,
        returned: *mut u32,
        wait: i32,
    ) -> i32;
    fn CancelIoEx(handle: *mut c_void, overlapped: *mut Overlapped) -> i32;
}

struct Operation {
    directory: File,
    completion: OwnedHandle,
    // DWORD-aligned, pinned by Box allocation for the lifetime of each I/O.
    buffer: Box<[UnsafeCell<u32>]>,
    overlapped: Box<UnsafeCell<Overlapped>>,
    pending: bool,
}

impl Operation {
    fn open(root: &Path) -> Result<(Self, SnapshotBinding), ChangeError> {
        let expected = cache_store::root_binding(root).map_err(|_| ChangeError::RefreshRequired)?;
        let directory = OpenOptions::new()
            .access_mode(LIST_DIRECTORY | READ_ATTRIBUTES)
            .share_mode(SHARE_ALL)
            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT | OVERLAPPED_FLAG)
            .open(root)
            .map_err(|_| ChangeError::RefreshRequired)?;
        if cache_store::binding_for_handle(&directory).ok() != Some(expected)
            || cache_store::root_binding(root).ok() != Some(expected)
        {
            return Err(ChangeError::RefreshRequired);
        }
        // SAFETY: Unnamed manual-reset event, initially clear, no inheritance.
        let event = unsafe { CreateEventW(null_mut(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            return Err(ChangeError::RefreshRequired);
        }
        // SAFETY: CreateEventW returned a new handle. Only this owner closes it.
        let completion = unsafe { OwnedHandle::from_raw_handle(event) };
        Ok((
            Self {
                directory,
                completion,
                buffer: (0..NOTIFY_BYTES / 4)
                    .map(|_| UnsafeCell::new(0))
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
                overlapped: Box::new(UnsafeCell::new(Overlapped::default())),
                pending: false,
            },
            expected,
        ))
    }

    fn arm(&mut self) -> Result<(), ChangeError> {
        if self.pending {
            return Err(ChangeError::RefreshRequired);
        }
        let event = self.completion.as_raw_handle();
        // SAFETY: No previous request is pending and this event is private.
        if unsafe { ResetEvent(event) } == 0 {
            return Err(ChangeError::RefreshRequired);
        }
        *self.overlapped.get_mut() = Overlapped {
            event: event as usize,
            ..Overlapped::default()
        };
        // SAFETY: One overlapped I/O on this handle; both allocations remain
        // alive and unmoved until completion is observed. No callback.
        let result = unsafe {
            ReadDirectoryChangesW(
                self.directory.as_raw_handle(),
                self.buffer.as_ptr().cast::<u32>().cast_mut().cast(),
                NOTIFY_BYTES as u32,
                1,
                NAME_DIR_ATTRIBUTES_SECURITY,
                null_mut(),
                self.overlapped.get(),
                null_mut(),
            )
        };
        if result == 0 && std::io::Error::last_os_error().raw_os_error() != Some(IO_PENDING) {
            return Err(ChangeError::RefreshRequired);
        }
        self.pending = true;
        Ok(())
    }

    // @dev-id TDS-WATCH-018
    // @purpose Wake on this operation's completion without delaying notifications.
    // @contract Timeout preserves the pending request for cancellation or retry.
    fn wait_batch(&mut self) -> Result<Option<DirtyBatch>, ChangeError> {
        if !self.pending {
            return Err(ChangeError::RefreshRequired);
        }
        // SAFETY: This worker owns the event until after the pending I/O drains.
        match unsafe { WaitForSingleObject(self.completion.as_raw_handle(), WAIT_MS) } {
            WAIT_OBJECT_0 => {}
            WAIT_TIMEOUT => return Ok(None),
            _ => return Err(ChangeError::RefreshRequired),
        }
        let mut returned = 0;
        // SAFETY: The current operation owns a live directory/OVERLAPPED; the
        // nonblocking call reports completion before we access the buffer.
        let result = unsafe {
            GetOverlappedResult(
                self.directory.as_raw_handle(),
                self.overlapped.get(),
                &mut returned,
                0,
            )
        };
        if result == 0 {
            // Drop still cancels/drains on any unexpected completion failure.
            return Err(ChangeError::RefreshRequired);
        }
        self.pending = false;
        if returned == 0 || returned as usize > NOTIFY_BYTES {
            return Err(ChangeError::RefreshRequired);
        }
        // SAFETY: The completed OS write initialized returned bytes at most;
        // the aligned buffer is owned by self and no request is pending.
        let bytes = unsafe {
            std::slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(), returned as usize)
        };
        decode_notifications(bytes).map(Some)
    }
}

impl Drop for Operation {
    fn drop(&mut self) {
        if self.pending {
            // SAFETY: CancelIoEx only requests cancellation. The subsequent
            // blocking completion wait keeps buffer/OVERLAPPED/handle alive.
            // Operation is confined to the watcher thread, never the UI.
            unsafe {
                CancelIoEx(self.directory.as_raw_handle(), self.overlapped.get());
                let mut returned = 0;
                GetOverlappedResult(
                    self.directory.as_raw_handle(),
                    self.overlapped.get(),
                    &mut returned,
                    1,
                );
            }
        }
    }
}

pub struct Watcher {
    cancel: Arc<AtomicBool>,
    lost: Arc<AtomicBool>,
    receiver: Receiver<DirtyBatch>,
    binding: SnapshotBinding,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

// @dev-id TDS-WATCH-001
// @purpose Arm a native selected-directory monitor before the initial scan.
// @reason Changes during enumeration must not silently disappear; queue loss is fatal.
// @contract Only the existing user-selected scope, bounded channel and no UI-thread blocking I/O.
fn monitor(
    root: PathBuf,
    cancel: &AtomicBool,
    ready: SyncSender<SnapshotBinding>,
    sender: SyncSender<DirtyBatch>,
) -> Result<(), ChangeError> {
    let (mut io, binding) = Operation::open(&root)?;
    io.arm()?;
    if ready.send(binding).is_err() {
        return Ok(());
    }
    let mut last_check = Instant::now();
    loop {
        if cancel.load(Ordering::Acquire) {
            return Ok(());
        }
        if last_check.elapsed() >= Duration::from_secs(1) {
            if cache_store::root_binding(&root).ok() != Some(binding) {
                return Err(ChangeError::RefreshRequired);
            }
            last_check = Instant::now();
        }
        if let Some(batch) = io.wait_batch()? {
            if cancel.load(Ordering::Acquire) {
                return Ok(());
            }
            io.arm()?;
            if sender.try_send(batch).is_err() {
                return Err(ChangeError::RefreshRequired);
            }
        }
    }
}

impl Watcher {
    fn start(root: &Path, task_cancel: &AtomicBool) -> Result<Self, ChangeError> {
        let cancel = Arc::new(AtomicBool::new(false));
        let lost = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        let failure = Arc::clone(&lost);
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let (sender, receiver) = mpsc::sync_channel(QUEUE_CAPACITY);
        let root = root.to_path_buf();
        std::thread::Builder::new()
            .name("tds-folder-watch".into())
            .spawn(move || {
                if monitor(root, &stop, ready_tx, sender).is_err() {
                    failure.store(true, Ordering::Release);
                }
            })
            .map_err(|_| ChangeError::RefreshRequired)?;
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            if task_cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
                cancel.store(true, Ordering::Release);
                return Err(ChangeError::RefreshRequired);
            }
            match ready_rx.recv_timeout(POLL) {
                Ok(binding) => {
                    return Ok(Self {
                        cancel,
                        lost,
                        receiver,
                        binding,
                    })
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    cancel.store(true, Ordering::Release);
                    return Err(ChangeError::RefreshRequired);
                }
            }
        }
    }

    pub fn binding(&self) -> SnapshotBinding {
        self.binding
    }

    pub fn drain(&self, batch: &mut DirtyBatch) -> Result<(), ChangeError> {
        if self.lost.load(Ordering::Acquire) {
            return Err(ChangeError::RefreshRequired);
        }
        // Drain at most one queue capacity per UI tick, even if a producer is busy.
        for _ in 0..QUEUE_CAPACITY {
            match self.receiver.try_recv() {
                Ok(page) => batch.merge(page)?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Err(ChangeError::RefreshRequired),
            }
        }
        if self.lost.load(Ordering::Acquire) {
            return Err(ChangeError::RefreshRequired);
        }
        Ok(())
    }
}

pub struct WatchedScan {
    pub outcome: ScanOutcome,
    pub watcher: Option<Watcher>,
    pub source: SourceSession,
}

pub fn scan(
    root: &Path,
    mode: CacheMode,
    allow_network: bool,
    cancel: &AtomicBool,
) -> Result<WatchedScan, ScanError> {
    let source = SourceSession::open(root, allow_network, cancel)?;
    if source.transient_only() {
        let index = if source.kind == SourceKind::Network {
            FolderIndex::scan_network(root, cancel)?
        } else {
            FolderIndex::scan(root, cancel)?
        };
        source.verify(root, cancel)?;
        return Ok(WatchedScan {
            outcome: ScanOutcome {
                index,
                cache: CacheStatus::Disabled,
                binding: None,
            },
            watcher: None,
            source,
        });
    }
    let watcher = Watcher::start(root, cancel).ok();
    source.verify(root, cancel)?;
    let outcome = cache_store::scan(root, mode, cancel)?;
    if watcher.as_ref().is_some_and(|watch| {
        cache_store::root_binding(root).ok() != Some(watch.binding())
            || outcome
                .binding
                .is_some_and(|binding| binding != watch.binding())
    }) {
        return Err(ScanError::UnreadableRoot);
    }
    source.verify(root, cancel)?;
    Ok(WatchedScan {
        outcome,
        watcher,
        source,
    })
}

pub fn search(
    index: &FolderIndex,
    binding: Option<SnapshotBinding>,
    source: SourceSession,
    request: &SearchRequest,
    cancel: &AtomicBool,
) -> Result<ScopedSearchResults, SearchError> {
    let verify = || {
        source.verify(index.root(), cancel).map_err(|error| {
            if error == ScanError::Cancelled {
                SearchError::Cancelled
            } else {
                SearchError::Unavailable
            }
        })
    };
    verify()?;
    let results = cache_store::search(index, binding, request, cancel)?;
    verify()?;
    Ok(results)
}

pub fn reconcile(
    index: &FolderIndex,
    binding: SnapshotBinding,
    batch: &DirtyBatch,
    cancel: &AtomicBool,
) -> Result<FolderIndex, ChangeError> {
    let verify = || {
        if cancel.load(Ordering::Relaxed) {
            return Err(ChangeError::Cancelled);
        }
        if cache_store::root_binding(index.root()).ok() != Some(binding) {
            return Err(ChangeError::RefreshRequired);
        }
        Ok(())
    };
    verify()?;
    let updated = index.reconcile(batch, cancel)?;
    verify()?;
    Ok(updated)
}

#[cfg(test)]
mod tests;
