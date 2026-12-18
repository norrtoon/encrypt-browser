//! Конвертация форматов времени браузеров в [`SystemTime`].
//!
//! Значение `0` и отрицательные значения браузеры используют как «неизвестно»,
//! поэтому они дают `None`. Значения вне диапазона `SystemTime` тоже дают `None`.

use std::time::{Duration, SystemTime};

/// Микросекунды между 1601-01-01 (эпоха Windows/Chrome) и 1970-01-01.
const CHROME_EPOCH_OFFSET_MICROS: i64 = 11_644_473_600_000_000;

/// Время Chrome/Edge/Brave: микросекунды с 1601-01-01 UTC.
pub fn from_chrome_time(micros_since_1601: i64) -> Option<SystemTime> {
    if micros_since_1601 <= 0 {
        return None;
    }
    // Не может переполниться: значение положительное, вычитаем положительное.
    offset_from_unix_epoch(micros_since_1601 - CHROME_EPOCH_OFFSET_MICROS)
}

/// Время Firefox (PRTime): микросекунды с 1970-01-01 UTC.
pub fn from_unix_micros(micros: i64) -> Option<SystemTime> {
    if micros <= 0 {
        return None;
    }
    offset_from_unix_epoch(micros)
}

fn offset_from_unix_epoch(micros: i64) -> Option<SystemTime> {
    let magnitude = Duration::from_micros(micros.unsigned_abs());
    if micros >= 0 {
        SystemTime::UNIX_EPOCH.checked_add(magnitude)
    } else {
        SystemTime::UNIX_EPOCH.checked_sub(magnitude)
    }
}
