//! Хранилище в памяти, подтверждение, генератор, утечки. Все данные выдуманы.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use encrypt_passwords::generate::{GenerateError, PasswordRules, passphrase, password};
use encrypt_passwords::{
    Confirm, ConfirmError, Entry, Match, MemoryStore, Saved, Secret, Site, StoreError, Vault,
    VaultError,
};

/// Отвечает заданным образом и помнит, о чём спросили.
#[derive(Clone)]
struct Answer(Result<(), ConfirmError>, Rc<RefCell<Vec<String>>>);

impl Confirm for Answer {
    fn confirm(&self, reason: &str) -> Result<(), ConfirmError> {
        self.1.borrow_mut().push(reason.to_owned());
        self.0
    }
}

fn vault(answer: Result<(), ConfirmError>) -> (Vault<MemoryStore, Answer>, Answer) {
    let answer = Answer(answer, Rc::default());
    (Vault::new(MemoryStore::default(), answer.clone()), answer)
}

fn site(address: &str) -> Site {
    Site::parse(address).unwrap()
}

fn entry(address: &str, username: &str) -> Entry {
    Entry::new(site(address), username)
}

fn secret(text: &str) -> Secret {
    Secret::new(text.to_owned())
}

#[test]
fn save_change_delete() {
    let (vault, answer) = vault(Ok(()));
    let one = entry("https://example.com", "ann");
    let two = entry("https://example.com", "bob");
    assert_eq!(vault.save(&one, &secret("p1")), Ok(Saved::Added));
    assert_eq!(vault.save(&one, &secret("p1")), Ok(Saved::Unchanged));
    assert_eq!(vault.save(&one, &secret("p2")), Ok(Saved::Updated));
    assert_eq!(
        vault.save(&one, &secret("")),
        Err(VaultError::EmptyPassword)
    );
    assert_eq!(vault.save(&two, &secret("p3")), Ok(Saved::Added));
    assert!(answer.1.borrow().is_empty(), "saving asks nothing");

    assert_eq!(vault.change(&one, &two, None, "x"), Err(VaultError::Exists));
    let moved = entry("https://other.org", "ann");
    vault.change(&one, &moved, None, "move").unwrap();
    assert_eq!(*answer.1.borrow(), ["move"], "the old password was needed");
    vault
        .change(&moved, &one, Some(&secret("p4")), "x")
        .unwrap();
    assert_eq!(
        answer.1.borrow().len(),
        1,
        "the old password was not needed"
    );
    assert_eq!(vault.reveal(&one, "show").unwrap().expose(), "p4");

    assert_eq!(vault.entries().unwrap(), [one.clone(), two.clone()]);
    vault.delete(&one).unwrap();
    let missing = Err(VaultError::Store(StoreError::NotFound));
    assert_eq!(vault.delete(&one), missing);
    assert_eq!(vault.change(&one, &moved, None, "x"), missing);
    assert_eq!(vault.entries().unwrap(), [two]);
}

#[test]
fn no_password_without_confirmation() {
    for error in [
        ConfirmError::Cancelled,
        ConfirmError::Failed,
        ConfirmError::Unavailable,
    ] {
        let (vault, _) = vault(Err(error));
        let one = entry("https://example.com", "ann");
        vault.save(&one, &secret("p1")).unwrap();
        let denied = VaultError::Confirm(error);
        assert_eq!(vault.reveal(&one, "x"), Err(denied));
        assert_eq!(vault.password_for(&one.site, &one, "x"), Err(denied));
        let moved = entry("https://evil.com", "ann");
        assert_eq!(vault.change(&one, &moved, None, "x"), Err(denied));
        assert_eq!(vault.entries().unwrap(), [one]);
    }
}

#[test]
fn passwords_go_only_to_their_site() {
    let (vault, answer) = vault(Ok(()));
    let exact = entry("https://www.example.com", "a");
    let port = entry("https://www.example.com:8443", "b");
    let domain = entry("https://accounts.example.com", "c");
    for one in [&domain, &port, &exact, &entry("https://example.org", "d")] {
        vault.save(one, &secret("p")).unwrap();
    }
    let page = site("https://www.example.com/login");
    let found: Vec<_> = (vault.find(&page).unwrap().into_iter())
        .map(|found| (found.entry, found.matched))
        .collect();
    let expected = [
        (exact.clone(), Match::Exact),
        (port, Match::SameHost),
        (domain.clone(), Match::SameDomain),
    ];
    assert!(found == expected);
    assert_eq!(
        vault.password_for(&page, &domain, "x").unwrap().expose(),
        "p"
    );

    let asked = answer.1.borrow().len();
    for address in ["https://www.example.com.evil.com", "http://www.example.com"] {
        let page = site(address);
        assert!(vault.find(&page).unwrap().is_empty());
        let error = vault.password_for(&page, &exact, "x");
        assert_eq!(error, Err(VaultError::WrongSite));
    }
    assert_eq!(
        answer.1.borrow().len(),
        asked,
        "the user is not asked in vain"
    );
}

#[test]
fn nothing_private_is_printed() {
    let (vault, _) = vault(Ok(()));
    let one = entry("https://private-site.com", "private-user");
    let password = secret("private-password");
    vault.save(&one, &password).unwrap();
    let page = site("https://private-site.com");
    let error = vault
        .password_for(&site("https://x.org"), &one, "x")
        .unwrap_err();
    let report = vault.import_csv(b"name,url,username,password\nprivate,https://private.com,private,private\nprivate,private\n");
    let printed = format!(
        "{one:?} {password:?} {page:?} {:?} {:?} {error} {error:?} {report:?} {:?} {:?}",
        vault.find(&page),
        vault.entries(),
        vault.reveal(&one, "x"),
        MemoryStore::default(),
    );
    assert!(!printed.contains("private"), "{printed}");
    // Паника с такими значениями тоже их не покажет: `assert_eq!` и `expect` печатают
    // `Debug`.
    let panic = std::panic::catch_unwind(|| {
        assert_eq!(secret("private-password"), secret("private-other"));
    });
    let message = panic.unwrap_err();
    let message = message.downcast_ref::<String>().unwrap();
    assert!(!message.contains("private-password"), "{message}");
}

#[test]
fn passwords_are_wiped() {
    use zeroize::{Zeroize, ZeroizeOnDrop};

    fn wiped_on_drop<T: ZeroizeOnDrop>(_: &T) {}
    let mut password = secret("private-password");
    wiped_on_drop(&password);
    password.zeroize();
    assert_eq!(password.expose(), "");
}

#[test]
fn generated_passwords_follow_the_rules() {
    let all = PasswordRules::default();
    for bits in 1..32_u8 {
        let on = |bit: u8| bits & (1 << bit) != 0;
        for length in [8, 20, 128] {
            let rules = PasswordRules {
                length,
                lower: on(0),
                upper: on(1),
                digits: on(2),
                symbols: on(3),
                avoid_similar: on(4),
            };
            let made = password(&rules);
            if !(on(0) || on(1) || on(2) || on(3)) {
                assert_eq!(made, Err(GenerateError::Rules));
                continue;
            }
            let made = made.unwrap();
            let text = made.expose();
            assert_eq!(text.len(), length);
            let has = |test: fn(&char) -> bool| text.chars().any(|c| test(&c));
            assert_eq!(has(char::is_ascii_lowercase), rules.lower);
            assert_eq!(has(char::is_ascii_uppercase), rules.upper);
            assert_eq!(has(char::is_ascii_digit), rules.digits);
            assert_eq!(has(char::is_ascii_punctuation), rules.symbols);
            assert!(!(rules.avoid_similar && text.contains(['0', 'O', 'o', '1', 'l', 'I'])));
        }
    }
    for length in [0, 7, 129, usize::MAX] {
        assert_eq!(
            password(&PasswordRules { length, ..all }),
            Err(GenerateError::Rules)
        );
    }
    assert_ne!(password(&all), password(&all));
}

/// Хи-квадрат по знакам. У честного генератора такое отклонение случается реже, чем раз
/// в миллиард запусков, а перекос от `число % 78` из байта он ловит всегда.
#[test]
fn generated_characters_are_even() {
    let rules = PasswordRules {
        length: 128,
        ..PasswordRules::default()
    };
    let mut counts: HashMap<char, f64> = HashMap::new();
    let rounds = 2_000;
    for _ in 0..rounds {
        for c in password(&rules).unwrap().expose().chars() {
            *counts.entry(c).or_default() += 1.0;
        }
    }
    assert_eq!(counts.len(), 78);
    let mean = f64::from(rounds * 128) / 78.0;
    let deviation: f64 = counts.values().map(|n| (n - mean).powi(2) / mean).sum();
    assert!(deviation < 180.0, "{deviation}");
}

#[test]
fn passphrases() {
    let phrase = passphrase(6).unwrap();
    // В списке есть слова с дефисом (`t-shirt`), поэтому частей бывает больше.
    assert!(phrase.expose().split('-').count() >= 6);
    assert!(
        phrase
            .expose()
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b == b'-')
    );
    assert_ne!(passphrase(6), Ok(phrase));
    for words in [0, 3, 13] {
        assert_eq!(passphrase(words), Err(GenerateError::Rules));
    }
}
