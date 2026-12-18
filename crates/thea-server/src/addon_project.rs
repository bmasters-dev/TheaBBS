//! An add-on author's tools (M12): `addon new` starts a Rust project for an
//! add-on, `addon check` says in plain words what a board would make of
//! one, and `addon pack` makes the `.theaaddon` file to share it.

use crate::addons::stage;
use std::io::Write;
use std::path::{Path, PathBuf};
use thea_addon::{Capability, Hook, Loaded};

/// The hooks `addon new` knows, as the crate's features name them.
pub const HOOKS: [&str; 6] = [
    "window",
    "values",
    "generator",
    "form-handler",
    "events",
    "scheduled",
];

/// Where a new project takes the `theabbs-addon` crate from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sdk {
    /// The repository, at the tag of this release (`v0.12.0`).
    Tag(String),
    /// The repository's main branch: a development build's.
    Main,
    /// A copy on this computer: `addons/theabbs-addon` in a checkout.
    Path(PathBuf),
}

impl Sdk {
    /// For this build of TheaBBS, unless `THEA_ADDON_SDK` names a folder.
    pub fn here() -> Sdk {
        if let Some(p) = std::env::var_os("THEA_ADDON_SDK") {
            return Sdk::Path(PathBuf::from(p));
        }
        let version = env!("CARGO_PKG_VERSION");
        if version.contains('-') {
            Sdk::Main
        } else {
            Sdk::Tag(format!("v{version}"))
        }
    }

    fn dependency(&self, features: &str) -> String {
        const REPO: &str = "https://github.com/bmasters-dev/TheaBBS";
        match self {
            Sdk::Tag(t) => format!("{{ git = \"{REPO}\", tag = \"{t}\", features = [{features}] }}"),
            Sdk::Main => format!("{{ git = \"{REPO}\", branch = \"main\", features = [{features}] }}"),
            Sdk::Path(p) => format!(
                "{{ path = {}, features = [{features}] }}",
                toml_string(&p.display().to_string())
            ),
        }
    }
}

fn toml_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// "trivia_night" → "Trivia night".
fn title_of(name: &str) -> String {
    let words = name.replace('_', " ");
    let mut c = words.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// "trivia_night" → "TriviaNight".
fn type_of(name: &str) -> String {
    name.split('_')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// Starts a project for the add-on `name` in `dir` (which must not exist
/// yet) with these hooks (`HOOKS`; a window if none): its `Cargo.toml`,
/// `addon.toml`, a working `src/lib.rs` with a test on the pretend board,
/// and a README saying how to build, test and install it.
pub fn new_project(dir: &Path, name: &str, hooks: &[String], sdk: &Sdk) -> Result<(), String> {
    thea_addon::manifest::check_name(name)?;
    let mut hooks: Vec<&str> = hooks.iter().map(String::as_str).collect();
    if hooks.is_empty() {
        hooks.push("window");
    }
    for h in &hooks {
        if !HOOKS.contains(h) {
            return Err(format!("{h:?} is not a hook; the hooks are {}", HOOKS.join(", ")));
        }
    }
    hooks.sort_by_key(|h| HOOKS.iter().position(|x| x == h));
    hooks.dedup();
    if dir.exists() {
        return Err(format!("{} is there already: pick a new folder", dir.display()));
    }
    let has = |h: &str| hooks.contains(&h);
    let title = title_of(name);
    let ty = type_of(name);
    let features = hooks
        .iter()
        .map(|h| format!("\"{h}\""))
        .collect::<Vec<_>>()
        .join(", ");

    let cargo = format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"
publish = false

# A WebAssembly component for the board; also a plain library, so that
# `cargo test` runs it on the computer, on the pretend board.
[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
theabbs-addon = {dep}
serde = {{ version = "1", features = ["derive"] }}

[profile.release]
opt-level = "s"
lto = true
strip = true

# A project of its own, not part of a bigger workspace.
[workspace]
"#,
        dep = sdk.dependency(&features)
    );

    let mut caps = Vec::new();
    if has("window") {
        caps.push("\"ui\"");
    }
    if has("events") {
        caps.push("\"events\"");
    }
    let mut manifest = format!(
        r#"name = "{name}"
title = "{title}"
version = "0.1.0"
author = "Your name"
about = "One or two sentences the admin reads before installing it."
# What it asks the board for, beyond the log, the clock and its own notes:
# ui, users.read, users.flags, users.credits, mail.send, notify,
# screens.navigate, events. `thea-admin addon check` says if one is missing.
capabilities = [{caps}]

[settings.greeting]
kind = "text"
default = "Hello"
about = "What it says first."
"#,
        caps = caps.join(", ")
    );
    if has("values") {
        manifest.push_str(
            r#"
[values.clicks]
kind = "number"
about = "How many times its button was clicked."
"#,
        );
    }
    if has("scheduled") {
        manifest.push_str(
            r#"
[jobs.tidy]
title = "Tidy up"
about = "Runs once a day."
when = "daily at 04:00"
"#,
        );
    }

    let lib = source(name, &title, &ty, &hooks);

    let readme = format!(
        r#"# {title}

A TheaBBS add-on (`guides/addons.md` in TheaBBS says how they work).

- **Test** it on the computer, on the pretend board: `cargo test`
- **Build** it for the board: `cargo board`
  (the same as `cargo build --release --target wasm32-wasip2`)
- **Check** it: `thea-admin addon check .`
- **Install** it on a board: `thea-admin addon install .`, then `addon grant {name}`
  and `addon on {name}`
- **Share** it: `thea-admin addon pack .` makes `{name}-<version>.theaaddon`

Pictures go in `img/` and sounds in `sound/`, named in the code by their path
there: `img/cards/ace.png`, `sound/deal.ogg`.

The first build needs Rust (https://rustup.rs) and fetches what it needs from
the internet; `rust-toolchain.toml` asks for the WebAssembly target.
"#
    );

    let files: [(&str, String); 7] = [
        ("Cargo.toml", cargo),
        ("addon.toml", manifest),
        ("src/lib.rs", lib),
        ("README.md", readme),
        (
            ".cargo/config.toml",
            "# `cargo board` builds the add-on for the board.\n[alias]\nboard = \"build --release --target wasm32-wasip2\"\n".into(),
        ),
        (
            "rust-toolchain.toml",
            "[toolchain]\nchannel = \"stable\"\ntargets = [\"wasm32-wasip2\"]\n".into(),
        ),
        (".gitignore", "/target\n*.theaaddon\n".into()),
    ];
    for (path, text) in files {
        let p = dir.join(path);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(())
}

/// The new project's `src/lib.rs`: each hook does something small that
/// works, and a test drives it on the pretend board.
fn source(name: &str, title: &str, ty: &str, hooks: &[&str]) -> String {
    let has = |h: &str| hooks.contains(&h);
    let mut uses = vec!["Addon", "Settings", "export", "log"];
    let mut methods = String::new();
    let mut helpers = String::new();
    if has("window") {
        uses.extend(["Input", "Session", "Visitor", "ui"]);
        helpers.push_str(&format!(
            r#"
impl {ty} {{
    /// Draws the window for one visitor.
    fn draw(&self, session: Session, line: &str) {{
        let mut s = Screen::new("{title}", 640, 240);
        s.background("navy")
            .text((20, 20, 600, 60), line, 28, "white")
            .button((20, 140, 200, 56), "&Click", "click");
        if let Err(e) = ui::show(session, &s) {{
            log::warn(&format!("could not draw: {{e}}"));
        }}
    }}
}}
"#
        ));
        methods.push_str(
            r#"
    fn open(&mut self, visitor: &Visitor, _args: &str) -> Result<(), String> {
        self.draw(visitor.session, &format!("{}, {}!", self.greeting, visitor.name()));
        Ok(())
    }

    fn input(&mut self, session: Session, input: Input) {
        if input == Input::Click("click".into()) {
            self.clicks += 1;
            let times = match self.clicks {
                1 => "once".to_string(),
                n => format!("{n} times"),
            };
            self.draw(session, &format!("Clicked {times}."));
        }
    }
"#,
        );
    }
    if has("values") {
        uses.extend(["Value", "Visitor"]);
        methods.push_str(
            r#"
    fn value(&mut self, _visitor: &Visitor, name: &str) -> Option<Value> {
        match name {
            "clicks" => Some(Value::Number(self.clicks as i64)),
            _ => None,
        }
    }
"#,
        );
    }
    if has("generator") {
        uses.push("Visitor");
        methods.push_str(
            r#"
    fn generate(&mut self, visitor: &Visitor, _args: &str) -> Result<Items, String> {
        let mut items = Items::new();
        items.text((0, 0, 600, 40), &format!("{}, {}!", self.greeting, visitor.name()), 28, "white");
        Ok(items)
    }
"#,
        );
    }
    if has("form-handler") {
        uses.extend(["Fields", "Reply", "Visitor"]);
        methods.push_str(
            r#"
    fn submit(&mut self, _visitor: &Visitor, fields: &Fields) -> Result<Reply, String> {
        Ok(Reply::Say(format!("Thanks, {}.", fields.text("name", "friend"))))
    }
"#,
        );
    }
    if has("events") {
        uses.push("Event");
        methods.push_str(
            r#"
    fn event(&mut self, event: Event) {
        if let Event::Joined(member) = event {
            log::activity(&format!("{} joined", member.username));
        }
    }
"#,
        );
    }
    if has("scheduled") {
        methods.push_str(
            r#"
    fn job(&mut self, job: &str) -> Result<String, String> {
        Ok(format!("{job}: nothing to tidy yet"))
    }
"#,
        );
    }
    uses.sort_unstable();
    uses.dedup();
    let mut screen_uses = Vec::new();
    if has("window") {
        screen_uses.push("Screen");
    }
    if has("generator") {
        screen_uses.push("Items");
    }
    let screen_line = match screen_uses.as_slice() {
        [] => String::new(),
        [one] => format!("use theabbs_addon::screen::{one};\n"),
        more => format!("use theabbs_addon::screen::{{{}}};\n", more.join(", ")),
    };
    let test = if has("window") {
        format!(
            r#"
    #[test]
    fn says_hello_and_counts() {{
        let mut board = Board::<{ty}>::start(&[("greeting", "Howdy")]).expect("starts");
        let bob = board.member("Bob");
        let visit = board.visit(&bob);
        board.open(&visit, "").expect("opens");
        assert!(board.screen(&visit).expect("drawn").contains("Howdy, Bob!"));
        board.click(&visit, "click");
        assert!(board.screen(&visit).expect("drawn").contains("Clicked once."));
    }}
"#
        )
    } else {
        format!(
            r#"
    #[test]
    fn starts() {{
        Board::<{ty}>::start(&[("greeting", "Howdy")]).expect("starts");
    }}
"#
        )
    };
    format!(
        r#"//! {title}: a TheaBBS add-on ({name}).

{screen_line}use theabbs_addon::{{{uses}}};

/// The add-on. One serves every visitor; the board calls it one hook at a
/// time.
pub struct {ty} {{
    greeting: String,
    clicks: u64,
}}
{helpers}
impl Addon for {ty} {{
    fn init(settings: &Settings) -> Result<{ty}, String> {{
        log::info("{name} is ready");
        Ok({ty} {{
            greeting: settings.text("greeting", "Hello"),
            clicks: 0,
        }})
    }}
{methods}}}

export!({ty});

#[cfg(test)]
mod tests {{
    use super::*;
    use theabbs_addon::pretend::Board;
{test}}}
"#,
        uses = uses.join(", ")
    )
}

/// What `addon check` found.
#[derive(Debug, Default)]
pub struct Report {
    /// What it is and does, when it could be read.
    pub about: Vec<String>,
    /// What keeps a board from installing it.
    pub problems: Vec<String>,
    /// What a board would take, but the author may want to know.
    pub notes: Vec<String>,
}

/// Checks the add-on at `from` (a project, a folder or a `.theaaddon`
/// file) as `addon install` would, and says more: what it uses, what it
/// asks for and never uses, its pictures and sounds.
pub fn check(from: &Path) -> Report {
    let mut r = Report::default();
    let staging = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => {
            r.problems.push(format!("no room to check it: {e}"));
            return r;
        }
    };
    let staged = staging.path().join("addon");
    match stage(from, &staged) {
        Ok(loaded) => describe(&loaded, &staged, &mut r),
        Err(e) => r.problems.push(e),
    }
    r
}

fn describe(loaded: &Loaded, staged: &Path, r: &mut Report) {
    let m = &loaded.manifest;
    r.about
        .push(format!("{} {} ({}), by {}", m.title, m.version, m.name, m.author));
    let size: u64 = std::fs::metadata(staged.join(&m.wasm))
        .map(|x| x.len())
        .unwrap_or(0);
    r.about.push(format!("Its code: {} KB", size.div_ceil(1024)));
    let hooks: Vec<&str> = loaded.hooks.iter().map(|h| h.words()).collect();
    r.about.push(if hooks.is_empty() {
        "It has no hooks beyond starting and stopping.".into()
    } else {
        format!("It has {}.", hooks.join(", "))
    });
    let (pictures, sounds) = (count(&staged.join("img")), count(&staged.join("sound")));
    if pictures + sounds > 0 {
        r.about.push(format!("Pictures: {pictures}; sounds: {sounds}."));
    }
    for a in crate::addons::asks(m) {
        r.about.push(format!("It asks to {a}"));
    }
    if m.author.trim().is_empty() || m.author == "Your name" {
        r.notes
            .push("addon.toml: author is not filled in; admins see it.".into());
    }
    if m.about.starts_with("One or two sentences") {
        r.notes
            .push("addon.toml: about is still the example; say what it does.".into());
    }
    let mut used = loaded.uses.clone();
    if loaded.hooks.contains(&Hook::Events) {
        used.push(Capability::Events);
    }
    for c in &m.capabilities {
        if !used.contains(c) && !c.always() {
            r.notes.push(format!(
                "It asks for {c} but never uses it: the admin is asked to grant it all the same. \
                 Take it out of capabilities unless it is needed."
            ));
        }
    }
}

fn count(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| if e.path().is_dir() { count(&e.path()) } else { 1 })
        .sum()
}

/// Packs the add-on at `from` into `<name>-<version>.theaaddon` in `into`,
/// after the same check as `addon install`; says the file.
pub fn pack(from: &Path, into: &Path) -> Result<PathBuf, String> {
    let staging = tempfile::tempdir().map_err(|e| format!("no room to pack it: {e}"))?;
    let staged = staging.path().join("addon");
    let loaded = stage(from, &staged)?;
    let m = &loaded.manifest;
    let file = into.join(format!("{}-{}.{}", m.name, m.version, crate::addons::EXTENSION));
    let out = std::fs::File::create(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut zip = zip::ZipWriter::new(out);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut paths = Vec::new();
    collect(&staged, &staged, &mut paths);
    paths.sort();
    for (rel, path) in paths {
        zip.start_file(rel.as_str(), opts).map_err(|e| e.to_string())?;
        let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        zip.write_all(&data).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(file)
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(root, &p, out);
        } else if let Ok(rel) = p.strip_prefix(root) {
            out.push((rel.to_string_lossy().replace('\\', "/"), p));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(title_of("trivia_night"), "Trivia night");
        assert_eq!(type_of("trivia_night"), "TriviaNight");
        assert_eq!(type_of("cards2"), "Cards2");
    }

    #[test]
    fn refuses_bad_names_hooks_and_folders() {
        let d = tempfile::tempdir().expect("dir");
        let sdk = Sdk::Main;
        assert!(new_project(&d.path().join("a"), "Bad-Name", &[], &sdk).is_err());
        assert!(
            new_project(&d.path().join("b"), "good", &["windows".into()], &sdk)
                .expect_err("no such hook")
                .contains("the hooks are")
        );
        assert!(
            new_project(d.path(), "good", &[], &sdk).is_err(),
            "the folder is there"
        );
    }
}
