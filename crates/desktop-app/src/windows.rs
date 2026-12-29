// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/windows.rs
// Amac: Native Windows penceresi ve asenkron is yonetimi.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05 masaustu adayi.
// Bagimli Oldugu Katman: Presentation / Application

use crate::{
    appearance::{Appearance, Combo, CBN_SELCHANGE},
    cache_store::{self, CacheError, CacheMode, CacheStatus},
    native::*,
    native_theme as nt,
    source::{SourceKind, SourceSession},
    text,
    watch::{self, WatchedScan, Watcher},
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
    Arc,
};
use std::time::{Duration, Instant};
use turkuaz_desktop_search::theme::Preferences;
use turkuaz_desktop_search::{
    CaseMode, ChangeError, DirtyBatch, EntryFilter, FolderIndex, ScanError, ScopedSearchResults,
    SearchError, SearchRequest, QUERY_LIMIT,
};

const ROOT_EDIT: usize = 101;
const START: usize = 102;
const STOP: usize = 103;
const QUERY_EDIT: usize = 104;
const CACHE_MODE: usize = 105;
const CACHE_DELETE: usize = 106;
const KIND_FILTER: usize = 107;
const CASE_FILTER: usize = 108;
const SOURCE_MODE: usize = 109;
const SOURCE_POLL: Duration = Duration::from_secs(2);
const SOURCE_CHECK_TIMEOUT: Duration = Duration::from_secs(8);
const TIMER: usize = 1;
// Short input pause; one cancellable worker still bounds overlapping requests.
const DEBOUNCE: Duration = Duration::from_millis(100);

enum Reply {
    Scan(Result<WatchedScan, ScanError>),
    Reconciled(Result<FolderIndex, ChangeError>),
    SourceChecked(Result<(), ScanError>),
    CacheRemoved(Result<(), CacheError>),
    Search(SearchRequest, Result<ScopedSearchResults, SearchError>),
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum TaskKind {
    Scan,
    Search,
    Reconcile,
    CheckSource,
    RemoveCache,
}

struct Task {
    cancel: Arc<AtomicBool>,
    reply: Receiver<Reply>,
    kind: TaskKind,
}

impl Task {
    fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

struct View {
    root_label: Hwnd,
    source_mode: Combo,
    root: Hwnd,
    start: Hwnd,
    stop: Hwnd,
    cache_label: Hwnd,
    cache_mode: Combo,
    cache_delete: Hwnd,
    query_label: Hwnd,
    query: Hwnd,
    kind_label: Hwnd,
    kind_filter: Combo,
    case_label: Hwnd,
    case_filter: Combo,
    results: Hwnd,
    status: Hwnd,
    appearance: Appearance,
    index: Option<Arc<FolderIndex>>,
    cache_status: CacheStatus,
    cache_binding: Option<turkuaz_desktop_search::SnapshotBinding>,
    watcher: Option<Watcher>,
    source: Option<SourceSession>,
    last_source_check: Instant,
    dirty: DirtyBatch,
    live_updated: bool,
    live_gap: bool,
    task: Option<Task>,
    pending: Option<Instant>,
}

thread_local! {
    static VIEW: RefCell<Option<View>> = const { RefCell::new(None) };
}

impl View {
    fn new(hwnd: Hwnd, instance: Handle, preferences: Preferences) -> Option<Self> {
        let root_label = child(hwnd, instance, "STATIC", text::ROOT, 0, 0);
        let source_mode = Combo::new(hwnd, instance, SOURCE_MODE, &text::SOURCE_OPTIONS)?;
        source_mode.select(0);
        let root = child(
            hwnd,
            instance,
            "EDIT",
            "",
            ROOT_EDIT,
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        );
        let start = child(
            hwnd,
            instance,
            "BUTTON",
            text::START,
            START,
            WS_TABSTOP | nt::BS_OWNERDRAW,
        );
        let stop = child(
            hwnd,
            instance,
            "BUTTON",
            text::STOP,
            STOP,
            WS_TABSTOP | nt::BS_OWNERDRAW,
        );
        let cache_label = child(hwnd, instance, "STATIC", text::CACHE_LABEL, 0, 0);
        let cache_mode = Combo::new(hwnd, instance, CACHE_MODE, &text::CACHE_OPTIONS)?;
        cache_mode.select(0);
        let cache_delete = child(
            hwnd,
            instance,
            "BUTTON",
            text::CACHE_DELETE,
            CACHE_DELETE,
            WS_TABSTOP | nt::BS_OWNERDRAW,
        );
        let query_label = child(hwnd, instance, "STATIC", text::SEARCH, 0, 0);
        let query = child(
            hwnd,
            instance,
            "EDIT",
            "",
            QUERY_EDIT,
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        );
        let kind_label = child(hwnd, instance, "STATIC", text::KIND_LABEL, 0, 0);
        let kind_filter = Combo::new(hwnd, instance, KIND_FILTER, &text::KIND_OPTIONS)?;
        kind_filter.select(0);
        let case_label = child(hwnd, instance, "STATIC", text::CASE_LABEL, 0, 0);
        let case_filter = Combo::new(hwnd, instance, CASE_FILTER, &text::CASE_OPTIONS)?;
        case_filter.select(0);
        let results = child(
            hwnd,
            instance,
            "LISTBOX",
            "",
            0,
            WS_BORDER | WS_TABSTOP | WS_VSCROLL | WS_HSCROLL | LBS_NOINTEGRALHEIGHT,
        );
        let status = child(hwnd, instance, "STATIC", text::INITIAL, 0, 0);
        if [
            root_label,
            root,
            start,
            stop,
            cache_label,
            cache_delete,
            query_label,
            query,
            kind_label,
            case_label,
            results,
            status,
        ]
        .iter()
        .any(|handle| handle.is_null())
        {
            return None;
        }
        // SAFETY: These are valid, same-thread standard controls.
        unsafe {
            SendMessageW(root, EM_SETLIMITTEXT, 32767, 0);
            SendMessageW(query, EM_SETLIMITTEXT, QUERY_LIMIT, 0);
            SendMessageW(results, LB_SETHORIZONTALEXTENT, 4096, 0);
            EnableWindow(stop, 0);
            EnableWindow(query, 0);
            EnableWindow(kind_filter.0, 0);
            EnableWindow(case_filter.0, 0);
        }
        let appearance = Appearance::new(hwnd, instance, preferences)?;
        Some(Self {
            root_label,
            source_mode,
            root,
            start,
            stop,
            cache_label,
            cache_mode,
            cache_delete,
            query_label,
            query,
            kind_label,
            kind_filter,
            case_label,
            case_filter,
            results,
            status,
            appearance,
            index: None,
            cache_status: CacheStatus::Disabled,
            cache_binding: None,
            watcher: None,
            source: None,
            last_source_check: Instant::now(),
            dirty: DirtyBatch::default(),
            live_updated: false,
            live_gap: false,
            task: None,
            pending: None,
        })
    }

    fn layout(&self, width: i32, height: i32) {
        let width = width.max(580);
        let height = height.max(500);
        let input_width = width - 240;
        // SAFETY: All handles belong to the native window and stay alive throughout.
        unsafe {
            MoveWindow(self.root_label, 16, 14, width - 276, 20, 1);
            MoveWindow(self.source_mode.0, width - 252, 8, 236, 120, 1);
            MoveWindow(self.root, 16, 38, input_width, 28, 1);
            MoveWindow(self.start, input_width + 26, 38, 90, 28, 1);
            MoveWindow(self.stop, input_width + 126, 38, 90, 28, 1);
            MoveWindow(self.cache_label, 16, 78, 62, 22, 1);
            MoveWindow(self.cache_mode.0, 82, 74, width - 258, 120, 1);
            MoveWindow(self.cache_delete, width - 164, 74, 148, 28, 1);
            MoveWindow(self.query_label, 16, 116, width - 32, 20, 1);
            MoveWindow(self.query, 16, 140, width - 32, 30, 1);
            MoveWindow(self.kind_label, 16, 183, 48, 22, 1);
            MoveWindow(self.kind_filter.0, 64, 179, 150, 120, 1);
            MoveWindow(self.case_label, 230, 183, 58, 22, 1);
            MoveWindow(self.case_filter.0, 290, 179, width - 306, 120, 1);
            MoveWindow(self.results, 16, 218, width - 32, height - 394, 1);
            MoveWindow(self.status, 16, height - 166, width - 32, 32, 1);
        }
        self.appearance.layout(width, height);
    }

    fn controls(&self) {
        let scanning = self
            .task
            .as_ref()
            .is_some_and(|task| !matches!(task.kind, TaskKind::Search | TaskKind::CheckSource));
        // SAFETY: Same-thread control handles are valid until window destruction.
        unsafe {
            EnableWindow(self.root, i32::from(!scanning));
            EnableWindow(self.source_mode.0, i32::from(!scanning));
            EnableWindow(self.start, i32::from(self.task.is_none()));
            EnableWindow(self.cache_mode.0, i32::from(!scanning));
            EnableWindow(self.cache_delete, i32::from(self.task.is_none()));
            EnableWindow(self.stop, i32::from(self.task.is_some()));
            let search_enabled = i32::from(self.index.is_some() && !scanning);
            EnableWindow(self.query, search_enabled);
            EnableWindow(self.kind_filter.0, search_enabled);
            EnableWindow(self.case_filter.0, search_enabled);
        }
    }

    fn clear(&self) {
        clear_list(self.results);
    }

    fn launch(
        &mut self,
        kind: TaskKind,
        job: impl FnOnce(Arc<AtomicBool>) -> Reply + Send + 'static,
    ) -> bool {
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("tds-folder-worker".into())
            .spawn(move || {
                let outcome = job(worker_cancel);
                let _ = tx.send(outcome);
            });
        if spawned.is_err() {
            set_text(self.status, text::WORKER_ERROR);
            return false;
        }
        self.task = Some(Task {
            cancel,
            reply: rx,
            kind,
        });
        self.controls();
        true
    }

    fn start(&mut self) {
        if self.task.is_some() {
            return;
        }
        self.index = None;
        self.watcher = None;
        self.source = None;
        self.dirty = DirtyBatch::default();
        self.live_updated = false;
        self.live_gap = false;
        self.cache_status = CacheStatus::Disabled;
        self.cache_binding = None;
        self.pending = None;
        self.clear();
        let root = PathBuf::from(get_text(self.root));
        if turkuaz_desktop_search::root_shape(&root).is_none() {
            set_text(self.status, text::INVALID);
            self.controls();
            return;
        }
        let mode = CacheMode::from_selection(self.cache_mode.selected());
        let allow_network = self.source_mode.selected() == Some(1);
        set_text(self.status, text::SCANNING);
        self.launch(TaskKind::Scan, move |cancel| {
            Reply::Scan(watch::scan(&root, mode, allow_network, &cancel))
        });
        self.controls();
    }

    fn remove_cache(&mut self) {
        if self.task.is_some() {
            return;
        }
        self.pending = None;
        set_text(self.status, text::CACHE_REMOVING);
        self.launch(TaskKind::RemoveCache, move |cancel| {
            Reply::CacheRemoved(cache_store::remove_saved(&cancel))
        });
    }

    fn stop(&mut self) {
        if self
            .task
            .as_ref()
            .is_some_and(|task| matches!(task.kind, TaskKind::Reconcile | TaskKind::CheckSource))
        {
            self.invalidate_live();
            return;
        }
        if let Some(task) = &self.task {
            task.cancel();
            self.pending = None;
            self.clear();
            set_text(self.status, text::CANCELLING);
        }
    }

    fn root_changed(&mut self) {
        if let Some(task) = &self.task {
            task.cancel();
        }
        self.index = None;
        self.watcher = None;
        self.source = None;
        self.dirty = DirtyBatch::default();
        self.live_updated = false;
        self.live_gap = false;
        self.cache_status = CacheStatus::Disabled;
        self.cache_binding = None;
        self.pending = None;
        self.clear();
        set_text(self.status, text::INITIAL);
        self.controls();
    }

    fn request(&self) -> SearchRequest {
        let kind = match self.kind_filter.selected() {
            Some(1) => EntryFilter::Files,
            Some(2) => EntryFilter::Folders,
            _ => EntryFilter::Any,
        };
        let case = match self.case_filter.selected() {
            Some(1) => CaseMode::Turkish,
            Some(2) => CaseMode::Sensitive,
            _ => CaseMode::Unicode,
        };
        SearchRequest::new(get_text(self.query), kind, case)
    }

    fn query_changed(&mut self) {
        self.clear();
        if self.index.is_none() {
            return;
        }
        if let Some(task) = &self.task {
            if task.kind == TaskKind::Search {
                task.cancel();
            }
        }
        self.pending = Some(Instant::now());
        set_text(self.status, text::SEARCHING);
    }

    fn command(&mut self, wparam: usize) {
        let id = wparam & 0xffff;
        let notification = (wparam >> 16) & 0xffff;
        if self.appearance.command(id, notification) {
            return;
        }
        match (id, notification) {
            (START, 0) => self.start(),
            (STOP, 0) => self.stop(),
            (CACHE_DELETE, 0) => self.remove_cache(),
            (ROOT_EDIT, EN_CHANGE) | (SOURCE_MODE, CBN_SELCHANGE) => self.root_changed(),
            (QUERY_EDIT, EN_CHANGE)
            | (KIND_FILTER, CBN_SELCHANGE)
            | (CASE_FILTER, CBN_SELCHANGE) => self.query_changed(),
            _ => {}
        }
    }

    fn scan_status(&self) -> String {
        let Some(index) = &self.index else {
            return text::INITIAL.into();
        };
        if let Some(source) = self.source.filter(|source| source.transient_only()) {
            let label = match source.kind {
                SourceKind::Network => text::NETWORK_MEMORY,
                _ => text::EXTERNAL_MEMORY,
            };
            return format!("{}: {}  |  {}", text::INDEXED, index.stats().indexed, label);
        }
        let live = if self.watcher.is_some() {
            text::LIVE_ACTIVE
        } else {
            text::LIVE_UNAVAILABLE
        };
        if index.is_cached() {
            return format!(
                "{}: {}  |  {}",
                text::CACHE_RESTORED,
                index.stats().indexed,
                live
            );
        }
        if self.live_updated {
            return format!("{}: {}  |  {}", text::INDEXED, index.stats().indexed, live);
        }
        let status = format!(
            "{}: {}  |  {}: {}",
            text::INDEXED,
            index.stats().indexed,
            text::SKIPPED,
            index.stats().skipped
        );
        let status = match self.cache_status {
            CacheStatus::Saved => format!("{}  |  {}", status, text::CACHE_SAVED),
            CacheStatus::NotSaved => format!("{}  |  {}", status, text::CACHE_NOT_SAVED),
            _ => status,
        };
        format!("{}  |  {}", status, live)
    }

    fn accept_reply(&mut self, response: Reply) {
        match response {
            Reply::Scan(Ok(scan)) => {
                let outcome = scan.outcome;
                let index = outcome.index;
                let root = PathBuf::from(get_text(self.root));
                if index.root() != root.as_path() {
                    self.index = None;
                    self.clear();
                    set_text(self.status, text::INITIAL);
                    self.controls();
                    return;
                }
                self.cache_status = outcome.cache;
                self.cache_binding = scan
                    .watcher
                    .as_ref()
                    .map(Watcher::binding)
                    .or(outcome.binding);
                self.watcher = scan.watcher;
                self.source = Some(scan.source);
                self.last_source_check = Instant::now();
                self.index = Some(Arc::new(index));
                if !self.collect_changes() {
                    return;
                }
                set_text(
                    self.status,
                    &format!("{}  |  {}", self.scan_status(), text::EMPTY_QUERY),
                );
                self.controls();
                // SAFETY: query is a live control on the message thread.
                unsafe { SetFocus(self.query) };
                self.pending = Some(Instant::now());
            }
            Reply::Scan(Err(error)) => {
                let message = match error {
                    ScanError::InvalidRoot => text::INVALID,
                    ScanError::NetworkDisabled => text::NETWORK_DISABLED,
                    ScanError::UnreadableRoot => text::UNREADABLE,
                    ScanError::Cancelled => text::CANCELLED,
                    ScanError::Limit => text::LIMIT,
                };
                set_text(self.status, message);
            }
            Reply::Reconciled(Ok(index)) => {
                self.index = Some(Arc::new(index));
                self.live_updated = true;
                // The saved file, if any, still describes the earlier scan.
                self.cache_status = CacheStatus::Disabled;
                self.pending = Some(Instant::now());
                set_text(self.status, &self.scan_status());
            }
            Reply::Reconciled(Err(_)) => self.invalidate_live(),
            Reply::SourceChecked(Ok(())) => self.last_source_check = Instant::now(),
            Reply::SourceChecked(Err(_)) => self.invalidate_live(),
            Reply::CacheRemoved(outcome) => {
                if outcome.is_ok() {
                    if self.cache_status == CacheStatus::Saved {
                        self.cache_status = CacheStatus::Disabled;
                    }
                    set_text(self.status, text::CACHE_REMOVED);
                } else {
                    set_text(self.status, text::CACHE_REMOVE_FAILED);
                }
            }
            Reply::Search(request, outcome) => {
                let root = PathBuf::from(get_text(self.root));
                if !self.dirty.is_empty()
                    || self.live_gap
                    || self
                        .index
                        .as_ref()
                        .is_none_or(|index| index.root() != root.as_path())
                    || self.request() != request
                {
                    self.clear();
                    return;
                }
                self.clear();
                let (paths, limited) = match outcome {
                    Ok(batch) => {
                        let Some(paths) = batch.display_for_request(&root, &request) else {
                            set_text(self.status, text::WORKER_ERROR);
                            return;
                        };
                        (paths, batch.is_limited())
                    }
                    Err(error) => {
                        if error == SearchError::Unavailable
                            && (self.watcher.is_some() || self.source.is_some())
                        {
                            self.invalidate_live();
                            return;
                        }
                        let message = match error {
                            SearchError::Cancelled => text::CANCELLED,
                            SearchError::InvalidQuery => text::QUERY_INVALID,
                            SearchError::Unavailable => text::SEARCH_UNAVAILABLE,
                        };
                        set_text(self.status, message);
                        return;
                    }
                };
                let count = paths
                    .iter()
                    .filter(|path| add_result(self.results, path))
                    .count();
                let message = if count != paths.len() {
                    self.clear();
                    text::WORKER_ERROR.into()
                } else if limited {
                    format!("{}: {}  |  {}", text::RESULTS, count, text::SEARCH_LIMIT)
                } else if count == 0 {
                    text::NO_RESULT.into()
                } else {
                    format!("{}: {}", text::RESULTS, count)
                };
                set_text(
                    self.status,
                    &format!("{}  |  {}", message, self.scan_status()),
                );
            }
        }
    }

    fn invalidate_live(&mut self) {
        if let Some(task) = &self.task {
            task.cancel();
        }
        self.index = None;
        self.watcher = None;
        self.source = None;
        self.dirty = DirtyBatch::default();
        self.cache_binding = None;
        self.pending = None;
        self.live_gap = true;
        self.clear();
        set_text(self.status, text::LIVE_GAP);
        self.controls();
    }

    fn collect_changes(&mut self) -> bool {
        if let Some(watcher) = &self.watcher {
            if watcher.drain(&mut self.dirty).is_err() {
                self.invalidate_live();
                return false;
            }
        }
        if !self.dirty.is_empty() {
            self.clear();
            if let Some(task) = &self.task {
                if task.kind == TaskKind::Search {
                    task.cancel();
                }
            }
            set_text(self.status, text::LIVE_UPDATING);
        }
        !self.live_gap
    }

    // @dev-id TDS-UI-001
    // @purpose Keep filesystem work off the UI thread and reject stale results.
    // @reason Typing, cancelling or changing the root must not disclose older results.
    // @contract At most one background operation, with cooperative cancellation.
    fn tick(&mut self) {
        self.appearance.refresh(false);
        self.collect_changes();
        if let Some(task) = &self.task {
            let reply = task.reply.try_recv();
            let cancelled = task.cancel.load(Ordering::Relaxed);
            let kind = task.kind;
            match reply {
                Err(TryRecvError::Empty) => {
                    if kind == TaskKind::CheckSource
                        && self.source.is_some()
                        && self.last_source_check.elapsed() >= SOURCE_CHECK_TIMEOUT
                    {
                        self.invalidate_live();
                    }
                    return;
                }
                result => {
                    self.task = None;
                    if self.live_gap && kind != TaskKind::RemoveCache {
                        set_text(self.status, text::LIVE_GAP);
                    } else if cancelled {
                        if matches!(kind, TaskKind::Reconcile | TaskKind::CheckSource) {
                            self.invalidate_live();
                        } else if self.pending.is_none() && self.dirty.is_empty() {
                            set_text(self.status, text::CANCELLED);
                        }
                    } else if let Ok(response) = result {
                        self.accept_reply(response);
                    } else if matches!(kind, TaskKind::Reconcile | TaskKind::CheckSource) {
                        self.invalidate_live();
                    } else {
                        set_text(self.status, text::WORKER_ERROR);
                    }
                    self.controls();
                }
            }
        }
        if self.live_gap {
            return;
        }
        if !self.dirty.is_empty() {
            let (Some(index), Some(binding)) = (self.index.clone(), self.cache_binding) else {
                self.invalidate_live();
                return;
            };
            let batch = std::mem::take(&mut self.dirty);
            self.pending = None;
            set_text(self.status, text::LIVE_UPDATING);
            if !self.launch(TaskKind::Reconcile, move |cancel| {
                Reply::Reconciled(watch::reconcile(&index, binding, &batch, &cancel))
            }) {
                self.invalidate_live();
            }
            return;
        }
        if self.pending.is_none_or(|time| time.elapsed() < DEBOUNCE) {
            if self.pending.is_none()
                && self.watcher.is_none()
                && self.last_source_check.elapsed() >= SOURCE_POLL
            {
                if let (Some(source), Some(index)) = (self.source, self.index.clone()) {
                    self.last_source_check = Instant::now();
                    if !self.launch(TaskKind::CheckSource, move |cancel| {
                        Reply::SourceChecked(source.verify(index.root(), &cancel))
                    }) {
                        self.invalidate_live();
                    }
                }
            }
            return;
        }
        self.pending = None;
        let Some(index) = self.index.clone() else {
            return;
        };
        let request = self.request();
        if request.is_empty() {
            set_text(
                self.status,
                &format!("{}  |  {}", self.scan_status(), text::EMPTY_QUERY),
            );
            return;
        }
        let binding = self.cache_binding;
        let Some(source) = self.source else {
            self.invalidate_live();
            return;
        };
        self.launch(TaskKind::Search, move |cancel| {
            let outcome = watch::search(&index, binding, source, &request, &cancel);
            Reply::Search(request, outcome)
        });
    }
}

unsafe extern "system" fn window_proc(
    hwnd: Hwnd,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    // Win32 can synchronously reenter a window procedure during control updates.
    // A nested notification is ignored while the outer event owns the view.
    match message {
        nt::WM_ERASEBKGND => {
            let erased = VIEW.with(|cell| {
                cell.try_borrow().ok().is_some_and(|slot| {
                    slot.as_ref()
                        .and_then(|view| view.appearance.paint())
                        .is_some_and(|paint| paint.erase(hwnd, wparam as Handle))
                })
            });
            if erased {
                return 1;
            }
        }
        nt::WM_CTLCOLOREDIT | nt::WM_CTLCOLORLISTBOX | nt::WM_CTLCOLORSTATIC => {
            let brush = VIEW.with(|cell| {
                let slot = cell.try_borrow().ok()?;
                let view = slot.as_ref()?;
                let paint = view.appearance.paint()?;
                let control = lparam as Hwnd;
                let surface = message != nt::WM_CTLCOLORSTATIC
                    || control == view.root
                    || control == view.query
                    || control == view.source_mode.0
                    || control == view.cache_mode.0
                    || control == view.kind_filter.0
                    || control == view.case_filter.0
                    || view.appearance.is_input(control);
                // SAFETY: Control is from the current native color message.
                let disabled = unsafe { IsWindowEnabled(control) } == 0;
                Some(paint.control_color(wparam as Handle, surface, disabled))
            });
            if let Some(brush) = brush {
                return brush;
            }
        }
        nt::WM_DRAWITEM => {
            let drawn = VIEW.with(|cell| {
                let slot = cell.try_borrow().ok();
                let paint = slot
                    .as_ref()
                    .and_then(|slot| slot.as_ref())
                    .and_then(|view| view.appearance.paint());
                // SAFETY: This is the synchronous WM_DRAWITEM branch.
                unsafe { nt::draw_button(paint, lparam) }
            });
            if drawn {
                return 1;
            }
        }
        nt::WM_SETTINGCHANGE | nt::WM_SYSCOLORCHANGE | nt::WM_TIMECHANGE => {
            VIEW.with(|cell| {
                if let Ok(mut slot) = cell.try_borrow_mut() {
                    if let Some(view) = slot.as_mut() {
                        view.appearance.refresh(true);
                    }
                }
            });
        }
        WM_GETMINMAXINFO => {
            // SAFETY: Win32 supplies a valid writable MINMAXINFO for this message.
            let info = unsafe { &mut *(lparam as *mut MinMaxInfo) };
            info.min_track_size.x = 640;
            info.min_track_size.y = 570;
            return 0;
        }
        WM_DESTROY => {
            VIEW.with(|cell| {
                if let Ok(mut slot) = cell.try_borrow_mut() {
                    if let Some(view) = slot.take() {
                        if let Some(task) = view.task {
                            task.cancel();
                        }
                    }
                }
            });
            // SAFETY: Called on the window's message thread.
            unsafe { PostQuitMessage(0) };
            return 0;
        }
        WM_COMMAND | WM_TIMER | WM_SIZE => {
            VIEW.with(|cell| {
                if let Ok(mut slot) = cell.try_borrow_mut() {
                    if let Some(view) = slot.as_mut() {
                        match message {
                            WM_COMMAND => view.command(wparam),
                            WM_TIMER if wparam == TIMER => view.tick(),
                            WM_SIZE => view
                                .layout((lparam & 0xffff) as i32, ((lparam >> 16) & 0xffff) as i32),
                            _ => {}
                        }
                    }
                }
            });
            return 0;
        }
        WM_CLOSE => {
            // SAFETY: The synchronous WM_DESTROY cancels any outstanding job.
            unsafe { DestroyWindow(hwnd) };
            return 0;
        }
        _ => {}
    }
    // SAFETY: Forward all unhandled messages with their original parameters.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

pub fn run() {
    if !normal_token() {
        notice(text::ELEVATED);
        return;
    }
    // SAFETY: All window/control operations and the message loop use this thread.
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide("TurkuazDesktopSearchWindow");
        if instance.is_null() || !register(instance, &class, window_proc) {
            notice(text::WINDOW_ERROR);
            return;
        }
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide(text::TITLE).as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            900,
            700,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            notice(text::WINDOW_ERROR);
            return;
        }
        let Some(view) = View::new(hwnd, instance, nt::load_preferences()) else {
            DestroyWindow(hwnd);
            notice(text::WINDOW_ERROR);
            return;
        };
        VIEW.with(|cell| *cell.borrow_mut() = Some(view));
        if SetTimer(hwnd, TIMER, 50, null()) == 0 {
            DestroyWindow(hwnd);
            notice(text::WINDOW_ERROR);
            return;
        }
        ShowWindow(hwnd, 5);
        VIEW.with(|cell| {
            if let Some(view) = cell.borrow().as_ref() {
                SetFocus(view.root);
            }
        });
        let mut msg: Msg = std::mem::zeroed();
        loop {
            let result = GetMessageW(&mut msg, null_mut(), 0, 0);
            if result <= 0 {
                if result < 0 {
                    DestroyWindow(hwnd);
                    notice(text::WINDOW_ERROR);
                }
                break;
            }
            if IsDialogMessageW(hwnd, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_hidden_window_controls() {
        // SAFETY: Creates and destroys a hidden test window on this thread.
        // Only a synthetic temporary folder is searched; no raw-volume data access.
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = wide("TurkuazDesktopSearchFixture");
            assert!(register(instance, &class, window_proc));
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                wide(text::TITLE).as_ptr(),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                800,
                500,
                null_mut(),
                null_mut(),
                instance,
                null_mut(),
            );
            assert!(!hwnd.is_null());
            let mut view = View::new(hwnd, instance, Preferences::default());
            if let Some(view) = view.as_mut() {
                view.layout(780, 600);
                assert_eq!(view.source_mode.selected(), Some(0));
                view.source_mode.select(1);
                assert_eq!(view.source_mode.selected(), Some(1));
                view.source_mode.select(0);
                assert_eq!(view.cache_mode.selected(), Some(0));
                view.cache_mode.select(2);
                assert_eq!(view.cache_mode.selected(), Some(2));
                view.cache_mode.select(0);
                assert_eq!(view.kind_filter.selected(), Some(0));
                assert_eq!(view.case_filter.selected(), Some(0));
                view.kind_filter.select(1);
                view.case_filter.select(1);
                set_text(view.query, "Çözüm");
                assert_eq!(get_text(view.query), "Çözüm");
                assert!(add_result(view.results, &PathBuf::from("fixture.txt")));
                use turkuaz_desktop_search::theme::Selection;
                for selection in Selection::ALL {
                    view.appearance.preview(selection);
                    assert_eq!(get_text(view.query), "Çözüm");
                    assert_eq!(view.kind_filter.selected(), Some(1));
                    assert_eq!(view.case_filter.selected(), Some(1));
                    assert_eq!(SendMessageW(view.results, 0x018b, 0, 0), 1);
                }
                clear_list(view.results);
                view.kind_filter.select(0);
                view.case_filter.select(0);

                // Synthetic folder reply goes through the actual native list
                // publication path; changing controls rejects a stale reply.
                let root = std::env::temp_dir()
                    .join(format!("tds-ui-result-fixture-{}", std::process::id()));
                std::fs::create_dir(&root).unwrap();
                let file = root.join("Çözüm.txt");
                std::fs::write(&file, b"fixture").unwrap();
                let cancel = AtomicBool::new(false);
                let index = FolderIndex::scan(&root, &cancel).unwrap();
                set_text(view.root, &root.to_string_lossy());
                view.index = Some(Arc::new(index));
                set_text(view.query, "different");
                let request = SearchRequest::new("Çözüm", EntryFilter::Any, CaseMode::Unicode);
                let batch = view
                    .index
                    .as_ref()
                    .unwrap()
                    .search_request(&request, &cancel);
                view.accept_reply(Reply::Search(request, batch));
                assert_eq!(SendMessageW(view.results, 0x018b, 0, 0), 0);
                set_text(view.query, "Çözüm");
                let request = SearchRequest::new("Çözüm", EntryFilter::Any, CaseMode::Unicode);
                let batch = view
                    .index
                    .as_ref()
                    .unwrap()
                    .search_request(&request, &cancel);
                view.accept_reply(Reply::Search(request, batch));
                assert_eq!(SendMessageW(view.results, 0x018b, 0, 0), 1);
                let request = view.request();
                let batch = view
                    .index
                    .as_ref()
                    .unwrap()
                    .search_request(&request, &cancel);
                view.kind_filter.select(2);
                view.accept_reply(Reply::Search(request, batch));
                assert_eq!(SendMessageW(view.results, 0x018b, 0, 0), 0);
                view.kind_filter.select(0);
                let request = view.request();
                let batch = view
                    .index
                    .as_ref()
                    .unwrap()
                    .search_request(&request, &cancel);
                view.case_filter.select(2);
                view.accept_reply(Reply::Search(request, batch));
                assert_eq!(SendMessageW(view.results, 0x018b, 0, 0), 0);
                view.case_filter.select(0);
                view.dirty
                    .insert("Çözüm.txt".encode_utf16().collect())
                    .unwrap();
                let request = SearchRequest::new("Çözüm", EntryFilter::Any, CaseMode::Unicode);
                let batch = view
                    .index
                    .as_ref()
                    .unwrap()
                    .search_request(&request, &cancel);
                view.accept_reply(Reply::Search(request, batch));
                assert_eq!(SendMessageW(view.results, 0x018b, 0, 0), 0);
                view.dirty = DirtyBatch::default();
                set_text(view.root, "C:\\different-synthetic-root");
                let request = SearchRequest::new("Çözüm", EntryFilter::Any, CaseMode::Unicode);
                let batch = view
                    .index
                    .as_ref()
                    .unwrap()
                    .search_request(&request, &cancel);
                view.accept_reply(Reply::Search(request, batch));
                assert_eq!(SendMessageW(view.results, 0x018b, 0, 0), 0);
                view.command(SOURCE_MODE | (CBN_SELCHANGE << 16));
                assert!(view.index.is_none());
                view.invalidate_live();
                assert!(view.index.is_none());
                assert!(view.live_gap);
                assert_eq!(SendMessageW(view.results, 0x018b, 0, 0), 0);
                std::fs::remove_dir_all(root).unwrap();
            }
            DestroyWindow(hwnd);
            assert!(view.is_some());
        }
    }
}

#[cfg(test)]
mod runtime_tests;
