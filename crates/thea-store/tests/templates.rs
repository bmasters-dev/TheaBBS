//! Flags, templates and allowances (docs/data-model.md §3.4).

use thea_store::{Apply, FlagDefinition, Store, check_flag};

async fn fresh() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = Store::open(&dir.path().join("board.db")).await.expect("open");
    (dir, store)
}

fn amount(s: &[thea_store::Allowance], r: &str, p: &str) -> Option<i64> {
    s.iter()
        .find(|a| a.resource == r && a.period == p)
        .expect("listed")
        .amount
}

#[tokio::test]
async fn flags_come_from_the_user_their_template_and_everyone() {
    let (_dir, s) = fresh().await;
    let ann = s
        .create_user("Ann", "another good one", false)
        .await
        .expect("ann");
    let v0 = s.accounts_version().await.expect("version");

    assert!(s.add_flag(ann.id, "Games").await.expect("add"));
    assert!(
        !s.add_flag(ann.id, "GAMES").await.expect("again"),
        "case is ignored"
    );
    assert!(
        s.accounts_version().await.expect("version") > v0,
        "a change is announced"
    );

    let t = s.create_template("Members", "").await.expect("template");
    s.set_template_flags(t.id, &["chat", "Members"])
        .await
        .expect("flags");
    s.apply_template(ann.id, t.id, Apply::Minimum)
        .await
        .expect("apply");
    s.define_flag(&FlagDefinition {
        name: "Everyone".into(),
        description: "all members".into(),
        granted_to_all: true,
        screen_settable: false,
    })
    .await
    .expect("define");

    let u = s.user(ann.id).await.expect("db").expect("ann");
    assert_eq!(u.flags, ["chat", "everyone", "games", "members"]);
    assert!(!u.sysop);
    // Minimum copies the template's flags as her own.
    assert_eq!(
        s.own_flags(ann.id).await.expect("own"),
        ["chat", "games", "members"]
    );

    // A flag from the template cannot be taken away on its own.
    s.apply_template(ann.id, t.id, Apply::Absolute)
        .await
        .expect("absolute");
    assert_eq!(s.own_flags(ann.id).await.expect("own"), Vec::<String>::new());
    assert!(!s.remove_flag(ann.id, "chat").await.expect("remove"));
    let u = s.user(ann.id).await.expect("db").expect("ann");
    assert_eq!(u.flags, ["chat", "everyone", "members"]);
    assert_eq!(u.template.as_deref(), Some("Members"));

    for bad in ["", "1st", "two words", "and", "a".repeat(33).as_str()] {
        assert!(check_flag(bad).is_err(), "{bad:?}");
    }
    assert_eq!(check_flag(" Admin ").expect("ok"), "admin");
}

#[tokio::test]
async fn templates_apply_absolutely_or_as_a_minimum() {
    let (_dir, s) = fresh().await;
    let ann = s
        .create_user("Ann", "another good one", false)
        .await
        .expect("ann");
    let basic = s.create_template("basic", "new members").await.expect("basic");
    s.set_template_allowance(basic.id, "minutes", "day", Some(60))
        .await
        .expect("allow");
    s.set_template_allowance(basic.id, "download_files", "day", Some(10))
        .await
        .expect("allow");
    s.set_template_flags(basic.id, &["basic"]).await.expect("flags");
    let vip = s.create_template("VIP", "paid").await.expect("vip");
    s.set_template_allowance(vip.id, "minutes", "day", Some(120))
        .await
        .expect("allow");
    s.set_template_allowance(vip.id, "download_files", "day", Some(5))
        .await
        .expect("allow");
    s.set_template_allowance(vip.id, "download_bytes", "day", None)
        .await
        .expect("allow");
    s.set_template_flags(vip.id, &["vip"]).await.expect("flags");
    assert!(
        s.create_template("vip", "").await.is_err(),
        "names are unique, case ignored"
    );

    // Absolute: exactly the template.
    s.add_flag(ann.id, "games").await.expect("flag");
    s.apply_template(ann.id, basic.id, Apply::Absolute)
        .await
        .expect("apply");
    let a = s.allowances(ann.id).await.expect("allowances");
    assert_eq!(
        a.len(),
        29,
        "five resources, five periods, and four ratios for ever"
    );
    assert_eq!(amount(&a, "minutes", "day"), Some(60));
    assert_eq!(amount(&a, "download_files", "day"), Some(10));
    assert_eq!(amount(&a, "minutes", "week"), None, "unset is unlimited");
    assert_eq!(s.user(ann.id).await.expect("db").expect("ann").flags, ["basic"]);

    // Minimum: only what is better, and the flags are added.
    s.apply_template(ann.id, vip.id, Apply::Minimum)
        .await
        .expect("apply");
    let a = s.allowances(ann.id).await.expect("allowances");
    assert_eq!(amount(&a, "minutes", "day"), Some(120), "more minutes");
    assert_eq!(amount(&a, "download_files", "day"), Some(10), "10 beats 5: kept");
    let u = s.user(ann.id).await.expect("db").expect("ann");
    assert_eq!(u.template.as_deref(), Some("basic"), "the template stays");
    assert_eq!(u.flags, ["basic", "vip"]);
    assert_eq!(
        amount(&a, "minutes", "week"),
        None,
        "still unlimited: the template sets no limit"
    );

    // Changing the template changes everyone on it, except overrides.
    s.set_template_allowance(basic.id, "download_files", "day", Some(3))
        .await
        .expect("allow");
    let a = s.allowances(ann.id).await.expect("allowances");
    assert_eq!(amount(&a, "download_files", "day"), Some(3));
    assert_eq!(amount(&a, "minutes", "day"), Some(120));

    assert!(
        s.set_template_allowance(basic.id, "hours", "day", Some(1))
            .await
            .is_err()
    );
    let all = s.templates().await.expect("list");
    assert_eq!(
        all.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        ["basic", "VIP"]
    );
    // A template with no limits at all is better than every limit she has
    // (the starter board's `new user` over `restricted`).
    let open = s.create_template("open", "").await.expect("open");
    s.apply_template(ann.id, open.id, Apply::Minimum)
        .await
        .expect("apply");
    let a = s.allowances(ann.id).await.expect("allowances");
    assert_eq!(amount(&a, "minutes", "day"), None, "no limit beats 120");
    assert_eq!(amount(&a, "download_files", "day"), None);
}

#[tokio::test]
async fn profile_fields() {
    let (_dir, s) = fresh().await;
    let ann = s
        .create_user("Ann", "another good one", false)
        .await
        .expect("ann");
    s.set_user_field(ann.id, "Town", "Leeds").await.expect("set");
    s.set_user_field(ann.id, "pet", "cat").await.expect("set");
    s.set_user_field(ann.id, "pet", "").await.expect("clear");
    assert_eq!(
        s.user_fields(ann.id).await.expect("fields"),
        [("town".to_string(), "Leeds".to_string())]
    );
    assert!(s.set_user_field(ann.id, "a b", "x").await.is_err());
}

#[tokio::test]
async fn changing_a_field_clears_only_the_answers_that_no_longer_fit() {
    use thea_store::profile::{Kind, ProfileField, ShownTo};
    let (_dir, s) = fresh().await;
    let mut f = ProfileField {
        key: "nickname".into(),
        label: "Nickname".into(),
        kind: Kind::Text,
        choices: Vec::new(),
        help: String::new(),
        shown_to: ShownTo::Members,
    };
    s.add_profile_field(&f).await.expect("add");
    let ann = s
        .create_user("Ann", "another good one", false)
        .await
        .expect("ann");
    let dot = s
        .create_user("Dot", "another good one", false)
        .await
        .expect("dot");
    let say = |v: &str| vec![("nickname".to_string(), v.to_string())];
    s.set_profile_values(ann.id, &say("42")).await.expect("ann");
    s.set_profile_values(dot.id, &say("Dotty the quokka fan"))
        .await
        .expect("dot");

    f.kind = Kind::Number;
    assert_eq!(s.unfit_answers(&f).await.expect("count"), 1);
    assert_eq!(s.update_profile_field(&f).await.expect("change"), 1);
    let left = s.field_values(&["nickname".into()]).await.expect("values");
    assert_eq!(left, [(ann.id, "nickname".to_string(), "42".to_string())]);

    // A choice taken off the list goes; the rest are kept, made tidy.
    f.kind = Kind::Choice;
    f.choices = vec!["Harbor".into(), "Hill".into()];
    assert_eq!(
        s.update_profile_field(&f).await.expect("choices"),
        1,
        "42 is no choice"
    );
    s.set_profile_values(ann.id, &say("hill")).await.expect("ann");
    s.set_profile_values(dot.id, &say("harbor")).await.expect("dot");
    f.choices = vec!["harbor".into(), "Valley".into()];
    assert_eq!(s.unfit_answers(&f).await.expect("count"), 1);
    assert_eq!(s.update_profile_field(&f).await.expect("choices"), 1);
    let left = s.field_values(&["nickname".into()]).await.expect("values");
    assert_eq!(left, [(dot.id, "nickname".to_string(), "harbor".to_string())]);
}

#[tokio::test]
async fn invitations_and_approval() {
    let (_dir, s) = fresh().await;
    let ann = s.create_user("Ann", "another good one", true).await.expect("ann");
    let once = s.create_invite(1, Some(7), Some(ann.id)).await.expect("invite");
    assert_eq!(once.len(), 14, "{once}");
    assert!(
        s.use_invite(&once.to_lowercase().replace('-', " "))
            .await
            .expect("use")
    );
    assert!(!s.use_invite(&once).await.expect("again"), "used up");
    let twice = s.create_invite(2, None, None).await.expect("invite");
    assert!(s.use_invite(&twice).await.expect("1"));
    let list = s.invites().await.expect("list");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].uses_left, 1);
    let revoked = list[0].id;
    assert!(s.revoke_invite(revoked).await.expect("revoke"));
    assert!(!s.use_invite(&twice).await.expect("revoked"));
    assert!(!s.revoke_invite(revoked).await.expect("twice"), "once is enough");
    // A number once seen is never given again, even after the clean-up.
    s.create_invite(1, None, None).await.expect("next");
    let next = s.invites().await.expect("list")[0].id;
    assert!(next > revoked, "{next} after {revoked}");
    assert!(s.revoke_invite(next).await.expect("revoke"));
    s.clear_expired(thea_store::now(), 0).await.expect("clean");
    s.create_invite(1, None, None).await.expect("after");
    let after = s.invites().await.expect("list")[0].id;
    assert!(after > next, "{after} after {next}");
    assert!(s.revoke_invite(after).await.expect("revoke"));
    assert!(!s.use_invite("NOPE-NOPE-NOPE").await.expect("unknown"));
    assert!(s.create_invite(0, None, None).await.is_err());

    let bob = s
        .create_user("Bob", "another good one", false)
        .await
        .expect("bob");
    assert!(bob.approved);
    s.set_awaiting_approval(bob.id, true).await.expect("wait");
    assert!(!s.user(bob.id).await.expect("db").expect("bob").approved);
    assert_eq!(s.awaiting_approval().await.expect("list"), ["Bob"]);
    s.set_awaiting_approval(bob.id, false).await.expect("approve");
    assert!(s.awaiting_approval().await.expect("list").is_empty());
    s.set_real_name(bob.id, Some("  Bob Jones ")).await.expect("name");
    assert_eq!(
        s.user(bob.id)
            .await
            .expect("db")
            .expect("bob")
            .real_name
            .as_deref(),
        Some("Bob Jones")
    );
}

#[tokio::test]
async fn screens_can_never_hand_out_the_sysop_flag() {
    let (_dir, s) = fresh().await;
    let def = |everyone, settable| FlagDefinition {
        name: "Sysop".into(),
        description: "runs the board".into(),
        granted_to_all: everyone,
        screen_settable: settable,
    };
    assert!(s.define_flag(&def(true, false)).await.is_err(), "everyone's");
    assert!(s.define_flag(&def(false, true)).await.is_err(), "screen-settable");
    s.define_flag(&def(false, false)).await.expect("plain is fine");

    let staff = s.create_template("Staff", "").await.expect("staff");
    s.set_template_flags(staff.id, &["sysop"]).await.expect("flags");
    assert!(
        s.set_template_screen_applicable(staff.id, true).await.is_err(),
        "screens may not apply a template giving admin"
    );
    s.set_template_screen_applicable(staff.id, false)
        .await
        .expect("off is always fine");

    let vip = s.create_template("VIP", "").await.expect("vip");
    s.set_template_screen_applicable(vip.id, true).await.expect("on");
    assert!(
        s.set_template_flags(vip.id, &["vip", "SYSOP"]).await.is_err(),
        "nor may a screen-applicable template start giving it"
    );
    s.set_template_flags(vip.id, &["vip"]).await.expect("vip alone");
}

#[tokio::test]
async fn the_last_sysop_keeps_the_flag_whichever_way_it_is_taken() {
    let (_dir, s) = fresh().await;
    let sam = s.create_user("Sam", "another good one", true).await.expect("sam");
    let no_sysop = |r: Result<_, thea_store::StoreError>| {
        assert!(r.is_err_and(|e| e.to_string().contains("no admin")), "refused")
    };
    no_sysop(s.remove_flag(sam.id, "sysop").await.map(|_| ()));
    let plain = s.create_template("plain", "").await.expect("template");
    no_sysop(s.apply_template(sam.id, plain.id, Apply::Absolute).await);
    no_sysop(s.set_awaiting_approval(sam.id, true).await);
    let staff = s.create_template("staff", "").await.expect("template");
    s.set_template_flags(staff.id, &["sysop"]).await.expect("flags");
    s.apply_template(sam.id, staff.id, Apply::Absolute)
        .await
        .expect("admin through the template now");
    no_sysop(s.set_template_flags(staff.id, &["helper"]).await);
    assert!(
        s.flags_of(sam.id)
            .await
            .expect("flags")
            .contains(&"admin".to_string())
    );

    // With a second sysop, either may step down.
    let ann = s.create_user("Ann", "another good one", true).await.expect("ann");
    s.set_template_flags(staff.id, &["helper"])
        .await
        .expect("now it may");
    assert!(
        !s.flags_of(sam.id)
            .await
            .expect("flags")
            .contains(&"admin".to_string())
    );
    assert!(
        s.remove_flag(ann.id, "sysop").await.is_err(),
        "Ann is the last one now"
    );
}
