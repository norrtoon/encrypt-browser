//! Генератор паролей и парольных фраз.

use std::fmt;

use zeroize::Zeroizing;

use crate::Secret;

const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
/// Знаки, которые принимает большинство сайтов: без кавычек, скобок и пробела.
const SYMBOLS: &str = "!#$%&*+-.:=?@^_~";
/// Легко спутать при чтении с экрана.
const SIMILAR: &str = "0Oo1lI";

/// Большой список слов EFF, 7776 слов: Electronic Frontier Foundation, CC BY 4.0,
/// <https://www.eff.org/dice>. Номера для игральных костей убраны.
const WORDS: &str = include_str!("eff_large_wordlist.txt");

/// Из чего составить пароль.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PasswordRules {
    /// От 8 до 128.
    pub length: usize,
    pub lower: bool,
    pub upper: bool,
    pub digits: bool,
    pub symbols: bool,
    /// Без похожих знаков: `0 O o 1 l I`.
    pub avoid_similar: bool,
}

impl Default for PasswordRules {
    fn default() -> Self {
        Self {
            length: 20,
            lower: true,
            upper: true,
            digits: true,
            symbols: true,
            avoid_similar: false,
        }
    }
}

/// Почему не получилось.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerateError {
    /// Длина вне пределов или не выбран ни один набор.
    Rules,
    /// Система не дала случайных чисел.
    NoRandomness,
}

impl fmt::Display for GenerateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Rules => "these password rules cannot be met",
            Self::NoRandomness => "the system has no random numbers",
        })
    }
}

impl std::error::Error for GenerateError {}

/// Случайный пароль. В нём есть хотя бы один знак каждого выбранного набора.
///
/// # Errors
/// Правила невыполнимы, или нет источника случайности.
pub fn password(rules: &PasswordRules) -> Result<Secret, GenerateError> {
    let sets: Vec<Vec<char>> = [
        (rules.lower, LOWER),
        (rules.upper, UPPER),
        (rules.digits, DIGITS),
        (rules.symbols, SYMBOLS),
    ]
    .into_iter()
    .filter(|(chosen, _)| *chosen)
    .map(|(_, set)| {
        let wanted = |c: &char| !rules.avoid_similar || !SIMILAR.contains(*c);
        set.chars().filter(wanted).collect()
    })
    .collect();
    if sets.is_empty() || !(8..=128).contains(&rules.length) {
        return Err(GenerateError::Rules);
    }
    let alphabet = sets.concat();
    // Неподходящий пароль отбрасываем целиком: так все подходящие равновероятны. При
    // длине 8 подходит почти каждый второй, поэтому цикл короткий.
    loop {
        let mut text = String::with_capacity(rules.length);
        for _ in 0..rules.length {
            text.push(alphabet[below(alphabet.len())?]);
        }
        let password = Secret::new(text);
        if (sets.iter()).all(|set| password.expose().contains(set.as_slice())) {
            return Ok(password);
        }
    }
}

/// Фраза из случайных слов через дефис. Каждое слово — около 12,9 бита; шести слов
/// хватает и для главного пароля.
///
/// # Errors
/// Слов меньше 4 или больше 12, или нет источника случайности.
pub fn passphrase(words: usize) -> Result<Secret, GenerateError> {
    if !(4..=12).contains(&words) {
        return Err(GenerateError::Rules);
    }
    let list: Vec<&str> = WORDS.lines().collect();
    // Место сразу на всю фразу: при росте строки в памяти осталась бы копия.
    let mut text = String::with_capacity(words * 16);
    for number in 0..words {
        if number > 0 {
            text.push('-');
        }
        text.push_str(list[below(list.len())?]);
    }
    Ok(Secret::new(text))
}

/// Случайное число меньше `limit` от системного источника, без перекоса: числа из
/// неполного последнего круга отбрасываются.
fn below(limit: usize) -> Result<usize, GenerateError> {
    let limit = u32::try_from(limit).map_err(|_| GenerateError::Rules)?;
    let fair = u32::MAX - u32::MAX % limit;
    loop {
        let mut bytes = Zeroizing::new([0; 4]);
        getrandom::fill(bytes.as_mut_slice()).map_err(|_| GenerateError::NoRandomness)?;
        let number = u32::from_ne_bytes(*bytes);
        if number < fair {
            return Ok((number % limit) as usize);
        }
    }
}
