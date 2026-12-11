// SPDX-License-Identifier: GPL-3.0-or-later

//! What the listener is asked and told in a box: files and folders to pick, and a message.
//! Picking files prefers `org.freedesktop.portal.FileChooser` over the session bus (working
//! on both Wayland and X11 with the desktop's native panel) and falls back to `zenity` or
//! `kdialog`, trying the one of the desktop in use first. The app waits for the answer, as
//! it waits for a system's own panel.

use std::process::Command;

use alpaca_app::Picker;

use super::Handle;

/// A program that shows such boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Zenity,
    Kdialog,
}

impl Tool {
    fn program(self) -> &'static str {
        match self {
            Tool::Zenity => "zenity",
            Tool::Kdialog => "kdialog",
        }
    }

    /// Both, the one that belongs to the desktop `desktop` names first.
    fn in_order(desktop: &str) -> [Tool; 2] {
        if desktop.to_ascii_uppercase().contains("KDE") {
            [Tool::Kdialog, Tool::Zenity]
        } else {
            [Tool::Zenity, Tool::Kdialog]
        }
    }

    /// What the program is started with to let the listener pick what `picker` asks for.
    /// It prints what was picked, a line for each. A box for files cannot also pick
    /// folders, so songs are picked as files.
    fn picking(self, picker: &Picker) -> Vec<String> {
        let words = |list: &[&str]| list.iter().map(ToString::to_string).collect::<Vec<_>>();
        let patterns = |endings: &[&str]| {
            let each: Vec<String> = endings.iter().map(|ending| format!("*.{ending}")).collect();
            each.join(" ")
        };
        match (self, *picker) {
            (
                Tool::Zenity,
                Picker::Open {
                    files,
                    many,
                    endings,
                    title,
                    ..
                },
            ) => {
                let mut args = words(&["--file-selection", "--title", title]);
                if !files {
                    args.push("--directory".into());
                } else if !endings.is_empty() {
                    args.push(format!("--file-filter={title} | {}", patterns(endings)));
                }
                if many {
                    args.extend(words(&["--multiple", "--separator", "\n"]));
                }
                args
            }
            (
                Tool::Zenity,
                Picker::Save {
                    ending,
                    name,
                    title,
                },
            ) => {
                let mut args = words(&["--file-selection", "--save", "--title", title]);
                args.extend(words(&["--confirm-overwrite", "--filename", name]));
                args.push(format!("--file-filter=*.{ending}"));
                args
            }
            (
                Tool::Kdialog,
                Picker::Open {
                    files,
                    many,
                    endings,
                    title,
                    ..
                },
            ) => {
                let mut args = words(&["--title", title]);
                if files {
                    args.extend(words(&["--getopenfilename", "."]));
                    if !endings.is_empty() {
                        args.push(patterns(endings));
                    }
                    if many {
                        args.extend(words(&["--multiple", "--separate-output"]));
                    }
                } else {
                    args.extend(words(&["--getexistingdirectory", "."]));
                }
                args
            }
            (
                Tool::Kdialog,
                Picker::Save {
                    ending,
                    name,
                    title,
                },
            ) => {
                let mut args = words(&["--title", title, "--getsavefilename", name]);
                args.push(format!("*.{ending}"));
                args
            }
        }
    }

    /// What the program is started with to say `text` under `title`.
    fn telling(self, title: &str, text: &str) -> Vec<String> {
        let words = |list: &[&str]| list.iter().map(ToString::to_string).collect();
        match self {
            // a file's name can hold what the program would read as markup
            Tool::Zenity => words(&["--info", "--no-markup", "--title", title, "--text", text]),
            Tool::Kdialog => words(&["--title", title, "--msgbox", text]),
        }
    }
}

/// Runs the first of the desktop's programs that is there with what `args` gives for it:
/// the lines it printed when the listener confirmed, nothing when they did not, and `None`
/// when neither program is installed.
fn run(args: impl Fn(Tool) -> Vec<String>) -> Option<Vec<String>> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    for tool in Tool::in_order(&desktop) {
        let Ok(ended) = Command::new(tool.program()).args(args(tool)).output() else {
            continue;
        };
        let printed = String::from_utf8_lossy(&ended.stdout);
        let lines = printed.lines().filter(|line| !line.is_empty());
        return Some(if ended.status.success() {
            lines.map(str::to_string).collect()
        } else {
            Vec::new()
        });
    }
    None
}

/// Lets the listener pick what `picker` asks for, and gives what they picked: paths;
/// nothing when they picked nothing.
pub(crate) fn ask(picker: &Picker, owner: Handle) -> Vec<String> {
    if let Some(paths) = portal::pick(picker, owner) {
        return paths;
    }
    run(|tool| tool.picking(picker)).unwrap_or_else(|| {
        eprintln!("alpaca: to pick files here, install zenity or kdialog");
        Vec::new()
    })
}

/// Tells the listener something: `title`, and `text` under it.
pub(crate) fn info(title: &str, text: &str) {
    // a box with no text of its own says its title as the text
    let (title, text) = if text.is_empty() {
        ("Alpaca", title)
    } else {
        (title, text)
    };
    if run(|tool| tool.telling(title, text)).is_none() {
        eprintln!("alpaca: {title}\n{text}");
    }
}

#[cfg(test)]
mod tests {
    use super::Tool;
    use alpaca_app::Picker;

    #[test]
    fn the_desktop_in_use_says_which_program_comes_first() {
        assert_eq!(Tool::in_order("KDE"), [Tool::Kdialog, Tool::Zenity]);
        assert_eq!(
            Tool::in_order("ubuntu:GNOME"),
            [Tool::Zenity, Tool::Kdialog]
        );
        assert_eq!(Tool::in_order(""), [Tool::Zenity, Tool::Kdialog]);
    }

    #[test]
    fn a_picker_becomes_what_each_program_is_started_with() {
        let songs = Picker::Open {
            files: true,
            folders: true,
            many: true,
            endings: &["mp3", "wav"],
            title: "Add Songs",
        };
        let zenity = Tool::Zenity.picking(&songs).join("|");
        assert_eq!(
            zenity,
            "--file-selection|--title|Add Songs|--file-filter=Add Songs | *.mp3 *.wav\
             |--multiple|--separator|\n"
        );
        let kdialog = Tool::Kdialog.picking(&songs).join("|");
        assert_eq!(
            kdialog,
            "--title|Add Songs|--getopenfilename|.|*.mp3 *.wav|--multiple|--separate-output"
        );

        let folder = Picker::Open {
            files: false,
            folders: true,
            many: false,
            endings: &[],
            title: "Presets",
        };
        assert!(Tool::Zenity
            .picking(&folder)
            .contains(&"--directory".to_string()));
        assert!(Tool::Kdialog
            .picking(&folder)
            .contains(&"--getexistingdirectory".to_string()));

        let list = Picker::Save {
            ending: "m3u",
            name: "playlist.m3u",
            title: "Save",
        };
        assert!(Tool::Zenity.picking(&list).contains(&"--save".to_string()));
        assert_eq!(
            Tool::Kdialog.picking(&list)[2..],
            ["--getsavefilename", "playlist.m3u", "*.m3u"]
        );
    }

    #[test]
    fn a_message_is_plain_text() {
        let zenity = Tool::Zenity.telling("Alpaca", "<b>not bold</b>");
        assert!(zenity.contains(&"--no-markup".to_string()));
        assert_eq!(
            Tool::Kdialog.telling("Alpaca", "Hello")[2..],
            ["--msgbox", "Hello"]
        );
    }

    #[test]
    fn portal_options_and_uris_match_the_spec() {
        let songs = Picker::Open {
            files: true,
            folders: true,
            many: true,
            endings: &["mp3", "flac"],
            title: "Add Files",
        };
        let (method, title, opts) = super::portal::request_args(&songs, "alpaca_1_1");
        assert_eq!(method, "OpenFile");
        assert_eq!(title, "Add Files");
        assert!(bool::try_from(&opts["modal"]).unwrap());
        assert!(bool::try_from(&opts["multiple"]).unwrap());
        assert!(!opts.contains_key("directory"));
        assert!(opts.contains_key("filters"));
        assert!(opts.contains_key("current_filter"));
        assert_eq!(
            String::try_from(opts["handle_token"].try_clone().unwrap()).unwrap(),
            "alpaca_1_1"
        );
        // verify D-Bus wire signature for filters: a(sa(us)) and current_filter: (sa(us))
        assert_eq!(opts["filters"].value_signature(), "a(sa(us))");
        assert_eq!(opts["current_filter"].value_signature(), "(sa(us))");

        let folder = Picker::Open {
            files: false,
            folders: true,
            many: true,
            endings: &[],
            title: "Add Folder",
        };
        let (method, _, opts) = super::portal::request_args(&folder, "alpaca_1_2");
        assert_eq!(method, "OpenFile");
        assert!(bool::try_from(&opts["directory"]).unwrap());
        assert!(bool::try_from(&opts["multiple"]).unwrap());
        assert!(!opts.contains_key("filters"));

        let save = Picker::Save {
            ending: "m3u8",
            name: "Playlist.m3u8",
            title: "Save Playlist",
        };
        let (method, _, opts) = super::portal::request_args(&save, "alpaca_1_3");
        assert_eq!(method, "SaveFile");
        assert_eq!(
            String::try_from(opts["current_name"].try_clone().unwrap()).unwrap(),
            "Playlist.m3u8"
        );
        assert_eq!(opts["filters"].value_signature(), "a(sa(us))");

        assert_eq!(super::portal::parent_window(0), "");
        assert_eq!(super::portal::parent_window(0x2a0_0003), "x11:2a00003");

        assert_eq!(
            super::portal::uri_to_path("file:///home/user/Music/01%20-%20Caf%C3%A9%20%231.mp3")
                .as_deref(),
            Some("/home/user/Music/01 - Café #1.mp3")
        );
        assert_eq!(
            super::portal::uri_to_path("file://localhost/tmp/test%3F.wav").as_deref(),
            Some("/tmp/test?.wav")
        );
        assert_eq!(
            super::portal::uri_to_path("https://example.com/a.mp3"),
            None
        );
        assert_eq!(super::portal::uri_to_path("file:///bad%00name"), None);
    }
}

/// Native file picker over D-Bus (`org.freedesktop.portal.FileChooser`).
mod portal {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU64, Ordering};

    use alpaca_app::Picker;
    use zbus::{
        AsyncDrop, Connection, MatchRule, MessageStream, ObjectPath, OwnedObjectPath, OwnedVariant,
        Variant,
    };

    use super::super::Handle;

    const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
    const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
    const FILE_CHOOSER_IFACE: &str = "org.freedesktop.portal.FileChooser";
    const REQUEST_IFACE: &str = "org.freedesktop.portal.Request";

    type PortalFilter = (String, Vec<(u32, String)>);

    static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

    /// Opens the portal file chooser and returns `Some(paths)` when the portal handled the
    /// interaction (empty when cancelled), or `None` when the portal is unavailable or failed.
    pub(super) fn pick(picker: &Picker, owner: Handle) -> Option<Vec<String>> {
        zbus::block_on(pick_async(picker, owner)).ok().flatten()
    }

    async fn pick_async(picker: &Picker, owner: Handle) -> zbus::Result<Option<Vec<String>>> {
        let conn = Connection::session().await?;
        if matches!(picker, Picker::Open { files: false, .. }) && !supports_directory(&conn).await?
        {
            return Ok(None);
        }
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(PORTAL_DEST)
            .interface(REQUEST_IFACE)
            .member("Response")
            .build()?;
        let mut stream = MessageStream::for_match_rule(rule, &conn, None).await?;
        let result = send_and_wait(&conn, &mut stream, picker, owner).await;
        stream.async_drop().await;
        result
    }

    async fn send_and_wait(
        conn: &Connection,
        stream: &mut MessageStream,
        picker: &Picker,
        owner: Handle,
    ) -> zbus::Result<Option<Vec<String>>> {
        let token = format!(
            "alpaca_{}_{}",
            std::process::id(),
            NEXT_TOKEN.fetch_add(1, Ordering::Relaxed)
        );
        let (method, title, options) = request_args(picker, &token);
        let parent = parent_window(owner);
        let reply = conn
            .call_method(
                Some(PORTAL_DEST),
                PORTAL_PATH,
                Some(FILE_CHOOSER_IFACE),
                method,
                &(parent.as_str(), title, options),
            )
            .await?;
        let request_path: OwnedObjectPath = reply.body().deserialize()?;
        wait_response(stream, &request_path.as_ref()).await
    }

    async fn supports_directory(conn: &Connection) -> zbus::Result<bool> {
        let reply = conn
            .call_method(
                Some(PORTAL_DEST),
                PORTAL_PATH,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(FILE_CHOOSER_IFACE, "version"),
            )
            .await?;
        let variant: OwnedVariant = reply.body().deserialize()?;
        Ok(u32::try_from(variant).is_ok_and(|version| version >= 3))
    }

    async fn wait_response(
        stream: &mut MessageStream,
        request_path: &ObjectPath<'_>,
    ) -> zbus::Result<Option<Vec<String>>> {
        while let Some(msg) = next_message(stream).await {
            let msg = msg?;
            if msg.header().path() != Some(request_path) {
                continue;
            }
            let (code, results): (u32, HashMap<String, OwnedVariant>) = msg.body().deserialize()?;
            return Ok(match code {
                0 => Some(extract_uris(results)),
                1 => Some(Vec::new()),
                _ => None,
            });
        }
        Ok(None)
    }

    async fn next_message(stream: &mut MessageStream) -> Option<zbus::Result<zbus::Message>> {
        use zbus::export::futures_core::stream::Stream;
        std::future::poll_fn(|cx| std::pin::Pin::new(&mut *stream).poll_next(cx)).await
    }

    /// Formats `owner` per the portal Window Identifiers specification.
    pub(super) fn parent_window(owner: Handle) -> String {
        if owner == 0 {
            String::new()
        } else {
            format!("x11:{owner:x}")
        }
    }

    /// Builds the `FileChooser` D-Bus method name, dialog title, and `a{sv}` options dict.
    pub(super) fn request_args(
        picker: &Picker,
        token: &str,
    ) -> (
        &'static str,
        &'static str,
        HashMap<&'static str, Variant<'static>>,
    ) {
        let mut options = HashMap::new();
        options.insert("handle_token", Variant::from(token.to_string()));
        options.insert("modal", Variant::from(true));
        match *picker {
            Picker::Open {
                files,
                many,
                endings,
                title,
                ..
            } => {
                options.insert("multiple", Variant::from(many));
                if !files {
                    options.insert("directory", Variant::from(true));
                } else if !endings.is_empty() {
                    insert_filters(&mut options, title, endings);
                }
                ("OpenFile", title, options)
            }
            Picker::Save {
                ending,
                name,
                title,
            } => {
                options.insert("current_name", Variant::from(name.to_string()));
                if !ending.is_empty() {
                    insert_filters(&mut options, &format!("*.{ending}"), &[ending]);
                }
                ("SaveFile", title, options)
            }
        }
    }

    fn insert_filters(
        options: &mut HashMap<&'static str, Variant<'static>>,
        label: &str,
        endings: &[&str],
    ) {
        let filters = portal_filters(label, endings);
        if let Some(first) = filters.first().cloned() {
            options.insert("current_filter", Variant::from(first));
            options.insert("filters", Variant::from(filters));
        }
    }

    fn portal_filters(label: &str, endings: &[&str]) -> Vec<PortalFilter> {
        if endings.is_empty() {
            return Vec::new();
        }
        let patterns = endings
            .iter()
            .map(|ending| (0, format!("*.{ending}")))
            .collect();
        vec![
            (label.to_string(), patterns),
            ("All files".to_string(), vec![(0, "*".to_string())]),
        ]
    }

    fn extract_uris(mut results: HashMap<String, OwnedVariant>) -> Vec<String> {
        let Some(uris) = results.remove("uris") else {
            return Vec::new();
        };
        Vec::<String>::try_from(uris)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|uri| uri_to_path(&uri))
            .collect()
    }

    /// Converts a local `file://` URI returned by the portal into a filesystem path.
    pub(super) fn uri_to_path(uri: &str) -> Option<String> {
        let rest = uri
            .strip_prefix("file://localhost/")
            .or_else(|| uri.strip_prefix("file:///"))?;
        let mut bytes = Vec::with_capacity(rest.len() + 1);
        bytes.push(b'/');
        let raw = rest.as_bytes();
        let mut i = 0;
        while i < raw.len() {
            if raw[i] == b'%' {
                let hi = raw.get(i + 1).and_then(|b| hex_digit(*b));
                let lo = raw.get(i + 2).and_then(|b| hex_digit(*b));
                if let (Some(hi), Some(lo)) = (hi, lo) {
                    bytes.push((hi << 4) | lo);
                    i += 3;
                    continue;
                }
            }
            bytes.push(raw[i]);
            i += 1;
        }
        if bytes.contains(&0) {
            return None;
        }
        String::from_utf8(bytes).ok()
    }

    fn hex_digit(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
}
