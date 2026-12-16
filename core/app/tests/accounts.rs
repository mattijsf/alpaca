// SPDX-License-Identifier: GPL-3.0-or-later

//! A music source with an account: the listener signs in and out from the Preferences,
//! and the library with a source that nobody is signed in to.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use alpaca_app::{command, App, Options, Request, LIBRARY_WINDOW};
use alpaca_player::Player;
use alpaca_prefs::{
    Route, SourceAccountState, SourceDetailModel, SourceSettingValue, SourceSettingVm,
};
use alpaca_sources::{Account, Answer, MusicSource, Question, Setting, Step, Track};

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

/// Detail view model for the primary club source.
fn club(app: &App) -> SourceDetailModel {
    app.source_detail_model("club").unwrap()
}

fn club_setting(app: &App, label: &str) -> Option<SourceSettingVm> {
    club(app).settings.into_iter().find(|s| s.label == label)
}

fn says(app: &App, label: &str) -> Option<String> {
    if let Some(d) = app
        .source_detail_model("club")
        .or_else(|| app.source_detail_model("form"))
    {
        match label {
            "Account" => {
                return match d.account {
                    SourceAccountState::NoAccount => None,
                    SourceAccountState::SignedOut => Some("Not signed in".into()),
                    SourceAccountState::SignedIn { name } if name.is_empty() => {
                        Some("Signed in".into())
                    }
                    SourceAccountState::SignedIn { name } => Some(format!("Signed in as {name}")),
                };
            }
            "In the library" => return Some(format!("{} tracks", d.tracks_count)),
            _ => {}
        }
        if let Some(s) = d.settings.iter().find(|s| s.label == label) {
            return Some(match &s.value {
                SourceSettingValue::Toggle { on } => if *on { "1" } else { "0" }.into(),
                SourceSettingValue::Choice { picked, .. } => picked.clone(),
                SourceSettingValue::Text { text } => text.clone(),
            });
        }
        for note in [d.status_note, d.error, d.refused_note]
            .into_iter()
            .flatten()
        {
            if note == label || note.contains(label) {
                return Some(note);
            }
        }
    }
    if let Ok(json) = serde_json::to_string(&app.settings_model_for(&Route::AddSource)) {
        if json.contains(label) {
            return Some(label.to_string());
        }
    }
    None
}

fn can_sign_in(app: &App) -> bool {
    let d = club(app);
    !d.signing_in && matches!(d.account, SourceAccountState::SignedOut)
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
    assert!(matches!(club(&app).account, SourceAccountState::SignedOut));
    assert_eq!(says(&app, "In the library").as_deref(), Some("0 tracks"));
    assert!(can_sign_in(&app));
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
    assert!(club(&app).signing_in);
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
    assert!(!club(&app).signing_in);
    assert!(matches!(
        club(&app).account,
        SourceAccountState::SignedIn { .. }
    ));

    // signed out, the club's tracks go from the library
    app.set_preference("source.out.club", "");
    until(&mut app, "the sign-out", can_sign_in);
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
    assert!(can_sign_in(&app));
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
    let detail = club(&app);
    assert_eq!(detail.name, "The Club");
    assert_eq!(detail.account, SourceAccountState::SignedOut);
    let setting_labels: Vec<String> = detail.settings.iter().map(|s| s.label.clone()).collect();
    assert_eq!(setting_labels, ["Quality", "Play softly", "Plan"]);
    // a source that breaks during a sign-in is said to have, and the app waits for
    // nothing more
    desk.lock().unwrap().breaks = true;
    app.set_preference("source.in.club", "");
    until(&mut app, "the sign-in's end", |app| {
        app.signing_in().is_none()
    });
    assert!(says(&app, "The Club broke off").is_some());
    assert!(can_sign_in(&app));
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
    let quality = club_setting(&app, "Quality").unwrap();
    assert_eq!(quality.id, "quality");
    let options = vec![
        ("low".to_string(), "Low".to_string()),
        ("high".to_string(), "High".to_string()),
    ];
    let picked = "low".to_string();
    assert_eq!(
        quality.value,
        SourceSettingValue::Choice { picked, options }
    );
    let soft = club_setting(&app, "Play softly").unwrap();
    assert_eq!(soft.value, SourceSettingValue::Toggle { on: false });
    assert_eq!(soft.id, "soft");
    let plan = club_setting(&app, "Plan").unwrap();
    assert_eq!(
        plan.value,
        SourceSettingValue::Text {
            text: "Member".into()
        }
    );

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

/// A source that signs in through form fields (server, user, password).
struct FormSource(Arc<Mutex<Option<String>>>);

impl MusicSource for FormSource {
    fn id(&self) -> &'static str {
        "form"
    }

    fn name(&self) -> &'static str {
        "Form Source"
    }

    fn ask(&self, _question: &Question, _page: u32) -> Result<Answer, String> {
        Ok(Answer::default())
    }

    fn account(&self) -> Account {
        match self.0.lock().unwrap().as_ref() {
            Some(who) => Account::In(who.clone()),
            None => Account::Out,
        }
    }

    fn sign_in_fields(&self) -> Vec<alpaca_sources::Field> {
        vec![
            alpaca_sources::Field {
                id: "server".into(),
                label: "Server".into(),
                placeholder: "https://example.org".into(),
                secret: false,
                value: String::new(),
            },
            alpaca_sources::Field {
                id: "password".into(),
                label: "Password".into(),
                placeholder: String::new(),
                secret: true,
                value: String::new(),
            },
        ]
    }

    fn sign_in_with(&self, values: &[(String, String)]) -> Result<(), String> {
        let server = values
            .iter()
            .find(|(k, _)| k == "server")
            .map_or("", |(_, v)| v.as_str());
        let password = values
            .iter()
            .find(|(k, _)| k == "password")
            .map_or("", |(_, v)| v.as_str());
        if password != "open-sesame" {
            return Err("Wrong password".into());
        }
        *self.0.lock().unwrap() = Some(format!("alice@{server}"));
        Ok(())
    }

    fn sign_out(&self) -> Result<(), String> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
}

#[test]
fn a_source_with_sign_in_fields_uses_the_form_dialog_and_masks_secrets() {
    let config = alpaca_scratch::folder("accounts-form");
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config),
        Player::silent(),
    );
    app.start();
    app.step();
    app.step();
    let form = Arc::new(FormSource(Arc::new(Mutex::new(None))));
    app.player.borrow_mut().set_sources(vec![form]);
    app.command(command::PREFERENCES);
    until(&mut app, "form source account", |app| {
        says(app, "Account").as_deref() == Some("Not signed in")
    });

    // clicking Sign In opens the form dialog rather than starting browser sign-in
    app.set_preference("source.in.form", "");
    assert!(app.dialog_shown());
    assert!(app.signing_in().is_none());

    // type server, Tab to password, type wrong password, confirm secret cannot be copied
    let dialog = alpaca_app::DIALOG_WINDOW;
    assert!(app.type_text(dialog, "music.test"));
    assert!(app.key_in(dialog, "tab"));
    assert!(app.type_text(dialog, "wrong"));
    assert!(app.key_in(dialog, "ctrl+a"));
    assert_eq!(app.selected_text(), "");

    // submit wrong password: dialog stays open with error after background attempt
    assert!(app.key_in(dialog, "return"));
    until(&mut app, "failed form sign-in", |app| {
        app.signing_in().is_none()
    });
    assert!(app.dialog_shown());
    assert_eq!(says(&app, "Account").as_deref(), Some("Not signed in"));

    // replace password with the right one and submit: dialog closes and account is signed in
    assert!(app.key_in(dialog, "ctrl+a"));
    assert!(app.type_text(dialog, "open-sesame"));
    assert!(app.key_in(dialog, "return"));
    until(&mut app, "successful form sign-in", |app| {
        !app.dialog_shown() && app.signing_in().is_none()
    });
    assert_eq!(
        says(&app, "Account").as_deref(),
        Some("Signed in as alice@music.test")
    );
}

#[test]
fn built_in_sources_stay_hidden_until_added_persist_and_can_be_removed() {
    let config = alpaca_scratch::folder("accounts-builtin");
    let start = |config: &std::path::Path| {
        let mut app = App::with(
            Options::default(),
            &resources(),
            (1728, 1000),
            Some(config.to_path_buf()),
            Player::silent(),
        );
        app.start();
        app.step();
        app.step();
        app
    };
    let mut app = start(&config);
    // before adding, no built-in sources are active
    assert!(app.source_names().is_empty());

    // open Add Source… via Preferences > Sources and pick the first built-in source
    app.set_preference("sources.add", "");
    assert!(app.dialog_shown());
    assert!(app.key_in(alpaca_app::DIALOG_WINDOW, "return"));
    assert_eq!(app.source_names().len(), 1);
    let added_id = app.player.borrow().sources()[0].id().to_string();
    // adding a built-in source with sign-in fields opens its sign-in form right away
    assert!(app.dialog_shown());
    assert!(app.key_in(alpaca_app::DIALOG_WINDOW, "escape"));
    assert!(!app.dialog_shown());

    // persists across restarts
    app.save();
    let mut again = start(&config);
    assert_eq!(again.source_names().len(), 1);
    assert!(again
        .source_detail_model(&added_id)
        .is_some_and(|d| d.can_remove));

    // removing drops it and persists
    again.set_preference(&format!("source.remove.{added_id}"), "");
    assert!(again.source_names().is_empty());
    again.save();
    let third = start(&config);
    assert!(third.source_names().is_empty());
}

#[test]
fn plugin_archive_installs_after_confirmation_and_can_be_removed() {
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    let config = alpaca_scratch::folder("accounts-install-file");
    let archive_path = config.join("sample-plugin.zip");
    {
        let file = std::fs::File::create(&archive_path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let opts = SimpleFileOptions::default();
        writer.start_file("sample/source.txt", opts).unwrap();
        writer
            .write_all(b"name\tSample Plugin\napi\t1.2\nrun\t/bin/true\n")
            .unwrap();
        writer.finish().unwrap();
    }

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
    app.take_requests();

    // Install from File asks the shell for a .zip archive.
    app.set_preference("sources.install.file", "");
    assert_eq!(
        app.take_requests(),
        [Request::Ask(alpaca_app::Ask::SourcePlugin)]
    );

    // Picking an archive opens the confirmation dialog first (never installs silently).
    app.picked(
        alpaca_app::Ask::SourcePlugin,
        &[archive_path.to_string_lossy().into_owned()],
    );
    assert!(app.dialog_shown());
    assert!(!config.join("Sources/sample/source.txt").exists());

    // Confirming installs into Sources/sample/ and reloads active sources.
    assert!(app.key_in(alpaca_app::DIALOG_WINDOW, "return"));
    assert!(!app.dialog_shown());
    assert!(config.join("Sources/sample/source.txt").is_file());
    assert!(app.source_names().iter().any(|n| n == "Sample Plugin"));
    assert!(says(&app, "Installed Sample Plugin").is_some());

    // Remove deletes the installed plugin folder and unloads the source.
    app.set_preference("source.remove.sample", "");
    assert!(!config.join("Sources/sample").exists());
    assert!(!app.source_names().iter().any(|n| n == "Sample Plugin"));

    // Install from GitHub opens a prompt and validates bad URLs immediately.
    app.set_preference("sources.install.url", "");
    assert!(app.dialog_shown());
    assert!(app.type_text(alpaca_app::DIALOG_WINDOW, "https://example.com/bad"));
    assert!(app.key_in(alpaca_app::DIALOG_WINDOW, "return"));
    assert!(!app.dialog_shown());
    assert!(says(
        &app,
        "Only github.com repository and release addresses are supported."
    )
    .is_some());
}

#[test]
#[ignore = "requires a live server via ALPACA_LIVE_SERVER, ALPACA_LIVE_USER, ALPACA_LIVE_PASS"]
fn live_built_in_source_scans_plays_seeks_and_transcodes() {
    let server = std::env::var("ALPACA_LIVE_SERVER").expect("ALPACA_LIVE_SERVER");
    let user = std::env::var("ALPACA_LIVE_USER").expect("ALPACA_LIVE_USER");
    let pass = std::env::var("ALPACA_LIVE_PASS").expect("ALPACA_LIVE_PASS");
    let config = alpaca_scratch::folder("accounts-live-builtin");
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config),
        Player::silent(),
    );
    app.start();
    app.step();
    app.step();
    // add built-in source via Add Source… (optional ALPACA_LIVE_PICK selects by index)
    let pick: usize = std::env::var("ALPACA_LIVE_PICK")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    app.set_preference("sources.add", "");
    for _ in 0..pick {
        assert!(app.key_in(alpaca_app::DIALOG_WINDOW, "down"));
    }
    assert!(app.key_in(alpaca_app::DIALOG_WINDOW, "return"));
    assert!(app.dialog_shown());
    // fill in server, user, password in the sign-in form and submit
    let dialog = alpaca_app::DIALOG_WINDOW;
    assert!(app.type_text(dialog, &server));
    assert!(app.key_in(dialog, "tab"));
    assert!(app.type_text(dialog, &user));
    assert!(app.key_in(dialog, "tab"));
    assert!(app.type_text(dialog, &pass));
    assert!(app.key_in(dialog, "return"));
    until(&mut app, "live sign-in", |app| {
        !app.dialog_shown() && app.signing_in().is_none()
    });
    scanned(&mut app);
    assert_eq!(says(&app, "In the library").as_deref(), Some("3 tracks"));

    // play all tracks from the source, seek the first, and play all 3 to completion
    app.command(command::SOURCE);
    {
        let mut player = app.player.borrow_mut();
        assert_eq!(player.entries().len(), 3);
        player.seek_to(2_000);
        let over = Instant::now() + Duration::from_secs(15);
        while player.status() != alpaca_player::Status::Stopped && Instant::now() < over {
            player.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(player.status(), alpaca_player::Status::Stopped);
        assert!(player.failure().is_none(), "{:?}", player.failure());
        assert!(
            player
                .entries()
                .iter()
                .any(|e| e.info.sample_rate == 48_000),
            "expected 48 kHz FLAC track sample rate to be detected"
        );
    }

    // switch quality to 128 kbps transcoded MP3 and play + seek again
    let id = app.player.borrow().sources()[0].id().to_string();
    app.set_preference(&format!("source.set.{id}/quality"), "128");
    until(&mut app, "quality set to 128", |app| {
        says(app, "Quality").as_deref() == Some("128")
    });
    {
        let mut player = app.player.borrow_mut();
        player.play_index(0);
        player.seek_to(2_000);
        let over = Instant::now() + Duration::from_secs(15);
        while player.index() == 0
            && player.status() != alpaca_player::Status::Stopped
            && Instant::now() < over
        {
            player.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(player.failure().is_none(), "{:?}", player.failure());
    }
}
