//! Makes the TypeScript types of what the core and the windows send each other
//! (`src/lib/coreTypes.ts`) from the Rust types, so that the two cannot drift apart. Only exists in
//! the tests: nothing of it is in the app. `npm run types` writes the file; without that, the test
//! fails when the file is outdated.
//!
//! A type gets `#[cfg_attr(test, derive(ts_rs::TS))]`, with `ts(rename = "...")` if its name says too little
//! outside its own file. What an event or command sends itself is in `every_type`; what is inside it comes
//! along.

use std::any::TypeId;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use ts_rs::{Config, TS, TypeVisitor};

const FILE: &str = "../src/lib/coreTypes.ts";
const HEAD: &str = "// What the core and the windows send each other. Made from the Rust types by `npm run types`
// (src-tauri/src/ts_types.rs): change those, not this file.
";

/// Everything an event or a command sends or takes, apart from plain texts and numbers.
fn every_type(types: &mut Types) {
    // What `live.svelte.ts` keeps: the events of `publish.rs` have the names of these fields.
    types.visit::<crate::publish::Shared>();
    types.visit::<crate::model::DisplayMessage>();
    types.visit::<crate::sync::SyncStatus>();
    types.visit::<crate::away::AwayStatus>();
    // The other events.
    types.visit::<crate::OverlayVisibility>();
    types.visit::<crate::placement::PlacingChanged>();
    types.visit::<crate::shortcuts::ShortcutNews>();
    types.visit::<crate::window_menu::DriverPicked>();
    types.visit::<crate::phone_task::DirectorRemote>();
    // The answers of commands.
    types.visit::<crate::backup::Opened>();
    types.visit::<crate::fonts::FontRole>();
    types.visit::<crate::fonts::OwnFont>();
    types.visit::<crate::director::Screen>();
    types.visit::<crate::director::Cut>();
    types.visit::<crate::hue::Found>();
    types.visit::<crate::hue::HueError>();
    types.visit::<crate::hue::Room>();
    types.visit::<crate::lights_task::LightsStatus>();
    types.visit::<crate::phone_task::PhoneStatus>();
    types.visit::<crate::problem_report::ReportData>();
    types.visit::<crate::profiles::Summary>();
    types.visit::<crate::shortcuts::Registration>();
    // What the windows and the phone send.
    types.visit::<crate::lights::LightsConfig>();
    types.visit::<crate::phone::Act>();
    types.visit::<crate::sync::JumpLabel>();
    types.visit::<crate::window_menu::DriverMenu>();
}

struct Types {
    config: Config,
    seen: HashSet<TypeId>,
    /// By name, so that the order does not depend on where a type is used.
    texts: BTreeMap<String, String>,
}

impl TypeVisitor for Types {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        // Only types of our own have a path; the rest is a number, a text or a list.
        if T::output_path().is_none() || !self.seen.insert(TypeId::of::<T>()) {
            return;
        }
        let name = T::ident(&self.config);
        let docs = T::docs().unwrap_or_default();
        let text = format!("{}\nexport {}\n", tidy(&docs).trim_end(), tidy(&T::decl(&self.config)));
        assert!(self.texts.insert(name.clone(), text).is_none(), "two types are called {name}: rename one");
        T::visit_dependencies(self);
    }
}

/// Makes the text of ts-rs readable: a comment and its field below each other and indented, and a
/// short comment on one line.
fn tidy(text: &str) -> String {
    let text = text.replace("`None`", "`null`");
    let mut parts: Vec<String> = Vec::new();
    for (i, part) in text.split("/**\n").enumerate() {
        // What follows a comment starts after its end.
        let Some((comment, rest)) = part.split_once("\n */\n").filter(|_| i > 0) else {
            parts.push(part.trim_end().replacen("= { ", "= {\n  ", usize::from(text.contains("/**"))));
            continue;
        };
        let comment = comment.trim_start_matches(" *").trim_start();
        let comment =
            if comment.contains('\n') { format!("/**\n * {comment}\n */") } else { format!("/** {comment} */") };
        parts.push(format!("{comment}\n{}", rest.trim_end()));
    }
    // Without the empty part before a comment at the start.
    let mut text = parts.join("\n").trim_start().to_string();
    if text.contains(" = {") && text.contains("/**") {
        text = text.replace('\n', "\n  ").replace("= {\n    ", "= {\n  ");
        text = text.strip_suffix(", };").map(|t| format!("{t},\n}};")).unwrap_or(text);
    }
    text
}

fn typescript() -> String {
    // JSON has one kind of number, and the largest ones here (times in ms) fit in it exactly.
    let config = Config::new().with_large_int("number");
    let mut types = Types { config, seen: HashSet::new(), texts: BTreeMap::new() };
    every_type(&mut types);
    let texts: Vec<String> = types.texts.into_values().collect();
    format!("{HEAD}\n{}", texts.iter().map(|t| t.trim_start()).collect::<Vec<_>>().join("\n"))
}

#[test]
fn the_typescript_types_are_up_to_date() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(FILE);
    let new = typescript();
    if std::env::var_os("COMPANION_WRITE_TYPES").is_some() {
        std::fs::write(&path, &new).unwrap();
    }
    let known = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(known == new, "src/lib/coreTypes.ts is outdated: run `npm run types`");
}

/// ts-rs reads the names from serde, but a field that is sometimes left out must be marked twice.
#[test]
fn a_field_that_can_be_missing_is_optional_in_typescript() {
    fn look(dir: &Path) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                look(&path);
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = text.lines().map(str::trim).collect();
            for pair in lines.windows(2).filter(|pair| pair[0].starts_with("#[serde(skip_serializing_if")) {
                assert_eq!(pair[1], "#[cfg_attr(test, ts(optional))]", "below {} in {}", pair[0], path.display());
            }
        }
    }
    look(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
}
