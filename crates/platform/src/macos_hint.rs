//! macOS: подсказка поверх страницы («Удерживайте Esc, …», docs/fullscreen.md).
//!
//! Это дочернее окно без рамки: вьюшка CEF тут не подходит — её overlay перехватывал бы
//! мышь, а полоса интерфейса при видео во весь экран скрыта. Окно не принимает ни мышь,
//! ни клавиатуру (`ignoresMouseEvents`, панель без рамки не становится key) и меняет
//! только прозрачность.

use std::cell::RefCell;
use std::ffi::c_void;

use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSBackingStoreType, NSBox, NSBoxType,
    NSColor, NSFont, NSPanel, NSTextField, NSTitlePosition, NSView, NSWindow,
    NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

/// Длительность проявления и угасания (как `--duration-slow` темы), секунды.
const FADE: f64 = 0.2;

// Подсказка всегда тёмная: она лежит поверх страниц и видео. Цвета — токены тёмной темы
// `--surface-overlay`, `--border-strong`, `--text` (ui/src/theme/palette.ts, фиолетовая
// палитра), радиус — `--radius-lg`.
const BACKGROUND: u32 = 0x0030_3035;
const BORDER: u32 = 0x0055_545A;
const TEXT: u32 = 0x00EE_EEF1;
const RADIUS: f64 = 12.0;
const FONT_SIZE: f64 = 15.0;
const PADDING: (f64, f64) = (20.0, 12.0);

thread_local! {
    /// Подсказки по окнам: у каждого окна браузера своя.
    static HINTS: RefCell<Vec<(u64, Retained<NSPanel>)>> = const { RefCell::new(Vec::new()) };
}

fn color(rgb: u32) -> Retained<NSColor> {
    let channel = |shift: u32| f64::from((rgb >> shift) & 0xFF) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(channel(16), channel(8), channel(0), 1.0)
}

fn fade(panel: &NSPanel, alpha: f64) {
    NSAnimationContext::beginGrouping();
    NSAnimationContext::currentContext().setDuration(FADE);
    panel.animator().setAlphaValue(alpha);
    NSAnimationContext::endGrouping();
}

/// Плавно показывает подсказку окна `window` по центру сверху, `top` — отступ от его верхнего края.
/// Прежняя подсказка убирается. Вызывать в главном потоке.
///
/// # Safety
///
/// `view` — указатель на живую `NSView` окна (`CefWindow::GetWindowHandle`) или null.
pub unsafe fn show(window: u64, view: *mut c_void, text: &str, top: f64) {
    remove(window);
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    // SAFETY: по контракту функции это живая NSView или null.
    let Some(parent) = (unsafe { view.cast::<NSView>().as_ref() }).and_then(|view| view.window())
    else {
        return;
    };

    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(FONT_SIZE)));
    label.setTextColor(Some(&color(TEXT)));
    label.sizeToFit();
    let text_size = label.frame().size;
    let size = NSSize::new(
        (text_size.width + 2.0 * PADDING.0).ceil(),
        (text_size.height + 2.0 * PADDING.1).ceil(),
    );
    label.setFrameOrigin(NSPoint::new(PADDING.0, PADDING.1));

    let bounds = NSRect::new(NSPoint::new(0.0, 0.0), size);
    let bubble = NSBox::initWithFrame(NSBox::alloc(mtm), bounds);
    bubble.setBoxType(NSBoxType::Custom);
    bubble.setTitlePosition(NSTitlePosition::NoTitle);
    bubble.setContentViewMargins(NSSize::new(0.0, 0.0));
    bubble.setCornerRadius(RADIUS);
    bubble.setBorderWidth(1.0);
    bubble.setFillColor(&color(BACKGROUND));
    bubble.setBorderColor(&color(BORDER));
    bubble.addSubview(&label);

    let frame = parent.frame();
    let origin = NSPoint::new(
        (frame.origin.x + (frame.size.width - size.width) / 2.0).round(),
        frame.origin.y + frame.size.height - top - size.height,
    );
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        NSRect::new(origin, size),
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    // SAFETY: окном владеет `HINTS` (Retained), AppKit не должен освобождать его при close.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(true);
    panel.setIgnoresMouseEvents(true);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Transient
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    panel.setContentView(Some(&bubble));
    panel.setAlphaValue(0.0);
    // SAFETY: панель только что создана и ни к какому окну не привязана.
    unsafe { parent.addChildWindow_ordered(&panel, NSWindowOrderingMode::Above) };
    fade(&panel, 1.0);
    HINTS.with_borrow_mut(|hints| hints.push((window, panel)));
}

/// Плавно гасит подсказку окна. Панель остаётся (прозрачная) до [`remove`].
pub fn fade_out(window: u64) {
    HINTS.with_borrow(|hints| {
        if let Some((_, panel)) = hints.iter().find(|(id, _)| *id == window) {
            fade(panel, 0.0);
        }
    });
}

/// Убирает подсказку окна.
pub fn remove(window: u64) {
    let panel = HINTS.with_borrow_mut(|hints| {
        let index = hints.iter().position(|(id, _)| *id == window)?;
        Some(hints.remove(index).1)
    });
    if let Some(panel) = panel {
        if let Some(parent) = panel.parentWindow() {
            NSWindow::removeChildWindow(&parent, &panel);
        }
        panel.close();
    }
}
