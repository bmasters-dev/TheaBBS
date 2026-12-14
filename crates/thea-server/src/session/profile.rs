//! The About you window (accounts.md §2a): where the member is, a line
//! about them, and the profile fields the sysop defined.

use super::{PROFILE_ABOUT, PROFILE_LOCATION, Session};
use crate::facts;
use thea_proto::msg::{SlotKind, ToTerminal};
use thea_proto::profile::{FieldForm, FieldKind, ProfileAsk, ProfileNews};
use thea_store::profile::{Kind, MAX_FIELDS, ProfileField, ShownTo};
use tracing::warn;

/// Members holding this see and search the fields only the sysop sees.
pub(super) const SEES_ALL_FIELDS: &str = "user.may.admin.users";

fn kind(f: &ProfileField) -> FieldKind {
    match f.kind {
        Kind::Text => FieldKind::Text,
        Kind::Paragraph => FieldKind::Paragraph,
        Kind::Number => FieldKind::Number,
        Kind::Date => FieldKind::Date,
        Kind::YesNo => FieldKind::YesNo,
        Kind::Choice => FieldKind::Choice(f.choices.clone()),
    }
}

impl Session {
    pub(super) async fn open_profile(&mut self) {
        if self.member().is_none() {
            return self.message("Only members can write about themselves.");
        }
        if let Some(channel) = self.open_slot(SlotKind::Profile, "About you") {
            self.fill_profile(channel).await;
        }
    }

    pub(super) async fn fill_profile(&mut self, channel: u32) {
        let Some((id, _)) = self.member() else { return };
        let store = &self.board.store;
        let (location, about) = store.profile(id).await.unwrap_or_default();
        let values = store.user_fields(id).await.unwrap_or_default();
        let fields = store
            .profile_fields()
            .await
            .unwrap_or_default()
            .iter()
            .map(|f| FieldForm {
                key: f.key.clone(),
                label: f.label.clone(),
                kind: kind(f),
                help: f.help.clone(),
                sysop_only: f.shown_to == ShownTo::Sysop,
                value: values
                    .iter()
                    .find(|(k, _)| *k == f.key)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default(),
            })
            .collect();
        self.out.push((
            channel,
            ToTerminal::Profile(ProfileNews::Form {
                location,
                about,
                fields,
            }),
        ));
    }

    pub(super) async fn profile_ask(&mut self, channel: u32, ask: ProfileAsk) {
        let Some((id, _)) = self.member() else {
            return self.hostile("a profile from a guest");
        };
        let ProfileAsk::Save {
            location,
            about,
            values,
        } = ask;
        if values.len() > MAX_FIELDS
            || location.len() > 4 * PROFILE_LOCATION
            || about.len() > 4 * PROFILE_ABOUT
        {
            return self.hostile("a profile out of bounds");
        }
        let (location, about) = (location.trim(), about.trim());
        let refusal = if location.chars().count() > PROFILE_LOCATION {
            Some(format!("Where you are: at most {PROFILE_LOCATION} characters."))
        } else if about.chars().count() > PROFILE_ABOUT {
            Some(format!("About you: at most {PROFILE_ABOUT} characters."))
        } else if [location, about].iter().any(|s| s.chars().any(char::is_control)) {
            Some("Where you are and About you: one line each, please.".to_string())
        } else {
            None
        };
        let store = self.board.store.clone();
        let saved = match refusal {
            Some(r) => Err(r),
            // The fields are checked before anything is written.
            None => match store.set_profile_values(id, &values).await {
                Ok(()) => store.set_profile(id, location, about).await.map_err(|e| {
                    warn!("saving a profile: {e}");
                    "The board could not do that just now. Please try again.".to_string()
                }),
                Err(thea_store::StoreError::Refused(why)) => Err(why),
                Err(e) => {
                    warn!("saving profile fields: {e}");
                    Err("The board could not do that just now. Please try again.".to_string())
                }
            },
        };
        let news = match saved {
            Ok(()) => ProfileNews::Saved("Saved.".into()),
            Err(why) => ProfileNews::Refused(why),
        };
        let ok = matches!(news, ProfileNews::Saved(_));
        self.out.push((channel, ToTerminal::Profile(news)));
        if ok {
            self.fill_profile(channel).await;
            // The Settings screen shows where they are too.
            self.reshow().await;
        }
    }

    /// The fields this caller may see of other members, (key, label):
    /// the members' ones, and for a sysop the sysop's ones too, marked.
    pub(super) async fn visible_fields(&self) -> Vec<(String, String)> {
        let all = self.table().await;
        let sysop = facts::condition(&all, SEES_ALL_FIELDS);
        self.board
            .store
            .profile_fields()
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|f| sysop || f.shown_to == ShownTo::Members)
            .map(|f| {
                let label = if f.shown_to == ShownTo::Sysop {
                    format!("{} (sysop only)", f.label)
                } else {
                    f.label
                };
                (f.key, label)
            })
            .collect()
    }
}
