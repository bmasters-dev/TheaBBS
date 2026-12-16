//! A sheet of icons, to look at them in light and dark:
//! `cargo run -p thea-icons --example sheet -- [dark] [icon-name…]`.
//! With no names it shows every built-in icon.

use gtk::prelude::*;
use gtk4 as gtk;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dark = args.iter().any(|a| a == "dark");
    let given: Vec<String> = args.into_iter().filter(|a| a != "dark").collect();
    let app = gtk::Application::new(Some("org.theabbs.IconSheet"), Default::default());
    app.connect_activate(move |app| {
        thea_icons::install();
        if let Some(s) = gtk::Settings::default() {
            s.set_gtk_application_prefer_dark_theme(dark);
        }
        let names: Vec<String> = if given.is_empty() {
            thea_icons::built_in()
                .iter()
                .map(|n| n.trim_end_matches(".svg").to_string())
                .collect()
        } else {
            given.clone()
        };
        let theme = gtk::IconTheme::for_display(&gtk::gdk::Display::default().expect("a display"));
        let grid = gtk::FlowBox::new();
        grid.set_selection_mode(gtk::SelectionMode::None);
        grid.set_max_children_per_line(8);
        for n in &names {
            let cell = gtk::Box::new(gtk::Orientation::Vertical, 2);
            let b = thea_icons::tool(n, n, "");
            if !theme.has_icon(n) {
                b.add_css_class("destructive-action");
            }
            cell.append(&b);
            let l = gtk::Label::new(Some(n.trim_start_matches("thea-").trim_end_matches("-symbolic")));
            l.add_css_class("caption");
            l.set_max_width_chars(16);
            l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            cell.append(&l);
            grid.append(&cell);
        }
        let scroll = gtk::ScrolledWindow::builder().child(&grid).build();
        gtk::ApplicationWindow::builder()
            .application(app)
            .title(if dark { "Icons (dark)" } else { "Icons (light)" })
            .default_width(900)
            .default_height(600)
            .child(&scroll)
            .build()
            .present();
    });
    app.run_with_args::<&str>(&[]);
}
