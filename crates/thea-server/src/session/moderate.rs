//! Moderating uploads from the Files window (D-61, plan-m5.md 5.9):
//! approving (with a bonus) or turning down a pending upload, for members
//! holding `admin.files` on its library. The uploader hears by mail.

use super::Session;
use crate::activity::Kind;
use crate::files::{self, Who};
use thea_proto::files::{FileNews, MAX_BONUS_MIB, MAX_REASON};
use thea_proto::msg::ToTerminal;
use thea_store::files::FileStatus;
use tracing::info;

const GONE: &str = "That file is not on this board, or not open to you.";

/// What a moderator asked of one pending upload.
pub(super) enum Verdict {
    Approve { bonus_mib: u32 },
    Reject { reason: String },
}

impl Session {
    pub(super) async fn moderate(&mut self, channel: u32, file: i64, verdict: Verdict) {
        match &verdict {
            Verdict::Approve { bonus_mib } if *bonus_mib > MAX_BONUS_MIB => {
                return self.hostile("a bonus past the limit");
            }
            Verdict::Reject { reason } if reason.chars().count() > MAX_REASON => {
                return self.hostile("a reason past the limit");
            }
            _ => {}
        }
        let news = match self.judge(file, verdict).await {
            Ok(text) => FileNews::Moderated { file, text },
            Err(why) => FileNews::Refused(why),
        };
        self.out.push((channel, ToTerminal::Files(news)));
    }

    pub(super) async fn judge(&mut self, file: i64, verdict: Verdict) -> Result<String, String> {
        if self.guest {
            return Err(GONE.into());
        }
        let Some(user) = self.user().cloned() else {
            return Err(GONE.into());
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
        if !files::may(&store, &who, &library).await.manage {
            return Err(GONE.into());
        }
        if f.status != FileStatus::Pending {
            return Err(format!("{} is not waiting for approval.", f.name));
        }
        let config = &self.board.config;
        let kind = match verdict {
            Verdict::Approve { .. } => Kind::FileApproved,
            Verdict::Reject { .. } => Kind::FileRejected,
        };
        // The reason goes in the log too (the guide test's C6).
        let why = match &verdict {
            Verdict::Reject { reason } if !reason.trim().is_empty() => {
                format!(" The reason: {}", reason.trim())
            }
            _ => String::new(),
        };
        let bonus = match verdict {
            Verdict::Approve { bonus_mib } if bonus_mib > 0 => Some(bonus_mib),
            _ => None,
        };
        let said = match verdict {
            Verdict::Approve { bonus_mib } => files::approve(&store, config, &f, bonus_mib).await?,
            Verdict::Reject { reason } => files::reject(&store, config, &library, &f, &reason).await?,
        };
        info!(by = %user.username, file = %f.name, library = %library.name, "{said}");
        self.log(
            kind,
            format!("{} in {}: {said}{why}", f.name, library.name),
            Some(f.id),
        )
        .await;
        // Add-ons hear of an upload once members can see it.
        if kind == Kind::FileApproved
            && let Some(id) = f.uploaded_by
            && let Ok(Some(u)) = store.user(id).await
        {
            let m = thea_addon::Member {
                id: u.id,
                username: u.username,
                admin: u.admin,
            };
            self.happened(thea_addon::Event::Upload(
                m,
                library.title.clone(),
                f.name.clone(),
            ));
        }
        if let Some(mib) = bonus {
            let to = f.uploader.as_deref().unwrap_or("a closed account");
            self.log(
                Kind::Credit,
                format!("a bonus of {mib} MB to {to}, for {}", f.name),
                Some(f.id),
            )
            .await;
        }
        Ok(said)
    }
}
