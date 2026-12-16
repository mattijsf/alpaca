// SPDX-License-Identifier: GPL-3.0-or-later

//! The music sources' accounts and settings in the app: who is signed in at each, the
//! sign-in the listener started, what each source has to set, and the Preferences' page
//! for the sources.
//!
//! A source may take its time and a sign-in takes as long as the listener does, so a
//! source is asked on a separate thread and the page shows what is known so far. The
//! app opens the pages a source names for a sign-in and shows what it says; what the
//! source keeps of a sign-in never comes here. A setting is the source's to keep too:
//! the page shows what the source says it has, and tells it what the listener picked.

use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use alpaca_sources::{is_web, Account, MusicSource, Setting, Step, Value};

use super::{App, Request};

/// What is said of a source, with the source's id.
pub(super) type Told = (String, News);

/// What a source says it has to set; `None` when it could not say just now.
pub(super) type Said = Option<Vec<Setting>>;

/// Something the listener set that its source was not told yet.
struct Pick {
    source: String,
    setting: String,
    value: String,
    /// The value the setting had before.
    was: Value,
}

/// What a thread says of a source.
pub(super) enum News {
    /// How the listener stands with it, as a scan of the library found.
    Seen(Account),
    /// The same, as asked for the Preferences, with what it has to set.
    Asked(Account, Said),
    /// A setting was set, or could not be.
    Set {
        /// How it ended.
        done: Result<(), String>,
        /// What the source has to set now.
        now: Said,
        /// The setting, and the value it had before the listener picked another.
        setting: String,
        was: Value,
    },
    /// What it says while the listener signs in.
    Step(Step),
    /// A sign-in is over: how it ended, how the listener stands with it now, and what it
    /// has to set now.
    In(Result<(), String>, Account, Said),
    /// A sign-out is over, likewise.
    Out(Result<(), String>, Account, Said),
    /// A plugin install from GitHub finished.
    Installed(Result<super::install::Installed, String>),
    /// A plugin update check against GitHub finished.
    UpdateCheck(Result<Option<String>, String>),
    /// An app version check against `alpaca.fm/update.json` finished.
    AppUpdate(super::update::Status),
    /// A Winamp Skin Museum browse or search request finished.
    MuseumPage {
        /// Monotonic request sequence so stale responses are ignored.
        seq: u64,
        /// Whether items append to the current list instead of replacing it.
        append: bool,
        /// Query string that produced this page.
        query: String,
        /// Fetched page or error text.
        result: Result<super::skin_museum::MuseumPage, String>,
    },
    /// A Winamp Skin Museum `.wsz` download finished.
    MuseumInstalled {
        /// Display name of the skin.
        name: String,
        /// Saved path in the desktop Skins folder, or error text.
        result: Result<std::path::PathBuf, String>,
    },
    /// The source broke while it was asked: nothing is known of how it ended.
    Broke,
}

/// The sources' accounts as the app holds them.
pub(super) struct Accounts {
    telling: Sender<Told>,
    news: Receiver<Told>,
    /// How the listener stands with each source, by its id, as it last said.
    known: HashMap<String, Account>,
    /// What each source said last: on the way through a sign-in, or why one failed.
    said: HashMap<String, String>,
    /// What each source has to set, by its id, as it last said.
    settings: HashMap<String, Vec<Setting>>,
    /// What the listener set that its source was not told yet. A source is told one
    /// at a time, in the order they were set.
    to_set: VecDeque<Pick>,
    /// The sources that are being told a setting.
    being_set: HashSet<String>,
    /// Why each source did not take the setting it was last told.
    refused: HashMap<String, String>,
    /// The sign-in that runs: the source's id, what stops it, and its thread.
    signing: Option<(String, Arc<AtomicBool>, JoinHandle<()>)>,
    /// The sources the listener signed out of since the last scan: their tracks go from
    /// the library with the next.
    left: Vec<String>,
    /// How many threads are asking a source something.
    busy: usize,
    /// Whether the Preferences or the library's window showed at the last look: the
    /// sources are asked each time one of them comes up.
    shown: bool,
    /// Status or error message from the last plugin install under Preferences > Sources.
    install_note: Option<String>,
    /// Status of the app version check shown under Preferences > About.
    app_update: super::update::Status,
}

impl Default for Accounts {
    fn default() -> Accounts {
        let (telling, news) = channel();
        Accounts {
            telling,
            news,
            known: HashMap::new(),
            said: HashMap::new(),
            settings: HashMap::new(),
            to_set: VecDeque::new(),
            being_set: HashSet::new(),
            refused: HashMap::new(),
            signing: None,
            left: Vec::new(),
            busy: 0,
            shown: false,
            install_note: None,
            app_update: super::update::Status::Idle,
        }
    }
}

/// How long the app's end waits for a sign-in to stop.
const STOPS_WITHIN: Duration = Duration::from_millis(500);

impl Drop for Accounts {
    /// A sign-in the app no longer waits for, as at its end, is stopped, and given a
    /// moment to end what it started: a source's program does not outlive the app.
    fn drop(&mut self) {
        if let Some((_, stop, thread)) = &self.signing {
            stop.store(true, Ordering::Relaxed);
            let until = Instant::now() + STOPS_WITHIN;
            while !thread.is_finished() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

impl Accounts {
    /// Where a scan of the library says how the listener stands with a source.
    pub(super) fn telling(&self) -> Sender<Told> {
        self.telling.clone()
    }

    /// Whether nobody is signed in to the source `id`, as far as it said.
    pub(super) fn out(&self, id: &str) -> bool {
        self.known.get(id) == Some(&Account::Out)
    }

    /// The sources the listener signed out of since this was last asked.
    pub(super) fn take_left(&mut self) -> Vec<String> {
        std::mem::take(&mut self.left)
    }

    /// Current status of the app version check.
    pub(super) fn app_update(&self) -> &super::update::Status {
        &self.app_update
    }

    /// Sets the app version check status.
    pub(super) fn set_app_update(&mut self, status: super::update::Status) {
        self.app_update = status;
    }

    /// Records status or error text from installing a plugin.
    pub(super) fn set_install_note(&mut self, note: Option<String>) {
        self.install_note = note;
    }

    /// Current status or error text from installing a source plugin.
    pub(super) fn install_note(&self) -> Option<&str> {
        self.install_note.as_deref()
    }

    /// Records a status line under source `id` in Preferences.
    pub(super) fn set_said(&mut self, id: &str, text: String) {
        self.said.insert(id.to_string(), text);
    }

    /// Puts back sources a scan that failed did not get to.
    pub(super) fn put_back(&mut self, left: Vec<String>) {
        self.left.extend(left);
    }

    /// Forgets cached account and settings state for a removed source.
    pub(super) fn forget(&mut self, id: &str) {
        self.known.remove(id);
        self.said.remove(id);
        self.settings.remove(id);
        self.refused.remove(id);
    }

    /// Starts `work` on a thread, which ends by saying the one thing `work` gives of the
    /// source `id`. A source that breaks on the way is said to have.
    pub(super) fn start<Work>(&mut self, id: &str, work: Work) -> Option<JoinHandle<()>>
    where
        Work: FnOnce() -> News + Send + 'static,
    {
        let (telling, id) = (self.telling.clone(), id.to_string());
        let run = move || {
            let news = catch_unwind(AssertUnwindSafe(work)).unwrap_or(News::Broke);
            let _ = telling.send((id, news));
        };
        let thread = std::thread::Builder::new().name("source account".into());
        let started = thread.spawn(run).ok();
        self.busy += usize::from(started.is_some());
        started
    }
}

/// What the id of a row that sets a source's setting starts with: the source's id, a
/// stroke and the setting's id follow.
const SETS: &str = "source.set.";

impl App {
    fn source(&self, id: &str) -> Option<Arc<dyn MusicSource>> {
        let player = self.player.borrow();
        player.sources().iter().find(|s| s.id() == id).cloned()
    }

    /// Asks every source how the listener stands with it and what it has to set, each
    /// on a separate thread.
    fn ask_accounts(&mut self) {
        let sources = self.player.borrow().sources().to_vec();
        for source in sources {
            let id = source.id().to_string();
            self.accounts.start(&id, move || {
                News::Asked(source.account(), source.settings().ok())
            });
        }
    }

    /// Asks a single newly added source for its account status and settings.
    pub(super) fn ask_source_account(&mut self, id: &str) {
        let Some(source) = self.source(id) else {
            return;
        };
        let key = id.to_string();
        self.accounts.start(&key, move || {
            News::Asked(source.account(), source.settings().ok())
        });
    }

    /// Sets the setting `setting` of the source `id` to `value`, spelled as a row's value
    /// is. The page shows it set at once; what the source says it has after it was told
    /// takes its place, and why when it could not be set.
    pub fn set_source_setting(&mut self, id: &str, setting: &str, value: &str) {
        let known = self.accounts.settings.get_mut(id);
        let known = known.and_then(|all| all.iter_mut().find(|known| known.id == setting));
        let Some(known) = known else {
            return;
        };
        let Some(set) = known.value.set(value) else {
            return;
        };
        let was = std::mem::replace(&mut known.value, set);
        self.accounts.refused.remove(id);
        self.accounts.to_set.push_back(Pick {
            source: id.to_string(),
            setting: setting.to_string(),
            value: value.to_string(),
            was,
        });
        self.panels_stale = true;
        self.tell_settings();
    }

    /// Tells each source that is not being told one the setting of it that waits
    /// longest: the next follows when that one is done, so a source hears them in the
    /// order they were set, and a slow source keeps no other waiting.
    fn tell_settings(&mut self) {
        let mut at = 0;
        while let Some(pick) = self.accounts.to_set.get(at) {
            if self.accounts.being_set.contains(&pick.source) {
                at += 1;
                continue;
            }
            let Some(pick) = self.accounts.to_set.remove(at) else {
                break;
            };
            let started = self.source(&pick.source).and_then(|source| {
                let (setting, value, was) = (pick.setting.clone(), pick.value, pick.was.clone());
                let name = source.name().to_string();
                self.accounts.start(&pick.source, move || {
                    // a source that breaks here still frees the way for the next
                    let told = catch_unwind(AssertUnwindSafe(|| {
                        let done = source.set(&setting, &value);
                        (done, source.settings().ok())
                    }));
                    let broke = |_| (Err(format!("{name} broke off")), None);
                    let (done, now) = told.unwrap_or_else(broke);
                    News::Set {
                        done,
                        now,
                        setting,
                        was,
                    }
                })
            });
            if started.is_some() {
                self.accounts.being_set.insert(pick.source);
            } else {
                // not told: the row says what it said before
                self.put_back_setting(&pick.source, &pick.setting, pick.was);
            }
        }
    }

    /// Gives the setting `setting` of the source `id` the value `was` again.
    fn put_back_setting(&mut self, id: &str, setting: &str, was: Value) {
        let known = self.accounts.settings.get_mut(id);
        let known = known.and_then(|all| all.iter_mut().find(|known| known.id == setting));
        if let Some(known) = known {
            known.value = was;
        }
    }

    /// Whether the listener set something of the source `id` that it has not taken in
    /// yet: what it says it has is older than what the page shows.
    fn setting_waits(&self, id: &str) -> bool {
        let queued = self.accounts.to_set.iter().any(|pick| pick.source == id);
        queued || self.accounts.being_set.contains(id)
    }

    /// What the source `id` says it has to set takes the place of what was known of it,
    /// unless it could not say, or the listener set something it has not taken in yet.
    fn take_settings(&mut self, id: &str, said: Said) {
        if let Some(settings) = said.filter(|_| !self.setting_waits(id)) {
            self.accounts.settings.insert(id.to_string(), settings);
        }
    }

    /// Signs the listener in to the source `id`: opens a form dialog when the source asks
    /// for fields, or runs the source's interactive sign-in steps otherwise. One sign-in
    /// runs at a time.
    pub fn sign_in(&mut self, id: &str) {
        let Some(source) = self.source(id).filter(|_| self.accounts.signing.is_none()) else {
            return;
        };
        let fields = source.sign_in_fields();
        if !fields.is_empty() {
            let name = source.name().to_string();
            self.ask_sign_in(id, &name, &fields);
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let (stopping, telling) = (stop.clone(), self.accounts.telling());
        let key = id.to_string();
        let started = self.accounts.start(id, move || {
            let done = source.sign_in(&stopping, &mut |step| {
                let _ = telling.send((key.clone(), News::Step(step)));
            });
            News::In(done, source.account(), source.settings().ok())
        });
        if let Some(thread) = started {
            self.accounts.said.remove(id);
            self.accounts.signing = Some((id.to_string(), stop, thread));
            self.panels_stale = true;
        }
    }

    /// Submits filled-in sign-in field values to source `id` on a background thread.
    pub fn submit_sign_in(&mut self, id: &str, values: Vec<(String, String)>) {
        let Some(source) = self.source(id).filter(|_| self.accounts.signing.is_none()) else {
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        let started = self.accounts.start(id, move || {
            let done = source.sign_in_with(&values);
            News::In(done, source.account(), source.settings().ok())
        });
        if let Some(thread) = started {
            self.accounts.said.remove(id);
            self.accounts.signing = Some((id.to_string(), stop, thread));
            self.panels_stale = true;
        }
    }

    /// Gives up the sign-in that runs.
    pub fn cancel_sign_in(&mut self) {
        if let Some((_, stop, _)) = &self.accounts.signing {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// Signs the listener out of the source `id`. What the library holds of it goes with
    /// the scan that follows.
    pub fn sign_out(&mut self, id: &str) {
        let Some(source) = self.source(id) else {
            return;
        };
        self.accounts.start(id, move || {
            let done = source.sign_out();
            News::Out(done, source.account(), source.settings().ok())
        });
    }

    /// Whether a sign-in runs, and to which source.
    pub fn signing_in(&self) -> Option<&str> {
        let signing = self.accounts.signing.as_ref();
        signing.map(|(id, _, _)| id.as_str())
    }

    /// Takes what the sources said of their accounts since the last look: opens the page
    /// a sign-in names, and scans the library after a sign-in or a sign-out.
    pub(super) fn follow_accounts(&mut self) {
        let shown = self.preferences_shown() || self.library_shown();
        if shown && !self.accounts.shown {
            self.ask_accounts();
        }
        self.accounts.shown = shown;
        while let Ok((id, news)) = self.accounts.news.try_recv() {
            self.panels_stale = true;
            match news {
                News::Seen(account) => {
                    self.accounts.known.insert(id, account);
                    continue;
                }
                News::Asked(account, settings) => {
                    self.accounts.known.insert(id.clone(), account);
                    self.take_settings(&id, settings);
                }
                News::Set {
                    done,
                    now,
                    setting,
                    was,
                } => {
                    self.accounts.being_set.remove(&id);
                    // a source that refused and cannot say what it has is as it was
                    if done.is_err() && now.is_none() && !self.setting_waits(&id) {
                        self.put_back_setting(&id, &setting, was);
                    }
                    self.take_settings(&id, now);
                    match done {
                        // what the library's window asked may be another answer now
                        Ok(()) => self.library_forget_asks(),
                        Err(why) => {
                            self.accounts.refused.insert(id, why);
                        }
                    }
                    self.tell_settings();
                }
                News::Step(Step::Open(page)) => {
                    // a source opens pages on the web and nothing else
                    if is_web(&page) {
                        let waiting = "Waiting for you on the page that opened in the browser";
                        self.accounts.said.insert(id, waiting.into());
                        self.request(Request::Browse(page));
                    }
                    continue;
                }
                News::Step(Step::Say(text)) => {
                    self.accounts.said.insert(id, text);
                    continue;
                }
                News::In(done, account, settings) => {
                    let signing = self.accounts.signing.take();
                    let stopped = signing.is_some_and(|(_, stop, _)| stop.load(Ordering::Relaxed));
                    self.accounts.said.remove(&id);
                    self.accounts.known.insert(id.clone(), account);
                    self.take_settings(&id, settings);
                    self.finish_sign_in_dialog(&id, &done, stopped);
                    match done {
                        Ok(()) => self.signed(None),
                        // what the listener gave up needs no word
                        Err(_) if stopped => {}
                        Err(why) => {
                            self.accounts.said.insert(id, why);
                        }
                    }
                }
                News::Broke => {
                    if self.signing_in() == Some(id.as_str()) {
                        self.accounts.signing = None;
                    }
                    let name = self.source(&id).map(|source| source.name().to_string());
                    let broke = format!("{} broke off", name.as_deref().unwrap_or(&id));
                    self.accounts.said.insert(id, broke);
                }
                News::Out(done, account, settings) => {
                    self.accounts.known.insert(id.clone(), account);
                    self.take_settings(&id, settings);
                    match done {
                        Ok(()) => self.signed(Some(id)),
                        Err(why) => {
                            self.accounts.said.insert(id, why);
                        }
                    }
                }
                News::Installed(done) => self.finish_plugin_install(done),
                News::UpdateCheck(done) => self.finish_update_check(id, done),
                News::AppUpdate(status) => self.accounts.app_update = status,
                News::MuseumPage {
                    seq,
                    append,
                    query,
                    result,
                } => self.finish_museum_page(seq, append, query, result),
                News::MuseumInstalled { name, result } => {
                    self.finish_museum_install(&name, result);
                }
            }
            self.accounts.busy = self.accounts.busy.saturating_sub(1);
        }
    }

    fn finish_plugin_install(&mut self, done: Result<super::install::Installed, String>) {
        match done {
            Ok(installed) => {
                let note = match installed.tag {
                    Some(tag) => format!("Installed {} ({tag})", installed.name),
                    None => format!("Installed {}", installed.name),
                };
                self.accounts.install_note = Some(note);
                self.reload_sources();
                self.signed(None);
            }
            Err(why) => {
                self.accounts.install_note = Some(why);
            }
        }
    }

    fn finish_update_check(&mut self, id: String, done: Result<Option<String>, String>) {
        let text = match done {
            Ok(Some(tag)) => format!("Update available: {tag}"),
            Ok(None) => "Up to date".into(),
            Err(why) => why,
        };
        self.accounts.said.insert(id, text);
    }

    /// Somebody signed in to a source, or out of the source `left`: what the library's
    /// window asked the sources is asked again, and the library is scanned.
    pub(super) fn signed(&mut self, left: Option<String>) {
        self.accounts.left.extend(left);
        self.library_forget_asks();
        self.scan_library();
    }

    /// Tells the listener that nobody is signed in to the source `id`, and where that is
    /// done.
    pub(super) fn say_signed_out(&mut self, id: &str) {
        let name = self.source(id).map(|source| source.name().to_string());
        let name = name.unwrap_or_else(|| id.to_string());
        let told = format!("Nobody is signed in to {name}. Sign in under Preferences > Sources.");
        self.request(Request::Error(told));
    }

    /// Milliseconds until the accounts are looked at again: a few times a second while a
    /// source is asked or the listener signs in. `None` with nothing to wait for.
    pub(super) fn accounts_due_ms(&self) -> Option<i64> {
        (self.accounts.busy > 0).then_some(100)
    }

    /// What the sources that nobody is signed in to are called.
    pub(super) fn signed_out(&self) -> Vec<String> {
        let player = self.player.borrow();
        let out = player
            .sources()
            .iter()
            .filter(|s| self.accounts.out(s.id()));
        out.map(|source| source.name().to_string()).collect()
    }

    /// Triggers an initial account/settings query for all active sources if none ran since opening.
    pub(super) fn ensure_accounts_asked(&mut self) {
        if !self.accounts.shown {
            self.ask_accounts();
            self.accounts.shown = true;
        }
    }

    /// Summaries of all active music sources, optionally expanding `detail_for` into a full model.
    pub(super) fn added_source_summaries(
        &self,
        detail_for: Option<&str>,
    ) -> Vec<alpaca_prefs::AddedSourceSummary> {
        let holds = self.library_holds();
        let sources = self.player.borrow().sources().to_vec();
        sources
            .into_iter()
            .map(|source| {
                let id = source.id().to_string();
                let tracks_count = holds
                    .get(&id)
                    .copied()
                    .and_then(|n| usize::try_from(n).ok())
                    .unwrap_or(0);
                let account = self.account_state_for(&id);
                let detail = (detail_for == Some(id.as_str()))
                    .then(|| self.source_detail_from(&source, tracks_count));
                alpaca_prefs::AddedSourceSummary {
                    id,
                    name: source.name().to_string(),
                    tracks_count,
                    account,
                    detail,
                }
            })
            .collect()
    }

    /// Full detail view model for one music source, or `None` if no such source is loaded.
    pub fn source_detail_model(&self, id: &str) -> Option<alpaca_prefs::SourceDetailModel> {
        let source = self.source(id)?;
        let tracks_count = self
            .library_holds()
            .get(id)
            .copied()
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0);
        Some(self.source_detail_from(&source, tracks_count))
    }

    fn account_state_for(&self, id: &str) -> alpaca_prefs::SourceAccountState {
        match self.accounts.known.get(id) {
            Some(Account::Out) => alpaca_prefs::SourceAccountState::SignedOut,
            Some(Account::In(name)) => {
                alpaca_prefs::SourceAccountState::SignedIn { name: name.clone() }
            }
            Some(Account::None) | None => alpaca_prefs::SourceAccountState::NoAccount,
        }
    }

    fn source_detail_from(
        &self,
        source: &Arc<dyn MusicSource>,
        tracks_count: usize,
    ) -> alpaca_prefs::SourceDetailModel {
        let id = source.id();
        let account = self.account_state_for(id);
        let signing_in = self.signing_in() == Some(id);
        let sign_in_fields = if matches!(account, alpaca_prefs::SourceAccountState::SignedOut) {
            source
                .sign_in_fields()
                .into_iter()
                .map(|f| alpaca_prefs::SignInFieldVm {
                    id: f.id,
                    label: f.label,
                    placeholder: f.placeholder,
                    secret: f.secret,
                    value: f.value,
                })
                .collect()
        } else {
            Vec::new()
        };
        let (status_note, error) = match self.accounts.said.get(id) {
            Some(said)
                if signing_in
                    || said.starts_with("Up to date")
                    || said.starts_with("Update available:")
                    || matches!(account, alpaca_prefs::SourceAccountState::SignedIn { .. }) =>
            {
                (Some(said.clone()), None)
            }
            Some(said) => (None, Some(said.clone())),
            None => (None, None),
        };
        let settings = self
            .accounts
            .settings
            .get(id)
            .into_iter()
            .flatten()
            .map(source_setting_vm)
            .collect();
        let refused_note = self.accounts.refused.get(id).cloned();
        let installed_plugin = !App::is_builtin_source(id)
            && self
                .sources_folder()
                .is_some_and(|dir| dir.join(id).exists());
        let can_check_update = installed_plugin && self.plugin_origin(id).is_some();
        let can_remove = App::is_builtin_source(id) || installed_plugin;
        alpaca_prefs::SourceDetailModel {
            id: id.to_string(),
            name: source.name().to_string(),
            tracks_count,
            account,
            sign_in_fields,
            signing_in,
            status_note,
            error,
            settings,
            refused_note,
            can_check_update,
            can_remove,
            labels: alpaca_prefs::localized_source_labels(self.locale()),
        }
    }

    /// Does what a row of the Preferences' page for the sources asks, a source's setting
    /// set to `value`. False for a row that is not one of them.
    pub(super) fn set_source_row(&mut self, id: &str, value: &str) -> bool {
        if id == "sources.add" {
            self.ask(super::dialogs::Asked::AddSource);
        } else if id == "sources.install.url" {
            self.ask(super::dialogs::Asked::InstallSourceUrl);
        } else if id == "sources.install.file" {
            self.request(Request::Ask(super::Ask::SourcePlugin));
        } else if id == "sources.reveal" {
            if let Some(folder) = self.sources_folder() {
                // the folder is the listener's to fill: it is there from the first look
                let _ = std::fs::create_dir_all(&folder);
                self.request(Request::Reveal(folder));
            }
        } else if let Some(source) = id.strip_prefix("source.in.") {
            self.sign_in(source);
        } else if let Some(source) = id.strip_prefix("source.out.") {
            self.sign_out(source);
        } else if let Some(source) = id.strip_prefix("source.remove.") {
            self.remove_source(source);
        } else if let Some(source) = id.strip_prefix("source.update.") {
            self.start_check_plugin_update(source);
        } else if id.starts_with("source.cancel.") {
            self.cancel_sign_in();
        } else if let Some(of) = id.strip_prefix(SETS) {
            // a source's id is a folder's name: the first stroke ends it
            if let Some((source, setting)) = of.split_once('/') {
                self.set_source_setting(source, setting, value);
            }
        } else {
            return false;
        }
        true
    }
}

fn source_setting_vm(setting: &Setting) -> alpaca_prefs::SourceSettingVm {
    let value = match &setting.value {
        Value::Toggle(on) => alpaca_prefs::SourceSettingValue::Toggle { on: *on },
        Value::Choice { value, options } => alpaca_prefs::SourceSettingValue::Choice {
            picked: value.clone(),
            options: options.clone(),
        },
        Value::Text(text) => alpaca_prefs::SourceSettingValue::Text { text: text.clone() },
    };
    alpaca_prefs::SourceSettingVm {
        id: setting.id.clone(),
        label: setting.label.clone(),
        value,
    }
}
