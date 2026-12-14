# Changelog

What changed in each TheaBBS release. Versions are `0.MILESTONE.FIX` while TheaBBS is alpha
(decision D-77): 0.6.0 is the end of milestone M6, 0.6.1 a fix to it, 0.7.0 the end of M7.
The newest is first. While a version is being made, its notes collect under **Unreleased**.

## [Unreleased]

The coming **0.6.0**, milestone M6, "The sysop's chair".

### Added

- **The configuration app, `thea-conf`**: the whole board set up from pages, with no command
  line needed: the board's settings and invitations, members (with templates, flags,
  permissions, profile fields and reports), areas, messages, documents and screens,
  statistics, the activity log, scheduled jobs and backups.
- **The Sysop menu in the terminal**: who is on, approvals, the activity log and reported
  profiles, without leaving the board.
- **Time and downloads**: time on the board is counted per call and per day; download ratios
  with a free start and carry-over; accounts that expire.
- **Credits**: members earn and spend them, and uploaders get a share of what their files
  sell for.
- **An activity log** of what happens on the board, and **a scheduler** that runs five
  clean-up jobs at night.
- **Members' own settings**: about you, profile fields the sysop defines, a profile picture,
  changing your password, and the computers that remember you. **Someone else** logs in as
  another member without forgetting your remembered login.
- **Community moderation**: any member can report a profile; after enough reports it is hidden
  until the sysop looks at it (D-75).
- **Removing a member**, with what they wrote kept or removed.
- **Versions**: every program answers `--version`; releases with a ready-to-run Linux build
  (D-77).
- **The guides** brought up to date, and a new guide to the configuration app.

### Changed

- The terminal and the screen viewer are GTK4 programs now (D-65).
- The project is called TheaBBS, with Thea as its mascot (D-70, D-71), and the repository is
  public (D-76).

## Before 0.6.0

There were no releases before 0.6.0. The milestones that led up to it:

- **M5, Files**: file libraries with a download queue that resumes, uploads the sysop
  approves, previews, thumbnails, archive listings, search, and mail attachments.
- **M4, Talk**: forums, mail, live chat and paging, with private mail and private chat sealed
  end to end; who is on, notifications, and a rich-text editor.
- **M3, Who you are**: joining, two-step login, conditions and placeholders on screens,
  templates and permissions.
- **M2, First call**: the server and the terminal over TLS, logging in and clicking through
  a board's screens.
- **M1, Screens on screen**: the screen format, its renderer and the screen viewer.
- **M0, Foundations**: the workspace, its checks and its documents.
