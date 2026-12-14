//! Time on the board (M6 step 6.2): each period starts afresh at its own
//! boundary in the board's time zone.

use thea_server::facts::period_starts;
use thea_store::Store;

#[tokio::test]
async fn each_period_resets_at_its_start() {
    let dir = tempfile::tempdir().expect("dir");
    let s = Store::open(&dir.path().join("board.db")).await.expect("open");
    let ann = s.create_user("Ann", "a good password", false).await.expect("ann");
    let at = |t: &str| t.parse::<jiff::Timestamp>().expect("time").as_second();
    let tz = jiff::tz::TimeZone::get("America/Chicago").expect("zone");
    // Wednesday 2026-12-16, 10:30 in Chicago; this call began at 10:00.
    let now = at("2026-12-16T16:30:00Z");
    let [call, day, week, month, ever] = period_starts(now, &tz, at("2026-12-16T16:00:00Z"));

    for (when, minutes) in [
        ("2026-11-30T12:00:00Z", 1),  // last month
        ("2026-12-12T12:00:00Z", 2),  // Saturday: last week
        ("2026-12-15T12:00:00Z", 4),  // yesterday
        ("2026-12-16T05:59:00Z", 8),  // 23:59 yesterday, in Chicago
        ("2026-12-16T06:00:00Z", 16), // midnight in Chicago: today
        ("2026-12-16T16:10:00Z", 32), // this call
    ] {
        s.add_time(ann.id, at(when), minutes * 60).await.expect("add");
    }
    let mins = |since| {
        let s = &s;
        async move { s.time_used_since(ann.id, since).await.expect("used") / 60 }
    };
    assert_eq!(mins(call).await, 32);
    assert_eq!(mins(day).await, 16 + 32);
    assert_eq!(mins(week).await, 4 + 8 + 16 + 32);
    assert_eq!(mins(month).await, 2 + 4 + 8 + 16 + 32);
    assert_eq!(mins(ever).await, 63);

    // Folding the old minutes into days keeps every total that spans
    // them: the two rows of 16 December (UTC) become one.
    assert_eq!(s.fold_time(call).await.expect("fold"), 1);
    assert_eq!(mins(ever).await, 63);
    assert_eq!(mins(month).await, 2 + 4 + 8 + 16 + 32);
    assert_eq!(s.fold_time(call).await.expect("again"), 0);
}
