//! `thea-admin`: the admin's tool on the board's own machine
//! (docs/admin.md, plan-m2.md §2.5).
//!
//! M2 talks to the database directly; the admin socket comes with M6.

mod stats;

use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use thea_server::access::LOCAL_ONLY;
use thea_server::facts::{TIME_ZONE, json_string, known_time_zone};
use thea_server::join::{self, JoinMode};
use thea_server::live::{CHAT_HOURS, ChatHours};
use thea_server::remove_areas;
use thea_server::twostep::{self, Required};
use thea_server::words::count;
use thea_store::activity::{Entry, Filter, Kind};
use thea_store::files::{FileRow, FileStatus, Library};
use thea_store::permissions::{
    ADMIN_POWERS, AREA_PERMISSIONS, FORUM_PERMISSIONS, LIBRARY_PERMISSIONS, Scope, default_expression,
    is_permission,
};
use thea_store::{Apply, FlagDefinition, Store, StoreError};

const USAGE: &str = "\
usage:
  thea-admin init <folder> [--name <board name>] [--screens <folder>]
      Makes a board in <folder>: settings, database, certificate, and
      the starter screens and documents.
  thea-admin [--config <file or board folder>] user create <username> [--admin]
  thea-admin [--config <file or board folder>] user password <username>
      Asks for the password twice (never on the command line). `password`
      sets a temporary one: the user picks a new one at the next sign-in.
  thea-admin [--config <file or board folder>] user list [<search>]
      Members by username (those whose username or name contains <search>).
  thea-admin [--config <file or board folder>] user show <username>
      The account, and each allowance with what is used and left.
  thea-admin [--config <file or board folder>] user expires <username> <YYYY-MM-DD | never>
      The last day the account works as it is (in the board's time zone).
  thea-admin [--config <file or board folder>] user wait <username>
      Puts a member back in the waiting room, until `user approve`.
  thea-admin [--config <file or board folder>] expired [<template> | refuse | keep]
      What happens to an account past its last day: put on a template
      (it then no longer expires), refused at sign-in, or kept as it is
      (the default; screens can test session.expired).
  thea-admin [--config <file or board folder>] profile-field list
      The fields members fill in about themselves (About you), in order.
  thea-admin [--config <file or board folder>] profile-field add <key> <kind> <name> [--choices <a>,<b>,...] [--shown-to members|admin]
      A new field. <key> is how screens name it (user.field.<key>): lower
      case letters, digits and _. <kind> is text (a line), paragraph,
      number, date, yes-no or choice (--choices lists them). --shown-to
      says who besides the member sees and searches it: every member
      (the default) or only the admin.
  thea-admin [--config <file or board folder>] profile-field set <key> name|kind|help|choices|shown-to <value>
      Changes one part of a field; choices as a,b,c.
  thea-admin [--config <file or board folder>] profile-field up|down <key>
  thea-admin [--config <file or board folder>] profile-field remove <key> [--yes]
      Removes the field and every member's answer to it (asks first when
      someone answered it; a script gives --yes).
  thea-admin [--config <file or board folder>] user field <username> <key> [<value>]
      Sets a member's answer (checked like theirs); with no value, shows
      it; \"\" clears it.
  thea-admin [--config <file or board folder>] user picture <username> <file> | remove
      Gives a member a picture (made square and small, like theirs), or
      removes theirs.
  thea-admin [--config <file or board folder>] bookmarks starter [list]
      The starter bookmarks each new member begins with, by number.
  thea-admin [--config <file or board folder>] bookmarks starter from <username>
      Puts a copy of a member's bookmarks in place of the starter set
      (arrange your own in the terminal, then copy them).
  thea-admin [--config <file or board folder>] bookmarks starter clear
      Empties it: new members begin with no bookmarks.
  thea-admin [--config <file or board folder>] bookmarks starter rename|remove <number> [<name>]
      Renames or removes one starter bookmark.
  thea-admin [--config <file or board folder>] report list
      Profiles members reported, with their reasons, and what is hidden.
  thea-admin [--config <file or board folder>] report fine|hide <username>
      fine: you have looked, the reports go and the profile is shown
      again. hide: hidden from members until you say it is fine.
  thea-admin [--config <file or board folder>] report limit [<n>]
      How many members' reports hide a profile until you look (3 at
      first; 0: reports never hide anything by themselves).
  thea-admin [--config <file or board folder>] user flag <username> +<flag> -<flag> ...
      Gives (+) or takes away (-) the user's own flags. Flags from their
      template stay. A member who's online sees the change at once.
  thea-admin [--config <file or board folder>] user template <username> <template> [--minimum]
      Puts the user on a template: exactly the template (their own flags
      and allowances are removed), or with --minimum only what is better.
  thea-admin [--config <file or board folder>] template list
  thea-admin [--config <file or board folder>] template show <name>
  thea-admin [--config <file or board folder>] template create <name> [--description <text>]
  thea-admin [--config <file or board folder>] template flags <name> [<flag> ... | none]
      Alone it shows the template's flags; with flags it sets them, and
      `none` takes them all away.
  thea-admin [--config <file or board folder>] template allow <name> <resource> <period> <amount | unlimited>
      Resources: minutes, download_bytes, download_files, stream_bytes,
      music_bytes, view_files. Periods: visit, day, week, month, ever. Amounts such as
      30 min, 2 h, 5 MB, 1.5 GB, 10 (files).
      Ratios, for the period ever only: ratio_bytes and ratio_files (3 or
      3:1: downloads for each approved upload), after the free start of
      ratio_free_bytes (10 MB) and ratio_free_files (10).
  thea-admin [--config <file or board folder>] template screens <name> on|off
      Whether screens may apply the template (ApplyTemplate).
  thea-admin [--config <file or board folder>] template remove <name> [--yes]
      Members on it lose its flags and allowances and keep their own. The
      templates for joining, approval, guests and ended accounts stay.
  thea-admin [--config <file or board folder>] flag list
  thea-admin [--config <file or board folder>] flag define <name> [--description <text>]
      [--screen-settable [yes|no]] [--everyone [yes|no]]
      --screen-settable lets screens set and clear it (SetFlag, ...);
      --everyone gives it to every member. Defining a flag that exists
      changes it: what you leave out stays as it was (`no` turns a
      switch off).
  thea-admin [--config <file or board folder>] flag remove <name> [--yes]
      Takes the flag off the board: its definition, and from every member
      and template that has it. Asks first when someone has it (a script
      gives --yes). The admin flag stays.
  thea-admin [--config <file or board folder>] join [open | approval | invite | closed]
      Shows or sets how people join: at once, after your approval (the
      default), with an invitation code, or not at all.
  thea-admin [--config <file or board folder>] join template [<template>]
      Shows or sets the template members get when they join or are
      approved (new member at first).
  thea-admin [--config <file or board folder>] user pending
  thea-admin [--config <file or board folder>] user approve <username>
      Lists the accounts waiting for approval, or approves one: it gets
      the new member template, at once even if they are online.
  thea-admin [--config <file or board folder>] user two-step <username> off
  thea-admin [--config <file or board folder>] user unlock <username>
      Turns two-step sign-in off for someone who lost their phone. They
      sign in with the password alone, and set it up again if they like
      (at once, if the board requires it). Their trusted devices are
      no longer trusted.
  thea-admin [--config <file or board folder>] user remove <username> [--erase] [--yes]
      Removes a member (admin guide, section 5), after you type the username
      back (a script gives --yes instead). They can no longer sign in
      (if they are on, they are signed out). Their posts, uploads and chat
      lines stay, shown as by a former member; their mail, keys, flags,
      allowances and credits are deleted. --erase, for a member who asks
      you to erase their data, deletes their posts, uploads (files too),
      chat lines and activity-log entries as well: it lists the files that
      go and asks you to type the username (a script gives --yes instead).
      Either way nobody may join with the username for 90 days (`usernames
      allow` lets it go sooner).
  thea-admin [--config <file or board folder>] two-step [none | admins | everyone]
      Shows or sets who must use two-step sign-in: nobody (each member
      chooses; the default), admins, or everyone. Those who must are
      taken to set it up at their next sign-in.
  thea-admin [--config <file or board folder>] invite create [--uses <n>] [--days <n>]
  thea-admin [--config <file or board folder>] invite list
  thea-admin [--config <file or board folder>] invite revoke <number>
      Invitation codes for the invite join mode: one use and 14 days
      unless you say otherwise (--days 0: no end date). The code is shown
      once; a number is never given to another invitation.
  thea-admin [--config <file or board folder>] permission [list]
  thea-admin [--config <file or board folder>] permission set <permission> <expression>
  thea-admin [--config <file or board folder>] permission clear <permission>
      Who may do what, for the whole board: each permission is a
      condition such as `admin or coadmin`. The admin powers (admin.users,
      admin.files, admin.forums, admin.screens, admin.settings, admin.chat,
      admin.monitor) default to `admin`; the area permissions are open,
      except replace and delete_any. Forums and libraries get their
      own with forums and files.
  thea-admin [--config <file or board folder>] permission ... --forum <name>
      The same for one forum: read, write, add_topic, delete_own and
      delete_any. A member who may not read a forum never sees it.
  thea-admin [--config <file or board folder>] permission ... --library <name>
      The same for one library: view, download, view_new, download_new,
      upload and replace. Unset ones follow the library's forum,
      then the whole board.
  thea-admin [--config <file or board folder>] forum [list]
  thea-admin [--config <file or board folder>] forum create <name> <title> [--description <text>]
  thea-admin [--config <file or board folder>] forum rename <name> <title> [--description <text>]
  thea-admin [--config <file or board folder>] forum order <name> <name> ...
  thea-admin [--config <file or board folder>] forum remove <name> [--yes]
      Forums. <name> is the short name screens use
      (OpenForums(forum: \"main\", ...)); the title is what members see.
      A forum is removed with its topics, and only once its file
      libraries are moved or removed.
  thea-admin [--config <file or board folder>] library [list]
  thea-admin [--config <file or board folder>] library create <name> <title> [--forum <name>]
      [--folder <path>] [--description <text>] [--writable yes|no] [--moderated yes|no]
      [--view details|thumbnails] [--yes]
  thea-admin [--config <file or board folder>] library show <name>
  thea-admin [--config <file or board folder>] library set <name> [--title <text>] [--description <text>]
      [--folder <path>] [--forum <name>] [--writable yes|no] [--moderated yes|no] [--view details|thumbnails]
      [--yes]
  thea-admin [--config <file or board folder>] library remove <name> [--yes]
  thea-admin [--config <file or board folder>] library scan [<name> ...]
      File libraries. Each is a folder: files/<name> in the board folder
      unless --folder says otherwise (a relative path is under the board
      folder; one outside it is asked about first, or needs --yes in a
      script). The forum is \"main\" unless --forum says
      otherwise; --writable yes lets members upload; --moderated no lets
      their uploads in without a moderator's approval (libraries start
      moderated; members with the flag trusted_uploader skip it
      everywhere); --view thumbnails
      shows it as a picture gallery at first (members can switch, guests
      always get the list). `scan` reads the
      folder (all libraries when none is named): new files come in
      approved, changed ones are rehashed, gone ones are marked missing.
      `set --forum` moves a library to another forum, with its files,
      counts, ratings and permissions. `remove` forgets the records and
      keeps the folder; it asks first (a script gives --yes). Who may view,
      download and upload: permission ... --library <name>.
  thea-admin [--config <file or board folder>] library price <name> <credits>
  thea-admin [--config <file or board folder>] file price <library> <name> <credits>
      What a download costs in credits, once per member (0: free; a file
      at 0 takes its library's price). Members are asked first, and the
      uploader never pays. [files] credit_share_percent in the settings
      file gives uploaders a share of what others pay.
  thea-admin [--config <file or board folder>] file uploader <library> <name> <username | nobody>
      Who a file counts as uploaded by (files found on disk have nobody).
  thea-admin [--config <file or board folder>] file ratings <library> <name>
  thea-admin [--config <file or board folder>] file clear-ratings <library> <name>
      A picture's, video's or song's star rating and who gave which stars;
      `clear-ratings` takes them all away. Ratings are weighted by their
      stars, so a 1-star counts a fifth of a 5-star.
  thea-admin [--config <file or board folder>] credits <username>
      A member's credits and their latest ledger entries.
  thea-admin [--config <file or board folder>] credits give|take <username> <credits> [--reason <text>]
  thea-admin [--config <file or board folder>] template balance <name> <credits>
      The credits a new account on the template starts with.
  thea-admin [--config <file or board folder>] file list <library>
  thea-admin [--config <file or board folder>] file show <library> <name>
  thea-admin [--config <file or board folder>] file set <library> <name> [--title <text>]
      [--description <Markdown text>]
  thea-admin [--config <file or board folder>] file approve <library> <name> [--bonus <MiB>]
  thea-admin [--config <file or board folder>] file reject <library> <name> [--reason <text>]
  thea-admin [--config <file or board folder>] file pending
  thea-admin [--config <file or board folder>] file remove <library> <name>
      Single files. `pending` lists uploads waiting for approval, with any
      files on the board they look like. `approve` publishes one (--bonus
      gives the uploader that much download allowance at once); `reject`
      deletes it. Either way the uploader gets a letter, with the reason
      if given. `remove` deletes the file from the folder as well as its
      record.
  thea-admin [--config <file or board folder>] stats [--days <n>] [--top <n>]
  thea-admin [--config <file or board folder>] stats user <username> [--days <n>] [--top <n>]
  thea-admin [--config <file or board folder>] stats file <library> <name> [--days <n>] [--top <n>]
      Pictures viewed, videos streamed and files downloaded: today, this
      week, this month and ever, then the most used files and most active
      members (for one member: their files; for one file: who used it).
      Each counts once per member, file and day; downloads count when
      finished. --days limits the lists to the last n days; --top sets
      their length (10).
  thea-admin [--config <file or board folder>] activity [user <username>] [--days <n>] [--kind <kind>] [--top <n>]
      The activity log, oldest first: the last day unless --days says
      more, the newest --top (50) entries at most.
  thea-admin [--config <file or board folder>] activity kinds
  thea-admin [--config <file or board folder>] activity keep all|<kind>,<kind>,...
      Which kinds of entry the board writes (every kind, at first).
  thea-admin [--config <file or board folder>] activity days [<n>]
      How many days entries are kept (90 at first); older ones go each
      night, and so do sign-in attempts.
  thea-admin [--config <file or board folder>] addon list
      The add-ons the board has: version, on or off, what is granted, and
      why one is not running.
  thea-admin addon new <name> [<hook> ...]
      Starts a Rust project for a new add-on in the folder <name>, with
      the hooks given (window, values, generator, form-handler, events,
      scheduled; a window if none): it builds, and its test runs on a
      pretend board. Its README says what next (guides/addons.md).
  thea-admin addon check <project, folder or .theaaddon file>
      Says in plain words what a board would make of an add-on: what is
      wrong, what it uses, and what it asks for but never uses.
  thea-admin addon pack <project or folder>
      Checks an add-on and packs it as <name>-<version>.theaaddon, here.
  thea-admin [--config <file or board folder>] addon install <project, folder or .theaaddon file> [--replace]
      Checks an add-on and puts it in the board's addons folder (a newer
      version by the same author replaces the older; anything else with
      the same name needs --replace, and another author's then starts
      afresh: off, with nothing granted and none of the old one's settings
      or notes). Says what it asks to do; a new add-on is
      off, and nothing runs until you grant it.
  thea-admin [--config <file or board folder>] addon show <name>
  thea-admin [--config <file or board folder>] addon grant <name>
      Grants it everything it asks for. A new version asking for more
      waits for this again; the old one runs on meanwhile.
  thea-admin [--config <file or board folder>] addon on|off <name>
  thea-admin [--config <file or board folder>] addon set <name> <setting> <value>
  thea-admin [--config <file or board folder>] addon remove <name>
      Deletes it, with its settings and its notes.
  thea-admin [--config <file or board folder>] job list
      The board's scheduled jobs: when each runs next, and how its last
      run went. Times are in the board's time zone.
  thea-admin [--config <file or board folder>] job on|off <job>
  thea-admin [--config <file or board folder>] job at <job> <timetable>
      When it runs: daily at 03:15, weekly on Sunday at 04:00,
      monthly on day 1 at 02:30, or hourly at :05.
  thea-admin [--config <file or board folder>] job run <job>
      Asks the running board to run it now, on or off. Jobs run only
      inside the running board: refused while it is stopped.
  thea-admin [--config <file or board folder>] backup [--folder <folder>] [--library-files]
      Backs the board up into one new file (the board's backups folder
      unless --folder names another): settings, database, screens, documents,
      certificates and mail attachments; with --library-files, the files
      of libraries inside the board folder too. Works while the board
      runs. The two-step key (keys/secret.key) is never in it: keep a copy
      of that apart; a restore leaves the board's own key in place.
  thea-admin [--config <file or board folder>] backup list [--folder <folder>]
      The backups in the folder, newest first (and in the scheduled
      backups' folder when that is another).
  thea-admin [--config <file or board folder>] backup schedule
      What the scheduled backup does: when it runs, how many it keeps,
      whether library files are in it, and where it puts them. It is the
      job backup (job on|off backup, job at backup daily at 04:00).
  thea-admin [--config <file or board folder>] backup keep <number>
      Keeps the newest this many scheduled backups (7 at first; 1 to 365).
      Older ones go after each run. Backups made by hand are never deleted.
  thea-admin [--config <file or board folder>] backup library-files on|off
      Whether scheduled backups take library files too (off at first).
  thea-admin [--config <file or board folder>] backup folder <folder> | default
      Where scheduled backups go: the board's backups folder by default.
      A relative folder is in the board folder. A folder on another disk
      keeps the backups when this one fails.
  thea-admin [--config <file or board folder>] screen check [<screen>]
      Checks every screen of the board (or one), against what the board
      has: its templates, rooms, documents, libraries and forums.
  thea-admin [--config <file or board folder>] screen unpack <screen>
  thea-admin [--config <file or board folder>] screen pack <screen>
      A screen is one file (main.screen, as the screen builder saves it)
      or a folder of the same name. `unpack` turns it into the folder,
      to edit screen.ron and its pictures by hand; `pack` back into one
      file. Members see the change at once. <screen> is a name (main,
      admin/console) or a path.
  thea-admin [--config <file or board folder>] restore <backup file>
      Puts the board back as the backup has it. The board must be stopped.
      Nothing is deleted: what the backup replaces is moved to a
      before-restore-<time> folder in the board folder.
  thea-admin [--config <file or board folder>] locked [gray | hide]
      Shows or sets what members see of things they may not use yet (for
      example Files before you approve them): grayed out, the default, or
      hidden altogether. Screens follow it with bbs.hide_locked.
  thea-admin [--config <file or board folder>] camera-notes [keep | leave-out]
      Shows or sets whether uploads keep the notes a camera or phone writes
      into a photo, such as where it was taken. leave-out, the default:
      members' terminals take them out unless a member keeps them. keep:
      uploads keep them, and members are warned before sending one.
  thea-admin [--config <file or board folder>] guests [on | off]
      Shows or sets whether members may visit as a guest.
  thea-admin [--config <file or board folder>] walled-garden [on | off]
      Shows or sets the walled garden: while it is on, only you make
      accounts (no joining, invitation codes or guests, whatever `join`
      and `guests` say) and the board never connects out to anything,
      updates included. Turning it off brings joining and guests back as
      they were.
  thea-admin [--config <file or board folder>] usernames [reserve <username> | allow <username>]
      Shows the usernames nobody may join with, or adds or removes one.
      `allow` also lets go of a removed member's username before its 90 days.
  thea-admin [--config <file or board folder>] access [local | internet]
      Shows or sets who may connect: only the local network (this computer and
      private addresses such as 192.168.x.x), or the internet too. A
      running server picks the change up within a second.
  thea-admin [--config <file or board folder>] time-zone [<zone> | server]
      Shows or sets the board's time zone, an IANA name such as
      America/Chicago. `server` goes back to the server's own zone.
  thea-admin [--config <file or board folder>] room [list]
  thea-admin [--config <file or board folder>] room create <name> <title> [--topic <text>]
  thea-admin [--config <file or board folder>] room topic <name> <text>
  thea-admin [--config <file or board folder>] room access <name> <expression | everyone>
  thea-admin [--config <file or board folder>] room log <name> on|off
  thea-admin [--config <file or board folder>] room remove <name> [--yes]
      Chat rooms. <name> is the short name screens use (Chat(\"lobby\"));
      access is a condition such as `admin or coadmin`; a room with a log
      shows latecomers its last lines (off deletes what was kept).
      `remove` puts members in it out; it asks first (a script gives --yes).
  thea-admin [--config <file or board folder>] broadcast <text> [--to <username>]
      Shows <text> to everyone who's online (or to one member), at once on
      a running server. Members who come later do not see it.
  thea-admin [--config <file or board folder>] chat-hours [always | never | <from>-<to>]
      Shows or sets when \"Ask the admin to chat\" rings: at any hour (the
      default), never, or between two times such as 18:00-23:00 in the
      board's time zone. It rings every member holding admin.chat; when
      nobody is there, members may leave a message instead.
  thea-admin [--config <file or board folder>] admin-messages [delete <number>]
      The messages members left for the admin.
  thea-admin [--config <file or board folder>] doc import <file.md> <name> [--replace]
      Turns a Markdown file into the document <name> (<name>.rtext in the
      board's documents folder), for Document(name: ...) on screens.
  thea-admin [--config <file or board folder>] doc check
      Checks every document in the documents folder.

The board is found with --config, else ./thea-server.toml, else
/etc/theabbs/thea-server.toml.";

/// The starter board's screens: in a release `share/theabbs/starter`, in
/// the source tree `starter/` (D-77).
fn starter_screens() -> PathBuf {
    thea_screen::shared::folder(thea_screen::shared::Shared::Starter).join("screens")
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    thea_server::shared_files::share_with_group();
    quiet_on_closed_pipe();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e == USAGE => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("thea-admin: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Ends quietly when the reader of our output goes away (`... | head`),
/// as other command-line tools do, instead of reporting a panic. Exit
/// status 141 is what a shell shows for a tool stopped that way.
fn quiet_on_closed_pipe() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let text = info
            .payload()
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| info.payload().downcast_ref::<&str>().copied())
            .unwrap_or("");
        if text.starts_with("failed printing to stdout") && text.contains("os error 32") {
            std::process::exit(141);
        }
        usual(info);
    }));
}

/// Takes `--flag value` out of `args`.
fn option(args: &mut Vec<String>, flag: &str) -> Result<Option<String>, String> {
    match args.iter().position(|a| a == flag) {
        None => Ok(None),
        Some(i) if i + 1 < args.len() => {
            let v = args.remove(i + 1);
            args.remove(i);
            Ok(Some(v))
        }
        Some(_) => Err(format!("{flag} needs a value")),
    }
}

/// Takes `--flag` out of `args`.
/// Commands renamed by D-83, still accepted by their old names.
const OLD_COMMANDS: [(&str, &str); 4] = [
    ("conference", "forum"),
    ("handles", "usernames"),
    ("paging-hours", "chat-hours"),
    ("sysop-messages", "admin-messages"),
];

fn modern_command(word: &str) -> &str {
    OLD_COMMANDS
        .iter()
        .find(|(old, _)| *old == word)
        .map_or(word, |(_, new)| new)
}

/// Takes `--flag`, `--flag yes` or `--flag no` out of `args`: `None` when
/// it isn't there, so a change to a flag keeps what was not said (A20).
fn yes_no_switch(args: &mut Vec<String>, flag: &str) -> Option<bool> {
    let i = args.iter().position(|a| a == flag)?;
    args.remove(i);
    match args.get(i).map(String::as_str) {
        Some("yes") => {
            args.remove(i);
            Some(true)
        }
        Some("no") => {
            args.remove(i);
            Some(false)
        }
        _ => Some(true),
    }
}

fn switch(args: &mut Vec<String>, flag: &str) -> bool {
    let before = args.len();
    args.retain(|a| a != flag);
    args.len() != before
}

async fn run(mut args: Vec<String>) -> Result<(), String> {
    // `help` as the command (with or without --config), not as a word in
    // a value such as a field's help line (the guide test's A23).
    let words: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| !a.starts_with("--"))
        .collect();
    let help_command = match words.as_slice() {
        ["help"] => true,
        [_, "help"] => args.first().is_some_and(|a| a == "--config"),
        _ => false,
    };
    if help_command || args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("thea-admin {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let config = option(&mut args, "--config")?;
    let name = option(&mut args, "--name")?;
    let screens = option(&mut args, "--screens")?;
    let description = option(&mut args, "--description")?;
    let uses = option(&mut args, "--uses")?;
    let days = option(&mut args, "--days")?;
    let library_files = switch(&mut args, "--library-files");
    let erase = switch(&mut args, "--erase");
    let yes = switch(&mut args, "--yes");
    let bonus = option(&mut args, "--bonus")?
        .map(|n| {
            n.parse::<u32>()
                .ok()
                .filter(|n| *n <= thea_proto::files::MAX_BONUS_MIB)
                .ok_or_else(|| format!("--bonus {n:?} is not a number of MiB"))
        })
        .transpose()?;
    let reason = option(&mut args, "--reason")?;
    let choices = option(&mut args, "--choices")?;
    let shown_to = option(&mut args, "--shown-to")?;
    let kind = option(&mut args, "--kind")?
        .map(|k| {
            // "chat request", as the windows show it, works too (A26).
            Kind::from_name(&k.trim().to_lowercase().replace([' ', '-'], "_"))
                .ok_or_else(|| format!("--kind {k:?} is not a kind of entry (`activity kinds` lists them)"))
        })
        .transpose()?;
    let top = option(&mut args, "--top")?;
    // `--admin` and `--forum` are the words before D-83.
    let admin = switch(&mut args, "--admin") | switch(&mut args, "--sysop");
    let minimum = switch(&mut args, "--minimum");
    let settable = yes_no_switch(&mut args, "--screen-settable");
    let everyone = yes_no_switch(&mut args, "--everyone");
    let replace = switch(&mut args, "--replace");
    let forum = match option(&mut args, "--forum")? {
        Some(f) => Some(f),
        None => option(&mut args, "--conference")?,
    };
    let to = option(&mut args, "--to")?;
    let topic = option(&mut args, "--topic")?;
    let library = option(&mut args, "--library")?;
    let folder = option(&mut args, "--folder")?;
    let title = option(&mut args, "--title")?;
    let writable = option(&mut args, "--writable")?
        .map(|w| yes_no(&w, "--writable"))
        .transpose()?;
    let moderated = option(&mut args, "--moderated")?
        .map(|w| yes_no(&w, "--moderated"))
        .transpose()?;
    let view = option(&mut args, "--view")?
        .map(|v| {
            thea_store::files::View::from_word(&v)
                .ok_or_else(|| format!("--view takes details or thumbnails, not {v:?}"))
        })
        .transpose()?;
    if let Some(a) = args.iter().find(|a| a.starts_with("--")) {
        return Err(format!("unknown option {a}\n\n{USAGE}"));
    }
    let mut words: Vec<&str> = args.iter().map(String::as_str).collect();
    if let Some(first) = words.first_mut() {
        *first = modern_command(first);
    }
    match words.as_slice() {
        ["init", folder] => {
            init(
                Path::new(folder),
                name.as_deref().unwrap_or("My TheaBBS"),
                screens.as_deref().map(Path::new),
            )
            .await
        }
        ["init"] => Err("give a folder; the packaged board is made with `sudo theabbs-setup`".into()),
        ["user", "create", username] => {
            let store = open(config.as_deref()).await?;
            // Allowed (the admin knows who they make), but said first (the
            // guide test's A18).
            let held = store.username_held(username).await.map_err(words_of)?;
            if held {
                println!(
                    "Note: {username} belonged to a member removed in the last {} days. Members may take the new account for the old one: letters the old {username} sent still read \"From {username}\".",
                    thea_store::removal::HOLD_DAYS
                );
            }
            if thea_store::username::is_reserved_in(username, &join::reserved(&store).await) {
                println!(
                    "Note: {username} is a reserved username: nobody may join with it, but you may make it."
                );
            }
            let password = ask_twice(&format!("Password for {username}"))?;
            let u = store
                .create_user(username, &password, admin)
                .await
                .map_err(words_of)?;
            println!("Made {}{}.", u.username, if u.admin { ", an admin" } else { "" });
            if held {
                // The name is taken now: the hold has nothing left to keep.
                store.release_username(&u.username).await.map_err(words_of)?;
            }
            let what = format!("{} made{}", u.username, if u.admin { ", an admin" } else { "" });
            note(&store, Kind::NewMember, Some(u.id), what).await;
            if u.admin {
                let board = thea_server::config::Config::load(&config_path(config.as_deref()))?
                    .board
                    .name;
                if thea_server::starter::welcome(&store, u.id, &board)
                    .await
                    .map_err(words_of)?
                {
                    println!("Posted a welcome topic in General, signed by {}.", u.username);
                }
            }
            Ok(())
        }
        ["user", "password", username] => {
            let store = open(config.as_deref()).await?;
            let u = store
                .user_by_username(username)
                .await
                .map_err(words_of)?
                .ok_or_else(|| format!("no member called {username:?}"))?;
            let password = ask_twice(&format!("Temporary password for {}", u.username))?;
            store
                .set_password(u.id, &password, true)
                .await
                .map_err(words_of)?;
            println!(
                "{} must choose a new password at the next sign-in. Remembered computers ask for it again; a visit already under way carries on.",
                u.username
            );
            note_about(
                &store,
                Kind::Setting,
                Some(u.id),
                None,
                format!("gave {} a temporary password", u.username),
            )
            .await;
            Ok(())
        }
        ["user", "show", username] => {
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            let own = store.own_flags(u.id).await.map_err(words_of)?;
            let allowances = store.allowances(u.id).await.map_err(words_of)?;
            println!("{} (#{})", u.username, u.id);
            if let Some(n) = u.real_name.as_deref().filter(|n| !n.is_empty()) {
                println!("  name:     {n}");
            }
            println!("  approved: {}", if u.approved { "yes" } else { "no, waiting" });
            println!("  template: {}", u.template.as_deref().unwrap_or("none"));
            println!("  flags:    {}", list(&u.flags));
            println!("  own:      {}", list(&own));
            println!("  visits:   {}", u.visits);
            println!("  two-step: {}", if u.two_step { "on" } else { "off" });
            let locks = store
                .sign_in_locks(
                    &thea_store::username::key(&u.username),
                    thea_store::now(),
                    Default::default(),
                )
                .await
                .map_err(words_of)?;
            for l in locks {
                println!(
                    "  locked:   from {} for {} more minute(s), after wrong tries (user unlock lifts it)",
                    l.address,
                    l.seconds.div_ceil(60)
                );
            }
            println!("  credits:  {}", store.balance(u.id).await.map_err(words_of)?);
            let (location, about) = store.profile(u.id).await.map_err(words_of)?;
            if !location.is_empty() {
                println!("  where:    {location}");
            }
            if !about.is_empty() {
                println!("  about:    {about}");
            }
            if store.picture(u.id).await.map_err(words_of)?.is_some() {
                println!("  picture:  yes");
            }
            if store
                .is_hidden(thea_store::moderation::What::Profile, u.id)
                .await
                .map_err(words_of)?
            {
                println!("  profile:  hidden from members (report fine <username> shows it again)");
            }
            let values = store.user_fields(u.id).await.map_err(words_of)?;
            for f in store.profile_fields().await.map_err(words_of)? {
                if let Some((_, v)) = values.iter().find(|(k, _)| *k == f.key) {
                    println!("  {}: {}", f.label, v.replace('\n', " / "));
                }
            }
            let board_tz = json_string(store.setting(TIME_ZONE).await.map_err(words_of)?.as_deref());
            let tz = thea_server::facts::time_zone(u.time_zone.as_deref(), board_tz.as_deref());
            let now = thea_store::now();
            if let Some(e) = u.expires_at {
                // Stored as the midnight after the last day.
                let day = thea_server::stats::date_words(e - 1, &tz);
                if e <= now {
                    println!("  last day: {day} (past)");
                } else {
                    println!("  last day: {day}");
                }
            }
            let starts = thea_server::facts::period_starts(now, &tz, now);
            let periods = thea_store::templates::PERIODS;
            for a in allowances.iter().filter(|a| a.amount.is_some()) {
                let words = |n| thea_server::amounts::words(&a.resource, Some(n));
                let allowed = words(a.amount.unwrap_or(0));
                let Some(n) = periods.iter().position(|p| *p == a.period).filter(|n| *n > 0) else {
                    // Ratios and per-call amounts: nothing to count between calls.
                    println!(
                        "  {}: {allowed} allowed",
                        thea_server::amounts::name(&a.resource, &a.period)
                    );
                    continue;
                };
                if a.resource.starts_with("ratio") {
                    println!(
                        "  {}: {allowed}",
                        thea_server::amounts::name(&a.resource, &a.period)
                    );
                    continue;
                }
                let used = thea_server::facts::usage_since(&store, u.id, starts[n]).await;
                let used = thea_server::facts::used_of(&used, &a.resource);
                let left = (a.amount.unwrap_or(0) - used).max(0);
                println!(
                    "  {}: {allowed} allowed, {} used, {} left",
                    thea_server::amounts::name(&a.resource, &a.period),
                    words(used),
                    words(left)
                );
            }
            Ok(())
        }
        ["user", "flag", username, changes @ ..] if !changes.is_empty() => {
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            for c in changes {
                let (add, flag) = match c.split_at_checked(1) {
                    Some(("+", f)) => (true, f),
                    Some(("-", f)) => (false, f),
                    _ => return Err(format!("{c:?}: write +flag to give it or -flag to take it away")),
                };
                if add && store.flag_definition(flag).await.map_err(words_of)?.is_none() {
                    println!(
                        "Note: no flag \"{flag}\" is defined (`flag list` shows them). It is given anyway; screens can test it."
                    );
                }
                let changed = if add {
                    store.add_flag(u.id, flag).await
                } else {
                    store.remove_flag(u.id, flag).await
                }
                .map_err(words_of)?;
                let flag = flag.to_ascii_lowercase();
                if changed {
                    let text = if add {
                        format!("gave the flag {flag} to {}", u.username)
                    } else {
                        format!("took the flag {flag} from {}", u.username)
                    };
                    note_about(&store, Kind::Setting, Some(u.id), None, text).await;
                }
                println!(
                    "{}",
                    match (add, changed) {
                        (true, true) => format!("{} now has {flag}.", u.username),
                        (true, false) => format!("{} already had {flag}.", u.username),
                        (false, true) => format!("{} no longer has {flag}.", u.username),
                        (false, false) => format!(
                            "{} does not hold {flag} themselves (a flag from their template stays).",
                            u.username
                        ),
                    }
                );
            }
            Ok(())
        }
        ["user", "template", username, template @ ..] if !template.is_empty() => {
            // The rest is one name, so `new member` works unquoted (A11).
            let template = &template.join(" ");
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            let t = find_template(&store, template).await?;
            let own = store.own_flags(u.id).await.map_err(words_of)?;
            let how = if minimum { Apply::Minimum } else { Apply::Absolute };
            store.apply_template(u.id, t.id, how).await.map_err(words_of)?;
            let text = if minimum {
                format!("gave {} at least what {} gives", u.username, t.name)
            } else {
                format!("put {} on {}", u.username, t.name)
            };
            note_about(&store, Kind::Setting, Some(u.id), None, text).await;
            if minimum {
                println!("{} has at least what {} gives.", u.username, t.name);
            } else {
                println!("{} is now on {}.", u.username, t.name);
                if !own.is_empty() {
                    println!("Their own flags were removed: {}.", own.join(", "));
                }
            }
            Ok(())
        }
        ["template", "list"] => {
            let store = open(config.as_deref()).await?;
            for t in store.templates().await.map_err(words_of)? {
                println!("{:<20} {}", t.name, t.description);
            }
            Ok(())
        }
        ["template", "show", name @ ..] if !name.is_empty() => {
            let name = &name.join(" ");
            let store = open(config.as_deref()).await?;
            let t = find_template(&store, name).await?;
            println!("{}: {}", t.name, t.description);
            println!("  flags:   {}", list(&t.flags));
            if t.start_balance > 0 {
                println!("  starting balance: {}", credits_words(t.start_balance));
            }
            println!(
                "  screens may apply it: {}",
                if t.screen_applicable { "yes" } else { "no" }
            );
            if t.allowances.is_empty() {
                println!("  allowed: everything, without limit");
            }
            for a in &t.allowances {
                let amount = thea_server::amounts::words(&a.resource, a.amount);
                println!(
                    "  {}: {amount}  ({} {})",
                    thea_server::amounts::name(&a.resource, &a.period),
                    a.resource,
                    a.period
                );
            }
            Ok(())
        }
        ["template", "create", name] => {
            let store = open(config.as_deref()).await?;
            let t = store
                .create_template(name, description.as_deref().unwrap_or(""))
                .await
                .map_err(words_of)?;
            println!("Made the template {}.", t.name);
            // Every template change is in the activity log (A8).
            note(
                &store,
                Kind::Setting,
                None,
                format!("made the template {}", t.name),
            )
            .await;
            Ok(())
        }
        ["template", "flags", name] => {
            // Alone it shows them: clearing them all takes `none` (#54).
            let store = open(config.as_deref()).await?;
            let t = find_template(&store, name).await?;
            println!(
                "{} gives: {}.",
                t.name,
                if t.flags.is_empty() {
                    "no flags".into()
                } else {
                    t.flags.join(", ")
                }
            );
            Ok(())
        }
        ["template", "flags", name, flags @ ..] => {
            let store = open(config.as_deref()).await?;
            let t = find_template(&store, name).await?;
            let flags: Vec<&str> = if flags == ["none"] {
                Vec::new()
            } else {
                flags.to_vec()
            };
            for f in &flags {
                if store.flag_definition(f).await.map_err(words_of)?.is_none() {
                    println!(
                        "Note: no flag \"{f}\" is defined (`flag list` shows them). It is given anyway."
                    );
                }
            }
            let flags = flags.as_slice();
            store.set_template_flags(t.id, flags).await.map_err(words_of)?;
            let gives = if flags.is_empty() {
                "no flags".to_string()
            } else {
                flags.join(", ").to_ascii_lowercase()
            };
            println!("{} gives: {gives}.", t.name);
            let members = store.template_members(t.id).await.map_err(words_of)?;
            note(
                &store,
                Kind::Setting,
                None,
                format!(
                    "the template {} gives {gives} now ({} on it)",
                    t.name,
                    count(members, "member", "members")
                ),
            )
            .await;
            Ok(())
        }
        ["template", "allow", name, resource, period, amount @ ..] if !amount.is_empty() => {
            // `10 MB` works unquoted, as the guide writes it (A11).
            let amount = &amount.join(" ");
            let store = open(config.as_deref()).await?;
            let t = find_template(&store, name).await?;
            let amount = thea_server::amounts::parse(resource, amount)?;
            store
                .set_template_allowance(t.id, resource, period, amount)
                .await
                .map_err(words_of)?;
            let words = thea_server::amounts::words(resource, amount);
            let what = thea_server::amounts::name(resource, period);
            println!("{}: {what} is {words}.", t.name);
            note(
                &store,
                Kind::Setting,
                None,
                format!("the template {}: {what} is {words}", t.name),
            )
            .await;
            Ok(())
        }
        ["template", "screens", name, on @ ("on" | "off")] => {
            let store = open(config.as_deref()).await?;
            let t = find_template(&store, name).await?;
            store
                .set_template_screen_applicable(t.id, *on == "on")
                .await
                .map_err(words_of)?;
            let may = if *on == "on" { "may" } else { "may not" };
            note(
                &store,
                Kind::Setting,
                None,
                format!("screens {may} apply {}", t.name),
            )
            .await;
            println!("Screens {may} apply {}.", t.name);
            Ok(())
        }
        ["flag", "list"] => {
            let store = open(config.as_deref()).await?;
            for d in store.flag_definitions().await.map_err(words_of)? {
                let mut notes = Vec::new();
                if d.screen_settable {
                    notes.push("screens may set it");
                }
                if d.granted_to_all {
                    notes.push("everyone has it");
                }
                let notes = if notes.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", notes.join(", "))
                };
                println!("{:<16} {}{notes}", d.name, d.description);
            }
            Ok(())
        }
        ["flag", "define", name] => {
            let store = open(config.as_deref()).await?;
            let old = store.flag_definition(name).await.map_err(words_of)?;
            let d = FlagDefinition {
                name: name.to_string(),
                description: description
                    .or_else(|| old.as_ref().map(|o| o.description.clone()))
                    .unwrap_or_default(),
                granted_to_all: everyone.unwrap_or_else(|| old.as_ref().is_some_and(|o| o.granted_to_all)),
                screen_settable: settable.unwrap_or_else(|| old.as_ref().is_some_and(|o| o.screen_settable)),
            };
            store.define_flag(&d).await.map_err(words_of)?;
            let verb = if old.is_some() { "changed" } else { "defined" };
            let mut text = format!("{verb} the flag {}", name.to_ascii_lowercase());
            if d.granted_to_all {
                text.push_str(", which everyone has");
            }
            if d.screen_settable {
                text.push_str(", which screens may set");
            }
            note(&store, Kind::Setting, None, text.clone()).await;
            println!("{}.", capitalized(&text));
            Ok(())
        }
        ["join"] => {
            let store = open(config.as_deref()).await?;
            let m = join::join_mode(&store).await;
            println!("Join mode: {m}: {}.", m.explain());
            walled_note(&store).await;
            Ok(())
        }
        ["join", "template", name @ ..] => {
            // Which template members get on joining or approval (A13).
            use thea_server::session::{DEFAULT_NEW_MEMBER_TEMPLATE, NEW_MEMBER_TEMPLATE};
            let store = open(config.as_deref()).await?;
            if name.is_empty() {
                let now = json_string(
                    store
                        .setting(NEW_MEMBER_TEMPLATE)
                        .await
                        .map_err(words_of)?
                        .as_deref(),
                )
                .unwrap_or_else(|| DEFAULT_NEW_MEMBER_TEMPLATE.to_string());
                println!("New members get the template {now} when they join or are approved.");
                return Ok(());
            }
            let t = find_template(&store, &name.join(" ")).await?;
            if t.name.contains(['"', '\\']) {
                return Err(format!("{:?}: pick a template name without quotes", t.name));
            }
            store
                .set_setting(NEW_MEMBER_TEMPLATE, &format!("\"{}\"", t.name))
                .await
                .map_err(words_of)?;
            println!(
                "New members get the template {} when they join or are approved. Members already on the board keep theirs.",
                t.name
            );
            note(
                &store,
                Kind::Setting,
                None,
                format!("new members get the template {}", t.name),
            )
            .await;
            Ok(())
        }
        ["join", mode] => {
            let m = JoinMode::parse(mode)
                .ok_or_else(|| format!("{mode:?} is not a join mode: open, approval, invite or closed"))?;
            let store = open(config.as_deref()).await?;
            join::set_join_mode(&store, m).await.map_err(words_of)?;
            println!("Join mode: {m}: {}.", m.explain());
            note(&store, Kind::Setting, None, format!("join mode set to {m}")).await;
            walled_note(&store).await;
            Ok(())
        }
        ["user", "expires", username, when] => {
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            let board_tz = json_string(store.setting(TIME_ZONE).await.map_err(words_of)?.as_deref());
            let tz = thea_server::facts::time_zone(None, board_tz.as_deref());
            let at = thea_server::facts::last_day(when, &tz)?;
            store.set_expires(u.id, at).await.map_err(words_of)?;
            let what = at.map_or("never expires".to_string(), |_| format!("works through {when}"));
            println!("{} {what}.", u.username);
            if let Some(n) = thea_server::expiry::last_day_note(&store, u.id, at).await {
                println!("Note: {n}");
            }
            // Filed under the member, who is named there already (A27).
            note(&store, Kind::Setting, Some(u.id), format!("last day: {what}")).await;
            Ok(())
        }
        ["user", "wait", username] => {
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            store.set_awaiting_approval(u.id, true).await.map_err(words_of)?;
            println!(
                "{} is back in the waiting room until `user approve {}`.",
                u.username, u.username
            );
            note(
                &store,
                Kind::Setting,
                Some(u.id),
                format!("{} back in the waiting room", u.username),
            )
            .await;
            Ok(())
        }
        ["expired"] => {
            let store = open(config.as_deref()).await?;
            let v = json_string(
                store
                    .setting(thea_server::session::EXPIRED)
                    .await
                    .map_err(words_of)?
                    .as_deref(),
            );
            println!("{}", expired_line(v.as_deref()));
            Ok(())
        }
        ["expired", what @ ..] if !what.is_empty() => {
            let joined = what.join(" ");
            let what = &joined.as_str();
            let store = open(config.as_deref()).await?;
            let value = match *what {
                "keep" => "null".to_string(),
                "refuse" => "\"refuse\"".to_string(),
                name => {
                    let t = find_template(&store, name).await?;
                    if t.name.contains(['"', '\\']) {
                        return Err(format!("{:?}: pick a template name without quotes", t.name));
                    }
                    format!("\"{}\"", t.name)
                }
            };
            store
                .set_setting(thea_server::session::EXPIRED, &value)
                .await
                .map_err(words_of)?;
            let line = expired_line(json_string(Some(&value)).as_deref());
            println!("{line}");
            note(&store, Kind::Setting, None, format!("expired accounts: {what}")).await;
            Ok(())
        }
        ["user", "list", rest @ ..] if rest.len() <= 1 => {
            let store = open(config.as_deref()).await?;
            let search = rest.first().copied().unwrap_or("");
            let list = store.members(search).await.map_err(words_of)?;
            if list.is_empty() {
                println!(
                    "No members{}.",
                    if search.is_empty() {
                        String::new()
                    } else {
                        format!(" match {search:?}")
                    }
                );
            }
            let board_tz = json_string(store.setting(TIME_ZONE).await.map_err(words_of)?.as_deref());
            let tz = thea_server::facts::time_zone(None, board_tz.as_deref());
            for m in list {
                let last = m.last_visit_at.map_or("never visited".to_string(), |t| {
                    format!("last visit {}", thea_server::live::when(t, &tz))
                });
                let waiting = if m.approved { "" } else { ", waiting for approval" };
                println!(
                    "  {:<20} {:<12} {:>11}, {last}{waiting}",
                    m.username,
                    m.template.as_deref().unwrap_or("-"),
                    count(m.visits, "visit", "visits")
                );
            }
            Ok(())
        }
        ["user", "pending"] => {
            let store = open(config.as_deref()).await?;
            let list = store.awaiting_approval().await.map_err(words_of)?;
            if list.is_empty() {
                println!("Nobody is waiting for approval.");
            }
            for h in list {
                println!("{h}");
            }
            Ok(())
        }
        ["user", "approve", username] => {
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            let Some(a) = join::approve(&store, &u).await? else {
                println!("{} is already approved.", u.username);
                return Ok(());
            };
            println!("Approved {}: they are now on {}.", u.username, a.template);
            if a.credits > 0 {
                println!("They start with {}.", credits_words(a.credits));
            }
            let what = format!("{} approved, now on {}", u.username, a.template);
            note(&store, Kind::Approved, Some(u.id), what).await;
            Ok(())
        }
        ["invite", "create"] => {
            let uses = match &uses {
                Some(n) => n.parse().map_err(|_| format!("--uses {n:?} is not a number"))?,
                None => 1,
            };
            let days = match days.as_deref() {
                // 0 is no end date, as in thea-conf.
                Some("never" | "0") => None,
                Some(n) => Some(n.parse().map_err(|_| format!("--days {n:?} is not a number"))?),
                None => Some(14),
            };
            let store = open(config.as_deref()).await?;
            let code = store.create_invite(uses, days, None).await.map_err(words_of)?;
            let number = store.invites().await.map_err(words_of)?.last().map(|i| i.id);
            println!("{code}");
            if let Some(n) = number {
                println!("Invitation #{n}: `invite revoke {n}` withdraws it.");
            }
            println!(
                "Good for {uses} join{}{}. This is the only time it is shown.",
                if uses == 1 { "" } else { "s" },
                days.map_or(String::new(), |d| format!(
                    ", for {d} day{}",
                    if d == 1 { "" } else { "s" }
                ))
            );
            // Made while it can't be used: say so (S16).
            if join::walled_garden(&store).await {
                println!("The walled garden is on, so this code works only once you turn it off.");
            } else {
                let mode = join::join_mode(&store).await;
                if mode != join::JoinMode::Invite {
                    println!(
                        "Joining is `{mode}`, so nobody is asked for a code; it counts once you set `join invite`."
                    );
                }
            }
            Ok(())
        }
        ["invite", "list"] => {
            let store = open(config.as_deref()).await?;
            let list = store.invites().await.map_err(words_of)?;
            if list.is_empty() {
                println!("No invitations can be used.");
            }
            let now = thea_store::now();
            for i in list {
                let left = i.expires_at.map_or("no end date".to_string(), |e| {
                    let d = ((e - now).max(0) + 86_399) / 86_400;
                    format!("{d} day{} left", if d == 1 { "" } else { "s" })
                });
                println!(
                    "#{}  {} use{} left, {left}",
                    i.id,
                    i.uses_left,
                    if i.uses_left == 1 { "" } else { "s" }
                );
            }
            Ok(())
        }
        ["invite", "revoke", n] => {
            let id: i64 = n
                .trim_start_matches('#')
                .parse()
                .map_err(|_| format!("{n:?} is not a number"))?;
            let store = open(config.as_deref()).await?;
            if store.revoke_invite(id).await.map_err(words_of)? {
                println!("Invitation #{id} can no longer be used.");
                Ok(())
            } else {
                Err(format!("there is no invitation #{id}"))
            }
        }
        ["user", "remove", username] => {
            use thea_server::removal::{self, How};
            let store = open(config.as_deref()).await?;
            let board = thea_server::config::Config::load(&config_path(config.as_deref()))?;
            let u = store
                .user_by_username(username)
                .await
                .map_err(words_of)?
                .ok_or_else(|| format!("no member called {username:?}"))?;
            let how = if erase { How::Erase } else { How::Remove };
            // Refused before asking when it can't be done (the only admin).
            removal::check(&store, u.id).await?;
            if erase && !yes {
                sure_to_erase(&store, &u).await?;
            } else if !erase {
                sure(Some(remove_areas::member_question(&u.username)), &u.username, yes)?;
            }
            let r = removal::remove(&store, &board, u.id, how).await?;
            println!("{}", r.text);
            note(&store, Kind::Setting, None, r.log).await;
            Ok(())
        }
        ["user", "two-step", username, "off"] => {
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            if !u.two_step {
                println!("Two-step sign-in is already off for {}.", u.username);
                return Ok(());
            }
            store.set_totp_secret(u.id, None).await.map_err(words_of)?;
            println!(
                "Two-step sign-in is off for {}: the password alone logs them in. Computers they told to remember them still log them in.",
                u.username
            );
            note_about(
                &store,
                Kind::Setting,
                Some(u.id),
                None,
                format!("turned two-step sign-in off for {}", u.username),
            )
            .await;
            Ok(())
        }
        ["user", "unlock", username] => {
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            let n = store
                .sign_in_unlock(&thea_store::username::key(&u.username))
                .await
                .map_err(words_of)?;
            if n == 0 {
                println!("{} has no wrong tries to forget: nothing is locked.", u.username);
            } else {
                println!("{} may sign in again from everywhere.", u.username);
                note_about(
                    &store,
                    Kind::Setting,
                    Some(u.id),
                    None,
                    format!("lifted the sign-in lock on {}", u.username),
                )
                .await;
            }
            Ok(())
        }
        ["two-step"] => {
            let store = open(config.as_deref()).await?;
            let r = twostep::required(&store).await;
            println!("Two-step sign-in: {r}: {}.", r.explain());
            Ok(())
        }
        ["two-step", word] => {
            let r =
                Required::parse(word).ok_or_else(|| format!("{word:?} is not none, admins or everyone"))?;
            let store = open(config.as_deref()).await?;
            twostep::set_required(&store, r).await.map_err(words_of)?;
            println!("Two-step sign-in: {r}: {}.", r.explain());
            note(
                &store,
                Kind::Setting,
                None,
                format!("set two-step sign-in to {r}"),
            )
            .await;
            Ok(())
        }
        ["permission"] | ["permission", "list"] if library.is_some() => {
            let store = open(config.as_deref()).await?;
            let scope = permission_scope(&store, None, library.as_deref()).await?;
            for p in LIBRARY_PERMISSIONS {
                let e = store.permission(scope, p).await.map_err(words_of)?;
                println!("{p:<15} {e}");
            }
            Ok(())
        }
        ["permission"] | ["permission", "list"] if forum.is_some() => {
            let store = open(config.as_deref()).await?;
            let scope = permission_scope(&store, forum.as_deref(), None).await?;
            for p in FORUM_PERMISSIONS {
                let e = store.permission(scope, p).await.map_err(words_of)?;
                println!("{p:<15} {e}");
            }
            Ok(())
        }
        ["permission"] | ["permission", "list"] => {
            let store = open(config.as_deref()).await?;
            let rows = store.permissions().await.map_err(words_of)?;
            for p in ADMIN_POWERS.iter().chain(&AREA_PERMISSIONS) {
                match rows.iter().find(|r| r.scope == "system" && r.permission == *p) {
                    Some(r) => println!("{p:<15} {}", r.expression),
                    None => println!("{p:<15} {}  (default)", default_expression(p)),
                }
            }
            Ok(())
        }
        ["permission", "set", p, expression] => {
            if !is_permission(p) {
                return Err(format!("{p:?} is not a permission (see: permission list)"));
            }
            thea_expr::Expression::condition(expression, &thea_expr::check::Builtin)
                .map_err(|e| format!("{expression:?}: {e}"))?;
            let store = open(config.as_deref()).await?;
            let scope = permission_scope(&store, forum.as_deref(), library.as_deref()).await?;
            store
                .set_permission(scope, p, expression)
                .await
                .map_err(words_of)?;
            let place = scope_words(forum.as_deref(), library.as_deref());
            note(
                &store,
                Kind::Setting,
                None,
                format!("set {p} {place} to {}", expression.trim()),
            )
            .await;
            println!("{p}: {}", expression.trim());
            // A flag nobody defined is likely a typo (the guide test's A29).
            for f in flags_named(expression) {
                if store.flag_definition(&f).await.map_err(words_of)?.is_none() {
                    println!(
                        "Note: no flag \"{f}\" is defined (`flag list` shows them). It works once someone holds it."
                    );
                }
            }
            Ok(())
        }
        ["permission", "clear", p] => {
            if !is_permission(p) {
                return Err(format!("{p:?} is not a permission (see: permission list)"));
            }
            let store = open(config.as_deref()).await?;
            let scope = permission_scope(&store, forum.as_deref(), library.as_deref()).await?;
            store.clear_permission(scope, p).await.map_err(words_of)?;
            let place = scope_words(forum.as_deref(), library.as_deref());
            note(&store, Kind::Setting, None, format!("cleared {p} {place}")).await;
            match store.permission_set(scope, p).await.map_err(words_of)? {
                Some(e) => println!("{p}: {e}  (from the whole board)"),
                None => println!("{p}: {}  (default)", default_expression(p)),
            }
            Ok(())
        }
        ["forum"] | ["forum", "list"] => {
            let store = open(config.as_deref()).await?;
            let list = store.forums().await.map_err(words_of)?;
            if list.is_empty() {
                println!("No forums yet: forum create <name> <title>");
            }
            for c in list {
                println!(
                    "{:<16} {}{}",
                    c.name,
                    c.title,
                    if c.description.is_empty() {
                        String::new()
                    } else {
                        format!(" \u{2014} {}", c.description)
                    }
                );
            }
            Ok(())
        }
        ["forum", "create", name, title] => {
            let store = open(config.as_deref()).await?;
            let c = store.create_forum(name, title).await.map_err(words_of)?;
            if let Some(d) = &description {
                store
                    .rename_forum(&c.name, &c.title, Some(d))
                    .await
                    .map_err(words_of)?;
            }
            println!(
                "Made the forum {} ({}). Screens open it with OpenForums(forum: {:?}, title: ...).",
                c.name, c.title, c.name
            );
            note(&store, Kind::Setting, None, format!("made the forum {}", c.name)).await;
            Ok(())
        }
        ["forum", "rename", name, title] => {
            let store = open(config.as_deref()).await?;
            store
                .rename_forum(name, title, description.as_deref())
                .await
                .map_err(words_of)?;
            println!("{name} is now called {}.", title.trim());
            let mut did = format!("retitled the forum {name} \"{}\"", title.trim());
            if description.is_some() {
                did.push_str(" and changed its description");
            }
            note(&store, Kind::Setting, None, did).await;
            Ok(())
        }
        ["forum", "remove", name] => {
            let store = open(config.as_deref()).await?;
            let f = store
                .forum_by_name(name)
                .await
                .map_err(words_of)?
                .ok_or_else(|| format!("there is no forum called {name:?} (see: forum list)"))?;
            let question = remove_areas::forum_question(&store, f.id).await?;
            sure(question, &f.name, yes)?;
            let done = remove_areas::forum(&store, f.id).await?;
            println!("{}", done.text);
            note(&store, Kind::Setting, None, done.log).await;
            Ok(())
        }
        ["room", "remove", name] => {
            let store = open(config.as_deref()).await?;
            let r = store
                .room_by_name(name)
                .await
                .map_err(words_of)?
                .ok_or_else(|| format!("there is no chat room called {name:?} (see: room list)"))?;
            let question = remove_areas::room_question(&store, r.id).await?;
            sure(question, &r.name, yes)?;
            let done = remove_areas::room(&store, r.id).await?;
            println!("{}", done.text);
            note(&store, Kind::Setting, None, done.log).await;
            Ok(())
        }
        ["template", "remove", name @ ..] if !name.is_empty() => {
            let name = &name.join(" ");
            let store = open(config.as_deref()).await?;
            let t = find_template(&store, name).await?;
            let question = remove_areas::template_question(&store, t.id).await?;
            sure(question, &t.name, yes)?;
            let done = remove_areas::template(&store, t.id).await?;
            println!("{}", done.text);
            note(&store, Kind::Setting, None, done.log).await;
            Ok(())
        }
        ["flag", "remove", name] => {
            let store = open(config.as_deref()).await?;
            let question = remove_areas::flag_question(&store, name).await?;
            let name = name.to_ascii_lowercase();
            sure(question, &name, yes)?;
            let done = remove_areas::flag(&store, &name).await?;
            println!("{}", done.text);
            note(&store, Kind::Setting, None, done.log).await;
            Ok(())
        }
        ["forum", "order", names @ ..] if !names.is_empty() => {
            let store = open(config.as_deref()).await?;
            store.order_forums(names).await.map_err(words_of)?;
            let list: Vec<String> = store
                .forums()
                .await
                .map_err(words_of)?
                .into_iter()
                .map(|c| c.name)
                .collect();
            println!("In order: {}.", list.join(", "));
            let did = format!("put the forums in order: {}", list.join(", "));
            note(&store, Kind::Setting, None, did).await;
            Ok(())
        }
        ["library"] | ["library", "list"] => {
            let store = open(config.as_deref()).await?;
            let list = store.libraries(None).await.map_err(words_of)?;
            if list.is_empty() {
                println!("No libraries yet: library create <name> <title>");
            }
            let forums = store.forums().await.map_err(words_of)?;
            for l in list {
                let conf = forums
                    .iter()
                    .find(|c| c.id == l.forum_id)
                    .map_or("?", |c| c.name.as_str());
                let files = store.files(l.id, true, None).await.map_err(words_of)?.len();
                println!(
                    "{:<16} {:<24} {:>11}  in {conf}{}",
                    l.name,
                    l.title,
                    count(files as i64, "file", "files"),
                    match (l.writable, l.moderated) {
                        (false, _) => "",
                        (true, true) => ", uploads allowed",
                        (true, false) => ", uploads allowed unmoderated",
                    }
                );
            }
            Ok(())
        }
        ["library", "create", name, title] => {
            let (cfg, store) = open_board(config.as_deref()).await?;
            let conf = forum.as_deref().unwrap_or("main");
            let Some(c) = store.forum_by_name(conf).await.map_err(words_of)? else {
                return Err(format!("there is no forum called {conf:?} (see: forum list)"));
            };
            let path = folder
                .clone()
                .unwrap_or_else(|| thea_server::files::default_path(name));
            sure(thea_server::files::outside_question(&cfg, &path), name, yes)?;
            let l = store
                .create_library(c.id, name, title, &path, writable.unwrap_or(false))
                .await
                .map_err(words_of)?;
            if let Some(d) = &description {
                store
                    .set_library(l.id, None, Some(d), None, None)
                    .await
                    .map_err(words_of)?;
            }
            if let Some(v) = view {
                store.set_library_view(l.id, v).await.map_err(words_of)?;
            }
            if let Some(m) = moderated {
                store.set_library_moderated(l.id, m).await.map_err(words_of)?;
            }
            let dir = thea_server::files::folder(&cfg, &l);
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            println!(
                "Made the library {} ({}) in {}, folder {}.\nPut files there and run: library scan {}",
                l.name,
                l.title,
                c.name,
                dir.display(),
                l.name
            );
            let did = format!("made the library {} in {}", l.name, c.name);
            note(&store, Kind::Setting, None, did).await;
            Ok(())
        }
        ["library", "show", name] => {
            let (cfg, store) = open_board(config.as_deref()).await?;
            let l = find_library(&store, name).await?;
            let files = store.files(l.id, true, None).await.map_err(words_of)?;
            let pending = files.iter().filter(|f| f.status == FileStatus::Pending).count();
            let missing = files.iter().filter(|f| f.missing).count();
            let bytes: i64 = files.iter().map(|f| f.size).sum();
            println!("{}: {}", l.name, l.title);
            if !l.description.is_empty() {
                println!("  {}", l.description);
            }
            println!("  folder:  {}", thea_server::files::folder(&cfg, &l).display());
            if let Ok(Some(f)) = store.forum(l.forum_id).await {
                println!("  forum (--forum): {}", f.name);
            }
            println!(
                "  uploads (--writable): {}",
                if l.writable { "allowed" } else { "not allowed" }
            );
            println!(
                "  moderated: {}",
                if l.moderated {
                    "yes: uploads wait for a moderator"
                } else {
                    "no: uploads are approved at once"
                }
            );
            println!("  shown as (--view): {}", l.view.word());
            println!(
                "  price:   {}",
                if l.price > 0 {
                    format!("{} a download, unless a file has its own", credits_words(l.price))
                } else {
                    "free, unless a file has its own".into()
                }
            );
            println!(
                "  files:   {} ({}), {pending} waiting for approval, {missing} missing",
                files.len(),
                thea_server::files::size_words(u64::try_from(bytes).unwrap_or(0))
            );
            let scope = Scope::Library {
                id: l.id,
                forum: l.forum_id,
            };
            println!("  who may (permission set ... --library {}):", l.name);
            for p in LIBRARY_PERMISSIONS {
                println!(
                    "    {p:<13} {}",
                    store.permission(scope, p).await.map_err(words_of)?
                );
            }
            Ok(())
        }
        ["library", "set", name] => {
            let (cfg, store) = open_board(config.as_deref()).await?;
            let l = find_library(&store, name).await?;
            if title.is_none()
                && description.is_none()
                && folder.is_none()
                && writable.is_none()
                && moderated.is_none()
                && view.is_none()
                && forum.is_none()
            {
                return Err(
                    "give --title, --description, --folder, --forum <name>, --writable yes|no, --moderated yes|no or --view details|thumbnails"
                        .into(),
                );
            }
            let new_forum = match forum.as_deref() {
                Some(f) => Some(
                    store
                        .forum_by_name(f)
                        .await
                        .map_err(words_of)?
                        .ok_or_else(|| format!("there is no forum called {f:?} (see: forum list)"))?,
                ),
                None => None,
            };
            if let Some(f) = folder.as_deref() {
                sure(thea_server::files::outside_question(&cfg, f), &l.name, yes)?;
                let all = store.libraries(None).await.map_err(words_of)?;
                thea_server::files::new_folder(&cfg, &all, l.id, f)?;
            }
            if let Some(v) = view {
                store.set_library_view(l.id, v).await.map_err(words_of)?;
            }
            if let Some(m) = moderated {
                store.set_library_moderated(l.id, m).await.map_err(words_of)?;
            }
            if let Some(f) = &new_forum {
                store.set_library_forum(l.id, f.id).await.map_err(words_of)?;
            }
            store
                .set_library(
                    l.id,
                    title.as_deref(),
                    description.as_deref(),
                    folder.as_deref(),
                    writable,
                )
                .await
                .map_err(words_of)?;
            let l = find_library(&store, name).await?;
            println!(
                "{}: {}, folder {}, uploads {}{}, shown as {}.",
                l.name,
                l.title,
                thea_server::files::folder(&cfg, &l).display(),
                if l.writable { "allowed" } else { "not allowed" },
                if l.moderated { "" } else { " (unmoderated)" },
                l.view.word()
            );
            if folder.is_some() {
                println!("Run `library scan {}` to read the new folder.", l.name);
            }
            let mut did = Vec::new();
            if let Some(t) = &title {
                did.push(format!("title \"{}\"", t.trim()));
            }
            if description.is_some() {
                did.push("description".to_string());
            }
            if folder.is_some() {
                let f = thea_server::files::folder(&cfg, &l);
                did.push(format!("folder {}", f.display()));
            }
            if let Some(w) = writable {
                did.push(format!("uploads {}", if w { "allowed" } else { "not allowed" }));
            }
            if let Some(m) = moderated {
                did.push(format!(
                    "uploads {}",
                    if m {
                        "wait for approval"
                    } else {
                        "approved at once"
                    }
                ));
            }
            if let Some(v) = view {
                did.push(format!("shown as {}", v.word()));
            }
            if let Some(f) = &new_forum {
                println!("It is in the forum {} now.", f.name);
                did.push(format!("forum {}", f.name));
            }
            let did = format!("library {}: changed {}", l.name, did.join(", "));
            note(&store, Kind::Setting, None, did).await;
            Ok(())
        }
        ["library", "remove", name] => {
            let (cfg, store) = open_board(config.as_deref()).await?;
            let l = find_library(&store, name).await?;
            let question = remove_areas::library_question(&store, l.id).await?;
            sure(question, &l.name, yes)?;
            let done = remove_areas::library(&store, &cfg, l.id).await?;
            println!("{}", done.text);
            note(&store, Kind::Setting, None, done.log).await;
            Ok(())
        }
        ["library", "scan", names @ ..] => {
            let (cfg, store) = open_board(config.as_deref()).await?;
            let list = if names.is_empty() {
                store.libraries(None).await.map_err(words_of)?
            } else {
                let mut v = Vec::new();
                for n in names {
                    v.push(find_library(&store, n).await?);
                }
                v
            };
            for l in list {
                let done = thea_server::files::scan(&store, &cfg, &l)
                    .await
                    .map_err(|e| format!("{}: {e}", l.name))?;
                println!(
                    "{}: {} added, {} changed, {} missing, {} back, {} skipped.",
                    l.name,
                    done.added.len(),
                    done.changed.len(),
                    done.missing.len(),
                    done.back.len(),
                    done.skipped.len()
                );
                for (what, list) in [
                    ("added", &done.added),
                    ("changed", &done.changed),
                    ("missing", &done.missing),
                    ("back", &done.back),
                ] {
                    // A big folder's names would scroll everything else away;
                    // `file list` has them all. Skipped ones all show: their
                    // reasons need reading.
                    const SHOWN: usize = 20;
                    for n in list.iter().take(SHOWN) {
                        println!("  {what:<8} {n}");
                    }
                    if list.len() > SHOWN {
                        println!("  {what:<8} and {} more", list.len() - SHOWN);
                    }
                }
                for (n, why) in &done.skipped {
                    println!("  skipped  {n}: {why}");
                }
            }
            Ok(())
        }
        ["file", "list", lib] => {
            let store = open(config.as_deref()).await?;
            let l = find_library(&store, lib).await?;
            let files = store.files(l.id, true, None).await.map_err(words_of)?;
            if files.is_empty() {
                println!(
                    "{} has no files. Put some in its folder and run: library scan {}",
                    l.name, l.name
                );
            }
            for f in files {
                println!("{}", file_line(&f, l.price));
            }
            Ok(())
        }
        ["file", "pending"] => {
            let (cfg, store) = open_board(config.as_deref()).await?;
            let files = store.pending_files().await.map_err(words_of)?;
            if files.is_empty() {
                println!("No files are waiting for approval.");
            }
            for f in files {
                let (lib, price) = store
                    .library(f.library_id)
                    .await
                    .map_err(words_of)?
                    .map_or_else(|| ("?".to_string(), 0), |l| (l.name, l.price));
                println!("{lib:<16} {}", file_line(&f, price));
                for other in thea_server::files::looks_like(&store, &cfg, &f).await {
                    // The list may end "and 3 more" (T21).
                    if other.starts_with("and ") {
                        println!("{:<16}   {other}", "");
                    } else {
                        println!("{:<16}   looks like {other}", "");
                    }
                }
            }
            Ok(())
        }
        ["file", "show", lib, name] => {
            let store = open(config.as_deref()).await?;
            let (_, f) = find_file(&store, lib, name).await?;
            println!("{}", f.name);
            if !f.title.is_empty() {
                println!("  title:       {}", f.title);
            }
            if let Ok(doc) = thea_rtext::Doc::from_cbor(&f.description)
                && !f.description.is_empty()
            {
                for line in thea_rtext::plain(&doc).lines() {
                    println!("  | {line}");
                }
            }
            println!(
                "  size:        {}",
                thea_server::files::size_words(u64::try_from(f.size).unwrap_or(0))
            );
            println!("  BLAKE3:      {}", hex(&f.hash));
            println!("  uploaded by: {}", f.uploader.as_deref().unwrap_or("nobody"));
            println!("  downloads:   {}", f.download_count);
            let lib_price = store
                .library(f.library_id)
                .await
                .map_err(words_of)?
                .map_or(0, |l| l.price);
            println!(
                "  price:       {}",
                match (f.price, lib_price) {
                    (0, 0) => "free".to_string(),
                    (0, p) => format!("{} (the library's)", credits_words(p)),
                    (p, _) => credits_words(p),
                }
            );
            println!(
                "  status:      {}{}",
                match f.status {
                    FileStatus::Pending => "waiting for approval",
                    FileStatus::Approved => "approved",
                },
                if f.missing {
                    ", missing from the folder"
                } else {
                    ""
                }
            );
            Ok(())
        }
        ["file", "set", lib, name] => {
            let store = open(config.as_deref()).await?;
            let (_, f) = find_file(&store, lib, name).await?;
            if title.is_none() && description.is_none() {
                return Err("give --title <text> and/or --description <Markdown text>".into());
            }
            let (body, text) = match &description {
                Some(d) if d.trim().is_empty() => (Vec::new(), String::new()),
                Some(d) => {
                    let doc = thea_rtext::from_markdown(d);
                    thea_rtext::check(&doc).map_err(|p| p.join("; "))?;
                    (doc.to_cbor(), thea_rtext::plain(&doc))
                }
                None => {
                    let text = thea_rtext::Doc::from_cbor(&f.description)
                        .map(|d| thea_rtext::plain(&d))
                        .unwrap_or_default();
                    (f.description.clone(), text)
                }
            };
            let title = title.as_deref().map_or(f.title.as_str(), str::trim);
            store
                .set_file_text(f.id, title, &body, &text)
                .await
                .map_err(words_of)?;
            println!("Changed {}.", f.name);
            let mut did = Vec::new();
            if title != f.title {
                did.push(format!("retitled {} \"{title}\"", f.name));
            }
            if body != f.description {
                did.push(format!("changed {}'s description", f.name));
            }
            if !did.is_empty() {
                note_about(&store, Kind::Setting, None, Some(f.id), did.join("; ")).await;
            }
            Ok(())
        }
        ["library", "price", name, price] => {
            let store = open(config.as_deref()).await?;
            let l = find_library(&store, name).await?;
            let price = whole(price)?;
            store.set_library_price(l.id, price).await.map_err(words_of)?;
            println!("A download from {} costs {}.", l.name, credits_words(price));
            note(
                &store,
                Kind::Setting,
                None,
                format!("library {} price {price}", l.name),
            )
            .await;
            Ok(())
        }
        ["file", "price", lib, name, price] => {
            let store = open(config.as_deref()).await?;
            let (l, f) = find_file(&store, lib, name).await?;
            let price = whole(price)?;
            store.set_file_price(f.id, price).await.map_err(words_of)?;
            if price == 0 {
                println!(
                    "{} costs what its library does: {}.",
                    f.name,
                    credits_words(l.price)
                );
            } else {
                println!("{} costs {}.", f.name, credits_words(price));
            }
            note(
                &store,
                Kind::Setting,
                None,
                format!("file {} price {price}", f.name),
            )
            .await;
            Ok(())
        }
        ["file", "ratings", lib, name] => {
            let store = open(config.as_deref()).await?;
            let (_, f) = find_file(&store, lib, name).await?;
            let list = store.file_ratings(f.id).await.map_err(words_of)?;
            match f.rating {
                None => println!("{} has no ratings.", f.name),
                Some(r) => println!(
                    "{}: {} stars, from {}.",
                    f.name,
                    thea_proto::files::stars_words(thea_proto::files::tenths(Some(r))),
                    count(list.len(), "rating", "ratings")
                ),
            }
            for (who, stars, _) in list {
                println!("  {stars}  {who}");
            }
            Ok(())
        }
        ["file", "clear-ratings", lib, name] => {
            let store = open(config.as_deref()).await?;
            let (_, f) = find_file(&store, lib, name).await?;
            let gone = store.clear_ratings(f.id).await.map_err(words_of)?;
            println!("{}: {} taken away.", f.name, count(gone, "rating", "ratings"));
            note(
                &store,
                Kind::Setting,
                None,
                format!("file {} ratings cleared ({gone})", f.name),
            )
            .await;
            Ok(())
        }
        ["file", "uploader", lib, name, username] => {
            let store = open(config.as_deref()).await?;
            let (_, f) = find_file(&store, lib, name).await?;
            let user = if *username == "nobody" {
                None
            } else {
                Some(find_user(&store, username).await?)
            };
            store
                .set_uploader(f.id, user.as_ref().map(|u| u.id))
                .await
                .map_err(words_of)?;
            let who = user.map_or("nobody".to_string(), |u| u.username);
            note_about(
                &store,
                Kind::Setting,
                None,
                Some(f.id),
                format!("{} counts as uploaded by {who}", f.name),
            )
            .await;
            println!("{} counts as uploaded by {who}.", f.name);
            Ok(())
        }
        ["credits", username] => {
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            println!(
                "{} has {}.",
                u.username,
                credits_words(store.balance(u.id).await.map_err(words_of)?)
            );
            let board_tz = json_string(store.setting(TIME_ZONE).await.map_err(words_of)?.as_deref());
            let tz = thea_server::facts::time_zone(None, board_tz.as_deref());
            for r in store.ledger(u.id, 20).await.map_err(words_of)? {
                println!(
                    "  {}  {:>+6}  {:<8} {}",
                    thea_server::live::when(r.at, &tz),
                    r.amount,
                    r.kind_words(),
                    r.reason
                );
            }
            Ok(())
        }
        ["credits", verb @ ("give" | "take"), username, n] => {
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            let n = whole(n)?;
            let amount = if *verb == "give" { n } else { -n };
            let why = reason.as_deref().unwrap_or("from the admin");
            let before = store.balance(u.id).await.map_err(words_of)?;
            let now = store
                .add_credits(u.id, amount, thea_store::credits::Source::Grant, why)
                .await
                .map_err(words_of)?;
            // A balance never goes below nothing: what was really taken.
            let taken = before - now;
            if *verb == "take" && taken < n {
                println!(
                    "{} had only {}: that much was taken.",
                    u.username,
                    credits_words(before)
                );
            }
            println!("{} now has {}.", u.username, credits_words(now));
            let text = if *verb == "give" {
                format!("gave {} to {} ({why})", credits_words(n), u.username)
            } else {
                format!("took {} from {} ({why})", credits_words(taken), u.username)
            };
            note(&store, Kind::Credit, Some(u.id), text).await;
            Ok(())
        }
        ["template", "balance", name, n] => {
            let store = open(config.as_deref()).await?;
            let t = find_template(&store, name).await?;
            let n = whole(n)?;
            store
                .set_template_start_balance(t.id, n)
                .await
                .map_err(words_of)?;
            note(
                &store,
                Kind::Setting,
                None,
                format!("new accounts on {} start with {}", t.name, credits_words(n)),
            )
            .await;
            println!("New accounts on {} start with {}.", t.name, credits_words(n));
            Ok(())
        }
        ["file", "approve", lib, name] => {
            let (cfg, store) = open_board(config.as_deref()).await?;
            let (_, f) = find_file(&store, lib, name).await?;
            if f.status != FileStatus::Pending {
                println!("{} was already approved.", f.name);
                return Ok(());
            }
            let said = thea_server::files::approve(&store, &cfg, &f, bonus.unwrap_or(0)).await?;
            println!(
                "{said} {} gets a letter from the board: at once if they are on, else at their next visit.",
                uploader(&f)
            );
            note_about(
                &store,
                Kind::FileApproved,
                None,
                Some(f.id),
                format!("{} approved", f.name),
            )
            .await;
            if let Some(mib) = bonus.filter(|b| *b > 0) {
                let to = f.uploader.as_deref().unwrap_or("a closed account");
                let what = format!("a bonus of {mib} MB to {to}, for {}", f.name);
                note_about(&store, Kind::Credit, None, Some(f.id), what).await;
            }
            Ok(())
        }
        ["file", "reject", lib, name] => {
            let (cfg, store) = open_board(config.as_deref()).await?;
            let (l, f) = find_file(&store, lib, name).await?;
            if f.status != FileStatus::Pending {
                return Err(format!(
                    "{} is approved already: `file remove {lib} {name}` deletes it",
                    f.name
                ));
            }
            let said =
                thea_server::files::reject(&store, &cfg, &l, &f, reason.as_deref().unwrap_or("")).await?;
            println!(
                "{said} {} gets a letter from the board: at once if they are on, else at their next visit.",
                uploader(&f)
            );
            let why = reason.as_deref().map_or(String::new(), |r| format!(": {r}"));
            note_about(
                &store,
                Kind::FileRejected,
                None,
                Some(f.id),
                format!("{} rejected{why}", f.name),
            )
            .await;
            Ok(())
        }
        ["file", "remove", lib, name] => {
            let (cfg, store) = open_board(config.as_deref()).await?;
            let (l, f) = find_file(&store, lib, name).await?;
            let path = thea_server::files::folder(&cfg, &l).join(&f.name);
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("{}: {e}", path.display())),
            }
            store.remove_file(f.id).await.map_err(words_of)?;
            println!(
                "Removed {} from {} and deleted {}.",
                f.name,
                l.name,
                path.display()
            );
            Ok(())
        }
        ["stats", rest @ ..] => {
            let days = days
                .map(|n| {
                    n.parse::<u32>()
                        .map_err(|_| format!("--days {n:?} is not a number"))
                })
                .transpose()?;
            let top = match top {
                Some(n) => n
                    .parse::<usize>()
                    .map_err(|_| format!("--top {n:?} is not a number"))?,
                None => 10,
            };
            let of = match rest {
                [] => stats::Of::Board,
                ["user", username] => stats::Of::Member(username),
                ["file", lib, name] => stats::Of::File(lib, name),
                _ => return Err(not_understood(&words, "stats")),
            };
            let store = open(config.as_deref()).await?;
            stats::show(&store, of, days, top).await
        }
        ["doc", "import", file, name] => doc_import(config.as_deref(), Path::new(file), name, replace),
        ["doc", "check"] => doc_check(config.as_deref()),
        ["backup"] => {
            let store = open(config.as_deref()).await?;
            let board = thea_server::config::Config::load(&config_path(config.as_deref()))?;
            let r =
                thea_server::backup::back_up(&store, &board, folder.as_deref().map(Path::new), library_files)
                    .await;
            let made = match r {
                Ok(m) => m,
                Err(e) => {
                    store.close().await;
                    return Err(e);
                }
            };
            println!(
                "Backed up to {} ({}).",
                made.file.display(),
                thea_server::files::size_words(made.bytes)
            );
            for l in &made.manifest.left_out {
                println!("  not in it: {l}");
            }
            note(
                &store,
                Kind::Setting,
                None,
                format!("backed up the board to {}", made.file.display()),
            )
            .await;
            store.close().await;
            Ok(())
        }
        ["backup", "list"] => {
            let board = thea_server::config::Config::load(&config_path(config.as_deref()))?;
            let mut dirs = vec![match &folder {
                Some(d) => PathBuf::from(d),
                None => board.dir.join(thea_server::backup::BACKUPS_DIR),
            }];
            if folder.is_none() {
                let store = open(config.as_deref()).await?;
                let s = thea_server::backup::schedule(&store).await;
                store.close().await;
                let sched = s?.dir(&board);
                if sched != dirs[0] {
                    dirs.push(sched);
                }
            }
            for (i, dir) in dirs.iter().enumerate() {
                if dirs.len() > 1 {
                    if i > 0 {
                        println!();
                    }
                    println!("In {}:", dir.display());
                }
                list_backups(dir);
            }
            Ok(())
        }
        ["backup", "schedule"] => {
            let store = open(config.as_deref()).await?;
            let board = thea_server::config::Config::load(&config_path(config.as_deref()))?;
            let r = backup_schedule(&store, &board).await;
            store.close().await;
            r
        }
        ["backup", "keep", n] => {
            let n = n
                .parse::<u32>()
                .map_err(|_| format!("{n:?} is not a number of backups"))?;
            let store = open(config.as_deref()).await?;
            let r = thea_server::backup::set_keep(&store, n).await;
            if r.is_ok() {
                note(
                    &store,
                    Kind::Setting,
                    None,
                    format!("scheduled backups keep the newest {n}"),
                )
                .await;
                println!("Scheduled backups keep the newest {n}; older ones go after each run.");
            }
            store.close().await;
            r
        }
        ["backup", "library-files", on @ ("on" | "off")] => {
            let on = *on == "on";
            let store = open(config.as_deref()).await?;
            let r = thea_server::backup::set_library_files(&store, on).await;
            if r.is_ok() {
                let words = if on { "take" } else { "leave out" };
                note(
                    &store,
                    Kind::Setting,
                    None,
                    format!("scheduled backups {words} library files"),
                )
                .await;
                println!("Scheduled backups {words} library files.");
            }
            store.close().await;
            r
        }
        ["backup", "folder", to] => {
            let typed = if *to == "default" { "" } else { to };
            let store = open(config.as_deref()).await?;
            let board = thea_server::config::Config::load(&config_path(config.as_deref()))?;
            let r = thea_server::backup::set_folder(&store, typed).await;
            if r.is_ok() {
                let dir = thea_server::backup::schedule(&store)
                    .await
                    .map(|s| s.dir(&board).display().to_string())
                    .unwrap_or_default();
                note(
                    &store,
                    Kind::Setting,
                    None,
                    format!("scheduled backups go to {dir}"),
                )
                .await;
                println!("Scheduled backups go to {dir}.");
            }
            store.close().await;
            r
        }
        ["backup", ..] => Err(not_understood(&words, "backup")),
        ["screen", "check", rest @ ..] if rest.len() <= 1 => {
            let path = config_path(config.as_deref());
            let board = thea_server::config::Config::load(&path)?;
            let folder = thea_screen::folder::Folder::new(&board.path(&board.paths.screens));
            let store = open(config.as_deref()).await?;
            let known = thea_server::screen_check::Known::read(&store, &board).await;
            store.close().await;
            let checked = match rest {
                [one] => vec![thea_server::screen_check::check_one(
                    &folder,
                    &screen_name(one),
                    known.as_ref(),
                )],
                _ => thea_server::screen_check::check_all(&folder, known.as_ref()),
            };
            // The folder, the welcome and the home screen first (A5).
            let setup = if rest.is_empty() {
                thea_server::screen_check::setup_problems(&board)
            } else {
                Vec::new()
            };
            for p in &setup {
                println!("{p}");
            }
            let bad = checked.iter().filter(|c| !c.problems.is_empty()).count();
            if bad == 0 && !setup.is_empty() {
                return Err(format!(
                    "{} checked, but the board is missing {}.",
                    screens_word(checked.len()),
                    if setup.len() == 1 {
                        "what is above"
                    } else {
                        "the things above"
                    }
                ));
            }
            for c in &checked {
                for p in &c.problems {
                    println!("{}: {p}", c.name);
                }
            }
            match bad {
                0 => {
                    println!("{} checked: no problems.", screens_word(checked.len()));
                    Ok(())
                }
                n => Err(format!(
                    "{} of {} {} problems.",
                    screens_word(n),
                    checked.len(),
                    if n == 1 { "has" } else { "have" }
                )),
            }
        }
        ["screen", which @ ("pack" | "unpack"), screen] => {
            let path = config_path(config.as_deref());
            let board = thea_server::config::Config::load(&path)?;
            let target = screen_path(&board.path(&board.paths.screens), screen);
            if !target.exists() {
                return Err(format!("no screen at {}", target.display()));
            }
            let changed = if *which == "pack" {
                thea_screen::package::pack_in_place(&target)?
            } else {
                thea_screen::package::unpack_in_place(&target)?
            };
            match (changed, *which) {
                (true, "pack") => println!("Packed {} into one file.", target.display()),
                (true, _) => println!(
                    "Unpacked {} into a folder: edit screen.ron in it, then `screen pack`.",
                    target.display()
                ),
                (false, "pack") => println!("{} is one file already.", target.display()),
                (false, _) => println!("{} is a folder already.", target.display()),
            }
            Ok(())
        }
        ["screen", ..] => Err(not_understood(&words, "screen")),
        ["restore", file] => {
            let path = config_path(config.as_deref());
            let board = thea_server::config::Config::load(&path)?;
            let dir = if board.dir.as_os_str().is_empty() {
                PathBuf::from(".")
            } else {
                board.dir
            };
            let r = thea_server::backup::restore(Path::new(file), &dir)?;
            println!(
                "Restored from the backup made {}. The files it replaced are in {}.",
                r.manifest.made,
                r.aside.display()
            );
            let store = open(config.as_deref()).await?;
            note(
                &store,
                Kind::Setting,
                None,
                format!("restored the board from {file}"),
            )
            .await;
            store.close().await;
            Ok(())
        }
        ["locked"] => {
            let store = open(config.as_deref()).await?;
            println!("{}", locked_line(join::hide_locked(&store).await));
            Ok(())
        }
        ["locked", word @ ("gray" | "grey" | "hide")] => {
            let store = open(config.as_deref()).await?;
            let hide = *word == "hide";
            join::set_hide_locked(&store, hide).await.map_err(words_of)?;
            println!("{}", locked_line(hide));
            Ok(())
        }
        ["camera-notes"] => {
            let store = open(config.as_deref()).await?;
            println!(
                "{}",
                thea_server::files::camera_notes_line(thea_server::files::keep_camera_notes(&store).await)
            );
            Ok(())
        }
        ["camera-notes", word @ ("keep" | "leave-out")] => {
            let store = open(config.as_deref()).await?;
            let keep = *word == "keep";
            thea_server::files::set_keep_camera_notes(&store, keep)
                .await
                .map_err(words_of)?;
            println!("{}", thea_server::files::camera_notes_line(keep));
            note(
                &store,
                Kind::Setting,
                None,
                format!(
                    "camera notes in uploads {}",
                    if keep { "kept" } else { "left out" }
                ),
            )
            .await;
            Ok(())
        }
        ["guests"] => {
            let store = open(config.as_deref()).await?;
            println!("{}", guests_line(join::guests(&store).await));
            walled_note(&store).await;
            Ok(())
        }
        ["walled-garden"] => {
            let store = open(config.as_deref()).await?;
            println!("{}", join::walled_garden_line(join::walled_garden(&store).await));
            Ok(())
        }
        ["walled-garden", on @ ("on" | "off")] => {
            let store = open(config.as_deref()).await?;
            join::set_walled_garden(&store, *on == "on")
                .await
                .map_err(words_of)?;
            note(&store, Kind::Setting, None, format!("walled garden {on}")).await;
            println!("{}", join::walled_garden_line(*on == "on"));
            Ok(())
        }
        ["guests", on @ ("on" | "off")] => {
            let store = open(config.as_deref()).await?;
            join::set_guests(&store, *on == "on").await.map_err(words_of)?;
            note(&store, Kind::Setting, None, format!("guests {on}")).await;
            println!("{}", guests_line(*on == "on"));
            walled_note(&store).await;
            Ok(())
        }
        ["usernames"] => {
            let store = open(config.as_deref()).await?;
            println!("Nobody may join as: {}.", join::reserved(&store).await.join(", "));
            println!("{}", always_kept_line());
            let held = store.held_usernames().await.map_err(words_of)?;
            if !held.is_empty() {
                let board_tz = json_string(store.setting(TIME_ZONE).await.map_err(words_of)?.as_deref());
                let tz = thea_server::facts::time_zone(None, board_tz.as_deref());
                let list: Vec<String> = held
                    .iter()
                    .map(|(h, until)| format!("{h} (until {})", thea_server::stats::date_words(*until, &tz)))
                    .collect();
                println!("Held after removals: {}.", list.join(", "));
                println!("`usernames allow <username>` lets one go early.");
            }
            Ok(())
        }
        ["usernames", verb @ ("reserve" | "allow"), username] => {
            let store = open(config.as_deref()).await?;
            let mut list = join::reserved(&store).await;
            let key = thea_store::username::key(username);
            let had = list.len();
            list.retain(|h| thea_store::username::key(h) != key);
            if *verb == "reserve" {
                thea_store::username::check(username).map_err(|e| e.to_string())?;
                if let Ok(Some(u)) = store.user_by_username(username).await {
                    println!(
                        "Note: {} is already a member's username. Reserving it only stops anyone new from joining with it.",
                        u.username
                    );
                }
                list.push(username.to_string());
            } else if list.len() == had {
                if thea_store::username::speaks_for_board(username, &config_board_name(config.as_deref())) {
                    return Err(format!(
                        "{username} would pass for the board itself, so nobody may join with it. \
                         You can still make such an account yourself with `user create`."
                    ));
                }
                if store.release_username(username).await.map_err(words_of)? {
                    note(
                        &store,
                        Kind::Setting,
                        None,
                        format!("let the username {username} go"),
                    )
                    .await;
                    println!("{username} was a removed member's username: anyone may join with it now.");
                    return Ok(());
                }
                return Err(format!("{username} was not reserved."));
            }
            join::set_reserved(&store, &list).await.map_err(words_of)?;
            let did = if *verb == "reserve" { "reserved" } else { "allowed" };
            note(
                &store,
                Kind::Setting,
                None,
                format!("{did} the username {username}"),
            )
            .await;
            println!("Nobody may join as: {}.", list.join(", "));
            Ok(())
        }
        ["access"] => {
            let store = open(config.as_deref()).await?;
            let v = store.setting(LOCAL_ONLY).await.map_err(words_of)?;
            println!("{}", access_line(thea_server::access::parse(v.as_deref())));
            Ok(())
        }
        ["access", mode @ ("local" | "internet")] => {
            let store = open(config.as_deref()).await?;
            let local = *mode == "local";
            store
                .set_setting(LOCAL_ONLY, if local { "true" } else { "false" })
                .await
                .map_err(words_of)?;
            println!("{}", access_line(local));
            note(&store, Kind::Setting, None, format!("access set to {mode}")).await;
            Ok(())
        }
        ["time-zone"] => {
            let store = open(config.as_deref()).await?;
            let v = store.setting(TIME_ZONE).await.map_err(words_of)?;
            match json_string(v.as_deref()) {
                Some(zone) => println!("The board's time zone is {zone}."),
                None => println!("The board uses the server's time zone."),
            }
            Ok(())
        }
        ["time-zone", "server"] => {
            let store = open(config.as_deref()).await?;
            store.set_setting(TIME_ZONE, "null").await.map_err(words_of)?;
            println!("The board uses the server's time zone.");
            note(
                &store,
                Kind::Setting,
                None,
                "time zone set to the server's".into(),
            )
            .await;
            Ok(())
        }
        ["time-zone", zone] => {
            if !known_time_zone(zone) || zone.contains(['"', '\\']) {
                return Err(format!(
                    "{zone:?} is not a time zone this computer knows: use a name such as America/Chicago"
                ));
            }
            let store = open(config.as_deref()).await?;
            store
                .set_setting(TIME_ZONE, &format!("\"{zone}\""))
                .await
                .map_err(words_of)?;
            println!("The board's time zone is now {zone}.");
            note(&store, Kind::Setting, None, format!("time zone set to {zone}")).await;
            Ok(())
        }
        ["room"] | ["room", "list"] => {
            let store = open(config.as_deref()).await?;
            let rooms = store.rooms().await.map_err(words_of)?;
            if rooms.is_empty() {
                println!("No chat rooms. Make one with: room create lobby \"Lobby\"");
            }
            for r in rooms {
                println!("{}", room_line(&r));
            }
            Ok(())
        }
        ["room", "create", name, title] => {
            let store = open(config.as_deref()).await?;
            let mut r = store.create_room(name, title).await.map_err(words_of)?;
            if let Some(t) = &topic {
                r = store.set_room_topic(name, t).await.map_err(words_of)?;
            }
            println!(
                "Made the room {}. Screens open it with Chat({:?}).",
                room_line(&r),
                r.name
            );
            note(
                &store,
                Kind::Setting,
                None,
                format!("made the chat room {}", r.name),
            )
            .await;
            Ok(())
        }
        ["room", "topic", name, text] => {
            let store = open(config.as_deref()).await?;
            let r = store.set_room_topic(name, text).await.map_err(words_of)?;
            println!("{}  (members who come in from now on see it)", room_line(&r));
            let did = match text.trim() {
                "" => format!("cleared the room {}'s topic", r.name),
                t => format!("set the room {}'s topic: {t}", r.name),
            };
            note(&store, Kind::Setting, None, did).await;
            Ok(())
        }
        ["room", "access", name, expression] => {
            let access = if expression.eq_ignore_ascii_case("everyone") {
                None
            } else {
                thea_expr::Expression::condition(expression, &thea_expr::check::Builtin)
                    .map_err(|e| format!("{expression:?}: {e}"))?;
                Some(expression.trim())
            };
            let store = open(config.as_deref()).await?;
            let r = store.set_room_access(name, access).await.map_err(words_of)?;
            let who = access.map_or("every member".to_string(), |a| format!("members for whom {a}"));
            note(
                &store,
                Kind::Setting,
                None,
                format!("room {} open to {who}", r.name),
            )
            .await;
            println!("{}", room_line(&r));
            Ok(())
        }
        ["room", "log", name, on @ ("on" | "off")] => {
            let store = open(config.as_deref()).await?;
            let r = store.set_room_log(name, *on == "on").await.map_err(words_of)?;
            println!("{}", room_line(&r));
            if *on == "off" {
                println!("Lines kept so far were deleted.");
            }
            Ok(())
        }
        ["broadcast", text] => {
            let text = text.trim();
            let max = thea_server::live::MAX_BROADCAST;
            if text.is_empty() || text.chars().count() > max {
                return Err(format!("a broadcast has 1 to {max} characters"));
            }
            let store = open(config.as_deref()).await?;
            let (who, user) = match to.as_deref() {
                None => ("everyone who's online".to_string(), None),
                Some(h) => match store.user_by_username(h).await.map_err(words_of)? {
                    Some(u) => (u.username.clone(), Some(u.id)),
                    None => return Err(format!("there is no member called {h}")),
                },
            };
            store.broadcast(text, user).await.map_err(words_of)?;
            let did = match user {
                None => format!("broadcast: {text}"),
                Some(_) => format!("sent {who} a message: {text}"),
            };
            note(&store, Kind::ChatRequest, user, did).await;
            println!(
                "Sent to {who}. A running server shows it within a second; nobody who comes later sees it."
            );
            Ok(())
        }
        ["chat-hours"] => {
            let store = open(config.as_deref()).await?;
            let v = store.setting(CHAT_HOURS).await.map_err(words_of)?;
            println!("{}", chat_hours_line(ChatHours::from_setting(v.as_deref())));
            Ok(())
        }
        ["chat-hours", hours] => {
            let Some(h) = ChatHours::parse(hours) else {
                return Err(format!(
                    "{hours:?} is not chat hours: use always, never, or a range such as 18:00-23:00"
                ));
            };
            let store = open(config.as_deref()).await?;
            store
                .set_setting(CHAT_HOURS, &format!("\"{h}\""))
                .await
                .map_err(words_of)?;
            println!("{}", chat_hours_line(h));
            note(&store, Kind::Setting, None, format!("chat hours set to {h}")).await;
            Ok(())
        }
        ["admin-messages"] => {
            let store = open(config.as_deref()).await?;
            let list = store.admin_messages().await.map_err(words_of)?;
            if list.is_empty() {
                println!("No messages for the admin.");
            }
            let board_tz = json_string(store.setting(TIME_ZONE).await.map_err(words_of)?.as_deref());
            let tz = thea_server::facts::time_zone(None, board_tz.as_deref());
            for m in list {
                println!(
                    "{}. {} from {}:",
                    m.id,
                    thea_server::live::when(m.created_at, &tz),
                    m.from_username
                );
                for l in m.body.lines() {
                    println!("    {l}");
                }
            }
            Ok(())
        }
        ["admin-messages", "delete", n] => {
            let n: i64 = n.parse().map_err(|_| format!("{n:?} is not a message number"))?;
            let store = open(config.as_deref()).await?;
            if store.delete_admin_message(n).await.map_err(words_of)? {
                println!("Message {n} deleted.");
                Ok(())
            } else {
                Err(format!("there is no message {n}"))
            }
        }
        ["job", rest @ ..] => job(config.as_deref(), rest).await,
        ["addon", "new", name, hooks @ ..] => {
            let hooks: Vec<String> = hooks.iter().map(|h| h.to_string()).collect();
            let sdk = thea_server::addon_project::Sdk::here();
            thea_server::addon_project::new_project(Path::new(name), name, &hooks, &sdk)?;
            println!("Made the add-on {name} in the folder {name}. Next:");
            println!("  cd {name}");
            println!("  cargo test            (runs it on a pretend board)");
            println!("  cargo board           (builds it for the board)");
            println!("  thea-admin addon check .");
            Ok(())
        }
        ["addon", "check", from] => {
            let r = thea_server::addon_project::check(Path::new(from));
            for line in &r.about {
                println!("{line}");
            }
            for n in &r.notes {
                println!("Note: {n}");
            }
            if r.problems.is_empty() {
                println!("A board would take it.");
                Ok(())
            } else {
                for p in &r.problems {
                    println!("Problem: {p}");
                }
                Err("a board would refuse it as it is".into())
            }
        }
        ["addon", "pack", from] => {
            let file = thea_server::addon_project::pack(Path::new(from), Path::new("."))?;
            println!(
                "Packed {}: share that file; `addon install` takes it.",
                file.display()
            );
            Ok(())
        }
        ["addon", rest @ ..] => addon(config.as_deref(), rest, replace).await,
        ["profile-field", rest @ ..] => {
            profile_field(
                config.as_deref(),
                rest,
                choices.as_deref(),
                shown_to.as_deref(),
                yes,
            )
            .await
        }
        ["user", "field", username, key] => {
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            let fields = store.profile_fields().await.map_err(words_of)?;
            let Some(f) = fields.iter().find(|f| f.key == *key) else {
                return Err(format!(
                    "there is no profile field {key:?} (see: profile-field list)"
                ));
            };
            let values = store.user_fields(u.id).await.map_err(words_of)?;
            match values.iter().find(|(k, _)| k == key) {
                Some((_, v)) if !v.is_empty() => println!("{}'s {}: {v}", u.username, f.label),
                _ => println!("{} has not answered {}.", u.username, f.label),
            }
            Ok(())
        }
        ["user", "field", username, key, value @ ..] => {
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            let value = value.join(" ");
            store
                .set_profile_values(u.id, &[(key.to_string(), value.clone())])
                .await
                .map_err(words_of)?;
            let said = if value.is_empty() {
                format!("cleared {}'s {key}", u.username)
            } else {
                format!("set {}'s {key}", u.username)
            };
            note(&store, Kind::Setting, Some(u.id), said.clone()).await;
            println!("{}.", capitalized(&said));
            Ok(())
        }
        ["user", "picture", username, "remove"] => {
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            if !store.remove_picture(u.id).await.map_err(words_of)? {
                return Err(format!("{} has no picture", u.username));
            }
            note_about(
                &store,
                Kind::Picture,
                Some(u.id),
                None,
                format!("removed {}'s picture", u.username),
            )
            .await;
            println!("Removed {}'s picture.", u.username);
            Ok(())
        }
        ["user", "picture", username, file] => {
            let store = open(config.as_deref()).await?;
            let u = find_user(&store, username).await?;
            let bytes = std::fs::read(file).map_err(|e| format!("cannot read {file}: {e}"))?;
            if bytes.len() > thea_store::pictures::MAX_SENT {
                return Err(format!(
                    "{file} is too big: at most {} KB (make it smaller first)",
                    thea_store::pictures::MAX_SENT / 1024
                ));
            }
            let (big, small) = thea_store::pictures::prepare(&bytes)?;
            store.set_picture(u.id, &big, &small).await.map_err(words_of)?;
            note(
                &store,
                Kind::Picture,
                Some(u.id),
                format!("gave {} a new picture", u.username),
            )
            .await;
            println!("{} has a new picture.", u.username);
            Ok(())
        }
        ["report", rest @ ..] => report(config.as_deref(), rest).await,
        ["bookmarks", "starter", rest @ ..] => starter_bookmarks(config.as_deref(), rest).await,
        ["activity", rest @ ..] => {
            activity(config.as_deref(), rest, days.as_deref(), kind, top.as_deref()).await
        }
        [] => Err(USAGE.into()),
        [first, ..] => Err(not_understood(&words, first)),
    }
}

/// The starter bookmarks (D-118).
async fn starter_bookmarks(config: Option<&str>, words: &[&str]) -> Result<(), String> {
    let store = open(config).await?;
    let said = |text: String| async {
        note(&store, Kind::Setting, None, text).await;
    };
    match words {
        [] | ["list"] => {
            let m = store.bookmarks(None).await.map_err(words_of)?;
            if m.marks.is_empty() && m.categories.is_empty() {
                println!("There are no starter bookmarks: new members begin with none.");
            }
            let groups = std::iter::once((None, "Unsorted".to_string()))
                .chain(m.categories.iter().map(|c| (Some(c.id), c.name.clone())));
            for (id, name) in groups {
                let here: Vec<_> = m.marks.iter().filter(|b| b.category == id).collect();
                if id.is_none() && here.is_empty() {
                    continue;
                }
                println!("{name}:");
                for b in here {
                    println!("  {:>4}  {}  ({} {})", b.id, b.label, b.kind, b.target);
                }
            }
            Ok(())
        }
        ["from", username] => {
            let u = find_user(&store, username).await?;
            store.copy_bookmarks(Some(u.id), None).await.map_err(words_of)?;
            said(format!("made the starter bookmarks from {}'s", u.username)).await;
            println!("New members now begin with a copy of {}'s bookmarks.", u.username);
            Ok(())
        }
        ["clear"] => {
            let m = store.bookmarks(None).await.map_err(words_of)?;
            for c in &m.categories {
                store.remove_category(None, c.id).await.map_err(words_of)?;
            }
            for b in &m.marks {
                store.remove_bookmark(None, b.id).await.map_err(words_of)?;
            }
            said("emptied the starter bookmarks".into()).await;
            println!("The starter bookmarks are empty: new members begin with none.");
            Ok(())
        }
        ["rename", n, name @ ..] if !name.is_empty() => {
            let id: i64 = n
                .parse()
                .map_err(|_| format!("{n} is not a bookmark's number (see bookmarks starter list)"))?;
            let name = name.join(" ");
            store.rename_bookmark(None, id, &name).await.map_err(words_of)?;
            said(format!("renamed a starter bookmark {name:?}")).await;
            println!("Renamed.");
            Ok(())
        }
        ["remove", n] => {
            let id: i64 = n
                .parse()
                .map_err(|_| format!("{n} is not a bookmark's number (see bookmarks starter list)"))?;
            let m = store.bookmarks(None).await.map_err(words_of)?;
            if !m.marks.iter().any(|b| b.id == id) {
                return Err(format!("there is no starter bookmark number {id}"));
            }
            store.remove_bookmark(None, id).await.map_err(words_of)?;
            said("removed a starter bookmark".into()).await;
            println!("Removed.");
            Ok(())
        }
        _ => Err(
            "bookmarks starter takes list, from <username>, clear, rename <number> <name> \
                  or remove <number>"
                .into(),
        ),
    }
}

/// "1 credit", "5 credits".
fn credits_words(n: i64) -> String {
    thea_server::words::count(n, "credit", "credits")
}

/// A whole number of credits, 0 or more.
fn whole(text: &str) -> Result<i64, String> {
    text.parse::<i64>()
        .ok()
        .filter(|n| *n >= 0)
        .ok_or_else(|| format!("{text:?} is not a whole number of credits"))
}

/// What `expired` is set to, in words.
fn expired_line(v: Option<&str>) -> String {
    match v {
        None => {
            "Accounts past their last day carry on as they are (screens can test session.expired).".into()
        }
        Some("refuse") => "Accounts past their last day are refused at sign-in.".into(),
        Some(t) => {
            format!("Accounts past their last day are put on the template {t} (and no longer expire).")
        }
    }
}

/// An activity-log entry for something done here (M6 step 6.1). The log
/// is the admin's record, so a failure to write it is only reported.
/// Prints the backups in `dir`, newest first.
fn list_backups(dir: &Path) {
    let found = thea_server::backup::list(dir);
    if found.is_empty() {
        println!("No backups in {}.", dir.display());
    }
    for f in found {
        let size = thea_server::files::size_words(f.bytes);
        match f.manifest {
            Ok(m) => println!(
                "{}  {}, made {} · {size}{}",
                f.file.display(),
                m.board,
                m.made,
                if m.library_files {
                    ", with library files"
                } else {
                    ""
                }
            ),
            Err(e) => println!("{}  {size} · cannot be restored: {e}", f.file.display()),
        }
    }
}

/// What the scheduled backup job does, in words.
/// A screen's name from what was typed: `main`, `main.screen` or a path
/// inside the screens folder all name `main`.
fn screen_name(typed: &str) -> String {
    let t = typed.trim_end_matches('/');
    t.strip_suffix(".screen").unwrap_or(t).to_string()
}

/// The package a typed screen names: a path that exists, else the screen
/// of that name in `screens`.
fn screen_path(screens: &Path, typed: &str) -> PathBuf {
    let as_given = Path::new(typed.trim_end_matches('/'));
    if as_given.extension().is_some_and(|e| e == "screen") && as_given.exists() {
        return as_given.to_path_buf();
    }
    screens.join(format!("{}.screen", screen_name(typed)))
}

fn screens_word(n: usize) -> String {
    if n == 1 {
        "1 screen".into()
    } else {
        format!("{n} screens")
    }
}

async fn backup_schedule(store: &Store, board: &thea_server::config::Config) -> Result<(), String> {
    let now = thea_store::now();
    thea_server::scheduler::ensure(store, now).await;
    let s = thea_server::backup::schedule(store).await?;
    let job = store.job("backup").await.map_err(words_of)?;
    let tz = thea_server::scheduler::board_time_zone(store).await;
    match &job {
        Some(j) if j.enabled => println!(
            "Scheduled backups run {}; the next at {}.",
            j.timetable,
            thea_server::scheduler::when(thea_server::scheduler::next_of(j, &tz), &tz)
        ),
        _ => println!("Scheduled backups are off (job on backup turns them on)."),
    }
    println!(
        "They go to {}, {} library files, keeping {}.",
        s.dir(board).display(),
        if s.library_files { "with" } else { "without" },
        thea_server::backup::keep_words(s.keep)
    );
    if let Some(j) = job
        && let Some(t) = j.last_run
    {
        println!(
            "The last ran at {}: {}",
            thea_server::scheduler::when(t, &tz),
            j.last_text
        );
    }
    Ok(())
}

async fn note(store: &Store, kind: Kind, user: Option<i64>, text: String) {
    note_about(store, kind, user, None, text).await;
}

/// `note`, for an entry about a file or topic.
async fn note_about(store: &Store, kind: Kind, user: Option<i64>, about: Option<i64>, text: String) {
    let mut e = Entry::new(kind, user, format!("{text} (by the admin, with thea-admin)"));
    if let Some(id) = about {
        e = e.about(id);
    }
    if let Err(err) = store.log_activity(&e).await {
        eprintln!("thea-admin: not written to the activity log: {}", words_of(err));
    }
}

/// `activity`: reading the log, and choosing which kinds it keeps.
/// `report ...`: what members reported, and the limit that hides it.
async fn report(config: Option<&str>, words: &[&str]) -> Result<(), String> {
    use thea_store::moderation::What;
    let store = open(config).await?;
    match words {
        ["list"] | [] => {
            let all = store.reported().await.map_err(words_of)?;
            if all.is_empty() {
                println!("Nothing is reported.");
            }
            for r in all {
                let state = if r.hidden.is_some() {
                    ", hidden from members"
                } else {
                    ""
                };
                let n = r.reports.len();
                println!(
                    "{}'s profile: {n} report{}{state}",
                    r.name,
                    if n == 1 { "" } else { "s" }
                );
                for p in r.reports {
                    println!("  {}: {}", p.reporter, p.reason);
                }
            }
            Ok(())
        }
        ["fine", username] => {
            let u = find_user(&store, username).await?;
            let hidden = store.is_hidden(What::Profile, u.id).await.map_err(words_of)?;
            let n = store.clear_reports(What::Profile, u.id).await.map_err(words_of)?;
            if n == 0 && !hidden {
                // Nothing to say fine to (the guide test's A25).
                println!(
                    "Nobody has reported {}'s profile, and it is not hidden.",
                    u.username
                );
                return Ok(());
            }
            note(
                &store,
                Kind::Report,
                Some(u.id),
                format!(
                    "looked at {}'s profile: fine ({} cleared)",
                    u.username,
                    thea_store::moderation::reports_words(n)
                ),
            )
            .await;
            println!(
                "{}'s profile is shown again; {} cleared.",
                u.username,
                thea_store::moderation::reports_words(n)
            );
            Ok(())
        }
        ["hide", username] => {
            let u = find_user(&store, username).await?;
            store.hide(What::Profile, u.id).await.map_err(words_of)?;
            note(
                &store,
                Kind::Report,
                Some(u.id),
                format!("hid {}'s profile", u.username),
            )
            .await;
            println!("{}'s profile is hidden from members.", u.username);
            Ok(())
        }
        ["limit"] => {
            let n = store.report_limit().await.map_err(words_of)?;
            if n == 0 {
                println!("Reports never hide a profile by themselves.");
            } else {
                println!(
                    "{} {} a profile until you look at it.",
                    count(n, "member's report", "members' reports"),
                    if n == 1 { "hides" } else { "hide" }
                );
            }
            Ok(())
        }
        ["limit", n] => {
            let n: i64 = n
                .parse()
                .ok()
                .filter(|n| (0..=thea_store::moderation::MAX_REPORT_LIMIT).contains(n))
                .ok_or_else(|| {
                    format!(
                        "{n:?} is not a number from 0 to {}",
                        thea_store::moderation::MAX_REPORT_LIMIT
                    )
                })?;
            store.set_report_limit(n).await.map_err(words_of)?;
            note(
                &store,
                Kind::Setting,
                None,
                format!("set reports that hide a profile to {n}"),
            )
            .await;
            println!("Set: {n}.");
            Ok(())
        }
        _ => Err("report list | fine <username> | hide <username> | limit [<n>]".into()),
    }
}

/// `profile-field ...`: the fields members fill in about themselves.
async fn profile_field(
    config: Option<&str>,
    rest: &[&str],
    choices: Option<&str>,
    shown_to: Option<&str>,
    yes: bool,
) -> Result<(), String> {
    use thea_store::profile::{Kind as FieldKind, ProfileField, ShownTo};
    let store = open(config).await?;
    let kind_of = |k: &str| {
        FieldKind::from_name(k).ok_or_else(|| {
            format!("{k:?} is not a kind of field: text, paragraph, number, date, yes-no or choice")
        })
    };
    let shown_of = |s: &str| ShownTo::from_name(s).ok_or_else(|| format!("{s:?}: say members or admin"));
    let list_of = |c: &str| -> Vec<String> {
        c.split(',')
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty())
            .collect()
    };
    let find = async |key: &str| -> Result<ProfileField, String> {
        store
            .profile_fields()
            .await
            .map_err(words_of)?
            .into_iter()
            .find(|f| f.key == key)
            .ok_or_else(|| format!("there is no field called {key} (`profile-field list` lists them)"))
    };
    let r: Result<String, String> = match rest {
        ["list"] => {
            let fields = store.profile_fields().await.map_err(words_of)?;
            if fields.is_empty() {
                println!("No profile fields yet: members have where they are and a line about them.");
            }
            for f in fields {
                let mut line = format!("{}  {} ({}", f.key, f.label, f.kind.words());
                if f.kind == FieldKind::Choice {
                    line.push_str(&format!(": {}", f.choices.join(", ")));
                }
                line.push_str(match f.shown_to {
                    ShownTo::Members => "; members see it)",
                    ShownTo::Admins => "; only the admin sees it)",
                });
                println!("{line}");
                if !f.help.is_empty() {
                    println!("    {}", f.help);
                }
            }
            Ok(String::new())
        }
        ["add", key, kind, name @ ..] if !name.is_empty() => {
            let f = ProfileField {
                key: key.to_string(),
                label: name.join(" "),
                kind: kind_of(kind)?,
                choices: choices.map(list_of).unwrap_or_default(),
                help: String::new(),
                shown_to: shown_to.map(shown_of).transpose()?.unwrap_or(ShownTo::Members),
            };
            store.add_profile_field(&f).await.map_err(words_of)?;
            Ok(format!("added the profile field {key}"))
        }
        ["set", key, part, value @ ..] => {
            let mut f = find(key).await?;
            let value = value.join(" ");
            match *part {
                "name" => f.label = value,
                "kind" => f.kind = kind_of(&value)?,
                "help" => f.help = value,
                "choices" => f.choices = list_of(&value),
                "shown-to" => f.shown_to = shown_of(&value)?,
                other => return Err(format!("{other:?}: set name, kind, help, choices or shown-to")),
            }
            let cleared = store.update_profile_field(&f).await.map_err(words_of)?;
            Ok(match cleared {
                0 => format!("changed the profile field {key}'s {part}"),
                1 => {
                    format!("changed the profile field {key}'s {part}, clearing 1 answer that no longer fit")
                }
                n => format!(
                    "changed the profile field {key}'s {part}, clearing {n} answers that no longer fit"
                ),
            })
        }
        [way @ ("up" | "down"), key] => {
            store
                .move_profile_field(key, *way == "up")
                .await
                .map_err(words_of)?;
            Ok(format!("moved the profile field {key} {way}"))
        }
        ["remove", key] => {
            find(key).await?;
            let answers = store
                .field_values(&[key.to_string()])
                .await
                .map_err(words_of)?
                .len();
            if answers > 0 {
                let question = format!(
                    "{} to it {} with it.",
                    count(answers as i64, "member's answer", "members' answers"),
                    if answers == 1 { "goes" } else { "go" }
                );
                sure(Some(question), key, yes)?;
            }
            let n = store.remove_profile_field(key).await.map_err(words_of)?;
            Ok(format!(
                "removed the profile field {key} and {n} answer{}",
                if n == 1 { "" } else { "s" }
            ))
        }
        _ => Err(not_understood(
            &[&["profile-field"], rest].concat(),
            "profile-field",
        )),
    };
    let r = match r {
        Ok(said) if !said.is_empty() => {
            note(&store, Kind::Setting, None, said.clone()).await;
            println!("{}.", capitalized(&said));
            Ok(())
        }
        Ok(_) => Ok(()),
        Err(e) => Err(e),
    };
    store.close().await;
    r
}

/// `addon ...`: installing, granting and switching add-ons (M7, D-80).
async fn addon(config: Option<&str>, rest: &[&str], replace: bool) -> Result<(), String> {
    use thea_server::addons;
    let (board, store) = open_board(config).await?;
    let r = match rest {
        ["list"] => {
            let rows = store.addons().await.map_err(words_of)?;
            if rows.is_empty() {
                println!("No add-ons. `thea-admin addon install <folder or file>` adds one.");
            }
            for a in rows {
                let title = addons::manifest(&board, &a.name)
                    .map(|m| m.title)
                    .unwrap_or_default();
                let state = if a.enabled { "on" } else { "off" };
                println!("{}  {title} {}, {state}", a.name, a.version);
                if !a.granted.is_empty() {
                    println!("    granted: {}", a.granted.join(", "));
                }
                if !a.problem.is_empty() {
                    println!("    {}", thea_server::addons::plain(&a.problem, 300));
                }
            }
            Ok(())
        }
        ["install", from] => {
            let i = match addons::install(&store, &board, Path::new(from), replace).await {
                Ok(i) => i,
                Err(addons::Refused::Replace(why)) => {
                    return Err(format!(
                        "{why}\nTo install it anyway: thea-admin addon install --replace {from}"
                    ));
                }
                Err(e) => return Err(e.into()),
            };
            let m = &i.manifest;
            let by = if m.author.is_empty() {
                String::new()
            } else {
                format!(" by {}", m.author)
            };
            match &i.replaced {
                None => println!("Installed {} {}{by}.", m.title, m.version),
                Some((v, a)) if *a == m.author && *v == m.version => {
                    println!("Installed {} {}{by} again.", m.title, m.version)
                }
                Some((v, a)) if *a == m.author => {
                    println!("Updated {} from {v} to {}{by}.", m.title, m.version)
                }
                Some((v, a)) => println!(
                    "Replaced {} {v}{} with {} {}{by}. It starts afresh: off, with nothing granted \
                     and none of the old one's settings or notes.",
                    m.name,
                    if a.is_empty() {
                        String::new()
                    } else {
                        format!(" by {a}")
                    },
                    m.title,
                    m.version
                ),
            }
            if !m.about.is_empty() {
                println!("  {}", m.about);
            }
            let asks = addons::asks(m);
            if asks.is_empty() {
                println!("  It asks for nothing beyond what every add-on may do.");
            } else {
                println!("  It asks to:");
                for a in asks {
                    println!("    {a}");
                }
            }
            if !i.ungranted.is_empty() {
                let what: Vec<&str> = i.ungranted.iter().map(|c| c.name()).collect();
                if i.new || i.replaced.as_ref().is_some_and(|(_, a)| *a != m.author) {
                    println!(
                        "  Nothing runs until you grant it: thea-admin addon grant {}",
                        m.name
                    );
                } else {
                    println!(
                        "  This version asks for more ({}). It waits until you grant it: thea-admin addon grant {}",
                        what.join(", "),
                        m.name
                    );
                }
            }
            if i.new || i.replaced.as_ref().is_some_and(|(_, a)| *a != m.author) {
                println!("  Then switch it on: thea-admin addon on {}", m.name);
            }
            note(
                &store,
                Kind::Addon,
                None,
                format!("installed the add-on {} {}", m.name, m.version),
            )
            .await;
            Ok(())
        }
        ["show", name] => {
            let m = addons::manifest(&board, name)?;
            let row = store.addon(name).await.map_err(words_of)?;
            println!("{} {} ({})", m.title, m.version, m.name);
            if !m.author.is_empty() {
                println!("by {}", m.author);
            }
            if !m.about.is_empty() {
                println!("{}", m.about);
            }
            for a in addons::asks(&m) {
                println!("  asks to {a}");
            }
            let values = store.addon_settings(name).await.map_err(words_of)?;
            for (s, (_, v)) in m.settings.iter().zip(m.settings_with(&values)) {
                let kind = match &s.kind {
                    thea_server::addons::SettingKind::Choice(c) => format!(" (one of {})", c.join(", ")),
                    _ => String::new(),
                };
                println!("  setting {} = {v:?}{kind}  {}", s.key, s.about);
            }
            for v in &m.values {
                println!(
                    "  value {{{}.{}}} ({})  {}",
                    m.name,
                    v.name,
                    v.kind.word(),
                    v.about
                );
            }
            for f in &m.functions {
                let args: Vec<&str> = f.args.iter().map(|a| a.word()).collect();
                println!(
                    "  function {}.{}({}) gives {}  {}",
                    m.name,
                    f.name,
                    args.join(", "),
                    f.returns.word(),
                    f.about
                );
            }
            for j in &m.jobs {
                let job = format!("{}.{}", m.name, j.name);
                let when = match store.job(&job).await {
                    Ok(Some(s)) => s.timetable.to_string(),
                    _ => j.when.clone(),
                };
                println!("  job {job} ({}), {when}  {}", j.title, j.about);
            }
            if let Some(r) = row {
                println!(
                    "{}; granted: {}",
                    if r.enabled { "on" } else { "off" },
                    if r.granted.is_empty() {
                        "nothing".into()
                    } else {
                        r.granted.join(", ")
                    }
                );
                if !r.problem.is_empty() {
                    println!("{}", thea_server::addons::plain(&r.problem, 300));
                }
            }
            Ok(())
        }
        ["grant", name] => {
            let caps = addons::grant(&store, &board, name).await?;
            let list: Vec<&str> = caps.iter().map(|c| c.name()).collect();
            if list.is_empty() {
                println!("The add-on {name} needs nothing granted.");
            } else {
                let said = format!("granted the add-on {name}: {}", list.join(", "));
                note(&store, Kind::Addon, None, said.clone()).await;
                println!("{}.", capitalized(&said));
            }
            Ok(())
        }
        [on @ ("on" | "off"), name] => {
            let on = *on == "on";
            if !store.set_addon_enabled(name, on).await.map_err(words_of)? {
                Err(format!("The board has no add-on called {name}."))
            } else {
                let said = format!("the add-on {name} is {}", if on { "on" } else { "off" });
                note(&store, Kind::Addon, None, said.clone()).await;
                println!("{}. A running board follows within a second.", capitalized(&said));
                Ok(())
            }
        }
        ["set", name, key, value @ ..] if !value.is_empty() => {
            let v = addons::set_setting(&store, &board, name, key, &value.join(" ")).await?;
            note(
                &store,
                Kind::Addon,
                None,
                format!("the add-on {name}'s setting {key} is {v:?}"),
            )
            .await;
            let on = store
                .addon(name)
                .await
                .map_err(words_of)?
                .is_some_and(|r| r.enabled);
            println!("{name}: {key} = {v:?}. {}", addons::when_set(on));
            Ok(())
        }
        ["remove", name] => {
            addons::remove(&store, &board, name).await?;
            note(&store, Kind::Addon, None, format!("removed the add-on {name}")).await;
            println!("Removed {name}, with its settings and notes.");
            Ok(())
        }
        _ => Err(not_understood(&[&["addon"], rest].concat(), "addon")),
    };
    store.close().await;
    r
}

/// `job ...`: the scheduler's jobs (M6 step 6.6).
async fn job(config: Option<&str>, rest: &[&str]) -> Result<(), String> {
    use thea_server::scheduler;
    use thea_store::jobs::Timetable;
    let store = open(config).await?;
    let now = thea_store::now();
    scheduler::ensure(&store, now).await;
    let board = thea_server::config::Config::load(&config_path(config))?;
    let all = scheduler::described(&store, &board).await;
    let known = |name: &str| {
        all.iter().find(|j| j.name == name).ok_or_else(|| {
            let names: Vec<&str> = all.iter().map(|j| j.name.as_str()).collect();
            format!(
                "there is no job called {name:?}: the jobs are {}",
                names.join(", ")
            )
        })
    };
    let r = match rest {
        ["list"] => {
            let tz = scheduler::board_time_zone(&store).await;
            let states = store.jobs().await.map_err(words_of)?;
            for j in &all {
                let Some(s) = states.iter().find(|s| s.name == j.name) else {
                    continue;
                };
                println!("{}  ({})", j.name, j.title);
                if s.enabled {
                    println!(
                        "    {}; next {}",
                        s.timetable,
                        scheduler::when(scheduler::next_of(s, &tz), &tz)
                    );
                } else {
                    println!("    off ({})", s.timetable);
                }
                match s.last_run {
                    Some(t) => println!("    last ran {}: {}", scheduler::when(t, &tz), s.last_text),
                    None => println!("    not run yet"),
                }
            }
            Ok(())
        }
        [on @ ("on" | "off"), name] => {
            let j = known(name)?;
            let on = *on == "on";
            store
                .set_job_enabled(&j.name, on, thea_store::now())
                .await
                .map_err(words_of)?;
            let said = format!("the job {} is {}", j.name, if on { "on" } else { "off" });
            note(&store, Kind::Setting, None, said.clone()).await;
            println!("{}.", capitalized(&said));
            Ok(())
        }
        ["at", name, timetable @ ..] if !timetable.is_empty() => {
            let j = known(name)?;
            let t = Timetable::parse(&timetable.join(" "))?;
            store
                .set_job_timetable(&j.name, t, thea_store::now())
                .await
                .map_err(words_of)?;
            let said = format!("the job {} runs {t}", j.name);
            note(&store, Kind::Setting, None, said.clone()).await;
            println!("{}.", capitalized(&said));
            Ok(())
        }
        ["run", name] => {
            let j = known(name)?;
            let r = scheduler::ask_running(&store, &board, &j.name, now).await;
            if let Ok(text) = &r {
                println!("{}: {text}", j.title);
            }
            r.map(|_| ())
        }
        _ => Err(not_understood(&[&["job"], rest].concat(), "job")),
    };
    store.close().await;
    r
}

fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

async fn activity(
    config: Option<&str>,
    rest: &[&str],
    days: Option<&str>,
    kind: Option<Kind>,
    top: Option<&str>,
) -> Result<(), String> {
    let store = open(config).await?;
    let user = match rest {
        [] => None,
        ["user", username] => match find_user(&store, username).await {
            Ok(u) => Some(u.id),
            Err(e) if store.username_held(username).await.unwrap_or(false) => {
                return Err(format!(
                    "{e}: {username} was removed, and their entries now show as \"{}\"",
                    thea_store::removal::FORMER_MEMBER
                ));
            }
            Err(e) => return Err(e),
        },
        ["kinds"] => {
            let kept = store.activity_kinds().await.map_err(words_of)?;
            for k in Kind::ALL {
                println!(
                    "{} {}",
                    if kept.contains(&k) { "kept   " } else { "not kept" },
                    k.name()
                );
            }
            return Ok(());
        }
        ["days"] => {
            let days = store.activity_keep_days().await.map_err(words_of)?;
            println!("The activity log keeps entries for {days} days (`activity days <n>` changes it).");
            return Ok(());
        }
        ["days", n] => {
            let days: i64 = n
                .parse()
                .ok()
                .filter(|d| (1..=thea_store::activity::MAX_KEEP_DAYS).contains(d))
                .ok_or_else(|| {
                    format!(
                        "{n:?}: give the days to keep, 1 to {}",
                        thea_store::activity::MAX_KEEP_DAYS
                    )
                })?;
            store.set_activity_keep_days(days).await.map_err(words_of)?;
            note(
                &store,
                Kind::Setting,
                None,
                format!("the activity log keeps {days} days"),
            )
            .await;
            println!("The activity log keeps entries for {days} days.");
            return Ok(());
        }
        ["keep", "all"] => {
            store.set_activity_kinds(&Kind::ALL).await.map_err(words_of)?;
            note(
                &store,
                Kind::Setting,
                None,
                "the activity log keeps every kind".into(),
            )
            .await;
            println!("Every kind of entry is kept.");
            return Ok(());
        }
        ["keep", list] => {
            let kinds = list
                .split(',')
                .map(|k| {
                    Kind::from_name(k.trim())
                        .ok_or_else(|| format!("{k:?} is not a kind of entry (`activity kinds` lists them)"))
                })
                .collect::<Result<Vec<Kind>, String>>()?;
            store.set_activity_kinds(&kinds).await.map_err(words_of)?;
            note(
                &store,
                Kind::Setting,
                None,
                format!("the activity log keeps {list}"),
            )
            .await;
            println!(
                "Kept from now on: {}.",
                kinds.iter().map(|k| k.name()).collect::<Vec<_>>().join(", ")
            );
            return Ok(());
        }
        _ => {
            return Err(not_understood(
                &std::iter::once("activity")
                    .chain(rest.iter().copied())
                    .collect::<Vec<_>>(),
                "activity",
            ));
        }
    };
    let days: i64 = days.map_or(Ok(1), |d| {
        d.parse().map_err(|_| format!("--days {d:?} is not a number"))
    })?;
    let top: i64 = top.map_or(Ok(50), |t| {
        t.parse().map_err(|_| format!("--top {t:?} is not a number"))
    })?;
    let filter = Filter {
        since: thea_store::now() - days * 86_400,
        user,
        kind,
        limit: top,

        ..Filter::default()
    };
    let rows = store.activity(&filter).await.map_err(words_of)?;
    if rows.is_empty() {
        println!("Nothing in the activity log for that.");
    }
    let board_tz = json_string(store.setting(TIME_ZONE).await.map_err(words_of)?.as_deref());
    let tz = thea_server::facts::time_zone(None, board_tz.as_deref());
    for r in rows {
        let who = r.username.as_deref().unwrap_or("-");
        let connection = r
            .connection
            .map_or(String::new(), |n| format!(" (connection {n})"));
        println!(
            "{}  {:<15} {who}{connection}: {}",
            thea_server::live::when(r.at, &tz),
            r.kind,
            r.text
        );
    }
    Ok(())
}

/// A command that matched nothing: what was typed, and the usage lines
/// for that command only, not all hundred of them (#54).
/// The flags a condition names as `flag.<name>`, each once.
fn flags_named(expression: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = expression;
    while let Some(i) = rest.find("flag.") {
        let before = rest[..i].chars().next_back();
        let after = &rest[i + 5..];
        let name: String = after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.')
            && !name.is_empty()
            && !out.contains(&name.to_ascii_lowercase())
        {
            out.push(name.to_ascii_lowercase());
        }
        rest = after;
    }
    out
}

fn not_understood(words: &[&str], first: &str) -> String {
    let mut lines = Vec::new();
    let mut taking = false;
    for l in USAGE.lines() {
        let command = l
            .trim_start()
            .strip_prefix("thea-admin ")
            .map(|rest| rest.trim_start_matches("[--config <file or board folder>] "));
        match command {
            Some(c) => {
                taking = c.split_whitespace().next() == Some(first);
                if taking {
                    lines.push(l);
                }
            }
            // The explanation under a command line belongs to it.
            None if taking && l.starts_with("      ") => lines.push(l),
            None => taking = false,
        }
    }
    let typed = words.join(" ");
    if lines.is_empty() {
        format!("there is no command \"{first}\". `thea-admin --help` lists them all.")
    } else {
        format!(
            "\"{typed}\" is not a command this tool knows. For {first}:\n{}\n\
             (A name or an amount with a space in it goes in quotes: \"new member\", \"10 MB\".)",
            lines.join("\n")
        )
    }
}

/// One room, as `room list` shows it.
fn room_line(r: &thea_store::chat::Room) -> String {
    let mut s = format!("{}: {}", r.name, r.title);
    if !r.topic.is_empty() {
        s += &format!(" \u{2014} {}", r.topic);
    }
    s += &format!(
        " [{}; {}]",
        r.access
            .as_deref()
            .map_or("every member".to_string(), |a| format!("if {a}")),
        if r.keep_log { "keeps a log" } else { "no log" }
    );
    s
}

fn chat_hours_line(h: ChatHours) -> String {
    match h {
        ChatHours::Always => "Members may ask the admin to chat at any hour.".into(),
        ChatHours::Never => "Chat requests to the admin are off: members may leave a message instead.".into(),
        ChatHours::Between(..) => format!(
            "Members may ask the admin to chat from {} (the board's time zone); outside those hours they may leave a message.",
            h.to_string().replace('-', " to ")
        ),
    }
}

fn access_line(local_only: bool) -> &'static str {
    if local_only {
        "Local network only: visitors from the internet are turned away."
    } else {
        "Open to the internet: anyone who can reach the server may visit."
    }
}

fn locked_line(hide: bool) -> &'static str {
    if hide {
        "Locked things are hidden: members see only what they may use."
    } else {
        "Locked things are grayed out: members see what opens up later."
    }
}

/// While the walled garden is on, joining and guests wait for it.
async fn walled_note(store: &Store) {
    if join::walled_garden(store).await {
        println!("The walled garden is on, so nobody joins and no guests come in until you turn it off.");
    }
}

fn guests_line(on: bool) -> &'static str {
    if on {
        "Guests are welcome: visitors may look around without an account."
    } else {
        "No guests: visitors need an account."
    }
}

fn list(items: &[String]) -> String {
    if items.is_empty() {
        "none".into()
    } else {
        items.join(", ")
    }
}

async fn find_user(store: &Store, username: &str) -> Result<thea_store::User, String> {
    store
        .user_by_username(username)
        .await
        .map_err(words_of)?
        .ok_or_else(|| format!("no member called {username:?}"))
}

async fn find_template(store: &Store, name: &str) -> Result<thea_store::Template, String> {
    store
        .template(name)
        .await
        .map_err(words_of)?
        .ok_or_else(|| format!("no template called {name:?} (see: template list)"))
}

fn yes_no(word: &str, flag: &str) -> Result<bool, String> {
    match word {
        "yes" | "on" | "true" => Ok(true),
        "no" | "off" | "false" => Ok(false),
        _ => Err(format!("{flag} takes yes or no")),
    }
}

async fn find_library(store: &Store, name: &str) -> Result<Library, String> {
    store
        .library_by_name(name)
        .await
        .map_err(words_of)?
        .ok_or_else(|| format!("there is no library called {name:?} (see: library list)"))
}

async fn find_file(store: &Store, library: &str, name: &str) -> Result<(Library, FileRow), String> {
    let l = find_library(store, library).await?;
    let f = store
        .file_by_name(l.id, name)
        .await
        .map_err(words_of)?
        .ok_or_else(|| {
            format!(
                "there is no file called {name:?} in {} (see: file list {})",
                l.name, l.name
            )
        })?;
    Ok((l, f))
}

/// One file, as `file list` shows it.
/// Who sent a file, for messages.
fn uploader(f: &FileRow) -> String {
    f.uploader.clone().unwrap_or_else(|| "The uploader".into())
}

/// A file on one line; `library_price` is its library's, which it costs
/// unless it has its own.
fn file_line(f: &FileRow, library_price: i64) -> String {
    let mut s = format!(
        "{:<32} {:>10}",
        f.name,
        thea_server::files::size_words(u64::try_from(f.size).unwrap_or(0))
    );
    if !f.title.is_empty() {
        s += &format!("  {}", f.title);
    }
    if f.status == FileStatus::Pending {
        s += "  [waiting for approval]";
    }
    if f.missing {
        s += "  [missing]";
    }
    let price = if f.price > 0 { f.price } else { library_price };
    if price > 0 {
        s += &format!("  [{}]", credits_words(price));
    }
    s
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The board's settings and database, for commands that need its folders.
async fn open_board(given: Option<&str>) -> Result<(thea_server::config::Config, Store), String> {
    let store = open(given).await?;
    let config = thea_server::config::Config::load(&config_path(given))?;
    Ok((config, store))
}

fn words_of(e: StoreError) -> String {
    e.to_string()
}

/// The board's settings file: `--config` (a file or a board folder), else
/// `./thea-server.toml`, else the system one.
/// The board's name, or nothing when its settings file cannot be read.
fn config_board_name(given: Option<&str>) -> String {
    thea_server::config::Config::load(&config_path(given))
        .map(|c| c.board.name)
        .unwrap_or_default()
}

/// The names nobody may join with whatever the list says (S3).
fn always_kept_line() -> String {
    format!(
        "Always kept, as they would pass for the board itself: {}, the board's own name, and guests' names such as Guest 2.",
        thea_store::username::BOARD_VOICE.join(", ")
    )
}

fn config_path(given: Option<&str>) -> PathBuf {
    match given {
        Some(p) if Path::new(p).is_dir() => Path::new(p).join("thea-server.toml"),
        Some(p) => PathBuf::from(p),
        None if Path::new("thea-server.toml").exists() => PathBuf::from("thea-server.toml"),
        None => PathBuf::from("/etc/theabbs/thea-server.toml"),
    }
}

async fn open(given: Option<&str>) -> Result<Store, String> {
    let path = config_path(given);
    if given.is_none() && !path.exists() {
        return Err(format!(
            "no board here: there is no thea-server.toml in this folder, and no {}. \
             Run this in the board's folder, or name it with --config <board folder>.",
            path.display()
        ));
    }
    // The packaged board is its group's: say how to join it (D-111).
    let hint = |e: String| {
        if e.contains("Permission denied") {
            format!(
                "{e}\nThe packaged board opens only for accounts in the theabbs group. \
                 If theabbs-setup added you just now, sign out and in again; \
                 otherwise run `sudo usermod -aG theabbs $USER` first."
            )
        } else {
            e
        }
    };
    let config = thea_server::config::Config::load(&path).map_err(hint)?;
    Store::open(&config.path(&config.paths.database))
        .await
        .map_err(|e| hint(format!("database: {e}")))
}

/// Asks before a removal that takes something with it (`question` says
/// what): the admin types `name` to go on, or gives --yes.
fn sure(question: Option<String>, name: &str, yes: bool) -> Result<(), String> {
    let Some(question) = question else { return Ok(()) };
    if yes {
        return Ok(());
    }
    if !std::io::stdin().is_terminal() {
        return Err(format!("{question} Give --yes to go on without being asked."));
    }
    println!("{question}");
    print!("Type {name} to go on: ");
    std::io::Write::flush(&mut std::io::stdout()).map_err(|e| e.to_string())?;
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    if line.trim() == name {
        Ok(())
    } else {
        Err("nothing was removed".into())
    }
}

/// Before `user remove --erase`, which can't be undone: what goes, then
/// the handle typed back (the guide test's A7). Without a terminal to ask
/// at, `--yes` is needed.
async fn sure_to_erase(store: &Store, u: &thea_store::User) -> Result<(), String> {
    if !std::io::stdin().is_terminal() {
        return Err("--erase can't be undone: give --yes as well to erase without being asked".into());
    }
    let mut files = Vec::new();
    for id in store.uploads_by(u.id).await.map_err(words_of)? {
        if let Ok(Some(f)) = store.file(id).await {
            files.push(f.name);
        }
    }
    println!(
        "Erasing {} deletes their posts, chat lines and activity-log entries, and {}.",
        u.username,
        if files.is_empty() {
            "they uploaded no files".to_string()
        } else {
            format!(
                "these files they uploaded, from the libraries' folders too: {}",
                files.join(", ")
            )
        }
    );
    print!("This can't be undone. Type {} to go on: ", u.username);
    std::io::Write::flush(&mut std::io::stdout()).map_err(|e| e.to_string())?;
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    if line.trim() == u.username {
        Ok(())
    } else {
        Err("nothing was erased".into())
    }
}

/// Where a permission was set, for the activity log.
fn scope_words(forum: Option<&str>, library: Option<&str>) -> String {
    match (forum, library) {
        (_, Some(l)) => format!("for the library {l}"),
        (Some(c), None) => format!("for the forum {c}"),
        (None, None) => "for the whole board".to_string(),
    }
}

/// Asks for a password twice: without echo at a terminal, else one line
/// each from standard input (for scripts).
fn ask_twice(prompt: &str) -> Result<String, String> {
    let read = |p: &str| -> Result<String, String> {
        if std::io::stdin().is_terminal() {
            rpassword::prompt_password(format!("{p}: ")).map_err(|e| e.to_string())
        } else {
            let mut line = String::new();
            std::io::stdin()
                .lock()
                .read_line(&mut line)
                .map_err(|e| e.to_string())?;
            Ok(line.trim_end_matches(['\r', '\n']).to_string())
        }
    };
    let first = read(prompt)?;
    thea_store::check_password(&first).map_err(words_of)?;
    let second = read("The same again")?;
    if first != second {
        return Err("the two passwords are not the same".into());
    }
    Ok(first)
}

async fn init(dir: &Path, name: &str, screens: Option<&Path>) -> Result<(), String> {
    if name.trim().is_empty() || name.chars().any(char::is_control) || name.chars().count() > 60 {
        return Err("the board name has 1 to 60 characters, none of them control characters".into());
    }
    if dir.exists()
        && std::fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .next()
            .is_some()
    {
        return Err(format!("{} is not empty", dir.display()));
    }
    let from = screens.map(Path::to_path_buf).unwrap_or_else(starter_screens);
    if !from.join("sign_in.screen").exists() && !from.join("login.screen").exists() {
        return Err(format!(
            "no starter screens in {} (give --screens <folder>)",
            from.display()
        ));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let toml = dir.join("thea-server.toml");
    std::fs::write(&toml, thea_server::config::template(name)).map_err(|e| e.to_string())?;
    let config = thea_server::config::Config::load(&toml)?;
    copy_dir(&from, &config.path(&config.paths.screens)).map_err(|e| format!("copying the screens: {e}"))?;
    // The starter documents sit beside the starter screens.
    let docs = config.path(&config.paths.documents);
    match from.parent().map(|p| p.join("documents")) {
        Some(d) if d.is_dir() => copy_dir(&d, &docs).map_err(|e| format!("copying the documents: {e}"))?,
        _ => std::fs::create_dir_all(&docs).map_err(|e| format!("{}: {e}", docs.display()))?,
    }
    let store = Store::open(&config.path(&config.paths.database))
        .await
        .map_err(|e| format!("database: {e}"))?;
    thea_server::starter::seed(&store)
        .await
        .map_err(|e| format!("database: {e}"))?;
    // The starter libraries' folders, with the starter files (beside the
    // starter screens, like the documents), recorded by a scan.
    for library in store.libraries(None).await.map_err(words_of)? {
        let to = thea_server::files::folder(&config, &library);
        match from.parent().map(|p| p.join("files").join(&library.name)) {
            Some(d) if d.is_dir() => copy_dir(&d, &to).map_err(|e| format!("copying the files: {e}"))?,
            _ => std::fs::create_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?,
        }
        thea_server::files::scan(&store, &config, &library)
            .await
            .map_err(|e| e.to_string())?;
    }
    // The sample add-ons beside the starter screens (a release has them;
    // in the source tree scripts/build-addons.sh makes them): installed,
    // off until the admin grants them.
    let mut samples = Vec::new();
    if let Some(dir) = from.parent().map(|p| p.join("addons"))
        && let Ok(entries) = std::fs::read_dir(&dir)
    {
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        found.sort();
        for addon in found {
            match thea_server::addons::install(&store, &config, &addon, false).await {
                Ok(i) => samples.push(i.manifest.name),
                Err(e) => eprintln!("thea-admin: the add-on in {}: {e}", addon.display()),
            }
        }
    }
    store.close().await;
    let cert = config.path(&config.paths.certificate);
    thea_net::tls::load_or_make(&cert, &config.path(&config.paths.key), &config.server.names)
        .map_err(|e| e.to_string())?;
    let pem = std::fs::read(&cert).map_err(|e| e.to_string())?;
    let pin = thea_net::tls::pin_of_pem(&pem).map_err(|e| e.to_string())?;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(
        out,
        "Made the board {name:?} in {}.\n\
         Its key is {pin}\n\
         (publish it: members see it in the Key column of their board list after\n\
         their first visit, and can compare it with yours).\n\n\
         Next:\n  thea-admin --config {} user create <your username> --admin\n  thea-server {}",
        dir.display(),
        dir.display(),
        toml.display()
    );
    if !samples.is_empty() {
        let _ = writeln!(
            out,
            "\nThe sample add-ons {} are installed but off: `thea-admin addon show <name>`\n\
             says what each asks to do, and `addon grant` then `addon on` start one.",
            samples.join(" and ")
        );
    }
    Ok(())
}

/// System scope, a forum's with --forum, or a library's with
/// --library.
async fn permission_scope(
    store: &Store,
    forum: Option<&str>,
    library: Option<&str>,
) -> Result<Scope, String> {
    if let Some(name) = library {
        if forum.is_some() {
            return Err("give --forum or --library, not both".into());
        }
        let l = find_library(store, name).await?;
        return Ok(Scope::Library {
            id: l.id,
            forum: l.forum_id,
        });
    }
    let Some(name) = forum else {
        return Ok(Scope::System);
    };
    match store.forum_by_name(name).await.map_err(words_of)? {
        Some(c) => Ok(Scope::Forum(c.id)),
        None => Err(format!("there is no forum called {name:?} (see: forum list)")),
    }
}

/// The board's documents folder.
fn documents_dir(given: Option<&str>) -> Result<PathBuf, String> {
    let config = thea_server::config::Config::load(&config_path(given))?;
    Ok(config.path(&config.paths.documents))
}

fn doc_import(given: Option<&str>, file: &Path, name: &str, replace: bool) -> Result<(), String> {
    let dir = documents_dir(given)?;
    match thea_server::documents::import(&dir, file, name, replace) {
        Ok(said) => {
            println!("{said}");
            Ok(())
        }
        Err(e) if e.ends_with("exists already") => Err(format!("{e} (add --replace to write over it)")),
        Err(e) => Err(e),
    }
}

fn doc_check(given: Option<&str>) -> Result<(), String> {
    let dir = documents_dir(given)?;
    let all = thea_server::documents::check_all(&dir)?;
    let mut bad = 0;
    for d in &all {
        match &d.problem {
            None => println!("ok    {}.rtext", d.name),
            Some(p) => {
                bad += 1;
                println!("BAD   {}.rtext: {p}", d.name);
            }
        }
    }
    match (all.len(), bad) {
        (0, _) => Err(format!("no documents in {}", dir.display())),
        (_, 0) => Ok(()),
        (n, 1) => Err(format!("1 document of {n} has problems")),
        (n, b) => Err(format!("{b} of {n} documents have problems")),
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let kind = e.file_type()?;
        let target = to.join(e.file_name());
        if kind.is_symlink() {
            continue;
        } else if kind.is_dir() {
            copy_dir(&e.path(), &target)?;
        } else {
            std::fs::copy(e.path(), target)?;
        }
    }
    Ok(())
}
