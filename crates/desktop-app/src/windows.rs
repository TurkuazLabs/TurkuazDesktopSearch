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
    general::{GeneralIndex, GeneralSearch},
    menu,
    native::*,
    native_theme as nt,
    source::{SourceKind, SourceSession},
    startup::StartupScreen,
    text,
    watch::{self, WatchedScan, Watcher},
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc::{self, Receiver, TryRecvError},
    Arc,
};
use std::time::{Duration, Instant};
use turkuaz_desktop_search::theme::Preferences;
use turkuaz_desktop_search::{
    CaseMode, ChangeError, DirtyBatch, DisplayRow, EntryFilter, EntryKind, FolderIndex, ScanError,
    ScopedSearchResults, SearchError, SearchRequest, QUERY_LIMIT,
};

const ROOT_EDIT: usize = 101;
const START: usize = 102;
const STOP: usize = 103;
const QUERY_EDIT: usize = 104;
const BROWSE: usize = 105;
const GENERAL: usize = 106;
const KIND_FILTER: usize = 107;
const CASE_FILTER: usize = 108;
const RESULTS: usize = 109;
const REVEAL: usize = 110;
const LBN_SELCHANGE: usize = 1;
const LBN_DBLCLK: usize = 2;
const SOURCE_POLL: Duration = Duration::from_secs(2);
const SOURCE_CHECK_TIMEOUT: Duration = Duration::from_secs(8);
const TIMER: usize = 1;
// Short input pause; one cancellable worker still bounds overlapping requests.
const DEBOUNCE: Duration = Duration::from_millis(100);

enum Reply {
    Scan(Result<WatchedScan, ScanError>),
    GeneralScan(Result<GeneralIndex, ScanError>),
    GeneralSearch(SearchRequest, Result<GeneralSearch, SearchError>),
    Reconciled(Result<FolderIndex, ChangeError>),
    SourceChecked(Result<(), ScanError>),
    CacheRemoved(Result<(), CacheError>),
    Search(SearchRequest, Result<ScopedSearchResults, SearchError>),
    Revealed(bool),
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum TaskKind {
    Scan,
    GeneralScan,
    Search,
    Reconcile,
    CheckSource,
    RemoveCache,
    Reveal,
}

struct Task {
    cancel: Arc<AtomicBool>,
    reply: Receiver<Reply>,
    kind: TaskKind,
    scope_revision: u64,
}

impl Task {
    fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

struct View {
    hwnd: Hwnd,
    menu: menu::Menu,
    root_label: Hwnd,
    root: Hwnd,
    start: Hwnd,
    stop: Hwnd,
    browse: Hwnd,
    general_button: Hwnd,
    cache_mode: usize,
    allow_network: bool,
    query_label: Hwnd,
    query: Hwnd,
    kind_label: Hwnd,
    kind_filter: Combo,
    case_label: Hwnd,
    case_filter: Combo,
    results: Hwnd,
    name_header: Hwnd,
    location_header: Hwnd,
    reveal_button: Hwnd,
    published: Vec<DisplayRow>,
    status: Hwnd,
    appearance: Appearance,
    startup: StartupScreen,
    index: Option<Arc<FolderIndex>>,
    general: Option<Arc<GeneralIndex>>,
    general_progress: Option<Arc<AtomicUsize>>,
    #[cfg(test)]
    general_fixture_roots: Option<Vec<PathBuf>>,
    scope_revision: u64,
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
        let menu = menu::Menu::attach(hwnd)?;
        init_font(hwnd);
        let query_label = child(hwnd, instance, "STATIC", text::SEARCH, 0, 0);
        let query = child(
            hwnd,
            instance,
            "EDIT",
            "",
            QUERY_EDIT,
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        );
        let root_label = child(hwnd, instance, "STATIC", text::ROOT, 0, 0);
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
        let browse = child(
            hwnd,
            instance,
            "BUTTON",
            text::BROWSE,
            BROWSE,
            WS_TABSTOP | nt::BS_OWNERDRAW,
        );
        let general_button = child(
            hwnd,
            instance,
            "BUTTON",
            text::GENERAL,
            GENERAL,
            WS_TABSTOP | nt::BS_OWNERDRAW,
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
            RESULTS,
            WS_BORDER
                | WS_TABSTOP
                | WS_VSCROLL
                | LBS_NOINTEGRALHEIGHT
                | LBS_NOTIFY
                | LBS_OWNERDRAWFIXED
                | LBS_HASSTRINGS,
        );
        let name_header = child(hwnd, instance, "STATIC", text::NAME_HEADER, 0, 0);
        let location_header = child(hwnd, instance, "STATIC", text::LOCATION_HEADER, 0, 0);
        let reveal_button = child(
            hwnd,
            instance,
            "BUTTON",
            text::REVEAL,
            REVEAL,
            WS_TABSTOP | nt::BS_OWNERDRAW,
        );
        let status = child(hwnd, instance, "STATIC", text::INITIAL, 0, 0);
        if [
            root_label,
            root,
            start,
            stop,
            browse,
            general_button,
            query_label,
            query,
            kind_label,
            case_label,
            results,
            name_header,
            location_header,
            reveal_button,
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
            SendMessageW(results, LB_SETITEMHEIGHT, 0, 26);
            EnableWindow(stop, 0);
            // The empty location means general search; typing is ready immediately.
        }
        let appearance = Appearance::new(hwnd, instance, preferences)?;
        let startup = StartupScreen::new(hwnd, instance)?;
        let view = Self {
            hwnd,
            menu,
            root_label,
            root,
            start,
            stop,
            browse,
            general_button,
            cache_mode: 0,
            allow_network: false,
            query_label,
            query,
            kind_label,
            kind_filter,
            case_label,
            case_filter,
            results,
            name_header,
            location_header,
            reveal_button,
            published: Vec::new(),
            status,
            appearance,
            startup,
            index: None,
            general: None,
            general_progress: None,
            #[cfg(test)]
            general_fixture_roots: None,
            scope_revision: 0,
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
        };
        view.controls();
        view.sync_appearance_menu();
        view.layout_client();
        Some(view)
    }

    fn layout_client(&self) {
        let mut rect = Rect::default();
        // SAFETY: A live top-level window and initialized output rectangle.
        if unsafe { GetClientRect(self.hwnd, &mut rect) } != 0 {
            self.layout(rect.right - rect.left, rect.bottom - rect.top);
        }
    }

    fn sync_appearance_menu(&self) {
        self.menu.appearance(
            self.appearance.selection(),
            self.appearance.method_index(),
            self.appearance.settings_visible(),
        );
    }

    fn general_mode(&self) -> bool {
        get_text(self.root).is_empty()
    }

    fn workspace_controls(&self) -> [Hwnd; 15] {
        [
            self.query_label,
            self.query,
            self.root_label,
            self.root,
            self.start,
            self.browse,
            self.general_button,
            self.kind_label,
            self.kind_filter.0,
            self.case_label,
            self.case_filter.0,
            self.results,
            self.name_header,
            self.location_header,
            self.reveal_button,
        ]
    }

    // @dev-id TDS-STARTUP-001
    // @purpose Use the existing bounded general worker while hiding search controls.
    // @contract No alternate index, privilege or network admission.
    fn begin_startup(&mut self) {
        if self.startup.active() || self.task.is_some() || !self.general_mode() {
            return;
        }
        if !self.menu.set_visible(false) {
            set_text(self.status, text::WORKER_ERROR);
            return;
        }
        self.startup.begin();
        // SAFETY: Controls are live on this native UI thread.
        unsafe {
            for control in self.workspace_controls() {
                EnableWindow(control, 0);
                ShowWindow(control, SW_HIDE);
            }
            ShowWindow(self.status, SW_HIDE);
        }
        self.layout_client();
        self.start_general();
        if self.task.is_none() {
            self.finish_startup();
        }
    }

    fn finish_startup(&mut self) {
        if !self.startup.active() {
            return;
        }
        self.startup.finish();
        if !self.menu.set_visible(true) {
            // A missing menu is not a usable workspace.
            notice(text::WINDOW_ERROR);
            unsafe { PostMessageW(self.hwnd, WM_CLOSE, 0, 0) };
            return;
        }
        // SAFETY: Restore the same workspace and its existing controls.
        unsafe {
            for control in self.workspace_controls() {
                EnableWindow(control, 1);
                ShowWindow(control, SW_SHOW);
            }
            ShowWindow(self.status, SW_SHOW);
        }
        self.layout_client();
        self.controls();
        unsafe { SetFocus(self.query) };
    }

    fn layout(&self, width: i32, height: i32) {
        if self.startup.active() {
            self.startup.layout(width, height, self.stop);
            return;
        }
        let width = width.max(580);
        let height = height.max(480);
        let bottom = if self.appearance.settings_visible() {
            height - 126
        } else {
            height
        };
        let location_width = width - 280;
        // SAFETY: All handles belong to this live, same-thread native window.
        unsafe {
            MoveWindow(self.query_label, 16, 12, width - 32, 20, 1);
            MoveWindow(self.query, 16, 36, width - 246, 32, 1);
            MoveWindow(self.start, width - 220, 36, 110, 32, 1);
            MoveWindow(self.stop, width - 100, 36, 84, 32, 1);
            MoveWindow(self.root_label, 16, 79, width - 32, 20, 1);
            MoveWindow(self.root, 16, 102, location_width, 28, 1);
            MoveWindow(self.browse, location_width + 26, 102, 112, 28, 1);
            MoveWindow(self.general_button, location_width + 148, 102, 116, 28, 1);
            MoveWindow(self.kind_label, 16, 147, 48, 22, 1);
            MoveWindow(self.kind_filter.0, 64, 143, 150, 120, 1);
            MoveWindow(self.case_label, 230, 147, 58, 22, 1);
            MoveWindow(self.case_filter.0, 290, 143, width - 306, 120, 1);
            let split = 16 + nt::name_width(width - 34);
            MoveWindow(self.name_header, 24, 183, split - 32, 24, 1);
            MoveWindow(
                self.location_header,
                split + 8,
                183,
                (width - split - 204).max(80),
                24,
                1,
            );
            MoveWindow(self.reveal_button, width - 190, 177, 174, 29, 1);
            MoveWindow(self.results, 16, 211, width - 32, (bottom - 267).max(80), 1);
            MoveWindow(self.status, 16, bottom - 50, width - 32, 44, 1);
        }
        if self.appearance.settings_visible() {
            self.appearance.layout(width, height);
        }
    }

    fn controls(&self) {
        if self.startup.active() {
            // SAFETY: Only cancellation is available during the startup worker.
            unsafe { EnableWindow(self.stop, i32::from(self.task.is_some())) };
            return;
        }
        let scanning = self.task.as_ref().is_some_and(|task| {
            !matches!(
                task.kind,
                TaskKind::Search | TaskKind::CheckSource | TaskKind::Reveal
            )
        });
        let busy = self.task.is_some();
        let general = self.general_mode();
        let reveal = !busy && self.selected_row().is_some();
        // SAFETY: Same-thread control handles are valid until window destruction.
        unsafe {
            EnableWindow(self.root, i32::from(!scanning));
            EnableWindow(self.browse, i32::from(!busy));
            EnableWindow(self.general_button, i32::from(!busy));
            EnableWindow(self.start, i32::from(!busy));
            EnableWindow(self.stop, i32::from(busy));
            EnableWindow(self.reveal_button, i32::from(reveal));
            let search_enabled = i32::from(general || (self.index.is_some() && !scanning));
            EnableWindow(self.query, search_enabled);
            EnableWindow(self.kind_filter.0, search_enabled);
            EnableWindow(self.case_filter.0, search_enabled);
        }
        self.menu
            .search_state(busy, general, self.cache_mode, self.allow_network, reveal);
    }

    fn selected_row(&self) -> Option<&DisplayRow> {
        // SAFETY: A native selection index is only used against the current
        // published vector; no displayed string is interpreted as a command.
        let selected = unsafe { SendMessageW(self.results, LB_GETCURSEL, 0, 0) };
        self.published.get(usize::try_from(selected).ok()?)
    }

    fn clear(&mut self) {
        self.published.clear();
        clear_list(self.results);
        // SAFETY: The action is disabled immediately when rows are invalidated.
        unsafe { EnableWindow(self.reveal_button, 0) };
        self.controls();
    }

    fn reveal(&mut self) {
        if self.task.is_some() || self.live_gap || !self.dirty.is_empty() {
            return;
        }
        let Some(row) = self.selected_row().cloned() else {
            return;
        };
        let request = self.request();
        let general = self.general.clone();
        let index = self.index.clone();
        let binding = self.cache_binding;
        let source = self.source;
        set_text(self.status, text::REVEAL_CHECKING);
        self.launch(TaskKind::Reveal, move |cancel| {
            // Re-run the same bounded, authorized search, including the
            // current source identity and access checks. Never trust a
            // list string or an obsolete match as an Explorer argument.
            let verified = if let Some(general) = general {
                general
                    .search(&request, &cancel)
                    .ok()
                    .and_then(|batch| batch.display_for(&request))
                    .is_some_and(|(rows, _)| rows.contains(&row))
            } else if let (Some(index), Some(source)) = (index, source) {
                watch::search(&index, binding, source, &request, &cancel)
                    .ok()
                    .and_then(|batch| batch.display_rows_for_request(index.root(), &request))
                    .is_some_and(|rows| rows.contains(&row))
            } else {
                false
            };
            Reply::Revealed(verified && menu::reveal(&row.path, &cancel))
        });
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
            scope_revision: self.scope_revision,
        });
        self.controls();
        true
    }

    fn start(&mut self) {
        if self.task.is_some() {
            return;
        }
        self.index = None;
        self.general = None;
        self.general_progress = None;
        self.watcher = None;
        self.source = None;
        self.dirty = DirtyBatch::default();
        self.live_updated = false;
        self.live_gap = false;
        self.cache_status = CacheStatus::Disabled;
        self.cache_binding = None;
        self.pending = None;
        self.clear();
        if self.general_mode() {
            self.start_general();
            return;
        }
        let root = PathBuf::from(get_text(self.root));
        if turkuaz_desktop_search::root_shape(&root).is_none() {
            set_text(self.status, text::INVALID);
            self.controls();
            return;
        }
        let mode = CacheMode::from_selection(Some(self.cache_mode));
        let allow_network = self.allow_network;
        set_text(self.status, text::SCANNING);
        self.launch(TaskKind::Scan, move |cancel| {
            Reply::Scan(watch::scan(&root, mode, allow_network, &cancel))
        });
        self.controls();
    }

    fn start_general(&mut self) {
        if self.task.is_some() || !self.general_mode() {
            return;
        }
        self.general = None;
        self.live_gap = false;
        self.clear();
        let progress = Arc::new(AtomicUsize::new(0));
        let worker_progress = progress.clone();
        #[cfg(test)]
        let fixture_roots = self.general_fixture_roots.clone();
        self.general_progress = Some(progress);
        set_text(self.status, &format!("{}: 0", text::GENERAL_SCANNING));
        if !self.launch(TaskKind::GeneralScan, move |cancel| {
            #[cfg(test)]
            if let Some(roots) = fixture_roots {
                return Reply::GeneralScan(GeneralIndex::scan_roots(
                    roots,
                    false,
                    &cancel,
                    &worker_progress,
                ));
            }
            Reply::GeneralScan(GeneralIndex::scan(&cancel, &worker_progress))
        }) {
            self.general_progress = None;
        }
    }

    fn browse_folder(&mut self) {
        if self.task.is_some() {
            return;
        }
        if let Some(path) = menu::choose_folder(self.hwnd) {
            set_text(self.root, &path);
            self.root_changed();
            self.start();
        }
    }

    fn switch_to_general(&mut self) {
        if self.task.is_some() {
            return;
        }
        if !self.general_mode() {
            set_text(self.root, "");
            self.root_changed();
        }
        // SAFETY: The search edit is a live control on this UI thread.
        unsafe { SetFocus(self.query) };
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
            // @dev-id TDS-STARTUP-002
            // A blocked filesystem call cannot be forcibly interrupted. Restore
            // the workspace immediately, but keep the cancelled task slot until
            // its actual reply/disconnect; no second worker or stale publication.
            if self.startup.active() {
                self.finish_startup();
            }
        }
    }

    fn root_changed(&mut self) {
        self.scope_revision = self.scope_revision.wrapping_add(1);
        if let Some(task) = &self.task {
            task.cancel();
        }
        self.index = None;
        self.general = None;
        self.general_progress = None;
        self.watcher = None;
        self.source = None;
        self.dirty = DirtyBatch::default();
        self.live_updated = false;
        self.live_gap = false;
        self.cache_status = CacheStatus::Disabled;
        self.cache_binding = None;
        self.pending = None;
        self.clear();
        if self.general_mode() {
            set_text(self.status, text::INITIAL);
            if !self.request().is_empty() {
                self.pending = Some(Instant::now());
            }
        } else {
            set_text(self.status, text::FOLDER_INITIAL);
        }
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
        if self.general_mode() && self.live_gap {
            self.live_gap = false;
        }
        if !self.general_mode() && self.index.is_none() {
            return;
        }
        if let Some(task) = &self.task {
            if matches!(task.kind, TaskKind::Search | TaskKind::Reveal) {
                task.cancel();
            }
        }
        self.pending = Some(Instant::now());
        if !self
            .task
            .as_ref()
            .is_some_and(|task| task.kind == TaskKind::GeneralScan)
        {
            set_text(self.status, text::SEARCHING);
        }
    }

    fn command(&mut self, wparam: usize) {
        let id = wparam & 0xffff;
        let notification = (wparam >> 16) & 0xffff;
        if self.startup.active() {
            if id == STOP && notification == 0 {
                self.stop();
            }
            return;
        }
        if self.appearance.command(id, notification) {
            self.sync_appearance_menu();
            return;
        }
        match (id, notification) {
            (START | menu::REFRESH, 0) => self.start(),
            (STOP | menu::STOP, 0) => self.stop(),
            (REVEAL | menu::REVEAL, 0) | (RESULTS, LBN_DBLCLK) => self.reveal(),
            (RESULTS, LBN_SELCHANGE) => {
                if let Some(task) = &self.task {
                    if task.kind == TaskKind::Reveal {
                        task.cancel();
                    }
                }
                self.controls();
            }
            (GENERAL | menu::GENERAL, 0) => self.switch_to_general(),
            (BROWSE | menu::BROWSE, 0) => self.browse_folder(),
            (menu::CACHE_DELETE, 0) => self.remove_cache(),
            (ROOT_EDIT, EN_CHANGE) => self.root_changed(),
            (QUERY_EDIT, EN_CHANGE)
            | (KIND_FILTER, CBN_SELCHANGE)
            | (CASE_FILTER, CBN_SELCHANGE) => self.query_changed(),
            (menu::THEME_BASE..=menu::THEME_LAST, 0) => {
                self.appearance.select_theme(id - menu::THEME_BASE);
                self.sync_appearance_menu();
            }
            (menu::METHOD_BASE..=menu::METHOD_LAST, 0) => {
                self.appearance.select_method(id - menu::METHOD_BASE);
                self.sync_appearance_menu();
            }
            (menu::THEME_SETTINGS, 0) => {
                let visible = !self.appearance.settings_visible();
                self.appearance.set_settings_visible(visible);
                self.layout_client();
                self.sync_appearance_menu();
            }
            (menu::THEME_RESET, 0) => {
                self.appearance.reset_preferences();
                self.sync_appearance_menu();
            }
            (menu::CACHE_BASE..=menu::CACHE_LAST, 0)
                if self.task.is_none() && !self.general_mode() =>
            {
                self.cache_mode = id - menu::CACHE_BASE;
                self.controls();
            }
            (menu::NETWORK, 0) if self.task.is_none() && !self.general_mode() => {
                self.allow_network = !self.allow_network;
                self.root_changed();
            }
            (menu::FOCUS, 0) => {
                // SAFETY: The search edit belongs to this live window.
                unsafe { SetFocus(self.query) };
            }
            (menu::COPY | menu::PASTE, 0) => {
                const WM_COPY: u32 = 0x0301;
                const WM_PASTE: u32 = 0x0302;
                let message = if id == menu::COPY { WM_COPY } else { WM_PASTE };
                // SAFETY: Standard edit clipboard command; no borrowed data.
                unsafe { SendMessageW(self.query, message, 0, 0) };
                if id == menu::PASTE {
                    self.query_changed();
                }
            }
            (menu::CLEAR, 0) => {
                set_text(self.query, "");
                self.query_changed();
            }
            (menu::HELP | menu::ABOUT, 0) => {
                let label = if id == menu::HELP {
                    text::HELP_USAGE
                } else {
                    text::ABOUT
                };
                // SAFETY: Both strings are valid for the synchronous modal call.
                unsafe {
                    MessageBoxW(
                        self.hwnd,
                        wide(label).as_ptr(),
                        wide(text::TITLE).as_ptr(),
                        0x40,
                    );
                }
            }
            (menu::EXIT, 0) => {
                // SAFETY: Post close after releasing the current View borrow.
                unsafe { PostMessageW(self.hwnd, WM_CLOSE, 0, 0) };
            }
            _ => {}
        }
    }

    fn scan_status(&self) -> String {
        if self.general_mode() {
            let Some(index) = &self.general else {
                return text::INITIAL.into();
            };
            let coverage = if index.partial() {
                format!(" | {}", text::GENERAL_PARTIAL)
            } else {
                String::new()
            };
            return format!(
                "{}: {} | {}{}",
                text::INDEXED,
                index.indexed(),
                text::GENERAL_MEMORY,
                coverage
            );
        }
        let Some(index) = &self.index else {
            return text::FOLDER_INITIAL.into();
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
            Reply::Revealed(ok) => {
                set_text(
                    self.status,
                    if ok {
                        text::REVEAL_OK
                    } else {
                        text::REVEAL_FAILED
                    },
                );
            }
            Reply::GeneralScan(outcome) => {
                self.general_progress = None;
                if !self.general_mode() {
                    return;
                }
                match outcome {
                    Ok(index) => {
                        self.general = Some(Arc::new(index));
                        self.last_source_check = Instant::now();
                        set_text(self.status, &self.scan_status());
                        self.pending = Some(Instant::now());
                    }
                    Err(error) => {
                        self.general = None;
                        self.pending = None;
                        set_text(
                            self.status,
                            if error == ScanError::Cancelled {
                                text::CANCELLED
                            } else {
                                text::GENERAL_UNAVAILABLE
                            },
                        );
                    }
                }
            }
            Reply::GeneralSearch(request, outcome) => {
                if !self.general_mode() || self.general.is_none() || self.request() != request {
                    self.clear();
                    return;
                }
                match outcome {
                    Ok(batch) => {
                        if let Some((paths, limited)) = batch.display_for(&request) {
                            self.publish(paths, limited);
                        } else {
                            self.clear();
                            set_text(self.status, text::WORKER_ERROR);
                        }
                    }
                    Err(SearchError::Unavailable) => self.invalidate_live(),
                    Err(SearchError::Cancelled) => set_text(self.status, text::CANCELLED),
                    Err(SearchError::InvalidQuery) => set_text(self.status, text::QUERY_INVALID),
                }
            }
            Reply::Scan(Ok(scan)) => {
                let outcome = scan.outcome;
                let index = outcome.index;
                let root = PathBuf::from(get_text(self.root));
                if index.root() != root.as_path() {
                    self.index = None;
                    self.clear();
                    set_text(self.status, text::FOLDER_INITIAL);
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
                        let Some(paths) = batch.display_rows_for_request(&root, &request) else {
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
                self.publish(paths, limited);
            }
        }
    }

    fn publish(&mut self, paths: Vec<DisplayRow>, limited: bool) {
        self.clear();
        let count = paths
            .iter()
            .filter(|row| add_result(self.results, &row.path, row.kind == EntryKind::Folder))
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
        if count == paths.len() {
            self.published = paths;
        }
        self.controls();
        set_text(
            self.status,
            &format!("{}  |  {}", message, self.scan_status()),
        );
    }

    fn invalidate_live(&mut self) {
        if let Some(task) = &self.task {
            task.cancel();
        }
        self.index = None;
        self.general = None;
        self.general_progress = None;
        self.watcher = None;
        self.source = None;
        self.dirty = DirtyBatch::default();
        self.cache_binding = None;
        self.pending = None;
        self.live_gap = true;
        self.clear();
        set_text(
            self.status,
            if self.general_mode() {
                text::GENERAL_UNAVAILABLE
            } else {
                text::LIVE_GAP
            },
        );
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
                if matches!(task.kind, TaskKind::Search | TaskKind::Reveal) {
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
            let stale_scope = task.scope_revision != self.scope_revision;
            match reply {
                Err(TryRecvError::Empty) => {
                    if !stale_scope
                        && kind == TaskKind::CheckSource
                        && (self.source.is_some() || self.general.is_some())
                        && self.last_source_check.elapsed() >= SOURCE_CHECK_TIMEOUT
                    {
                        self.invalidate_live();
                    }
                    if self.startup.active() {
                        self.startup.refresh(cancelled);
                    } else if !stale_scope && kind == TaskKind::GeneralScan && !cancelled {
                        if let Some(progress) = &self.general_progress {
                            set_text(
                                self.status,
                                &format!(
                                    "{}: {}",
                                    text::GENERAL_SCANNING,
                                    progress.load(Ordering::Relaxed)
                                ),
                            );
                        }
                    }
                    return;
                }
                result => {
                    self.task = None;
                    if kind == TaskKind::GeneralScan {
                        self.general_progress = None;
                    }
                    if stale_scope {
                        // A cancelled old location cannot overwrite the new scope's status.
                    } else if self.live_gap && kind != TaskKind::RemoveCache {
                        set_text(
                            self.status,
                            if self.general_mode() {
                                text::GENERAL_UNAVAILABLE
                            } else {
                                text::LIVE_GAP
                            },
                        );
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
                    if kind == TaskKind::GeneralScan && self.startup.active() {
                        self.finish_startup();
                    }
                    self.controls();
                }
            }
        }
        if self.live_gap {
            return;
        }
        if self.general_mode() {
            self.tick_general();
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

    fn tick_general(&mut self) {
        if self.pending.is_none_or(|time| time.elapsed() < DEBOUNCE) {
            if self.pending.is_none() && self.last_source_check.elapsed() >= SOURCE_POLL {
                if let Some(index) = self.general.clone() {
                    self.last_source_check = Instant::now();
                    if !self.launch(TaskKind::CheckSource, move |cancel| {
                        Reply::SourceChecked(index.verify(&cancel))
                    }) {
                        self.invalidate_live();
                    }
                }
            }
            return;
        }
        self.pending = None;
        let request = self.request();
        if request.is_empty() {
            set_text(self.status, &self.scan_status());
            return;
        }
        if request.validate().is_err() {
            set_text(self.status, text::QUERY_INVALID);
            return;
        }
        let Some(index) = self.general.clone() else {
            self.start_general();
            return;
        };
        self.launch(TaskKind::Search, move |cancel| {
            let outcome = index.search(&request, &cancel);
            Reply::GeneralSearch(request, outcome)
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
            if nt::paint_for(hwnd).is_some_and(|paint| paint.erase(hwnd, wparam as Handle)) {
                return 1;
            }
        }
        nt::WM_CTLCOLOREDIT | nt::WM_CTLCOLORLISTBOX | nt::WM_CTLCOLORSTATIC => {
            if let Some(paint) = nt::paint_for(hwnd) {
                let control = lparam as Hwnd;
                let surface = message != nt::WM_CTLCOLORSTATIC || nt::is_edit(control);
                // SAFETY: Control is from the current native color message.
                let disabled = unsafe { IsWindowEnabled(control) } == 0;
                return paint.control_color(wparam as Handle, surface, disabled);
            }
        }
        nt::WM_DRAWITEM => {
            let paint = nt::paint_for(hwnd);
            // SAFETY: Native synchronous draw message has a live structure.
            if unsafe { nt::draw_item(paint.as_deref(), lparam) } {
                return 1;
            }
        }
        nt::WM_MEASUREITEM => {
            // SAFETY: Native synchronous measure message has a live structure.
            if unsafe { nt::measure(lparam) } {
                return 1;
            }
        }
        0x0120 => {
            if let Some(result) = menu::mnemonic(lparam as Handle, wparam as u16) {
                return result;
            }
        }
        nt::WM_NCDESTROY => {
            // SAFETY: Let Win32 finish destroying the children/menu before
            // releasing the native rendering resources.
            let result = unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
            nt::clear_theme(hwnd);
            clear_font(hwnd);
            return result;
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
        let Some(mut view) = View::new(hwnd, instance, nt::load_preferences()) else {
            DestroyWindow(hwnd);
            notice(text::WINDOW_ERROR);
            return;
        };
        if SetTimer(hwnd, TIMER, 50, null()) == 0 {
            DestroyWindow(hwnd);
            notice(text::WINDOW_ERROR);
            return;
        }
        view.begin_startup();
        VIEW.with(|cell| *cell.borrow_mut() = Some(view));
        ShowWindow(hwnd, SW_SHOW);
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
                view.menu.assert_layout();
                assert!(view.general_mode());
                assert!(!view.appearance.settings_visible());
                assert_eq!(IsWindowEnabled(view.query), 1);
                assert!(!view.allow_network);
                assert_eq!(view.cache_mode, 0);
                assert!(view.menu.theme_checked(menu::THEME_BASE));
                view.command(menu::THEME_SETTINGS);
                assert!(view.appearance.settings_visible());
                view.command(menu::THEME_SETTINGS);
                assert!(!view.appearance.settings_visible());
                assert_eq!(view.kind_filter.selected(), Some(0));
                assert_eq!(view.case_filter.selected(), Some(0));
                view.kind_filter.select(1);
                view.case_filter.select(1);
                set_text(view.query, "Çözüm");
                assert_eq!(get_text(view.query), "Çözüm");
                assert!(add_result(
                    view.results,
                    &PathBuf::from("fixture.txt"),
                    false
                ));
                use turkuaz_desktop_search::theme::Selection;
                for selection in Selection::ALL {
                    view.command(menu::THEME_BASE + selection.index());
                    assert!(view
                        .menu
                        .theme_checked(menu::THEME_BASE + selection.index()));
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
                view.command(menu::NETWORK);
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
