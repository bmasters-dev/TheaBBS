//! Check for updates and update, from the apps (D-114).
//!
//! **Check for updates…** asks GitHub for TheaBBS's releases, only when
//! clicked. A newer one's `.deb`s for the packages this computer has are
//! downloaded, checked against the SHA-256 GitHub lists for each, and
//! installed with PackageKit (the system's own installer, as Discover uses),
//! which asks for the computer's password. Without PackageKit, `pkexec
//! apt-get` does it; without that, the dialog gives the command to type.
//! Nothing runs in the background and nothing is installed unasked.

pub mod whats_new;

mod install;
mod ui;

pub use ui::check_for_updates;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use whats_new::Version;

/// Where the releases are listed.
pub const RELEASES_API: &str = "https://api.github.com/repos/bmasters-dev/TheaBBS/releases?per_page=20";

/// The releases page, for people who install by hand.
pub const RELEASES_PAGE: &str = "https://github.com/bmasters-dev/TheaBBS/releases";

/// What **Check for updates** says on a walled-garden board (D-84).
pub const WALLED_GARDEN: &str = "This board is a walled garden, so TheaBBS doesn't connect out from \
     it, updates included. To update, download the new version's packages on another computer \
     and install them here by hand.";

/// The packages TheaBBS comes as.
pub const PACKAGES: [&str; 2] = ["theabbs", "theabbs-terminal"];

/// Set to another address that lists releases as GitHub does, to try
/// updates against a test copy (never set by TheaBBS itself).
const FROM: &str = "THEA_UPDATE_FROM";

/// The largest release list read.
const MAX_LIST: u64 = 8 * 1024 * 1024;

/// This program's version.
pub fn running() -> Option<Version> {
    Version::parse(env!("CARGO_PKG_VERSION"))
}

/// A release newer than what's installed, with the packages to install.
#[derive(Debug, Clone)]
pub struct Release {
    pub version: Version,
    /// Its changelog section, as the release page has it.
    pub notes: String,
    /// One per package this computer has; empty for a computer that has
    /// TheaBBS from elsewhere (the source folder, the tarball).
    pub debs: Vec<Deb>,
}

impl Release {
    /// The bytes to download.
    pub fn size(&self) -> u64 {
        self.debs.iter().map(|d| d.size).sum()
    }
}

/// One package file of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deb {
    pub package: String,
    /// The file's name, as `theabbs_0.11.2_amd64.deb`.
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

/// Where `theabbs-setup --undo-update` keeps the version it undid away.
const UNDONE: &str = "/etc/apt/preferences.d/theabbs-undo";

/// The TheaBBS packages on this computer, and its architecture.
#[derive(Debug, Clone, Default)]
pub struct Installed {
    pub packages: Vec<(String, Version)>,
    pub arch: String,
    /// Versions an undo took away because they couldn't open the board:
    /// not offered again.
    pub undone: Vec<Version>,
}

impl Installed {
    /// What dpkg says.
    pub fn now() -> Installed {
        let out = |args: &[&str]| {
            Command::new(args[0])
                .args(&args[1..])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        };
        let arch = out(&["dpkg", "--print-architecture"]).unwrap_or_default();
        let packages = PACKAGES
            .iter()
            .filter_map(|p| {
                let line = out(&["dpkg-query", "-W", "-f", "${db:Status-Status} ${Version}", p])?;
                let version = line.strip_prefix("installed ")?;
                Some((p.to_string(), Version::parse(version)?))
            })
            .collect();
        let undone = std::fs::read_to_string(UNDONE)
            .map(|t| undone(&t))
            .unwrap_or_default();
        Installed {
            packages,
            arch,
            undone,
        }
    }

    /// The newest version installed, if TheaBBS is installed as packages.
    pub fn newest(&self) -> Option<&Version> {
        self.packages.iter().map(|(_, v)| v).max()
    }
}

/// The versions an apt preferences file pins away (`Pin: version 0.9.0`).
fn undone(prefs: &str) -> Vec<Version> {
    prefs
        .lines()
        .filter_map(|l| l.trim().strip_prefix("Pin: version "))
        .filter_map(Version::parse)
        .collect()
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

/// The newest release in GitHub's `list` newer than `current`, with the
/// `.deb`s of what `installed` has. A release missing one of them, or its
/// checksum, is passed over (0.7.0 came only as a tarball). Pre-releases
/// count while TheaBBS is before 1.0, when every release is one.
pub fn newest(list: &str, current: &Version, installed: &Installed) -> Result<Option<Release>, String> {
    let list: Vec<GhRelease> =
        serde_json::from_str(list).map_err(|e| format!("GitHub's answer made no sense: {e}"))?;
    let one = Version::parse("1.0.0");
    let early = one.as_ref().is_some_and(|one| current < one);
    let mut best: Option<Release> = None;
    for r in list {
        if r.draft || (r.prerelease && !early) {
            continue;
        }
        let Some(version) = Version::parse(&r.tag_name) else {
            continue;
        };
        if version <= *current
            || version.is_pre()
            || installed.undone.contains(&version)
            || best.as_ref().is_some_and(|b| b.version >= version)
        {
            continue;
        }
        let mut debs = Vec::new();
        for (package, _) in &installed.packages {
            let name = format!(
                "{package}_{}_{}.deb",
                r.tag_name.trim_start_matches('v'),
                installed.arch
            );
            let deb = r.assets.iter().find(|a| a.name == name).and_then(|a| {
                let sha = a.digest.as_deref()?.strip_prefix("sha256:")?;
                (sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit())).then(|| Deb {
                    package: package.clone(),
                    name: a.name.clone(),
                    url: a.browser_download_url.clone(),
                    size: a.size,
                    sha256: sha.to_ascii_lowercase(),
                })
            });
            match deb {
                Some(d) => debs.push(d),
                None => break,
            }
        }
        if debs.len() == installed.packages.len() {
            best = Some(Release {
                version,
                notes: r.body.unwrap_or_default(),
                debs,
            });
        }
    }
    Ok(best)
}

fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .user_agent(format!("TheaBBS/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

/// Fetches what is at a web address, at most `limit` bytes: a picture
/// dropped from a web browser onto the screen builder. Only `http` and
/// `https`.
pub fn fetch(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("only http and https addresses can be fetched".into());
    }
    let mut answer = agent()
        .get(url)
        .call()
        .map_err(|e| format!("Couldn't fetch it: {e}"))?;
    let bytes = answer
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|e| match e {
            ureq::Error::BodyExceedsLimit(_) => format!("It is larger than {} MiB.", limit / 1024 / 1024),
            e => format!("Couldn't fetch it all: {e}"),
        })?;
    Ok(bytes)
}

/// GitHub's list of releases, as JSON.
pub fn fetch_list() -> Result<String, String> {
    let url = std::env::var(FROM).unwrap_or_else(|_| RELEASES_API.to_string());
    let mut answer = agent()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Couldn't reach GitHub: {e}"))?;
    answer
        .body_mut()
        .with_config()
        .limit(MAX_LIST)
        .read_to_string()
        .map_err(|e| format!("GitHub's answer was cut off: {e}"))
}

/// Where downloaded updates wait to be installed.
pub fn download_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("theabbs").join("updates"))
}

/// Downloads `deb` into `dir` and checks it, adding each piece's size to
/// `done` as it comes.
pub fn download(deb: &Deb, dir: &Path, done: &AtomicU64) -> Result<PathBuf, String> {
    let fail = |e: &dyn std::fmt::Display| format!("Downloading {} failed: {e}", deb.name);
    if deb.name.contains('/') || deb.name.starts_with('.') {
        return Err(fail(&"its name is not a plain file name"));
    }
    let mut answer = agent().get(&deb.url).call().map_err(|e| fail(&e))?;
    let part = dir.join(format!("{}.part", deb.name));
    let mut file = std::fs::File::create(&part).map_err(|e| fail(&e))?;
    let mut reader = answer.body_mut().with_config().limit(deb.size + 1).reader();
    let mut hash = Sha256::new();
    let mut got = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| fail(&e))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| fail(&e))?;
        got += n as u64;
        done.fetch_add(n as u64, Ordering::Relaxed);
    }
    file.sync_all().map_err(|e| fail(&e))?;
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != deb.size || sum != deb.sha256 {
        let _ = std::fs::remove_file(&part);
        return Err(format!(
            "{} came damaged (it isn't what GitHub lists), so it wasn't installed. Try again later.",
            deb.name
        ));
    }
    let path = dir.join(&deb.name);
    std::fs::rename(&part, &path).map_err(|e| fail(&e))?;
    Ok(path)
}

/// Downloads all of `release`'s packages into the download folder. The
/// packages of the version `installed` has stay there, and nothing else:
/// `sudo theabbs-setup --undo-update` finds that version there to go back
/// to (D-115).
pub fn download_all(
    release: &Release,
    installed: &Installed,
    done: &AtomicU64,
) -> Result<Vec<PathBuf>, String> {
    let dir = download_dir().ok_or("This computer has no home folder to download into.")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if let Ok(old) = std::fs::read_dir(&dir) {
        for f in old.flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            if !kept(&name, installed) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }
    release.debs.iter().map(|d| download(d, &dir, done)).collect()
}

/// Whether a file in the download folder is a package of what's installed.
fn kept(name: &str, installed: &Installed) -> bool {
    name.ends_with(".deb")
        && installed
            .packages
            .iter()
            .any(|(p, v)| name.starts_with(&format!("{p}_{v}_")))
}

/// The command that installs `paths` by hand.
pub fn by_hand(paths: &[PathBuf]) -> String {
    let files: Vec<String> = paths
        .iter()
        .map(|p| {
            let p = p.display().to_string();
            if p.contains([' ', '\'', '"', '$', '\\']) {
                format!("'{}'", p.replace('\'', r"'\''"))
            } else {
                p
            }
        })
        .collect();
    format!("sudo apt install {}", files.join(" "))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    fn both() -> Installed {
        Installed {
            packages: vec![
                ("theabbs".into(), v("0.11.1")),
                ("theabbs-terminal".into(), v("0.11.1")),
            ],
            arch: "amd64".into(),
            undone: Vec::new(),
        }
    }

    fn asset(name: &str) -> String {
        format!(
            r#"{{"name":"{name}","browser_download_url":"https://example.org/{name}","size":10,"digest":"sha256:{}"}}"#,
            "ab".repeat(32)
        )
    }

    fn release(tag: &str, pre: bool, assets: &[&str]) -> String {
        let assets: Vec<String> = assets.iter().map(|a| asset(a)).collect();
        format!(
            r#"{{"tag_name":"{tag}","body":"- Notes for {tag}.","draft":false,"prerelease":{pre},"assets":[{}]}}"#,
            assets.join(",")
        )
    }

    #[test]
    fn the_newest_release_with_this_computers_packages_is_picked() {
        let list = format!(
            "[{},{},{},{}]",
            release("v0.12.0", true, &["theabbs-0.12.0-linux-x86_64.tar.gz"]),
            release(
                "v0.11.3",
                true,
                &["theabbs_0.11.3_amd64.deb", "theabbs-terminal_0.11.3_amd64.deb"]
            ),
            release(
                "v0.11.2",
                true,
                &["theabbs_0.11.2_amd64.deb", "theabbs-terminal_0.11.2_amd64.deb"]
            ),
            release(
                "v0.11.1",
                true,
                &["theabbs_0.11.1_amd64.deb", "theabbs-terminal_0.11.1_amd64.deb"]
            ),
        );
        let r = newest(&list, &v("0.11.1"), &both()).unwrap().unwrap();
        // 0.12.0 has no packages, so 0.11.3.
        assert_eq!(r.version, v("0.11.3"));
        assert_eq!(r.debs.len(), 2);
        assert_eq!(r.debs[1].name, "theabbs-terminal_0.11.3_amd64.deb");
        assert_eq!(r.debs[0].sha256, "ab".repeat(32));
        assert_eq!(r.size(), 20);
        assert_eq!(r.notes, "- Notes for v0.11.3.");
        // Only the terminal: its package is enough.
        let term = Installed {
            packages: vec![("theabbs-terminal".into(), v("0.11.1"))],
            arch: "amd64".into(),
            undone: Vec::new(),
        };
        let list = format!(
            "[{}]",
            release("v0.11.2", true, &["theabbs-terminal_0.11.2_amd64.deb"])
        );
        assert_eq!(newest(&list, &v("0.11.1"), &term).unwrap().unwrap().debs.len(), 1);
        // But not for both.
        assert!(newest(&list, &v("0.11.1"), &both()).unwrap().is_none());
    }

    #[test]
    fn a_version_undone_is_not_offered_again() {
        let list = format!(
            "[{},{}]",
            release(
                "v0.11.3",
                true,
                &["theabbs_0.11.3_amd64.deb", "theabbs-terminal_0.11.3_amd64.deb"]
            ),
            release(
                "v0.11.2",
                true,
                &["theabbs_0.11.2_amd64.deb", "theabbs-terminal_0.11.2_amd64.deb"]
            ),
        );
        let mut i = both();
        i.undone = undone(
            "Explanation: …\nPackage: theabbs theabbs-terminal\nPin: version 0.11.3\nPin-Priority: -1\n",
        );
        assert_eq!(i.undone, [v("0.11.3")]);
        assert_eq!(
            newest(&list, &v("0.11.1"), &i).unwrap().unwrap().version,
            v("0.11.2")
        );
    }

    #[test]
    fn nothing_newer_is_nothing() {
        let list = format!(
            "[{}]",
            release(
                "v0.11.1",
                true,
                &["theabbs_0.11.1_amd64.deb", "theabbs-terminal_0.11.1_amd64.deb"]
            )
        );
        assert!(newest(&list, &v("0.11.1"), &both()).unwrap().is_none());
        assert!(newest("[]", &v("0.11.1"), &both()).unwrap().is_none());
        assert!(newest("{\"message\":\"rate limited\"}", &v("0.11.1"), &both()).is_err());
    }

    #[test]
    fn after_one_point_oh_pre_releases_are_passed_over() {
        let list = format!(
            "[{},{}]",
            release("v1.1.0", true, &["theabbs_1.1.0_amd64.deb"]),
            release("v1.0.1", false, &["theabbs_1.0.1_amd64.deb"])
        );
        let one = Installed {
            packages: vec![("theabbs".into(), v("1.0.0"))],
            arch: "amd64".into(),
            undone: Vec::new(),
        };
        assert_eq!(
            newest(&list, &v("1.0.0"), &one).unwrap().unwrap().version,
            v("1.0.1")
        );
    }

    #[test]
    fn a_package_without_a_checksum_is_not_trusted() {
        let list = r#"[{"tag_name":"v0.11.2","prerelease":true,"assets":[{"name":"theabbs_0.11.2_amd64.deb","browser_download_url":"https://example.org/x","size":10}]}]"#;
        let one = Installed {
            packages: vec![("theabbs".into(), v("0.11.1"))],
            arch: "amd64".into(),
            undone: Vec::new(),
        };
        assert!(newest(list, &v("0.11.1"), &one).unwrap().is_none());
    }

    #[test]
    fn a_copy_from_elsewhere_still_hears_of_new_versions() {
        let list = format!(
            "[{}]",
            release("v0.11.2", true, &["theabbs-0.11.2-linux-x86_64.tar.gz"])
        );
        let r = newest(&list, &v("0.11.1"), &Installed::default())
            .unwrap()
            .unwrap();
        assert!(r.debs.is_empty());
    }

    /// Asks the real GitHub (run by hand: `cargo test -p thea-update -- --ignored`).
    #[test]
    #[ignore]
    fn the_real_list_has_0_11_0() {
        let list = fetch_list().unwrap();
        let r = newest(&list, &v("0.10.0"), &both()).unwrap().unwrap();
        assert!(r.version >= v("0.11.0"));
        assert_eq!(r.debs.len(), 2);
        let done = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!("thea-update-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let small = r.debs.iter().min_by_key(|d| d.size).unwrap();
        let path = download(small, &dir, &done).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), small.size);
        // Damaged on the way: refused.
        let mut bad = small.clone();
        bad.sha256 = "00".repeat(32);
        assert!(download(&bad, &dir, &done).unwrap_err().contains("damaged"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_installed_versions_packages_are_kept_for_an_undo() {
        let i = both();
        assert!(kept("theabbs_0.11.1_amd64.deb", &i));
        assert!(kept("theabbs-terminal_0.11.1_amd64.deb", &i));
        assert!(!kept("theabbs_0.11.0_amd64.deb", &i));
        assert!(!kept("theabbs_0.11.1_amd64.deb.part", &i));
        assert!(!kept("notes.txt", &i));
    }

    #[test]
    fn the_command_by_hand_quotes_odd_paths() {
        let p = [PathBuf::from("/home/a/x.deb"), PathBuf::from("/home/b c/y.deb")];
        assert_eq!(by_hand(&p), "sudo apt install /home/a/x.deb '/home/b c/y.deb'");
    }
}
