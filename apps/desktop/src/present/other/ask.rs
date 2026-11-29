// SPDX-License-Identifier: GPL-3.0-or-later

//! What the listener is asked and told in a box: files, folders and a line of text to
//! pick, and a message. A Linux desktop brings a program for this, `zenity` where GNOME's
//! toolkit is at home and `kdialog` on KDE; the one of the desktop in use is tried first.
//! The app waits for the program to end, as it waits for a system's own panel.

use std::process::Command;

use alpaca_app::Picker;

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
            (Tool::Zenity, Picker::Text { title, hint, .. }) => {
                words(&["--entry", "--title", title, "--text", hint])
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
            (Tool::Kdialog, Picker::Text { title, hint, .. }) => {
                words(&["--title", title, "--inputbox", hint])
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

/// Lets the listener pick what `picker` asks for, and gives what they picked: paths, or a
/// line of text; nothing when they picked nothing.
pub(crate) fn ask(picker: &Picker) -> Vec<String> {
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

        let address = Picker::Text {
            title: "Add URL",
            hint: "A stream's address",
            placeholder: "",
            done: "Add",
        };
        assert_eq!(Tool::Zenity.picking(&address)[0], "--entry");
        assert_eq!(Tool::Kdialog.picking(&address)[2], "--inputbox");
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
}
