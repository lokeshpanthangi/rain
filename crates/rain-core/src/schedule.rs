//! When a routine runs: every so many minutes, at set times of day, only on
//! some days, or every so often between two times ("every 2 hours from 10:00
//! to 20:00, not on Sunday"). All in the person's own time.

/// A routine's schedule. Minutes of the day are local, 0 to 1439.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Rule {
    pub every: u32,
    /// Set times of day. When any are given, `every` and the window are unused.
    pub times: Vec<u32>,
    /// Days it may run, Monday first. All when empty.
    pub days: Vec<u8>,
    /// Runs only between these times, when both are set.
    pub from: Option<u32>,
    pub until: Option<u32>,
}

const DAY_NAMES: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const DAY_WORDS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// "17:30" as 1050, or None.
pub(crate) fn minute_of(text: &str) -> Option<u32> {
    let (h, m) = text.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn hhmm(minute: u32) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// "mon", "Monday" or "MON" as 0.
pub(crate) fn day_of(text: &str) -> Option<u8> {
    let t = text.trim().to_lowercase();
    DAY_NAMES
        .iter()
        .position(|d| t.starts_with(d))
        .map(|i| i as u8)
}

impl Rule {
    /// From what is stored: times "09:00,17:30", days "mon,tue".
    pub fn stored(
        every: u32,
        times: Option<&str>,
        days: Option<&str>,
        from: Option<u32>,
        until: Option<u32>,
    ) -> Self {
        let mut times: Vec<u32> = times
            .unwrap_or("")
            .split(',')
            .filter_map(minute_of)
            .collect();
        times.sort_unstable();
        times.dedup();
        let mut days: Vec<u8> = days.unwrap_or("").split(',').filter_map(day_of).collect();
        days.sort_unstable();
        days.dedup();
        if days.len() == 7 {
            days.clear();
        }
        Self {
            every,
            times,
            days,
            from,
            until,
        }
    }

    pub fn times_text(&self) -> Option<String> {
        (!self.times.is_empty()).then(|| {
            self.times
                .iter()
                .map(|m| hhmm(*m))
                .collect::<Vec<_>>()
                .join(",")
        })
    }

    pub fn days_text(&self) -> Option<String> {
        (!self.days.is_empty()).then(|| {
            self.days
                .iter()
                .map(|d| DAY_NAMES[*d as usize])
                .collect::<Vec<_>>()
                .join(",")
        })
    }

    fn window(&self) -> Option<(u32, u32)> {
        match (self.from, self.until) {
            (Some(a), Some(b)) if a <= b => Some((a, b)),
            _ => None,
        }
    }

    /// True when the rule needs the clock, not just "every so often".
    pub fn timed(&self) -> bool {
        !self.times.is_empty() || !self.days.is_empty() || self.window().is_some()
    }

    fn day_ok(&self, weekday: u8) -> bool {
        self.days.is_empty() || self.days.contains(&weekday)
    }

    /// The first run strictly after `after` (unix seconds), with the person's
    /// clock `offset_minutes` from UTC.
    pub fn next_after(&self, after: i64, offset_minutes: i32) -> i64 {
        let off = i64::from(offset_minutes) * 60;
        let every = i64::from(self.every.max(15)) * 60;
        if !self.timed() {
            return after + every;
        }
        let local = after + off;
        let today = local.div_euclid(86_400);
        for d in today..today + 9 {
            let weekday = (d + 3).rem_euclid(7) as u8; // 1970-01-01 was a Thursday
            if !self.day_ok(weekday) {
                continue;
            }
            let start = d * 86_400 - off;
            let minutes: Vec<u32> = if !self.times.is_empty() {
                self.times.clone()
            } else if let Some((a, b)) = self.window() {
                let step = self.every.max(15);
                (0..)
                    .map(|i| a + i * step)
                    .take_while(|m| *m <= b)
                    .collect()
            } else {
                // Only days are set: every so often, through the allowed day.
                let mut t = after + every;
                if t < start {
                    t = start;
                }
                if t < start + 86_400 {
                    return t;
                }
                continue;
            };
            if let Some(m) = minutes
                .into_iter()
                .map(|m| start + i64::from(m) * 60)
                .find(|t| *t > after)
            {
                return m;
            }
        }
        after + every
    }

    /// "Every 2 hours, 10:00 to 20:00, Mon to Sat" for the person and the model.
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if !self.times.is_empty() {
            let times: Vec<String> = self.times.iter().map(|m| hhmm(*m)).collect();
            parts.push(format!("At {}", times.join(", ")));
        } else {
            parts.push(format!("Every {}", crate::assist::every(self.every)));
            if let Some((a, b)) = self.window() {
                parts.push(format!("{} to {}", hhmm(a), hhmm(b)));
            }
        }
        if !self.days.is_empty() {
            parts.push(days_line(&self.days));
        } else if !self.times.is_empty() {
            parts.push("every day".into());
        }
        parts.join(", ")
    }
}

/// "Mon to Sat", "Sat and Sun", "Mon, Wed, Fri".
fn days_line(days: &[u8]) -> String {
    let run = days.windows(2).all(|w| w[1] == w[0] + 1);
    match days {
        [one] => DAY_WORDS[*one as usize].to_owned(),
        [a, b] => format!("{} and {}", DAY_WORDS[*a as usize], DAY_WORDS[*b as usize]),
        _ if run => format!(
            "{} to {}",
            DAY_WORDS[days[0] as usize],
            DAY_WORDS[days[days.len() - 1] as usize]
        ),
        _ => days
            .iter()
            .map(|d| DAY_WORDS[*d as usize])
            .collect::<Vec<_>>()
            .join(", "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-12-15 is a Tuesday. 12:00 UTC is 17:30 in India.
    const TUE_NOON_UTC: i64 = 1_797_336_000;
    const IST: i32 = 330;

    fn local(at: i64) -> (i64, u32) {
        let l = at + i64::from(IST) * 60;
        (
            (l.div_euclid(86_400) + 3).rem_euclid(7),
            (l.rem_euclid(86_400) / 60) as u32,
        )
    }

    #[test]
    fn the_test_day_is_a_tuesday() {
        assert_eq!(local(TUE_NOON_UTC), (1, 17 * 60 + 30));
    }

    #[test]
    fn every_two_hours_in_office_hours_not_sunday() {
        let rule = Rule::stored(
            120,
            None,
            Some("mon,tue,wed,thu,fri,sat"),
            Some(600),
            Some(1200),
        );
        let next = rule.next_after(TUE_NOON_UTC, IST);
        assert_eq!(local(next), (1, 18 * 60));
        let after_last = rule.next_after(next + 2 * 3600, IST); // 20:00, the last
        assert_eq!(local(after_last), (2, 10 * 60));
        // Saturday 20:00 goes to Monday 10:00.
        let sat_eight = TUE_NOON_UTC + 4 * 86_400 + 150 * 60;
        assert_eq!(local(sat_eight), (5, 20 * 60));
        assert_eq!(local(rule.next_after(sat_eight, IST)), (0, 10 * 60));
        assert_eq!(rule.describe(), "Every 2 hours, 10:00 to 20:00, Mon to Sat");
    }

    #[test]
    fn at_a_time_each_day() {
        let rule = Rule::stored(1440, Some("17:30"), None, None, None);
        let next = rule.next_after(TUE_NOON_UTC, IST);
        assert_eq!(local(next), (2, 17 * 60 + 30));
        assert_eq!(rule.describe(), "At 17:30, every day");
    }

    #[test]
    fn plain_interval_is_unchanged() {
        let rule = Rule::stored(60, None, None, None, None);
        assert_eq!(rule.next_after(1000, IST), 1000 + 3600);
        assert_eq!(rule.describe(), "Every hour");
    }
}
