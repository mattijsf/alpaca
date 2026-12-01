// SPDX-License-Identifier: GPL-3.0-or-later

//! Questions to the music sources that a library asks while it shows: a source's
//! playlists, a playlist's tracks, what a search finds among all a source could play. A
//! source may take its time, so each question is asked apart from the thread that draws
//! ([`Spawn`]) and its answer kept, and the library shows what there is so far.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use alpaca_sources::{Answer, MusicSource, Question};

/// How many answers are kept: those last looked at.
const KEPT: usize = 48;
/// How long a source that could not answer is left alone before it is asked again.
const AGAIN: Duration = Duration::from_secs(10);

/// A question as it is kept by: the source's id, the kind of question and what it is
/// about.
type Key = (String, &'static str, String);

/// What is known of a question.
enum Known {
    /// It is being asked.
    Waiting,
    /// The answer.
    Answer(Arc<Answer>),
    /// The source could not say, at this moment: it is asked again after a while, and
    /// until then has nothing.
    Failed(Instant),
}

/// What starts the work it is handed so that the thread it is called on does not wait
/// for it: on another thread, as a rule. False when it could not be started, and then the
/// work is not kept: a question it was for is asked again by the next look. What says
/// true has to run the work, or the question waits for good.
pub type Spawn = fn(Box<dyn FnOnce() + Send>) -> bool;

/// The questions asked and their answers.
pub struct Asks {
    spawn: Spawn,
    answering: Sender<(Key, Option<Answer>)>,
    answers: Receiver<(Key, Option<Answer>)>,
    known: HashMap<Key, Known>,
    /// The questions of `known`, the one looked at longest ago first.
    order: VecDeque<Key>,
    /// How many answers came so far: what was drawn before another came is out of date.
    came: u64,
}

#[cfg(feature = "threads")]
impl Default for Asks {
    /// Each question on a thread started for it.
    fn default() -> Asks {
        Asks::new(|work| {
            let thread = std::thread::Builder::new().name("library ask".into());
            thread.spawn(work).is_ok()
        })
    }
}

impl Asks {
    /// No question asked yet; `spawn` starts the asking of each.
    pub fn new(spawn: Spawn) -> Asks {
        let (answering, answers) = channel();
        Asks {
            spawn,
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
    /// A source that could not say has an empty answer for a while, and is asked again
    /// by the first look after that.
    pub fn get(
        &mut self,
        source: &Arc<dyn MusicSource>,
        question: &Question,
        most: usize,
    ) -> Option<Arc<Answer>> {
        let key = key(source.as_ref(), question);
        match self.known.get(&key) {
            Some(Known::Answer(answer)) => {
                let answer = answer.clone();
                // looked at again: it is kept longer than those that are not
                if let Some(at) = self.order.iter().position(|kept| *kept == key) {
                    self.order.remove(at);
                    self.order.push_back(key);
                }
                return Some(answer);
            }
            Some(Known::Waiting) => return None,
            Some(Known::Failed(at)) if at.elapsed() < AGAIN => {
                return Some(Arc::new(Answer::default()));
            }
            Some(Known::Failed(_)) => {
                self.known.remove(&key);
                self.order.retain(|kept| *kept != key);
            }
            None => {}
        }
        let (source, question) = (source.clone(), question.clone());
        let (answering, asked) = (self.answering.clone(), key.clone());
        let work = move || {
            let _ = answering.send((asked, whole(source.as_ref(), &question, most)));
        };
        if (self.spawn)(Box::new(work)) {
            self.known.insert(key.clone(), Known::Waiting);
            self.order.push_back(key);
        }
        None
    }

    /// The answer of `source` to `question` when it came already; nothing is asked.
    pub fn known(&self, source: &Arc<dyn MusicSource>, question: &Question) -> Option<Arc<Answer>> {
        match self.known.get(&key(source.as_ref(), question)) {
            Some(Known::Answer(answer)) => Some(answer.clone()),
            _ => None,
        }
    }

    /// Takes the answers that came since the last look. True when one did.
    pub fn take(&mut self) -> bool {
        let mut any = false;
        while let Ok((key, answer)) = self.answers.try_recv() {
            // an answer to a question that was let go meanwhile is of no use
            if let Some(known) = self.known.get_mut(&key) {
                *known = match answer {
                    Some(answer) => Known::Answer(Arc::new(answer)),
                    None => Known::Failed(Instant::now()),
                };
                (self.came, any) = (self.came + 1, true);
            }
        }
        // a source that could not say is asked again by the next look, which this brings
        let before = self.known.len();
        self.known
            .retain(|_, known| !matches!(known, Known::Failed(at) if at.elapsed() >= AGAIN));
        if self.known.len() != before {
            self.order.retain(|key| self.known.contains_key(key));
            (self.came, any) = (self.came + 1, true);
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
    pub fn waiting(&self) -> bool {
        self.known
            .values()
            .any(|known| matches!(known, Known::Waiting))
    }

    /// Whether a source could not answer and is to be asked again.
    pub fn failed(&self) -> bool {
        self.known
            .values()
            .any(|known| matches!(known, Known::Failed(_)))
    }

    /// How many answers came so far.
    pub fn came(&self) -> u64 {
        self.came
    }

    /// Lets go of the answer of `source` to `question`: the next look asks it again. A
    /// question that is being asked just now stays: its answer is the new one.
    pub fn forget_one(&mut self, source: &Arc<dyn MusicSource>, question: &Question) {
        let key = key(source.as_ref(), question);
        if matches!(self.known.get(&key), Some(Known::Waiting)) {
            return;
        }
        self.known.remove(&key);
        self.order.retain(|kept| *kept != key);
        self.came += 1;
    }

    /// Lets go of every answer: the next look asks again.
    pub fn forget(&mut self) {
        self.known.clear();
        self.order.clear();
        self.came += 1;
    }
}

/// All pages of the answer of `source` to `question`, until it holds `most` tracks or
/// groups. A source that cannot say more gives what it said until then; one that cannot
/// say anything gives `None`.
fn whole(source: &dyn MusicSource, question: &Question, most: usize) -> Option<Answer> {
    let mut all = Answer::default();
    for page in 0.. {
        let Ok(answer) = source.ask(question, page) else {
            if page == 0 {
                return None;
            }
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
    Some(all)
}
