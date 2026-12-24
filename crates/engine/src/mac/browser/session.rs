//! Сохранение и восстановление окон (docs/sessions.md).

use std::time::Duration;

use encrypt_core::session::{SavedWindow, fit};

use super::*;

/// Через сколько после изменения сохраняются окна: соседние изменения попадают вместе.
const SAVE_DELAY: Duration = Duration::from_secs(1);

/// То же для заголовков и значков: некоторые сайты меняют их без остановки.
const DETAILS_DELAY: Duration = Duration::from_secs(10);

/// Падение раньше этого времени считается ранним.
const SETTLE_MS: i64 = 20_000;

/// Что уже сохранено и когда сохранять снова.
#[derive(Default)]
pub(super) struct SessionSaver {
    saved: Vec<SavedWindow>,
    /// Ближайшее сохранение и номер его задачи: устаревшие задачи ничего не делают.
    due: Option<Instant>,
    task: u64,
    /// Выходим: окна закрываются по одному, но сохранить нужно все.
    quitting: bool,
}

/// Состав окон изменился: вкладки, их порядок и адреса, место окна.
pub(super) fn changed() {
    schedule(SAVE_DELAY);
}

/// Изменился только вид вкладки: заголовок, значок, цвет.
pub(super) fn details_changed() {
    schedule(DETAILS_DELAY);
}

fn schedule(delay: Duration) {
    let task = {
        let saver = &mut state().session;
        let due = Instant::now() + delay;
        if saver.quitting || saver.due.is_some_and(|planned| planned <= due) {
            return;
        }
        saver.due = Some(due);
        saver.task += 1;
        saver.task
    };
    let delay = i64::try_from(delay.as_millis()).unwrap_or(i64::MAX);
    post_delayed_task(ThreadId::UI, Some(&mut SaveTask::new(task)), delay);
}

wrap_task! {
    struct SaveTask {
        task: u64,
    }

    impl Task {
        fn execute(&self) {
            if state().session.task == self.task {
                save();
            }
        }
    }
}

/// Сохраняет открытые окна, если что-то изменилось.
fn save() {
    let state = &mut *state();
    let saver = &mut state.session;
    saver.due = None;
    // Задача, которая ещё ждёт, больше не нужна.
    saver.task += 1;
    if saver.quitting {
        return;
    }
    let windows: Vec<SavedWindow> = state
        .windows
        .iter()
        .filter_map(|window| SavedWindow::new(&window.strip, window.last_bounds))
        .collect();
    // Закрыто последнее окно: в следующий раз откроется оно.
    if windows.is_empty() || windows == saver.saved {
        return;
    }
    saver.saved.clone_from(&windows);
    if let Some(storage) = &state.storage {
        storage.sessions().save(windows);
    }
}

/// Окно закрывается. Последнее сохраняем вместе с его вкладками.
pub(super) fn window_closing() {
    if state().windows.len() == 1 {
        save();
    }
}

/// Начинается выход: запоминаем окна, пока они все открыты.
pub(super) fn quitting() {
    save();
    state().session.quitting = true;
}

/// Пользователь отменил выход или просто продолжает работать.
pub(super) fn resumed() {
    if std::mem::take(&mut state().session.quitting) {
        changed();
    }
}

/// Открывает окна прошлого запуска, а если их не было — одно с `start_url`. Адрес `url` из
/// командной строки добавляется вкладкой к последнему окну.
pub(super) fn restore(url: Option<&str>) {
    let Some(sessions) = state().storage.as_ref().map(Storage::sessions) else {
        return;
    };
    let crash_loop = sessions.launched().is_crash_loop();
    let mut windows = sessions.load();
    post_delayed_task(ThreadId::UI, Some(&mut SettledTask::new()), SETTLE_MS);
    state().session.saved.clone_from(&windows);
    if crash_loop {
        eprintln!("[encrypt] session: crashed at startup repeatedly, tabs are not loaded");
    }
    let Some(last) = windows.pop() else {
        open_window(vec![tab_to_open(url)], 0, None);
        return;
    };
    for window in windows {
        restore_window(window, None, crash_loop);
    }
    restore_window(last, url.map(|url| tab_to_open(Some(url))), crash_loop);
}

/// Открывает сохранённое окно. Загружается только активная вкладка: `extra`, а без неё —
/// прежняя. `idle` — прежние вкладки не загружать: вместо них активна новая.
pub(super) fn restore_window(window: SavedWindow, extra: Option<Tab>, idle: bool) -> WindowId {
    let SavedWindow {
        tabs,
        active,
        bounds,
    } = window;
    let tabs: Vec<Tab> = tabs.into_iter().map(tab_to_restore).collect();
    let is_blank = tabs.get(active).is_some_and(|tab| is_new_tab_url(&tab.url));
    let blank = (idle && !is_blank).then(|| tab_to_open(None));
    create_window(WindowInit {
        tabs,
        restored: true,
        extra: extra.or(blank),
        moved: None,
        active,
        bounds: bounds.map(on_screen),
        started: Instant::now(),
    })
}

/// Место окна на ближайшем из подключённых мониторов.
fn on_screen(bounds: Bounds) -> Bounds {
    let (x, y, width, height) = bounds;
    let rect = Rect {
        x,
        y,
        width,
        height,
    };
    match display_get_matching_bounds(Some(&rect), 0) {
        Some(display) => fit(bounds, to_bounds(&display.work_area())),
        None => bounds,
    }
}

wrap_task! {
    struct SettledTask;

    impl Task {
        fn execute(&self) {
            if let Some(storage) = &state().storage {
                storage.sessions().settled();
            }
        }
    }
}
