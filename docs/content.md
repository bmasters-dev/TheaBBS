# TheaBBS content: documents, forums, mail, files, chat (draft)

Status: draft, 2026-12-13. Decisions marked **D-nn** are listed in `DECISIONS.md`. Tables are in `data-model.md`.

## 1. Formatted text

Announcements (documents), forum messages, mail, file descriptions and the "about" text in profiles all use one format of our own, **TheaBBS rich text** (**D-29**, decided): what you see while writing is what readers see.

### 1.1 The document model

A document is a list of **blocks**, and each block holds **runs** of text with a style:

- Blocks: paragraph, heading (three levels), bulleted or numbered list item (nesting allowed), quote, code, horizontal rule, image (from the board's assets or the message's attachments), and a simple table.
- Each paragraph-like block has an alignment: left, center, right or justified.
- Run styles: bold, italic, underline, strike-through, color, highlight color, font (the bundled fonts and board fonts, `terminal.md`), size (a few named steps, not free points), and link.
- **Stored as** RON text in `.rtext` files for documents the admin keeps on disk (readable and hand-editable, like screens), and as CBOR in the database and inside encrypted mail envelopes (`e2e.md`). Both are the same Rust types, with a version number so the format can grow.

### 1.2 The editor

- A **WYSIWYG editor** in the terminal: a toolbar (bold, italic, underline, color, font, size, alignment, lists, quote, link, image, table) and the usual shortcuts (Ctrl+B, Ctrl+I, Ctrl+U, Ctrl+K for a link).
- Built on **cosmic-text's editor** with styled spans, the same text engine that draws screens (**D-25**), so text looks the same in the editor, the reader and on screens.
- **Markdown as a typing shortcut and for import**: typing `**bold**`, `# ` or `- ` at the start of a line turns into formatting as you type, and pasting Markdown converts it. `thea-admin doc import file.md` converts a Markdown file into a document; `pulldown-cmark` does the parsing.
- Quoting in replies copies the quoted part with its formatting into a quote block.
- **Spell check (D-42)**: our own checker with a bundled English dictionary (American spelling by default; British or both by choice, D-43). It runs in the terminal only, so a draft never leaves the member's machine. Wrong words are underlined, and a right click offers suggestions, "Add to my dictionary" and "Ignore". The same checker works in chat (§6).

### 1.3 Rules that keep it safe

- No HTML, no scripts, no images from outside the board. Links to outside sites are shown and confirmed before the terminal opens a browser.
- Placeholders (`{bbs.users}`) are allowed in document text and filled in only inside text runs, so a value such as a member's username can never turn into a link or formatting (`expressions.md` §4).
- A **plain-text copy** is extracted from every document for search (FTS5), notifications and previews. For encrypted private mail this happens only in the terminal.

## 2. Documents (announcements)

- Rich-text files (`.rtext`) in `/var/lib/theabbs/documents/`, opened with the `Document(name, title)` action in a viewer window. The admin writes and edits them with the same editor, from the terminal's admin mode.
- A document may contain placeholders (`{bbs.users}`), filled in when it is opened. They are replaced inside text runs only, so a value such as a member's username can never turn into a link or formatting (`expressions.md` §4).
- **Rotating content**: a document name can point to a folder, and the viewer shows a random file, or, if the folder holds a file called `in-turn`, the next one on each of the member's calls.
- `thea-admin doc import <file.md> <name>` turns Markdown into a document, and `thea-admin doc check` checks them all. Settings file: `paths.documents` (default `documents`, beside the settings).
- **Pictures** in documents name a file in `documents/pictures/` (PNG, JPEG, GIF, WebP or BMP, at most 8 MiB each). The board sends each document's pictures with it; the terminal shows them at their own size, made smaller to fit the window. The editor's picture picker lists the same folder (up to 200 pictures and 64 MiB together) until uploads arrive in M5. A picture that is missing, too big, or a link leading out of the folder shows its caption instead.

## 3. Forums

- Forums contain topics; topics contain messages. Messages form a reply tree (`parent_id`).
- The terminal's forum window shows a topic list (unread counts, last post, sticky and locked marks) and a reader. The reader can show a topic **flat** (oldest first, with "in reply to" links) or as a **tree** (**D-30**: flat by default, tree as a per-user option).
- Unread tracking per user and topic; "next unread" across a forum; "mark all read".
- Public messages can be addressed to someone ("To: Admin"), and that person is notified.
- Editing your own message within a board-set window; moderators can edit, move, lock, sticky and delete.
- Quoting a passage of the message you reply to.

## 4. Mail

- Private messages between users, with several recipients, a subject, formatted text, and file attachments (size limit and permission set by the board). Attachments come in M5 (**D-50**); the rest is built in M4 step 4.8.
- **End-to-end encrypted** (**D-36**, `e2e.md`): only the sender and recipients can read them, not the server or the admin. Searching private mail happens in the terminal.
- Folders: inbox, sent, and archive. Read receipts are not shown to senders.
- New mail sets `session.new_mail` (unread mail waiting) and `user.new.mail` (how many), shows in the status bar, and arrives with a notice.
- Replying and forwarding quote the letter; the terminal does it, since only it can read the letter. Messages left for the admin outside chat hours also arrive as mail "from the system" to each admin.
- **Internet e-mail** (sending to and receiving from outside addresses) is not in the first version (**D-20**).

## 5. File libraries

- Library lists per forum, file lists with sort and filter (name, date, size, downloads), and a details panel with the description, the uploader, the thumbnail, and an archive listing for `.zip`, `.7z`, `.tar.*` and `.lha` files.
- **Download queue**: add files from any library, download them all, resume after a break (`protocol.md` §8).
- **Uploads**: one or more files with a title and description. They land with status `pending` unless the uploader's permissions say otherwise. Upload checks run first: size limit, duplicate check by hash, optional virus scan with ClamAV if installed (an add-on hook, `addons.md`).
- **Previews**: pictures get thumbnails and a larger preview on request.
- **Search** across all libraries the member can see: name, title and description, using SQLite full-text search (FTS5).
- "New since last visit" per library, and a board-wide "new files" list.

## 6. Chat and chat requests

- **Chat rooms**: named rooms, each with an access expression, a topic, and optional logging (a room with a log shows latecomers its last 30 lines). Actions (`/me`), mentions (`@username` sends that member a notice wherever they are on the board), join and leave notices, and a flood limit (`[chat]` in `thea-server.toml`, 5 lines in 10 seconds by default). The line being typed is spell-checked (§1.2, D-42), with fixes on a right click. Guests can't chat (D-47).
- **Private chat** between two users, started by a chat request, end-to-end encrypted (`e2e.md` §5).
- **Chat requests**: invite a member who's online, from the who's-online window, with an optional note; they can accept, refuse, or set "do not disturb". **Asks the admin to chat** rings every member holding `admin.chat` inside the board's chat hours (`thea-admin chat-hours`), and otherwise offers to leave a message. Screens can test `bbs.admin_available` (in chat hours, and an admin is on and not busy). Guests may asks the admin to chat but not other members.
- **Who's online**: list of members with connection, username, what they are doing (the slot kinds, not the details), and time on.
- **Admin broadcast**: a message to every member, or one member, shown as a notification.

## 7. Search and "what's new"

- One **search** window: files, forum messages, documents and users, each filtered by the member's permissions.
- A **"since your last visit"** summary (new mail, new files, new messages in followed forums), which a board can show from a screen with placeholders such as `{user.new.files}` and `{user.new.messages}`.
