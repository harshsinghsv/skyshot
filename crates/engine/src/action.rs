//! The action protocol: models write one small JSON object per action, and each
//! one runs the moment its closing brace arrives, while the rest is still streaming.
//! Plain text means any chat model works, with or without tool-calling support.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "a", rename_all = "lowercase")]
pub enum Action {
    Plan { t: String },
    Click {
        #[serde(default)]
        e: Option<u32>,
        #[serde(default)]
        x: Option<f64>,
        #[serde(default)]
        y: Option<f64>,
        /// "left" (default), "right" or "double"
        #[serde(default)]
        b: Option<String>,
    },
    Type {
        t: String,
        #[serde(default)]
        e: Option<u32>,
        #[serde(default)]
        clear: bool,
        #[serde(default)]
        enter: bool,
    },
    Key { k: String },
    Scroll {
        #[serde(default)]
        dir: Option<String>,
        #[serde(default)]
        n: Option<u32>,
        #[serde(default)]
        e: Option<u32>,
        #[serde(default)]
        x: Option<f64>,
        #[serde(default)]
        y: Option<f64>,
    },
    Drag { x: f64, y: f64, x2: f64, y2: f64 },
    Open { app: String },
    Url { u: String },
    Switch { w: String },
    Wait {
        #[serde(default)]
        ms: Option<u64>,
    },
    Ask { q: String },
    Done {
        #[serde(default)]
        say: String,
    },
    Fail {
        #[serde(default)]
        say: String,
    },
}

impl Action {
    /// Actions that touch the computer, as opposed to talking to the user.
    pub fn acts(&self) -> bool {
        !matches!(
            self,
            Action::Plan { .. } | Action::Wait { .. } | Action::Ask { .. } | Action::Done { .. } | Action::Fail { .. }
        )
    }
}

/// Finds complete top-level JSON objects in a token stream. Prose, code fences and
/// `<think>` blocks around them are ignored.
#[derive(Default)]
pub struct StreamParser {
    buf: String,
    pos: usize,
    start: Option<usize>,
    depth: u32,
    in_str: bool,
    esc: bool,
    thinking: bool,
}

impl StreamParser {
    pub fn feed(&mut self, chunk: &str) -> Vec<Result<Action, String>> {
        self.buf.push_str(chunk);
        let mut out = Vec::new();
        while self.pos < self.buf.len() {
            let rest = &self.buf[self.pos..];
            if self.thinking {
                match rest.find("</think>") {
                    Some(i) => {
                        self.pos += i + 8;
                        self.thinking = false;
                        continue;
                    }
                    None => break,
                }
            }
            let c = rest.chars().next().unwrap();
            if self.start.is_none() {
                if c == '<' {
                    if rest.starts_with("<think>") {
                        self.thinking = true;
                        self.pos += 7;
                        continue;
                    }
                    if "<think>".starts_with(rest) {
                        break; // the tag may be split across chunks
                    }
                }
                if c == '{' {
                    self.start = Some(self.pos);
                    self.depth = 1;
                    self.in_str = false;
                    self.esc = false;
                }
                self.pos += c.len_utf8();
                continue;
            }
            self.pos += c.len_utf8();
            if self.in_str {
                if self.esc {
                    self.esc = false;
                } else if c == '\\' {
                    self.esc = true;
                } else if c == '"' {
                    self.in_str = false;
                }
                continue;
            }
            match c {
                '"' => self.in_str = true,
                '{' => self.depth += 1,
                '}' => {
                    self.depth -= 1;
                    if self.depth == 0 {
                        let s = self.start.take().unwrap();
                        parse_object(&self.buf[s..self.pos], &mut out);
                    }
                }
                _ => {}
            }
        }
        out
    }
}

fn parse_object(src: &str, out: &mut Vec<Result<Action, String>>) {
    let value: Value = match serde_json::from_str(src) {
        Ok(v) => v,
        Err(e) => return out.push(Err(format!("invalid JSON ({e})"))),
    };
    // Some models insist on wrapping everything in {"actions": [...]}.
    if let Some(list) = value.get("actions").and_then(Value::as_array) {
        for v in list {
            out.push(serde_json::from_value(v.clone()).map_err(|e| e.to_string()));
        }
        return;
    }
    out.push(serde_json::from_value(value).map_err(|e| e.to_string()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(chunks: &[&str]) -> Vec<Result<Action, String>> {
        let mut p = StreamParser::default();
        chunks.iter().flat_map(|c| p.feed(c)).collect()
    }

    #[test]
    fn emits_an_action_as_soon_as_its_brace_closes() {
        let mut p = StreamParser::default();
        assert!(p.feed("{\"a\":\"key\",\"k\":\"ct").is_empty());
        let got = p.feed("rl+t\"}\n{\"a\":\"ty");
        assert_eq!(got, vec![Ok(Action::Key { k: "ctrl+t".into() })]);
    }

    #[test]
    fn survives_byte_by_byte_streaming_and_unicode() {
        let src = "{\"a\":\"type\",\"t\":\"नमस्ते {\\\"x\\\"} é\",\"enter\":true}";
        let parts: Vec<String> = src.chars().map(|c| c.to_string()).collect();
        let refs: Vec<&str> = parts.iter().map(|s| s.as_str()).collect();
        assert_eq!(
            all(&refs),
            vec![Ok(Action::Type { t: "नमस्ते {\"x\"} é".into(), e: None, clear: false, enter: true })]
        );
    }

    #[test]
    fn ignores_prose_fences_and_thinking() {
        let got = all(&[
            "<thi", "nk>maybe {\"a\":\"fail\"}</think>Sure!\n```json\n",
            "{\"a\":\"click\",\"e\":4}\n```",
        ]);
        assert_eq!(got, vec![Ok(Action::Click { e: Some(4), x: None, y: None, b: None })]);
    }

    #[test]
    fn unwraps_action_lists_and_reports_bad_ones() {
        let got = all(&["{\"actions\":[{\"a\":\"wait\"},{\"a\":\"explode\"}]}"]);
        assert_eq!(got[0], Ok(Action::Wait { ms: None }));
        assert!(got[1].is_err());
    }
}
