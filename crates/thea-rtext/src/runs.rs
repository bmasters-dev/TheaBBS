//! Editing helpers for a list of runs, addressed by byte offsets into the
//! runs' text joined together.

use crate::{Run, Style};
use std::ops::Range;

/// The joined text.
pub fn text(runs: &[Run]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect()
}

pub fn len(runs: &[Run]) -> usize {
    runs.iter().map(|r| r.text.len()).sum()
}

/// Drops empty runs and joins neighbors with the same style.
pub fn tidy(runs: &mut Vec<Run>) {
    let mut out: Vec<Run> = Vec::with_capacity(runs.len());
    for r in runs.drain(..) {
        if r.text.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.style == r.style => last.text.push_str(&r.text),
            _ => out.push(r),
        }
    }
    *runs = out;
}

/// Splits into the runs before and after `at`.
pub fn split(runs: &[Run], at: usize) -> (Vec<Run>, Vec<Run>) {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut pos = 0;
    for r in runs {
        let end = pos + r.text.len();
        if end <= at {
            left.push(r.clone());
        } else if pos >= at {
            right.push(r.clone());
        } else {
            let cut = at - pos;
            left.push(Run::styled(&r.text[..cut], r.style.clone()));
            right.push(Run::styled(&r.text[cut..], r.style.clone()));
        }
        pos = end;
    }
    (left, right)
}

/// The runs inside `range`.
pub fn slice(runs: &[Run], range: Range<usize>) -> Vec<Run> {
    let (_, right) = split(runs, range.start);
    split(&right, range.end - range.start).0
}

/// Inserts `text` in `style` at `at`.
pub fn insert(runs: &mut Vec<Run>, at: usize, text: &str, style: &Style) {
    insert_runs(runs, at, &[Run::styled(text, style.clone())]);
}

pub fn insert_runs(runs: &mut Vec<Run>, at: usize, new: &[Run]) {
    let (mut left, right) = split(runs, at);
    left.extend(new.iter().cloned());
    left.extend(right);
    tidy(&mut left);
    *runs = left;
}

pub fn delete(runs: &mut Vec<Run>, range: Range<usize>) {
    let (mut left, rest) = split(runs, range.start);
    let (_, right) = split(&rest, range.end - range.start);
    left.extend(right);
    tidy(&mut left);
    *runs = left;
}

/// Changes the style of the text in `range`.
pub fn restyle(runs: &mut Vec<Run>, range: Range<usize>, mut f: impl FnMut(&mut Style)) {
    if range.is_empty() {
        return;
    }
    let (mut left, rest) = split(runs, range.start);
    let (mut mid, right) = split(&rest, range.end - range.start);
    for r in &mut mid {
        f(&mut r.style);
    }
    left.append(&mut mid);
    left.extend(right);
    tidy(&mut left);
    *runs = left;
}

/// The style text typed at `at` takes: that of the character before it,
/// or after it at the start.
pub fn style_at(runs: &[Run], at: usize) -> Style {
    let mut pos = 0;
    let mut before = None;
    for r in runs {
        let end = pos + r.text.len();
        if at > pos && at <= end {
            before = Some(r.style.clone());
        }
        if at == 0 && pos == 0 {
            return r.style.clone();
        }
        pos = end;
    }
    before.unwrap_or_default()
}

/// Whether `pred` holds for every run touching `range` (false if empty).
pub fn all(runs: &[Run], range: Range<usize>, pred: impl Fn(&Style) -> bool) -> bool {
    let s = slice(runs, range);
    !s.is_empty() && s.iter().all(|r| pred(&r.style))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold() -> Style {
        Style {
            bold: true,
            ..Style::default()
        }
    }

    #[test]
    fn split_insert_delete_restyle() {
        let mut r = vec![
            Run::plain("Hello "),
            Run::styled("bold", bold()),
            Run::plain(" world"),
        ];
        assert_eq!(len(&r), 16);
        let (a, b) = split(&r, 8);
        assert_eq!((text(&a), text(&b)), ("Hello bo".into(), "ld world".into()));
        assert_eq!(text(&slice(&r, 4..12)), "o bold w");
        insert(&mut r, 8, "XX", &bold());
        assert_eq!(r[1].text, "boXXld", "same style joins the run");
        delete(&mut r, 6..12);
        assert_eq!(
            r,
            vec![Run::plain("Hello  world")],
            "the bold run went and the plain ones joined"
        );
        restyle(&mut r, 0..5, |s| s.italic = true);
        assert!(r[0].style.italic && r[0].text == "Hello" && !r[1].style.italic);
        assert!(all(&r, 0..5, |s| s.italic));
        assert!(!all(&r, 0..7, |s| s.italic));
        assert!(style_at(&r, 5).italic && !style_at(&r, 6).italic && style_at(&r, 0).italic);
    }
}
