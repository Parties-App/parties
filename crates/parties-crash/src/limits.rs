//! How often a problem is reported: a crash that comes back with every start
//! says nothing new the tenth time.

use serde_json::{Value, json};

use crate::folder;

/// Reports made in one run of the program.
pub(crate) const MAX_PER_START: usize = 5;
/// Reports made in one day, over all starts.
pub(crate) const MAX_PER_DAY: usize = 10;
/// Of these, reports of the same problem.
pub(crate) const MAX_OF_ONE_PER_DAY: usize = 3;

const SECONDS_OF_A_DAY: u64 = 24 * 60 * 60;

/// What was reported in this run and today.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Limits {
    this_start: Vec<u64>,
    day: u64,
    today: Vec<Counted>,
}

/// A report that was counted.
#[derive(Debug, PartialEq, Eq)]
struct Counted {
    problem: u64,
    /// The name of the record it is made from, if an earlier run crashed: a
    /// start that dies before the record is gone finds it again.
    record: Option<String>,
}

impl Counted {
    fn of_value(value: &Value) -> Option<Self> {
        let record = match &value["record"] {
            Value::Null => None,
            name => Some(name.as_str().filter(|name| folder::is_name(name))?),
        };
        Some(Self {
            problem: value["problem"].as_u64()?,
            record: record.map(str::to_owned),
        })
    }

    fn to_value(&self) -> Value {
        json!({ "problem": self.problem, "record": self.record })
    }
}

impl Limits {
    /// Reads what an earlier run counted. What is not readable counts as
    /// nothing.
    pub(crate) fn of_text(text: &str) -> Self {
        let read: Value = serde_json::from_str(text).unwrap_or_default();
        let counted = read["today"].as_array().into_iter().flatten();
        Self {
            this_start: Vec::new(),
            day: read["day"].as_u64().unwrap_or_default(),
            today: counted
                .filter_map(Counted::of_value)
                .take(MAX_PER_DAY)
                .collect(),
        }
    }

    /// What the next run has to know.
    pub(crate) fn to_text(&self) -> String {
        let today: Vec<Value> = self.today.iter().map(Counted::to_value).collect();
        json!({ "day": self.day, "today": today }).to_string()
    }

    /// Counts a report of `problem` in this run, or says that there were
    /// enough: a problem is reported once in a run.
    pub(crate) fn take_now(&mut self, problem: u64, seconds: u64) -> bool {
        if self.this_start.contains(&problem)
            || self.this_start.len() >= MAX_PER_START
            || !self.take(problem, None, seconds)
        {
            return false;
        }
        self.this_start.push(problem);
        true
    }

    /// The same for the crash an earlier run ended with and wrote into
    /// `record`. A record that is counted already is not counted again: the
    /// start before this one died before it was done with it.
    pub(crate) fn take_of_earlier(&mut self, problem: u64, record: &str, seconds: u64) -> bool {
        self.take(problem, Some(record), seconds)
    }

    /// Forgets which record a report was made from: one that cannot be
    /// deleted counts each time it is found, or it would be sent for ever.
    /// Returns whether one was.
    pub(crate) fn forget_record(&mut self, record: &str) -> bool {
        let mut names = self.today.iter_mut().map(|counted| &mut counted.record);
        names.any(|name| name.take_if(|known| known == record).is_some())
    }

    fn take(&mut self, problem: u64, record: Option<&str>, seconds: u64) -> bool {
        let day = seconds / SECONDS_OF_A_DAY;
        if day != self.day {
            self.day = day;
            self.today.clear();
        }
        let is_counted = |known: &Counted| record.is_some() && known.record.as_deref() == record;
        if self.today.iter().any(is_counted) {
            return true;
        }
        let same = |known: &&Counted| known.problem == problem;
        let of_this = self.today.iter().filter(same).count();
        if self.today.len() >= MAX_PER_DAY || of_this >= MAX_OF_ONE_PER_DAY {
            return false;
        }
        self.today.push(Counted {
            problem,
            record: record.map(str::to_owned),
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = SECONDS_OF_A_DAY;

    /// The name of a record.
    fn named(number: u64) -> String {
        format!("{number:032x}")
    }

    #[test]
    fn a_run_reports_a_problem_once_and_five_problems_at_most() {
        let mut limits = Limits::default();
        assert!(limits.take_now(1, DAY));
        assert!(!limits.take_now(1, DAY));
        let taken = (2..100).filter(|problem| limits.take_now(*problem, DAY));
        assert_eq!(taken.count(), MAX_PER_START - 1);
    }

    #[test]
    fn a_day_has_ten_reports_over_all_starts() {
        let mut text = String::new();
        let mut taken = 0;
        for start in 0..100 {
            let mut limits = Limits::of_text(&text);
            taken += usize::from(limits.take_of_earlier(start, &named(start), DAY));
            taken += usize::from(limits.take_now(1000 + start, DAY + 5));
            text = limits.to_text();
        }
        assert_eq!(taken, MAX_PER_DAY);
        assert!(Limits::of_text(&text).take_now(1, 2 * DAY), "another day");
    }

    #[test]
    fn a_crash_that_comes_with_every_start_is_sent_three_times_a_day() {
        let mut text = String::new();
        let mut taken = 0;
        for start in 0..100 {
            let mut limits = Limits::of_text(&text);
            taken += usize::from(limits.take_of_earlier(7, &named(start), DAY));
            text = limits.to_text();
        }
        assert_eq!(taken, MAX_OF_ONE_PER_DAY);
    }

    #[test]
    fn a_record_that_is_found_again_is_counted_once() {
        let mut text = String::new();
        for _ in 0..100 {
            let mut limits = Limits::of_text(&text);
            assert!(limits.take_of_earlier(7, &named(1), DAY));
            assert_eq!(limits.today.len(), 1);
            text = limits.to_text();
        }
        // One that stays although it was deleted is as good as a new one.
        let mut limits = Limits::of_text(&text);
        for _ in 1..MAX_OF_ONE_PER_DAY {
            assert!(limits.forget_record(&named(1)));
            assert!(limits.take_of_earlier(7, &named(1), DAY));
        }
        assert!(limits.forget_record(&named(1)));
        assert!(!limits.take_of_earlier(7, &named(1), DAY));
    }

    #[test]
    fn what_cannot_be_read_counts_as_nothing() {
        let of_a_letter = r#"{"day":0,"today":[{"problem":1,"record":"a letter"}]}"#;
        for text in [
            "",
            "[]",
            "{\"day\":\"x\",\"today\":[\"a\",-1]}",
            "\u{0}",
            of_a_letter,
            r#"{"day":0,"today":[7,{"problem":-1},{"record":null}]}"#,
        ] {
            assert_eq!(Limits::of_text(text), Limits::default(), "{text}");
        }
        let one = Counted {
            problem: u64::MAX,
            record: Some(named(u64::MAX)),
        };
        let many = json!({ "day": u64::MAX, "today": vec![one.to_value(); 5000] });
        let read = Limits::of_text(&many.to_string());
        assert_eq!(read.today.len(), MAX_PER_DAY);
        // The longest file written is read again.
        let longest = read.to_text();
        assert!(longest.len() as u64 <= folder::MAX_COUNTS_LEN);
        assert_eq!(Limits::of_text(&longest), read);
    }
}
