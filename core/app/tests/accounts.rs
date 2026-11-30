// SPDX-License-Identifier: GPL-3.0-or-later

//! A music source with an account: the listener signs in and out from the Preferences,
//! and the library with a source that nobody is signed in to.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use alpaca_app::{command, App, Options, Request, LIBRARY_WINDOW};
use alpaca_player::Player;
use alpaca_sources::{Account, Answer, MusicSource, Question, Step, Track};
use alpaca_ui::panel::Row;

use common::*;

/// What the club knows of the listener.
#[derive(Default)]
struct Desk {
    /// Who is signed in.
    who: Option<String>,
    /// What it answers the sign-in that waits: whether the listener may come in.
    answer: Option<bool>,
    /// Whether a sign-in breaks the club.
    breaks: bool,
}

/// A music source with an account: two tracks for whoever is signed in.
struct Club(Arc<Mutex<Desk>>);

impl MusicSource for Club {
    fn id(&self) -> &'static str {
        "club"
    }

    fn name(&self) -> &'static str {
        "The Club"
    }

    fn ask(&self, question: &Question, page: u32) -> Result<Answer, String> {
        if self.0.lock().unwrap().who.is_none() {
            return Err("The Club: sign in first".into());
        }
        let track = |id: &str, title: &str| Track {
            id: id.into(),
            title: title.into(),
            artist: "The Band".into(),
            album: "Members Only".into(),
            length_ms: 60_000,
            ..Track::default()
        };
        match (question, page) {
            (Question::Tracks(of), 0) if of.is_empty() => Ok(Answer {
                tracks: vec![track("m1", "Door"), track("m2", "Stairs")],
                ..Answer::default()
            }),
            _ => Ok(Answer::default()),
        }
    }

    fn audio(&self, _: &str, _: i32) -> Result<Box<dyn std::io::Read + Send>, String> {
        Err("no sound in this test".into())
    }

    fn account(&self) -> Account {
        let who = self.0.lock().unwrap().who.clone();
        who.map_or(Account::Out, Account::In)
    }

    fn sign_in(&self, stop: &AtomicBool, told: &mut dyn FnMut(Step)) -> Result<(), String> {
        assert!(!self.0.lock().unwrap().breaks, "the club broke");
        told(Step::Open("https://club.example/in".into()));
        // a page that is not on the web is not the app's to open
        told(Step::Open("file:///etc/passwd".into()));
        told(Step::Say("Type 1234 on that page".into()));
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err("The Club: the sign-in was stopped".into());
            }
            let mut desk = self.0.lock().unwrap();
            match desk.answer.take() {
                Some(true) => {
                    desk.who = Some("A Member".into());
                    return Ok(());
                }
                Some(false) => return Err("The Club: the code was wrong".into()),
                None => {}
            }
            drop(desk);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn sign_out(&self) -> Result<(), String> {
        self.0.lock().unwrap().who = None;
        Ok(())
    }
}

/// An app with one file in its library and the club as its music source, scanned.
fn with_club(name: &str) -> (App, Arc<Mutex<Desk>>) {
    let config = scratch(name);
    let music = config.join("Music");
    tagged(&music, "Apple/Core/01.wav", ("Apple", "Core", 1, "Seed"));
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.start();
    app.step();
    app.step();
    let desk = Arc::new(Mutex::new(Desk::default()));
    let club = Arc::new(Club(desk.clone()));
    app.player.borrow_mut().set_sources(vec![club]);
    app.add_library_folders(&[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    app.take_requests();
    (app, desk)
}

/// The rows of the Preferences' page for the sources.
fn rows(app: &App) -> Vec<Row> {
    let pages = app.preference_pages();
    let page = pages.into_iter().find(|page| page.title == "Sources");
    page.unwrap().rows
}

/// What the row called `label` says.
fn says(app: &App, label: &str) -> Option<String> {
    let rows = rows(app);
    rows.iter().find(|row| row.label == label).map(Row::value)
}

fn has(app: &App, id: &str) -> bool {
    rows(app).iter().any(|row| row.id == id)
}

/// Steps the app until `done`, for ten seconds at most, and gives what it asked of the
/// shell on the way.
fn until(app: &mut App, what: &str, done: impl Fn(&App) -> bool) -> Vec<Request> {
    let over = Instant::now() + Duration::from_secs(10);
    let mut requests = Vec::new();
    loop {
        app.step();
        requests.extend(app.take_requests());
        if done(app) {
            return requests;
        }
        assert!(Instant::now() < over, "never came: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Signs in to the club from the Preferences, the club answering `answer`, and scans.
fn sign_in(app: &mut App, desk: &Arc<Mutex<Desk>>, answer: bool) {
    desk.lock().unwrap().answer = Some(answer);
    app.set_preference("source.in.club", "");
    until(app, "the sign-in's end", |app| app.signing_in().is_none());
    scanned(app);
}

/// The playlist: where each entry plays from.
fn played(app: &App) -> Vec<String> {
    let player = app.player.borrow();
    let entries = player.entries().iter();
    entries
        .map(|e| e.path.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn the_listener_signs_in_to_a_source_and_out_of_it_in_the_preferences() {
    let (mut app, desk) = with_club("accounts-in");
    // nobody is signed in: the page says so, and the library holds nothing of the club
    assert_eq!(says(&app, "Account").as_deref(), Some("Not signed in"));
    assert_eq!(says(&app, "In the library").as_deref(), Some("0 tracks"));
    assert!(has(&app, "source.in.club") && !has(&app, "source.out.club"));
    // and it plays nothing: the listener is told where to sign in
    app.command(command::SOURCE);
    let told = "Nobody is signed in to The Club. Sign in under Preferences > Sources.";
    assert_eq!(app.take_requests(), [Request::Error(told.into())]);

    // a sign-in: the club's page is opened in the browser, and what it says shows
    app.set_preference("source.in.club", "");
    assert_eq!(app.signing_in(), Some("club"));
    let asked = until(&mut app, "what the club says", |app| {
        says(app, "Type 1234 on that page").is_some()
    });
    let page = Request::Browse("https://club.example/in".into());
    assert_eq!(page.line(), "browse\thttps://club.example/in");
    assert_eq!(asked, [page]);
    assert!(has(&app, "source.cancel.club") && !has(&app, "source.in.club"));
    // the club lets the listener in: the library lists what it has
    desk.lock().unwrap().answer = Some(true);
    until(&mut app, "the sign-in's end", |app| {
        app.signing_in().is_none()
    });
    scanned(&mut app);
    assert_eq!(
        says(&app, "Account").as_deref(),
        Some("Signed in as A Member")
    );
    assert_eq!(says(&app, "In the library").as_deref(), Some("2 tracks"));
    assert!(says(&app, "Type 1234 on that page").is_none());
    assert!(has(&app, "source.out.club") && !has(&app, "source.cancel.club"));

    // signed out, the club's tracks go from the library
    app.set_preference("source.out.club", "");
    until(&mut app, "the sign-out", |app| has(app, "source.in.club"));
    scanned(&mut app);
    assert_eq!(says(&app, "Account").as_deref(), Some("Not signed in"));
    assert_eq!(says(&app, "In the library").as_deref(), Some("0 tracks"));
}

#[test]
fn a_sign_in_that_ran_out_leaves_the_library_as_it_was() {
    let (mut app, desk) = with_club("accounts-out");
    sign_in(&mut app, &desk, true);
    assert_eq!(says(&app, "In the library").as_deref(), Some("2 tracks"));
    app.command(command::LIBRARY);
    app.step();
    assert_eq!(app.library_says(), "3 tracks");
    // the club forgets the listener by itself: a scan finds nobody signed in, and
    // leaves what the library holds of the club
    desk.lock().unwrap().who = None;
    app.set_preference("library.scan", "");
    scanned(&mut app);
    assert_eq!(says(&app, "Account").as_deref(), Some("Not signed in"));
    assert_eq!(says(&app, "In the library").as_deref(), Some("2 tracks"));
    assert_eq!(app.library_says(), "3 tracks  ·  not signed in to The Club");
    // all that shows is played: the file plays, the club's tracks stay out, and the
    // listener is told why
    app.take_requests();
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(played(&app).len(), 1);
    assert!(played(&app)[0].ends_with("01.wav"));
    let told = "Nobody is signed in to The Club. Sign in under Preferences > Sources.";
    assert!(app
        .take_requests()
        .contains(&Request::Error(told.to_string())));
    // signed in again, they play
    sign_in(&mut app, &desk, true);
    app.step();
    assert_eq!(app.library_says(), "3 tracks");
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(played(&app).len(), 3);
    assert_eq!(played(&app)[1], "source:club/m1");
}

#[test]
fn a_sign_in_that_fails_says_why_and_one_given_up_says_nothing() {
    let (mut app, desk) = with_club("accounts-no");
    sign_in(&mut app, &desk, false);
    assert!(has(&app, "source.in.club"));
    assert!(says(&app, "The Club: the code was wrong").is_some());
    assert_eq!(says(&app, "Account").as_deref(), Some("Not signed in"));
    // another try starts with nothing said, and is given up
    app.set_preference("source.in.club", "");
    assert!(says(&app, "The Club: the code was wrong").is_none());
    until(&mut app, "what the club says", |app| {
        says(app, "Type 1234 on that page").is_some()
    });
    app.set_preference("source.cancel.club", "");
    until(&mut app, "the sign-in's end", |app| {
        app.signing_in().is_none()
    });
    let labels: Vec<String> = rows(&app).into_iter().map(|row| row.label).collect();
    assert_eq!(
        labels,
        [
            "The Club",
            "In the library",
            "Account",
            "Sign In…",
            "Folder",
            "Sources are kept in",
            "Show Sources Folder",
        ]
    );
    // a source that breaks during a sign-in is said to have, and the app waits for
    // nothing more
    desk.lock().unwrap().breaks = true;
    app.set_preference("source.in.club", "");
    until(&mut app, "the sign-in's end", |app| {
        app.signing_in().is_none()
    });
    assert!(says(&app, "The Club broke off").is_some());
    assert!(has(&app, "source.in.club"));
    assert_eq!(app.next_due_ms(), -1);
    // Sign In for a source that is not there reaches nothing
    app.set_preference("source.in.nobody", "");
    assert_eq!(app.signing_in(), None);
}
