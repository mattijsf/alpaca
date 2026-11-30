// SPDX-License-Identifier: GPL-3.0-or-later

//! The music sources' accounts in the app: who is signed in at each, the sign-in the
//! listener started, and the Preferences' page for the sources.
//!
//! A source may take its time and a sign-in takes as long as the listener does, so a
//! source is asked on a separate thread and the page shows what is known so far. The
//! app opens the pages a source names for a sign-in and shows what it says; what the
//! source keeps of a sign-in never comes here.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use alpaca_sources::{is_web, Account, MusicSource, Step};
use alpaca_ui::panel::{Kind, Row};

use super::{App, Request};

/// What is said of a source, with the source's id.
pub(super) type Told = (String, News);

/// What a thread says of a source.
pub(super) enum News {
    /// How the listener stands with it, as a scan of the library found.
    Seen(Account),
    /// The same, as asked for the Preferences.
    Asked(Account),
    /// What it says while the listener signs in.
    Step(Step),
    /// A sign-in is over: how it ended, and how the listener stands with it now.
    In(Result<(), String>, Account),
    /// A sign-out is over, likewise.
    Out(Result<(), String>, Account),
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
    /// The sign-in that runs: the source's id, what stops it, and its thread.
    signing: Option<(String, Arc<AtomicBool>, JoinHandle<()>)>,
    /// The sources the listener signed out of since the last scan: their tracks go from
    /// the library with the next.
    left: Vec<String>,
    /// How many threads are asking a source something.
    busy: usize,
    /// Whether every source was asked how the listener stands with it.
    asked: bool,
}

impl Default for Accounts {
    fn default() -> Accounts {
        let (telling, news) = channel();
        Accounts {
            telling,
            news,
            known: HashMap::new(),
            said: HashMap::new(),
            signing: None,
            left: Vec::new(),
            busy: 0,
            asked: false,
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

    /// Puts back sources a scan that failed did not get to.
    pub(super) fn put_back(&mut self, left: Vec<String>) {
        self.left.extend(left);
    }

    /// Starts `work` on a thread, which ends by saying the one thing `work` gives of the
    /// source `id`. A source that breaks on the way is said to have.
    fn start<Work>(&mut self, id: &str, work: Work) -> Option<JoinHandle<()>>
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

fn row(id: &str, label: &str, kind: Kind) -> Row {
    Row {
        id: id.to_string(),
        label: label.to_string(),
        kind,
        off: false,
        help: String::new(),
    }
}

impl App {
    fn source(&self, id: &str) -> Option<Arc<dyn MusicSource>> {
        let player = self.player.borrow();
        player.sources().iter().find(|s| s.id() == id).cloned()
    }

    /// Asks every source how the listener stands with it, each on a separate thread.
    fn ask_accounts(&mut self) {
        self.accounts.asked = true;
        let sources = self.player.borrow().sources().to_vec();
        for source in sources {
            let id = source.id().to_string();
            self.accounts
                .start(&id, move || News::Asked(source.account()));
        }
    }

    /// Signs the listener in to the source `id`: the source does it and says what it
    /// needs on the way, which the Preferences show. One sign-in runs at a time.
    pub fn sign_in(&mut self, id: &str) {
        let Some(source) = self.source(id).filter(|_| self.accounts.signing.is_none()) else {
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (stopping, telling) = (stop.clone(), self.accounts.telling());
        let key = id.to_string();
        let started = self.accounts.start(id, move || {
            let done = source.sign_in(&stopping, &mut |step| {
                let _ = telling.send((key.clone(), News::Step(step)));
            });
            News::In(done, source.account())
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
            News::Out(done, source.account())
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
        let shown = !self.panels.is_empty() || self.library_shown();
        if shown && !self.accounts.asked {
            self.ask_accounts();
        }
        while let Ok((id, news)) = self.accounts.news.try_recv() {
            self.panels_stale = true;
            match news {
                News::Seen(account) => {
                    self.accounts.known.insert(id, account);
                    continue;
                }
                News::Asked(account) => {
                    self.accounts.known.insert(id, account);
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
                News::In(done, account) => {
                    let signing = self.accounts.signing.take();
                    let stopped = signing.is_some_and(|(_, stop, _)| stop.load(Ordering::Relaxed));
                    self.accounts.said.remove(&id);
                    self.accounts.known.insert(id.clone(), account);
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
                News::Out(done, account) => {
                    self.accounts.known.insert(id.clone(), account);
                    match done {
                        Ok(()) => self.signed(Some(id)),
                        Err(why) => {
                            self.accounts.said.insert(id, why);
                        }
                    }
                }
            }
            self.accounts.busy = self.accounts.busy.saturating_sub(1);
        }
    }

    /// Somebody signed in to a source, or out of the source `left`: what the library's
    /// window asked the sources is asked again, and the library is scanned.
    fn signed(&mut self, left: Option<String>) {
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

    /// The Preferences' page for the music sources: under each one's name how much the
    /// library holds of it, who is signed in, a way to sign in or out, and what it said
    /// last of a sign-in. Then where the sources are kept.
    pub(super) fn sources_rows(&self) -> Vec<Row> {
        let text = |label: &str, value: &str| row("", label, Kind::Text(value.to_string()));
        let holds = self.library_holds();
        let sources = self.player.borrow().sources().to_vec();
        let mut rows = Vec::new();
        for source in &sources {
            let id = source.id();
            rows.push(row("", source.name(), Kind::Heading));
            let tracks = holds.get(id).copied().unwrap_or(0);
            rows.push(text("In the library", &format!("{tracks} tracks")));
            let signing = self.signing_in() == Some(id);
            let account = self.accounts.known.get(id);
            let stands = match account {
                Some(Account::Out) => Some("Not signed in".to_string()),
                Some(Account::In(who)) if who.is_empty() => Some("Signed in".to_string()),
                Some(Account::In(who)) => Some(format!("Signed in as {who}")),
                Some(Account::None) | None => None,
            };
            rows.extend(stands.map(|stands| text("Account", &stands)));
            // a sentence has the row to itself
            if let Some(said) = self.accounts.said.get(id) {
                rows.push(text(said, ""));
            }
            if signing {
                let id = format!("source.cancel.{id}");
                rows.push(row(&id, "Cancel Sign-In", Kind::Action));
            } else if account == Some(&Account::Out) {
                let mut sign_in = row(&format!("source.in.{id}"), "Sign In…", Kind::Action);
                // one sign-in at a time
                sign_in.off = self.accounts.signing.is_some();
                rows.push(sign_in);
            } else if matches!(account, Some(Account::In(_))) {
                let id = format!("source.out.{id}");
                rows.push(row(&id, "Sign Out", Kind::Action));
            }
        }
        if sources.is_empty() {
            rows.push(text("None yet", ""));
        }
        rows.push(row("", "Folder", Kind::Heading));
        let folder = self.sources_folder();
        let folder = folder.map(|folder| folder.to_string_lossy().into_owned());
        let none = || "No folder on this system".to_string();
        rows.push(text("Sources are kept in", &folder.unwrap_or_else(none)));
        rows.push(row("sources.reveal", "Show Sources Folder", Kind::Action));
        rows
    }

    /// Does what a row of the Preferences' page for the sources asks. False for a row
    /// that is not one of them.
    pub(super) fn set_source_row(&mut self, id: &str) -> bool {
        if id == "sources.reveal" {
            if let Some(folder) = self.sources_folder() {
                // the folder is the listener's to fill: it is there from the first look
                let _ = std::fs::create_dir_all(&folder);
                self.request(Request::Reveal(folder));
            }
        } else if let Some(source) = id.strip_prefix("source.in.") {
            self.sign_in(source);
        } else if let Some(source) = id.strip_prefix("source.out.") {
            self.sign_out(source);
        } else if id.starts_with("source.cancel.") {
            self.cancel_sign_in();
        } else {
            return false;
        }
        true
    }
}
