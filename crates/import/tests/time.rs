//! Конвертация дат браузеров.

mod common;

use std::time::{Duration, SystemTime};

use common::{CHROME_EPOCH_OFFSET_MICROS, JAN_2024, unix_secs};
use encrypt_import::time::{from_chrome_time, from_unix_micros};

#[test]
fn chrome_time_of_unix_epoch() {
    assert_eq!(
        from_chrome_time(CHROME_EPOCH_OFFSET_MICROS),
        Some(SystemTime::UNIX_EPOCH)
    );
}

#[test]
fn chrome_time_known_date() {
    // 2024-01-01T00:00:00Z
    assert_eq!(
        from_chrome_time(13_348_540_800_000_000),
        Some(unix_secs(JAN_2024))
    );
}

#[test]
fn chrome_time_keeps_microseconds() {
    let t = from_chrome_time(13_348_540_800_000_123);
    assert_eq!(t, Some(unix_secs(JAN_2024) + Duration::from_micros(123)));
}

#[test]
fn chrome_time_before_1970() {
    let t = from_chrome_time(CHROME_EPOCH_OFFSET_MICROS - 1_000_000);
    assert_eq!(t, Some(SystemTime::UNIX_EPOCH - Duration::from_secs(1)));
}

#[test]
fn chrome_time_zero_and_negative_mean_unknown() {
    assert_eq!(from_chrome_time(0), None);
    assert_eq!(from_chrome_time(-5), None);
}

#[test]
fn chrome_time_extremes_do_not_panic() {
    let _ = from_chrome_time(i64::MAX);
    let _ = from_chrome_time(i64::MIN);
}

#[test]
fn unix_micros_known_date() {
    assert_eq!(
        from_unix_micros(1_704_067_200_000_000),
        Some(unix_secs(JAN_2024))
    );
    assert_eq!(
        from_unix_micros(1_704_067_200_000_007),
        Some(unix_secs(JAN_2024) + Duration::from_micros(7))
    );
}

#[test]
fn unix_micros_zero_and_negative_mean_unknown() {
    assert_eq!(from_unix_micros(0), None);
    assert_eq!(from_unix_micros(-1), None);
}

#[test]
fn unix_micros_extremes_do_not_panic() {
    let _ = from_unix_micros(i64::MAX);
    let _ = from_unix_micros(i64::MIN);
}
