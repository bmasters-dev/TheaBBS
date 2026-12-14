//! Ratios are kept as allowances for the period `ever` (D-72).

use thea_store::Store;

#[tokio::test]
async fn ratios_are_set_for_ever_only() {
    let dir = tempfile::tempdir().expect("dir");
    let s = Store::open(&dir.path().join("board.db")).await.expect("open");
    let t = s.create_template("r", "").await.expect("template");
    s.set_template_allowance(t.id, "ratio_bytes", "ever", Some(3))
        .await
        .expect("ever");
    let e = s
        .set_template_allowance(t.id, "ratio_files", "day", Some(3))
        .await
        .expect_err("a ratio per day");
    assert!(e.to_string().contains("ever"), "{e}");
    let ann = s.create_user("Ann", "a good password", false).await.expect("ann");
    s.apply_template(ann.id, t.id, thea_store::Apply::Absolute)
        .await
        .expect("apply");
    let all = s.allowances(ann.id).await.expect("allowances");
    let ratio = all.iter().find(|a| a.resource == "ratio_bytes").expect("listed");
    assert_eq!((ratio.period.as_str(), ratio.amount), ("ever", Some(3)));
    assert!(
        all.iter()
            .filter(|a| a.resource.starts_with("ratio"))
            .all(|a| a.period == "ever")
    );
}
