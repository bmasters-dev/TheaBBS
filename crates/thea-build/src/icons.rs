//! The toolbox's icons, drawn here rather than taken from the desktop's
//! icon theme, so they look the same everywhere. Each is drawn on a 24×24
//! grid in the button's text color, so light and dark themes both work.

use gtk::cairo::Context;
use gtk4 as gtk;
use std::f64::consts::PI;
use thea_build::make::Tool;

/// What an icon is of: a tool, or the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Pointer,
    Tool(Tool),
}

/// Draws `icon` filling a `size`-pixel square, in `rgba`.
pub fn draw(cr: &Context, icon: Icon, size: f64, rgba: (f64, f64, f64, f64)) {
    let k = size / 24.0;
    cr.save().ok();
    cr.scale(k, k);
    let (r, g, b, a) = rgba;
    cr.set_source_rgba(r, g, b, a);
    cr.set_line_width(1.6);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.set_line_join(gtk::cairo::LineJoin::Round);
    let faint = |cr: &Context| cr.set_source_rgba(r, g, b, a * 0.25);
    let full = |cr: &Context| cr.set_source_rgba(r, g, b, a);
    let stroke = |cr: &Context| {
        let _ = cr.stroke();
    };
    let fill = |cr: &Context| {
        let _ = cr.fill();
    };
    let round = |cr: &Context, x: f64, y: f64, w: f64, h: f64, rad: f64| {
        cr.new_sub_path();
        cr.arc(x + w - rad, y + rad, rad, -PI / 2.0, 0.0);
        cr.arc(x + w - rad, y + h - rad, rad, 0.0, PI / 2.0);
        cr.arc(x + rad, y + h - rad, rad, PI / 2.0, PI);
        cr.arc(x + rad, y + rad, rad, PI, 1.5 * PI);
        cr.close_path();
    };
    let text = |cr: &Context, t: &str, x: f64, y: f64, px: f64, bold: bool| {
        let weight = if bold {
            gtk::cairo::FontWeight::Bold
        } else {
            gtk::cairo::FontWeight::Normal
        };
        cr.select_font_face("sans-serif", gtk::cairo::FontSlant::Normal, weight);
        cr.set_font_size(px);
        if let Ok(e) = cr.text_extents(t) {
            cr.move_to(x - e.width() / 2.0 - e.x_bearing(), y);
            let _ = cr.show_text(t);
        }
    };
    // A small landscape: a hill and a sun, inside (x, y, w, h).
    let landscape = |cr: &Context, x: f64, y: f64, w: f64, h: f64| {
        cr.move_to(x + 1.0, y + h - 1.0);
        cr.line_to(x + w * 0.4, y + h * 0.45);
        cr.line_to(x + w * 0.65, y + h * 0.7);
        cr.line_to(x + w * 0.8, y + h * 0.55);
        cr.line_to(x + w - 1.0, y + h - 1.0);
        cr.close_path();
        fill(cr);
        cr.arc(x + w * 0.75, y + h * 0.28, h * 0.12, 0.0, 2.0 * PI);
        fill(cr);
    };

    match icon {
        Icon::Pointer => {
            cr.move_to(7.0, 3.0);
            cr.line_to(7.0, 19.0);
            cr.line_to(11.0, 15.5);
            cr.line_to(13.5, 21.0);
            cr.line_to(16.0, 20.0);
            cr.line_to(13.5, 14.5);
            cr.line_to(18.5, 14.5);
            cr.close_path();
            let _ = cr.fill_preserve();
            stroke(cr);
        }
        Icon::Tool(tool) => match tool {
            Tool::Text => text(cr, "A", 12.0, 19.0, 20.0, true),
            Tool::Picture => {
                cr.rectangle(2.5, 4.5, 19.0, 15.0);
                stroke(cr);
                landscape(cr, 2.5, 4.5, 19.0, 15.0);
            }
            Tool::Video => {
                // A screen with a play sign.
                round(cr, 2.5, 5.0, 19.0, 14.0, 2.0);
                stroke(cr);
                cr.move_to(10.0, 8.5);
                cr.line_to(15.5, 12.0);
                cr.line_to(10.0, 15.5);
                cr.close_path();
                fill(cr);
            }
            Tool::AddOnBox => {
                // A window with a title bar, and a puzzle piece's knob in it.
                round(cr, 2.5, 4.5, 19.0, 15.0, 2.0);
                stroke(cr);
                cr.move_to(2.5, 8.5);
                cr.line_to(21.5, 8.5);
                stroke(cr);
                cr.rectangle(8.0, 11.0, 8.0, 6.0);
                fill(cr);
                cr.arc(12.0, 11.0, 2.0, 0.0, std::f64::consts::TAU);
                fill(cr);
            }
            Tool::Card => {
                round(cr, 6.0, 2.5, 12.0, 19.0, 2.0);
                stroke(cr);
                // A diamond, the card's suit.
                cr.move_to(12.0, 7.5);
                cr.line_to(15.0, 12.0);
                cr.line_to(12.0, 16.5);
                cr.line_to(9.0, 12.0);
                cr.close_path();
                fill(cr);
            }
            Tool::Raised => {
                // Light top and left, dark bottom and right, a caption.
                faint(cr);
                cr.rectangle(2.0, 6.0, 20.0, 12.0);
                fill(cr);
                full(cr);
                cr.set_line_width(2.0);
                cr.move_to(3.0, 17.0);
                cr.line_to(21.0, 17.0);
                cr.line_to(21.0, 7.0);
                stroke(cr);
                cr.set_line_width(1.6);
                cr.move_to(7.5, 12.0);
                cr.line_to(16.5, 12.0);
                stroke(cr);
            }
            Tool::Flat => {
                cr.rectangle(2.5, 6.5, 19.0, 11.0);
                stroke(cr);
                cr.move_to(7.5, 12.0);
                cr.line_to(16.5, 12.0);
                stroke(cr);
            }
            Tool::PictureButton => {
                faint(cr);
                cr.rectangle(2.0, 4.0, 20.0, 16.0);
                fill(cr);
                full(cr);
                cr.set_line_width(2.0);
                cr.move_to(3.0, 19.0);
                cr.line_to(21.0, 19.0);
                cr.line_to(21.0, 5.0);
                stroke(cr);
                landscape(cr, 4.0, 6.0, 15.0, 11.0);
            }
            Tool::Hotspot => {
                cr.set_dash(&[2.5, 2.0], 0.0);
                cr.rectangle(2.5, 3.5, 17.0, 13.0);
                stroke(cr);
                cr.set_dash(&[], 0.0);
                // A small pointer clicking in it.
                cr.move_to(12.0, 9.0);
                cr.line_to(12.0, 21.0);
                cr.line_to(15.0, 18.5);
                cr.line_to(17.0, 22.0);
                cr.line_to(18.8, 21.2);
                cr.line_to(16.8, 17.8);
                cr.line_to(20.5, 17.8);
                cr.close_path();
                fill(cr);
            }
            Tool::TextField => {
                cr.rectangle(2.5, 7.5, 19.0, 9.0);
                stroke(cr);
                cr.move_to(6.0, 10.0);
                cr.line_to(6.0, 14.0);
                stroke(cr);
            }
            Tool::Password => {
                cr.rectangle(2.5, 7.5, 19.0, 9.0);
                stroke(cr);
                for x in [7.0, 12.0, 17.0] {
                    cr.arc(x, 12.0, 1.5, 0.0, 2.0 * PI);
                    fill(cr);
                }
            }
            Tool::Number => {
                cr.rectangle(2.5, 7.5, 19.0, 9.0);
                stroke(cr);
                text(cr, "12", 10.0, 15.0, 8.0, true);
                // Up and down.
                cr.move_to(17.0, 11.0);
                cr.line_to(18.5, 9.5);
                cr.line_to(20.0, 11.0);
                cr.move_to(17.0, 13.0);
                cr.line_to(18.5, 14.5);
                cr.line_to(20.0, 13.0);
                stroke(cr);
            }
            Tool::Check => {
                cr.rectangle(4.5, 4.5, 15.0, 15.0);
                stroke(cr);
                cr.set_line_width(2.2);
                cr.move_to(7.5, 12.0);
                cr.line_to(10.5, 15.5);
                cr.line_to(16.5, 8.0);
                stroke(cr);
            }
            Tool::Choice => {
                cr.rectangle(2.5, 7.5, 19.0, 9.0);
                stroke(cr);
                cr.move_to(15.5, 10.5);
                cr.line_to(17.5, 13.0);
                cr.line_to(19.5, 10.5);
                stroke(cr);
                cr.move_to(5.0, 12.0);
                cr.line_to(12.0, 12.0);
                stroke(cr);
            }
            Tool::MultiLine => {
                cr.rectangle(3.5, 3.5, 17.0, 17.0);
                stroke(cr);
                for (y, w) in [(8.0, 11.0), (12.0, 11.0), (16.0, 7.0)] {
                    cr.move_to(6.5, y);
                    cr.line_to(6.5 + w, y);
                }
                stroke(cr);
            }
            Tool::Line => {
                cr.set_line_width(2.0);
                cr.move_to(4.0, 20.0);
                cr.line_to(20.0, 4.0);
                stroke(cr);
            }
            Tool::Rectangle => {
                faint(cr);
                cr.rectangle(3.0, 6.0, 18.0, 12.0);
                let _ = cr.fill_preserve();
                full(cr);
                stroke(cr);
            }
            Tool::Rounded => {
                round(cr, 3.0, 6.0, 18.0, 12.0, 3.5);
                faint(cr);
                let _ = cr.fill_preserve();
                full(cr);
                stroke(cr);
            }
            Tool::Ellipse => {
                cr.save().ok();
                cr.translate(12.0, 12.0);
                cr.scale(9.5, 6.5);
                cr.arc(0.0, 0.0, 1.0, 0.0, 2.0 * PI);
                cr.restore().ok();
                faint(cr);
                let _ = cr.fill_preserve();
                full(cr);
                stroke(cr);
            }
            Tool::Arc => {
                cr.set_line_width(2.0);
                cr.arc(12.0, 15.0, 8.5, PI, 2.0 * PI);
                stroke(cr);
            }
            Tool::Pie => {
                cr.move_to(12.0, 12.0);
                cr.arc(12.0, 12.0, 8.5, 0.0, 1.5 * PI);
                cr.close_path();
                faint(cr);
                let _ = cr.fill_preserve();
                full(cr);
                stroke(cr);
            }
            Tool::Chord => {
                cr.arc(12.0, 12.0, 8.5, -0.25 * PI, 1.25 * PI);
                cr.close_path();
                faint(cr);
                let _ = cr.fill_preserve();
                full(cr);
                stroke(cr);
            }
            Tool::Polygon => {
                cr.move_to(12.0, 3.0);
                cr.line_to(21.0, 9.5);
                cr.line_to(17.5, 20.5);
                cr.line_to(6.5, 20.5);
                cr.line_to(3.0, 9.5);
                cr.close_path();
                faint(cr);
                let _ = cr.fill_preserve();
                full(cr);
                stroke(cr);
            }
            Tool::Curve => {
                cr.set_line_width(2.0);
                cr.move_to(3.0, 19.0);
                cr.curve_to(9.0, 1.0, 15.0, 23.0, 21.0, 5.0);
                stroke(cr);
            }
            Tool::Dots => {
                for y in [6.0, 12.0, 18.0] {
                    for x in [6.0, 12.0, 18.0] {
                        cr.arc(x, y, 1.6, 0.0, 2.0 * PI);
                        fill(cr);
                    }
                }
            }
            Tool::Sound => {
                cr.move_to(3.0, 9.0);
                cr.line_to(7.0, 9.0);
                cr.line_to(12.0, 4.5);
                cr.line_to(12.0, 19.5);
                cr.line_to(7.0, 15.0);
                cr.line_to(3.0, 15.0);
                cr.close_path();
                fill(cr);
                cr.arc(12.0, 12.0, 4.5, -0.3 * PI, 0.3 * PI);
                stroke(cr);
                cr.arc(12.0, 12.0, 8.5, -0.3 * PI, 0.3 * PI);
                stroke(cr);
            }
            Tool::Include => {
                // Another page set into this one.
                cr.rectangle(2.5, 2.5, 14.0, 17.0);
                stroke(cr);
                faint(cr);
                cr.rectangle(8.0, 8.0, 13.5, 13.5);
                let _ = cr.fill_preserve();
                full(cr);
                stroke(cr);
                cr.move_to(11.0, 14.0);
                cr.line_to(18.5, 14.0);
                cr.move_to(11.0, 17.5);
                cr.line_to(16.5, 17.5);
                stroke(cr);
            }
            Tool::SnapBox => {
                cr.set_dash(&[2.5, 2.0], 0.0);
                cr.rectangle(3.0, 3.0, 18.0, 18.0);
                stroke(cr);
                cr.set_dash(&[], 0.0);
                // Arrows pointing into the box's middle.
                for (x0, y0, x1, y1) in [
                    (7.0, 7.0, 10.0, 10.0),
                    (17.0, 7.0, 14.0, 10.0),
                    (7.0, 17.0, 10.0, 14.0),
                    (17.0, 17.0, 14.0, 14.0),
                ] {
                    cr.move_to(x0, y0);
                    cr.line_to(x1, y1);
                }
                stroke(cr);
                cr.rectangle(10.5, 10.5, 3.0, 3.0);
                fill(cr);
            }
            Tool::Condition => {
                // A decision: a diamond with a question mark.
                cr.move_to(12.0, 2.5);
                cr.line_to(21.5, 12.0);
                cr.line_to(12.0, 21.5);
                cr.line_to(2.5, 12.0);
                cr.close_path();
                stroke(cr);
                text(cr, "?", 12.0, 16.0, 11.0, true);
            }
        },
    }
    cr.restore().ok();
}

/// A square toolbox button's face: the icon, in the text color.
pub fn face(icon: Icon) -> gtk::DrawingArea {
    use gtk::prelude::*;
    let area = gtk::DrawingArea::new();
    area.set_content_width(24);
    area.set_content_height(24);
    area.set_draw_func(move |a, cr, w, h| {
        let c = a.color();
        let side = f64::from(w.min(h));
        cr.translate((f64::from(w) - side) / 2.0, (f64::from(h) - side) / 2.0);
        draw(
            cr,
            icon,
            side,
            (
                f64::from(c.red()),
                f64::from(c.green()),
                f64::from(c.blue()),
                f64::from(c.alpha()),
            ),
        );
    });
    area
}
