//! Date fields. Browsers split them into a box each for day, month and year, in the order the
//! country uses, and drop anything else that's typed. So a date is read here and typed box by box.

use crate::eyes::El;

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// "Monday 28 December 2026". A model has no clock: it guesses the year from what it was
/// trained on, and then "tomorrow" and "how many years since 2021" come out wrong.
pub fn today() -> String {
    spelled(crate::sys::today())
}

fn spelled((y, m, d, week): (i32, u32, u32, u32)) -> String {
    let days = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    let months = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    format!("{} {d} {} {y}", days[week as usize % 7], months[(m as usize + 11) % 12])
}

/// How long the periods in `text` are, such as "Mar 2021 to now" in a CV. Models get this sum
/// wrong even when they know today's date, and then a letter says "nearly five years".
pub fn lengths(text: &str) -> Vec<String> {
    let (y, m, ..) = crate::sys::today();
    lengths_by(text, y * 12 + m as i32 - 1)
}

fn lengths_by(text: &str, now: i32) -> Vec<String> {
    let mut words: Vec<(usize, &str)> = Vec::new();
    for w in text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        words.push((w.as_ptr() as usize - text.as_ptr() as usize, w));
    }
    // "Mar" and "March", but not "Marketing".
    let month = |i: usize| {
        let w = words.get(i)?.1.to_lowercase();
        let full = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
        full.iter().position(|f| *f == w || w.len() == 3 && f.starts_with(&w) || *f == "september" && w == "sept").map(|n| n as i32)
    };
    let date = |i: usize| {
        let y: i32 = words.get(i + 1)?.1.parse().ok().filter(|y| (1900..=2200).contains(y))?;
        Some(y * 12 + month(i)?)
    };
    let mut out: Vec<String> = Vec::new();
    for i in 0..words.len() {
        let Some(from) = date(i) else { continue };
        let (at, year) = words[i + 1];
        let Some(next) = words.get(i + 2) else { break };
        let dash = matches!(text[at + year.len()..next.0].trim(), "-" | "\u{2013}" | "\u{2014}");
        let j = if matches!(next.1.to_lowercase().as_str(), "to" | "until" | "till") { i + 3 } else if dash { i + 2 } else { continue };
        let Some(&(end, last)) = words.get(j) else { break };
        let (to, stop) = if ["now", "present", "today", "current", "ongoing"].contains(&last.to_lowercase().as_str()) {
            (now, end + last.len())
        } else if let Some(d) = date(j) {
            // Both months were worked: "Jan 2022 to Dec 2026" is five years.
            (d + 1, words[j + 1].0 + words[j + 1].1.len())
        } else {
            continue;
        };
        if to <= from || date(j).is_some_and(|d| d < from) {
            continue;
        }
        let (y, m) = ((to - from) / 12, (to - from) % 12);
        let many = |n: i32, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
        let long = match (y, m) {
            (0, m) => many(m, "month"),
            (y, 0) => many(y, "year"),
            (y, m) => format!("{} and {}, so more than {}", many(y, "year"), many(m, "month"), many(y, "year")),
        };
        let line = format!("\"{}\" is {long}", &text[words[i].0..stop]);
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out.truncate(12);
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    Day,
    Month,
    Year,
}

/// Which box this is, and the name of the field it belongs to.
pub fn part(el: &El) -> Option<(Part, &str)> {
    if el.kind != "Spinner" {
        return None;
    }
    let (first, field) = el.name.split_once(' ').unwrap_or((&el.name, ""));
    let part = match first.to_lowercase().as_str() {
        "day" => Part::Day,
        "month" => Part::Month,
        "year" => Part::Year,
        _ => return None,
    };
    Some((part, field))
}

/// Shows a date field as the one field it is, with its date if it has one. Its boxes and its
/// calendar button only invite the long way round: a date typed into the field is enough.
pub fn merge(els: &mut Vec<El>) {
    let fields: Vec<usize> = (0..els.len()).filter(|&i| els[i].kind == "Edit").collect();
    let mut inner = vec![];
    for i in fields {
        let (name, rect) = (els[i].name.clone(), els[i].rect);
        let within = |e: &El| {
            let (x, y) = e.rect.center();
            (rect.x..rect.x + rect.w).contains(&x) && (rect.y..rect.y + rect.h).contains(&y)
        };
        let value = |p: Part| els.iter().find(|e| within(e) && part(e) == Some((p, &name))).map(|e| e.value.parse().unwrap_or(0));
        let (Some(y), Some(m), Some(d)) = (value(Part::Year), value(Part::Month), value(Part::Day)) else { continue };
        let filled = [y, m, d].iter().all(|n: &u32| *n > 0);
        inner.extend(els.iter().filter(|e| within(e) && (part(e).is_some() || e.kind == "Button")).map(|e| e.id));
        els[i].focused |= els.iter().any(|e| e.focused && inner.contains(&e.id));
        els[i].kind = "Date".into();
        els[i].value = if filled { format!("{y:04}-{m:02}-{d:02}") } else { String::new() };
    }
    els.retain(|e| !inner.contains(&e.id));
}

/// Year, month and day of "2027-05-07", "7 May 2027", "May 7, 2027" or "7/5/2027".
/// `month_first` settles the last one when it could be read both ways.
pub fn read(text: &str, month_first: bool) -> Option<(u32, u32, u32)> {
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let [a, b, c] = words.as_slice() else { return None };
    let month = |w: &str| {
        let w = w.to_lowercase();
        let known = w.len() >= 3 && w.chars().all(|c| c.is_ascii_lowercase());
        MONTHS.iter().position(|m| known && w.starts_with(m)).map(|i| i as u32 + 1)
    };
    let num = |w: &str| w.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse::<u32>().ok();
    let (y, m, d) = if let Some(m) = month(a) {
        (num(c)?, m, num(b)?)
    } else if let Some(m) = month(b) {
        if a.len() == 4 { (num(a)?, m, num(c)?) } else { (num(c)?, m, num(a)?) }
    } else if a.len() == 4 {
        (num(a)?, num(b)?, num(c)?)
    } else {
        let (a, b) = (num(a)?, num(b)?);
        let (m, d) = if a > 12 || (b <= 12 && !month_first) { (b, a) } else { (a, b) };
        (num(c)?, m, d)
    };
    ((1000..=9999).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d)).then_some((y, m, d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_dates_the_way_people_write_them() {
        let day = Some((2027, 5, 7));
        for t in ["2027-05-07", "7 May 2027", "May 7, 2027", "7th May 2027", "2027 May 7", "07-May-2027"] {
            assert_eq!(read(t, true), day, "{t}");
            assert_eq!(read(t, false), day, "{t}");
        }
        assert_eq!(read("05/07/2027", true), day);
        assert_eq!(read("07/05/2027", false), day);
        assert_eq!(read("25/12/2027", true), Some((2027, 12, 25)));
        assert_eq!(read("12/25/2027", false), Some((2027, 12, 25)));
        for t in ["5", "2027", "tomorrow", "Maya 7 2027 x", "7 13 27", "2027-13-01", "see you soon", "555-0169"] {
            assert_eq!(read(t, true), None, "{t}");
        }
    }

    #[test]
    fn knows_what_day_it_is() {
        assert_eq!(spelled((2026, 12, 28, 1)), "Monday 28 December 2026");
        assert_eq!(spelled((2027, 1, 3, 0)), "Sunday 3 January 2027");
        let (y, m, d, week) = crate::sys::today();
        assert!(y >= 2026 && (1..=12).contains(&m) && (1..=31).contains(&d));
        // The weekday has to belong to the date.
        let (yy, mm) = if m < 3 { (y - 1, m + 12) } else { (y, m) };
        let zeller = (d as i32 + 13 * (mm as i32 + 1) / 5 + yy + yy / 4 - yy / 100 + yy / 400) % 7;
        assert_eq!(week as i32, (zeller + 6) % 7);
    }

    #[test]
    fn works_out_how_long_it_was() {
        let of = |t: &str| lengths_by(t, 2026 * 12 + 11);
        assert_eq!(of("Brightpath, frontend developer, Mar 2021 to now. React"), ["\"Mar 2021 to now\" is 5 years and 9 months, so more than 5 years"]);
        assert_eq!(of("Studio Nine, Jan 2019 to Feb 2021."), ["\"Jan 2019 to Feb 2021\" is 2 years and 2 months, so more than 2 years"]);
        assert_eq!(of("full time, Jan 2022 to Dec 2026"), ["\"Jan 2022 to Dec 2026\" is 5 years"]);
        assert_eq!(of("September 2026 \u{2013} Present"), ["\"September 2026 \u{2013} Present\" is 3 months"]);
        assert_eq!(of("Dec 2024 - Nov 2026, Dec 2024 - Nov 2026"), ["\"Dec 2024 - Nov 2026\" is 2 years"]);
        for t in ["Mar 2021. Jan 2023", "Marketing 2021 to now", "Mar 2021", "Mar 2021 to", "Mar 2021 -", "Mar 2023 to Jan 2021", "Mar 2021, now hiring", "\u{e9} may 2021 to \u{e9}"] {
            assert!(of(t).is_empty(), "{t}");
        }
    }

    #[test]
    fn knows_the_boxes_of_a_date_field() {
        let el = |kind: &str, name: &str| El { kind: kind.into(), name: name.into(), ..Default::default() };
        assert_eq!(part(&el("Spinner", "Month Earliest start date")), Some((Part::Month, "Earliest start date")));
        assert_eq!(part(&el("Spinner", "Volume")), None);
        assert_eq!(part(&el("Edit", "Day one")), None);
    }

    #[test]
    fn shows_a_date_field_as_one_field() {
        let el = |id: u32, kind: &str, name: &str, value: &str, x: i32| El {
            id,
            kind: kind.into(),
            name: name.into(),
            value: value.into(),
            rect: crate::win::Rect { x, y: 100, w: if kind == "Edit" { 300 } else { 20 }, h: 30 },
            ..Default::default()
        };
        let form = |month: &str| {
            vec![
                el(1, "Edit", "Check-in", "", 0),
                el(2, "Spinner", "Month Check-in", month, 10),
                el(3, "Spinner", "Day Check-in", "9", 40),
                el(4, "Spinner", "Year Check-in", "2028", 70),
                el(5, "Button", "Show date picker Check-in", "", 270),
                el(6, "Edit", "Guest", "Asha", 400),
                el(7, "Button", "Book", "", 800),
            ]
        };
        let seen = |month: &str| {
            let mut els = form(month);
            merge(&mut els);
            els.iter().map(|e| format!("{} {} {}", e.id, e.kind, e.value)).collect::<Vec<_>>()
        };
        assert_eq!(seen("3"), ["1 Date 2028-03-09", "6 Edit Asha", "7 Button "]);
        assert_eq!(seen("0")[0], "1 Date ");
        // Without a field around them, the boxes are all there is.
        let mut loose = form("3").split_off(1);
        merge(&mut loose);
        assert_eq!(loose.len(), 6);
    }
}
