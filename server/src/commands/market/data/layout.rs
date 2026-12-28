//! Topics laid over the weeks of the part «from the start» by their hours (docs/079,
//! part 4): in order within their track, a track getting the minutes its slots give it a
//! week — the rule «День» already takes the next topic by. What does not fit goes to the
//! reserve, the values of the reserve field in their order, the last topics first.

/// Minutes are rounded to this.
const STEP: f64 = 5.0;

/// The minutes of a slot times `factor`, to five minutes, never less than five.
pub fn scale(minutes: i64, factor: f64) -> i64 {
    let m = ((minutes as f64 * factor) / STEP).round() * STEP;
    (m as i64).max(STEP as i64)
}

/// A topic of one track to lay out.
#[derive(Debug, Clone)]
pub struct Topic {
    /// Its place in the package's table.
    pub at: usize,
    pub order: i64,
    pub minutes: i64,
    /// Its rank among the values the reserve takes first: 0 is taken first; `None` never.
    pub drop_rank: Option<usize>,
}

/// Where a topic ends up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Weeks(i64, i64),
    Reserve,
}

/// One track's topics over `weeks` weeks of `per_week` minutes. Returns the place of each
/// topic (by `at`) and the weeks past the part the track still needs.
pub fn lay(topics: &[Topic], per_week: i64, weeks: i64) -> (Vec<(usize, Place)>, i64) {
    let mut kept: Vec<&Topic> = topics.iter().collect();
    kept.sort_by_key(|t| (t.order, t.at));
    let mut out = Vec::new();
    loop {
        let (places, last) = weeks_of(&kept, per_week);
        if last <= weeks {
            out.extend(places);
            return (out, 0);
        }
        match dropped(&kept) {
            Some(i) => {
                out.push((kept[i].at, Place::Reserve));
                kept.remove(i);
            }
            None => {
                out.extend(places);
                return (out, last - weeks);
            }
        }
    }
}

/// The topic the reserve takes next: of the lowest rank, the last in order.
fn dropped(kept: &[&Topic]) -> Option<usize> {
    let rank = kept.iter().filter_map(|t| t.drop_rank).min()?;
    kept.iter().rposition(|t| t.drop_rank == Some(rank))
}

fn weeks_of(kept: &[&Topic], per_week: i64) -> (Vec<(usize, Place)>, i64) {
    let mut done = 0;
    let mut last = 0;
    let places = kept
        .iter()
        .map(|t| {
            let first = done / per_week + 1;
            done += t.minutes.max(0);
            let end = ((done + per_week - 1) / per_week).max(first);
            last = last.max(end);
            (t.at, Place::Weeks(first, end))
        })
        .collect();
    (places, last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn topic(at: usize, hours: f64, drop_rank: Option<usize>) -> Topic {
        Topic {
            at,
            order: at as i64,
            minutes: (hours * 60.0) as i64,
            drop_rank,
        }
    }

    #[test]
    fn minutes_scale_to_five() {
        assert_eq!(scale(120, 0.75), 90);
        assert_eq!(scale(15, 0.75), 10);
        assert_eq!(scale(15, 0.1), 5);
        assert_eq!(scale(90, 1.5), 135);
    }

    #[test]
    fn topics_follow_each_other_by_their_hours() {
        // Six hours a week: 2 h, 3 h, 2 h, 4 h.
        let t = [
            topic(0, 2.0, None),
            topic(1, 3.0, None),
            topic(2, 2.0, None),
            topic(3, 4.0, None),
        ];
        let (places, over) = lay(&t, 360, 4);
        assert_eq!(over, 0);
        assert_eq!(
            places,
            vec![
                (0, Place::Weeks(1, 1)),
                (1, Place::Weeks(1, 1)),
                (2, Place::Weeks(1, 2)),
                (3, Place::Weeks(2, 2))
            ]
        );
    }

    #[test]
    fn what_does_not_fit_goes_to_the_reserve_lowest_first() {
        // 2 h a week for 2 weeks; 8 h of topics: rank 0 (p3) first, then rank 1 (p2).
        let t = [
            topic(0, 2.0, None),
            topic(1, 2.0, Some(1)),
            topic(2, 2.0, Some(0)),
            topic(3, 2.0, Some(1)),
        ];
        let (places, over) = lay(&t, 120, 2);
        assert_eq!(over, 0);
        assert!(places.contains(&(2, Place::Reserve)));
        assert!(
            places.contains(&(3, Place::Reserve)),
            "then the last of rank 1"
        );
        assert!(places.contains(&(1, Place::Weeks(2, 2))));
    }

    #[test]
    fn what_must_stay_makes_the_plan_longer() {
        let t = [
            topic(0, 3.0, None),
            topic(1, 3.0, None),
            topic(2, 3.0, None),
        ];
        let (places, over) = lay(&t, 180, 2);
        assert_eq!(over, 1);
        assert_eq!(places.last(), Some(&(2, Place::Weeks(3, 3))));
    }
}
