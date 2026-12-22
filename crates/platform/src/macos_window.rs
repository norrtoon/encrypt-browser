//! macOS: какое окно лежит под точкой экрана. CEF этого не сообщает, а порядок окон браузера
//! не знает про чужие программы поверх них.

use std::ffi::c_void;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSScreen, NSView, NSWindow};
use objc2_foundation::NSPoint;

/// Номер верхнего окна в точке экрана, в том числе чужой программы. Координаты как в CEF: от
/// левого верхнего угла основного экрана, вниз. Вызывать в главном потоке.
pub fn number_at(x: i32, y: i32) -> Option<isize> {
    let mtm = MainThreadMarker::new()?;
    // У Cocoa ось Y идёт вверх от нижнего края основного экрана.
    let primary = NSScreen::screens(mtm).firstObject()?.frame();
    let point = NSPoint::new(f64::from(x), primary.size.height - f64::from(y));
    let number = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(point, 0, mtm);
    (number > 0).then_some(number)
}

/// Номер окна, в котором стоит вьюшка.
///
/// # Safety
///
/// `view` — указатель на живую `NSView` окна (`CefWindow::GetWindowHandle`) или null.
pub unsafe fn number_of(view: *mut c_void) -> Option<isize> {
    // SAFETY: по контракту функции это живая NSView или null.
    let window = unsafe { view.cast::<NSView>().as_ref() }?.window()?;
    Some(window.windowNumber())
}
