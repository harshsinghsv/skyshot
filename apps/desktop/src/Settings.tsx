import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Select } from "./Select";
import { api, mine, Config, Fresh, Preset, Snapshot, Speech } from "./api";
import { Icon } from "./icons";

function Toggle({ on, set, label, hint }: { on: boolean; set: (v: boolean) => void; label: string; hint: string }) {
  return (
    <button className="row" role="switch" aria-checked={on} onClick={() => set(!on)}>
      <span className="row-text">
        <span>{label}</span>
        <small>{hint}</small>
      </span>
      <span className={`switch ${on ? "on" : ""}`} />
    </button>
  );
}

export function Choice<T extends string>({ value, set, options }: { value: T; set: (v: T) => void; options: [T, string][] }) {
  return (
    <div className="choice" role="radiogroup">
      {options.map(([v, l]) => (
        <button type="button" key={v} role="radio" aria-checked={v === value} className={v === value ? "on" : ""} onClick={() => set(v)}>
          {l}
        </button>
      ))}
    </div>
  );
}

function Provider({ p, snap, save, refresh }: { p: Preset; snap: Snapshot; save: (c: Config) => Promise<void>; refresh: () => Promise<void> }) {
  const { config } = snap;
  const [open, setOpen] = useState(false);
  const [key, setKey] = useState("");
  const [base, setBase] = useState(config.bases[p.id] ?? "");
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
  const on = snap.connected[p.id];
  const needsBase = p.local;

  const connect = async () => {
    setBusy(true);
    setNote(null);
    try {
      const next = { ...config, bases: { ...config.bases, [p.id]: base } };
      if (needsBase) await save(next);
      const list = await api.connect(p.id, key);
      const model = config.models[p.id] || (list.length === 1 ? list[0] : list.find((m) => m === snap.tested[p.id]) ?? "");
      await save({ ...next, provider: p.id, models: { ...config.models, ...(model ? { [p.id]: model } : {}) } });
      await refresh();
      setKey("");
      setNote({ ok: true, text: model ? `Connected. Using ${model}.` : `Connected. ${list.length} models available: pick one in the box where you type.` });
    } catch (e) {
      setNote({ ok: false, text: String(e) });
    }
    setBusy(false);
  };

  return (
    <div className={`provider ${open ? "open" : ""}`}>
      <button className="row" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="row-text">
          <span>{p.name}</span>
        </span>
        <span className={`tag ${on && !p.local ? "ok" : ""}`}>{p.local ? "Runs on your side" : on ? "Connected" : "Add key"}</span>
        <Icon name="down" size={16} />
      </button>
      {open && (
        <form
          className="provider-body"
          onSubmit={(e) => {
            e.preventDefault();
            connect();
          }}
        >
          {needsBase && <input aria-label="Server address" value={base} onChange={(e) => setBase(e.target.value)} placeholder={p.base || "https://your-server/v1"} spellCheck={false} />}
          {(!needsBase || p.id === "custom") && (
            <input
              aria-label={`${p.name} API key`}
              type="password"
              autoComplete="off"
              value={key}
              onChange={(e) => setKey(e.target.value)}
              placeholder={on && !p.local ? "Saved. Paste a new key to replace it" : p.id === "custom" ? "API key, if it needs one" : "Paste your API key"}
            />
          )}
          <div className="provider-actions">
            <button type="submit" className="btn primary" disabled={busy || (!needsBase && !key && !on)}>
              {busy ? "Checking" : "Connect"}
            </button>
            {p.key_url && (
              <button type="button" className="btn" onClick={() => api.keyPage(p.id)}>
                Get a key <Icon name="link" size={14} />
              </button>
            )}
            {on && !p.local && (
              <button type="button" className="btn quiet" onClick={async () => { await api.disconnect(p.id); await refresh(); setNote({ ok: true, text: "Key removed." }); }}>
                Remove key
              </button>
            )}
          </div>
          {note && <p className={note.ok ? "note" : "note bad"} role="status">{note.text}</p>}
        </form>
      )}
    </div>
  );
}

/** Uses the plan the user already pays for. They agree to it in their own browser. */
function Plan({ p, snap, save, refresh }: { p: Preset; snap: Snapshot; save: (c: Config) => Promise<void>; refresh: () => Promise<void> }) {
  const { config } = snap;
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
  const on = snap.connected[p.id];
  const act = async (f: () => Promise<string>) => {
    setBusy(true);
    setNote(null);
    try {
      setNote({ ok: true, text: await f() });
    } catch (e) {
      setNote({ ok: false, text: String(e) });
    }
    await refresh();
    setBusy(false);
  };
  const signIn = () => act(async () => {
    const list = await api.signIn();
    const model = list.find((m) => m === config.models[p.id]) ?? list[0];
    if (!model) throw "You're signed in, but your plan has no models to use here.";
    await save({ ...config, provider: p.id, models: { ...config.models, [p.id]: model } });
    return `Connected. Using ${model}, on your ChatGPT plan.`;
  });

  return (
    <div className={`provider ${open ? "open" : ""}`}>
      <button className="row" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="row-text"><span>{p.name}</span></span>
        <span className={`tag ${on ? "ok" : ""}`}>{on ? "Connected" : "Sign in"}</span>
        <Icon name="down" size={16} />
      </button>
      {open && (
        <div className="provider-body">
          <p className="note">{on ? `Signed in${snap.account && ` as ${snap.account}`}. What SkyShot does counts towards your plan's limits.` : "Use the ChatGPT plan you already have. No API key needed."}</p>
          <div className="provider-actions">
            {!on && <button type="button" className="btn primary" disabled={busy} onClick={signIn}>{busy ? "Waiting for your browser" : "Continue with ChatGPT"}</button>}
            {!on && busy && <button type="button" className="btn quiet" onClick={() => api.signInCancel()}>Cancel</button>}
            {on && <button type="button" className="btn" onClick={() => api.keyPage(p.id)}>Manage usage <Icon name="link" size={14} /></button>}
            {on && <button type="button" className="btn quiet" disabled={busy} onClick={() => act(async () => { await api.disconnect(p.id); return "Signed out."; })}>Sign out</button>}
          </div>
          {note && <p className={note.ok ? "note" : "note bad"} role="status">{note.text}</p>}
        </div>
      )}
    </div>
  );
}

/** Adds a key for speech only. The model that does the work stays as it is. */
function VoiceKey({ options, refresh }: { options: Preset[]; refresh: () => Promise<void> }) {
  const [id, setId] = useState(options[0].id);
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [bad, setBad] = useState("");
  const p = options.find((o) => o.id === id) ?? options[0];
  const add = async () => {
    setBusy(true);
    setBad("");
    try {
      await api.connect(p.id, key);
      await refresh();
    } catch (e) {
      setBad(String(e));
      setBusy(false);
    }
  };
  return (
    <form className="provider-body voice-key" onSubmit={(e) => { e.preventDefault(); add(); }}>
      {options.length > 1 && <Choice value={p.id} set={setId} options={options.map((o) => [o.id, o.name.replace("Google ", "")])} />}
      <input aria-label={`${p.name} API key for voice`} type="password" autoComplete="off" value={key} onChange={(e) => setKey(e.target.value)} placeholder={`Paste your ${p.name} key`} />
      <div className="provider-actions">
        <button type="submit" className="btn primary" disabled={busy || !key.trim()}>{busy ? "Checking" : "Turn on voice"}</button>
        <button type="button" className="btn" onClick={() => api.keyPage(p.id)}>Get a key <Icon name="link" size={14} /></button>
      </div>
      {bad && <p className="note bad" role="alert">{bad}</p>}
    </form>
  );
}

/** Speech worked out on this computer: a download for each language, and then nothing that's said leaves it. */
function SpeechHere({ snap, speech }: { snap: Snapshot; speech: Speech }) {
  const { percent, error } = speech;
  const all = snap.languages;
  const now = all.find((l) => l.code === snap.config.speech_lang);
  const some = all.some((l) => l.here);
  const [tab, setTab] = useState<"here" | "all">(some ? "here" : "all");
  const [q, setQ] = useState("");
  const busy = percent !== null;
  const getting = busy && all.find((l) => l.code === speech.lang);
  const words = q.trim().toLowerCase();
  // Typing looks through all of them, whichever tab is open.
  const near = [now?.here ? now.code : "", mine(all).code, "en"];
  const rank = (code: string) => (near.indexOf(code) + 1 || 9);
  const shown = all.filter((l) => (words ? l.name.toLowerCase().includes(words) || own(l.code).toLowerCase().includes(words) : tab === "all" || !some || l.here)).sort((x, y) => rank(x.code) - rank(y.code));
  return (
    <div className="provider-body speech">
      <div className="row">
        <span className="row-text">
          <span>Speech on this computer</span>
          <small role="status" className={error ? "bad" : ""}>
            {error || (getting ? `Getting ${getting.name}, ${percent}%`
              : snap.voice_by === "local" && now ? `Listening for ${now.name}. What you say stays here`
              : "Free and private, without a key. Pick your language")}
          </small>
        </span>
        {busy ? <button className="btn" onClick={() => api.speechCancel()}>Stop</button>
          : now?.here && <button className="btn quiet" onClick={() => speech.remove(now.code)}>Remove</button>}
      </div>
      {some && <Choice value={words ? "all" : tab} set={(t) => { setTab(t); setQ(""); }} options={[["here", "On this computer"], ["all", "All languages"]]} />}
      <input aria-label="Find a language" value={q} onChange={(e) => setQ(e.target.value)} placeholder="Find a language" spellCheck={false} />
      <div className="menu-list">
        {shown.map((l) => {
          const on = snap.voice_by === "local" && l === now;
          return (
            <button type="button" key={l.code} className={on ? "on" : ""} aria-pressed={on} disabled={busy} onClick={() => !on && speech.get(l.code)}>
              <span>{l.name}{own(l.code) !== l.name && <small>{own(l.code)}</small>}</span>
              {on ? <Icon name="check" size={15} /> : <span className="tag">{l === getting ? `${percent}%` : l.here ? "Use" : `${l.size} MB`}</span>}
            </button>
          );
        })}
        {!shown.length && <p className="note">No language by that name</p>}
      </div>
    </div>
  );
}

/** What its speakers call a language. */
export function own(code: string) {
  const c = code.replace("sr_latn", "sr-Latn").replace(/^no-Bok.*/, "nb").replace("no-Nynorsk", "nn").replace("ku-Sorani", "ckb").replace(/^(ar|ku)-.{3,}/, "$1");
  try {
    return new Intl.DisplayNames([c], { type: "language", fallback: "none" }).of(c) ?? "";
  } catch {
    return "";
  }
}

function About({ version, fresh }: { version: string; fresh: Fresh }) {
  const [note, setNote] = useState("");
  const look = async () => {
    setNote("Checking");
    // A quick answer would flash by and look like nothing happened.
    const wait = new Promise((r) => setTimeout(r, 500));
    try {
      await fresh.check();
      await wait;
      setNote("You have the newest version");
    } catch (e) {
      setNote(String(e));
    }
  };
  return (
    <div className="card">
      <div className="row">
        <span className="row-text">
          <span>SkyShot {version}</span>
          <small role="status">{fresh.error || (fresh.version ? `Version ${fresh.version} is out. It installs and opens by itself` : note || "Looks for a new version every few hours")}</small>
        </span>
        {fresh.version ? <button className="btn primary" disabled={fresh.percent !== null} onClick={fresh.install}>{fresh.percent !== null ? `${fresh.percent}%` : "Update"}</button>
          : <button className="btn" disabled={note === "Checking"} onClick={look}>Check now</button>}
      </div>
    </div>
  );
}

export function Settings({ snap, save, refresh, toVoice, fresh, speech }: { toVoice: boolean; fresh: Fresh; speech: Speech; snap: Snapshot; save: (c: Config) => Promise<void>; refresh: () => Promise<void> }) {
  const c = snap.config;
  const set = (patch: Partial<Config>) => save({ ...c, ...patch }).then(refresh);
  const [stt, setStt] = useState(c.stt_model);
  useEffect(() => setStt(c.stt_model), [c.stt_model]);
  const here = snap.voice_by === "local";
  const heard = snap.languages.some((l) => l.here && l.code === c.speech_lang);
  const speakers = snap.presets.filter((p) => p.stt || p.local);
  const name = (id: string) => snap.presets.find((p) => p.id === id)?.name ?? "";
  const picked = snap.presets.find((p) => p.id === c.stt_provider);
  const needs = picked ? (picked.stt ? [picked] : []) : ["groq", "nvidia", "openai", "google"].flatMap((id) => snap.presets.filter((p) => p.id === id));
  const brain = snap.connected[c.provider] ? name(c.provider) : "";
  const voice = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    if (toVoice) voice.current?.scrollIntoView();
  }, [toVoice]);

  return (
    <div className="settings">
      <section>
        <h2>Models</h2>
        <div className="card">
          {snap.presets.map((p) => {
            const Kind = p.sign_in ? Plan : Provider;
            return <Kind key={p.id} p={p} snap={snap} save={save} refresh={refresh} />;
          })}
        </div>
        <p className="foot">Keys and sign-ins are kept in {snap.key_store} and sent only to the provider they belong to.</p>
      </section>

      <section>
        <h2>Behaviour</h2>
        <div className="card">
          <div className="row">
            <span className="row-text">
              <span>Thinking</span>
              <small>Instant steps up by itself when something isn't working</small>
            </span>
            <Choice value={c.effort} set={(effort) => set({ effort })} options={[["instant", "Instant"], ["balanced", "Balanced"], ["deep", "Deep"]]} />
          </div>
          <Toggle on={c.ask_first} set={(ask_first) => set({ ask_first })} label="Ask before risky actions" hint="Paying, sending, deleting, or running terminal commands" />
          <Toggle on={c.vision} set={(vision) => set({ vision })} label="Send screenshots to the model" hint="Only when the list of buttons and fields isn't enough. Turn off for text-only models" />
        </div>
      </section>

      <section ref={voice}>
        <h2>Voice</h2>
        <div className="card">
          <div className="row">
            <span className="row-text">
              <span>{snap.voice_by ? "Voice is ready" : "Voice isn't set up yet"}</span>
              <small>
                {here ? "This computer understands you by itself. No speech key needed."
                  : snap.voice_by && snap.voice_by === c.provider ? `${name(snap.voice_by)} hears you and does the work, with one key.`
                  : snap.voice_by ? `${name(snap.voice_by)} only turns your speech into text.${brain && ` ${brain} still does the work.`}`
                  : picked ? `Add your ${picked.name} ${picked.stt ? "key" : "address under Models"} to use it for voice.`
                  : brain ? `${brain} can't hear you here. Pick a language to download, or add a key for speech only. ${brain} still does the work.`
                  : "Pick a language to download, or add a key from one of these."}
              </small>
            </span>
          </div>
          <SpeechHere snap={snap} speech={speech} />
          {!snap.voice_by && needs.length > 0 && <VoiceKey key={c.stt_provider} options={needs} refresh={refresh} />}
          <div className="row">
            <span className="row-text">
              <span>Who listens</span>
              <small>{heard ? "Automatic uses this computer" : "Automatic uses any key you've added that can"}</small>
            </span>
            <Select label="Who listens" value={c.stt_provider} set={(stt_provider) => set({ stt_provider, stt_model: "" })} options={[
              { id: "", name: "Automatic" },
              ...(heard || c.stt_provider === "local" ? [{ id: "local", name: "This computer" }] : []),
              ...speakers,
            ]} />
          </div>
          {c.stt_provider && c.stt_provider !== "local" && snap.voice_by && (
            <div className="row">
              <span className="row-text"><span>Speech model</span></span>
              <input aria-label="Speech model" value={stt} placeholder={snap.presets.find((p) => p.id === c.stt_provider)?.stt || "model name"} onChange={(e) => setStt(e.target.value)} onBlur={() => stt !== c.stt_model && set({ stt_model: stt.trim() })} spellCheck={false} />
            </div>
          )}
          <Toggle on={c.name_only} set={(name_only) => set({ name_only })} label="Only listen for “SkyShot”" hint="For noisy rooms. When this is off, just talk, and your model tells requests from other talk" />
          <Toggle on={c.voice_replies} set={(voice_replies) => set({ voice_replies })} label="Speak results" hint="One short sentence at the end. Start talking to cut it off" />
        </div>
      </section>

      <section>
        <h2>Appearance</h2>
        <div className="card">
          <div className="row">
            <span className="row-text"><span>Theme</span></span>
            <Choice value={c.theme} set={(theme) => set({ theme })} options={[["system", "System"], ["dark", "Dark"], ["light", "Light"]]} />
          </div>
        </div>
      </section>

      <section>
        <h2>Updates</h2>
        <About version={snap.version} fresh={fresh} />
      </section>
    </div>
  );
}
