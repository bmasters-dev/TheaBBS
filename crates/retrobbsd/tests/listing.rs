//! Archive listings (plan-m5.md 5.5): each kind listed from a small
//! archive made here, and the limits held against hostile ones.
#![allow(clippy::unwrap_used)]

use retrobbs_proto::files::{ListEntry, MAX_LISTING};
use retrobbsd::listing::{Kind, kind, list};
use std::io::Write;
use std::path::Path;

/// 2023-11-14 22:13:20 UTC.
const WHEN: u64 = 1_700_000_000;

fn names(entries: &[ListEntry]) -> Vec<(String, u64, bool)> {
    entries
        .iter()
        .map(|e| (e.name.clone(), e.size, e.folder))
        .collect()
}

fn expected() -> Vec<(String, u64, bool)> {
    vec![
        ("docs/".into(), 0, true),
        ("docs/manual.txt".into(), 100, false),
        ("readme.txt".into(), 12, false),
    ]
}

fn tar_bytes() -> Vec<u8> {
    let mut b = tar::Builder::new(Vec::new());
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(tar::EntryType::Directory);
    h.set_size(0);
    h.set_mode(0o755);
    h.set_mtime(WHEN);
    h.set_cksum();
    b.append_data(&mut h, "docs/", std::io::empty()).unwrap();
    for (name, size) in [("docs/manual.txt", 100usize), ("readme.txt", 12)] {
        let mut h = tar::Header::new_gnu();
        h.set_size(size as u64);
        h.set_mode(0o644);
        h.set_mtime(WHEN);
        h.set_cksum();
        b.append_data(&mut h, name, &vec![b'x'; size][..]).unwrap();
    }
    b.into_inner().unwrap()
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    p
}

#[test]
fn tars_plain_and_compressed() {
    let dir = tempfile::tempdir().unwrap();
    let tar = tar_bytes();
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&tar).unwrap();
    let gz = gz.finish().unwrap();
    let mut xz = lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::with_preset(1)).unwrap();
    xz.write_all(&tar).unwrap();
    let xz = xz.finish().unwrap();
    let zst = ruzstd::encoding::compress_to_vec(&tar[..], ruzstd::encoding::CompressionLevel::Fastest);
    for (name, bytes) in [
        ("a.tar", &tar),
        ("a.tar.gz", &gz),
        ("a.tgz", &gz),
        ("a.tar.xz", &xz),
        ("a.tar.zst", &zst),
    ] {
        let p = write(dir.path(), name, bytes);
        let l = list(&p, kind(name).unwrap()).unwrap();
        assert_eq!(names(&l.entries), expected(), "{name}");
        assert!(!l.more && l.problem.is_none(), "{name}: {l:?}");
        assert_eq!(l.entries[2].date, Some(WHEN as i64), "{name}");
    }
    // Not a tar at all: nothing listed, and it says so.
    let p = write(dir.path(), "junk.tar.gz", b"not gzip");
    assert!(list(&p, Kind::TarGz).is_err());
}

#[test]
fn seven_z() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(src.join("docs")).unwrap();
    std::fs::write(src.join("readme.txt"), [b'x'; 12]).unwrap();
    std::fs::write(src.join("docs/manual.txt"), [b'x'; 100]).unwrap();
    let p = dir.path().join("a.7z");
    sevenz_rust2::compress_to_path(&src, &p).unwrap();
    let l = list(&p, Kind::SevenZ).unwrap();
    let mut got = names(&l.entries);
    got.sort();
    let mut want = expected();
    // 7z keeps folder names without the slash; ours are marked folders.
    want[0].0 = "docs".into();
    want.sort();
    assert_eq!(got, want);
    assert_eq!(l.total, Some(3));
    assert!(l.entries.iter().all(|e| e.date.is_some()));
}

/// A zip made by hand, stored (no compression): local headers, the
/// central directory, and the end record. `claim` overrides the entry
/// count the end record gives.
fn zip(files: &[(&[u8], usize, bool)], claim: Option<u16>) -> Vec<u8> {
    // 2026-12-13 19:20:30
    let (time, date): (u16, u16) = ((19 << 11) | (20 << 5) | 15, ((2026 - 1980) << 9) | (12 << 5) | 13);
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, size, utf8) in files {
        let at = out.len() as u32;
        let flags: u16 = if *utf8 { 0x800 } else { 0 };
        let name_len = name.len() as u16;
        out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04, 10, 0]);
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&time.to_le_bytes());
        out.extend_from_slice(&date.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&(*size as u32).to_le_bytes());
        out.extend_from_slice(&(*size as u32).to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(name);
        out.extend(std::iter::repeat_n(b'x', *size));
        central.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02, 20, 0, 10, 0]);
        central.extend_from_slice(&flags.to_le_bytes());
        central.extend_from_slice(&[0, 0]);
        central.extend_from_slice(&time.to_le_bytes());
        central.extend_from_slice(&date.to_le_bytes());
        central.extend_from_slice(&[0; 4]);
        central.extend_from_slice(&(*size as u32).to_le_bytes());
        central.extend_from_slice(&(*size as u32).to_le_bytes());
        central.extend_from_slice(&name_len.to_le_bytes());
        central.extend_from_slice(&[0; 12]);
        central.extend_from_slice(&at.to_le_bytes());
        central.extend_from_slice(name);
    }
    let cd_at = out.len() as u32;
    let count = claim.unwrap_or(files.len().min(0xffff) as u16);
    out.extend_from_slice(&central);
    out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0]);
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&cd_at.to_le_bytes());
    out.extend_from_slice(b"\x05\x00hello");
    out
}

#[test]
fn zips_old_and_new_names() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = zip(
        &[
            (b"docs/", 0, false),
            (b"docs/manual.txt", 100, false),
            (b"caf\x82.txt", 3, false),
            ("über.txt".as_bytes(), 5, true),
            (b"evil\xe2\x80\xaetxt.exe", 1, true),
        ],
        None,
    );
    let p = write(dir.path(), "a.zip", &bytes);
    let l = list(&p, Kind::Zip).unwrap();
    assert_eq!(
        names(&l.entries),
        vec![
            ("docs/".to_string(), 0, true),
            ("docs/manual.txt".into(), 100, false),
            ("café.txt".into(), 3, false),
            ("über.txt".into(), 5, false),
            ("eviltxt.exe".into(), 1, false),
        ]
    );
    assert_eq!(l.entries[1].date, Some(1_797_189_630));
    assert_eq!((l.total, l.more, l.problem.clone()), (Some(5), false, None));

    // Not a zip, and a zip whose index points past its end.
    let p = write(dir.path(), "junk.zip", b"PK but nothing more");
    assert!(list(&p, Kind::Zip).is_err());
    let mut cut = bytes.clone();
    let n = cut.len();
    cut[n - 9] = 0xff; // the index's offset, far past the end
    let p = write(dir.path(), "cut.zip", &cut);
    assert!(list(&p, Kind::Zip).is_err());
}

#[test]
fn a_zip_bombs_listing_stops_at_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..MAX_LISTING + 2_000).map(|n| format!("f{n}")).collect();
    let files: Vec<(&[u8], usize, bool)> = names.iter().map(|n| (n.as_bytes(), 0, false)).collect();
    let p = write(dir.path(), "many.zip", &zip(&files, None));
    let started = std::time::Instant::now();
    let l = list(&p, Kind::Zip).unwrap();
    assert_eq!(l.entries.len(), MAX_LISTING);
    assert!(l.more);
    assert_eq!(l.total, Some((MAX_LISTING + 2_000) as u64));
    assert!(started.elapsed().as_secs() < 5);

    // An index claiming far more entries than it has: listed as it is.
    let p = write(dir.path(), "liar.zip", &zip(&files[..3], Some(0xffff)));
    let l = list(&p, Kind::Zip).unwrap();
    assert_eq!(l.entries.len(), 3);
    assert!(l.problem.is_some(), "it says the index ended early");
}

/// A level-0 LHA header for a stored (-lh0-) file, then its bytes.
fn lha_file(name: &str, data: &[u8]) -> Vec<u8> {
    let mut h = Vec::new();
    h.extend_from_slice(b"-lh0-");
    h.extend_from_slice(&(data.len() as u32).to_le_bytes());
    h.extend_from_slice(&(data.len() as u32).to_le_bytes());
    let (time, date): (u16, u16) = ((19 << 11) | (20 << 5) | 15, ((2026 - 1980) << 9) | (12 << 5) | 13);
    h.extend_from_slice(&time.to_le_bytes());
    h.extend_from_slice(&date.to_le_bytes());
    h.push(0x20);
    h.push(0);
    h.push(name.len() as u8);
    h.extend_from_slice(name.as_bytes());
    h.extend_from_slice(&crc16(data).to_le_bytes());
    let sum = h.iter().fold(0u8, |a, b| a.wrapping_add(*b));
    let mut out = vec![h.len() as u8, sum];
    out.extend_from_slice(&h);
    out.extend_from_slice(data);
    out
}

/// CRC-16 (IBM, reflected), as LHA uses.
fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in data {
        crc ^= u16::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xa001
            } else {
                crc >> 1
            };
        }
    }
    crc
}

#[test]
fn lha_files() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = lha_file("readme.txt", &[b'x'; 12]);
    bytes.extend(lha_file("manual.txt", &[b'y'; 100]));
    bytes.push(0);
    let p = write(dir.path(), "old.lzh", &bytes);
    let l = list(&p, Kind::Lha).unwrap();
    assert_eq!(
        names(&l.entries),
        vec![
            ("readme.txt".to_string(), 12, false),
            ("manual.txt".into(), 100, false)
        ]
    );
    assert_eq!(l.entries[0].date, Some(1_797_189_630));
    assert!(l.problem.is_none(), "{l:?}");
}

/// A level-2 LHA header for a stored file in a folder, with the name and
/// folder in extended headers, as modern LHA tools write them.
fn lha2_file(dir: &[u8], name: &str, data: &[u8], unix: u32) -> Vec<u8> {
    let mut exts = Vec::new();
    for (kind, body) in [(1u8, name.as_bytes()), (2, dir)] {
        exts.push((kind, body.to_vec()));
    }
    let ext_bytes: usize = exts.iter().map(|(_, b)| 3 + b.len()).sum();
    let total = 26 + ext_bytes;
    let mut h = Vec::new();
    h.extend_from_slice(&(total as u16).to_le_bytes());
    h.extend_from_slice(b"-lh0-");
    h.extend_from_slice(&(data.len() as u32).to_le_bytes());
    h.extend_from_slice(&(data.len() as u32).to_le_bytes());
    h.extend_from_slice(&unix.to_le_bytes());
    h.push(0x20);
    h.push(2);
    h.extend_from_slice(&crc16(data).to_le_bytes());
    h.push(b'U');
    // Each extended header: [type][data][next size].
    let sizes: Vec<u16> = exts.iter().map(|(_, b)| (3 + b.len()) as u16).collect();
    h.extend_from_slice(&sizes[0].to_le_bytes());
    for (i, (kind, body)) in exts.iter().enumerate() {
        h.push(*kind);
        h.extend_from_slice(body);
        let next = sizes.get(i + 1).copied().unwrap_or(0);
        h.extend_from_slice(&next.to_le_bytes());
    }
    assert_eq!(h.len(), total);
    h.extend_from_slice(data);
    h
}

#[test]
fn lha_level_two_and_hostile_headers() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = lha2_file(b"docs\xff", "manual.txt", &[b'y'; 100], WHEN as u32);
    bytes.extend(lha_file("readme.txt", &[b'x'; 12]));
    bytes.push(0);
    let p = write(dir.path(), "new.lha", &bytes);
    let l = list(&p, Kind::Lha).unwrap();
    assert_eq!(
        names(&l.entries),
        vec![
            ("docs/manual.txt".to_string(), 100, false),
            ("readme.txt".into(), 12, false)
        ]
    );
    assert_eq!(l.entries[0].date, Some(WHEN as i64));

    // A header size too small to hold a header, and a level-2 total
    // smaller than its own fixed part: refused, not a crash.
    let mut tiny = lha_file("a", b"x");
    tiny[0] = 5;
    let p = write(dir.path(), "tiny.lzh", &tiny);
    assert!(list(&p, Kind::Lha).is_err());
    let mut short = lha2_file(b"d\xff", "a", b"x", 0);
    short[0] = 10;
    short[1] = 0;
    let p = write(dir.path(), "short.lzh", &short);
    assert!(list(&p, Kind::Lha).is_err());
}

/// A level-1 LHA header, as DOS LHA 2.x wrote them: the name in the base
/// header, then one extended header (a Unix time) whose size is counted
/// in the "packed" size.
fn lha1_file(name: &str, data: &[u8], unix: u32) -> Vec<u8> {
    let ext: Vec<u8> = [&[0x54u8][..], &unix.to_le_bytes(), &[0, 0]].concat();
    let mut h = Vec::new();
    h.extend_from_slice(b"-lh0-");
    h.extend_from_slice(&((data.len() + ext.len()) as u32).to_le_bytes());
    h.extend_from_slice(&(data.len() as u32).to_le_bytes());
    h.extend_from_slice(&[0, 0, 0x21, 0]); // a DOS date the Unix time overrides
    h.push(0x20);
    h.push(1);
    h.push(name.len() as u8);
    h.extend_from_slice(name.as_bytes());
    h.extend_from_slice(&crc16(data).to_le_bytes());
    h.push(b'M');
    h.extend_from_slice(&(ext.len() as u16).to_le_bytes());
    let sum = h.iter().fold(0u8, |a, b| a.wrapping_add(*b));
    let mut out = vec![h.len() as u8, sum];
    out.extend_from_slice(&h);
    out.extend_from_slice(&ext);
    out.extend_from_slice(data);
    out
}

#[test]
fn lha_level_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = lha1_file("GAME.EXE", &[b'z'; 40], WHEN as u32);
    bytes.extend(lha1_file("README.DOC", &[b'r'; 7], WHEN as u32 + 60));
    bytes.push(0);
    let p = write(dir.path(), "game.lzh", &bytes);
    let l = list(&p, Kind::Lha).unwrap();
    assert_eq!(
        names(&l.entries),
        vec![
            ("GAME.EXE".to_string(), 40, false),
            ("README.DOC".into(), 7, false)
        ]
    );
    assert_eq!(l.entries[1].date, Some(WHEN as i64 + 60));
    assert!(l.problem.is_none(), "{l:?}");
}
