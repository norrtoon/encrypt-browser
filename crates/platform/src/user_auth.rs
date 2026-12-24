//! Подтверждение владельца Mac: Touch ID, Apple Watch или пароль входа.
//!
//! Работает без постоянной подписи приложения. Это вопрос пользователю, а не замок на
//! данных: ответ проверяет сама программа.

/// Почему подтверждения нет.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthError {
    /// Пользователь нажал «Отменить», или окно закрыла система.
    Cancelled,
    Failed,
    /// На Mac нет пароля входа, или система другая.
    Unavailable,
    /// Вызов из главного потока: пока пользователь думает, зависло бы всё окно.
    MainThread,
}

/// Показывает окно macOS и ждёт ответа. `reason` продолжает фразу «Encrypt хочет …».
///
/// # Errors
/// Подтверждения нет.
#[cfg(target_os = "macos")]
pub fn confirm_owner(reason: &str) -> Result<(), AuthError> {
    use std::sync::mpsc;

    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString, NSThread};
    use objc2_local_authentication::{LAContext, LAError, LAPolicy};

    fn error(code: isize) -> AuthError {
        match LAError(code) {
            LAError::UserCancel | LAError::SystemCancel | LAError::AppCancel => {
                AuthError::Cancelled
            }
            LAError::AuthenticationFailed | LAError::UserFallback | LAError::BiometryLockout => {
                AuthError::Failed
            }
            _ => AuthError::Unavailable,
        }
    }

    if NSThread::isMainThread_class() {
        return Err(AuthError::MainThread);
    }
    let policy = LAPolicy::DeviceOwnerAuthentication;
    let (sender, answer) = mpsc::channel();
    let reply = RcBlock::new(move |success: Bool, failure: *mut NSError| {
        let result = if success.as_bool() {
            Ok(())
        } else {
            // SAFETY: macOS передаёт либо nil, либо живой NSError на время вызова блока.
            let code = unsafe { failure.as_ref() }.map_or(0, NSError::code);
            Err(error(code))
        };
        // Получатель ждёт ниже; если его уже нет, ответ никому не нужен.
        let _ = sender.send(result);
    });
    // SAFETY: контекст создаётся и живёт в этом потоке до получения ответа. Блок
    // выполняется в очереди macOS, один раз, и владеет только каналом, а его можно
    // передавать между потоками. Строка пустой не бывает: пустую macOS отвергает
    // исключением.
    unsafe {
        let context = LAContext::new();
        context
            .canEvaluatePolicy_error(policy)
            .map_err(|failure| error(failure.code()))?;
        let reason = NSString::from_str(if reason.trim().is_empty() {
            "…"
        } else {
            reason
        });
        context.evaluatePolicy_localizedReason_reply(policy, &reason, &reply);
        // Без контекста macOS отменила бы вопрос, поэтому ждём, пока он жив.
        answer.recv().unwrap_or(Err(AuthError::Unavailable))
    }
}

/// Заглушка: подтвердить нечем, поэтому всегда отказ.
#[cfg(not(target_os = "macos"))]
#[allow(clippy::missing_errors_doc)]
pub fn confirm_owner(_reason: &str) -> Result<(), AuthError> {
    Err(AuthError::Unavailable)
}
