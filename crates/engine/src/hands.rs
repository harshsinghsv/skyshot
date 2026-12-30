//! Real mouse and keyboard input. Every step checks the gate, so a new instruction,
//! a stop, or the user's own hand on the mouse lands within a few milliseconds.

use std::thread::sleep;
use std::time::Duration;

use crate::gate::{Gate, Halt};
use crate::sys::input::{self, Key, Typist};
use crate::win;

pub struct Hands<'a> {
    pub gate: &'a Gate,
    pub epoch: u64,
}

#[derive(Debug)]
pub enum HandError {
    Halt(Halt),
    Bad(String),
}

impl From<Halt> for HandError {
    fn from(h: Halt) -> Self {
        HandError::Halt(h)
    }
}

impl From<String> for HandError {
    fn from(s: String) -> Self {
        HandError::Bad(s)
    }
}

type R = Result<(), HandError>;

impl Hands<'_> {
    fn nap(&self, ms: u64) -> R {
        Ok(self.gate.sleep(ms, self.epoch)?)
    }

    /// Shows the user where this is going to be, before it is.
    fn fly(&self, (x, y): (i32, i32)) -> R {
        if let Some(p) = win::pointer() {
            let g = self.gate;
            p.fly(x, y, &|| !(g.stopped() || g.held() || g.yielding() || g.epoch() != self.epoch));
        }
        Ok(self.gate.check(self.epoch)?)
    }

    pub fn click(&self, x: i32, y: i32, button: &str) -> R {
        self.gate.check(self.epoch)?;
        self.fly((x, y))?;
        input::move_to(x, y, false)?;
        self.nap(10)?;
        let right = button == "right";
        if let Some(p) = win::pointer() {
            p.tap();
        }
        for i in 1..=if button == "double" { 2 } else { 1 } {
            if i > 1 {
                sleep(Duration::from_millis(40));
            }
            input::button(x, y, right, true, i)?;
            // Always release, even if an interrupt lands here.
            sleep(Duration::from_millis(12));
            input::button(x, y, right, false, i)?;
        }
        Ok(())
    }

    pub fn drag(&self, from: (i32, i32), to: (i32, i32)) -> R {
        self.gate.check(self.epoch)?;
        self.fly(from)?;
        input::move_to(from.0, from.1, false)?;
        self.nap(15)?;
        input::button(from.0, from.1, false, true, 1)?;
        let mut at = from;
        let mut result = Ok(());
        for i in 1..=14 {
            result = self.nap(8);
            if result.is_err() {
                break;
            }
            at = (from.0 + (to.0 - from.0) * i / 14, from.1 + (to.1 - from.1) * i / 14);
            result = input::move_to(at.0, at.1, true).map_err(Into::into);
            if result.is_err() {
                break;
            }
            if let Some(p) = win::pointer() {
                p.lead(at.0, at.1);
            }
        }
        input::button(at.0, at.1, false, false, 1)?;
        result
    }

    /// Positive notches scroll down or right.
    pub fn scroll(&self, at: Option<(i32, i32)>, notches: i32, horizontal: bool) -> R {
        self.gate.check(self.epoch)?;
        if let Some((x, y)) = at {
            self.fly((x, y))?;
            input::move_to(x, y, false)?;
            self.nap(8)?;
        }
        for _ in 0..notches.abs() {
            input::wheel(notches.signum(), horizontal)?;
            self.nap(6)?;
        }
        Ok(())
    }

    /// Types into whatever has the focus, and stops if another window takes it.
    pub fn type_text(&self, text: &str) -> R {
        let mut home = win::foreground_hwnd();
        let mut typist = Typist::new(&text.replace("\r\n", "\n").replace('\r', "\n"), home);
        let mut i = 0;
        while i < typist.len() {
            self.gate.check(self.epoch)?;
            self.still_in(&mut home, i)?;
            let (sent, pause) = typist.send(i)?;
            i += sent;
            self.nap(pause)?;
        }
        Ok(())
    }

    fn still_in(&self, home: &mut isize, typed: usize) -> R {
        for _ in 0..12 {
            let now = win::foreground_hwnd();
            if now == *home {
                return Ok(());
            }
            // The Start menu hands over to Search after the first letter.
            if now != 0 && win::info(now).is_some_and(|w| matches!(w.process.as_str(), "searchhost" | "searchapp" | "startmenuexperiencehost")) {
                *home = now;
                return Ok(());
            }
            // Nothing is in front for a moment while windows change places.
            self.nap(15)?;
        }
        Err(HandError::Bad(format!("Another window came to the front, so typing stopped after {typed} characters. Check what arrived.")))
    }

    pub fn press(&self, combo: &str) -> R {
        self.gate.check(self.epoch)?;
        let mut keys = parse_combo(combo)?;
        let r = input::chord(&keys, true);
        sleep(Duration::from_millis(12));
        keys.reverse();
        input::chord(&keys, false)?;
        Ok(r?)
    }
}

pub fn parse_combo(combo: &str) -> Result<Vec<Key>, String> {
    let c = combo.trim().to_lowercase();
    if c.is_empty() {
        return Err("empty key".into());
    }
    // "ctrl++" means Ctrl and the plus key.
    let (body, plus) = match c.strip_suffix("++") {
        Some(b) => (b.to_string(), true),
        None if c == "+" => (String::new(), true),
        None => (c.clone(), false),
    };
    let mut keys = Vec::new();
    for part in body.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        let (k, shift) = input::parse_key(part)?;
        if shift && !keys.contains(&input::SHIFT) {
            keys.push(input::SHIFT);
        }
        keys.push(k);
    }
    if plus {
        keys.push(input::PLUS);
    }
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos() {
        let k = |s: &str| input::parse_key(s).unwrap().0;
        assert_eq!(parse_combo("Ctrl+Shift+T").unwrap(), vec![k("ctrl"), k("shift"), k("t")]);
        assert_eq!(parse_combo("ctrl++").unwrap(), vec![k("ctrl"), input::PLUS]);
        assert_eq!(parse_combo("f5").unwrap(), vec![k("f5")]);
        assert_ne!(k("f"), k("f5"));
        assert_eq!(parse_combo("?").unwrap()[0], input::SHIFT);
        assert!(parse_combo("banana").is_err());
        assert!(parse_combo("").is_err());
    }
}
