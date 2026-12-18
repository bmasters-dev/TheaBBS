//! `addon new`, `addon check` and `addon pack` (M12): a new project with
//! every hook passes its own test on the pretend board, builds for the
//! board, is checked as a board would, and packs into a file a board takes.

use std::path::{Path, PathBuf};
use std::process::Command;
use thea_server::addon_project::{HOOKS, Sdk, check, new_project, pack};

/// Cargo in the project, with this toolchain's own compiler (the project's
/// rust-toolchain.toml would otherwise ask rustup for "stable").
fn cargo(project: &Path, args: &[&str]) {
    let cargo = PathBuf::from(env!("CARGO"));
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut c = Command::new(&cargo);
    c.args(args)
        .arg("--offline")
        .current_dir(project)
        .env("CARGO_TARGET_DIR", root.join("target/addons-new"))
        .env_remove("RUSTFLAGS");
    if let Some(rustc) = cargo.parent().map(|d| d.join("rustc")).filter(|r| r.is_file()) {
        c.env("RUSTC", rustc);
    }
    let status = c.status().expect("cargo");
    assert!(status.success(), "cargo {args:?} in the new project");
}

#[test]
fn a_new_addon_tests_builds_checks_and_packs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sdk = Sdk::Path(root.join("addons/theabbs-addon").canonicalize().expect("sdk"));
    let d = tempfile::tempdir().expect("dir");
    let project = d.path().join("party");
    let hooks: Vec<String> = HOOKS.iter().map(|h| h.to_string()).collect();
    new_project(&project, "party", &hooks, &sdk).expect("made");

    // Not built yet: said plainly.
    let r = check(&project);
    assert!(r.problems[0].contains("not built yet"), "{:?}", r.problems);

    cargo(&project, &["test", "--quiet"]);
    cargo(
        &project,
        &["build", "--release", "--quiet", "--target", "wasm32-wasip2"],
    );
    std::fs::copy(
        root.join("target/addons-new/wasm32-wasip2/release/party.wasm"),
        project.join("party.wasm"),
    )
    .expect("wasm");

    let r = check(&project);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    let about = r.about.join("\n");
    assert!(about.contains("Party 0.1.0 (party)"), "{about}");
    assert!(
        about.contains(
            "a window, values for screens, items for screens, a form handler, events, scheduled jobs"
        ),
        "{about}"
    );
    assert!(r.notes.iter().any(|n| n.contains("author is not filled in")));
    assert!(!r.notes.iter().any(|n| n.contains("never uses")), "{:?}", r.notes);

    let file = pack(&project, d.path()).expect("packed");
    assert_eq!(
        file.file_name().and_then(|f| f.to_str()),
        Some("party-0.1.0.theaaddon")
    );
    assert!(check(&file).problems.is_empty());
}
