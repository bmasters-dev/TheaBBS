//! The screen as a GTK4 widget (D-65): a drawing area showing the
//! renderer's picture, with the pointer, clicks, keys and tooltips fed to
//! the toolkit-free [`ScreenView`].

use crate::{Cursor, Input, KeyEvent, ScreenView};
use gtk::prelude::*;
use gtk::{cairo, gdk, glib};
use gtk4 as gtk;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use thea_screen::placeholder::Caption;
use thea_screen::resolve::{RMenu, RMenuEntry};

/// A screen on a GTK drawing area. Change the view through
/// [`ScreenArea::view`], then call [`ScreenArea::refresh`].
#[derive(Clone, Debug)]
pub struct ScreenArea {
    pub widget: gtk::DrawingArea,
    pub view: Rc<RefCell<ScreenView>>,
}

impl ScreenArea {
    /// `on_input` hears every button press and `AnyKey` key, after the view
    /// has taken what is its own (fields, focus).
    pub fn new(view: ScreenView, on_input: impl Fn(Vec<Input>) + 'static) -> ScreenArea {
        let widget = gtk::DrawingArea::builder()
            .hexpand(true)
            .vexpand(true)
            .focusable(true)
            .can_focus(true)
            .has_tooltip(true)
            .build();
        let view = Rc::new(RefCell::new(view));
        let on_input: Rc<dyn Fn(Vec<Input>)> = Rc::new(on_input);
        let area = ScreenArea { widget, view };
        // Whether the pointer's button is down, for the pressed look.
        let down = Rc::new(Cell::new(false));
        area.draw();
        area.pointer(down.clone());
        area.keys(on_input.clone());
        area.clicks(on_input, down);
        area.tips();
        area
    }

    /// Draws again (after the view changed).
    pub fn refresh(&self) {
        self.widget.queue_draw();
    }

    /// Device pixels per widget unit.
    fn scale(widget: &impl IsA<gtk::Widget>) -> f32 {
        widget.as_ref().scale_factor().max(1) as f32
    }

    fn draw(&self) {
        let view = self.view.clone();
        // Animated pictures follow the desktop's "animations" setting.
        if let Some(settings) = gtk::Settings::default() {
            view.borrow_mut().animate = settings.is_gtk_enable_animations();
        }
        // A timer for an animated picture's next frame is set.
        let waiting = Rc::new(Cell::new(false));
        self.widget.set_draw_func(move |area, cr, w, h| {
            let scale = Self::scale(area);
            let size = (
                ((w as f32) * scale).round().max(1.0) as u32,
                ((h as f32) * scale).round().max(1.0) as u32,
            );
            let mut v = view.borrow_mut();
            let Some(pic) = v.picture_for(size) else {
                cr.set_source_rgb(0.0, 0.0, 0.0);
                let _ = cr.paint();
                if let Some(m) = &v.message {
                    message(cr, m, w, h);
                }
                return;
            };
            if let Some(surface) = surface_of(&pic) {
                cr.save().ok();
                cr.scale(1.0 / f64::from(scale), 1.0 / f64::from(scale));
                if cr.set_source_surface(&surface, 0.0, 0.0).is_ok() {
                    cr.source().set_filter(cairo::Filter::Nearest);
                    let _ = cr.paint();
                }
                cr.restore().ok();
            }
            if v.animating() {
                // Next frame of the transition.
                area.add_tick_callback(|a, _| {
                    a.queue_draw();
                    glib::ControlFlow::Break
                });
            } else if let Some(wait) = v.next_frame_in()
                && !waiting.replace(true)
            {
                // An animated picture's next frame: once, when it is due.
                let (area, waiting) = (area.clone(), waiting.clone());
                glib::timeout_add_local_once(wait, move || {
                    waiting.set(false);
                    area.queue_draw();
                });
            }
        });
    }

    fn pointer(&self, down: Rc<Cell<bool>>) {
        let motion = gtk::EventControllerMotion::new();
        {
            let (view, down) = (self.view.clone(), down.clone());
            motion.connect_motion(move |c, x, y| {
                let Some(w) = c.widget() else { return };
                let s = Self::scale(&w);
                // Busy (see connect_leave): the next motion catches up.
                let Ok(mut v) = view.try_borrow_mut() else { return };
                let cursor = v.pointer(Some((x as f32 * s, y as f32 * s)), down.get());
                drop(v);
                w.set_cursor_from_name(cursor.map(|c| match c {
                    Cursor::Hand => "pointer",
                    Cursor::Text => "text",
                }));
                w.queue_draw();
            });
        }
        {
            let view = self.view.clone();
            motion.connect_leave(move |c| {
                let Some(w) = c.widget() else { return };
                // The pointer leaves when a window opens over the screen,
                // and that can happen while the program is using the view
                // (to draw that window): then the hover is cleared a
                // moment later instead.
                match view.try_borrow_mut() {
                    Ok(mut v) => {
                        v.pointer(None, false);
                    }
                    Err(_) => {
                        let view = view.clone();
                        let w = w.clone();
                        glib::idle_add_local_once(move || {
                            if let Ok(mut v) = view.try_borrow_mut() {
                                v.pointer(None, false);
                                w.queue_draw();
                            }
                        });
                    }
                }
                w.set_cursor_from_name(None);
                w.queue_draw();
            });
        }
        self.widget.add_controller(motion);
    }

    fn clicks(&self, on_input: Rc<dyn Fn(Vec<Input>)>, down: Rc<Cell<bool>>) {
        let click = gtk::GestureClick::builder().button(gdk::BUTTON_PRIMARY).build();
        {
            let (view, down) = (self.view.clone(), down.clone());
            click.connect_pressed(move |g, _, x, y| {
                let Some(w) = g.widget() else { return };
                w.grab_focus();
                down.set(true);
                let s = Self::scale(&w);
                view.borrow_mut()
                    .pointer(Some((x as f32 * s, y as f32 * s)), true);
                w.queue_draw();
            });
        }
        {
            let view = self.view.clone();
            click.connect_released(move |g, _, x, y| {
                let Some(w) = g.widget() else { return };
                down.set(false);
                let s = Self::scale(&w);
                let at = (x as f32 * s, y as f32 * s);
                let out = {
                    let mut v = view.borrow_mut();
                    v.pointer(Some(at), false);
                    v.click_at(at)
                };
                w.queue_draw();
                if !out.is_empty() {
                    on_input(out);
                }
            });
        }
        self.widget.add_controller(click);
    }

    /// The screen's keys. Taken at the window, before its other widgets
    /// see them, so F10, Tab and Enter belong to the screen even when a
    /// menu or status bar button had the focus last (GTK would open the
    /// menu bar on F10); only a text field or an open menu keeps its keys.
    fn keys(&self, on_input: Rc<dyn Fn(Vec<Input>)>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let view = self.view.clone();
        let on_paste = on_input.clone();
        let area = self.widget.clone();
        keys.connect_key_pressed(move |_, key, _code, state| {
            let w = area.clone();
            if !w.is_mapped() {
                return glib::Propagation::Proceed;
            }
            if let Some(f) = w.root().and_then(|r| r.focus())
                && f != w
                && (f.is::<gtk::Text>()
                    || f.is::<gtk::TextView>()
                    || f.ancestor(gtk::Popover::static_type()).is_some())
            {
                return glib::Propagation::Proceed;
            }
            // F11 is the terminal's full screen, never a screen's key.
            if key == gdk::Key::F11 {
                return glib::Propagation::Proceed;
            }
            let alt = state.contains(gdk::ModifierType::ALT_MASK);
            let command = state.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
            // Ctrl+V pastes into the focused field, when the clipboard answers.
            if command && !alt && matches!(key, gdk::Key::v | gdk::Key::V) {
                let (view, w2, on_input) = (view.clone(), w.clone(), on_paste.clone());
                w.clipboard()
                    .read_text_async(gtk::gio::Cancellable::NONE, move |r| {
                        if let Ok(Some(t)) = r {
                            let out = view.borrow_mut().key_events(&[KeyEvent::Paste(t.to_string())]);
                            w2.queue_draw();
                            if !out.is_empty() {
                                on_input(out);
                            }
                        }
                    });
                return glib::Propagation::Stop;
            }
            // A key with a name (letters, digits, Enter, F1…) is a press
            // that screens may bind; any printable key, punctuation too,
            // also types its character into the focused field.
            let mut events: Vec<KeyEvent> = key_name(key)
                .map(|name| KeyEvent::Press {
                    key: name,
                    shift,
                    alt,
                    command,
                })
                .into_iter()
                .collect();
            if !alt
                && !command
                && let Some(ch) = key.to_unicode()
                && !ch.is_control()
            {
                events.push(KeyEvent::Text(ch.to_string()));
            }
            if events.is_empty() {
                return glib::Propagation::Proceed;
            }
            let out = view.borrow_mut().key_events(&events);
            w.queue_draw();
            if !out.is_empty() {
                on_input(out);
            }
            // Alt and Ctrl keys are the program's (Back, Reload…); Ctrl+A
            // was the field's, and so is everything else.
            if (alt || command) && !(command && matches!(key, gdk::Key::a | gdk::Key::A)) {
                glib::Propagation::Proceed
            } else {
                glib::Propagation::Stop
            }
        });
        // On the window, once the area is in one (and only once).
        self.widget.connect_realize(move |w| {
            if keys.widget().is_none()
                && let Some(window) = w.root().and_downcast::<gtk::Window>()
            {
                window.add_controller(keys.clone());
            }
        });
    }

    fn tips(&self) {
        let view = self.view.clone();
        self.widget
            .connect_query_tooltip(move |w, x, y, _keyboard, tooltip| {
                let s = Self::scale(w);
                match view.borrow().tip_at((x as f32 * s, y as f32 * s)) {
                    Some(t) => {
                        tooltip.set_text(Some(&t));
                        true
                    }
                    None => false,
                }
            });
    }
}

/// The screen's menus as a GTK menu model. Choosing an entry activates
/// `action` (such as `win.screen-menu`) with the entry's control (`u32`).
/// GTK menus show no tooltips, so menu entries' tips are not shown.
pub fn menu_model(menus: &[RMenu], action: &str) -> gtk::gio::Menu {
    let bar = gtk::gio::Menu::new();
    append_menus(&bar, menus, action);
    bar
}

/// Adds the screen's menus to a menu bar that has menus of its own.
pub fn append_menus(bar: &gtk::gio::Menu, menus: &[RMenu], action: &str) {
    for m in menus {
        bar.append_submenu(Some(&mnemonic(&m.title)), &entries(&m.items, action));
    }
}

fn entries(items: &[RMenuEntry], action: &str) -> gtk::gio::Menu {
    let menu = gtk::gio::Menu::new();
    // Separators split a GMenu into sections.
    let mut section = gtk::gio::Menu::new();
    for e in items {
        match e {
            RMenuEntry::Item { control, text, .. } => {
                let item = gtk::gio::MenuItem::new(Some(&mnemonic(text)), None);
                item.set_action_and_target_value(Some(action), Some(&control.to_variant()));
                section.append_item(&item);
            }
            RMenuEntry::Separator => {
                if section.n_items() > 0 {
                    menu.append_section(None, &section);
                }
                section = gtk::gio::Menu::new();
            }
            RMenuEntry::Submenu { title, items } => {
                section.append_submenu(Some(&mnemonic(title)), &entries(items, action));
            }
        }
    }
    if section.n_items() > 0 {
        menu.append_section(None, &section);
    }
    menu
}

/// A caption as a GTK label: `_` before the underlined letter, other `_` doubled.
pub fn mnemonic(c: &Caption) -> String {
    let mut out = String::new();
    for (i, ch) in c.text.chars().enumerate() {
        if c.underline == Some(i) {
            out.push('_');
        }
        if ch == '_' {
            out.push('_');
        }
        out.push(ch);
    }
    out
}

/// A screen key name (`screen-format.md` §7.1) for a GDK key.
pub fn key_name(key: gdk::Key) -> Option<String> {
    let named = match key {
        gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter => "Enter",
        gdk::Key::space | gdk::Key::KP_Space => "Space",
        gdk::Key::BackSpace => "Backspace",
        gdk::Key::Delete | gdk::Key::KP_Delete => "Delete",
        gdk::Key::Insert | gdk::Key::KP_Insert => "Insert",
        gdk::Key::Page_Up | gdk::Key::KP_Page_Up => "PageUp",
        gdk::Key::Page_Down | gdk::Key::KP_Page_Down => "PageDown",
        gdk::Key::Home | gdk::Key::KP_Home => "Home",
        gdk::Key::End | gdk::Key::KP_End => "End",
        gdk::Key::Tab | gdk::Key::ISO_Left_Tab | gdk::Key::KP_Tab => "Tab",
        gdk::Key::Escape => "Escape",
        gdk::Key::Left | gdk::Key::KP_Left => "ArrowLeft",
        gdk::Key::Right | gdk::Key::KP_Right => "ArrowRight",
        gdk::Key::Up | gdk::Key::KP_Up => "ArrowUp",
        gdk::Key::Down | gdk::Key::KP_Down => "ArrowDown",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_string());
    }
    if let Some(n) = key.name()
        && let Some(f) = n.strip_prefix('F')
        && f.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n))
    {
        return Some(n.to_string());
    }
    let ch = key.to_lower().to_unicode()?;
    ch.is_ascii_alphanumeric()
        .then(|| ch.to_ascii_uppercase().to_string())
}

/// The renderer's picture (premultiplied RGBA) as a cairo surface
/// (premultiplied ARGB in native byte order).
pub fn surface_of(pic: &tiny_skia::Pixmap) -> Option<cairo::ImageSurface> {
    let (w, h) = (pic.width() as i32, pic.height() as i32);
    let stride = cairo::Format::ARgb32.stride_for_width(pic.width()).ok()?;
    let mut data = vec![0u8; stride as usize * h as usize];
    for (y, row) in pic.data().chunks_exact(pic.width() as usize * 4).enumerate() {
        let out = &mut data[y * stride as usize..][..row.len()];
        for (px, o) in row
            .as_chunks::<4>()
            .0
            .iter()
            .zip(out.as_chunks_mut::<4>().0.iter_mut())
        {
            let v =
                u32::from(px[3]) << 24 | u32::from(px[0]) << 16 | u32::from(px[1]) << 8 | u32::from(px[2]);
            o.copy_from_slice(&v.to_ne_bytes());
        }
    }
    cairo::ImageSurface::create_for_data(data, cairo::Format::ARgb32, w, h, stride).ok()
}

/// Text in the middle, wrapped to the width, when there is no screen to show.
fn message(cr: &cairo::Context, text: &str, w: i32, h: i32) {
    cr.set_source_rgb(1.0, 0.6, 0.6);
    cr.select_font_face("sans-serif", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
    cr.set_font_size(18.0);
    let room = (f64::from(w) - 32.0).max(50.0);
    let fits = |s: &str| cr.text_extents(s).is_ok_and(|e| e.x_advance() <= room);
    let mut lines: Vec<String> = Vec::new();
    for para in text.lines() {
        let mut line = String::new();
        for ch in para.chars() {
            line.push(ch);
            if !fits(&line) {
                // Break at the last space if there is one, else here.
                let cut = line
                    .rfind(' ')
                    .filter(|&i| i > 0)
                    .unwrap_or(line.len() - ch.len_utf8());
                let rest = line.split_off(cut);
                lines.push(line);
                line = rest.trim_start().to_string();
            }
        }
        lines.push(line);
    }
    let step = 26.0;
    let top = (f64::from(h) - step * lines.len() as f64) / 2.0 + 18.0;
    for (i, line) in lines.iter().enumerate() {
        if let Ok(ext) = cr.text_extents(line) {
            cr.move_to(
                ((f64::from(w) - ext.x_advance()) / 2.0).max(16.0),
                top + step * i as f64,
            );
            let _ = cr.show_text(line);
        }
    }
}

/// Gives every window of this program its icon: the TheaBBS mascot (D-71),
/// on the program's own color with its badge (D-112), such as
/// `theabbs-conf`; `theabbs` is the terminal's. The icons are in
/// `share/theabbs/icons` in a release, `assets/icons/` in the source tree
/// (D-77); on Wayland the desktop takes the icon from the program's
/// `.desktop` file instead, which comes with packaging. Call once, after GTK
/// has started.
pub fn use_mascot_icon(name: &str) {
    let icons = thea_screen::shared::folder(thea_screen::shared::Shared::Icons);
    if let Some(display) = gdk::Display::default() {
        gtk::IconTheme::for_display(&display).add_search_path(icons);
    }
    gtk::Window::set_default_icon_name(name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions_become_gtk_mnemonics() {
        let c = |text: &str, underline| Caption {
            text: text.into(),
            underline,
        };
        assert_eq!(mnemonic(&c("Files", Some(1))), "F_iles");
        assert_eq!(mnemonic(&c("my_file", None)), "my__file");
        assert_eq!(mnemonic(&c("Sign out", Some(0))), "_Sign out");
    }

    #[test]
    fn gdk_keys_get_screen_names() {
        assert_eq!(key_name(gdk::Key::f).as_deref(), Some("F"));
        assert_eq!(key_name(gdk::Key::F).as_deref(), Some("F"));
        assert_eq!(key_name(gdk::Key::_7).as_deref(), Some("7"));
        assert_eq!(key_name(gdk::Key::F5).as_deref(), Some("F5"));
        assert_eq!(key_name(gdk::Key::Return).as_deref(), Some("Enter"));
        assert_eq!(key_name(gdk::Key::ISO_Left_Tab).as_deref(), Some("Tab"));
        assert_eq!(key_name(gdk::Key::Page_Down).as_deref(), Some("PageDown"));
        assert_eq!(key_name(gdk::Key::Shift_L), None);
    }
}
