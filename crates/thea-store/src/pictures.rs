//! Profile pictures (accounts.md §2). Whatever a member sends is decoded
//! under strict limits and drawn again: a square JPEG of [`SIZE`] pixels
//! and a small one of [`SMALL`], so nothing of the original file (its
//! format's surprises, its camera data, its GPS position) is kept.

use crate::{Store, StoreError, now};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, Rgb, RgbImage, imageops::FilterType};
use sqlx::Row;
use std::io::Cursor;

/// The picture's side, in pixels.
pub const SIZE: u32 = 256;
/// The small picture's side, for lists such as Search.
pub const SMALL: u32 = 96;
/// The most bytes a member may send; the terminal makes its pick smaller.
pub const MAX_SENT: usize = 900 * 1024;
/// The widest and tallest picture decoded.
pub const MAX_SIDE: u32 = 8000;
const QUALITY: u8 = 85;

/// Makes the two pictures from what was sent, or says in plain words why
/// it cannot.
pub fn prepare(sent: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
    if sent.len() > MAX_SENT {
        return Err(format!(
            "That picture is too big to send: at most {} KB.",
            MAX_SENT / 1024
        ));
    }
    let unreadable = || "That is not a picture the board can read (PNG, JPEG, GIF, WebP or BMP).".to_string();
    let mut reader = ImageReader::new(Cursor::new(sent))
        .with_guessed_format()
        .map_err(|_| unreadable())?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| unreadable())?;
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).map_err(|_| unreadable())?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    if img.width() == 0 || img.height() == 0 {
        return Err(unreadable());
    }
    let square = img.resize_to_fill(SIZE, SIZE, FilterType::Lanczos3);
    let big = flatten(&square);
    let small = image::imageops::resize(&big, SMALL, SMALL, FilterType::Lanczos3);
    Ok((jpeg(&big)?, jpeg(&small)?))
}

/// Transparent parts on white, as JPEG has no transparency.
fn flatten(img: &DynamicImage) -> RgbImage {
    let rgba = img.to_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y).0;
        let a = u16::from(p[3]);
        let mix = |c: u8| ((u16::from(c) * a + 255 * (255 - a)) / 255) as u8;
        Rgb([mix(p[0]), mix(p[1]), mix(p[2])])
    })
}

fn jpeg(img: &RgbImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, QUALITY)
        .encode_image(img)
        .map_err(|e| format!("The board could not make the picture: {e}"))?;
    Ok(out)
}

impl Store {
    /// The member's picture, if they have one.
    pub async fn picture(&self, user: i64) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT picture FROM user_pictures WHERE user_id = ?")
                .bind(user)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    /// The small pictures of these members, (user id, JPEG).
    pub async fn small_pictures(&self, users: &[i64]) -> Result<Vec<(i64, Vec<u8>)>, StoreError> {
        let list: Vec<String> = users.iter().map(i64::to_string).collect();
        let rows = sqlx::query(
            "SELECT user_id, small FROM user_pictures
             WHERE user_id IN (SELECT value FROM json_each(?))",
        )
        .bind(format!("[{}]", list.join(",")))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(|r| (r.get("user_id"), r.get("small"))).collect())
    }

    /// Keeps a picture made by [`prepare`].
    pub async fn set_picture(&self, user: i64, picture: &[u8], small: &[u8]) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO user_pictures (user_id, picture, small, changed_at) VALUES (?, ?, ?, ?)
             ON CONFLICT (user_id) DO UPDATE SET picture = excluded.picture,
                 small = excluded.small, changed_at = excluded.changed_at",
        )
        .bind(user)
        .bind(picture)
        .bind(small)
        .bind(now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Says whether there was one. Announced like an account change, so
    /// screens showing it are drawn again.
    pub async fn remove_picture(&self, user: i64) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let gone = sqlx::query("DELETE FROM user_pictures WHERE user_id = ?")
            .bind(user)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            > 0;
        crate::templates::bump(&mut tx).await?;
        tx.commit().await?;
        Ok(gone)
    }

    /// Clears what a member wrote about themselves: where they are, their
    /// line and every profile field. Announced like an account change, so
    /// a Settings screen still showing the old words is drawn again and
    /// can't save them back (the guide test's A12).
    pub async fn clear_profile(&self, user: i64) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        for sql in [
            // Only the profile's fields: screens keep fields of their own
            // in the same table.
            "DELETE FROM user_fields WHERE user_id = ? AND key IN (SELECT key FROM profile_fields)",
            "UPDATE users SET location = NULL, about = NULL WHERE id = ?",
        ] {
            sqlx::query(sql).bind(user).execute(&mut *tx).await?;
        }
        crate::templates::bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = RgbaImage::from_fn(w, h, |x, _| {
            if x < w / 2 {
                Rgba([255, 0, 0, 255])
            } else {
                Rgba([0, 0, 255, 0])
            }
        });
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png).expect("png");
        out.into_inner()
    }

    #[test]
    fn any_picture_becomes_two_square_jpegs() {
        let (big, small) = prepare(&png(600, 300)).expect("made");
        for (bytes, side) in [(&big, SIZE), (&small, SMALL)] {
            let img = image::load_from_memory_with_format(bytes, ImageFormat::Jpeg).expect("jpeg");
            assert_eq!((img.width(), img.height()), (side, side));
        }
        // The middle of a wide picture is kept; transparent is white.
        let img = image::load_from_memory(&big).expect("jpeg").to_rgb8();
        assert!(img.get_pixel(10, 128).0[0] > 200 && img.get_pixel(10, 128).0[2] < 60);
        assert!(img.get_pixel(250, 128).0.iter().all(|c| *c > 200));
    }

    #[test]
    fn what_is_not_a_picture_or_too_big_is_refused() {
        assert!(prepare(b"hello, this is not a picture").is_err());
        assert!(prepare(&vec![0u8; MAX_SENT + 1]).is_err_and(|e| e.contains("too big")));
        // A header that claims a huge picture is not decoded.
        let huge = png(1, 1);
        let mut lying = huge.clone();
        // IHDR width and height are at bytes 16..24.
        lying[16..20].copy_from_slice(&100_000u32.to_be_bytes());
        lying[20..24].copy_from_slice(&100_000u32.to_be_bytes());
        assert!(prepare(&lying).is_err());
    }
}
