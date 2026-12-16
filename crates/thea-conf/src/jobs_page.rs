//! The Scheduled jobs page (M6 step 6.6, Q5): each of the board's jobs,
//! on or off, when it runs (plain choices, not cron lines), how its last
//! run went, and a button to run it now.

use crate::{Shared, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use std::rc::Rc;
use thea_conf::jobs::{self, Listed};
use thea_store::jobs::{Every, LAST_MONTH_DAY, Timetable, WEEKDAYS};

pub fn build(state: &Shared) -> gtk::Widget {
    let (scroll, content) = ui::page(
        "Scheduled jobs",
        "The board keeps itself tidy with these jobs, at the times below in the board's time zone. A job that was due while the board was stopped runs once when it starts again. The activity log has a line for every run.",
    );
    let Some(listed) = ui::read(state, jobs::list) else {
        return scroll.upcast();
    };
    let mut refreshers: Vec<Rc<dyn Fn()>> = Vec::new();
    for j in listed {
        refreshers.push(job_section(state, &content, j));
    }
    scroll.connect_map(move |_| {
        for r in &refreshers {
            r();
        }
    });
    scroll.upcast()
}

/// One job's rows; returns what brings its "next" and "last" lines up to
/// date.
fn job_section(state: &Shared, content: &gtk::Box, j: Listed) -> Rc<dyn Fn()> {
    let rows = ui::section(content, &j.title);
    let about = gtk::Label::new(Some(&j.about));
    about.set_xalign(0.0);
    about.set_wrap(true);
    about.set_max_width_chars(80);
    about.add_css_class("dim-label");
    about.set_margin_start(14);
    about.set_margin_end(14);
    about.set_margin_top(8);
    rows.append(&about);

    let name: Rc<str> = j.name.into();
    let next = gtk::Label::new(None);
    let last = gtk::Label::new(None);
    for l in [&next, &last] {
        l.set_xalign(1.0);
        l.set_wrap(true);
        // A long word (a path, a failure without spaces) wraps too.
        l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        l.set_max_width_chars(50);
    }
    let refresh: Rc<dyn Fn()> = {
        let (state, next, last, name) = (state.clone(), next.clone(), last.clone(), name.clone());
        Rc::new(move || {
            let Some(now) = ui::read(&state, jobs::list) else {
                return;
            };
            if let Some(j) = now.into_iter().find(|j| *j.name == *name) {
                next.set_text(&j.next);
                last.set_text(&j.last);
                if j.last_ok {
                    last.remove_css_class("error");
                } else {
                    last.add_css_class("error");
                }
            }
        })
    };

    let on = {
        let (refresh, name) = (refresh.clone(), name.clone());
        ui::saving_switch(
            state,
            j.enabled,
            move |b, on| {
                let r = jobs::set_enabled(b, &name, on);
                let refresh = refresh.clone();
                gtk::glib::idle_add_local_once(move || refresh());
                r
            },
            None,
        )
    };
    ui::row(&rows, "On", "Off, it runs only when you press Run now.", &on);
    ui::row(
        &rows,
        "When",
        "",
        &timetable(state, name.clone(), j.timetable, refresh.clone()),
    );
    ui::row(&rows, "Next run", "", &next);
    ui::row(&rows, "Last run", "", &last);

    let go = thea_icons::tool(
        "media-playback-start-symbolic",
        "Run now",
        "Run the job once now, whether it is on or off",
    );
    {
        let (state, refresh) = (state.clone(), refresh.clone());
        let ask = "Asking the board…";
        go.connect_clicked(move |button| {
            let Some(run) = ui::read(&state, |b| jobs::Run::new(b, &name)) else {
                return;
            };
            button.set_sensitive(false);
            state.borrow().say(Ok(ask.into()));
            let (state, button, refresh) = (state.clone(), button.clone(), refresh.clone());
            gtk::glib::spawn_future_local(async move {
                let r = gtk::gio::spawn_blocking(move || run.run())
                    .await
                    .unwrap_or_else(|_| Err("the job stopped unexpectedly".into()));
                button.set_sensitive(true);
                state.borrow().say(r);
                refresh();
            });
        });
    }
    let hint = "Whether it is on or off. The board does it within a minute, while it is running.";
    ui::row(&rows, "Run it now", hint, &go);
    refresh();
    refresh
}

/// How often, which day, and what time: saved as soon as it makes sense.
fn timetable(state: &Shared, name: Rc<str>, t: Timetable, refresh: Rc<dyn Fn()>) -> gtk::Box {
    let every = gtk::DropDown::from_strings(&["Hourly", "Daily", "Weekly", "Monthly"]);
    every.set_selected(match t.every {
        Every::Hour => 0,
        Every::Day => 1,
        Every::Week => 2,
        Every::Month => 3,
    });
    let weekday =
        gtk::DropDown::from_strings(&WEEKDAYS.map(|d| format!("on {d}")).each_ref().map(String::as_str));
    let month_days: Vec<String> = (1..=LAST_MONTH_DAY).map(|d| format!("on day {d}")).collect();
    let month_day = gtk::DropDown::from_strings(&month_days.iter().map(String::as_str).collect::<Vec<_>>());
    match t.every {
        Every::Week => weekday.set_selected(t.day),
        Every::Month => month_day.set_selected(t.day.saturating_sub(1)),
        _ => {}
    }
    let time = ui::entry(&time_text(t), "03:15", 6);
    time.set_tooltip_text(Some(
        "24-hour time, like 03:15; for hourly jobs the minute, like :05",
    ));
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.append(&every);
    line.append(&weekday);
    line.append(&month_day);
    line.append(&gtk::Label::new(Some("at")));
    line.append(&time);

    let show = {
        let (every, weekday, month_day) = (every.clone(), weekday.clone(), month_day.clone());
        move || {
            weekday.set_visible(every.selected() == 2);
            month_day.set_visible(every.selected() == 3);
        }
    };
    show();
    let save: Rc<dyn Fn()> = {
        let (state, every, weekday, month_day, time) = (
            state.clone(),
            every.clone(),
            weekday.clone(),
            month_day.clone(),
            time.clone(),
        );
        Rc::new(move || {
            let words = match every.selected() {
                0 => format!("hourly at {}", time.text()),
                1 => format!("daily at {}", time.text()),
                2 => format!(
                    "weekly on {} at {}",
                    WEEKDAYS[(weekday.selected() as usize).min(6)],
                    time.text()
                ),
                _ => format!("monthly on day {} at {}", month_day.selected() + 1, time.text()),
            };
            match Timetable::parse(&words) {
                Ok(t) => {
                    time.remove_css_class("error");
                    ui::change(&state, |b| jobs::set_timetable(b, &name, t));
                    time.set_text(&time_text(t));
                }
                Err(e) => {
                    time.add_css_class("error");
                    state.borrow().say(Err(e));
                }
            }
            refresh();
        })
    };
    {
        let (save, time) = (save.clone(), time.clone());
        every.connect_selected_notify(move |e| {
            show();
            // An hourly minute and a time of day are written differently.
            let hourly = e.selected() == 0;
            let text = time.text().to_string();
            if hourly && text.contains(':') && !text.starts_with(':') {
                let minute = text.split(':').nth(1).unwrap_or("00").to_string();
                time.set_text(&format!(":{minute}"));
            } else if !hourly && text.starts_with(':') {
                time.set_text(&format!("03{text}"));
            }
            save();
        });
    }
    for d in [&weekday, &month_day] {
        let save = save.clone();
        d.connect_selected_notify(move |_| save());
    }
    ui::on_commit(&time, move |_| save());
    line
}

fn time_text(t: Timetable) -> String {
    if t.every == Every::Hour {
        format!(":{:02}", t.minute)
    } else {
        format!("{:02}:{:02}", t.minute / 60, t.minute % 60)
    }
}
