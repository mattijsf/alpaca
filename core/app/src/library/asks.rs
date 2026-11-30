// SPDX-License-Identifier: GPL-3.0-or-later

//! Questions to the music sources that the library's window asks while it shows: a
//! source's playlists, a playlist's tracks, what a search finds among all a source could
//! play. A source may take its time, so each question is asked on a separate thread and
//! its answer kept, and the window draws with what there is so far.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use alpaca_sources::{Answer, MusicSource, Question};

/// How many answers are kept: those last asked for.
const KEPT: usize = 48;

/// A question as it is kept by: the source's id, the kind of question and what it is
/// about.
type Key = (String, &'static str, String);

/// What is known of a question.
enum Known {
    /// It is being asked.
    Waiting,
    /// The answer; an empty one from a source that could not say.
    Answer(Arc<Answer>),
}

/// The questions asked and their answers.
pub(super) struct Asks {
    answering: Sender<(Key, Answer)>,
    answers: Receiver<(Key, Answer)>,
    known: HashMap<Key, Known>,
    /// The questions of `known`, the one asked longest ago first.
    order: VecDeque<Key>,
    /// How many answers came so far: what was drawn before another came is out of date.
    came: u64,
}

impl Default for Asks {
    fn default() -> Asks {
        let (answering, answers) = channel();
        Asks {
            answering,
            answers,
            known: HashMap::new(),
            order: VecDeque::new(),
            came: 0,
        }
    }
}

fn key(source: &dyn MusicSource, question: &Question) -> Key {
    let (kind, about) = question.words();
    (source.id().to_string(), kind, about.to_string())
}

impl Asks {
    /// The answer of `source` to `question`, of `most` tracks or groups at most, asked a
    /// page at a time. `None` while it is being asked, which starts with the first call.
    pub(super) fn get(
        &mut self,
        source: &Arc<dyn MusicSource>,
        question: &Question,
        most: usize,
    ) -> Option<Arc<Answer>> {
        let key = key(source.as_ref(), question);
        match self.known.get(&key) {
            Some(Known::Answer(answer)) => return Some(answer.clone()),
            Some(Known::Waiting) => return None,
            None => {}
        }
        let (source, question) = (source.clone(), question.clone());
        let (answering, asked) = (self.answering.clone(), key.clone());
        let work = move || {
            let _ = answering.send((asked, whole(source.as_ref(), &question, most)));
        };
        let thread = std::thread::Builder::new().name("library ask".into());
        if thread.spawn(work).is_ok() {
            self.known.insert(key.clone(), Known::Waiting);
            self.order.push_back(key);
        }
        None
    }

    /// The answer of `source` to `question` when it came already; nothing is asked.
    pub(super) fn known(
        &self,
        source: &Arc<dyn MusicSource>,
        question: &Question,
    ) -> Option<Arc<Answer>> {
        match self.known.get(&key(source.as_ref(), question)) {
            Some(Known::Answer(answer)) => Some(answer.clone()),
            _ => None,
        }
    }

    /// Takes the answers that came since the last look. True when one did.
    pub(super) fn take(&mut self) -> bool {
        let mut any = false;
        while let Ok((key, answer)) = self.answers.try_recv() {
            // an answer to a question that was let go meanwhile is of no use
            if let Some(known) = self.known.get_mut(&key) {
                *known = Known::Answer(Arc::new(answer));
                (self.came, any) = (self.came + 1, true);
            }
        }
        // the oldest answers go; a question still being asked stays
        while self.order.len() > KEPT {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if matches!(self.known.get(&oldest), Some(Known::Waiting)) {
                self.order.push_back(oldest);
                break;
            }
            self.known.remove(&oldest);
        }
        any
    }

    /// Whether a question is being asked.
    pub(super) fn waiting(&self) -> bool {
        self.known
            .values()
            .any(|known| matches!(known, Known::Waiting))
    }

    /// How many answers came so far.
    pub(super) fn came(&self) -> u64 {
        self.came
    }

    /// Lets go of every answer: the next look asks again.
    pub(super) fn forget(&mut self) {
        self.known.clear();
        self.order.clear();
        self.came += 1;
    }
}

/// All pages of the answer of `source` to `question`, until it holds `most` tracks or
/// groups. A source that cannot say gives what it said until then.
fn whole(source: &dyn MusicSource, question: &Question, most: usize) -> Answer {
    let mut all = Answer::default();
    for page in 0.. {
        let Ok(answer) = source.ask(question, page) else {
            break;
        };
        let none = answer.tracks.is_empty() && answer.groups.is_empty();
        all.tracks.extend(answer.tracks);
        all.groups.extend(answer.groups);
        if !answer.more || none || all.tracks.len() >= most || all.groups.len() >= most {
            break;
        }
    }
    all.tracks.truncate(most);
    all.groups.truncate(most);
    all
}
