//! Список сеанса живёт в UI-потоке CEF. Путь и адрес повтора остаются в ядре.
use super::*;
use encrypt_ipc::downloads::{Action, Download, Status};
use encrypt_ipc::history::HistoryEvent;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use tempfile::TempDir;

thread_local! {
    static LIST: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
}

struct Entry {
    row: Download,
    url: String,
    control: Option<DownloadItemCallback>,
    staging: Option<TempDir>,
    saved: Option<(PathBuf, u64, u64)>,
    sent: Instant,
}

fn safe_name(raw: &str) -> String {
    let name: String = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, ':' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    let name = name.trim_matches(['.', ' ']);
    if name.is_empty() || name.len() > 210 {
        "download".into()
    } else {
        name.into()
    }
}

// Неизвестные и исполняемые типы требуют отдельного решения.
fn needs_confirmation(name: &str) -> bool {
    let ext = Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    !matches!(
        ext.as_str(),
        "txt"
            | "pdf"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "avif"
            | "mp3"
            | "wav"
            | "mp4"
            | "mov"
            | "webm"
            | "csv"
            | "json"
            | "md"
            | "zip"
            | "docx"
            | "xlsx"
            | "pptx"
    )
}

// Публикация на том же томе без промежутка между проверкой и созданием файла.
fn publish(dir: &TempDir, name: &str) -> std::io::Result<(PathBuf, u64, u64)> {
    let source = dir.path().join(name);
    let meta = source.symlink_metadata()?;
    if !meta.is_file() {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let root = dir
        .path()
        .parent()
        .ok_or(std::io::ErrorKind::InvalidInput)?;
    for i in 0..10000 {
        let target = if i == 0 {
            root.join(name)
        } else {
            let (stem, suffix) = name.rfind('.').map_or((name, ""), |n| name.split_at(n));
            root.join(format!("{stem} ({i}){suffix}"))
        };
        match fs::hard_link(&source, &target) {
            Ok(()) => return Ok((target, meta.dev(), meta.ino())),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

impl Entry {
    fn finish(&mut self) {
        let Some(dir) = self.staging.take() else {
            return;
        };
        match publish(&dir, &self.row.name) {
            Ok(saved) => {
                self.row.name = saved
                    .0
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                self.saved = Some(saved);
                self.row.state = Status::Done;
            }
            Err(_) => {
                self.row.state = Status::Failed;
                self.row.error = Some("save".into());
            }
        }
    }
    fn check_file(&mut self) {
        if let Some((path, dev, ino)) = &self.saved {
            self.row.gone = !path
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.dev() == *dev && m.ino() == *ino);
        }
    }
    fn clearable(&self) -> bool {
        matches!(
            self.row.state,
            Status::Done | Status::Failed | Status::Cancelled
        )
    }
}

fn rows(refresh: bool) -> Vec<Download> {
    LIST.with_borrow_mut(|list| {
        list.iter_mut()
            .map(|e| {
                if refresh {
                    e.check_file();
                }
                e.row.clone()
            })
            .collect()
    })
}
pub(super) fn send_page(tab: TabId) {
    history::send(tab, &HistoryEvent::Downloads { items: rows(true) }.encode());
}
pub(super) fn send_window(window: WindowId) {
    send_to_ui(window, &Event::Downloads { items: rows(false) });
}
fn notify() {
    let windows: Vec<_> = state().windows.iter().map(|w| w.id).collect();
    let items = rows(false);
    let event = Event::Downloads {
        items: items.clone(),
    };
    for window in windows {
        send_to_ui(window, &event);
    }
    let json = HistoryEvent::Downloads { items }.encode();
    for tab in pages::tabs(OwnPage::Downloads) {
        history::send(tab, &json);
    }
}

pub(super) fn shutdown() {
    LIST.with_borrow_mut(Vec::clear);
}

pub(super) fn act(window: WindowId, action: Action, id: &str) {
    use Action::*;
    let mut retry = None;
    let mut control = None;
    LIST.with_borrow_mut(|list| {
        if matches!(action, Clear | Forget) {
            list.retain(|e| !e.clearable() || (action == Forget && e.row.id != id));
            return;
        }
        let Some(e) = list.iter_mut().find(|e| e.row.id == id) else {
            return;
        };
        e.check_file();
        match action {
            Pause | Resume | Cancel => control = e.control.clone(),
            Retry
                if e.row.retryable
                    && (matches!(e.row.state, Status::Cancelled | Status::Failed)
                        || e.row.gone) =>
            {
                retry = Some(e.url.clone())
            }
            Keep if e.row.state == Status::Dangerous => e.finish(),
            Discard if e.row.state == Status::Dangerous => {
                e.staging = None;
                e.row.state = Status::Cancelled;
            }
            Open | Reveal if !e.row.gone => {
                if let Some((path, _, _)) = &e.saved {
                    let mut cmd = std::process::Command::new("/usr/bin/open");
                    if action == Reveal || needs_confirmation(&e.row.name) {
                        cmd.arg("-R");
                    }
                    cmd.arg(path);
                    std::thread::spawn(move || {
                        let _ = cmd.status();
                    });
                }
            }
            _ => {}
        }
    });
    if let Some(cb) = control {
        match action {
            Pause => cb.pause(),
            Resume => cb.resume(),
            _ => cb.cancel(),
        }
    }
    if let Some(url) = retry
        && let Some(host) = active_browser(window).and_then(|b| b.host())
    {
        host.start_download(Some(&CefString::from(url.as_str())));
    }
    notify();
}

fn allowed(url: &str) -> bool {
    url.starts_with("https://")
        || url.starts_with("http://")
        || url.starts_with("blob:")
        || url.starts_with("data:")
}

wrap_download_handler! {
    pub(super) struct Handler;
    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            url: Option<&CefString>,
            _method: Option<&CefString>,
        ) -> i32 {
            i32::from(url.is_some_and(|s| allowed(&s.to_string())))
        }
        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            item: Option<&mut DownloadItem>,
            suggested: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> i32 {
            let (Some(item), Some(callback)) = (item, callback) else {
                return 0;
            };
            let url = CefString::from(&item.url()).to_string();
            if !allowed(&url) {
                return 0;
            }
            let name = safe_name(&suggested.map(ToString::to_string).unwrap_or_default());
            let host = reqwest::Url::parse(url.strip_prefix("blob:").unwrap_or(&url))
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
                .unwrap_or_else(|| "страницы".into());
            let retryable = url.starts_with("https://") || url.starts_with("http://");
            let staging = std::env::home_dir().and_then(|home| {
                tempfile::Builder::new()
                    .prefix(".encrypt-")
                    .permissions(fs::Permissions::from_mode(0o700))
                    .tempdir_in(home.join("Downloads"))
                    .ok()
            });
            let path = staging.as_ref().map(|dir| dir.path().join(&name));
            let row = Download {
                id: item.id().to_string(),
                name,
                host,
                received: 0,
                total: None,
                speed: None,
                state: if path.is_some() {
                    Status::Running
                } else {
                    Status::Failed
                },
                error: path.is_none().then(|| "access".into()),
                gone: false,
                retryable,
            };
            LIST.with_borrow_mut(|list| {
                list.insert(
                    0,
                    Entry {
                        row,
                        url: if retryable { url } else { String::new() },
                        control: None,
                        staging,
                        saved: None,
                        sent: Instant::now(),
                    },
                )
            });
            // Показываем кнопки, когда CEF передаст объект управления.
            let Some(path) = path.and_then(|p| p.into_os_string().into_string().ok()) else {
                notify();
                return 0;
            };
            callback.cont(Some(&CefString::from(path.as_str())), 0);
            1
        }
        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = item else { return };
            let id = item.id().to_string();
            let changed = LIST.with_borrow_mut(|list| {
                let Some(e) = list.iter_mut().find(|e| e.row.id == id) else {
                    return false;
                };
                if e.clearable() || e.row.state == Status::Dangerous {
                    return false;
                }
                let old = e.row.state;
                e.row.received = item.received_bytes().max(0);
                e.row.total = (item.total_bytes() > 0).then(|| item.total_bytes());
                e.row.speed = (item.current_speed() > 0).then(|| item.current_speed());
                if item.is_in_progress() != 0 {
                    let first = e.control.is_none();
                    e.control = callback.cloned();
                    e.row.state = if item.is_paused() != 0 {
                        Status::Paused
                    } else {
                        Status::Running
                    };
                    if !first && old == e.row.state && e.sent.elapsed().as_millis() < 200 {
                        return false;
                    }
                } else {
                    e.control = None;
                    if item.is_complete() != 0 {
                        if needs_confirmation(&e.row.name) {
                            e.row.state = Status::Dangerous;
                        } else {
                            e.finish();
                        }
                    } else {
                        e.staging = None;
                        e.row.state = if item.is_canceled() != 0 {
                            Status::Cancelled
                        } else {
                            let why = item.interrupt_reason();
                            e.row.error = Some(
                                if why == DownloadInterruptReason::FILE_NO_SPACE {
                                    "disk"
                                } else if why == DownloadInterruptReason::FILE_ACCESS_DENIED {
                                    "access"
                                } else if why.get_raw()
                                    >= DownloadInterruptReason::SERVER_FAILED.get_raw()
                                {
                                    "server"
                                } else {
                                    "network"
                                }
                                .into(),
                            );
                            Status::Failed
                        };
                    }
                }
                e.sent = Instant::now();
                true
            });
            if changed {
                notify();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn untrusted_names() {
        assert_eq!(safe_name("../a/..\\.x\u{202e}.pdf"), "x.pdf");
        assert_eq!(safe_name(".."), "download");
        assert!(needs_confirmation("photo.png.COMMAND"));
        assert!(needs_confirmation("no-extension"));
        assert!(!needs_confirmation("test.PDF"));
    }
    #[test]
    fn preserves_existing_file() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        let dir = tempfile::tempdir_in(root.path())?;
        fs::write(root.path().join("a.txt"), "original")?;
        fs::write(dir.path().join("a.txt"), "new")?;
        let (path, _, _) = publish(&dir, "a.txt")?;
        assert_eq!(path, root.path().join("a (1).txt"));
        assert_eq!(fs::read_to_string(root.path().join("a.txt"))?, "original");
        assert_eq!(fs::read_to_string(path)?, "new");
        Ok(())
    }
}
