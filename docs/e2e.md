# TheaBBS end-to-end encryption for private messages (draft)

Status: keys built in M4 step 4.7 and mail in 4.8 (2026-12-13); private chat follows in 4.9. Decided in **D-36**: private messages are end-to-end encrypted, so only the people they are addressed to can read them, not the server and not the admin. D-37, D-38, D-48 and D-49 are decided in `DECISIONS.md`.

## 1. What is covered

| Kind | End-to-end? | Why |
|---|---|---|
| Private mail between users, attachments included | **Yes** | The case the decision is about |
| Private (one-to-one) chat | **Yes** | Same reason |
| Forums, chat rooms, documents, file libraries | No | Everyone with access can read them anyway; TLS protects them on the internet |
| Mail from the system or an add-on ("TriviaBot") | Encrypted to the recipient, but the server wrote it | Shown with a "from the system" label, so nobody mistakes it for private |
| Pages and admin broadcasts | No | Short notices, not conversations |

Everything, encrypted or not, still travels inside TLS (**D-09**).

## 2. What the server still sees

End-to-end hides the **content**, not the fact that people talk. The server knows the sender, the recipients, the time and the size, because it has to deliver the message and count allowances. The subject, the body, and attachment names and contents are encrypted.

## 3. Keys

- Each user has a **key pair for encryption** and **one for signing** (Ed25519), made by the terminal at the first sign-in after this feature exists. The private keys never leave the terminal unencrypted. The public keys are stored on the server for others to fetch.
- The encryption key is age's **hybrid post-quantum** kind (`age1pq…`: ML-KEM-768 with X25519), not plain X25519, which age 0.13 keeps only behind a "legacy" feature (**D-49**). A recording of today's mail cannot be opened later by a quantum computer.
- **On the member's computer** (**D-48**): all private keys for every board and username are kept in files under the terminal's `keys/` folder, one per board and username, each locked with one **master key** that lives in the system keyring (the Secret Service on Linux, through `secret-service` 6; the Credential Manager on Windows, through `keyring-core`). The keyring holds one item, not one per board. The terminal asks the keyring on its own thread, so an unlock prompt never freezes the screen. Without a keyring (or with `THEA_TERM_NO_KEYRING` set), the key file is locked with the key passphrase instead, and the terminal asks for it once per visit.
- **Another computer** gets the keys from a backup kept on the server, locked with a separate **key passphrase** that the server never sees (**D-37**, decided). The sign-in password cannot do this job, because the server sees it when checking it. The terminal can also make a **recovery code** (24 characters in groups of four; easily confused letters are read either way) that opens the same backup. Opening the backup with the code asks for a new passphrase at once, which makes a new backup and a new code, so the old ones stop working.
- Passphrases and codes are stretched with scrypt (work factor 18, about 256 MiB). The terminal refuses files that ask for more than that, so a hostile backup cannot demand gigabytes, and a slow or busy computer still opens its own keys.
- **Checking keys.** An admin who controls the server could hand out a fake public key and read what is sent to it. Two defenses:
  - The terminal **remembers** each contact's key the first time it sees it and **warns loudly** if it changes.
  - Each pair of users has a **safety number** that they can compare by voice or in person. A matching number proves no one is in the middle.
  
  Without a comparison, the protection against a dishonest server starts from the first message, not before it. Every serious messenger has this same limit.

## 4. How a mail is sent

1. The sender's terminal fetches the recipients' public keys (checking them against remembered keys).
2. It builds the message (subject, body, attachment names, file keys and time) and signs it with the sender's signing key, so recipients know who wrote it.
3. It encrypts the signed message to every recipient **and to the sender**, so the sender's "sent" folder stays readable. This uses the **age** format (`age` crate 0.13.0): a small, well-reviewed design with several recipients per message.
4. Attachments are encrypted with their own random key, which travels inside the message. The server stores and transfers only ciphertext, so transfer resume and allowances work unchanged.
5. The server stores the encrypted message and delivers it.

Forwarding and replying quoting the original happen in the terminal, which decrypts and re-encrypts.

As built (`thea-e2e::letter`): the letter (from, to, subject, body, time) is CBOR, signed with Ed25519 over a fixed "TheaBBS letter v1" label followed by the letter, and the letter, the signing key and the signature are sealed together with age to every recipient's hybrid key and the sender's. Opening checks the signature; a bad one hides the letter. The terminal then checks three things: the signing key is the one it remembers for the sender (fetching and remembering it the first time), the letter names the same sender the board delivered it from, and system mail is marked as such by the board. Any mismatch is shown as a warning above the letter.

Attachments (M5 step 5.7, `thea-e2e::attachment`): each file is sealed with age to a fresh hybrid identity of its own; that identity string is the file's key and travels in the letter with the name, size and the BLAKE3 hash of the sealed bytes. The sealed file goes up before the letter, and the board stores it under its hash. The recipient's terminal downloads it, checks the size, opens it with the key and writes the plain file; a damaged file is refused.

## 5. Private chat

A live chat between two users uses **Olm** (`vodozemac` 0.12.0, the audited library behind Matrix): a "double ratchet" that changes keys with every message. A key stolen later cannot unlock older lines (forward secrecy). History is kept **only in each user's terminal**, encrypted there; the server forgets each line once delivered (**D-38**, decided).

As built (`thea-e2e::private`, 4.9): each chat makes **fresh Olm keys** on both sides and exchanges them through the relay, signed with each member's long-term Ed25519 key, instead of publishing one-time keys on the server (**D-52**). The answering side sends an offer (its new identity and one-time key, signed); the requester checks it against the answerer's remembered public keys, opens an Olm session and sends back its own signed identity with a first sealed line. The requester's signature also covers the answerer's one-time key, so an old opening cannot be replayed. Olm v1 is used, as `vodozemac` keeps v2 behind an experimental switch. Each terminal keeps the last 1000 lines per contact in a file beside its keys, sealed with age to its own key.

Mail does not use a ratchet: it has to stay readable on every one of the user's computers, years later, the way stored mail works in every e-mail encryption system.

## 6. What changes for features

- **Search** of private mail runs in the terminal, over messages it has decrypted. The server cannot search it.
- **Add-ons**: the `mail-filter` hook and mail events see only the sender, recipients, time and size. An add-on cannot read private mail, whatever capabilities it holds.
- **Admin powers**: an admin can still delete mail, limit how much a user sends, and see the activity log, but cannot read the content. The admin tools never offer to.
- **Shared mailboxes** (`mail_access` in `data-model.md`) are dropped for private mail: giving a third person a copy would mean trusting the server to say who that person is. They remain possible for system mail.
- **A user who loses their keys** with no backup loses their old private mail. New mail works again with new keys, and contacts see the "key changed" warning.
- **Deleted users**: their public keys are removed and mail to them is deleted, as before.

## 7. Wire and storage

- `data-model.md` §3.9 gains `user_keys` (public keys, created and revoked times) and `key_backups` (one locked blob per user). `mail` keeps the sender, time and size; subject and body become one encrypted `envelope`.
- `protocol.md` gains `GetMyKeys` → `MyKeys`, `PutKeys`, `PutKeyBackup`, `GetKeys{usernames}` → `Keys`, and the encrypted mail and chat payloads, all as opaque bytes inside CBOR (**D-10**).
- The code is in the `thea-e2e` crate, shared by the server (which only checks that public keys are well formed) and the terminal.

## 8. When

Part of **M4** (Talk): private mail and private chat are encrypted from their first version, so no plain-text private mail ever needs migrating. Forums and chat rooms in M4 are unaffected.
