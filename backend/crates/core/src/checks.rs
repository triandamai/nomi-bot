//! Checks of what people fill in. Each gives the value back as it should be stored.
//!
//! The apps check the same before sending: `sdk/crates/engine/src/checks.rs`.

use uuid::Uuid;

use crate::AppError;

/// The first and last moment of the years 1 to 9999, in milliseconds since 1970.
const FIRST_MS: i64 = -62_135_596_800_000;
const LAST_MS: i64 = 253_402_300_799_999;

fn required(field: &'static str) -> AppError {
    AppError::invalid("required", field)
}

fn invalid(field: &'static str) -> AppError {
    AppError::invalid("invalid", field)
}

/// Text that has to be there, without the spaces around it.
pub fn text(field: &'static str, value: &str, longest: usize) -> Result<String, AppError> {
    match value.trim() {
        "" => Err(required(field)),
        value => long_text(field, value, longest),
    }
}

/// Text that may be empty, as it was written.
pub fn long_text(field: &'static str, value: &str, longest: usize) -> Result<String, AppError> {
    if value.chars().count() > longest {
        return Err(AppError::invalid("too_long", field));
    }
    Ok(value.into())
}

/// A day, such as `2026-12-31`.
pub fn date(field: &'static str, value: &str) -> Result<String, AppError> {
    match value {
        "" => Err(required(field)),
        value if is_date(value) => Ok(value.into()),
        _ => Err(invalid(field)),
    }
}

fn is_date(value: &str) -> bool {
    let shaped = value.len() == 10
        && value.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    if !shaped {
        return false;
    }
    let number = |from: usize, to: usize| value[from..to].parse().unwrap_or(0);
    let (year, month, day): (u32, u32, u32) = (number(0, 4), number(5, 7), number(8, 10));
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    year > 0 && (1..=days).contains(&day)
}

/// A moment, in milliseconds since 1970.
pub fn time(field: &'static str, value: i64) -> Result<i64, AppError> {
    if (FIRST_MS..=LAST_MS).contains(&value) {
        return Ok(value);
    }
    Err(invalid(field))
}

/// One of the options of an enum. Its first, `UNSPECIFIED`, means nothing was chosen.
pub fn choice<Options: TryFrom<i32>>(field: &'static str, value: i32) -> Result<i32, AppError> {
    match value {
        0 => Err(required(field)),
        value if Options::try_from(value).is_ok() => Ok(value),
        _ => Err(invalid(field)),
    }
}

/// The id of something else. Whether that exists is another question.
pub fn id(field: &'static str, value: &str) -> Result<Uuid, AppError> {
    match value {
        "" => Err(required(field)),
        value => value.parse().map_err(|_| invalid(field)),
    }
}

/// The names of values to make empty. Only optional ones can be.
pub fn cleared(names: &[String], optional: &[&str]) -> Result<(), AppError> {
    if names.iter().all(|name| optional.contains(&name.as_str())) {
        return Ok(());
    }
    Err(invalid("clear"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use foundation_proto::workspaces::Role;

    fn key<T: std::fmt::Debug>(result: Result<T, AppError>) -> &'static str {
        result.unwrap_err().key()
    }

    #[test]
    fn text_is_trimmed_and_has_a_length() {
        assert_eq!(text("title", " Milk\n", 4).unwrap(), "Milk");
        assert_eq!(key(text("title", " \n", 4)), "required");
        assert_eq!(key(text("title", "Milks", 4)), "too_long");
        assert_eq!(text("title", "éééé", 4).unwrap(), "éééé", "letters count, not bytes");
        assert_eq!(long_text("note", "", 4).unwrap(), "", "it may be empty");
        assert_eq!(long_text("note", " a ", 4).unwrap(), " a ", "and stays as written");
        assert_eq!(key(long_text("note", "Milks", 4)), "too_long");
    }

    #[test]
    fn a_date_exists() {
        for date_ in ["2026-12-31", "2024-02-29", "2000-02-29", "0001-01-01", "9999-12-31"] {
            assert_eq!(date("due", date_).unwrap(), date_);
        }
        for wrong in [
            "2026-02-29",
            "1900-02-29",
            "2026-04-31",
            "2026-13-01",
            "2026-00-10",
            "2026-01-00",
            "0000-01-01",
            "2026-1-1",
            "31-12-2026",
            "2026-12-31T00",
            "2026/12/31",
            "+026-01-01",
            "２026-01-01",
            "today",
        ] {
            assert_eq!(key(date("due", wrong)), "invalid", "{wrong}");
        }
        assert_eq!(key(date("due", "")), "required");
    }

    #[test]
    fn a_time_fits_in_a_calendar() {
        assert_eq!(time("at_ms", -1).unwrap(), -1);
        assert_eq!(time("at_ms", LAST_MS).unwrap(), LAST_MS);
        assert_eq!(key(time("at_ms", LAST_MS + 1)), "invalid");
        assert_eq!(key(time("at_ms", i64::MIN)), "invalid");
    }

    #[test]
    fn a_choice_is_one_of_the_options() {
        assert_eq!(choice::<Role>("role", Role::Admin as i32).unwrap(), Role::Admin as i32);
        assert_eq!(key(choice::<Role>("role", 0)), "required");
        assert_eq!(key(choice::<Role>("role", 99)), "invalid");
    }

    #[test]
    fn an_id_is_one() {
        assert!(id("customer_id", "0198c1f0-0000-7000-8000-000000000000").is_ok());
        assert_eq!(key(id("customer_id", "")), "required");
        assert_eq!(key(id("customer_id", "x")), "invalid");
    }

    #[test]
    fn only_optional_values_can_be_cleared() {
        assert!(cleared(&["note".into()], &["note", "due"]).is_ok());
        assert_eq!(key(cleared(&["title".into()], &["note"])), "invalid");
    }
}
