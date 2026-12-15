//! Screens checked against the board they run on (the guide test's A20):
//! besides what [`thea_screen::check`] finds in a screen alone, the
//! templates, chat rooms, documents, libraries, forums, flags and
//! profile fields it names must exist, and flags and templates a button
//! changes must be ones screens may change. thea-conf shows the result; the running
//! board writes it to its log when the screens change.

use crate::config::Config;
use std::collections::BTreeSet;
use thea_screen::check::{Board, Named, check};
use thea_screen::folder::Folder;
use thea_screen::package::Package;
use thea_screen::types::Screen;
use thea_store::Store;

/// What the board has, read once for a whole check.
#[derive(Debug, Default, Clone)]
pub struct Known {
    /// Lower case: the board finds these whatever their case.
    templates: BTreeSet<String>,
    /// Templates screens may apply.
    screen_templates: BTreeSet<String>,
    /// Flags defined, and those screens may set.
    flags: BTreeSet<String>,
    screen_flags: BTreeSet<String>,
    rooms: BTreeSet<String>,
    libraries: BTreeSet<String>,
    forums: BTreeSet<String>,
    fields: BTreeSet<String>,
    /// As `Document(...)` takes them.
    documents: Vec<String>,
    /// Installed add-ons, and the values and functions they declare.
    addons: BTreeSet<String>,
    declared: thea_expr::Declared,
}

impl Known {
    /// Reads it all from the board. What can't be read is left empty and
    /// then not checked, rather than reported as missing.
    pub async fn read(store: &Store, config: &Config) -> Option<Known> {
        let lower = |v: Vec<String>| v.into_iter().map(|n| n.to_lowercase()).collect();
        // An add-on whose manifest can't be read counts as installed,
        // declaring nothing.
        let installed: Vec<thea_addon::Manifest> = store
            .addons()
            .await
            .ok()?
            .into_iter()
            .map(|r| {
                crate::addons::manifest(config, &r.name).unwrap_or_else(|_| thea_addon::Manifest {
                    name: r.name.clone(),
                    title: r.name,
                    version: String::new(),
                    author: String::new(),
                    about: String::new(),
                    capabilities: Vec::new(),
                    wasm: String::new(),
                    settings: Vec::new(),
                    values: Vec::new(),
                    functions: Vec::new(),
                    jobs: Vec::new(),
                    flags: Vec::new(),
                })
            })
            .collect();
        let templates = store.templates().await.ok()?;
        let flags = store.flag_definitions().await.ok()?;
        Some(Known {
            screen_templates: lower(
                templates
                    .iter()
                    .filter(|t| t.screen_applicable)
                    .map(|t| t.name.clone())
                    .collect(),
            ),
            templates: lower(templates.into_iter().map(|t| t.name).collect()),
            screen_flags: flags
                .iter()
                .filter(|f| f.screen_settable)
                .map(|f| f.name.clone())
                .collect(),
            flags: flags.into_iter().map(|f| f.name).collect(),
            rooms: lower(store.rooms().await.ok()?.into_iter().map(|r| r.name).collect()),
            libraries: lower(
                store
                    .libraries(None)
                    .await
                    .ok()?
                    .into_iter()
                    .map(|l| l.name)
                    .collect(),
            ),
            forums: lower(store.forums().await.ok()?.into_iter().map(|c| c.name).collect()),
            fields: store
                .profile_fields()
                .await
                .ok()?
                .into_iter()
                .map(|f| f.key)
                .collect(),
            documents: crate::documents::all(&config.path(&config.paths.documents)).await,
            addons: installed.iter().map(|m| m.name.clone()).collect(),
            declared: {
                let mut d = thea_expr::Declared::default();
                for m in &installed {
                    m.declare(&mut d);
                }
                d
            },
        })
    }
}

/// A screens folder on a board.
struct OnBoard<'a> {
    folder: &'a Folder,
    known: &'a Known,
}

impl Board for OnBoard<'_> {
    fn screen_exists(&self, name: &str) -> bool {
        self.folder.screen_exists(name)
    }

    fn load_screen(&self, name: &str) -> Option<Screen> {
        self.folder.load_screen(name)
    }

    fn shared_asset_exists(&self, path: &str) -> bool {
        self.folder.shared_asset_exists(path)
    }

    fn schema(&self) -> &dyn thea_expr::Schema {
        &self.known.declared
    }

    fn known(&self, kind: Named, name: &str) -> Option<bool> {
        let k = self.known;
        let lower = name.to_lowercase();
        Some(match kind {
            Named::Template => k.templates.contains(&lower),
            Named::Room => k.rooms.contains(&lower),
            Named::Library => k.libraries.contains(&lower),
            Named::Forum => k.forums.contains(&lower),
            Named::Field => k.fields.contains(name),
            Named::AddOn => k.addons.contains(name),
            Named::Flag => k.flags.contains(name),
            Named::ScreenFlag => k.screen_flags.contains(name),
            Named::ScreenTemplate => k.screen_templates.contains(&lower),
            // A folder's name picks one of the documents in it.
            Named::Document => {
                let folder = format!("{}/", name.trim_matches('/'));
                k.documents.iter().any(|d| d == name || d.starts_with(&folder))
            }
        })
    }
}

/// One screen and its problems: empty when it checks clean; a screen that
/// does not load has that as its one problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub name: String,
    pub problems: Vec<String>,
}

/// One screen of `folder`, checked as [`check_all`] checks each.
pub fn check_one(folder: &Folder, name: &str, known: Option<&Known>) -> Checked {
    let problems = match folder.load(name) {
        Ok(pkg) => {
            let found = match known {
                Some(known) => check(name, &pkg, &OnBoard { folder, known }),
                None => check(name, &pkg, folder),
            };
            found.into_iter().map(|p| p.to_string()).collect()
        }
        Err(e) => vec![e],
    };
    Checked {
        name: name.to_string(),
        problems,
    }
}

/// A screen not yet in `folder` (a draft about to be published), checked
/// as if it were there as `name`.
pub fn check_draft(folder: &Folder, name: &str, pkg: &Package, known: Option<&Known>) -> Vec<String> {
    let found = match known {
        Some(known) => check(name, pkg, &OnBoard { folder, known }),
        None => check(name, pkg, folder),
    };
    found.into_iter().map(|p| p.to_string()).collect()
}

/// Every screen in `folder`, checked against the board; without `known`,
/// only what a screen shows alone.
pub fn check_all(folder: &Folder, known: Option<&Known>) -> Vec<Checked> {
    folder
        .screens()
        .into_iter()
        .map(|name| check_one(folder, &name, known))
        .collect()
}
