//! uBlock Origin scriptlet resources.
//!
//! YouTube-style in-stream ads stream from the same hosts as the content, so
//! URL rules alone cannot remove them. The player must be patched at runtime
//! with uBO scriptlets (`json-prune.js` and friends), which the engine only
//! knows about after [`adblock::Engine::use_resources`] is fed them.
//!
//! This module downloads uBO's scriptlet sources once, caches them under
//! `data_dir/scriptlets/`, and parses the `builtinScriptlets.push({…})`
//! entries into engine [`Resource`]s. Everything degrades to "no scriptlets"
//! on failure — the engine keeps working with its filter lists.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType};
use base64::{engine::Engine as _, prelude::BASE64_STANDARD};

use crate::error::{Error, Result};

/// Base URL of uBO's scriptlet sources. jsDelivr mirrors the GitHub repo and
/// is reachable from networks where raw.githubusercontent.com is not.
const BASE_URL: &str = "https://cdn.jsdelivr.net/gh/gorhill/uBlock@master/src/js/resources/";
/// The scriptlet module we start from; its imports pull in the rest.
const ENTRY: &str = "scriptlets.js";

/// Gather every scriptlet resource, using the cache when it exists.
///
/// Any failure (offline, bad download, bad parse) yields an empty set — the
/// engine simply runs without scriptlet support.
pub fn resolve(data_dir: &Path) -> Vec<Resource> {
    let cache = data_dir.join("scriptlets");
    let Some(source) = collect_cached(&cache) else {
        let source = match download_tree(&cache) {
            Ok(text) => text,
            Err(error) => {
                tracing::warn!("scriptlet resources unavailable: {error}");
                return Vec::new();
            }
        };
        return parse_scriptlets(&source);
    };

    let resources = parse_scriptlets(&source);
    tracing::info!(count = resources.len(), "loaded scriptlet resources");
    resources
}

/// Concatenate every cached scriptlet file, or `None` when the cache is cold.
fn collect_cached(cache: &Path) -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir(cache)
        .ok()?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".js"))
        .collect();
    if !names.iter().any(|name| name == ENTRY) {
        return None;
    }
    names.sort();

    let mut text = String::new();
    for name in names {
        let body = std::fs::read_to_string(cache.join(&name)).ok()?;
        text.push_str(&body);
        text.push('\n');
    }
    Some(text)
}

/// Download the entry module and everything it imports, caching each file.
fn download_tree(cache: &Path) -> Result<String> {
    std::fs::create_dir_all(cache).map_err(|e| Error::io(cache, e))?;

    let mut text = String::new();
    let mut seen: Vec<String> = Vec::new();
    let mut pending: Vec<String> = vec![ENTRY.to_owned()];

    while let Some(name) = pending.pop() {
        if seen.contains(&name) {
            continue;
        }
        let body = crate::adblock::lists::download(&format!("{BASE_URL}{name}"))?;
        // ES-module imports carry the rest of the tree; all files are flat.
        pending.extend(imports(&body));
        seen.push(name.clone());

        let cache_path = cache.join(&name);
        std::fs::write(&cache_path, &body).map_err(|e| Error::io(&cache_path, e))?;
        text.push_str(&body);
        text.push('\n');
    }

    Ok(text)
}

/// Extract `./file.js` targets from ES-module imports, both bound
/// (`import { x } from './one.js'`) and side-effect (`import './two.js'`).
fn imports(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in source.lines() {
        let Some(rest) = line.trim().strip_prefix("import") else {
            continue;
        };
        let rest = rest.trim_start();
        // Side-effect import: `import './file.js';`
        if rest.starts_with(['\'', '"']) {
            if let Some(name) = quoted_module(rest) {
                found.push(name);
            }
            continue;
        }
        // Bound import: `import { x } from './file.js';`
        let Some(from) = rest.find(" from ") else {
            continue;
        };
        if let Some(name) = quoted_module(&rest[from + 6..]) {
            found.push(name);
        }
    }
    found
}

/// The `./file.js` target of a quoted module specifier.
fn quoted_module(specifier: &str) -> Option<String> {
    let quote = specifier.find(['\'', '"'])?;
    let quote_char = specifier.as_bytes()[quote] as char;
    let rest = &specifier[quote + 1..];
    let end = rest.find(quote_char)?;
    rest[..end].strip_prefix("./").map(str::to_owned)
}

/// Parse uBO scriptlet registrations into engine resources.
///
/// uBO ships two registration styles and both must be understood:
/// * legacy helpers — `builtinScriptlets.push({ name, fn, aliases,
///   dependencies })` where dependencies are already resource names, and
/// * module scriptlets — `registerScriptlet(fnIdent, { name, dependencies })`
///   where dependencies are bare function identifiers that map to resource
///   names through the registrations themselves.
///
/// Registrations are collected in a single scan; function bodies are then
/// pulled from wherever the named function is defined in the concatenated
/// sources. Dependencies the engine cannot name are dropped — the engine
/// skips scriptlets with unresolvable dependencies either way.
pub fn parse_scriptlets(source: &str) -> Vec<Resource> {
    const PUSH: &str = "builtinScriptlets.push(";
    const REGISTER: &str = "registerScriptlet(";

    struct Registration {
        name: String,
        fn_ident: String,
        aliases: Vec<String>,
        dependencies: Vec<String>,
    }

    let mut registrations = Vec::new();
    let mut search = 0usize;
    loop {
        let push_at = source[search..].find(PUSH).map(|at| search + at);
        let reg_at = source[search..].find(REGISTER).map(|at| search + at);
        let Some(at) = (match (push_at, reg_at) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        }) else {
            break;
        };
        if source[..at].trim_end().ends_with("function") {
            // The definition of `registerScriptlet` itself, not a call.
            search = at + REGISTER.len();
            continue;
        }
        if source[at..].starts_with(PUSH) {
            let head_end = at + PUSH.len();
            let Some(open) = source[head_end..].find('{') else {
                break;
            };
            let open = head_end + open;
            let Some(close) = closing_brace(source, open) else {
                break;
            };
            search = close + 1;
            let object = &source[open + 1..close];
            let (Some(name), Some(fn_ident)) =
                (string_field(object, "name"), identifier_field(object, "fn"))
            else {
                continue;
            };
            registrations.push(Registration {
                name,
                fn_ident,
                aliases: list_field(object, "aliases").unwrap_or_default(),
                dependencies: list_field(object, "dependencies").unwrap_or_default(),
            });
        } else {
            let head_end = at + REGISTER.len();
            let rest = &source[head_end..];
            let start = rest.len() - rest.trim_start().len();
            let end = rest[start..]
                .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
                .map_or(rest.len(), |offset| start + offset);
            if start == end {
                search = head_end;
                continue;
            }
            let fn_ident = rest[start..end].to_owned();
            let Some(open) = source[head_end + end..].find('{') else {
                break;
            };
            let open = head_end + end + open;
            let Some(close) = closing_brace(source, open) else {
                break;
            };
            search = close + 1;
            let object = &source[open + 1..close];
            let Some(name) = string_field(object, "name") else {
                continue;
            };
            registrations.push(Registration {
                name,
                fn_ident,
                aliases: list_field(object, "aliases").unwrap_or_default(),
                dependencies: ident_list_field(object, "dependencies").unwrap_or_default(),
            });
        }
    }

    let mut named_by: HashMap<String, String> = HashMap::new();
    for reg in &registrations {
        named_by.insert(reg.fn_ident.clone(), reg.name.clone());
    }
    let known: HashSet<String> = registrations.iter().map(|r| r.name.clone()).collect();

    let mut resources = Vec::new();
    for reg in &registrations {
        let needle = format!("function {}(", reg.fn_ident);
        let Some(body) = function_body(source, &needle) else {
            continue;
        };
        // Legacy dependencies are already resource names; modern ones name a
        // function and must be translated through its registration first.
        let dependencies: Vec<String> = reg
            .dependencies
            .iter()
            .map(|dep| named_by.get(dep).cloned().unwrap_or_else(|| dep.clone()))
            .filter(|dep| known.contains(dep))
            .collect();
        resources.push(Resource {
            name: reg.name.clone(),
            aliases: reg.aliases.clone(),
            kind: ResourceType::Mime(MimeType::ApplicationJavascript),
            content: BASE64_STANDARD.encode(body),
            dependencies,
            permission: PermissionMask::default(),
        });
    }
    resources
}

/// Find the `}` closing the brace that sits at `open`, skipping strings and
/// comments so braces inside literals cannot end the scan early.
fn closing_brace(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    let mut i = open;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' | b'"' | b'`' => {
                let quote = bytes[i];
                i += 1;
                while i < bytes.len() && bytes[i] != quote {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i += 1;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// `field: 'value'` — the first quoted string after the field name.
fn string_field(object: &str, field: &str) -> Option<String> {
    let at = object.find(&format!("{field}:"))?;
    let rest = &object[at + field.len() + 1..];
    let quote = rest.find(['\'', '"'])?;
    let quote_char = rest.as_bytes()[quote] as char;
    let end = rest[quote + 1..].find(quote_char)? + quote + 1;
    Some(rest[quote + 1..end].to_owned())
}

/// `field: bareIdentifier` — the identifier after the field name.
fn identifier_field(object: &str, field: &str) -> Option<String> {
    let at = object.find(&format!("{field}:"))?;
    let rest = object[at + field.len() + 1..].trim_start();
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    Some(rest[..end].to_owned())
}

/// `field: ['a', 'b']` — the quoted strings of the first bracketed list.
fn list_field(object: &str, field: &str) -> Option<Vec<String>> {
    let at = object.find(&format!("{field}:"))?;
    let rest = &object[at + field.len() + 1..];
    let open = rest.find('[')?;
    let close = rest[open..].find(']')? + open;
    let inner = &rest[open + 1..close];

    let mut items = Vec::new();
    let mut search = 0usize;
    while let Some(quote) = inner[search..].find(['\'', '"']) {
        let quote_char = inner.as_bytes()[search + quote] as char;
        let start = search + quote + 1;
        let Some(end) = inner[start..].find(quote_char) else {
            break;
        };
        items.push(inner[start..start + end].to_owned());
        search = start + end + 1;
    }
    Some(items)
}

/// `field: [aFn, bFn]` — the bare identifiers of the first bracketed list.
fn ident_list_field(object: &str, field: &str) -> Option<Vec<String>> {
    let at = object.find(&format!("{field}:"))?;
    let rest = &object[at + field.len() + 1..];
    let open = rest.find('[')?;
    let close = rest[open..].find(']')? + open;
    let inner = &rest[open + 1..close];
    let items = inner
        .split(',')
        .map(str::trim)
        .filter(|item| {
            !item.is_empty()
                && item
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
                && item
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '$')
        })
        .map(str::to_owned)
        .collect();
    Some(items)
}

/// Extract `function name(…){…}` from the first occurrence of the needle.
fn function_body(source: &str, needle: &str) -> Option<String> {
    let at = source.find(needle)?;
    let open = source[at..].find('{')? + at;
    let close = closing_brace(source, open)?;
    Some(source[at..=close].to_owned())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]
    use super::*;

    const FIXTURE: &str = r#"
        // scriptlets.js
        import { safeSelf } from './safe-self.js';

        builtinScriptlets.push({
            name: 'json-prune.js',
            dependencies: ['safe-self.fn'],
            fn: jsonPrune,
        });
        function jsonPrune(
            rawPrunePaths = '',
            rawNeedlePaths = ''
        ) {
            { /* v8 */ }
        }

        builtinScriptlets.push({
            name: 'set-constant.js',
            aliases: ['acis.js'],
            dependencies: [],
            fn: setConstant,
        });
        function setConstant(...args) {
            if (args[0] === '{') { return; }
        }

        builtinScriptlets.push({
            name: 'safe-self.fn',
            dependencies: [],
            fn: safeSelf,
        });
        function safeSelf() {
            return { uboLog: true };
        }
    "#;

    #[test]
    fn parses_names_aliases_and_bodies() {
        let resources = parse_scriptlets(FIXTURE);
        assert_eq!(resources.len(), 3);

        let prune = &resources[0];
        assert_eq!(prune.name, "json-prune.js");
        assert!(prune.aliases.is_empty());
        assert_eq!(prune.dependencies, vec!["safe-self.fn"]);
        let body = String::from_utf8(BASE64_STANDARD.decode(&prune.content).unwrap()).unwrap();
        assert!(body.contains("{ /* v8 */ }"));

        let set = &resources[1];
        assert_eq!(set.name, "set-constant.js");
        assert_eq!(set.aliases, vec!["acis.js"]);
        assert!(set.dependencies.is_empty());
    }

    #[test]
    fn braces_inside_strings_do_not_cut_bodies() {
        let source = r#"
            builtinScriptlets.push({ name: 'x.js', fn: x });
            function x() {
                const tricky = "a } b";
                const c = 'wide } char';
                const d = `tick } mark`;
            }
        "#;
        let resources = parse_scriptlets(source);
        let decoded = BASE64_STANDARD
            .decode(&resources[0].content)
            .map(String::from_utf8)
            .unwrap()
            .unwrap();
        assert!(decoded.contains("tick } mark"));
    }

    #[test]
    fn imports_are_collected() {
        let found = imports("import { a, b } from './one.js';\nimport './two.js';\n");
        assert_eq!(found, vec!["one.js", "two.js"]);
    }

    #[test]
    fn parses_modern_register_scriptlet_calls() {
        let source = r#"
            import { registerScriptlet } from './base.js';
            import { safeSelf } from './safe-self.js';

            function jsonPrune(raw = '', needle = '') {
                const safe = safeSelf();
                { /* tricky } brace */ }
            }
            registerScriptlet(jsonPrune, {
                name: 'json-prune.js',
                dependencies: [
                    objectPruneFn,
                    safeSelf,
                ],
            });

            function safeSelf() {
                return { uboLog: true };
            }
            registerScriptlet(safeSelf, {
                name: 'safe-self.fn',
            });
        "#;
        let resources = parse_scriptlets(source);
        assert_eq!(resources.len(), 2);

        // Modern dependency identifiers translate to registered names; the
        // unregistered `objectPruneFn` drops out rather than leaking.
        let prune = &resources[0];
        assert_eq!(prune.name, "json-prune.js");
        assert_eq!(prune.dependencies, vec!["safe-self.fn"]);
        let body = String::from_utf8(BASE64_STANDARD.decode(&prune.content).unwrap()).unwrap();
        assert!(body.contains("tricky } brace"));
        assert!(body.starts_with("function jsonPrune("));

        let safe = &resources[1];
        assert_eq!(safe.name, "safe-self.fn");
        assert!(safe.dependencies.is_empty());
    }

    #[test]
    fn broken_sources_yield_nothing() {
        assert!(parse_scriptlets("builtinScriptlets.push({ name: 'x.js'").is_empty());
        assert!(parse_scriptlets("builtinScriptlets.push({ name: 'x.js', fn: x });").is_empty());
        assert!(parse_scriptlets("registerScriptlet(fn, { name: 'x.js'").is_empty());
    }
}
