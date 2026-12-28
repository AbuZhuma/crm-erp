//! Weeks of a package moved to the person's dates (docs/079, part 4). Week 1 starts on the
//! Monday of the start; the part «from the start» takes the weeks up to the parts «to the
//! exam», which keep their length and end the week before the exam's week. A date keeps
//! its weekday inside its week; a week number grows by the workspace's own numbering.

use chrono::{Datelike, Duration, NaiveDate};

use super::{Mode, Segment};

/// The Monday of the week of `d`.
pub fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(i64::from(d.weekday().num_days_from_monday()))
}

/// The week of `d` counted from week 1 starting on `first`.
pub fn week_of(d: NaiveDate, first: NaiveDate) -> i64 {
    (d - first).num_days().div_euclid(7) + 1
}

/// How a package's weeks and dates move.
#[derive(Debug, Clone)]
pub struct Weeks {
    pub base: NaiveDate,
    pub start: NaiveDate,
    /// The part «from the start» in the sample, and in the person's plan.
    pub old_len: i64,
    pub new_len: i64,
    /// Weeks after that part move by this many.
    pub shift: i64,
    /// Added to every week number: the workspace's week of this plan's week 1, less one.
    pub offset: i64,
    /// The exam's week in the person's plan, if asked.
    pub exam_week: Option<i64>,
}

/// The time between the start and the exam is too short for the parts «to the exam».
#[derive(Debug, PartialEq)]
pub struct TooShort {
    /// Weeks missing.
    pub missing: i64,
}

impl Weeks {
    /// `sample_exam` and `exam`: the exam date of the sample and the one given.
    pub fn new(
        base: NaiveDate,
        segments: &[Segment],
        sample_exam: Option<NaiveDate>,
        start: NaiveDate,
        exam: Option<NaiveDate>,
    ) -> Result<Weeks, TooShort> {
        let start = monday(start);
        let old_len = segments
            .iter()
            .find(|s| s.mode == Mode::Start)
            .map_or(0, |s| s.to - s.from + 1);
        let exam_week = exam.map(|d| week_of(d, start));
        let shift = match (sample_exam, exam_week) {
            (Some(s), Some(n)) => n - week_of(s, base),
            _ => 0,
        };
        let new_len = old_len + shift;
        if old_len > 0 && new_len < 1 {
            return Err(TooShort {
                missing: 1 - new_len,
            });
        }
        Ok(Weeks {
            base,
            start,
            old_len,
            new_len,
            shift,
            offset: 0,
            exam_week,
        })
    }

    /// The week `w` of the sample in the person's plan, before the workspace's numbering:
    /// spread evenly over the part «from the start», moved after it.
    pub fn local(&self, w: i64) -> i64 {
        if w < 1 {
            return w;
        }
        if w > self.old_len {
            return w + self.shift;
        }
        if self.old_len == 1 {
            return 1;
        }
        let spread = (w - 1) as f64 * (self.new_len - 1) as f64 / (self.old_len - 1) as f64;
        1 + spread.round() as i64
    }

    /// The week `w` of the sample as the workspace numbers it.
    pub fn week(&self, w: i64) -> i64 {
        self.local(w) + self.offset
    }

    /// A date of the sample in the person's plan: its week moved, its weekday kept.
    pub fn date(&self, d: NaiveDate) -> NaiveDate {
        let w = week_of(d, self.base);
        let day = (d - self.base).num_days().rem_euclid(7);
        self.start + Duration::days((self.local(w) - 1) * 7 + day)
    }

    /// The Monday of the plan's week `n` (before the workspace's numbering).
    pub fn monday_of(&self, n: i64) -> NaiveDate {
        self.start + Duration::days((n - 1) * 7)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    /// The ORT sample: weeks 1–14 topics from the start, 15–20 mocks to the exam of
    /// 17 May 2027, week 1 from 28 December 2026.
    fn ort() -> Vec<Segment> {
        vec![
            Segment {
                from: 1,
                to: 14,
                mode: Mode::Start,
            },
            Segment {
                from: 15,
                to: 20,
                mode: Mode::Exam,
            },
        ]
    }

    #[test]
    fn the_sample_as_it_is_stays_as_it_is() {
        let w = Weeks::new(
            d("2026-12-28"),
            &ort(),
            Some(d("2027-05-17")),
            d("2026-12-28"),
            Some(d("2027-05-17")),
        )
        .unwrap();
        assert_eq!((w.old_len, w.new_len, w.shift), (14, 14, 0));
        for n in 1..=26 {
            assert_eq!(w.week(n), n);
        }
        assert_eq!(w.date(d("2027-01-03")), d("2027-01-03"));
    }

    #[test]
    fn a_later_start_shrinks_the_first_part_and_keeps_the_mocks_before_the_exam() {
        // A week later, same exam: 13 weeks of topics, mocks still in weeks 14–19 of the
        // plan, which are the same calendar weeks as before.
        let w = Weeks::new(
            d("2026-12-28"),
            &ort(),
            Some(d("2027-05-17")),
            d("2027-01-06"),
            Some(d("2027-05-17")),
        )
        .unwrap();
        assert_eq!(w.start, d("2027-01-04"), "week 1 starts on its Monday");
        assert_eq!((w.new_len, w.shift), (13, -1));
        assert_eq!(
            (w.week(1), w.week(14), w.week(15), w.week(20)),
            (1, 13, 14, 19)
        );
        // The first mock (Sunday of week 15) stays on its Sunday.
        assert_eq!(w.date(d("2027-04-11")), d("2027-04-11"));
        // The diagnostic of week 1 moves to the first Sunday of the plan.
        assert_eq!(w.date(d("2027-01-03")), d("2027-01-10"));
    }

    #[test]
    fn a_later_exam_gives_the_topics_more_weeks() {
        let w = Weeks::new(
            d("2026-12-28"),
            &ort(),
            Some(d("2027-05-17")),
            d("2026-12-28"),
            Some(d("2027-06-14")),
        )
        .unwrap();
        assert_eq!((w.new_len, w.shift, w.exam_week), (18, 4, Some(25)));
        assert_eq!((w.week(14), w.week(15), w.week(20)), (18, 19, 24));
        assert_eq!(
            w.date(d("2027-05-09")),
            d("2027-06-06"),
            "the last mock: a Sunday before the exam"
        );
    }

    #[test]
    fn too_little_time_is_told() {
        let r = Weeks::new(
            d("2026-12-28"),
            &ort(),
            Some(d("2027-05-17")),
            d("2027-04-05"),
            Some(d("2027-05-17")),
        );
        assert_eq!(r.unwrap_err(), TooShort { missing: 1 });
    }

    #[test]
    fn without_an_exam_everything_moves_with_the_start() {
        let w = Weeks::new(
            d("2026-12-28"),
            &ort(),
            Some(d("2027-05-17")),
            d("2027-02-01"),
            None,
        )
        .unwrap();
        assert_eq!((w.new_len, w.shift), (14, 0));
        assert_eq!(w.date(d("2027-01-03")), d("2027-02-07"));
        assert_eq!(w.date(d("2027-05-09")), d("2027-06-13"));
    }
}
