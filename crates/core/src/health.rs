//! Points out weak, reused, old and expiring things.

use serde::Serialize;

use crate::item::{Item, ItemId, ItemKind};

const OLD_AFTER_DAYS: u64 = 180;
const COMMON: [&str; 8] = [
    "password", "123456", "qwerty", "welkom", "welcome", "iloveyou", "111111", "abc123",
];

#[derive(Debug, Serialize)]
pub struct Problem {
    #[serde(skip)]
    pub id: ItemId,
    pub name: String,
    pub message: &'static str,
}

fn is_weak(password: &str) -> bool {
    let lower = password.to_lowercase();
    password.chars().count() < 10
        || COMMON.iter().any(|c| lower.starts_with(c))
        || password.chars().all(|c| c.is_ascii_digit())
}

/// Year and month of a Unix time (days to civil date, after Howard Hinnant).
fn year_month(unix: u64) -> (i64, i64) {
    let z = (unix / 86_400) as i64 + 719_468;
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + z.div_euclid(146_097) * 400 + i64::from(month <= 2);
    (year, month)
}

/// Months until a "MM/YY" or "MM/YYYY" card stops working; negative when past.
fn months_left(expiry: &str, now: u64) -> Option<i64> {
    let (month, year) = expiry.split_once('/')?;
    let month: i64 = month.trim().parse().ok()?;
    let mut year: i64 = year.trim().parse().ok()?;
    if year < 100 {
        year += 2000;
    }
    let (this_year, this_month) = year_month(now);
    (1..=12)
        .contains(&month)
        .then_some((year - this_year) * 12 + month - this_month)
}

pub fn check(items: &[(ItemId, Item)], now: u64) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (id, item) in items {
        let mut add = |message| {
            problems.push(Problem {
                id: *id,
                name: item.name.clone(),
                message,
            })
        };
        match item.kind {
            ItemKind::Password => {
                if is_weak(&item.secret) {
                    add("This password is easy to guess. Change it on the website.");
                }
                let reused = items.iter().any(|(other, o)| {
                    other != id && o.kind == ItemKind::Password && o.secret == item.secret
                });
                if reused {
                    add("You use this password in more than one place.");
                }
            }
            ItemKind::Card => match months_left(&item.card_expiry, now) {
                Some(m) if m < 0 => add("This card has expired."),
                Some(0..=1) => add("This card expires soon."),
                _ => {}
            },
            ItemKind::SecretKey => {
                if now.saturating_sub(item.updated_at) > OLD_AFTER_DAYS * 86_400 {
                    add("This key has not been replaced for over six months.");
                }
            }
            ItemKind::Note => {}
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 15 June 2027.
    const NOW: u64 = 1_813_017_600;

    #[test]
    fn knows_the_date() {
        assert_eq!(year_month(0), (1970, 1));
        assert_eq!(year_month(NOW), (2027, 6));
        assert_eq!(months_left("05/27", NOW), Some(-1));
        assert_eq!(months_left("07/2027", NOW), Some(1));
        assert_eq!(months_left("13/27", NOW), None);
    }

    #[test]
    fn finds_weak_and_reused_passwords() {
        let password = |n: u8, value: &str| ([n; 16], Item::new(ItemKind::Password, "x", value));
        let items = [
            password(1, "welkom01"),
            password(2, "long enough and unusual"),
            password(3, "long enough and unusual"),
        ];
        assert_eq!(check(&items, NOW).len(), 3);
    }
}
