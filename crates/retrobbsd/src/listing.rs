//! What an archive holds (plan-m5.md 5.5, Q5): names, sizes and dates for
//! `.zip`, `.tar`, `.tar.gz`, `.tar.xz`, `.tar.zst`, `.7z` and `.lha`/`.lzh`.
//! Nothing is unpacked to disk.
//!
//! Archives come from callers, so every reader is held in: at most
//! [`MAX_LISTING`] entries, a time limit, and limits on memory. Zip is
//! read here from its own index (the central directory), which needs no
//! unpacking at all and never holds more entries than it lists. Tar has
//! no index, so a compressed one is unpacked as a stream, up to
//! [`TAR_BYTES`], and only its headers are looked at.

use retrobbs_proto::files::{ListEntry, Listing, MAX_LISTING};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::{Duration, Instant, UNIX_EPOCH};

/// How long one listing may take.
const TIME: Duration = Duration::from_secs(20);
/// The most of a tar's bytes read through, after unpacking.
const TAR_BYTES: u64 = 4 << 30;
/// Memory a 7z header or an xz dictionary may take, in KiB.
const MEMORY_KIB: u32 = 64 * 1024;
/// The longest name kept, in characters.
const NAME_CHARS: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Zip,
    Tar,
    TarGz,
    TarXz,
    TarZst,
    SevenZ,
    Lha,
}

/// What kind of archive a file is, from its name.
pub fn kind(name: &str) -> Option<Kind> {
    let n = name.to_ascii_lowercase();
    let ends = |s: &[&str]| s.iter().any(|e| n.ends_with(e));
    Some(if ends(&[".zip"]) {
        Kind::Zip
    } else if ends(&[".tar"]) {
        Kind::Tar
    } else if ends(&[".tar.gz", ".tgz"]) {
        Kind::TarGz
    } else if ends(&[".tar.xz", ".txz"]) {
        Kind::TarXz
    } else if ends(&[".tar.zst", ".tzst"]) {
        Kind::TarZst
    } else if ends(&[".7z"]) {
        Kind::SevenZ
    } else if ends(&[".lha", ".lzh"]) {
        Kind::Lha
    } else {
        return None;
    })
}

/// Lists an archive. Blocking: run it on a blocking thread. A list that
/// stops early says why in `problem`; one that cannot start at all is an
/// error.
pub fn list(path: &Path, kind: Kind) -> Result<Listing, String> {
    let deadline = Instant::now() + TIME;
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    match kind {
        Kind::Zip => zip(&mut file),
        Kind::Tar => tar(BufReader::new(file), deadline),
        Kind::TarGz => tar(flate2::read::MultiGzDecoder::new(BufReader::new(file)), deadline),
        Kind::TarXz => tar(
            lzma_rust2::XzReader::new_mem_limit(BufReader::new(file), true, MEMORY_KIB),
            deadline,
        ),
        Kind::TarZst => {
            let r =
                ruzstd::decoding::StreamingDecoder::new(BufReader::new(file)).map_err(|e| e.to_string())?;
            tar(r, deadline)
        }
        Kind::SevenZ => seven_z(BufReader::new(file)),
        Kind::Lha => lha(BufReader::new(file), deadline),
    }
}

/// A name fit to show: control characters become `?`, characters that
/// turn text direction around go (they can make `exe.txt` read as
/// `txt.exe`), `\` becomes `/`, and long names are cut.
pub fn clean(raw: &str) -> String {
    let mut out = String::new();
    for (n, c) in raw
        .chars()
        .filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .enumerate()
    {
        if n == NAME_CHARS {
            out.push('\u{2026}');
            break;
        }
        out.push(match c {
            '\\' => '/',
            c if c.is_control() => '?',
            c => c,
        });
    }
    out
}

fn entry(name: &str, size: u64, date: Option<i64>, folder: bool) -> ListEntry {
    let name = clean(name);
    let folder = folder || name.ends_with('/');
    ListEntry {
        name,
        size,
        date,
        folder,
    }
}

// ----- zip ------------------------------------------------------------------

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(a)
}

const NOT_ZIP: &str = "not a zip file this board can read";

fn zip(f: &mut File) -> Result<Listing, String> {
    let len = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    // The end record is in the last 22 bytes, plus a comment of up to 64 KiB.
    let tail_len = len.min(22 + 65_535);
    f.seek(SeekFrom::Start(len - tail_len))
        .map_err(|e| e.to_string())?;
    let mut tail = vec![0u8; usize::try_from(tail_len).map_err(|e| e.to_string())?];
    f.read_exact(&mut tail).map_err(|e| e.to_string())?;
    let end = (0..tail.len().saturating_sub(21))
        .rev()
        .find(|&p| tail[p..p + 4] == [0x50, 0x4b, 0x05, 0x06])
        .ok_or(NOT_ZIP)?;
    let mut total = u64::from(u16_at(&tail, end + 10));
    let mut cd_size = u64::from(u32_at(&tail, end + 12));
    let mut cd_at = u64::from(u32_at(&tail, end + 16));
    // Zip64: a locator just before the end record points at a bigger one.
    if end >= 20 && tail[end - 20..end - 16] == [0x50, 0x4b, 0x06, 0x07] {
        let at = u64_at(&tail, end - 20 + 8);
        let mut z = [0u8; 56];
        f.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
        f.read_exact(&mut z).map_err(|_| NOT_ZIP)?;
        if z[..4] != [0x50, 0x4b, 0x06, 0x06] {
            return Err(NOT_ZIP.into());
        }
        total = u64_at(&z, 32);
        cd_size = u64_at(&z, 40);
        cd_at = u64_at(&z, 48);
    }
    if cd_at.checked_add(cd_size).is_none_or(|e| e > len) {
        return Err(NOT_ZIP.into());
    }
    f.seek(SeekFrom::Start(cd_at)).map_err(|e| e.to_string())?;
    let mut r = BufReader::new(f.take(cd_size));
    let mut out = Listing {
        total: Some(total),
        ..Listing::default()
    };
    let mut head = [0u8; 46];
    loop {
        if r.read_exact(&mut head).is_err() || head[..4] != [0x50, 0x4b, 0x01, 0x02] {
            break;
        }
        if out.entries.len() == MAX_LISTING {
            out.more = true;
            break;
        }
        let flags = u16_at(&head, 8);
        let (time, date) = (u16_at(&head, 12), u16_at(&head, 14));
        let mut size = u64::from(u32_at(&head, 24));
        let name_len = usize::from(u16_at(&head, 28));
        let extra_len = usize::from(u16_at(&head, 30));
        let comment_len = usize::from(u16_at(&head, 32));
        let mut name = vec![0u8; name_len];
        let mut extra = vec![0u8; extra_len];
        let mut comment = vec![0u8; comment_len];
        if r.read_exact(&mut name).is_err()
            || r.read_exact(&mut extra).is_err()
            || r.read_exact(&mut comment).is_err()
        {
            out.problem = Some("the archive's index is cut short".into());
            break;
        }
        if size == u64::from(u32::MAX) {
            size = zip64_size(&extra).unwrap_or(size);
        }
        let name = if flags & 0x800 != 0 {
            String::from_utf8_lossy(&name).into_owned()
        } else {
            String::from_utf8(name).unwrap_or_else(|e| cp437(e.as_bytes()))
        };
        out.entries.push(entry(&name, size, dos_time(date, time), false));
    }
    if !out.more && (out.entries.len() as u64) < total && out.problem.is_none() {
        out.problem = Some("the archive's index ends early".into());
    }
    Ok(out)
}

/// The uncompressed size from a zip64 extra field (it comes first).
fn zip64_size(extra: &[u8]) -> Option<u64> {
    let mut at = 0;
    while at + 4 <= extra.len() {
        let id = u16_at(extra, at);
        let len = usize::from(u16_at(extra, at + 2));
        if id == 1 && len >= 8 && at + 12 <= extra.len() {
            return Some(u64_at(extra, at + 4));
        }
        at += 4 + len;
    }
    None
}

/// An MS-DOS date and time (as zip keeps them, in no time zone) as
/// seconds since 1970, read as UTC.
fn dos_time(date: u16, time: u16) -> Option<i64> {
    let year = 1980 + i16::try_from(date >> 9).ok()?;
    let month = i8::try_from((date >> 5) & 15).ok()?;
    let day = i8::try_from(date & 31).ok()?;
    let hour = i8::try_from(time >> 11).ok()?;
    let minute = i8::try_from((time >> 5) & 63).ok()?;
    let second = i8::try_from((time & 31) * 2).ok()?;
    let dt = jiff::civil::DateTime::new(year, month, day, hour, minute, second.min(59), 0).ok()?;
    Some(
        dt.to_zoned_datetime(jiff::tz::TimeZone::UTC)
            .ok()?
            .timestamp()
            .as_second(),
    )
}

/// Old zip names are in the IBM PC character set.
fn cp437(bytes: &[u8]) -> String {
    const HIGH: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";
    bytes
        .iter()
        .map(|&b| {
            if b < 0x80 {
                char::from(b)
            } else {
                HIGH.chars().nth(usize::from(b - 0x80)).unwrap_or('?')
            }
        })
        .collect()
}

// ----- tar ------------------------------------------------------------------

fn tar<R: Read>(r: R, deadline: Instant) -> Result<Listing, String> {
    let mut archive = ::tar::Archive::new(r.take(TAR_BYTES));
    let mut out = Listing::default();
    let entries = archive.entries().map_err(|e| e.to_string())?;
    for e in entries {
        if out.entries.len() == MAX_LISTING {
            out.more = true;
            break;
        }
        if Instant::now() > deadline {
            out.more = true;
            out.problem = Some("listing it took too long".into());
            break;
        }
        let e = match e {
            Ok(e) => e,
            Err(err) if out.entries.is_empty() => return Err(err.to_string()),
            Err(_) => {
                out.more = true;
                out.problem = Some("the rest of the archive could not be read".into());
                break;
            }
        };
        let h = e.header();
        let folder = h.entry_type().is_dir();
        let size = h.size().unwrap_or(0);
        let date = h.mtime().ok().and_then(|t| i64::try_from(t).ok());
        let name = String::from_utf8_lossy(&e.path_bytes()).into_owned();
        out.entries.push(entry(&name, size, date, folder));
    }
    if out.entries.is_empty() && out.problem.is_none() {
        // An empty tar and a file that is not one look alike to the reader.
        out.problem = Some("no files in it".into());
    }
    Ok(out)
}

// ----- 7z -------------------------------------------------------------------

fn seven_z<R: Read + Seek>(mut r: R) -> Result<Listing, String> {
    let a = sevenz_rust2::Archive::read_with_memory_limit(
        &mut r,
        &sevenz_rust2::Password::empty(),
        MEMORY_KIB as usize,
    )
    .map_err(|e| e.to_string())?;
    let mut out = Listing {
        total: Some(a.files.len() as u64),
        more: a.files.len() > MAX_LISTING,
        ..Listing::default()
    };
    for f in a.files.iter().take(MAX_LISTING) {
        let date = f.has_last_modified_date.then(|| {
            std::time::SystemTime::from(f.last_modified_date)
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
        });
        out.entries.push(entry(&f.name, f.size, date, f.is_directory));
    }
    Ok(out)
}

// ----- lha ------------------------------------------------------------------

const NOT_LHA: &str = "not an LHA archive this board can read";

/// LHA has no index: a header before each file. Levels 0, 1 and 2 are
/// read (3 is all but unused); file data is skipped, never unpacked.
fn lha<R: Read + Seek>(mut r: R, deadline: Instant) -> Result<Listing, String> {
    let mut out = Listing::default();
    loop {
        if out.entries.len() == MAX_LISTING {
            out.more = true;
            break;
        }
        if Instant::now() > deadline {
            out.more = true;
            out.problem = Some("listing it took too long".into());
            break;
        }
        match lha_header(&mut r) {
            Ok(Some((e, skip))) => {
                out.entries.push(e);
                if r.seek(SeekFrom::Current(skip)).is_err() {
                    break;
                }
            }
            Ok(None) => break,
            Err(e) if out.entries.is_empty() => return Err(e),
            Err(_) => {
                out.more = true;
                out.problem = Some("the rest of the archive could not be read".into());
                break;
            }
        }
    }
    Ok(out)
}

/// One header: the entry and how many bytes of data follow it. `None` at
/// the end mark (a 0 where a header would start) or the end of the file.
fn lha_header<R: Read + Seek>(r: &mut R) -> Result<Option<(ListEntry, i64)>, String> {
    let mut first = [0u8; 21];
    match r.read(&mut first[..1]) {
        Ok(0) => return Ok(None),
        Ok(_) => {}
        Err(e) => return Err(e.to_string()),
    }
    if first[0] == 0 {
        return Ok(None);
    }
    r.read_exact(&mut first[1..]).map_err(|_| NOT_LHA)?;
    let method = &first[2..7];
    if method[0] != b'-' || method[4] != b'-' || &method[1..3] != b"lh" && &method[1..3] != b"lz" {
        return Err(NOT_LHA.into());
    }
    let folder = method == b"-lhd-";
    let packed = u64::from(u32_at(&first, 7));
    let size = u64::from(u32_at(&first, 11));
    let stamp = u32_at(&first, 15);
    let level = first[20];
    let mut name = String::new();
    let mut dir = String::new();
    let mut unix_time = None;
    let data = match level {
        0 | 1 => {
            // The size byte counts from the third byte to the header's end.
            let rest = (usize::from(first[0]) + 2).checked_sub(21).ok_or(NOT_LHA)?;
            let mut h = vec![0u8; rest];
            r.read_exact(&mut h).map_err(|_| NOT_LHA)?;
            let name_len = usize::from(*h.first().ok_or(NOT_LHA)?);
            let raw = h.get(1..1 + name_len).ok_or(NOT_LHA)?;
            name = lha_name(raw);
            if level == 0 {
                packed
            } else {
                // Extended headers follow, counted in the "packed" size.
                let mut next = h
                    .len()
                    .checked_sub(2)
                    .map(|at| u16::from_le_bytes([h[at], h[at + 1]]))
                    .ok_or(NOT_LHA)?;
                let mut ext_total = 0u64;
                while next != 0 {
                    ext_total += u64::from(next);
                    let (n, t, d) = lha_ext(r, next)?;
                    apply_ext(t, &d, &mut name, &mut dir, &mut unix_time);
                    next = n;
                }
                packed.checked_sub(ext_total).ok_or(NOT_LHA)?
            }
        }
        2 => {
            let total = usize::from(u16::from_le_bytes([first[0], first[1]]));
            // Past the first 21: crc (2), os (1), first extended size (2).
            let mut h = [0u8; 5];
            r.read_exact(&mut h).map_err(|_| NOT_LHA)?;
            let mut read = 26usize;
            let mut next = u16::from_le_bytes([h[3], h[4]]);
            while next != 0 {
                read += usize::from(next);
                if read > total {
                    return Err(NOT_LHA.into());
                }
                let (n, t, d) = lha_ext(r, next)?;
                apply_ext(t, &d, &mut name, &mut dir, &mut unix_time);
                next = n;
            }
            // Padding up to the stated size.
            let padding = total.checked_sub(read).ok_or(NOT_LHA)?;
            r.seek(SeekFrom::Current(i64::try_from(padding).map_err(|_| NOT_LHA)?))
                .map_err(|e| e.to_string())?;
            unix_time = unix_time.or(Some(i64::from(stamp)));
            packed
        }
        _ => return Err("an LHA level this board does not read".into()),
    };
    let date = unix_time.or_else(|| {
        let (time, date) = ((stamp & 0xffff) as u16, (stamp >> 16) as u16);
        dos_time(date, time)
    });
    let full = if dir.is_empty() {
        name
    } else if name.is_empty() {
        dir
    } else {
        format!("{dir}{name}")
    };
    let skip = i64::try_from(data).map_err(|_| NOT_LHA)?;
    Ok(Some((entry(&full, size, date, folder), skip)))
}

/// One extended header of `size` bytes (its own two-byte size field
/// last): the next one's size, its type and its data.
fn lha_ext<R: Read>(r: &mut R, size: u16) -> Result<(u16, u8, Vec<u8>), String> {
    let size = usize::from(size);
    if size < 3 {
        return Err(NOT_LHA.into());
    }
    let mut h = vec![0u8; size];
    r.read_exact(&mut h).map_err(|_| NOT_LHA)?;
    let next = u16::from_le_bytes([h[size - 2], h[size - 1]]);
    Ok((next, h[0], h[1..size - 2].to_vec()))
}

fn apply_ext(kind: u8, data: &[u8], name: &mut String, dir: &mut String, time: &mut Option<i64>) {
    match kind {
        1 => *name = lha_name(data),
        2 => {
            let mut d = lha_name(data);
            if !d.is_empty() && !d.ends_with('/') {
                d.push('/');
            }
            *dir = d;
        }
        0x54 if data.len() >= 4 => *time = Some(i64::from(u32_at(data, 0))),
        _ => {}
    }
}

/// LHA names: 0xFF (and `\`) separate folders; old ones are in the IBM
/// PC character set.
fn lha_name(raw: &[u8]) -> String {
    let raw: Vec<u8> = raw.iter().map(|&b| if b == 0xff { b'/' } else { b }).collect();
    String::from_utf8(raw).unwrap_or_else(|e| cp437(e.as_bytes()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn kinds_come_from_the_name() {
        assert_eq!(kind("Game.ZIP"), Some(Kind::Zip));
        assert_eq!(kind("src.tar.gz"), Some(Kind::TarGz));
        assert_eq!(kind("src.tgz"), Some(Kind::TarGz));
        assert_eq!(kind("src.tar.zst"), Some(Kind::TarZst));
        assert_eq!(kind("old.LZH"), Some(Kind::Lha));
        assert_eq!(kind("notes.txt"), None);
        assert_eq!(kind("photo.gz"), None, "a lone gzip is not an archive");
    }

    #[test]
    fn names_are_cleaned_for_showing() {
        assert_eq!(clean("dir\\file.txt"), "dir/file.txt");
        assert_eq!(clean("bell\u{7}.txt"), "bell?.txt");
        assert_eq!(clean("photo\u{202e}gpj.exe"), "photogpj.exe");
        assert_eq!(clean(&"x".repeat(400)).chars().count(), NAME_CHARS + 1);
    }

    #[test]
    fn old_names_and_dates_read_right() {
        assert_eq!(cp437(&[0x80, b'a', 0xe1, 0xff]), "Ça\u{df}\u{a0}");
        assert_eq!("ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}".chars().count(), 128);
        // 2026-12-13 19:20:30
        let date = ((2026 - 1980) << 9) | (12 << 5) | 13;
        let time = (19 << 11) | (20 << 5) | 15;
        assert_eq!(dos_time(date, time), Some(1_797_189_630));
        assert_eq!(dos_time(0, 0), None, "month 0 is no date");
    }
}
