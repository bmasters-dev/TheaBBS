//! Mail attachments (`e2e.md` §4 step 4, M5 step 5.7): each file is sealed
//! with age to a key made for it alone. The key travels inside the sealed
//! letter; the board stores and sends only the sealed file, so it can
//! neither read it nor tell what it is.

use crate::{E2eError, Result};
use age::secrecy::ExposeSecret;
use std::io::{Read, Write};
use std::path::Path;
use zeroize::Zeroizing;

/// A file sealed for sending.
#[derive(Debug)]
pub struct Sealed {
    /// The key that opens it (an age hybrid secret key).
    pub key: Zeroizing<String>,
    /// The file's size before sealing.
    pub size: u64,
    /// The sealed file's size and BLAKE3.
    pub sealed_size: u64,
    pub hash: [u8; 32],
}

fn file_error(path: &Path, e: impl std::fmt::Display) -> E2eError {
    E2eError::File(format!("{}: {e}", path.display()))
}

/// Writes `to` a sealed copy of `from` under a new key.
pub fn seal_file(from: &Path, to: &Path) -> Result<Sealed> {
    let key = age::pq::Identity::generate();
    let recipient = key.to_public();
    let mut input = std::fs::File::open(from).map_err(|e| file_error(from, e))?;
    let output = std::fs::File::create(to).map_err(|e| file_error(to, e))?;
    let counting = Counting {
        inner: output,
        hasher: blake3::Hasher::new(),
        written: 0,
    };
    let encryptor = age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))
        .map_err(|e| E2eError::Encrypt(e.to_string()))?;
    let mut sealing = encryptor.wrap_output(counting).map_err(|e| file_error(to, e))?;
    let size = std::io::copy(&mut input, &mut sealing).map_err(|e| file_error(from, e))?;
    let counting = sealing.finish().map_err(|e| file_error(to, e))?;
    counting.inner.sync_all().map_err(|e| file_error(to, e))?;
    Ok(Sealed {
        key: Zeroizing::new(key.to_string().expose_secret().to_string()),
        size,
        sealed_size: counting.written,
        hash: *counting.hasher.finalize().as_bytes(),
    })
}

/// Opens the sealed file `from` with `key` into `to`; returns its size.
/// A wrong key or a damaged file leaves no `to` behind.
pub fn open_file(from: &Path, to: &Path, key: &str) -> Result<u64> {
    let identity: age::pq::Identity = key.parse().map_err(|_| E2eError::Damaged)?;
    let input = std::fs::File::open(from).map_err(|e| file_error(from, e))?;
    let decryptor =
        age::Decryptor::new_buffered(std::io::BufReader::new(input)).map_err(|_| E2eError::Damaged)?;
    let mut reader = decryptor
        .decrypt(std::iter::once(&identity as &dyn age::Identity))
        .map_err(|_| E2eError::NotForYou)?;
    let mut output = std::fs::File::create(to).map_err(|e| file_error(to, e))?;
    let copied = copy_checked(&mut reader, &mut output);
    match copied {
        Ok(n) => {
            output.sync_all().map_err(|e| file_error(to, e))?;
            Ok(n)
        }
        Err(e) => {
            drop(output);
            let _ = std::fs::remove_file(to);
            Err(e)
        }
    }
}

/// Copies, telling a damaged sealed file (age reports it as an I/O error
/// while reading) from a failure to write.
fn copy_checked(reader: &mut impl Read, out: &mut impl Write) -> Result<u64> {
    let mut buf = vec![0u8; 64 * 1024];
    let mut n = 0u64;
    loop {
        let got = reader.read(&mut buf).map_err(|_| E2eError::Damaged)?;
        if got == 0 {
            return Ok(n);
        }
        out.write_all(&buf[..got])
            .map_err(|e| E2eError::File(e.to_string()))?;
        n += got as u64;
    }
}

/// A writer that hashes and counts what goes through it.
struct Counting<W: Write> {
    inner: W,
    hasher: blake3::Hasher,
    written: u64,
}

impl<W: Write> Write for Counting<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn files_seal_with_their_own_keys_and_open_only_with_them() {
        let d = tempfile::tempdir().unwrap();
        let plain = d.path().join("notes.txt");
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&plain, &data).unwrap();
        let (a, b) = (d.path().join("a.age"), d.path().join("b.age"));
        let sa = seal_file(&plain, &a).unwrap();
        let sb = seal_file(&plain, &b).unwrap();
        // Same file, different keys, different sealed bytes.
        assert_ne!(*sa.key, *sb.key);
        assert_ne!(sa.hash, sb.hash);
        let sealed = std::fs::read(&a).unwrap();
        assert_eq!(sa.size, data.len() as u64);
        assert_eq!(sa.sealed_size, sealed.len() as u64);
        assert_eq!(sa.hash, *blake3::hash(&sealed).as_bytes());
        assert!(
            !sealed.windows(16).any(|w| w == &data[1000..1016]),
            "no plain bytes"
        );

        let out = d.path().join("out.txt");
        assert_eq!(open_file(&a, &out, &sa.key).unwrap(), data.len() as u64);
        assert_eq!(std::fs::read(&out).unwrap(), data);
        // The other key does not open it, and leaves nothing behind.
        std::fs::remove_file(&out).unwrap();
        assert!(open_file(&a, &out, &sb.key).is_err());
        assert!(!out.exists());
        // Damage is caught, and leaves nothing behind.
        let mut bad = sealed.clone();
        let mid = bad.len() / 2;
        bad[mid] ^= 1;
        std::fs::write(&a, bad).unwrap();
        assert!(matches!(open_file(&a, &out, &sa.key), Err(E2eError::Damaged)));
        assert!(!out.exists());
        assert!(open_file(&a, &out, "not a key").is_err());
    }
}
