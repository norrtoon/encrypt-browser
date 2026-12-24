//! Импорт CSV. Все сайты, логины и пароли выдуманы.
#![allow(clippy::unwrap_used)]

use encrypt_passwords::{
    Confirm, ConfirmError, Confirmed, CsvSource, Entry, ImportError, ImportReport, MAX_FILE,
    MemoryStore, Secret, Site, SkipReason, Skipped, Store, StoreError, Vault,
};

struct Yes;

impl Confirm for Yes {
    fn confirm(&self, _: &str) -> Result<(), ConfirmError> {
        Ok(())
    }
}

type TestVault = Vault<MemoryStore, Yes>;

fn vault() -> TestVault {
    Vault::new(MemoryStore::default(), Yes)
}

fn import(text: &str) -> (TestVault, ImportReport) {
    let vault = vault();
    let report = vault.import_csv(text.as_bytes()).unwrap();
    (vault, report)
}

fn password(vault: &TestVault, site: &str, username: &str) -> String {
    let entry = Entry::new(Site::parse(site).unwrap(), username);
    vault.reveal(&entry, "x").unwrap().expose().to_owned()
}

fn skipped(report: &ImportReport) -> Vec<(usize, SkipReason)> {
    (report.skipped.iter())
        .map(|&Skipped { line, reason }| (line, reason))
        .collect()
}

#[test]
fn every_source_is_recognised() {
    let files = [
        (
            CsvSource::Chromium,
            "name,url,username,password,note\nx,https://example.com/login,ann,\"p,\"\"1\",заметка\n",
        ),
        (
            CsvSource::Chromium,
            "name,url,username,password\nx,https://example.com/login,ann,\"p,\"\"1\"\n",
        ),
        (
            CsvSource::Firefox,
            "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\r\n\"https://example.com\",\"ann\",\"p,\"\"1\",,\"https://example.com\",\"{1}\",\"1\",\"2\",\"3\"",
        ),
        (
            CsvSource::Safari,
            "Title,URL,Username,Password,Notes,OTPAuth\nx,https://example.com/,ann,\"p,\"\"1\",,otpauth://x\n",
        ),
        (
            CsvSource::OnePassword,
            "Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes\nx,https://example.com,ann,\"p,\"\"1\",,false,false,,note\n",
        ),
        (
            CsvSource::OnePassword,
            "Title,Website,Username,Password,One-time password,Favorite status,Archived status,Tags,Notes\nx,example.com,ann,\"p,\"\"1\",123,false,false,,\n",
        ),
        (
            CsvSource::Bitwarden,
            "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\nx,1,login,x,,PIN: 1,0,example.com,ann,\"p,\"\"1\",\n",
        ),
        (
            CsvSource::Other,
            "url,username,password,totp,extra,name,grouping,fav\nhttps://example.com,ann,\"p,\"\"1\",1,,x,,0\n",
        ),
    ];
    for (source, text) in files {
        for text in [text.to_owned(), format!("\u{feff}{text}")] {
            let (vault, report) = import(&text);
            assert_eq!(report.source, source, "{text}");
            assert_eq!((report.added, report.skipped.len()), (1, 0), "{text}");
            assert_eq!(report.stopped, None);
            assert_eq!(password(&vault, "https://example.com", "ann"), "p,\"1");
            let has_extras = !(source == CsvSource::Firefox
                || !text.contains("note") && source == CsvSource::Chromium);
            assert_eq!(report.extras, usize::from(has_extras), "{text}");
        }
    }
}

#[test]
fn rows_are_skipped_with_a_reason() {
    let text = "name,url,username,password,note\n\
        ok,https://a.com,ann, spaces ,\n\
        empty user,https://a.com,,p2,\n\
        no password,https://b.com,ann,,\n\
        no address,,ann,p,\n\
        app,android://hash@com.app/,ann,p,\n\
        \n\
        \"two\nlines\",https://c.com,ann,p3,\"note\n\"\n\
        duplicate,https://a.com/other,ann, spaces ,\n\
        conflict,https://a.com,ann,different,\n\
        short,https://d.com,ann\n\
        long,https://d.com,ann,p,,\n\
        quotes,\"https://d.com\"x,ann,p,\n\
        last,https://e.com,ann,\"line\nbreak\",";
    let (vault, report) = import(text);
    use SkipReason::{BadRow, Conflict, Duplicate, NoPassword, NotASite};
    let expected = [
        (4, NoPassword),
        (5, NotASite),
        (6, NotASite),
        (11, Duplicate),
        (12, Conflict),
        (13, BadRow),
        (14, BadRow),
        (15, BadRow),
    ];
    assert_eq!(skipped(&report), expected);
    assert_eq!((report.added, report.extras), (4, 1));
    assert_eq!(password(&vault, "https://a.com", "ann"), " spaces ");
    assert_eq!(password(&vault, "https://a.com", ""), "p2");
    assert_eq!(password(&vault, "https://e.com", "ann"), "line\nbreak");
}

#[test]
fn saved_passwords_are_not_replaced() {
    let vault = vault();
    let entry = Entry::new(Site::parse("https://a.com").unwrap(), "ann");
    vault.save(&entry, &Secret::new("mine".into())).unwrap();
    let file = "name,url,username,password\nx,https://a.com,ann,other\nx,https://a.com,ann,mine\nx,https://b.com,ann,p\n";
    let report = vault.import_csv(file.as_bytes()).unwrap();
    assert_eq!(
        skipped(&report),
        [(2, SkipReason::Conflict), (3, SkipReason::Duplicate)]
    );
    assert_eq!(password(&vault, "https://a.com", "ann"), "mine");
    let again = vault.import_csv(file.as_bytes()).unwrap();
    assert_eq!((again.added, again.skipped.len()), (0, 3));
}

#[test]
fn bitwarden_notes_and_several_addresses() {
    let header = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp";
    let text = format!(
        "{header}\n,,note,x,secret note,,,,,,\n,,login,x,,,,\"https://a.com/,b.org,androidapp://com.x,\"\"https://c.com/x,y\"\",https://a.com\",ann,p,\n"
    );
    let (vault, report) = import(&text);
    assert_eq!(skipped(&report), [(2, SkipReason::NotALogin)]);
    assert_eq!((report.added, report.extras), (3, 1));
    for site in ["https://a.com", "https://b.org", "https://c.com"] {
        assert_eq!(password(&vault, site, "ann"), "p");
    }
}

#[test]
fn bad_files_are_refused() {
    let vault = vault();
    let check = |file: &[u8]| vault.import_csv(file).unwrap_err();
    for file in [
        "",
        "\n",
        "hello",
        "url,username\nhttps://a.com,ann",
        "\"url",
        "a,b,c\n1,2,3",
    ] {
        assert_eq!(check(file.as_bytes()), ImportError::UnknownFormat, "{file}");
    }
    let utf16: Vec<u8> = ("\u{feff}url,username,password".encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(check(&utf16), ImportError::NotText);
    assert_eq!(check(&vec![b'a'; MAX_FILE + 1]), ImportError::TooLarge);
    let rows = "url,username,password\n".to_owned() + &"\n".repeat(100_001);
    assert_eq!(check(rows.as_bytes()), ImportError::TooLarge);
    let long = format!(
        "url,username,password\nhttps://a.com,ann,{}",
        "p".repeat(10_001)
    );
    let report = vault.import_csv(long.as_bytes()).unwrap();
    assert_eq!(skipped(&report), [(2, SkipReason::BadRow)]);
    assert!(vault.entries().unwrap().is_empty());
}

/// Хранилище, которое отказывает после второй записи.
struct Failing(MemoryStore);

impl Store for Failing {
    fn list(&self) -> Result<Vec<Entry>, StoreError> {
        self.0.list()
    }
    fn read(&self, entry: &Entry, confirmed: &Confirmed) -> Result<Secret, StoreError> {
        self.0.read(entry, confirmed)
    }
    fn same(&self, entry: &Entry, password: &Secret) -> Result<bool, StoreError> {
        self.0.same(entry, password)
    }
    fn put(&self, entry: &Entry, password: &Secret) -> Result<(), StoreError> {
        if self.0.list()?.len() == 2 {
            return Err(StoreError::Locked);
        }
        self.0.put(entry, password)
    }
    fn delete(&self, entry: &Entry) -> Result<(), StoreError> {
        self.0.delete(entry)
    }
}

#[test]
fn store_failure_is_reported() {
    let vault = Vault::new(Failing(MemoryStore::default()), Yes);
    let file = "url,username,password\na.com,u,p\nb.com,u,p\nc.com,u,p\nd.com,u,p\n";
    let report = vault.import_csv(file.as_bytes()).unwrap();
    assert_eq!(
        (report.added, report.stopped),
        (2, Some(StoreError::Locked))
    );
}

#[test]
fn damaged_files_never_panic() {
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = move |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % limit as u64).unwrap()
    };
    let file = "\u{feff}folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\r\n,,login,имя,\"a\nb\",,,\"https://a.com,\"\"b.org\"\"\",ann,\"p\"\"1\",\r\n,,login,x,,,,https://пример.рф,ann,p,\r\n";
    for _ in 0..20_000 {
        let mut bytes = file.as_bytes().to_vec();
        for _ in 0..=random(5) {
            let at = random(bytes.len());
            match random(3) {
                0 => bytes[at] = b"\",\n\r\xffx:/."[random(9)],
                1 => drop(bytes.drain(at..(at + 1 + random(30)).min(bytes.len()))),
                _ => bytes.insert(at, b"\",\n\r"[random(4)]),
            }
        }
        if let Ok(report) = vault().import_csv(&bytes) {
            assert!(report.stopped.is_none());
        }
    }
}
