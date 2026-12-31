//! Calendar dates without a dependency: "2027-01-12" in, weekday and labels out.

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// A day, counted from 1970-01-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date(i64);

impl Date {
    pub fn parse(s: &str) -> Option<Date> {
        let mut parts = s.split('-').map(|p| p.parse::<i64>().ok());
        let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
        if parts.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
            return None;
        }
        let y = if m <= 2 { y - 1 } else { y };
        let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Some(Date(era * 146_097 + doe - 719_468))
    }

    fn ymd(self) -> (i64, usize, i64) {
        let z = self.0 + 719_468;
        let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        (yoe + era * 400 + i64::from(m <= 2), m as usize, d)
    }

    /// 0 is Monday.
    pub fn weekday(self) -> usize {
        (self.0 + 3).rem_euclid(7) as usize
    }
    pub fn plus(self, days: i64) -> Date {
        Date(self.0 + days)
    }
    pub fn monday(self) -> Date {
        self.plus(-(self.weekday() as i64))
    }
    pub fn day_of_month(self) -> i64 {
        self.ymd().2
    }
    pub fn iso(self) -> String {
        let (y, m, d) = self.ymd();
        format!("{y:04}-{m:02}-{d:02}")
    }
    /// "Tue"
    pub fn day_short(self) -> &'static str {
        &DAYS[self.weekday()][..3]
    }
    /// "Tue 12 Jan"
    pub fn short(self) -> String {
        let (_, m, d) = self.ymd();
        format!("{} {d} {}", self.day_short(), &MONTHS[m - 1][..3])
    }
    /// "Tuesday 12 January"
    pub fn long(self) -> String {
        let (_, m, d) = self.ymd();
        format!("{} {d} {}", DAYS[self.weekday()], MONTHS[m - 1])
    }
}

#[cfg(test)]
mod tests {
    use super::Date;

    #[test]
    fn knows_its_days() {
        let d = Date::parse("2027-01-12").unwrap();
        assert_eq!(d.long(), "Tuesday 12 January");
        assert_eq!(d.short(), "Tue 12 Jan");
        assert_eq!(d.monday().iso(), "2027-01-11");
        assert_eq!(d.plus(3).short(), "Fri 15 Jan");
        assert_eq!(Date::parse("1970-01-01").unwrap().weekday(), 3); // a Thursday
        assert_eq!(Date::parse("2024-02-29").unwrap().plus(1).iso(), "2024-03-01");
        assert_eq!(Date::parse("2026-12-31").unwrap().plus(1).iso(), "2027-01-01");
    }

    #[test]
    fn rejects_what_is_not_a_date() {
        for bad in ["", "2027-13-01", "2027-01", "2027-01-12-01", "tomorrow"] {
            assert_eq!(Date::parse(bad), None, "{bad}");
        }
    }
}
