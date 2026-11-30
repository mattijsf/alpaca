// SPDX-License-Identifier: GPL-3.0-or-later

//! A music source with an account: the listener signs in and out from the Preferences,
//! and the library with a source that nobody is signed in to.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use alpaca_app::{command, App, Options, Request, LIBRARY_WINDOW};
use alpaca_player::Player;
use alpaca_sources::{Account, Answer, MusicSource, Question, Setting, Step, Track};
use alpaca_ui::panel::{Kind, Row};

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
    /// What was set there: the quality, and whether it plays softly.
    quality: Option<String>,
    soft: bool,
    /// What the club was told to set, in order.
    told: Vec<(String, String)>,
    /// Whether the club cannot say what it has to set just now.
    silent: bool,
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

    fn settings(&self) -> Result<Vec<Setting>, String> {
        let desk = self.0.lock().unwrap();
        if desk.silent {
            return Err("The Club: nobody at the desk".into());
        }
        let quality = desk.quality.as_deref().unwrap_or("low");
        Ok(Setting::read(&format!(
            "setting\tquality\tQuality\tchoice\t{quality}\tlow=Low\thigh=High\n\
             setting\tsoft\tPlay softly\ttoggle\t{}\n\
             setting\tplan\tPlan\ttext\tMember\n",
            u8::from(desk.soft)
        )))
    }

    /// The club takes the quality and whether to play softly, but never softly in high
    /// quality.
    fn set(&self, id: &str, value: &str) -> Result<(), String> {
        let mut desk = self.0.lock().unwrap();
        desk.told.push((id.to_string(), value.to_string()));
        match id {
            "soft" if value == "1" && desk.quality.as_deref() == Some("high") => {
                Err("The Club: not softly in high quality".into())
            }
            "soft" => {
                desk.soft = value == "1";
                Ok(())
            }
            "quality" => {
                desk.quality = Some(value.to_string());
                Ok(())
            }
            _ => Err("The Club: there is no such setting".into()),
        }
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
            "Quality",
            "Play softly",
            "Plan",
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

#[test]
fn what_a_source_has_to_set_shows_in_the_preferences_and_is_set_there() {
    let (mut app, desk) = with_club("accounts-settings");
    // the page shows, and the club is asked what it has to set: a choice, a switch and a
    // line to read, under its account, also with nobody signed in
    app.command(command::PREFERENCES);
    until(&mut app, "the club's settings", |app| {
        says(app, "Quality").is_some()
    });
    let rows = rows(&app);
    let at = |label: &str| rows.iter().position(|row| row.label == label).unwrap();
    assert!(at("Account") < at("Quality") && at("Quality") < at("Folder"));
    let quality = &rows[at("Quality")];
    assert_eq!(quality.id, "source.set.club/quality");
    let options = vec![
        ("Low".to_string(), "low".to_string()),
        ("High".to_string(), "high".to_string()),
    ];
    let value = "low".to_string();
    assert_eq!(quality.kind, Kind::Choice { value, options });
    assert_eq!(rows[at("Play softly")].kind, Kind::Toggle(false));
    assert_eq!(rows[at("Play softly")].id, "source.set.club/soft");
    // what is only read has no id: it cannot be set
    assert_eq!(rows[at("Plan")].kind, Kind::Text("Member".into()));
    assert_eq!(rows[at("Plan")].id, "");

    // set: the page shows it at once, the club is told, and what it says then stays
    let told = |desk: &Arc<Mutex<Desk>>| desk.lock().unwrap().told.clone();
    app.set_preference("source.set.club/quality", "high");
    assert_eq!(says(&app, "Quality").as_deref(), Some("high"));
    until(&mut app, "the club told", |_| !told(&desk).is_empty());
    assert_eq!(told(&desk), [("quality".to_string(), "high".to_string())]);
    until(&mut app, "the club's word on it", |app| {
        says(app, "Quality").as_deref() == Some("high")
    });
    // what the club does not take is as it was again, with the club's reason
    app.set_preference("source.set.club/soft", "1");
    assert_eq!(says(&app, "Play softly").as_deref(), Some("1"));
    until(&mut app, "why not", |app| {
        says(app, "The Club: not softly in high quality").is_some()
    });
    assert_eq!(says(&app, "Play softly").as_deref(), Some("0"));
    // the reason goes with the next thing set
    app.set_preference("source.set.club/quality", "low");
    assert!(says(&app, "The Club: not softly in high quality").is_none());
    until(&mut app, "the club told again", |_| told(&desk).len() == 3);
    // set twice in a row, the club hears both in that order and the last one stays
    app.set_preference("source.set.club/quality", "high");
    app.set_preference("source.set.club/quality", "low");
    until(&mut app, "the club told both", |_| told(&desk).len() == 5);
    let last: Vec<String> = told(&desk)[3..].iter().map(|t| t.1.clone()).collect();
    assert_eq!(last, ["high", "low"]);
    assert_eq!(says(&app, "Quality").as_deref(), Some("low"));
    // a club that cannot say what it has just now keeps its rows; one that refuses as
    // well is as it was before the pick
    desk.lock().unwrap().silent = true;
    app.set_preference("source.set.club/quality", "high");
    until(&mut app, "the club told a sixth time", |_| {
        told(&desk).len() == 6
    });
    app.set_preference("source.set.club/soft", "1");
    until(&mut app, "why not, again", |app| {
        says(app, "The Club: not softly in high quality").is_some()
    });
    assert_eq!(says(&app, "Quality").as_deref(), Some("high"));
    assert_eq!(says(&app, "Play softly").as_deref(), Some("0"));
    assert_eq!(says(&app, "Plan").as_deref(), Some("Member"));
    desk.lock().unwrap().silent = false;
    app.set_preference("source.set.club/quality", "low");
    until(&mut app, "the club told an eighth time", |_| {
        told(&desk).len() == 8
    });
    // a value the setting does not take, a setting the club never named, a row that
    // is only read and a source there is not: the club is not told
    app.set_preference("source.set.club/quality", "loud");
    app.set_preference("source.set.club/speed", "2");
    app.set_preference("source.set.club/plan", "Owner");
    app.set_preference("source.set.pub/quality", "high");
    for _ in 0..20 {
        app.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(told(&desk).len(), 8);
    assert_eq!(says(&app, "Quality").as_deref(), Some("low"));
}

#[test]
fn a_sign_in_keeps_what_it_says_while_a_setting_is_set_and_brings_the_settings_again() {
    let (mut app, desk) = with_club("accounts-settings-in");
    app.command(command::PREFERENCES);
    until(&mut app, "the club's settings", |app| {
        says(app, "Quality").is_some()
    });
    // a sign-in waits for the listener, with what the club said to do
    app.set_preference("source.in.club", "");
    until(&mut app, "what the club says", |app| {
        says(app, "Type 1234 on that page").is_some()
    });
    // a setting set meanwhile, and one the club refuses: the club's words stay
    app.set_preference("source.set.club/quality", "high");
    app.set_preference("source.set.club/soft", "1");
    until(&mut app, "why not", |app| {
        says(app, "The Club: not softly in high quality").is_some()
    });
    assert!(says(&app, "Type 1234 on that page").is_some());
    // what was set at the club behind the app's back shows after the sign-in
    desk.lock().unwrap().quality = Some("low".into());
    desk.lock().unwrap().answer = Some(true);
    until(&mut app, "the sign-in's end", |app| {
        app.signing_in().is_none()
    });
    assert_eq!(says(&app, "Quality").as_deref(), Some("low"));
}
