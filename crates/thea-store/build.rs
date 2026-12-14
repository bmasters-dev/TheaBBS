//! Rebuilds when a migration is added or changed: `sqlx::migrate!` embeds
//! the folder at compile time, and cargo does not watch it otherwise.

fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
