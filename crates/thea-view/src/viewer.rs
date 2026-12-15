//! What `thea-view` does, without the window: loading and resolving screens,
//! history, sample values for conditions, and running a button's actions
//! locally.

use std::collections::BTreeSet;
use std::sync::Arc;
use thea_screen::Folder;
use thea_screen::check::check;
use thea_screen::package::Package;
#[cfg(test)]
use thea_screen::resolve::RKey;
use thea_screen::resolve::{Control, RItem, Resolution, decide, resolve};
use thea_screen::samples::Samples;
use thea_screen::types::{Action, Item, MenuBarEntry, MenuEntry, Screen};

/// Built-in form handlers of the sign-in steps (protocol.md §5). The viewer
/// treats each as a success and goes on to `welcome`.
const SIGN_IN_STEPS: [&str; 6] = [
    "sign_in",
    "guest",
    "new_member",
    "totp",
    "totp_setup",
    "change_password",
];

/// How deep `Include`s are followed when listing conditions and links.
const INCLUDE_DEPTH: usize = 16;

/// The screen on show.
#[derive(Debug)]
pub struct Shown {
    pub name: String,
    pub package: Arc<Package>,
    pub resolution: Resolution,
    /// The checker's findings, as `items[3].actions[1]: ...`.
    pub problems: Vec<String>,
    /// Every condition the screen and its includes use, in order of first use.
    pub conditions: Vec<String>,
    /// The flags and names those conditions use, flags first.
    pub names: Vec<String>,
    /// The placeholders the screen shows, in order.
    pub placeholders: Vec<String>,
    /// Every screen it can go to, with whether that screen exists.
    pub links: Vec<(String, bool)>,
}

/// A box the viewer shows on top of the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    Message(String),
    Confirm {
        text: String,
        yes: Vec<Action>,
        no: Vec<Action>,
    },
}

#[derive(Debug)]
pub struct Viewer {
    pub folder: Folder,
    pub home: String,
    /// Where a screen's `Home` action goes.
    board_home: String,
    history: Vec<String>,
    pos: usize,
    /// Sample values, kept across screens and reloads.
    pub samples: Samples,
    /// What the last actions would have done on a real board, newest last.
    pub notes: Vec<String>,
    pub shown: Result<Shown, (String, String)>,
    /// `Select` actions for the window to apply: (control, on).
    pub selects: Vec<(u32, bool)>,
    pub dialog: Option<Dialog>,
    /// Goes up whenever the picture may have changed.
    pub generation: u64,
    /// Goes up on every move to another screen (not on reload), for transitions.
    pub moves: u64,
}

impl Viewer {
    pub fn new(folder: Folder, start: &str) -> Viewer {
        // A screen's `Home` goes to the board's home screen: `main`, as in
        // a new board's thea-server.toml, when the folder has one (the
        // welcome screen's Continue). The viewer's own Home button goes
        // back to where the viewer started.
        let board_home = if folder.screens().iter().any(|n| n == "main") {
            "main".to_string()
        } else {
            start.to_string()
        };
        let mut v = Viewer {
            folder,
            home: start.to_string(),
            board_home,
            history: vec![start.to_string()],
            pos: 0,
            samples: Samples::default(),
            notes: Vec::new(),
            shown: Err((start.to_string(), String::new())),
            selects: Vec::new(),
            dialog: None,
            generation: 0,
            moves: 0,
        };
        v.show(start);
        v
    }

    /// The name of the screen on show (or that failed to load).
    pub fn name(&self) -> &str {
        match &self.shown {
            Ok(s) => &s.name,
            Err((name, _)) => name,
        }
    }

    pub fn can_go_back(&self) -> bool {
        self.pos > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.pos + 1 < self.history.len()
    }

    /// Loads and resolves `name` with the current samples.
    fn show(&mut self, name: &str) {
        self.generation += 1;
        self.shown = match self.folder.load(name) {
            Err(e) => Err((name.to_string(), e)),
            Ok(package) => {
                let mut conditions = Vec::new();
                let mut links = Vec::new();
                let mut seen = BTreeSet::new();
                self.walk(&package.screen, &mut conditions, &mut links, &mut seen, 0);
                let mut names = Vec::new();
                for c in &conditions {
                    if let Ok(tree) = thea_expr::parse::parse(c) {
                        let (flags, values) = (tree.flags(), tree.names());
                        for n in flags.into_iter().chain(values) {
                            if !names.contains(&n) {
                                names.push(n);
                            }
                        }
                    }
                }
                // Flags first, then values, each in order of first use.
                names.sort_by_key(|n| n.contains('.'));
                for n in &names {
                    self.samples.know(n);
                }
                self.samples.take_asked();
                let resolution = resolve(name, &package, &self.samples, &self.folder);
                let placeholders = self.samples.take_asked();
                for n in &placeholders {
                    self.samples.know(n);
                }
                let problems = check(name, &package, &self.folder)
                    .into_iter()
                    .map(|p| p.to_string())
                    .collect();
                let links = links
                    .into_iter()
                    .map(|l: String| {
                        let exists = self.folder.load(&l).is_ok();
                        (l, exists)
                    })
                    .collect();
                Ok(Shown {
                    name: name.to_string(),
                    package,
                    resolution,
                    problems,
                    conditions,
                    names,
                    placeholders,
                    links,
                })
            }
        };
    }

    /// Reads the files again and redraws, keeping history, samples and typed text.
    pub fn reload(&mut self) {
        self.folder.forget();
        let name = self.name().to_string();
        self.show(&name);
    }

    /// Redraws after a flag or true-or-false sample changed.
    pub fn set_tick(&mut self, name: &str, on: bool) {
        self.samples.ticks.insert(name.to_string(), on);
        self.redraw();
    }

    /// Redraws after a typed sample changed.
    pub fn set_sample(&mut self, name: &str, text: &str) {
        self.samples.text.insert(name.to_string(), text.to_string());
        self.redraw();
    }

    /// Shows or hides sample values in placeholders.
    pub fn show_samples(&mut self, on: bool) {
        self.samples.show = on;
        self.redraw();
    }

    fn redraw(&mut self) {
        let name = self.name().to_string();
        self.show(&name);
    }

    /// Goes to a screen, adding it to the history.
    pub fn goto(&mut self, name: &str) {
        let name = thea_screen::names::modern_screen(name);
        self.history.truncate(self.pos + 1);
        self.history.push(name.to_string());
        self.pos = self.history.len() - 1;
        self.moved();
    }

    pub fn back(&mut self) {
        if self.can_go_back() {
            self.pos -= 1;
            self.moved();
        }
    }

    pub fn forward(&mut self) {
        if self.can_go_forward() {
            self.pos += 1;
            self.moved();
        }
    }

    pub fn go_home(&mut self) {
        let home = self.home.clone();
        self.goto(&home);
    }

    fn moved(&mut self) {
        self.selects.clear();
        self.dialog = None;
        self.moves += 1;
        let name = self.history[self.pos].clone();
        self.show(&name);
    }

    /// Presses a control: runs a button's or menu item's actions.
    pub fn press(&mut self, control: u32) {
        let Ok(shown) = &self.shown else { return };
        match shown.resolution.controls.get(control as usize) {
            Some(Control::Button { actions } | Control::MenuItem { actions }) => {
                let actions = actions.clone();
                self.run(&actions);
            }
            // Fields are handled by the window.
            Some(Control::Field { .. }) | None => {}
        }
    }

    /// The button a key presses: one with that key, else one with `AnyKey`.
    /// (The window uses the view's own; the tests use this.)
    #[cfg(test)]
    pub fn key_target(&self, key: &str) -> Option<u32> {
        let Ok(shown) = &self.shown else { return None };
        let mut any = None;
        for item in &shown.resolution.screen.items {
            if let RItem::Button {
                control,
                key: Some(k),
                ..
            } = item
            {
                match k {
                    RKey::Key(name) if name.eq_ignore_ascii_case(key) => return Some(*control),
                    RKey::Any if any.is_none() => any = Some(*control),
                    _ => {}
                }
            }
        }
        any
    }

    /// Answers the dialog on show.
    pub fn answer(&mut self, yes: bool) {
        if let Some(Dialog::Confirm { yes: y, no, .. }) = self.dialog.take() {
            self.run(if yes { &y } else { &no });
        }
        self.generation += 1;
    }

    fn note(&mut self, text: String) {
        self.notes.push(text);
        if self.notes.len() > 200 {
            self.notes.remove(0);
        }
    }

    /// Runs actions in order, as the server would, as far as a viewer can.
    pub fn run(&mut self, actions: &[Action]) {
        for a in actions {
            match a {
                Action::Goto(name) => return self.goto(name),
                Action::Back => return self.back(),
                Action::Forward => return self.forward(),
                Action::Home => {
                    let home = self.board_home.clone();
                    return self.goto(&home);
                }
                Action::If {
                    when,
                    then,
                    otherwise,
                } => {
                    let (holds, error) = decide(when, &self.samples);
                    if let Some(e) = error {
                        self.note(e);
                    }
                    let branch = if holds { then } else { otherwise };
                    let branch = branch.clone();
                    self.run(&branch);
                }
                Action::Message(text) => {
                    self.dialog = Some(Dialog::Message(text.clone()));
                    self.generation += 1;
                }
                Action::Confirm { text, yes, no } => {
                    self.dialog = Some(Dialog::Confirm {
                        text: text.clone(),
                        yes: yes.clone(),
                        no: no.clone(),
                    });
                    self.generation += 1;
                    return;
                }
                Action::SetFlag(f) | Action::ClearFlag(f) | Action::ToggleFlag(f) => {
                    let v = self.samples.ticks.entry(f.to_ascii_lowercase()).or_insert(false);
                    *v = match a {
                        Action::SetFlag(_) => true,
                        Action::ClearFlag(_) => false,
                        _ => !*v,
                    };
                    self.note(format!("{} flag {f}", verb(a)));
                    self.redraw();
                }
                Action::Select { id, on } => {
                    if let Some(c) = self.control_of(id) {
                        self.selects.push((c, *on));
                    }
                }
                Action::SetText { id, text } => {
                    if let Ok(shown) = &mut self.shown
                        && let Some(&i) = shown.resolution.ids.get(id)
                        && let Some(RItem::Text { text: t, .. }) = shown.resolution.screen.items.get_mut(i)
                    {
                        *t = text.clone();
                        self.generation += 1;
                    }
                }
                Action::Submit { to } if SIGN_IN_STEPS.contains(&thea_screen::names::modern_handler(to)) => {
                    let to = thea_screen::names::modern_handler(to);
                    // Stand in for the built-in handler: the step succeeds.
                    self.note(format!("would send the form to {to}: the viewer logs you in"));
                    if to == "new_member" {
                        self.samples.ticks.insert("session.new_member".into(), true);
                    }
                    if to == "guest" {
                        self.samples.ticks.insert("session.guest".into(), true);
                    }
                    return self.goto("welcome");
                }
                other => self.note(describe(other)),
            }
        }
    }

    fn control_of(&self, id: &str) -> Option<u32> {
        let shown = self.shown.as_ref().ok()?;
        let i = *shown.resolution.ids.get(id)?;
        match shown.resolution.screen.items.get(i)? {
            RItem::Button { control, .. } | RItem::Field { control, .. } => Some(*control),
            _ => None,
        }
    }

    /// Collects conditions and `Goto` targets, following includes.
    fn walk(
        &self,
        screen: &Screen,
        conds: &mut Vec<String>,
        links: &mut Vec<String>,
        seen: &mut BTreeSet<String>,
        depth: usize,
    ) {
        for m in &screen.menus {
            bar(m, conds, links);
        }
        for t in &screen.timers {
            acts(&t.actions, conds, links);
        }
        self.items(&screen.items, conds, links, seen, depth);
    }

    fn items(
        &self,
        items: &[Item],
        conds: &mut Vec<String>,
        links: &mut Vec<String>,
        seen: &mut BTreeSet<String>,
        depth: usize,
    ) {
        for item in items {
            match item {
                Item::If {
                    when,
                    then,
                    otherwise,
                } => {
                    add(conds, when);
                    self.items(then, conds, links, seen, depth);
                    self.items(otherwise, conds, links, seen, depth);
                }
                Item::Include(name) => {
                    if depth < INCLUDE_DEPTH
                        && seen.insert(name.clone())
                        && let Ok(p) = self.folder.load(name)
                    {
                        self.walk(&p.screen, conds, links, seen, depth + 1);
                    }
                }
                Item::Button { actions, .. } => acts(actions, conds, links),
                _ => {}
            }
        }
    }
}

fn add(list: &mut Vec<String>, s: &str) {
    let s = s.trim();
    if !s.is_empty() && !list.iter().any(|x| x == s) {
        list.push(s.to_string());
    }
}

fn bar(m: &MenuBarEntry, conds: &mut Vec<String>, links: &mut Vec<String>) {
    match m {
        MenuBarEntry::Menu { items, .. } => items.iter().for_each(|e| menu(e, conds, links)),
        MenuBarEntry::If {
            when,
            then,
            otherwise,
        } => {
            add(conds, when);
            then.iter().chain(otherwise).for_each(|e| bar(e, conds, links));
        }
    }
}

fn menu(m: &MenuEntry, conds: &mut Vec<String>, links: &mut Vec<String>) {
    match m {
        MenuEntry::Item { actions, .. } => acts(actions, conds, links),
        MenuEntry::Separator => {}
        MenuEntry::Submenu { items, .. } => items.iter().for_each(|e| menu(e, conds, links)),
        MenuEntry::If {
            when,
            then,
            otherwise,
        } => {
            add(conds, when);
            then.iter().chain(otherwise).for_each(|e| menu(e, conds, links));
        }
    }
}

fn acts(actions: &[Action], conds: &mut Vec<String>, links: &mut Vec<String>) {
    for a in actions {
        match a {
            Action::Goto(n) => add(links, n),
            Action::If {
                when,
                then,
                otherwise,
            } => {
                add(conds, when);
                acts(then, conds, links);
                acts(otherwise, conds, links);
            }
            Action::Confirm { yes, no, .. } => {
                acts(yes, conds, links);
                acts(no, conds, links);
            }
            Action::Purchase { then, .. } => acts(then, conds, links),
            _ => {}
        }
    }
}

fn verb(a: &Action) -> &'static str {
    match a {
        Action::SetFlag(_) => "would set",
        Action::ClearFlag(_) => "would clear",
        _ => "would toggle",
    }
}

/// What an action would do on a real board, for the notes list.
pub fn describe(a: &Action) -> String {
    match a {
        Action::OpenForums { title, .. } => format!("would open forums: {title}"),
        Action::OpenLibraries { title, .. } => format!("would open file libraries: {title}"),
        Action::Document { title, .. } => format!("would show the document: {title}"),
        Action::Mail => "would open mail".into(),
        Action::WriteMail(to) => format!("would start a letter to {to}"),
        Action::WhosOnline => "would show who's online".into(),
        Action::ChatWithAdmin | Action::ChatWithMember => "would send a chat request".into(),
        Action::Chat(room) => format!("would join chat room {room}"),
        Action::Download(f) => format!("would download {f}"),
        Action::Preview(f) => format!("would preview {f}"),
        Action::Upload(to) => format!("would upload to {to}"),
        Action::Plugin { name, args } if args.is_empty() => format!("would start the add-on {name}"),
        Action::Plugin { name, args } => format!("would start the add-on {name} ({args})"),
        Action::Purchase { item, price, .. } => format!("would offer {item} for {price} points"),
        Action::ApplyTemplate { id, .. } => format!("would apply the template {id}"),
        Action::PlaySound(s) => format!("would play {s}"),
        Action::Submit { to } => format!("would send the form to {to}"),
        Action::Callback(name) => format!("would call back the add-on: {name}"),
        Action::SignOut => "would sign out".into(),
        Action::Repaint => "would repaint".into(),
        other => format!("would run {other:?}"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::path::Path;

    fn screen(root: &Path, name: &str, ron: &str) {
        let dir = root.join(format!("{name}.screen"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("screen.ron"), ron).unwrap();
    }

    fn board() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        screen(
            d.path(),
            "welcome",
            r##"Screen(format: 1, background: Solid("navy"), transition: Fade, items: [
                Text(id: "hello", rect: (0, 0, 400, 40), text: "Hello {user.username}", font: Font(face: "sans", size: (0, 20)), color: "white"),
                If(when: "session.new_member", then: [
                    Button(id: "new", rect: (0, 100, 200, 50), style: Raised(caption: "&New member"), actions: [Goto("newuser")]),
                ]),
                Button(id: "go", rect: (0, 200, 200, 50), style: Raised(caption: "&Go on"), actions: [
                    If(when: "vip", then: [Goto("sysop/console")], else: [Goto("main")]),
                ]),
                Button(rect: (0, 300, 200, 50), style: Hotspot, key: Some(Key("F2")), actions: [
                    OpenForums(conference: "main", title: "General"), SetText(id: "hello", text: "Bye"), SetFlag("vip"),
                ]),
                Button(rect: (0, 400, 200, 50), style: Hotspot, actions: [Confirm(text: "Sure?", yes: [Goto("main")])]),
            ])"##,
        );
        screen(
            d.path(),
            "main",
            r##"Screen(format: 1, background: Solid("black"), items: [
            Button(rect: (0, 0, 10, 10), style: Hotspot, actions: [Back]),
        ])"##,
        );
        screen(
            d.path(),
            "sysop/console",
            r##"Screen(format: 1, background: Solid("black"))"##,
        );
        d
    }

    fn text_of(v: &Viewer) -> String {
        let s = v.shown.as_ref().unwrap();
        match &s.resolution.screen.items[0] {
            RItem::Text { text, .. } => text.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn lists_screens_conditions_and_links() {
        let d = board();
        let v = Viewer::new(Folder::new(d.path()), "welcome");
        assert_eq!(v.folder.screens(), ["main", "sysop/console", "welcome"]);
        let s = v.shown.as_ref().unwrap();
        assert_eq!(s.conditions, ["session.new_member", "vip"]);
        assert_eq!(s.names, ["vip", "session.new_member"], "flags first");
        assert_eq!(s.placeholders, ["user.username"]);
        assert_eq!(
            s.links,
            [
                ("newuser".to_string(), false),
                ("sysop/console".into(), true),
                ("main".into(), true)
            ]
        );
        assert_eq!(
            text_of(&v),
            "Hello {user.username}",
            "placeholders show as their names"
        );
        // new member does not exist: the checker says so.
        assert!(
            s.problems.iter().any(|p| p.contains("newuser")),
            "{:?}",
            s.problems
        );
    }

    #[test]
    fn ticks_change_the_screen_and_the_actions() {
        let d = board();
        let mut v = Viewer::new(Folder::new(d.path()), "welcome");
        assert_eq!(v.shown.as_ref().unwrap().resolution.controls.len(), 3);
        v.set_tick("session.new_member", true);
        assert_eq!(v.shown.as_ref().unwrap().resolution.controls.len(), 4);

        let go = v.key_target("G").unwrap();
        v.press(go);
        assert_eq!(v.name(), "main");
        v.back();
        assert_eq!(v.name(), "welcome");
        v.set_tick("vip", true);
        let go = v.key_target("G").unwrap();
        v.press(go);
        assert_eq!(v.name(), "sysop/console");
        v.back();
        v.forward();
        assert_eq!(v.name(), "sysop/console");
        v.go_home();
        assert_eq!(v.name(), "welcome");
        assert_eq!(v.moves, 6);
    }

    #[test]
    fn other_actions_become_notes_and_local_changes() {
        let d = board();
        let mut v = Viewer::new(Folder::new(d.path()), "welcome");
        let f2 = v.key_target("f2").unwrap();
        v.press(f2);
        assert_eq!(v.notes, ["would open forums: General", "would set flag vip"]);
        assert_eq!(
            text_of(&v),
            "Hello {user.username}",
            "SetFlag redrew the screen from the file"
        );
        assert!(v.samples.ticks["vip"]);

        // Confirm waits for an answer.
        let c = v.shown.as_ref().unwrap().resolution.controls.len() as u32 - 1;
        v.press(c);
        assert!(matches!(v.dialog, Some(Dialog::Confirm { .. })));
        v.answer(true);
        assert_eq!(v.name(), "main");
    }

    #[test]
    fn typed_samples_decide_conditions_and_fill_placeholders() {
        let d = board();
        screen(
            d.path(),
            "t",
            r##"Screen(format: 1, background: Solid("black"), items: [
            Text(rect: (0, 0, 9, 9), text: "{bbs.users:count(member)}", font: Font(face: "sans", size: (0, 9)), color: "white"),
            If(when: "user.visits > 50 and date.weekday in [\"sat\", \"sun\"]", then: [
                Button(rect: (0, 0, 9, 9), style: Hotspot, actions: []),
            ]),
        ])"##,
        );
        let mut v = Viewer::new(Folder::new(d.path()), "t");
        let s = v.shown.as_ref().unwrap();
        assert_eq!(s.names, ["user.visits", "date.weekday"]);
        assert_eq!(s.resolution.controls.len(), 0, "17 calls on a Wednesday");
        v.set_sample("user.visits", "51");
        v.set_sample("date.weekday", "Sun");
        assert_eq!(v.shown.as_ref().unwrap().resolution.controls.len(), 1);
        assert_eq!(text_of(&v), "{bbs.users:count(member)}");
        v.show_samples(true);
        assert_eq!(text_of(&v), "128 members");
        v.set_sample("bbs.users", "1");
        assert_eq!(text_of(&v), "1 member");
    }

    #[test]
    fn set_text_changes_only_the_picture() {
        let d = board();
        screen(
            d.path(),
            "t",
            r##"Screen(format: 1, background: Solid("black"), items: [
            Text(id: "hello", rect: (0, 0, 9, 9), text: "Hi", font: Font(face: "sans", size: (0, 9)), color: "white"),
            Button(rect: (0, 0, 9, 9), style: Hotspot, key: Some(Key("X")), actions: [SetText(id: "hello", text: "Bye")]),
        ])"##,
        );
        let mut v = Viewer::new(Folder::new(d.path()), "t");
        let x = v.key_target("x").unwrap();
        v.press(x);
        assert_eq!(text_of(&v), "Bye");
        v.reload();
        assert_eq!(text_of(&v), "Hi");
    }

    #[test]
    fn missing_and_broken_screens_are_reported() {
        let d = board();
        screen(
            d.path(),
            "broken",
            "Screen(format: 1, background: Solid(\"black\"), items: [ Rect(color: 1) ])",
        );
        let mut v = Viewer::new(Folder::new(d.path()), "nowhere");
        assert!(v.shown.as_ref().unwrap_err().1.contains("not found"));
        v.goto("broken");
        let err = &v.shown.as_ref().unwrap_err().1;
        assert!(err.contains("broken.screen:1:"), "{err}");
        v.goto("../etc/passwd");
        assert!(
            v.shown
                .as_ref()
                .unwrap_err()
                .1
                .contains("not a valid screen name")
        );
    }

    #[test]
    fn saving_a_file_changes_the_fingerprint() {
        let d = board();
        let f = Folder::new(d.path());
        let before = f.fingerprint();
        screen(
            d.path(),
            "extra",
            r##"Screen(format: 1, background: Solid("black"))"##,
        );
        assert_ne!(f.fingerprint(), before);
    }
}

#[cfg(test)]
mod starter {
    #![allow(clippy::unwrap_used)]
    //! The starter board (docs/plan-m0-m1.md §1.4) must load, check clean and
    //! link only to screens that exist. Set THEABBS_DUMP_DIR to also write a
    //! picture of each screen there.
    use super::*;
    use std::path::Path;
    use thea_render::Renderer;
    use thea_render::fonts::Fonts;

    const REQUIRED: [&str; 8] = [
        "sign_in",
        "new_member",
        "totp",
        "totp_setup",
        "change_password",
        "out_of_time",
        "missing",
        "error",
    ];

    #[test]
    fn starter_board_is_complete_and_clean() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../starter/screens");
        let folder = Folder::new(&root);
        let names = folder.screens();
        for r in REQUIRED {
            assert!(names.iter().any(|n| n == r), "required screen {r} is missing");
        }
        let dump = std::env::var_os("THEABBS_DUMP_DIR").map(std::path::PathBuf::from);
        let mut renderer = dump.as_ref().map(|_| Renderer::new(Fonts::bundled().unwrap()));
        for name in names.iter().filter(|n| !n.starts_with("parts/")) {
            let v = Viewer::new(Folder::new(&root), name);
            let shown = v.shown.as_ref().unwrap_or_else(|(_, e)| panic!("{name}: {e}"));
            assert!(shown.problems.is_empty(), "{name}: {:#?}", shown.problems);
            let other: Vec<_> = shown
                .resolution
                .warnings
                .iter()
                .filter(|w| !w.starts_with("unknown placeholder"))
                .collect();
            assert!(other.is_empty(), "{name}: {other:#?}");
            for (link, exists) in &shown.links {
                assert!(exists, "{name} links to missing screen {link}");
            }
            if let (Some(dir), Some(r)) = (&dump, renderer.as_mut()) {
                let res = &shown.resolution;
                let frame = r
                    .render(
                        &res.screen,
                        &res.assets,
                        (1920, 1080),
                        &thea_render::UiState::default(),
                    )
                    .unwrap();
                let file = dir.join(format!("{}.png", name.replace('/', "_")));
                frame.pixmap.save_png(file).unwrap();
            }
        }
    }
}

#[cfg(test)]
mod sign_in_steps {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::path::Path;

    #[test]
    fn the_starter_board_clicks_through_from_sign_in_to_sign_out() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../starter/screens");
        let mut v = Viewer::new(Folder::new(&root), "sign_in");
        let press = |v: &mut Viewer, key: &str| {
            let c = v
                .key_target(key)
                .unwrap_or_else(|| panic!("no {key} on {}", v.name()));
            v.press(c);
        };
        press(&mut v, "N");
        assert_eq!(v.name(), "new_member");
        press(&mut v, "J");
        assert_eq!(v.name(), "welcome");
        assert!(v.samples.ticks["session.new_member"]);
        press(&mut v, "C");
        assert_eq!(v.name(), "main");
        // A new member waits for approval: Files, Mail and Chat are closed.
        assert!(v.key_target("I").is_none(), "Files is closed before approval");
        v.set_tick("user.approved", true);
        for (key, screen) in [
            ("F", "forums"),
            ("I", "files"),
            ("M", "mail"),
            ("C", "chat"),
            ("W", "whos_online"),
        ] {
            press(&mut v, key);
            assert_eq!(v.name(), screen);
            press(&mut v, "F2");
            assert_eq!(v.name(), "main");
        }
        press(&mut v, "F10");
        assert_eq!(v.name(), "sign_out");
        press(&mut v, "S");
        assert_eq!(v.notes.last().unwrap(), "would sign out");
    }
}
