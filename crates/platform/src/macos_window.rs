//! macOS: какое окно лежит под точкой экрана. CEF этого не сообщает, а порядок окон браузера
//! не знает про чужие программы поверх них.

use std::ffi::c_void;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, msg_send};
use objc2_app_kit::{NSColor, NSScreen, NSView, NSWindow};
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

/// Скругляет углы окна, в котором стоит вьюшка, и включает его системную тень. Для окошка
/// поверх страницы: содержимое CEF непрозрачное, сами скругления оно не покажет.
///
/// # Safety
///
/// `view` — указатель на живую `NSView` (`CefBrowserHost::GetWindowHandle`) или null.
pub unsafe fn round_corners(view: *mut c_void, radius: f64) {
    // SAFETY: по контракту функции это живая NSView или null.
    let window = unsafe { view.cast::<NSView>().as_ref() }.and_then(|view| view.window());
    let Some((window, content)) = window.and_then(|window| {
        let content = window.contentView()?;
        Some((window, content))
    }) else {
        return;
    };
    // Всплывающая панель должна принимать клики сразу при показе.
    window.setAnimationBehavior(objc2_app_kit::NSWindowAnimationBehavior::None);
    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::clearColor()));
    window.setHasShadow(true);
    content.setWantsLayer(true);
    // SAFETY: `-[NSView layer]` возвращает CALayer или nil; оба свойства есть у любого CALayer.
    unsafe {
        let layer: Option<Retained<AnyObject>> = msg_send![&content, layer];
        if let Some(layer) = layer {
            let () = msg_send![&layer, setCornerRadius: radius];
            let () = msg_send![&layer, setMasksToBounds: true];
        }
    }
    window.invalidateShadow();
}
