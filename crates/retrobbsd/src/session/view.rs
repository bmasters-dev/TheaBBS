//! The picture viewer's side on the board (D-55, D-57, plan-m5.md 5.5):
//! a picture's large copy, made once and kept, charged against the
//! viewing allowance once a call.

use super::Session;
use crate::files::{self, Who};
use retrobbs_proto::files::FileNews;
use retrobbs_proto::msg::ToTerminal;
use retrobbs_screen::AssetHash;
use retrobbs_store::files::{FileStatus, Media};
use tracing::warn;

impl Session {
    pub(super) async fn view_picture(&mut self, channel: u32, file: i64) {
        let news = match self.large_copy(file).await {
            Ok(picture) => FileNews::Viewing { file, picture },
            Err(why) => FileNews::ViewRefused {
                file,
                why: why.into(),
            },
        };
        self.out.push((channel, ToTerminal::Files(news)));
    }

    async fn large_copy(&mut self, file: i64) -> Result<AssetHash, &'static str> {
        const GONE: &str = "That file is not on this board, or not open to you.";
        if self.guest {
            return Err("Guests see the file lists only. Join the board to view pictures.");
        }
        let Some(user) = self.user().cloned() else {
            return Err(GONE);
        };
        let store = self.board.store.clone();
        let f = store.file(file).await.ok().flatten().ok_or(GONE)?;
        let library = store.library(f.library_id).await.ok().flatten().ok_or(GONE)?;
        let table = self.table().await;
        let who = Who {
            user: user.id,
            guest: false,
            table: &table,
        };
        let may = files::may(&store, &who, &library).await;
        let own = f.uploaded_by == Some(user.id);
        let shown = own
            || if f.status == FileStatus::Pending {
                may.view_new
            } else {
                may.view
            };
        if !shown {
            return Err(GONE);
        }
        if f.media != Some(Media::Picture) {
            return Err("Only pictures open in the viewer.");
        }
        if f.missing {
            return Err("The picture is missing from the board.");
        }
        // Checking a pending upload is free for its uploader and moderators (D-61).
        let free = f.status == FileStatus::Pending && (own || may.manage);
        let again = free || self.viewed.contains(&file);
        if !again
            && let Some(retrobbs_expr::Value::Int(left)) = table.values.get("user.left.view_files")
            && *left <= 0
        {
            return Err("You have viewed as many pictures as your allowance gives for now.");
        }
        let config = &self.board.config;
        let kept = f
            .preview
            .as_deref()
            .and_then(|h| <[u8; 32]>::try_from(h).ok())
            .filter(|h| crate::media::cached(config, h).is_file());
        let hash = match kept {
            Some(h) => h,
            None => {
                let path = files::folder(config, &library).join(&f.name);
                let h = crate::media::large_copy(config, &path).await.map_err(|e| {
                    warn!(file = %f.name, "large copy: {e}");
                    "The board cannot show that picture. Download it instead."
                })?;
                if let Err(e) = store.set_file_preview(f.id, &h).await {
                    warn!("keeping a large copy: {e}");
                }
                h
            }
        };
        if !again {
            if let Err(e) = store.charge_media(user.id, f.id, "view", 1).await {
                warn!("charging a view: {e}");
            }
            self.viewed.insert(file);
        }
        let hash = AssetHash(hash);
        self.media.insert(hash, crate::media::cached(config, &hash.0));
        Ok(hash)
    }
}
