//! The screen reader check and the Tab order (plan-m10.md 10.9, D-95): a
//! window listing what a screen reader would miss (publishing waits until
//! nothing is) and text hard to read, each jumping to its item; and a mode
//! showing the Tab order as numbers, set by clicking the items in turn.

use gtk::prelude::*;
use gtk4 as gtk;

use gtk::gio;
use thea_build::access::{self, LEAST_CONTRAST, Need};
use thea_build::geom;
use thea_build::tree::{self, ItemPath};
use thea_screen::types::Item;

use super::{App, Shared, Ui, refresh, say, show_selection, sync_item_list};

/// What a screen reader would miss on the open screen.
pub fn needs(app: &Shared) -> Vec<Need> {
    app.borrow()
        .doc
        .as_ref()
        .map(|d| access::missing(&d.screen))
        .unwrap_or_default()
}

/// Puts the check's and the Tab order's actions on the window.
pub fn install(app: &Shared, ui: &Ui) {
    {
        let a = gio::SimpleAction::new("access-check", None);
        let (app, ui2) = (app.clone(), ui.clone());
        a.connect_activate(move |_, _| show(&app, &ui2));
        ui.window.add_action(&a);
    }
    {
        let a = gio::SimpleAction::new_stateful("tab-order", None, &false.to_variant());
        let (app, ui2) = (app.clone(), ui.clone());
        a.connect_activate(move |act, _| {
            let on = !act.state().and_then(|s| s.get::<bool>()).unwrap_or(false);
            tab_mode(&app, &ui2, on);
            act.set_state(&app.borrow().tab_mode.is_some().to_variant());
        });
        ui.window.add_action(&a);
    }
    {
        let a = gio::SimpleAction::new("tab-clear", None);
        let (app, ui2) = (app.clone(), ui.clone());
        a.connect_activate(move |_, _| {
            let changed = {
                let mut a = app.borrow_mut();
                let Some(doc) = a.doc.as_mut() else { return };
                let c = doc.change("Clear the Tab order", access::clear_tab_order);
                if c {
                    a.generation += 1;
                }
                c
            };
            refresh(&app, &ui2);
            ui2.canvas.queue_draw();
            say(
                &ui2,
                Ok(if changed {
                    "Tab now goes through the buttons and fields in list order.".into()
                } else {
                    "Nothing had a place in the Tab order.".into()
                }),
            );
        });
        ui.window.add_action(&a);
    }
}

/// Turns the Tab order mode on or off.
fn tab_mode(app: &Shared, ui: &Ui, on: bool) {
    if on && app.borrow().doc.is_none() {
        return say(ui, Err("Open a screen first.".into()));
    }
    if on && ui.try_it.is_active() {
        ui.try_it.set_active(false);
    }
    app.borrow_mut().tab_mode = on.then_some(0);
    ui.canvas.queue_draw();
    if on {
        ui.canvas.grab_focus();
        say(
            ui,
            Ok("Tab order: click the buttons and fields in the order Tab should go. Those you don't click come after, in list order. Esc when done.".into()),
        );
    } else {
        say(ui, Ok("Back to building.".into()));
    }
}

/// Ends the Tab order mode, if it is on (Esc).
pub fn stop_tab_order(app: &Shared, ui: &Ui) -> bool {
    if app.borrow().tab_mode.is_none() {
        return false;
    }
    super::canvas::act(ui, "tab-order");
    true
}

/// In the Tab order mode, a click on the canvas gives the next place to
/// the button or field under it, before the canvas's own gestures see it.
pub fn connect(app: &Shared, ui: &Ui) {
    let click = gtk::GestureClick::builder()
        .button(gtk::gdk::BUTTON_PRIMARY)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    let (app, ui2) = (app.clone(), ui.clone());
    click.connect_pressed(move |g, _, x, y| {
        if app.borrow().tab_mode.is_none() {
            g.set_state(gtk::EventSequenceState::Denied);
            return;
        }
        g.set_state(gtk::EventSequenceState::Claimed);
        place(&app, &ui2, x, y);
    });
    ui.canvas.add_controller(click);
}

fn place(app: &Shared, ui: &Ui, x: f64, y: f64) {
    let said = {
        let mut a = app.borrow_mut();
        let at = super::canvas::to_canvas(&a, ui, x, y);
        let faded = a.faded;
        let Some(doc) = a.doc.as_ref() else { return };
        let not_control = |p: &ItemPath| {
            !matches!(
                tree::item(&doc.screen, p),
                Some(Item::Button { .. } | Item::Field { .. })
            ) || doc.hidden(p)
        };
        let Some(path) = geom::pick(&doc.screen, &a.samples, at, faded, &not_control) else {
            drop(a);
            return say(ui, Ok("Click a button or a field. (Esc when done.)".into()));
        };
        let title = tree::item(&doc.screen, &path)
            .map(tree::title)
            .unwrap_or_default();
        let n = a.tab_mode.unwrap_or(0) + 1;
        let Some(doc) = a.doc.as_mut() else { return };
        // The first click starts the order afresh; each is joined to the
        // one step undo takes back.
        doc.change_joining("Set the Tab order", "tab-order", |s| {
            if n == 1 {
                access::clear_tab_order(s);
            }
            access::set_tab(s, &path, n);
        });
        a.tab_mode = Some(n);
        a.generation += 1;
        format!("{title} is number {n} in the Tab order.")
    };
    refresh(app, ui);
    ui.canvas.queue_draw();
    say(ui, Ok(said));
}

/// The Tab order as numbers in circles on each button and field shown.
pub fn draw_tab_order(a: &App, cr: &gtk::cairo::Context, s: f64) {
    let Some(doc) = &a.doc else { return };
    for (i, path) in access::tab_order(&doc.screen).iter().enumerate() {
        // One hidden with the eye keeps its number: members tab to it.
        if !a.faded && !tree::shows(&doc.screen, path, &a.samples) {
            continue;
        }
        let Some(r) = tree::item(&doc.screen, path).and_then(geom::bounds) else {
            continue;
        };
        let (x, y, _, _) = super::canvas::to_px(r, s);
        let (cx, cy, rad) = (x + 2.0, y + 2.0, 13.0);
        // Numbered by a place of their own: filled; in list order: hollow.
        let placed = matches!(
            tree::item(&doc.screen, path),
            Some(Item::Button { tab: Some(_), .. } | Item::Field { tab: Some(_), .. })
        );
        // A path of its own: no line from where the last number ended.
        cr.new_path();
        cr.arc(cx, cy, rad, 0.0, std::f64::consts::TAU);
        if placed {
            cr.set_source_rgba(0.85, 0.2, 0.55, 0.95);
        } else {
            cr.set_source_rgba(0.25, 0.25, 0.3, 0.9);
        }
        let _ = cr.fill_preserve();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
        cr.set_line_width(1.5);
        let _ = cr.stroke();
        let text = (i + 1).to_string();
        cr.select_font_face(
            "Sans",
            gtk::cairo::FontSlant::Normal,
            gtk::cairo::FontWeight::Bold,
        );
        cr.set_font_size(13.0);
        if let Ok(ext) = cr.text_extents(&text) {
            cr.move_to(
                cx - ext.width() / 2.0 - ext.x_bearing(),
                cy - ext.height() / 2.0 - ext.y_bearing(),
            );
            let _ = cr.show_text(&text);
        }
    }
}

/// Text hard to read against what is drawn under it, for the viewer
/// chosen: (item, words).
fn hard_to_read(app: &Shared) -> Vec<(ItemPath, String)> {
    let mut a = app.borrow_mut();
    let Some(doc) = a.doc.as_ref() else {
        return Vec::new();
    };
    let texts: Vec<(
        ItemPath,
        thea_screen::types::Rect,
        thea_screen::color::Rgba,
        String,
    )> = tree::paths(&doc.screen)
        .into_iter()
        .filter(|p| !doc.hidden(p) && tree::shows(&doc.screen, p, &a.samples))
        .filter_map(|p| match tree::item(&doc.screen, &p)? {
            Item::Text { rect, color, .. } => {
                let c = thea_screen::color::parse_color(color)?;
                let title = tree::title(tree::item(&doc.screen, &p)?);
                Some((p.clone(), *rect, c, title))
            }
            _ => None,
        })
        .collect();
    if texts.is_empty() {
        return Vec::new();
    }
    // The screen without its text: what each text is read against.
    let all_text: Vec<ItemPath> = tree::paths(&doc.screen)
        .into_iter()
        .filter(|p| matches!(tree::item(&doc.screen, p), Some(Item::Text { .. })))
        .collect();
    let under = tree::without(&doc.screen, &all_text);
    let (cw, ch) = doc.screen.canvas();
    let k = (640.0 / f64::from(cw.max(1))).min(1.0);
    let size = (
        ((f64::from(cw) * k) as u32).max(1),
        ((f64::from(ch) * k) as u32).max(1),
    );
    let pkg = std::sync::Arc::new(thea_screen::package::Package {
        source: String::new(),
        screen: under,
        assets: doc.assets.clone(),
        builder: None,
    });
    let name = doc.name.clone();
    let r = thea_screen::resolve::resolve(&name, &pkg, &a.samples, &a.folder);
    let a = &mut *a;
    let Some(frame) = a
        .renderer
        .render(&r.screen, &r.assets, size, &thea_render::UiState::default())
    else {
        return Vec::new();
    };
    let pm = &frame.pixmap;
    let mut out = Vec::new();
    for (path, rect, color, title) in texts {
        let r = geom::normal(rect);
        let (x0, y0) = (f64::from(r.0) * k, f64::from(r.1) * k);
        let (w, h) = (f64::from(r.2) * k, f64::from(r.3) * k);
        // A grid of points over the text's box, averaged.
        let (mut sum, mut n) = (0.0, 0);
        for i in 0..12 {
            for j in 0..4 {
                let px = x0 + w * (f64::from(i) + 0.5) / 12.0;
                let py = y0 + h * (f64::from(j) + 0.5) / 4.0;
                if px < 0.0 || py < 0.0 {
                    continue;
                }
                if let Some(c) = pm.pixel(px as u32, py as u32) {
                    let c = c.demultiply();
                    sum += access::luminance(thea_screen::color::Rgba(c.red(), c.green(), c.blue(), 255));
                    n += 1;
                }
            }
        }
        if n == 0 {
            continue;
        }
        let ratio = access::ratio(access::luminance(color), sum / f64::from(n));
        if ratio < LEAST_CONTRAST {
            out.push((
                path,
                format!("{title} is hard to read: its contrast with what's under it is {ratio:.1} to 1 ({LEAST_CONTRAST:.0} is the least)"),
            ));
        }
    }
    out
}

/// Selects `path` on the canvas and in the list.
fn jump(app: &Shared, ui: &Ui, path: &ItemPath) {
    {
        let mut a = app.borrow_mut();
        a.selection = vec![path.clone()];
        a.boxsel = None;
    }
    sync_item_list(app, ui);
    show_selection(app, ui);
    ui.canvas.queue_draw();
}

/// The screen reader check window, for the open screen.
pub fn show(app: &Shared, ui: &Ui) {
    if app.borrow().doc.is_none() {
        return say(ui, Err("Open a screen first.".into()));
    }
    let open = app.borrow().checker.clone();
    let window = match open {
        Some(w) => w,
        None => {
            let w = gtk::Window::builder()
                .transient_for(&ui.window)
                .default_width(600)
                .default_height(440)
                .build();
            let app2 = app.clone();
            w.connect_close_request(move |_| {
                if let Ok(mut a) = app2.try_borrow_mut() {
                    a.checker = None;
                }
                gtk::glib::Propagation::Proceed
            });
            app.borrow_mut().checker = Some(w.clone());
            w
        }
    };
    fill(app, ui, &window);
    window.present();
}

/// Checks again, if the window is open: it follows the open screen and
/// every change to it.
pub fn follow(app: &Shared, ui: &Ui) {
    let Some(window) = app.borrow().checker.clone() else {
        return;
    };
    if app.borrow().doc.is_none() {
        app.borrow_mut().checker = None;
        window.close();
        return;
    }
    fill(app, ui, &window);
}

/// The scrolled list in the window, found by its name.
fn list_of(window: &gtk::Window) -> Option<gtk::ScrolledWindow> {
    let body = window.child()?;
    let mut c = body.first_child();
    while let Some(w) = c {
        if w.widget_name() == "checks" {
            return w.downcast().ok();
        }
        c = w.next_sibling();
    }
    None
}

/// What the window shows, for the open screen as it is now.
fn fill(app: &Shared, ui: &Ui, window: &gtk::Window) {
    let Some(name) = app.borrow().doc.as_ref().map(|d| d.name.clone()) else {
        return;
    };
    // The place in the list stays where it was.
    let was = list_of(window).map(|s| s.vadjustment().value());
    let needs = needs(app);
    let hard = hard_to_read(app);
    let heading = |t: &str| {
        let l = gtk::Label::new(Some(t));
        l.add_css_class("heading");
        l.set_xalign(0.0);
        l
    };
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    window.set_title(Some(&format!("Screen reader check: {name}")));
    let summary = if needs.is_empty() {
        "Nothing missing: a screen reader can say every button, field and picture. It can be published."
            .to_string()
    } else {
        format!(
            "{} before it can be published. Select one, then fill in its Said by screen readers in the Selected panel (for a picture, that or Only decoration). The list checks again as you go.",
            match needs.len() {
                1 => "One thing needs words".to_string(),
                n => format!("{n} things need words"),
            }
        )
    };
    let top = gtk::Label::new(Some(&summary));
    top.set_wrap(true);
    top.set_xalign(0.0);
    body.append(&top);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
    if !needs.is_empty() {
        list.append(&heading("For screen readers"));
        let b = gtk::ListBox::new();
        b.add_css_class("boxed-list");
        for need in &needs {
            b.append(&row(app, ui, need, &need.what));
        }
        list.append(&b);
    }
    if !hard.is_empty() {
        list.append(&heading("Hard to read (for the viewer chosen under As)"));
        let b = gtk::ListBox::new();
        b.add_css_class("boxed-list");
        for (path, what) in &hard {
            let need = Need {
                path: path.clone(),
                what: what.clone(),
                picture: false,
                suggest: None,
            };
            b.append(&row(app, ui, &need, what));
        }
        list.append(&b);
    }
    let scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    scroll.set_widget_name("checks");
    body.append(&scroll);
    let close = thea_icons::worded("window-close-symbolic", "Close");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&close);
    body.append(&buttons);
    window.set_child(Some(&body));
    if let Some(v) = was {
        let adj = scroll.vadjustment();
        gtk::glib::idle_add_local_once(move || adj.set_value(v));
    }
    {
        let w = window.clone();
        close.connect_clicked(move |_| w.close());
    }
}

/// One finding: its words, Select; for a picture, Only decoration; for a
/// button with a tip, Use its tip.
fn row(app: &Shared, ui: &Ui, need: &Need, what: &str) -> gtk::Box {
    let (path, picture) = (&need.path, need.picture);
    let mut words = what.to_string();
    if let Some(first) = words.get(..1) {
        words = first.to_uppercase() + &words[1..];
    }
    let label = gtk::Label::new(Some(&words));
    label.set_wrap(true);
    label.set_xalign(0.0);
    label.set_hexpand(true);
    let select = thea_icons::tool(
        "find-location-symbolic",
        "Select",
        "Select it on the canvas, to change it in the Selected panel",
    );
    select.set_valign(gtk::Align::Center);
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    b.set_margin_start(8);
    b.set_margin_end(8);
    b.set_margin_top(6);
    b.set_margin_bottom(6);
    b.append(&label);
    {
        let (app, ui, path) = (app.clone(), ui.clone(), path.clone());
        select.connect_clicked(move |_| {
            jump(&app, &ui, &path);
            super::panel::reveal(&ui, &["label", "alt"]);
        });
    }
    b.append(&select);
    if picture {
        let deco = thea_icons::tool(
            "thea-decoration-symbolic",
            "Only decoration",
            "It shows nothing a member needs to know: screen readers pass over it",
        );
        deco.set_valign(gtk::Align::Center);
        let (app, ui, path) = (app.clone(), ui.clone(), path.clone());
        deco.connect_clicked(move |_| {
            {
                let mut a = app.borrow_mut();
                let Some(doc) = a.doc.as_mut() else { return };
                doc.change("Mark as decoration", |s| {
                    if let Some(it) = tree::item_mut(s, &path) {
                        let _ = thea_build::props::set(it, "decoration", "true");
                    }
                });
                a.generation += 1;
            }
            refresh(&app, &ui);
        });
        b.append(&deco);
    }
    if let Some(words) = need.suggest.clone() {
        let use_tip = thea_icons::tool(
            "thea-speech-symbolic",
            "Use its tip",
            &format!("Screen readers say \"{words}\""),
        );
        use_tip.set_valign(gtk::Align::Center);
        let (app, ui, path) = (app.clone(), ui.clone(), path.clone());
        use_tip.connect_clicked(move |_| {
            {
                let mut a = app.borrow_mut();
                let Some(doc) = a.doc.as_mut() else { return };
                doc.change("Words for screen readers", |s| {
                    if let Some(it) = tree::item_mut(s, &path) {
                        let _ = thea_build::props::set(it, "label", &words);
                    }
                });
                a.generation += 1;
            }
            refresh(&app, &ui);
        });
        b.append(&use_tip);
    }
    b
}
