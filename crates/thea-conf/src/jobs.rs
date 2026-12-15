//! The Scheduled jobs page's work (M6 step 6.6): the board's jobs, when
//! each runs next, how its last run went; turning one off, changing its
//! timetable, and running it now.

use crate::board::Board;
use thea_server::activity::Kind;
use thea_server::config::Config;
use thea_server::scheduler::{self, Described};
use thea_store::jobs::Timetable;

fn words(e: thea_store::StoreError) -> String {
    e.to_string()
}

/// One job, ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub title: String,
    pub about: String,
    /// An add-on's: only the running board runs it.
    pub addon: bool,
    pub enabled: bool,
    pub timetable: Timetable,
    /// "2026-12-17 03:10 CST", or "off".
    pub next: String,
    /// "2026-12-16 03:10 CST: Nothing to clear.", or "not run yet".
    pub last: String,
    pub last_ok: bool,
}

/// Every job: the board's own in the scheduler's order, then the
/// add-ons'.
pub fn list(board: &Board) -> Result<Vec<Listed>, String> {
    let config = board.config()?;
    board.run(async {
        let store = &board.store;
        scheduler::ensure(store, thea_store::now()).await;
        let tz = scheduler::board_time_zone(store).await;
        let states = store.jobs().await.map_err(words)?;
        Ok(scheduler::described(store, &config)
            .await
            .into_iter()
            .filter_map(|j| {
                let s = states.iter().find(|s| s.name == j.name)?;
                Some(Listed {
                    name: j.name,
                    title: j.title,
                    about: j.about,
                    addon: j.addon,
                    enabled: s.enabled,
                    timetable: s.timetable,
                    next: if s.enabled {
                        scheduler::when(scheduler::next_of(s, &tz), &tz)
                    } else {
                        "off".into()
                    },
                    last: match s.last_run {
                        Some(t) => format!(
                            "{}: {}",
                            scheduler::when(t, &tz),
                            thea_store::shortened(&s.last_text, 300)
                        ),
                        None => "not run yet".into(),
                    },
                    last_ok: s.last_ok,
                })
            })
            .collect())
    })
}

fn find(board: &Board, name: &str) -> Result<Described, String> {
    let config = board.config()?;
    board
        .run(scheduler::described(&board.store, &config))
        .into_iter()
        .find(|j| j.name == name)
        .ok_or_else(|| format!("there is no job called {name}"))
}

pub fn set_enabled(board: &Board, name: &str, on: bool) -> Result<String, String> {
    let title = find(board, name)?.title;
    board
        .run(board.store.set_job_enabled(name, on, thea_store::now()))
        .map_err(words)?;
    let state = if on { "on" } else { "off" };
    board.note(Kind::Setting, None, format!("the job {name} is {state}"));
    Ok(format!("{title}: {state}."))
}

pub fn set_timetable(board: &Board, name: &str, t: Timetable) -> Result<String, String> {
    let title = find(board, name)?.title;
    if !t.valid() {
        return Err("That is not a time the scheduler can keep.".into());
    }
    board
        .run(board.store.set_job_timetable(name, t, thea_store::now()))
        .map_err(words)?;
    board.note(Kind::Setting, None, format!("the job {name} runs {t}"));
    Ok(format!("{title}: {t}."))
}

/// A job to run now, off the window's thread.
#[derive(Debug, Clone)]
pub struct Run {
    pub config: Config,
    pub job: Described,
}

impl Run {
    pub fn new(board: &Board, name: &str) -> Result<Run, String> {
        Ok(Run {
            config: board.config()?,
            job: find(board, name)?,
        })
    }

    /// Runs it on its own connection to the database; says what it did.
    /// An add-on's job only the running board can run: this asks it to.
    pub fn run(self) -> Result<String, String> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        rt.block_on(async {
            let db = self.config.path(&self.config.paths.database);
            let store = thea_store::Store::open(&db).await.map_err(|e| e.to_string())?;
            let (job, now) = (&self.job, thea_store::now());
            let r = scheduler::ask_running(&store, &self.config, &job.name, now).await;
            store.close().await;
            r.map(|text| format!("{}: {text}", job.title))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_switch_retime_and_run() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::write(
            d.path().join("thea-server.toml"),
            thea_server::config::template("Castle BBS"),
        )
        .expect("write");
        let b = Board::open(d.path()).expect("open");
        let jobs = list(&b).expect("list");
        assert_eq!(jobs.len(), scheduler::JOBS.len());
        assert!(jobs.iter().all(|j| j.enabled && j.last == "not run yet"));

        set_enabled(&b, "records", false).expect("off");
        let t = Timetable::parse("weekly on Sunday at 04:00").expect("t");
        let said = set_timetable(&b, "attachments", t).expect("retime");
        assert_eq!(said, "Clear unsent attachments: weekly on Sunday at 04:00.");
        assert!(set_enabled(&b, "nothing", true).is_err());

        // Jobs run only inside the running board: refused while it's
        // stopped, asked of it while it runs (its lock held, as it would be).
        let refused = Run::new(&b, "records").expect("job").run().expect_err("stopped");
        assert!(refused.contains("isn't running"), "{refused}");
        let running = thea_server::lock::hold(d.path()).expect("lock");
        let said = Run::new(&b, "records").expect("job").run().expect("run");
        assert!(said.contains("Asked the board to run it"), "{said}");
        drop(running);
        let jobs = list(&b).expect("list");
        let records = jobs.iter().find(|j| j.name == "records").expect("records");
        assert!(!records.enabled);
        assert_eq!(records.next, "off");
        let attachments = jobs.iter().find(|j| j.name == "attachments").expect("a");
        assert_eq!(attachments.timetable, t);
    }
}
