//! What happens, one step in a line. Empty lines and those that begin with `#`
//! are for whoever reads them.
//!
//! | | |
//! |---|---|
//! | `set <key> <value>` | A setting of the plugin, in place of the default of its manifest. Before everything else |
//! | `name <member> <name>` | Otherwise a member is "Member 3". Before everything else |
//! | `open <member>` | The member opens a page that is not in the window |
//! | `open <member> <w>x<h>` | The same, in the window and so large. One member can have several |
//! | `close <member>` | All pages of the member close |
//! | `press <who> <key>` | The member looks at the button and presses it. `any` is whoever can; `check\|call` is the one of these that is there. It is waited for |
//! | `slide <who> <value> <key>` | Moves a slider |
//! | `sees <member> <key>` | Waits until a page of the member has something whose key begins like this |
//! | `speaks <member> ...` | These speak from now on, and nobody else |
//! | `wait <ms>` | So long after the step before, pictures not counted |
//! | `skip <ms>` | The clock of the party goes on by so much at once |
//! | `shot <name>` | A picture of each page in the window, `<name>-<member>-<w>x<h>.png` |
//! | `measure <name>` | How much of its time the window worked since the last one |

use std::{collections::BTreeMap, str::FromStr};

/// How large a page is, in logical pixels.
pub type Size = (u32, u32);

/// Who does something.
#[derive(Clone, Copy, Debug)]
pub enum Who {
    Member(u64),
    Any,
}

/// What somebody does with a thing of a page.
#[derive(Clone, Copy, Debug)]
pub enum Deed {
    Press,
    Slide(f32),
}

#[derive(Clone, Debug)]
pub enum Step {
    Open(u64, Option<Size>),
    Close(u64),
    /// One of these keys.
    Does(Who, Deed, Vec<String>),
    Sees(u64, String),
    Speak(Vec<u64>),
    Wait(u64),
    Skip(u64),
    Shot(String),
    Measure(String),
}

#[derive(Debug, Default)]
pub struct Steps {
    pub settings: BTreeMap<String, String>,
    pub names: BTreeMap<u64, String>,
    pub all: Vec<Step>,
}

impl Steps {
    /// Reads the file, or says which line is none of the words above.
    pub fn read(text: &str) -> Result<Self, String> {
        let mut steps = Self::default();
        for (line, number) in text.lines().map(str::trim).zip(1..) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            steps
                .add(word, rest.trim())
                .ok_or_else(|| format!("line {number} is no step: {line}"))?;
        }
        Ok(steps)
    }

    fn add(&mut self, word: &str, rest: &str) -> Option<()> {
        let two = || rest.split_once(' ');
        let step = match word {
            "set" => {
                let (key, value) = two()?;
                self.settings.insert(key.to_owned(), value.to_owned());
                return Some(());
            }
            "name" => {
                let (member, name) = two()?;
                self.names.insert(member.parse().ok()?, name.to_owned());
                return Some(());
            }
            "open" => match two() {
                Some((member, size)) => Step::Open(member.parse().ok()?, Some(pair(size, 'x')?)),
                None => Step::Open(rest.parse().ok()?, None),
            },
            "close" => Step::Close(rest.parse().ok()?),
            "press" => {
                let (by, keys) = two()?;
                Step::Does(who(by)?, Deed::Press, one_of(keys))
            }
            "slide" => {
                let (by, rest) = two()?;
                let (value, keys) = rest.split_once(' ')?;
                Step::Does(who(by)?, Deed::Slide(value.parse().ok()?), one_of(keys))
            }
            "sees" => {
                let (member, key) = two()?;
                Step::Sees(member.parse().ok()?, key.to_owned())
            }
            "speaks" => {
                let members = rest.split_whitespace().map(str::parse);
                Step::Speak(members.collect::<Result<_, _>>().ok()?)
            }
            "wait" => Step::Wait(rest.parse().ok()?),
            "skip" => Step::Skip(rest.parse().ok()?),
            "shot" => Step::Shot(rest.to_owned()),
            "measure" => Step::Measure(rest.to_owned()),
            _ => return None,
        };
        self.all.push(step);
        Some(())
    }

    /// The pages that are in the window, in the order they open.
    pub fn shown(&self) -> impl Iterator<Item = (u64, Size)> {
        self.all.iter().filter_map(|step| match step {
            Step::Open(member, Some(size)) => Some((*member, *size)),
            _ => None,
        })
    }

    /// Everybody who opens a page.
    pub fn members(&self) -> impl Iterator<Item = u64> {
        self.all.iter().filter_map(|step| match step {
            Step::Open(member, _) => Some(*member),
            _ => None,
        })
    }
}

/// Two numbers such as `390x844` or `-1200,80`.
pub fn pair<T: FromStr>(text: &str, between: char) -> Option<(T, T)> {
    let (first, second) = text.split_once(between)?;
    Some((first.trim().parse().ok()?, second.trim().parse().ok()?))
}

fn who(word: &str) -> Option<Who> {
    match word {
        "any" => Some(Who::Any),
        member => member.parse().ok().map(Who::Member),
    }
}

fn one_of(keys: &str) -> Vec<String> {
    keys.split('|').map(str::to_owned).collect()
}
