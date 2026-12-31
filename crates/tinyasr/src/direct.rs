//! Added by SkyShot: recognition of sentences that the host has cut out itself, without the voice detector and
//! without an opinion on where a sentence ends.

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::context::ContextGraph;
use crate::model::{Model, Stream, Token};
use crate::text::{show_quotes, words};
use crate::{DEFAULT_BEAM, DEFAULT_CONTEXT_SCORE, one_lang, par, pool};

/// A loaded model, set to one of its languages.
pub struct Recognizer {
    asr: Model,
    lang: usize,
    names: Option<ContextGraph>,
    exec: Option<Arc<par::Exec>>,
}

impl Recognizer {
    pub fn load(model: &std::path::Path, lang: &str, threads: usize) -> Result<Recognizer, String> {
        let asr = Model::from_file(model)?;
        let codes: Vec<&str> = asr.langs.iter().map(|l| l.code.as_str()).collect();
        let lang = one_lang(&codes, lang)?;
        let exec = (threads > 1).then(|| Arc::new(par::Exec::Pool(par::Pool::new(threads))));
        Ok(Recognizer { asr, lang, names: None, exec })
    }

    /// Names to expect, the likeliest first.
    pub fn expect(&mut self, names: &[&str]) {
        self.names = self.asr.build_context_phrases(self.lang, names, DEFAULT_CONTEXT_SCORE);
    }

    /// A sentence that is still being said.
    pub fn live(&self) -> Live<'_> {
        Live { of: self, stream: self.asr.stream(self.lang), tokens: Vec::new() }
    }

    /// A whole sentence, or as much of it as there is: better than what [`Live`] makes of it.
    pub fn whole(&self, audio: &[f32]) -> String {
        let (best, plain) = self.run(|| {
            let Some((sound, n)) = self.asr.encode_audio(audio, self.lang) else { return Default::default() };
            let search = |beam, names| self.asr.search(&sound, n, self.lang, beam, false, names);
            (search(DEFAULT_BEAM, self.names.as_ref()), search(1, None))
        });
        // Over a word it can't place, the wider search at times finds that saying nothing at all, or
        // only the end, is likeliest.
        let (best, plain) = (self.text(&best), self.text(&plain));
        if best.chars().count() * 5 < plain.chars().count() * 4 { plain } else { best }
    }

    fn run<R>(&self, body: impl FnOnce() -> R) -> R {
        let r = par::enter(self.exec.as_ref(), body);
        pool::clear();
        r
    }

    fn text(&self, tokens: &[Token]) -> String {
        let mut s = String::new();
        for w in words(&self.asr.pieces, tokens, 0.0) {
            if !s.is_empty() && !w.join {
                s.push(' ');
            }
            s.push_str(&show_quotes(w.w, &self.asr.langs[self.lang]));
        }
        s
    }
}

pub struct Live<'m> {
    of: &'m Recognizer,
    stream: Stream<'m>,
    tokens: Vec<Token>,
}

impl Live<'_> {
    /// Takes the next 16 kHz sound. True when that brought more of the sentence.
    pub fn hear(&mut self, audio: &[f32]) -> bool {
        let new = self.of.run(|| self.stream.accept(audio));
        self.tokens.extend_from_slice(&new);
        !new.is_empty()
    }

    pub fn words(&self) -> String {
        self.of.text(&self.tokens)
    }
}
