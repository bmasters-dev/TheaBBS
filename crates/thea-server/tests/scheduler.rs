//! The scheduler (M6 step 6.6). Done when a test with a fast clock sees
//! the nightly jobs run once each: this one walks a day in ten-minute
//! steps, in the board's time zone, and looks at what each job did.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use thea_server::config::Config;
use thea_server::scheduler::{self, JOBS};
use thea_store::Store;
use thea_store::activity::{Filter, Kind};

fn at(s: &str) -> i64 {
    s.parse::<jiff::Timestamp>().expect("time").as_second()
}

async fn board(d: &Path) -> (Config, Store) {
    fs::write(d.join("thea-server.toml"), "[board]\nname = \"Test Board\"\n").expect("toml");
    let config = Config::load(&d.join("thea-server.toml")).expect("config");
    let store = Store::open(&config.path(&config.paths.database))
        .await
        .expect("open");
    store
        .set_setting(thea_server::facts::TIME_ZONE, "\"America/Chicago\"")
        .await
        .expect("zone");
    (config, store)
}

/// Ticks from `from` to `to` every ten minutes; counts the runs.
async fn walk(store: &Store, config: &Config, from: i64, to: i64) -> BTreeMap<&'static str, u32> {
    let mut runs = BTreeMap::new();
    let mut t = from;
    while t <= to {
        for (name, r) in scheduler::tick(store, config, t).await {
            assert!(r.is_ok(), "{name}: {r:?}");
            *runs.entry(name).or_insert(0) += 1;
        }
        t += 600;
    }
    runs
}

#[tokio::test]
async fn a_day_on_a_fast_clock_runs_each_nightly_job_once() {
    let dir = tempfile::tempdir().expect("dir");
    let (config, store) = board(dir.path()).await;
    // Noon in Chicago: the board starts; nothing is due yet.
    let noon = at("2026-12-16T18:00:00Z");
    assert!(scheduler::tick(&store, &config, noon).await.is_empty());

    // Something for each job to find.
    let ann = store
        .create_user("Ann", "a good password", false)
        .await
        .expect("ann");
    let long_ago = noon - 200 * 86_400;
    for minute in 0..3 {
        store
            .add_time(ann.id, long_ago + minute * 60, 60)
            .await
            .expect("time");
    }
    store
        .create_template("Lapsed", "after the end date")
        .await
        .expect("template");
    store
        .set_setting(thea_server::session::EXPIRED, "\"Lapsed\"")
        .await
        .expect("setting");
    let bob = store
        .create_user("Bob", "another good password", false)
        .await
        .expect("bob");
    store
        .set_expires(bob.id, Some(noon + 3600))
        .await
        .expect("end date");
    let attachments = config.path(&config.paths.attachments);
    fs::create_dir_all(&attachments).expect("attachments");
    // A sealed file no letter names, older than a day by the fast clock.
    let stray = attachments.join("ab".repeat(32));
    fs::write(&stray, "sealed").expect("stray");
    // Dated by the fast clock, not the real one, which reached this test's day.
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs((noon - 2 * 86_400) as u64);
    fs::File::options()
        .write(true)
        .open(&stray)
        .and_then(|f| f.set_modified(old))
        .expect("date the stray");

    let runs = walk(&store, &config, noon, noon + 86_400).await;
    let expected: BTreeMap<&str, u32> = JOBS.iter().map(|j| (j.name, 1)).collect();
    assert_eq!(runs, expected, "each job once in a day");

    // What they did.
    let bob = store.user(bob.id).await.expect("read").expect("bob");
    assert_eq!(bob.template.as_deref(), Some("Lapsed"));
    assert_eq!(bob.expires_at, None);
    assert_eq!(store.time_used_since(ann.id, 0).await.expect("used"), 180);
    assert!(!stray.exists(), "the stray attachment is gone");
    let states = store.jobs().await.expect("jobs");
    assert_eq!(states.len(), JOBS.len());
    for s in &states {
        assert!(s.last_ok, "{}: {}", s.name, s.last_text);
        let ran = s.last_run.expect("ran");
        assert!(ran > noon && ran <= noon + 86_400, "{}", s.name);
    }
    let fold = states.iter().find(|s| s.name == "time-records").expect("fold");
    assert_eq!(fold.last_text, "Folded 2 old minute records into days.");
    let ends = states.iter().find(|s| s.name == "end-dates").expect("ends");
    assert_eq!(ends.last_text, "Moved Bob to Lapsed.");
    let logged = store
        .activity(&Filter {
            kind: Some(Kind::Job),
            ..Filter::default()
        })
        .await
        .expect("log");
    assert_eq!(logged.len(), JOBS.len());

    // A job turned off stays off; one run by hand runs all the same.
    assert!(
        store
            .set_job_enabled("records", false, noon + 86_400)
            .await
            .expect("off")
    );
    let runs = walk(&store, &config, noon + 86_400 + 600, noon + 2 * 86_400).await;
    assert!(!runs.contains_key("records"));
    assert_eq!(runs.len(), JOBS.len() - 1);
    let said = scheduler::run_job(&store, &config, "records", noon + 2 * 86_400)
        .await
        .expect("run");
    assert!(
        said.starts_with("Nothing") || said.starts_with("Deleted"),
        "{said}"
    );
    assert!(
        scheduler::run_job(&store, &config, "nothing", noon)
            .await
            .is_err(),
        "no such job"
    );
}

#[tokio::test]
async fn a_job_missed_while_the_board_was_stopped_runs_once_on_starting() {
    let dir = tempfile::tempdir().expect("dir");
    let (config, store) = board(dir.path()).await;
    let start = at("2026-12-16T18:00:00Z");
    scheduler::ensure(&store, start).await;
    // A week later, all at once: each job runs once, not seven times.
    let later = start + 7 * 86_400;
    let ran = scheduler::tick(&store, &config, later).await;
    assert_eq!(ran.len(), JOBS.len());
    assert!(scheduler::tick(&store, &config, later + 60).await.is_empty());
}

#[tokio::test]
async fn a_changed_timetable_counts_from_the_change() {
    use thea_store::jobs::{Every, Timetable};
    let dir = tempfile::tempdir().expect("dir");
    let (config, store) = board(dir.path()).await;
    let start = at("2026-12-14T06:00:00Z");
    scheduler::ensure(&store, start).await;
    // Every job runs by the next day; then, mid-morning, one goes hourly.
    let next_day = start + 86_400;
    assert_eq!(scheduler::tick(&store, &config, next_day).await.len(), JOBS.len());
    let change = next_day + 9_000;
    let hourly = Timetable {
        every: Every::Hour,
        minute: 44,
        day: 0,
    };
    assert!(
        store
            .set_job_timetable("time-records", hourly, change)
            .await
            .expect("set")
    );
    let s = store.job("time-records").await.expect("db").expect("job");
    let tz = scheduler::board_time_zone(&store).await;
    let next = scheduler::next_of(&s, &tz);
    assert!(
        next > change && next <= change + 3_600,
        "next {next}, changed at {change}"
    );
    let ran = scheduler::tick(&store, &config, change + 1).await;
    assert!(
        !ran.iter().any(|(n, _)| *n == "time-records"),
        "it does not run at once: {ran:?}"
    );

    // Turned off for days and on again: it does not run the moment it is on.
    assert!(
        store
            .set_job_enabled("records", false, change)
            .await
            .expect("off")
    );
    let back = change + 5 * 86_400;
    assert!(store.set_job_enabled("records", true, back).await.expect("on"));
    let ran = scheduler::tick(&store, &config, back + 1).await;
    assert!(!ran.iter().any(|(n, _)| *n == "records"), "{ran:?}");
}
