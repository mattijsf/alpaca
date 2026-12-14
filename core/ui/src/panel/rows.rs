// SPDX-License-Identifier: GPL-3.0-or-later

//! What a panel holds and says: pages of rows, a row's kinds, and what a press asks for.

/// One page of a panel: a title, shown in the list of pages, and its rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The page's name.
    pub title: String,
    /// Whether what the page is about is on: its name shows a mark then.
    pub lit: bool,
    /// Its rows, top to bottom.
    pub rows: Vec<Row>,
}

/// One row of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// What a change of the row is told by; empty for a row that cannot change.
    pub id: String,
    /// What the row says.
    pub label: String,
    /// What kind of row it is, with its value.
    pub kind: Kind,
    /// Whether what the row sets is switched off for now: it shows dim and cannot be set.
    pub off: bool,
    /// What the row is for, in a sentence, for a tooltip; empty for none.
    pub help: String,
}

/// One vertical fader inside a [`Kind::FaderBank`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fader {
    /// What a change of the fader is told by; empty for one that cannot change.
    pub id: String,
    /// Short label shown under the fader (for example `"1.0k"`).
    pub label: String,
    /// Current integer position in `[min, max]`.
    pub value: i32,
    /// Default integer position, for double-click reset and modified highlight.
    pub default: i32,
    /// Minimum integer position.
    pub min: i32,
    /// Maximum integer position.
    pub max: i32,
    /// Optional zero reference position for bipolar fill (e.g. `0 dB` center).
    pub zero: Option<i32>,
    /// Compact readout shown above the fader (for example `"+3.5"` or `"0.0"`).
    pub text: String,
    /// Tooltip help text for this fader; empty for none.
    pub help: String,
}

/// What a row is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A title over the rows after it.
    Heading,
    /// A collapsible group header bar inside the top of its card, optionally with an
    /// enabling switch on the right.
    GroupHeader {
        /// Whether the group's body is currently collapsed.
        collapsed: bool,
        /// Optional `(toggle_id, is_on)` switch that enables or dims the group.
        toggle: Option<(String, bool)>,
    },
    /// A switch, on or off.
    Toggle(bool),
    /// One of a list of options.
    Choice {
        /// The value of the option picked.
        value: String,
        /// The options: each a name to show and the value it stands for.
        options: Vec<(String, String)>,
    },
    /// A number in a range.
    Slider {
        /// The number.
        value: i32,
        /// The least it can be.
        min: i32,
        /// The most.
        max: i32,
        /// What it moves by.
        step: i32,
        /// What it counts, shown after the number.
        unit: String,
        /// What to show beside it in place of the number and its unit; empty for those.
        text: String,
    },
    /// A studio console bank of vertical faders, with optional left scale ticks and horizontal
    /// scrolling when columns overflow.
    FaderBank {
        /// The vertical faders, left to right.
        faders: Vec<Fader>,
        /// Optional `(position, label)` ticks drawn in a fixed gutter to the left of the bank.
        scale: Vec<(i32, String)>,
    },
    /// Side-by-side columns of rows (for example two groups or controls in a horizontal row);
    /// stacks vertically automatically when narrow.
    Columns(Vec<Vec<Row>>),
    /// A button.
    Action,
    /// Something to read.
    Text(String),
}

impl Row {
    /// The row's value as text: `1` or `0` for a toggle, an option's value for a choice, a
    /// number for a slider, the text of a text row, nothing for the rest.
    pub fn value(&self) -> String {
        match &self.kind {
            Kind::Toggle(on) => u8::from(*on).to_string(),
            Kind::GroupHeader { collapsed, .. } => u8::from(*collapsed).to_string(),
            Kind::Choice { value, .. } | Kind::Text(value) => value.clone(),
            Kind::Slider { value, .. } => value.to_string(),
            Kind::Heading | Kind::Action | Kind::FaderBank { .. } | Kind::Columns(_) => {
                String::new()
            }
        }
    }
}

/// What the listener did to a row: its id and the value it now has, as [`Row::value`] spells
/// values out. An action has no value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// The row's id.
    pub id: String,
    /// Its new value.
    pub value: String,
}

/// A part of a panel the mouse can be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// The strip along the top, which the panel is dragged by.
    Title,
    /// The close button.
    Close,
    /// A page's name in the list at the side, by the page's place.
    Tab(usize),
    /// A row of the page shown, by its place: a row that can be set or pressed.
    Row(usize),
    /// The enabling switch inside a [`Kind::GroupHeader`] row.
    GroupToggle(usize),
    /// Vertical fader `fader` inside a [`Kind::FaderBank`] row `row`.
    Fader(usize, usize),
    /// Horizontal scrollbar of a [`Kind::FaderBank`] row `row`.
    FaderScroll(usize),
    /// Sub-row `(row, column, sub_row)` inside a [`Kind::Columns`] row.
    Cell(usize, usize, usize),
    /// Enabling switch inside a [`Kind::GroupHeader`] cell `(row, column, sub_row)`.
    CellToggle(usize, usize, usize),
    /// Vertical scrollbar of the content pane.
    Scroll,
}

/// What a release of the mouse on a panel asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing the app has to do.
    Nothing,
    /// A row was set, or an action pressed.
    Changed(Change),
    /// A choice was pressed: the app shows its options and sets the one picked.
    Choose(usize),
    /// A choice inside a [`Kind::Columns`] cell `(row, column, sub_row)` was pressed.
    ChooseCell(usize, usize, usize),
    /// The close box was pressed.
    Close,
}
