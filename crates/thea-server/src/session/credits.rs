//! Credits on a call (M6 step 6.3): `Purchase` on screens, and paying a
//! file's price before it downloads (Q7, D-73). Nothing is spent without
//! the caller's yes, and a balance that does not cover the price is
//! refused before anything changes.

use super::{Pending, Session};
use crate::activity::Kind;
use thea_proto::msg::DialogKind;
use thea_screen::types::Action;
use thea_store::credits::{Paid, Source};
use tracing::{info, warn};

/// "1 credit", "5 credits".
pub(super) fn credits(n: i64) -> String {
    if n == 1 {
        "1 credit".into()
    } else {
        format!("{n} credits")
    }
}

impl Session {
    /// Asks the caller to confirm a purchase they can afford.
    pub(super) async fn purchase(&mut self, item: String, price: i64, then: Vec<Action>) {
        if !self.sellable(&then).await {
            return self.message(&not_ready(&item));
        }
        let Some(user) = self.user() else { return };
        let balance = self.board.store.balance(user.id).await.unwrap_or(0);
        if balance < price {
            let why = format!(
                "{item} costs {}, and you have {}.",
                credits(price),
                credits(balance)
            );
            return self.message(&why);
        }
        let ask = format!(
            "Buy {item} for {}? You have {}.",
            credits(price),
            credits(balance)
        );
        let id = self.dialog(DialogKind::Confirm(ask));
        self.dialogs.insert(id, Pending::Purchase { item, price, then });
    }

    /// The caller said yes: spend, then run what the purchase gives.
    pub(super) async fn buy(&mut self, item: &str, price: i64, then: Vec<Action>) {
        // Checked again: the sysop may have changed it while the caller
        // was deciding.
        if !self.sellable(&then).await {
            return self.message(&not_ready(item));
        }
        let Some(user) = self.user().cloned() else { return };
        let reason = format!("bought {item}");
        match self
            .board
            .store
            .spend(user.id, price, Source::Purchase, &reason)
            .await
        {
            Ok(Some(left)) => {
                info!(user = %user.handle, item, price, left, "purchase");
                let text = format!("bought {item} for {}", credits(price));
                self.log(Kind::Credit, text, None).await;
                if then.is_empty() {
                    self.reshow().await;
                } else {
                    self.run(then).await;
                }
            }
            Ok(None) => {
                let balance = self.board.store.balance(user.id).await.unwrap_or(0);
                let why = format!(
                    "{item} costs {}, and you have {}.",
                    credits(price),
                    credits(balance)
                );
                self.message(&why);
            }
            Err(e) => {
                warn!("a purchase: {e}");
                self.message("The purchase did not go through. Nothing was spent.");
            }
        }
    }

    /// Whether what a purchase gives can be given: every template it
    /// applies may be applied by screens, and every flag it changes may be
    /// changed by screens. Otherwise nothing is spent (the guide test's
    /// A10), and the sysop's log says why.
    async fn sellable(&self, then: &[Action]) -> bool {
        let store = &self.board.store;
        for a in then {
            let problem = match a {
                Action::ApplyTemplate { id, .. } => (!matches!(
                    store.template(id).await,
                    Ok(Some(t)) if t.screen_applicable
                ))
                .then(|| format!("thea-admin template screens {id:?} on")),
                Action::SetFlag(f) | Action::ClearFlag(f) | Action::ToggleFlag(f) => (!matches!(
                    store.flag_definition(f).await,
                    Ok(Some(d)) if d.screen_settable
                ))
                .then(|| format!("thea-admin flag define {f} --screens")),
                _ => None,
            };
            if let Some(fix) = problem {
                warn!("a Purchase gives what screens may not give: {fix}");
                return false;
            }
        }
        true
    }

    /// Asks before a download with a price not yet paid; true when it
    /// asked (or refused), false when the download may start now.
    pub(super) async fn price_first(
        &mut self,
        channel: u32,
        file: i64,
        from: u64,
        name: &str,
        price: i64,
    ) -> bool {
        let Some(user) = self.user() else { return false };
        let store = &self.board.store;
        if price <= 0 || store.paid_for(user.id, file).await.unwrap_or(false) {
            return false;
        }
        let balance = store.balance(user.id).await.unwrap_or(0);
        if balance < price {
            let why = format!(
                "{name} costs {}, and you have {}.",
                credits(price),
                credits(balance)
            );
            self.refuse_download(channel, file, why);
            return true;
        }
        let ask = format!(
            "{name} costs {} to download (once: later downloads of it are free). You have {}. Download it?",
            credits(price),
            credits(balance)
        );
        let id = self.dialog(DialogKind::Confirm(ask));
        self.dialogs.insert(id, Pending::PayFile { channel, file, from });
        true
    }

    /// The caller answered the price: pay and start, or let it go.
    pub(super) async fn pay_file(&mut self, channel: u32, file: i64, from: u64, yes: bool) {
        if !yes {
            return self.refuse_download(channel, file, "Not downloaded: nothing was spent.");
        }
        let Some(user) = self.user().cloned() else { return };
        let store = self.board.store.clone();
        let Ok(Some(f)) = store.file(file).await else {
            return self.refuse_download(channel, file, super::transfer::GONE);
        };
        let price = self.price_of(&f).await;
        let share = self.board.config.files.credit_share_percent;
        match store.pay_for_file(user.id, file, price, share, &f.name).await {
            Ok(Paid::Now { price, share }) => {
                info!(user = %user.handle, file = %f.name, price, "paid for a file");
                let text = format!("paid {} for {}", credits(price), f.name);
                self.log(Kind::Credit, text, Some(file)).await;
                if let Some((_, cut)) = share {
                    let to = f.uploader.as_deref().unwrap_or("the uploader");
                    let text = format!("{to} earned {} for {}", credits(cut), f.name);
                    self.log(Kind::Credit, text, Some(file)).await;
                }
            }
            Ok(Paid::Before) => {}
            Ok(Paid::Short { balance }) => {
                let why = format!(
                    "{} costs {}, and you have {}.",
                    f.name,
                    credits(price),
                    credits(balance)
                );
                return self.refuse_download(channel, file, why);
            }
            Err(e) => {
                warn!("paying for a file: {e}");
                return self.refuse_download(
                    channel,
                    file,
                    "The payment did not go through. Nothing was spent.",
                );
            }
        }
        self.start_download_paid(channel, file, from).await;
    }

    /// A file's price: its own, else its library's.
    pub(super) async fn price_of(&self, f: &thea_store::files::FileRow) -> i64 {
        if f.price > 0 {
            return f.price;
        }
        match self.board.store.library(f.library_id).await {
            Ok(Some(l)) => l.price,
            _ => 0,
        }
    }
}

/// What a caller is told when a purchase can't be given.
fn not_ready(item: &str) -> String {
    format!("{item} can't be bought just now: the sysop hasn't finished setting it up. Nothing was spent.")
}
