//! The member's clock (accounts.md §5, M6 step 6.2). A minute is counted
//! each board minute from sign-in, except while uploading when the board
//! says so. Warnings come at 5 minutes and 1 minute left; at none, the
//! member keeps `[time] finish_minutes` to finish, then gets the
//! `out_of_time` screen, which they cannot leave, and is signed out.

use super::Session;
use crate::activity::Kind;
use thea_expr::Value;
use thea_proto::live::NoticeKind;
use thea_proto::msg::ToServer;
use tokio::time::Instant;
use tracing::{info, warn};

/// The screen a member whose time ran out sees until sign-out.
pub const OUT_OF_TIME: &str = "out_of_time";

/// Board minutes a member may stay on the `out_of_time` screen.
const OUT_MINUTES: u32 = 2;

/// What a member whose time ran out is told when they try anything else.
pub const ONLY_WHEN_OUT: &str = "Your time is up: you can sign out, or ask the admin to chat.";

/// What a member whose time ran out may still send (the guide test's
/// A22): the screen (which is the out_of_time one), signing out, and
/// what paging the admin and a private chat with them need.
pub fn open_when_out(m: &ToServer) -> bool {
    matches!(
        m,
        ToServer::Ping
            | ToServer::Pong
            | ToServer::Bye { .. }
            | ToServer::Hello { .. }
            | ToServer::Pressed { .. }
            | ToServer::Menu { .. }
            | ToServer::Key { .. }
            | ToServer::Submit { .. }
            | ToServer::Navigate(_)
            | ToServer::Resize { .. }
            | ToServer::GetAsset { .. }
            | ToServer::GetScreen { .. }
            | ToServer::Answer { .. }
            | ToServer::Reply { .. }
            | ToServer::ChatAnswer { .. }
            | ToServer::Private(_)
            | ToServer::GetMyKeys
            | ToServer::PutKeys(_)
            | ToServer::PutKeyBackup(_)
            | ToServer::GetKeys { .. }
            | ToServer::DoNotDisturb(_)
            | ToServer::CloseSlot { .. }
    )
}

#[derive(Debug, Default)]
pub(super) struct Clock {
    /// When the next minute is counted; `None` until signed in.
    next: Option<Instant>,
    /// Minutes counted this call.
    pub(super) visit_minutes: i64,
    /// The last warning given, in minutes left (5, then 1).
    warned: Option<i64>,
    /// Time ran out: the end of the minutes to finish.
    finish: Option<Instant>,
    /// Out of time: only the `out_of_time` screen from now on.
    pub(super) out: bool,
    /// The latest the call lasts once out of time.
    end: Option<Instant>,
}

impl Clock {
    pub(super) fn next_timer(&self) -> Option<Instant> {
        [self.next, self.finish, self.end].into_iter().flatten().min()
    }
}

impl Session {
    /// Starts the clock at sign-in. A member with no time left at all goes
    /// straight to the `out_of_time` screen.
    pub(super) async fn start_clock(&mut self) {
        self.clock.next = Some(Instant::now() + self.board.minute());
        self.report_left().await;
        match self.minutes_left().await {
            Some(0) => self.run_out().await,
            Some(left) => self.warn_if_low(left),
            None => {}
        }
    }

    /// Whatever of the clock is due at `now`.
    pub(super) async fn clock_due(&mut self, now: Instant) {
        if self.clock.end.is_some_and(|t| t <= now) {
            // A private chat with the admin (who took their page) goes
            // on; the call ends a minute after it does.
            let with_admin = self.slots.values().any(|s| {
                s.private
                    .as_ref()
                    .is_some_and(|p| !p.left && self.board.is_chat_admin(p.peer_connection))
            });
            if with_admin {
                self.clock.end = Some(now + self.board.minute());
                return;
            }
            self.clock.end = None;
            return self.end("Your time is up. Thanks for visiting.");
        }
        if self.clock.finish.is_some_and(|t| t <= now) {
            self.clock.finish = None;
            return self.run_out().await;
        }
        if self.clock.next.is_some_and(|t| t <= now) {
            self.clock.next = Some(now + self.board.minute());
            if self.upload.is_some() && self.board.config.time.stop_for_uploads {
                return;
            }
            self.count_minute().await;
        }
    }

    async fn count_minute(&mut self) {
        self.clock.visit_minutes += 1;
        if !self.guest
            && let Some(u) = self.user()
        {
            let id = u.id;
            if let Err(e) = self.board.store.add_time(id, thea_store::now(), 60).await {
                warn!("counting time: {e}");
            }
        }
        self.report_left().await;
        // A footer's time left follows the board's minute, not the clock's.
        self.tick_screen().await;
        if self.clock.out || self.clock.finish.is_some() {
            // The admin gave them more time meanwhile (the guide test's A17).
            if self.minutes_left().await.is_none_or(|l| l > 0) {
                self.more_time().await;
            }
            return;
        }
        let Some(left) = self.minutes_left().await else {
            return;
        };
        if left == 0 {
            let m = self.board.config.time.finish_minutes;
            if m == 0 {
                return self.run_out().await;
            }
            self.clock.finish = Some(Instant::now() + self.board.minute() * m);
            let words = if m == 1 {
                "1 minute".into()
            } else {
                format!("{m} minutes")
            };
            self.notify(
                NoticeKind::Board,
                format!("Your time is up. You have {words} to finish."),
            );
        } else {
            self.warn_if_low(left);
        }
    }

    /// The 5 and 1 minute warnings, each once: at sign-in too, so a member
    /// who starts with little time knows it (the guide test's C20).
    fn warn_if_low(&mut self, left: i64) {
        if left <= 1 && self.clock.warned != Some(1) {
            self.clock.warned = Some(1);
            self.notify(NoticeKind::Board, "1 minute left on the board.");
        } else if left <= 5 && self.clock.warned.is_none() {
            self.clock.warned = Some(left);
            let words = crate::words::count(left, "minute", "minutes");
            self.notify(NoticeKind::Board, format!("{words} left on the board."));
        }
    }

    /// Out of time: the `out_of_time` screen, and sign-out after it.
    async fn run_out(&mut self) {
        self.clock.out = true;
        self.clock.finish = None;
        self.clock.end = Some(Instant::now() + self.board.minute() * OUT_MINUTES);
        if let Some(u) = self.user() {
            info!(user = %u.username, "out of time");
        }
        self.log(Kind::OutOfTime, "ran out of time", None).await;
        // Nothing else stays open: forums, files, mail and the rest.
        let open: Vec<u32> = self.slots.keys().copied().collect();
        for channel in open {
            self.close_slot(channel);
        }
        self.goto(OUT_OF_TIME).await;
    }

    /// Time again after it ran out: the minutes to finish, or the
    /// `out_of_time` screen, end, and the visit goes on from home.
    async fn more_time(&mut self) {
        let was_out = self.clock.out;
        self.clock.out = false;
        self.clock.finish = None;
        self.clock.end = None;
        self.clock.warned = None;
        if let Some(u) = self.user() {
            info!(user = %u.username, "more time after running out");
        }
        self.notify(
            NoticeKind::Board,
            "You have more time on the board now: carry on.",
        );
        if was_out {
            let home = self.board.config.server.home.clone();
            self.goto(&home).await;
        }
    }

    /// Tells the admin's who's-online list the minutes left.
    async fn report_left(&self) {
        let left = self.minutes_left().await;
        if let Some(o) = &self.online {
            o.left(left.map(|n| u32::try_from(n.max(0)).unwrap_or(u32::MAX)));
        }
    }

    /// Whole minutes left in the tightest period; `None` is unlimited.
    async fn minutes_left(&self) -> Option<i64> {
        match self.table().await.values.get("user.left.minutes") {
            Some(Value::Int(n)) => Some(*n),
            _ => None,
        }
    }
}
