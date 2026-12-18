//! `thea-server.toml`. Paths in it are relative to the file's own folder, so a
//! development board is one folder that can be moved around.

use serde::Deserialize;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub board: BoardSection,
    #[serde(default)]
    pub server: ServerSection,
    #[serde(default)]
    pub paths: Paths,
    #[serde(default)]
    pub forums: ForumsSection,
    #[serde(default)]
    pub chat: ChatSection,
    #[serde(default)]
    pub mail: MailSection,
    #[serde(default)]
    pub files: FilesSection,
    #[serde(default)]
    pub search: SearchSection,
    #[serde(default)]
    pub time: TimeSection,
    /// The folder the file was read from; paths are relative to it.
    #[serde(skip)]
    pub dir: PathBuf,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoardSection {
    /// `{bbs.name}`.
    pub name: String,
    /// `{bbs.admin}`: the name members know the admin by (`admin` in
    /// settings files made before D-83).
    #[serde(default, alias = "sysop")]
    pub admin: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ServerSection {
    pub listen: Vec<SocketAddr>,
    /// Names the self-signed certificate is made for.
    pub names: Vec<String>,
    /// Sent to members who are not using the terminal, then the line drops.
    pub greeting: String,
    /// Terminals older than this get `client.current` = false (protocol.md §5).
    pub min_terminal: String,
    /// The first screen after signing in, and where `Home` goes.
    pub home: String,
}

impl Default for ServerSection {
    fn default() -> ServerSection {
        ServerSection {
            listen: vec![SocketAddr::from(([0, 0, 0, 0], thea_net::PORT))],
            names: vec!["localhost".into()],
            greeting: "This board needs the TheaBBS terminal.".into(),
            min_terminal: "0.1.0".into(),
            home: "main".into(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ForumsSection {
    /// How long after posting a member may still edit their message.
    pub edit_minutes: u32,
}

impl Default for ForumsSection {
    fn default() -> ForumsSection {
        ForumsSection { edit_minutes: 15 }
    }
}

/// Time on the board (accounts.md §5, M6 step 6.2).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct TimeSection {
    /// Minutes a member whose time runs out keeps, to finish what they
    /// are doing, before the `out_of_time` screen.
    pub finish_minutes: u32,
    /// Stop the clock while the member is uploading.
    pub stop_for_uploads: bool,
}

impl Default for TimeSection {
    fn default() -> TimeSection {
        TimeSection {
            finish_minutes: 2,
            stop_for_uploads: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct FilesSection {
    /// The largest upload, in MiB (plan-m5.md Q4).
    pub max_upload_mib: u64,
    /// Percent of an approved upload's size added to the uploader's
    /// download allowance each time another member downloads it (D-61);
    /// 0 for none.
    pub upload_credit: u32,
    /// The most members whose downloads of one file earn its uploader
    /// credit (D-61).
    pub credit_cap: u32,
    /// Let `ffmpeg` take a frame of each video for its thumbnail (D-55);
    /// off, videos get a plain film tile.
    pub video_frames: bool,
    /// Percent of a day's, week's or month's unused download bytes that
    /// carries over into the next one (D-72); 0 for none.
    pub carry_over_percent: u32,
    /// The most that carries over, in MiB; 0 for no cap.
    pub carry_over_cap_mib: u64,
    /// Percent of what members pay in credits for a file that goes to its
    /// uploader (D-73); 0 for none.
    pub credit_share_percent: u32,
}

impl Default for FilesSection {
    fn default() -> FilesSection {
        FilesSection {
            max_upload_mib: 100,
            upload_credit: 0,
            credit_cap: 10,
            video_frames: true,
            carry_over_percent: 0,
            carry_over_cap_mib: 0,
            credit_share_percent: 0,
        }
    }
}

impl FilesSection {
    pub fn max_upload(&self) -> u64 {
        self.max_upload_mib.saturating_mul(1024 * 1024)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SearchSection {
    /// Documents Search leaves out (D-58): names as `Document(...)` takes
    /// them; a folder's name leaves out everything in it.
    pub hide_documents: Vec<String>,
}

/// The starter board's admin notes: Search never shows them, whatever
/// `hide_documents` says, since boards made before this rule list nothing
/// there (the end-of-M11 test's T1, #127).
pub const ADMIN_NOTES: &str = "admin";

impl SearchSection {
    pub fn hides(&self, document: &str) -> bool {
        document == ADMIN_NOTES
            || self.hide_documents.iter().any(|h| {
                let h = h.trim_matches('/');
                document == h || document.strip_prefix(h).is_some_and(|rest| rest.starts_with('/'))
            })
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChatSection {
    /// The flood limit: at most `flood_lines` lines in `flood_seconds`.
    pub flood_lines: u32,
    pub flood_seconds: u32,
}

impl Default for ChatSection {
    fn default() -> ChatSection {
        ChatSection {
            flood_lines: 5,
            flood_seconds: 10,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MailSection {
    /// The most people one letter goes to.
    pub max_recipients: u32,
    /// The largest sealed letter, in KiB.
    pub max_kib: u32,
    /// Letters one member may send in a day (0: no limit).
    pub per_day: u32,
    /// Files one letter may bring (D-59; 0: none).
    pub attachments: u32,
    /// Their size together, sealed, in MiB.
    pub attachment_mib: u64,
}

impl MailSection {
    pub fn attachment_bytes(&self) -> u64 {
        self.attachment_mib.saturating_mul(1024 * 1024)
    }
}

impl Default for MailSection {
    fn default() -> MailSection {
        MailSection {
            max_recipients: 20,
            max_kib: 256,
            per_day: 50,
            attachments: 10,
            attachment_mib: 25,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Paths {
    pub screens: PathBuf,
    pub database: PathBuf,
    pub certificate: PathBuf,
    pub key: PathBuf,
    /// The key two-step secrets are sealed with (owner-only).
    pub secret_key: PathBuf,
    /// Rich-text documents (`.rtext`) for `Document(name, title)`.
    pub documents: PathBuf,
    /// Sealed mail attachments, by hash (M5 step 5.7).
    pub attachments: PathBuf,
    /// Add-ons, one folder each (M7).
    pub addons: PathBuf,
}

fn documents() -> PathBuf {
    "documents".into()
}

impl Default for Paths {
    fn default() -> Paths {
        Paths {
            screens: "screens".into(),
            database: "board.db".into(),
            certificate: "tls/cert.pem".into(),
            key: "tls/key.pem".into(),
            secret_key: "keys/secret.key".into(),
            documents: documents(),
            attachments: "attachments".into(),
            addons: "addons".into(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        // Relative paths are under the file's own folder: through a link
        // (/etc/theabbs/thea-server.toml names the packaged board's), the
        // folder the link points into.
        let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let dir = real.parent().map(Path::to_path_buf).unwrap_or_default();
        Config::parse(&text, &dir).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The settings in `text`, with the checks the board makes at start;
    /// `dir` is the folder relative paths are under.
    pub fn parse(text: &str, dir: &Path) -> Result<Config, String> {
        let mut c: Config = toml::from_str(text).map_err(|e| {
            let e = e.to_string();
            if e.contains("invalid socket address syntax") {
                // Said plainly (the guide test's A21).
                format!(
                    "server.listen takes addresses with a port, such as \"0.0.0.0:28800\" or \"[::]:28800\" ({})",
                    e.lines().next().unwrap_or_default()
                )
            } else {
                e
            }
        })?;
        c.dir = dir.to_path_buf();
        if c.board.name.trim().is_empty() {
            return Err("board.name is empty".into());
        }
        c.check().map(|()| c)
    }

    /// Values that parse but make no sense (the guide test's A19).
    fn check(&self) -> Result<(), String> {
        let percent = |name: &str, v: u32| {
            if v > 100 {
                Err(format!("{name} is a percent: 0 to 100, not {v}"))
            } else {
                Ok(())
            }
        };
        percent("files.credit_share_percent", self.files.credit_share_percent)?;
        percent("files.carry_over_percent", self.files.carry_over_percent)?;
        percent("files.upload_credit", self.files.upload_credit)?;
        let at_least_one = |name: &str, v: u32| {
            if v == 0 {
                Err(format!("{name} is at least 1"))
            } else {
                Ok(())
            }
        };
        at_least_one("chat.flood_lines", self.chat.flood_lines)?;
        at_least_one("chat.flood_seconds", self.chat.flood_seconds)?;
        at_least_one("mail.max_recipients", self.mail.max_recipients)?;
        at_least_one("mail.max_kib", self.mail.max_kib)?;
        if self.server.listen.is_empty() {
            return Err("server.listen names no address".into());
        }
        Ok(())
    }

    /// A path from the file, made absolute against the file's folder.
    pub fn path(&self, p: &Path) -> PathBuf {
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.dir.join(p)
        }
    }
}

/// The file `thea-admin init` writes.
pub fn template(board: &str) -> String {
    format!(
        r#"# TheaBBS server settings. Paths are relative to this file's folder.

[board]
name = {board:?}
admin = "Admin"

[server]
listen = ["0.0.0.0:28800"]
names = ["localhost"]
greeting = "This board needs the TheaBBS terminal."
home = "main"

[paths]
screens = "screens"
database = "board.db"
certificate = "tls/cert.pem"
key = "tls/key.pem"
secret_key = "keys/secret.key"
documents = "documents"
attachments = "attachments"
addons = "addons"

[forums]
# How long after posting a member may still edit their message.
edit_minutes = 15

[chat]
# The flood limit: at most this many lines from one member...
flood_lines = 5
# ...in this many seconds. Lines past it are not passed on.
flood_seconds = 10

[mail]
# The most people one letter goes to.
max_recipients = 20
# The largest letter, sealed, in KiB (a letter without pictures is far
# smaller; each recipient adds about 2 KiB).
max_kib = 256
# Letters one member may send in a day; 0 for no limit.
per_day = 50
# Files one letter may bring (0 for none), and their size together in MiB.
attachments = 10
attachment_mib = 25

[files]
# The largest upload, in MiB.
max_upload_mib = 100
# Upload credit: each time another member downloads an approved upload,
# its uploader earns this percent of its size as download allowance (once
# per member); 0 for none. Moderators can also give a bonus at approval.
upload_credit = 0
# The most members whose downloads of one file earn credit.
credit_cap = 10
# Take a frame of each video (through ffmpeg, if installed) for its
# thumbnail. Turn off to keep ffmpeg away from uploaded files.
video_frames = true
# Carry-over: this percent of a day's, week's or month's unused download
# allowance (bytes) is added to the next one; 0 for none. At most
# carry_over_cap_mib carries over (0: no cap).
carry_over_percent = 0
carry_over_cap_mib = 0
# Prices in credits are set per library or per file with thea-admin. This
# percent of what members pay for a file goes to its uploader; 0 for none.
credit_share_percent = 0

[search]
# Documents Search never shows, though screens may still open them: names
# as Document(...) takes them, or folders. Every other document in the
# documents folder can be found, except the admin notes (`admin`),
# which Search never shows.
hide_documents = []

[time]
# A member's time is set by their template (minutes per visit, day, week,
# month and ever; unlimited until set). They are warned at 5 minutes and
# at 1 minute left. When it runs out they get this many minutes to
# finish, then the out_of_time screen, then they are signed out.
finish_minutes = 2
# Stop the clock while a member is uploading.
stop_for_uploads = true
"#
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn template_loads_and_typos_are_refused() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("thea-server.toml");
        std::fs::write(&p, template("Castle \"BBS\"")).unwrap();
        let c = Config::load(&p).unwrap();
        assert_eq!(c.board.name, "Castle \"BBS\"");
        assert_eq!(c.path(&c.paths.database), d.path().join("board.db"));
        assert_eq!(c.server.listen[0].port(), 28800);

        std::fs::write(&p, "[board]\nname = \"x\"\nnmae = \"y\"\n").unwrap();
        assert!(Config::load(&p).unwrap_err().contains("nmae"));
    }

    #[test]
    fn a_linked_settings_file_finds_the_board_where_it_points() {
        // As /etc/theabbs/thea-server.toml does for the packaged board.
        let board = tempfile::tempdir().unwrap();
        let etc = tempfile::tempdir().unwrap();
        let p = board.path().join("thea-server.toml");
        std::fs::write(&p, template("Linked")).unwrap();
        let link = etc.path().join("thea-server.toml");
        std::os::unix::fs::symlink(&p, &link).unwrap();
        let c = Config::load(&link).unwrap();
        let real = std::fs::canonicalize(board.path()).unwrap();
        assert_eq!(c.path(&c.paths.database), real.join("board.db"));
    }

    #[test]
    fn values_that_make_no_sense_are_refused() {
        let d = tempfile::tempdir().unwrap();
        let with = |extra: &str| Config::parse(&format!("[board]\nname = \"x\"\n{extra}"), d.path());
        assert!(with("").is_ok());
        // The admin's name, under its key from before D-83 too.
        assert_eq!(with("admin = \"Sam\"").unwrap().board.admin, "Sam");
        assert_eq!(with("admin = \"Sam\"").unwrap().board.admin, "Sam");
        assert!(with("[files]\ncredit_share_percent = 100\n").is_ok());
        assert!(
            with("[files]\ncredit_share_percent = 150\n")
                .unwrap_err()
                .contains("0 to 100")
        );
        assert!(
            with("[chat]\nflood_lines = 0\n")
                .unwrap_err()
                .contains("at least 1")
        );
        assert!(with("[server]\nlisten = []\n").is_err());
        assert!(
            with("[files]\nupload_credit = 5000\n")
                .unwrap_err()
                .contains("0 to 100")
        );
        let e = with("[server]\nlisten = [\"nonsense\"]\n").unwrap_err();
        assert!(e.contains("such as \"0.0.0.0:28800\""), "{e}");
    }

    #[test]
    fn hidden_documents_cover_their_folders() {
        let s = SearchSection {
            hide_documents: vec!["sysop".into(), "staff/".into()],
        };
        assert!(s.hides("sysop"));
        assert!(s.hides("staff/minutes"));
        assert!(!s.hides("sysops"));
        assert!(!s.hides("staffing"));
        assert!(!s.hides("rules"));
    }

    #[test]
    fn the_admin_notes_are_never_found() {
        let none = SearchSection::default();
        assert!(none.hides("admin"), "even with nothing listed (#127)");
        assert!(!none.hides("admins") && !none.hides("rules"));
    }
}
