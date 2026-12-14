//! Credits (M6 step 6.3): a ledger that never goes below 0.

use thea_store::Store;
use thea_store::credits::{Paid, Source};
use thea_store::files::{FileStatus, NewFile};

async fn fresh() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("dir");
    let s = Store::open(&dir.path().join("board.db")).await.expect("open");
    (dir, s)
}

#[tokio::test]
async fn balances_change_only_by_the_ledger_and_never_go_below_zero() {
    let (_d, s) = fresh().await;
    let ann = s.create_user("Ann", "a good password", false).await.expect("ann");
    assert_eq!(s.balance(ann.id).await.expect("balance"), 0);

    let t = s.create_template("Rich", "").await.expect("template");
    s.set_template_start_balance(t.id, 100).await.expect("start");
    s.apply_template(ann.id, t.id, thea_store::Apply::Absolute)
        .await
        .expect("apply");
    assert_eq!(s.give_start_balance(ann.id).await.expect("start"), 100);
    assert_eq!(s.give_start_balance(ann.id).await.expect("again"), 0, "once only");

    assert_eq!(
        s.spend(ann.id, 150, Source::Purchase, "VIP")
            .await
            .expect("spend"),
        None
    );
    assert_eq!(s.balance(ann.id).await.expect("balance"), 100, "nothing written");
    assert_eq!(
        s.spend(ann.id, 30, Source::Purchase, "VIP").await.expect("spend"),
        Some(70)
    );
    assert_eq!(
        s.add_credits(ann.id, -500, Source::Grant, "oops")
            .await
            .expect("take"),
        0
    );
    assert_eq!(
        s.add_credits(ann.id, 60, Source::Grant, "prize")
            .await
            .expect("give"),
        60
    );

    let rows = s.ledger(ann.id, 0).await.expect("ledger");
    let amounts: Vec<i64> = rows.iter().map(|r| r.amount).collect();
    assert_eq!(amounts, [60, -70, -30, 100], "newest first");
    assert_eq!(rows[3].kind, "start");

    // Two calls spending at once: only one gets the credits.
    let (a, b) = tokio::join!(
        s.spend(ann.id, 40, Source::Purchase, "one"),
        s.spend(ann.id, 40, Source::Purchase, "two")
    );
    let got = [a.expect("a"), b.expect("b")];
    assert_eq!(got.iter().filter(|g| g.is_some()).count(), 1, "{got:?}");
    assert_eq!(s.balance(ann.id).await.expect("balance"), 20);
}

#[tokio::test]
async fn a_file_is_paid_for_once_and_its_uploader_gets_a_share() {
    let (_d, s) = fresh().await;
    let ann = s.create_user("Ann", "a good password", false).await.expect("ann");
    let pat = s.create_user("Pat", "a good password", false).await.expect("pat");
    s.add_credits(ann.id, 25, Source::Grant, "").await.expect("give");
    let conf = s.create_conference("main", "Main").await.expect("conference");
    let lib = s
        .create_library(conf.id, "files", "Files", "files", true)
        .await
        .expect("library");
    s.set_library_price(lib.id, 10).await.expect("price");
    let f = s
        .add_file(&NewFile {
            library: lib.id,
            name: "demo.zip",
            title: "",
            description: &[],
            description_text: "",
            size: 5,
            hash: [1; 32],
            file_date: 0,
            uploaded_by: Some(pat.id),
            status: FileStatus::Approved,
        })
        .await
        .expect("file");

    let paid = s
        .pay_for_file(ann.id, f.id, 10, 50, "demo.zip")
        .await
        .expect("pay");
    assert_eq!(
        paid,
        Paid::Now {
            price: 10,
            share: Some((pat.id, 5))
        }
    );
    assert_eq!(
        s.pay_for_file(ann.id, f.id, 10, 50, "demo.zip")
            .await
            .expect("again"),
        Paid::Before
    );
    assert!(s.paid_for(ann.id, f.id).await.expect("paid"));
    assert_eq!(s.balance(ann.id).await.expect("ann"), 15);
    assert_eq!(s.balance(pat.id).await.expect("pat"), 5);

    // Short: nothing changes. The uploader pays nobody for their own file.
    assert_eq!(
        s.pay_for_file(pat.id, f.id, 10, 50, "demo.zip")
            .await
            .expect("pat"),
        Paid::Short { balance: 5 }
    );
    s.add_credits(pat.id, 5, Source::Grant, "").await.expect("give");
    assert_eq!(
        s.pay_for_file(pat.id, f.id, 10, 50, "demo.zip")
            .await
            .expect("pat"),
        Paid::Now {
            price: 10,
            share: None
        }
    );
}
