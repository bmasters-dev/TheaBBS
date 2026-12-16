//! The About you window (accounts.md §2a): where the member is, a line
//! about them, and the profile fields the admin defined.

use super::{PROFILE_ABOUT, PROFILE_LOCATION, Session};
use crate::{activity, facts};
use std::time::{Duration, Instant};
use thea_proto::moderation::{MAX_REASON, Reportable};
use thea_proto::msg::{SlotKind, ToTerminal};
use thea_proto::profile::{FieldForm, FieldKind, MAX_PICTURE, ProfileAsk, ProfileNews};
use thea_store::activity::Kind as LogKind;
use thea_store::moderation::{Filed, What};
use thea_store::pictures;
use thea_store::profile::{Kind, MAX_FIELDS, ProfileField, ShownTo};
use tracing::warn;

/// How soon after a new picture a member may send another.
const PICTURE_GAP: Duration = Duration::from_secs(5);
const TRY_AGAIN: &str = "The board could not do that just now. Please try again.";

/// Members holding this see and search the fields only the admin sees.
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
        let picture = store.picture(id).await.unwrap_or_default();
        let hidden = store.is_hidden(What::Profile, id).await.unwrap_or_default();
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
                admin_only: f.shown_to == ShownTo::Admins,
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
                picture,
                hidden,
            }),
        ));
    }

    pub(super) async fn profile_ask(&mut self, channel: u32, ask: ProfileAsk) {
        let Some((id, _)) = self.member() else {
            return self.hostile("a profile from a guest");
        };
        let (location, about, values) = match ask {
            ProfileAsk::Save {
                location,
                about,
                values,
            } => (location, about, values),
            ProfileAsk::Picture(bytes) => return self.new_picture(channel, id, bytes).await,
            ProfileAsk::RemovePicture => {
                let news = match self.board.store.remove_picture(id).await {
                    Ok(true) => {
                        self.log(LogKind::Picture, "removed their picture", None).await;
                        ProfileNews::Saved("Your picture is gone.".into())
                    }
                    Ok(false) => ProfileNews::Refused("You have no picture.".into()),
                    Err(e) => {
                        warn!("removing a picture: {e}");
                        ProfileNews::Refused(TRY_AGAIN.into())
                    }
                };
                self.out.push((channel, ToTerminal::Profile(news)));
                return self.fill_profile(channel).await;
            }
        };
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
                    TRY_AGAIN.to_string()
                }),
                Err(thea_store::StoreError::Refused(why)) => Err(why),
                Err(e) => {
                    warn!("saving profile fields: {e}");
                    Err(TRY_AGAIN.to_string())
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

    /// A picture sent from the About you window, made square and small.
    async fn new_picture(&mut self, channel: u32, id: i64, bytes: Vec<u8>) {
        if bytes.len() > MAX_PICTURE {
            return self.hostile("a picture past the limit");
        }
        let news = if self.last_picture.is_some_and(|t| t.elapsed() < PICTURE_GAP) {
            ProfileNews::Refused("One picture at a time, please: try again in a moment.".into())
        } else {
            match tokio::task::spawn_blocking(move || pictures::prepare(&bytes)).await {
                Ok(Ok((big, small))) => match self.board.store.set_picture(id, &big, &small).await {
                    Ok(()) => {
                        self.last_picture = Some(Instant::now());
                        self.log(LogKind::Picture, "has a new picture", None).await;
                        ProfileNews::Saved("Your new picture is up.".into())
                    }
                    Err(e) => {
                        warn!("keeping a picture: {e}");
                        ProfileNews::Refused(TRY_AGAIN.into())
                    }
                },
                Ok(Err(why)) => ProfileNews::Refused(why),
                Err(e) => {
                    warn!("making a picture: {e}");
                    ProfileNews::Refused(TRY_AGAIN.into())
                }
            }
        };
        let ok = matches!(news, ProfileNews::Saved(_));
        self.out.push((channel, ToTerminal::Profile(news)));
        if ok {
            self.fill_profile(channel).await;
        }
    }

    /// A member reports something to the admin. Enough reports hide it
    /// from members until the admin has looked.
    pub(super) async fn report(&mut self, what: Reportable, reason: &str) {
        let Some((id, _)) = self.member() else {
            return self.hostile("a report from a guest");
        };
        if reason.len() > 4 * MAX_REASON {
            return self.hostile("a report reason past the limit");
        }
        let reason = reason.trim();
        if reason.is_empty() {
            return self.message("Please say what is wrong, so the admin knows what to look for.");
        }
        if reason.chars().count() > MAX_REASON || reason.chars().any(char::is_control) {
            return self.message(&format!(
                "A reason is one line of at most {MAX_REASON} characters."
            ));
        }
        let Reportable::Profile(username) = what;
        let store = self.board.store.clone();
        let target = match store.user_by_username(&username).await {
            Ok(Some(u)) if u.approved => u,
            Ok(_) => return self.message(&format!("No member is called {username}.")),
            Err(e) => {
                warn!("a report: {e}");
                return self.message(TRY_AGAIN);
            }
        };
        if target.id == id {
            return self.message("That is your own profile: change it in About you.");
        }
        match store.report(What::Profile, target.id, id, reason).await {
            Ok(Filed::Already) => self.message(&format!(
                "You have reported {}'s profile already; the admin will look at it.",
                target.username
            )),
            Ok(Filed::Taken { count, hidden }) => {
                self.log(
                    LogKind::Report,
                    format!("reported {}'s profile: {reason}", target.username),
                    Some(target.id),
                )
                .await;
                if hidden {
                    activity::log(
                        &store,
                        thea_store::activity::Entry::new(
                            LogKind::Report,
                            Some(target.id),
                            format!(
                                "profile hidden after {}, until the admin looks at it",
                                crate::words::count(count, "report", "reports")
                            ),
                        ),
                    )
                    .await;
                }
                self.message(&format!(
                    "Thank you. The admin will look at {}'s profile.",
                    target.username
                ));
            }
            Err(e) => {
                warn!("a report: {e}");
                self.message(TRY_AGAIN);
            }
        }
    }

    /// The fields this member may see of other members, (key, label):
    /// the members' ones, and for an admin the admin's ones too, marked.
    pub(super) async fn visible_fields(&self) -> Vec<(String, String)> {
        let all = self.table().await;
        let admin = facts::condition(&all, SEES_ALL_FIELDS);
        self.board
            .store
            .profile_fields()
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|f| admin || f.shown_to == ShownTo::Members)
            .map(|f| {
                let label = if f.shown_to == ShownTo::Admins {
                    format!("{} (admin only)", f.label)
                } else {
                    f.label
                };
                (f.key, label)
            })
            .collect()
    }
}
