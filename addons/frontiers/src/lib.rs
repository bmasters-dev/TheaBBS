//! Frontiers: two to four members take turns claiming the sixteen regions
//! of a map (D-120).
//!
//! The map is four by four, with two diagonal passes across the middle.
//! Each player starts in a corner with three camps; the four middle
//! regions hold two neutral camps each, and the rest stand empty. A turn
//! is two steps: place new camps (two, and one more for every three
//! regions held) on your own regions, then up to three marches, each
//! sending all but one camp from a region to a neighbor. Fights are
//! decided by numbers: the bigger side wins and keeps the difference; a
//! tie leaves the region empty and neutral. A player left with no regions
//! is out. After the rounds the settings give, whoever holds the most
//! regions wins (then the most camps).
//!
//! Games can be played live, everyone watching the same map, or a turn a
//! day: the next player gets a notice, and a letter if the admin wants.
//! A daily job skips turns left too long, and puts out a player skipped
//! three times.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use theabbs_addon::screen::{Look, Screen};
use theabbs_addon::{
    Addon, Input, Member, Session, Settings, Value, Visitor, clock, credits, export, log, mail, notify,
    storage, ui,
};

const NAMES: [&str; 16] = [
    "Frostmere",
    "Pine Hollow",
    "Granite Gate",
    "Highwatch",
    "Saltmarsh",
    "Amber Fields",
    "Stonebridge",
    "Eagle Rise",
    "Fenwick",
    "Mill Crossing",
    "Copper Hills",
    "Redcliff",
    "Driftwood",
    "Lantern Bay",
    "Sunfall",
    "Ember Coast",
];

/// The corners players start in, in the order they join.
const HOMES: [usize; 4] = [0, 15, 3, 12];
/// The middle regions, two neutral camps each at the start.
const FORTS: [usize; 4] = [5, 6, 9, 10];
const COLORS: [&str; 4] = ["#c0392b", "#2e6fd0", "#2f9e57", "#c9921c"];
const COLOR_NAMES: [&str; 4] = ["red", "blue", "green", "gold"];
const NEUTRAL: &str = "#6b7280";
const MARCHES: u32 = 3;
/// Games a member can be in at once, and games the board keeps.
const MY_GAMES: usize = 5;
const ALL_GAMES: usize = 60;
const DAY: i64 = 86_400;

/// The regions next to `r`: up, down, left, right, and the two passes
/// across the middle (Amber Fields to Copper Hills, Stonebridge to Mill
/// Crossing).
fn neighbors(r: usize) -> Vec<usize> {
    let (row, col) = (r / 4, r % 4);
    let mut n = Vec::new();
    if row > 0 {
        n.push(r - 4);
    }
    if row < 3 {
        n.push(r + 4);
    }
    if col > 0 {
        n.push(r - 1);
    }
    if col < 3 {
        n.push(r + 1);
    }
    for (a, b) in [(5, 10), (6, 9)] {
        if r == a {
            n.push(b);
        } else if r == b {
            n.push(a);
        }
    }
    n
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Player {
    id: i64,
    name: String,
    skips: u32,
    out: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    /// Waiting for players to join.
    Waiting,
    /// The player has this many camps to place.
    Place(u32),
    /// The player has this many marches left.
    March(u32),
    Over,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Game {
    id: u32,
    /// Players it waits for.
    size: usize,
    rounds: u32,
    players: Vec<Player>,
    owner: [Option<u8>; 16],
    camps: [u32; 16],
    round: u32,
    /// The player whose turn it is.
    turn: usize,
    phase: Phase,
    /// When the turn began, or the game was made or ended.
    since: i64,
    winner: Option<usize>,
    /// What happened lately, newest last.
    log: Vec<String>,
}

impl Game {
    fn new(id: u32, size: usize, rounds: u32, by: &Member, now: i64) -> Game {
        Game {
            id,
            size: size.clamp(2, 4),
            rounds,
            players: vec![Player {
                id: by.id,
                name: by.username.clone(),
                skips: 0,
                out: false,
            }],
            owner: [None; 16],
            camps: [0; 16],
            round: 0,
            turn: 0,
            phase: Phase::Waiting,
            since: now,
            winner: None,
            log: vec![format!("{} set up the game.", by.username)],
        }
    }

    fn seat(&self, member: i64) -> Option<usize> {
        self.players.iter().position(|p| p.id == member)
    }

    fn note(&mut self, line: String) {
        self.log.push(line);
        if self.log.len() > 6 {
            self.log.remove(0);
        }
    }

    fn join(&mut self, m: &Member, now: i64) -> Result<(), String> {
        if self.phase != Phase::Waiting {
            return Err("That game has started.".into());
        }
        if self.seat(m.id).is_some() {
            return Err("You are in that game already.".into());
        }
        self.players.push(Player {
            id: m.id,
            name: m.username.clone(),
            skips: 0,
            out: false,
        });
        self.note(format!("{} joined.", m.username));
        if self.players.len() >= self.size {
            self.start(now);
        }
        Ok(())
    }

    fn start(&mut self, now: i64) {
        self.size = self.players.len();
        for (p, &home) in HOMES.iter().enumerate().take(self.players.len()) {
            self.owner[home] = Some(p as u8);
            self.camps[home] = 3;
        }
        for f in FORTS {
            self.camps[f] = 2;
        }
        self.round = 1;
        self.turn = 0;
        self.phase = Phase::Place(self.reinforcements(0));
        self.since = now;
        self.note(format!("The game began: {} goes first.", self.players[0].name));
    }

    fn owned(&self, p: usize) -> usize {
        self.owner.iter().filter(|o| **o == Some(p as u8)).count()
    }

    fn camps_of(&self, p: usize) -> u32 {
        (0..16)
            .filter(|&r| self.owner[r] == Some(p as u8))
            .map(|r| self.camps[r])
            .sum()
    }

    fn reinforcements(&self, p: usize) -> u32 {
        2 + self.owned(p) as u32 / 3
    }

    fn active(&self) -> Vec<usize> {
        (0..self.players.len())
            .filter(|&p| !self.players[p].out)
            .collect()
    }

    /// The member whose turn it is, while the game is being played.
    fn to_move(&self) -> Option<i64> {
        matches!(self.phase, Phase::Place(_) | Phase::March(_)).then(|| self.players[self.turn].id)
    }

    fn place(&mut self, p: usize, r: usize) -> Result<(), String> {
        let Phase::Place(left) = self.phase else {
            return Err("Your camps are all placed: march, or end your turn.".into());
        };
        if p != self.turn {
            return Err("It's not your turn.".into());
        }
        if self.owner[r] != Some(p as u8) {
            return Err("Place new camps on your own regions.".into());
        }
        self.camps[r] += 1;
        self.phase = if left > 1 {
            Phase::Place(left - 1)
        } else {
            Phase::March(MARCHES)
        };
        Ok(())
    }

    /// Sends all but one camp from `from` to `to`.
    fn march(&mut self, p: usize, from: usize, to: usize, now: i64) -> Result<(), String> {
        let Phase::March(left) = self.phase else {
            return Err("Place your new camps first.".into());
        };
        if p != self.turn {
            return Err("It's not your turn.".into());
        }
        if self.owner[from] != Some(p as u8) || self.camps[from] < 2 {
            return Err("March from one of your regions with 2 or more camps.".into());
        }
        if !neighbors(from).contains(&to) {
            return Err(format!("{} is not next to {}.", NAMES[to], NAMES[from]));
        }
        let send = self.camps[from] - 1;
        self.camps[from] = 1;
        let me = self.players[p].name.clone();
        let line = match self.owner[to] {
            Some(o) if o as usize == p => {
                self.camps[to] += send;
                format!("{me} moved {send} into {}.", NAMES[to])
            }
            None if self.camps[to] == 0 => {
                self.owner[to] = Some(p as u8);
                self.camps[to] = send;
                format!("{me} claimed {} with {send}.", NAMES[to])
            }
            held => {
                let against = self.camps[to];
                let whose = held.map_or("neutral".to_string(), |o| {
                    format!("{}'s", self.players[o as usize].name)
                });
                if send > against {
                    self.owner[to] = Some(p as u8);
                    self.camps[to] = send - against;
                    format!("{me} took {} ({send} against {against} {whose}).", NAMES[to])
                } else if send < against {
                    self.camps[to] = against - send;
                    format!(
                        "{me} was held off at {} ({send} against {against} {whose}).",
                        NAMES[to]
                    )
                } else {
                    self.owner[to] = None;
                    self.camps[to] = 0;
                    format!("{me} and {whose} camps at {} wiped each other out.", NAMES[to])
                }
            }
        };
        self.note(line);
        for q in 0..self.players.len() {
            if !self.players[q].out && self.owned(q) == 0 {
                self.players[q].out = true;
                let name = self.players[q].name.clone();
                self.note(format!("{name} has no land left and is out."));
            }
        }
        if self.active().len() < 2 {
            self.finish(now);
        } else if left > 1 {
            self.phase = Phase::March(left - 1);
        } else {
            self.end_turn(now);
        }
        Ok(())
    }

    /// Passes the turn on; the round goes up when it comes round again.
    fn end_turn(&mut self, now: i64) {
        let n = self.players.len();
        let mut next = self.turn;
        loop {
            next = (next + 1) % n;
            if next == 0 {
                self.round += 1;
            }
            if !self.players[next].out || next == self.turn {
                break;
            }
        }
        if self.round > self.rounds || self.active().len() < 2 {
            return self.finish(now);
        }
        self.turn = next;
        self.phase = Phase::Place(self.reinforcements(next));
        self.since = now;
    }

    fn finish(&mut self, now: i64) {
        let score = |p: usize| (self.owned(p), self.camps_of(p));
        let active = self.active();
        let best = active.iter().map(|&p| score(p)).max();
        let top: Vec<usize> = active
            .iter()
            .copied()
            .filter(|&p| Some(score(p)) == best)
            .collect();
        self.winner = match top[..] {
            [one] => Some(one),
            _ => None,
        };
        self.phase = Phase::Over;
        self.since = now;
        let line = match self.winner {
            Some(w) => format!("{} won, holding {} regions.", self.players[w].name, self.owned(w)),
            None => "The game ended in a draw.".to_string(),
        };
        self.note(line);
    }

    /// Takes a player out: their land goes neutral, camps and all.
    fn retire(&mut self, p: usize, why: &str, now: i64) {
        if self.players[p].out {
            return;
        }
        self.players[p].out = true;
        for r in 0..16 {
            if self.owner[r] == Some(p as u8) {
                self.owner[r] = None;
            }
        }
        let name = self.players[p].name.clone();
        self.note(format!("{name} {why}."));
        if self.active().len() < 2 {
            self.finish(now);
        } else if p == self.turn {
            self.end_turn(now);
        }
    }

    /// The daily job: a turn waited on too long is skipped.
    fn skip(&mut self, now: i64) {
        let p = self.turn;
        self.players[p].skips += 1;
        if self.players[p].skips >= 3 {
            self.retire(p, "missed three turns and is out", now);
        } else {
            let name = self.players[p].name.clone();
            self.note(format!("{name}'s turn was skipped."));
            self.end_turn(now);
        }
    }

    /// One line about the game, for the lobby.
    fn summary(&self, member: i64) -> String {
        match self.phase {
            Phase::Waiting => format!("#{} · waiting, {} of {}", self.id, self.players.len(), self.size),
            Phase::Over => match self.winner {
                Some(w) if self.players[w].id == member => format!("#{} · you won!", self.id),
                Some(w) => format!("#{} · {} won", self.id, self.players[w].name),
                None => format!("#{} · a draw", self.id),
            },
            _ if self.to_move() == Some(member) => format!("#{} · your turn!", self.id),
            _ => format!("#{} · {}'s turn", self.id, self.players[self.turn].name),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Board {
    next: u32,
    games: BTreeMap<u32, Game>,
}

/// One open window.
struct View {
    member: Option<Member>,
    game: Option<u32>,
    selected: Option<usize>,
    said: String,
    resigning: bool,
}

pub struct Frontiers {
    rounds: u32,
    days: i64,
    letters: bool,
    prize: i64,
    board: Board,
    views: BTreeMap<Session, View>,
}

impl Frontiers {
    fn save(&self) {
        if let Err(e) = storage::set("board", &self.board) {
            log::warn(&format!("frontiers could not save its games: {e}"));
        }
    }

    /// Tells the player whose turn it now is, and pays and tells everyone
    /// when a game ends. `before` is who was to move, the round, and
    /// whether it was over.
    fn after(&mut self, id: u32, before: (Option<i64>, u32, bool)) {
        let Some(g) = self.board.games.get(&id).cloned() else {
            return;
        };
        let watching = |m: i64| {
            self.views
                .values()
                .any(|v| v.game == Some(id) && v.member.as_ref().is_some_and(|x| x.id == m))
        };
        if g.phase == Phase::Over && !before.2 {
            let winner = g.winner.map(|w| g.players[w].clone());
            if let Some(w) = &winner {
                let wins = storage::get_member::<i64>(w.id, "wins").unwrap_or(0) + 1;
                if let Err(e) = storage::set_member(w.id, "wins", &wins) {
                    log::warn(&format!("frontiers could not count a win: {e}"));
                }
                if self.prize > 0
                    && let Err(e) = credits::give(w.id, self.prize, &format!("won game #{id}"))
                {
                    log::warn(&format!("frontiers could not pay {}: {e}", w.name));
                }
            }
            for p in &g.players {
                if watching(p.id) || (self.prize > 0 && winner.as_ref().is_some_and(|w| w.id == p.id)) {
                    continue;
                }
                let text = match &winner {
                    Some(w) if w.id == p.id => format!("You won Frontiers game #{id}!"),
                    Some(w) => format!("Frontiers game #{id} is over: {} won.", w.name),
                    None => format!("Frontiers game #{id} ended in a draw."),
                };
                notify::member(p.id, &text);
            }
            log::activity(&g.log.last().cloned().unwrap_or_default());
        } else if let Some(m) = g.to_move()
            && before.0 != Some(m)
            && !watching(m)
        {
            notify::member(m, &format!("Your turn in Frontiers game #{id}."));
            if self.letters {
                let body = format!(
                    "It's your turn in Frontiers game #{id}, round {} of {}.\n\n{}\n\n\
                     Open Frontiers to play. A turn waits {} days before it is skipped.",
                    g.round,
                    g.rounds,
                    g.log.join("\n"),
                    self.days
                );
                if let Err(e) = mail::send(m, &format!("Your turn in Frontiers game #{id}"), &body) {
                    log::warn(&format!("frontiers could not send a turn letter: {e}"));
                }
            }
        }
    }

    fn mine(&self, member: i64) -> Vec<&Game> {
        let mut games: Vec<&Game> = self
            .board
            .games
            .values()
            .filter(|g| g.seat(member).is_some())
            .collect();
        // Your turn first, then waiting, playing, and over.
        games.sort_by_key(|g| {
            let rank = match g.phase {
                _ if g.to_move() == Some(member) => 0,
                Phase::Waiting => 1,
                Phase::Over => 3,
                _ => 2,
            };
            (rank, std::cmp::Reverse(g.id))
        });
        games
    }

    fn unfinished(&self, member: i64) -> usize {
        self.mine(member)
            .iter()
            .filter(|g| g.phase != Phase::Over)
            .count()
    }

    fn act(&mut self, session: Session, what: &str) -> Result<(), String> {
        let now = clock::now();
        let view = self.views.get(&session).ok_or("no window")?;
        let Some(me) = view.member.clone() else {
            return Ok(());
        };
        let (open, selected) = (view.game, view.selected);
        let open_game = open.and_then(|id| self.board.games.get(&id));
        let before = open_game.map(|g| (g.to_move(), g.round, g.phase == Phase::Over));
        let seat = open_game.and_then(|g| g.seat(me.id));
        let mut select = selected;
        let mut changed = None;
        if let Some(n) = what.strip_prefix("new") {
            let size: usize = n.parse().map_err(|_| "no such game")?;
            if self.unfinished(me.id) >= MY_GAMES {
                return Err(format!("You are in {MY_GAMES} games already: finish one first."));
            }
            if self.board.games.len() >= ALL_GAMES {
                return Err("The board has all the games it can hold: try again tomorrow.".into());
            }
            self.board.next += 1;
            let id = self.board.next;
            self.board
                .games
                .insert(id, Game::new(id, size, self.rounds, &me, now));
            self.open_game(session, Some(id));
            changed = Some(id);
        } else if let Some(id) = what.strip_prefix("join").and_then(|n| n.parse().ok()) {
            if self.unfinished(me.id) >= MY_GAMES {
                return Err(format!("You are in {MY_GAMES} games already: finish one first."));
            }
            let g = self.board.games.get_mut(&id).ok_or("That game is gone.")?;
            let before = (g.to_move(), g.round, false);
            g.join(&me, now)?;
            self.open_game(session, Some(id));
            self.save();
            self.after(id, before);
            return Ok(());
        } else if let Some(id) = what.strip_prefix("play").and_then(|n| n.parse().ok()) {
            self.open_game(session, Some(id));
        } else if what == "lobby" {
            self.open_game(session, None);
        } else {
            let id = open.ok_or("Pick a game first.")?;
            let p = seat.ok_or("You are watching this game, not playing it.")?;
            let g = self.board.games.get_mut(&id).ok_or("That game is gone.")?;
            match what {
                "start" => {
                    if g.phase != Phase::Waiting || p != 0 || g.players.len() < 2 {
                        return Err("It needs two players to start.".into());
                    }
                    g.start(now);
                }
                "end" => {
                    if !matches!(g.phase, Phase::March(_)) || p != g.turn {
                        return Err("Place your camps before you end your turn.".into());
                    }
                    let name = g.players[p].name.clone();
                    g.note(format!("{name} ended the turn."));
                    g.end_turn(now);
                    select = None;
                }
                "leave" if g.phase == Phase::Waiting => {
                    g.players.remove(p);
                    if g.players.is_empty() {
                        self.board.games.remove(&id);
                        self.open_game(session, None);
                    } else {
                        g.note(format!("{} left.", me.username));
                    }
                }
                "resign" => {
                    if let Some(v) = self.views.get_mut(&session) {
                        v.resigning = true;
                    }
                    return Ok(());
                }
                "resign!" if g.phase != Phase::Over => {
                    g.retire(p, "resigned", now);
                    select = None;
                }
                r if r.starts_with('r') => {
                    let r: usize = r[1..].parse().map_err(|_| "no such region")?;
                    if r >= 16 {
                        return Err("no such region".into());
                    }
                    match g.phase {
                        Phase::Place(_) => g.place(p, r)?,
                        Phase::March(_) if p == g.turn => match select {
                            Some(s) if s == r => select = None,
                            Some(s) if neighbors(s).contains(&r) => {
                                g.march(p, s, r, now)?;
                                select = None;
                            }
                            _ if g.owner[r] == Some(p as u8) && g.camps[r] >= 2 => select = Some(r),
                            _ if g.owner[r] == Some(p as u8) => {
                                return Err("A region needs 2 or more camps to march from.".into());
                            }
                            Some(s) => return Err(format!("{} is not next to {}.", NAMES[r], NAMES[s])),
                            None => return Err("First pick one of your regions to march from.".into()),
                        },
                        _ => return Ok(()),
                    }
                }
                _ => return Ok(()),
            }
            changed = Some(id);
        }
        if let Some(v) = self.views.get_mut(&session) {
            v.selected = select;
        }
        if let Some(id) = changed {
            self.save();
            if let Some(b) = before.filter(|_| open == Some(id)) {
                self.after(id, b);
            }
        }
        Ok(())
    }

    fn open_game(&mut self, session: Session, id: Option<u32>) {
        if let Some(v) = self.views.get_mut(&session) {
            v.game = id;
            v.selected = None;
            v.resigning = false;
        }
    }

    fn lobby(&self, s: &mut Screen, me: &Member) {
        s.text(
            (40, 80, 920, 30),
            "Hold the most land when the rounds run out. Games wait for you between turns.",
            18,
            "#c9d6e3",
        );
        s.text_with((40, 130, 440, 34), "Your games", &Look::new(24, "#ffd27a").bold());
        let mine = self.mine(me.id);
        if mine.is_empty() {
            s.text(
                (40, 172, 440, 30),
                "None yet: start one, or join one.",
                18,
                "#c9d6e3",
            );
        }
        for (i, g) in mine.iter().take(7).enumerate() {
            s.button(
                (40, 170 + 52 * i as i32, 440, 44),
                &g.summary(me.id),
                &format!("play{}", g.id),
            );
        }
        s.text_with(
            (520, 130, 440, 34),
            "Open games",
            &Look::new(24, "#ffd27a").bold(),
        );
        let open: Vec<&Game> = self
            .board
            .games
            .values()
            .filter(|g| g.phase == Phase::Waiting && g.seat(me.id).is_none())
            .collect();
        if open.is_empty() {
            s.text((520, 172, 440, 30), "None waiting right now.", 18, "#c9d6e3");
        }
        for (i, g) in open.iter().take(7).enumerate() {
            let caption = format!(
                "Join #{} by {} ({} of {})",
                g.id,
                g.players[0].name,
                g.players.len(),
                g.size
            );
            s.button(
                (520, 170 + 52 * i as i32, 440, 44),
                &caption,
                &format!("join{}", g.id),
            );
        }
        s.text_with(
            (40, 556, 400, 30),
            "Start a game for",
            &Look::new(20, "white").bold(),
        );
        for (i, n) in [2, 3, 4].into_iter().enumerate() {
            s.button(
                (240 + 130 * i as i32, 548, 120, 44),
                &format!("{n} players"),
                &format!("new{n}"),
            );
        }
    }

    fn map(&self, s: &mut Screen, g: &Game, view: &View, seat: Option<usize>) {
        let at = |r: usize| (30 + 130 * (r % 4) as i32, 80 + 130 * (r / 4) as i32);
        // The passes across the middle, drawn where the corners meet.
        for (a, b) in [(5, 10), (6, 9)] {
            let ((ax, ay), (bx, by)) = (at(a), at(b));
            let (fx, fy) = (
                ax + 60 + (bx - ax).signum() * 50,
                ay + 60 + (by - ay).signum() * 50,
            );
            let (tx, ty) = (
                bx + 60 - (bx - ax).signum() * 50,
                by + 60 - (by - ay).signum() * 50,
            );
            s.line((fx, fy), (tx, ty), "#e8d9a8", 6);
        }
        let my_turn = seat.is_some_and(|p| g.to_move() == Some(g.players[p].id));
        for (r, name) in NAMES.iter().enumerate() {
            let (x, y) = at(r);
            let fill = g.owner[r].map_or(NEUTRAL, |o| COLORS[o as usize]);
            s.round_rect((x, y, 120, 120), 10, fill);
            if view.selected == Some(r) {
                s.frame((x - 3, y - 3, 126, 126), "#ffd27a", 5);
            } else if my_turn && view.selected.is_some_and(|f| neighbors(f).contains(&r)) {
                s.frame((x, y, 120, 120), "white", 2);
            }
            s.text_with(
                (x + 4, y + 8, 112, 22),
                name,
                &Look::new(15, "white").center().one_line(),
            );
            if g.camps[r] > 0 || g.owner[r].is_some() {
                s.text_with(
                    (x, y + 38, 120, 56),
                    &g.camps[r].to_string(),
                    &Look::new(44, "white").bold().center().shadow(),
                );
            }
            s.hotspot((x, y, 120, 120), &format!("r{r}"));
        }
    }

    fn game(&self, s: &mut Screen, g: &Game, view: &View, me: &Member) {
        let seat = g.seat(me.id);
        let x = 580;
        let round = match g.phase {
            Phase::Waiting => format!("Game #{} · {} rounds", g.id, g.rounds),
            _ => format!("Game #{} · round {} of {}", g.id, g.round.min(g.rounds), g.rounds),
        };
        s.text_with((x, 76, 400, 30), &round, &Look::new(20, "#c9d6e3"));
        for (p, pl) in g.players.iter().enumerate() {
            let y = 112 + 34 * p as i32;
            s.round_rect((x, y + 4, 22, 22), 4, if pl.out { NEUTRAL } else { COLORS[p] });
            let mark = if g.to_move() == Some(pl.id) { "▶ " } else { "" };
            let line = if pl.out {
                format!("{mark}{} (out)", pl.name)
            } else if g.phase == Phase::Waiting {
                format!("{} ({})", pl.name, COLOR_NAMES[p])
            } else {
                format!("{mark}{}: {} land, {} camps", pl.name, g.owned(p), g.camps_of(p))
            };
            s.text_with((x + 32, y, 370, 30), &line, &Look::new(19, "white").one_line());
        }
        let my_turn = seat.is_some() && g.to_move() == Some(me.id);
        let (what, color) = match g.phase {
            Phase::Waiting if seat == Some(0) && g.players.len() >= 2 => (
                format!(
                    "Waiting for {} more. Start now with {}?",
                    g.size - g.players.len(),
                    g.players.len()
                ),
                "#ffd27a",
            ),
            Phase::Waiting => (
                format!("Waiting for {} more to join.", g.size - g.players.len()),
                "#ffd27a",
            ),
            Phase::Place(n) if my_turn => (
                format!(
                    "Your turn! Place {n} new camp{}: click your regions.",
                    if n == 1 { "" } else { "s" }
                ),
                "#ffd27a",
            ),
            Phase::March(n) if my_turn && view.selected.is_some() => (
                format!(
                    "March from {}: click a neighbor. {n} march{} left.",
                    NAMES[view.selected.unwrap_or(0)],
                    if n == 1 { "" } else { "es" }
                ),
                "#ffd27a",
            ),
            Phase::March(n) => (
                if my_turn {
                    format!("March: click a region of yours with 2 or more camps, then a neighbor. {n} left.")
                } else {
                    format!("{} is marching.", g.players[g.turn].name)
                },
                "#ffd27a",
            ),
            Phase::Place(_) => (format!("{} is placing camps.", g.players[g.turn].name), "#ffd27a"),
            Phase::Over => (
                match g.winner {
                    Some(w) if g.players[w].id == me.id => "You won!".to_string(),
                    Some(w) => format!("{} won.", g.players[w].name),
                    None => "A draw.".to_string(),
                },
                "#ffd27a",
            ),
        };
        let top = 112 + 34 * g.players.len() as i32 + 14;
        s.text_with((x, top, 400, 60), &what, &Look::new(20, color).bold());
        for (i, line) in g.log.iter().enumerate() {
            s.text((x, top + 72 + 24 * i as i32, 400, 24), line, 15, "#c9d6e3");
        }
        let by = 600;
        s.button((x, by, 120, 44), "Games", "lobby");
        match g.phase {
            Phase::Waiting if seat.is_some() => {
                if seat == Some(0) && g.players.len() >= 2 {
                    s.button((x + 130, by, 130, 44), "Start now", "start");
                }
                s.button((x + 270, by, 120, 44), "Leave", "leave");
            }
            Phase::Place(_) | Phase::March(_) if seat.is_some_and(|p| !g.players[p].out) => {
                if my_turn && matches!(g.phase, Phase::March(_)) {
                    s.button((x + 130, by, 130, 44), "End turn", "end");
                }
                if view.resigning {
                    s.button((x + 270, by, 120, 44), "Yes, resign", "resign!");
                } else {
                    s.button((x + 270, by, 120, 44), "Resign", "resign");
                }
            }
            _ => {}
        }
    }

    fn screen(&self, session: Session) -> Screen {
        let mut s = Screen::new("Frontiers", 1000, 680);
        s.background("#16222f");
        s.text_with(
            (30, 18, 500, 48),
            "Frontiers",
            &Look::new(36, "#ffd27a").bold().shadow(),
        );
        let Some(view) = self.views.get(&session) else {
            return s;
        };
        let Some(me) = &view.member else {
            s.text(
                (40, 100, 900, 40),
                "Frontiers is for members: sign in to play.",
                24,
                "white",
            );
            return s;
        };
        match view.game.and_then(|id| self.board.games.get(&id)) {
            Some(g) => {
                if g.phase == Phase::Waiting {
                    s.text((30, 90, 520, 400), &waiting_words(g), 19, "#c9d6e3");
                } else {
                    self.map(&mut s, g, view, g.seat(me.id));
                }
                self.game(&mut s, g, view, me);
            }
            None => self.lobby(&mut s, me),
        }
        if !view.said.is_empty() {
            s.text_with((30, 640, 940, 30), &view.said, &Look::new(18, "#ff9b8a").bold());
        }
        s
    }

    fn show(&self, session: Session) {
        if let Err(e) = ui::show(session, &self.screen(session)) {
            log::warn(&format!("frontiers could not draw: {e}"));
        }
    }

    /// Everyone's window, as the games changed.
    fn show_all(&self) {
        for &session in self.views.keys() {
            self.show(session);
        }
    }
}

fn waiting_words(g: &Game) -> String {
    format!(
        "How it plays\n\n\
         Each player starts in a corner with 3 camps. The four middle regions hold 2 neutral camps each. \
         Regions touch side to side; the ✕ in the middle is two passes, Amber Fields to Copper Hills \
         and Stonebridge to Mill Crossing.\n\n\
         On your turn, place new camps on your regions (2, and 1 more for every 3 regions you hold), \
         then march up to 3 times: a march sends all but one camp from a region to a neighbor. \
         The bigger side wins a fight and keeps the difference; a tie leaves the region empty.\n\n\
         After {} rounds, whoever holds the most regions wins.",
        g.rounds
    )
}

impl Addon for Frontiers {
    fn init(settings: &Settings) -> Result<Frontiers, String> {
        Ok(Frontiers {
            rounds: settings.number("rounds", 20).clamp(5, 100) as u32,
            days: settings.number("days", 3).clamp(1, 30),
            letters: settings.yes_no("letters", true),
            prize: settings.number("prize", 0).max(0),
            board: storage::get("board").unwrap_or_default(),
            views: BTreeMap::new(),
        })
    }

    fn open(&mut self, visitor: &Visitor, args: &str) -> Result<(), String> {
        let game = args.trim().trim_start_matches('#').parse().ok();
        self.views.insert(
            visitor.session,
            View {
                member: visitor.member.clone(),
                game,
                selected: None,
                said: String::new(),
                resigning: false,
            },
        );
        self.show(visitor.session);
        Ok(())
    }

    fn input(&mut self, session: Session, input: Input) {
        let Input::Click(what) = input else {
            return;
        };
        let said = self.act(session, &what).err().unwrap_or_default();
        // What others were told is out of date once anything happens.
        for v in self.views.values_mut() {
            v.said.clear();
        }
        if let Some(v) = self.views.get_mut(&session) {
            v.said = said;
            if what != "resign" {
                v.resigning = false;
            }
        }
        self.show_all();
    }

    fn close(&mut self, session: Session) {
        self.views.remove(&session);
    }

    fn value(&mut self, visitor: &Visitor, name: &str) -> Option<Value> {
        match name {
            "open_games" => Some(Value::Number(
                self.board
                    .games
                    .values()
                    .filter(|g| g.phase == Phase::Waiting)
                    .count() as i64,
            )),
            "my_turns" => {
                let id = visitor.id()?;
                Some(Value::Number(
                    self.board
                        .games
                        .values()
                        .filter(|g| g.to_move() == Some(id))
                        .count() as i64,
                ))
            }
            "wins" => Some(Value::Number(
                storage::get_member(visitor.id()?, "wins").unwrap_or(0),
            )),
            _ => None,
        }
    }

    fn job(&mut self, job: &str) -> Result<String, String> {
        if job != "slow_turns" {
            return Err(format!("there is no job {job}"));
        }
        let now = clock::now();
        let (mut skipped, mut cleared) = (0, 0);
        let ids: Vec<u32> = self.board.games.keys().copied().collect();
        for id in ids {
            let Some(g) = self.board.games.get_mut(&id) else {
                continue;
            };
            let waited = now - g.since;
            match g.phase {
                Phase::Over if waited > 7 * DAY => {
                    self.board.games.remove(&id);
                    cleared += 1;
                }
                // A game nobody joins goes after two weeks.
                Phase::Waiting if waited > 14 * DAY => {
                    self.board.games.remove(&id);
                    cleared += 1;
                }
                Phase::Place(_) | Phase::March(_) if waited > self.days * DAY => {
                    let before = (g.to_move(), g.round, false);
                    g.skip(now);
                    skipped += 1;
                    self.after(id, before);
                }
                _ => {}
            }
        }
        self.save();
        self.show_all();
        Ok(format!(
            "skipped {skipped} slow turns, cleared {cleared} old games"
        ))
    }
}

export!(Frontiers);

#[cfg(test)]
mod tests {
    use super::*;
    use theabbs_addon::pretend::{Board as Pretend, Notice};

    fn two(now: i64) -> Game {
        let ann = Member {
            id: 1,
            username: "Ann".into(),
            admin: false,
        };
        let bob = Member {
            id: 2,
            username: "Bob".into(),
            admin: false,
        };
        let mut g = Game::new(1, 2, 20, &ann, now);
        g.join(&bob, now).expect("joins");
        g
    }

    #[test]
    fn the_map_links_up() {
        assert_eq!(neighbors(0), [4, 1]);
        assert_eq!(neighbors(5), [1, 9, 4, 6, 10]);
        assert_eq!(neighbors(9), [5, 13, 8, 10, 6]);
        for r in 0..16 {
            for n in neighbors(r) {
                assert!(neighbors(n).contains(&r), "{r} and {n} both ways");
            }
        }
    }

    #[test]
    fn a_turn_places_then_marches_and_fights() {
        let mut g = two(100);
        assert_eq!(g.phase, Phase::Place(2));
        assert_eq!((g.owner[0], g.owner[15], g.camps[5]), (Some(0), Some(1), 2));
        assert!(g.place(1, 15).is_err(), "not Bob's turn");
        assert!(g.place(0, 1).is_err(), "not Ann's land");
        g.place(0, 0).expect("places");
        g.place(0, 0).expect("places");
        assert_eq!((g.camps[0], g.phase), (5, Phase::March(3)));
        assert!(g.march(0, 0, 5, 100).is_err(), "not next to it");
        g.march(0, 0, 1, 100).expect("into the empty land");
        assert_eq!((g.owner[1], g.camps[1], g.camps[0]), (Some(0), 4, 1));
        g.march(0, 1, 5, 100).expect("attacks the fort");
        assert_eq!(
            (g.owner[5], g.camps[5], g.camps[1]),
            (Some(0), 1, 1),
            "3 against 2"
        );
        assert!(g.march(0, 5, 6, 100).is_err(), "one camp can't march");
        assert_eq!(g.phase, Phase::March(1));
        g.end_turn(200);
        assert_eq!((g.turn, g.phase, g.round, g.since), (1, Phase::Place(2), 1, 200));
        g.end_turn(300);
        assert_eq!((g.turn, g.round), (0, 2), "a new round");
        assert_eq!(g.phase, Phase::Place(3), "3 regions: one more camp");
    }

    #[test]
    fn a_tie_empties_the_land_and_losing_everything_ends_it() {
        let mut g = two(0);
        g.phase = Phase::March(3);
        g.camps[0] = 3;
        g.march(0, 0, 4, 0).expect("into empty land");
        g.owner[8] = Some(1);
        g.camps[8] = 1;
        g.camps[4] = 2;
        g.march(0, 4, 8, 0).expect("1 against 1");
        assert_eq!((g.owner[8], g.camps[8]), (None, 0));
        // Bob holds only his home; Ann takes it.
        g.owner[14] = Some(0);
        g.camps[14] = 9;
        g.march(0, 14, 15, 50).expect("takes Ember Coast");
        assert!(g.players[1].out);
        assert_eq!((g.phase, g.winner), (Phase::Over, Some(0)));
    }

    #[test]
    fn the_last_round_decides() {
        let mut g = two(0);
        g.rounds = 1;
        g.owner[1] = Some(1);
        g.end_turn(0);
        assert_eq!(g.phase, Phase::Place(2));
        g.end_turn(0);
        assert_eq!(
            (g.phase, g.winner),
            (Phase::Over, Some(1)),
            "Bob holds two regions"
        );
    }

    fn playing() -> (Pretend<Frontiers>, Visitor, Visitor, Member, Member) {
        let mut board = Pretend::<Frontiers>::start(&[
            ("rounds", "20"),
            ("days", "3"),
            ("letters", "yes"),
            ("prize", "50"),
        ])
        .expect("starts");
        let ann = board.member("Ann");
        let bob = board.member("Bob");
        let a = board.visit(&ann);
        let b = board.visit(&bob);
        board.open(&a, "").expect("opens");
        board.click(&a, "new2");
        assert!(board.screen(&a).expect("drawn").contains("Waiting for 1 more"));
        board.close(&a);
        board.open(&b, "").expect("opens");
        assert!(board.screen(&b).expect("drawn").contains("Join #1 by Ann"));
        board.click(&b, "join1");
        (board, a, b, ann, bob)
    }

    #[test]
    fn members_meet_in_the_lobby_and_take_turns() {
        let (mut board, a, b, ann, bob) = playing();
        assert!(board.screen(&b).expect("drawn").contains("Ann is placing camps"));
        assert!(
            board.notices().contains(&Notice::Member(
                ann.clone(),
                "Your turn in Frontiers game #1.".into()
            )),
            "{:?}",
            board.notices()
        );
        assert_eq!(board.letters().len(), 1, "Ann isn't watching: a letter");
        assert_eq!(board.value(&a, "my_turns"), Some(Value::Number(1)));
        assert_eq!(board.value(&b, "open_games"), Some(Value::Number(0)));
        board.open(&a, "1").expect("opens the game");
        board.click(&a, "r0");
        board.click(&a, "r0");
        board.click(&a, "r0");
        assert!(board.screen(&a).expect("drawn").contains("5 camps"));
        board.click(&a, "r5");
        assert!(
            board
                .screen(&a)
                .expect("drawn")
                .contains("Amber Fields is not next to Frostmere")
        );
        board.click(&a, "r1");
        assert!(
            board
                .screen(&a)
                .expect("drawn")
                .contains("Ann claimed Pine Hollow with 4.")
        );
        board.click(&a, "end");
        assert!(
            board.screen(&b).expect("drawn").contains("Your turn!"),
            "Bob sees it at once"
        );
        assert_eq!(board.letters().len(), 1, "Bob is watching: no letter");
        board.click(&b, "resign");
        board.click(&b, "resign!");
        assert!(board.screen(&a).expect("drawn").contains("You won!"));
        assert_eq!(board.credits(&ann), 50);
        assert_eq!(board.value(&a, "wins"), Some(Value::Number(1)));
        let _ = bob;
    }

    #[test]
    fn slow_turns_are_skipped_and_old_games_cleared() {
        let (mut board, a, _b, ann, bob) = playing();
        board.close(&a);
        let start = board.now();
        // Ann, Bob, Ann, Bob, Ann: her third skip puts her out.
        for step in 1..=5 {
            board.set_now(start + 4 * step * DAY);
            board.job("slow_turns").expect("runs");
        }
        let g = board.addon().board.games[&1].clone();
        assert_eq!((g.players[0].skips, g.players[1].skips), (3, 2));
        assert_eq!((g.phase, g.winner), (Phase::Over, Some(1)), "Ann missed three");
        assert_eq!(board.credits(&bob), 50);
        assert!(
            board.notices().contains(&Notice::Member(
                ann.clone(),
                "Frontiers game #1 is over: Bob won.".into()
            )),
            "{:?}",
            board.notices()
        );
        board.set_now(start + 40 * DAY);
        let said = board.job("slow_turns").expect("runs");
        assert!(said.contains("cleared 1"), "{said}");
        assert!(board.addon().board.games.is_empty());
    }
}
