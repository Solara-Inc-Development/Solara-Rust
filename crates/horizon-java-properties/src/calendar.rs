//! Proleptic Gregorian calendar arithmetic and JDK-compatible UTC date formatting.

const WEEKDAYS_FROM_EPOCH: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const SECONDS_PER_DAY: i64 = 86_400;
const DAYS_PER_400_YEARS: i64 = 146_097;
const UNIX_EPOCH_OFFSET_DAYS: i64 = 719_468;

/// Converts days since `1970-01-01` into `(year, month, day)` in the proleptic Gregorian calendar.
pub fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let shifted = days_since_epoch + UNIX_EPOCH_OFFSET_DAYS;
    let era = shifted.div_euclid(DAYS_PER_400_YEARS);
    let day_of_era = shifted - era * DAYS_PER_400_YEARS;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * march_month + 2) / 5 + 1) as u32;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Converts a proleptic Gregorian `(year, month, day)` into days since `1970-01-01`.
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let adj_year = if month <= 2 { year - 1 } else { year };
    let era = adj_year.div_euclid(400);
    let year_of_era = adj_year - era * 400;
    let m = i64::from(month);
    let march_month = if m > 2 { m - 3 } else { m + 9 };
    let day_of_year = (153 * march_month + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * DAYS_PER_400_YEARS + day_of_era - UNIX_EPOCH_OFFSET_DAYS
}

/// Current Unix timestamp in milliseconds (returns `0` if the system clock precedes the epoch).
pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

/// Formats Unix epoch milliseconds in the JDK UTC format: `"EEE MMM dd HH:mm:ss UTC yyyy"`.
pub fn date_string(millis: i64) -> String {
    let total_seconds = millis.div_euclid(1_000);
    let days = total_seconds.div_euclid(SECONDS_PER_DAY);
    let secs_of_day = total_seconds.rem_euclid(SECONDS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    let weekday = WEEKDAYS_FROM_EPOCH[days.rem_euclid(7) as usize];
    let month_name = MONTHS[(month.saturating_sub(1) as usize).min(11)];
    format!(
        "{weekday} {month_name} {day:02} {:02}:{:02}:{:02} UTC {year}",
        secs_of_day / 3_600,
        (secs_of_day / 60) % 60,
        secs_of_day % 60,
    )
}
