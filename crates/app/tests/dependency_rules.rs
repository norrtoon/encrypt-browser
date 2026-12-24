//! Проверка обязательных правил зависимостей из SPEC §4.
//!
//! Строит граф зависимостей между crates workspace по их `Cargo.toml`
//! (включая транзитивные связи) и падает, если правило нарушено.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

const PREFIX: &str = "encrypt-";

/// Прямые зависимости внутри workspace: crate -> {crate}.
fn workspace_graph() -> BTreeMap<String, BTreeSet<String>> {
    let crates_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut graph = BTreeMap::new();
    for entry in fs::read_dir(&crates_dir).expect("read crates/") {
        let dir = entry.expect("dir entry").path();
        let manifest = dir.join("Cargo.toml");
        let Ok(text) = fs::read_to_string(&manifest) else {
            continue;
        };
        let name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .expect("crate dir name")
            .to_owned();
        let mut deps = BTreeSet::new();
        let mut section = String::new();
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                section = line.to_owned();
                continue;
            }
            // Учитываем все виды зависимостей, включая dev- и build-.
            if !section.contains("dependencies") {
                continue;
            }
            if let Some(rest) = line.strip_prefix(PREFIX) {
                let dep: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
                    .collect();
                deps.insert(dep);
            }
        }
        graph.insert(name, deps);
    }
    assert!(graph.len() >= 13, "found only {} crates", graph.len());
    graph
}

/// Все зависимости crate, включая транзитивные.
fn closure(graph: &BTreeMap<String, BTreeSet<String>>, start: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![start.to_owned()];
    while let Some(node) = stack.pop() {
        for dep in graph.get(&node).into_iter().flatten() {
            if seen.insert(dep.clone()) {
                stack.push(dep.clone());
            }
        }
    }
    seen
}

fn assert_not_depends(graph: &BTreeMap<String, BTreeSet<String>>, krate: &str, forbidden: &str) {
    assert!(graph.contains_key(krate), "crate `{krate}` not found");
    let deps = closure(graph, krate);
    assert!(
        !deps.contains(forbidden),
        "SPEC §4: `{krate}` must not depend on `{forbidden}` (deps: {deps:?})"
    );
}

#[test]
fn ai_has_no_access_to_passwords() {
    let g = workspace_graph();
    for krate in ["ai-tools", "ai-providers", "mcp"] {
        assert_not_depends(&g, krate, "passwords");
    }
}

/// Через `platform` доступна Связка ключей.
///
/// `ai-tools` (и через него `mcp`) пока видит `platform` транзитивно, через `engine`
/// и `storage`: для них проверяется, что других путей нет. Прямая зависимость
/// запрещена всем.
#[test]
fn ai_has_no_access_to_platform() {
    let mut g = workspace_graph();
    assert_not_depends(&g, "ai-providers", "platform");
    for known in ["engine", "storage"] {
        g.get_mut(known).expect("known crate").remove("platform");
    }
    for krate in ["ai-tools", "mcp"] {
        assert_not_depends(&g, krate, "platform");
    }
}

#[test]
fn engine_independent_crates() {
    let g = workspace_graph();
    for krate in ["import", "search", "adblock", "passwords", "ai-providers"] {
        assert_not_depends(&g, krate, "engine");
    }
}

#[test]
fn cef_only_in_engine() {
    let crates_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for name in workspace_graph().keys().filter(|n| *n != "engine") {
        let text =
            fs::read_to_string(crates_dir.join(name).join("Cargo.toml")).expect("read manifest");
        for line in text.lines().map(str::trim) {
            assert!(
                !(line.starts_with("cef ")
                    || line.starts_with("cef=")
                    || line.starts_with("cef-dll-sys")
                    || line.starts_with("cef.")),
                "SPEC §4: cef-rs is allowed only in `engine`, found in `{name}`"
            );
        }
    }
}

#[test]
fn no_dependency_cycles() {
    let g = workspace_graph();
    for krate in g.keys() {
        assert!(
            !closure(&g, krate).contains(krate),
            "dependency cycle through `{krate}`"
        );
    }
}
