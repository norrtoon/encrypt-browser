//! Заглушки для правил `$redirect` / `$rewrite=abp-resource:`.
//!
//! Пустые ответы нужных типов, чтобы страница не ломалась из-за ошибки загрузки.
//! Имена общепринятые (ABP, uBlock Origin), содержимое своё: наборы uBlock Origin
//! распространяются под GPLv3 и сюда не входят.

use adblock::resources::{MimeType, Resource, ResourceType};

/// Прозрачный GIF 1×1 в base64.
const GIF_1X1: &str = "R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
/// `(function(){})();`
const EMPTY_SCRIPT: &str = "KGZ1bmN0aW9uKCl7fSkoKTs=";
/// `<!DOCTYPE html>`
const EMPTY_HTML: &str = "PCFET0NUWVBFIGh0bWw+";

pub(crate) fn stubs() -> Vec<Resource> {
    let stub = |name: &str, aliases: &[&str], mime, content: &str| Resource {
        name: name.to_owned(),
        aliases: aliases.iter().map(|&a| a.to_owned()).collect(),
        kind: ResourceType::Mime(mime),
        content: content.to_owned(),
        dependencies: Vec::new(),
        permission: Default::default(),
    };
    vec![
        stub(
            "1x1.gif",
            &["1x1-transparent.gif", "abp-resource:1x1-transparent-gif"],
            MimeType::ImageGif,
            GIF_1X1,
        ),
        stub(
            "noop.js",
            &["noopjs", "abp-resource:blank-js"],
            MimeType::ApplicationJavascript,
            EMPTY_SCRIPT,
        ),
        stub(
            "noop.html",
            &["noopframe", "abp-resource:blank-html"],
            MimeType::TextHtml,
            EMPTY_HTML,
        ),
        stub(
            "noop.css",
            &["noopcss", "abp-resource:blank-css"],
            MimeType::TextCss,
            "",
        ),
        stub(
            "noop.txt",
            &["nooptext", "abp-resource:blank-text"],
            MimeType::TextPlain,
            "",
        ),
    ]
}
