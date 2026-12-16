//! Packs every `icons/*.svg` into a GResource the programs carry inside
//! them, with `glib-compile-resources` (in Debian's `libglib2.0-dev-bin`).
//! No list to keep: adding a file to `icons/` is enough.

use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=icons");
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let mut names: Vec<String> = std::fs::read_dir("icons")
        .expect("the icons folder")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with("-symbolic.svg"))
        .collect();
    names.sort();
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gresources>\n  <gresource prefix=\"/org/theabbs/icons/scalable/actions\">\n",
    );
    for n in &names {
        xml.push_str(&format!("    <file preprocess=\"xml-stripblanks\">{n}</file>\n"));
    }
    xml.push_str("  </gresource>\n</gresources>\n");
    let spec = Path::new(&out).join("icons.gresource.xml");
    std::fs::write(&spec, xml).expect("write the resource list");
    let status = Command::new("glib-compile-resources")
        .arg("--sourcedir=icons")
        .arg(format!(
            "--target={}",
            Path::new(&out).join("icons.gresource").display()
        ))
        .arg(&spec)
        .status()
        .expect("glib-compile-resources (Debian: libglib2.0-dev-bin)");
    assert!(status.success(), "glib-compile-resources failed");
}
