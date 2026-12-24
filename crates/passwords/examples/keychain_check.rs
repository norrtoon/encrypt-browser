//! Проверка с настоящей Связкой ключей и Touch ID. Запускает её только человек:
//!
//! ```sh
//! cargo run -p encrypt-passwords --example keychain_check -- --write-to-my-keychain
//! ```
//!
//! Создаёт, читает, меняет и удаляет одну выдуманную запись с отдельным именем сервиса.
//! Другие записи Связки не читает и не перечисляет.

use std::error::Error;
use std::process::ExitCode;
use std::thread;

use encrypt_passwords::{
    DeviceOwner, Entry, KeychainStore, Saved, Secret, Site, Vault, VaultError, generate,
};

type Failure = Box<dyn Error + Send + Sync>;

const SERVICE: &str = "app.encrypt.browser.keychain-check";

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() != Some("--write-to-my-keychain") {
        eprintln!("Проверка создаст и удалит одну запись «{SERVICE}» в твоей Связке ключей.");
        eprintln!("Чтобы согласиться, добавь: -- --write-to-my-keychain");
        return ExitCode::FAILURE;
    }
    // Окно macOS ждёт ответа, поэтому работа идёт не в главном потоке.
    let result = thread::spawn(|| {
        let vault = Vault::new(KeychainStore::with_service(SERVICE), DeviceOwner);
        let result = check(&vault);
        // Убираем за собой и после ошибки.
        for entry in vault.entries().unwrap_or_default() {
            println!("убираю запись: {:?}", vault.delete(&entry));
        }
        result
    })
    .join();
    match result {
        Ok(Ok(())) => {
            println!("Всё в порядке, запись удалена.");
            ExitCode::SUCCESS
        }
        Ok(Err(error)) => {
            eprintln!("Не получилось: {error}");
            ExitCode::FAILURE
        }
        Err(_) => ExitCode::FAILURE,
    }
}

fn check(vault: &Vault<KeychainStore, DeviceOwner>) -> Result<(), Failure> {
    let site = Site::parse("https://keychain-check.example").ok_or("site")?;
    let entry = Entry::new(site.clone(), "выдуманный логин");
    let first = generate::password(&generate::PasswordRules::default())?;
    let second = generate::passphrase(5)?;

    expect("до проверки записей нет", vault.entries()?.is_empty())?;
    expect(
        "запись создана",
        vault.save(&entry, &first)? == Saved::Added,
    )?;
    let found = vault.entries()? == std::slice::from_ref(&entry);
    expect("запись видна в списке", found)?;
    let same = vault.save(&entry, &first)? == Saved::Unchanged;
    expect("тот же пароль узнан", same)?;
    expect(
        "пароль заменён",
        vault.save(&entry, &second)? == Saved::Updated,
    )?;
    println!("Сейчас macOS спросит Touch ID или пароль: подтверди.");
    let read: Secret = vault.password_for(&site, &entry, "прочитать проверочную запись")?;
    expect("прочитан верный пароль", read == second)?;
    println!("Спросит ещё раз: нажми «Отменить».");
    let refused = vault.reveal(&entry, "проверить отказ (нажми «Отменить»)");
    let refused = matches!(refused, Err(VaultError::Confirm(_)));
    expect("без подтверждения пароля нет", refused)?;
    vault.delete(&entry)?;
    expect("запись удалена", vault.entries()?.is_empty())
}

fn expect(what: &str, good: bool) -> Result<(), Failure> {
    println!("{} {what}", if good { "✓" } else { "✗" });
    if good { Ok(()) } else { Err(what.into()) }
}
