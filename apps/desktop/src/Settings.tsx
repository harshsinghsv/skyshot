import { useEffect, useState } from "react";
import { api, Config, Preset, Snapshot } from "./api";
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
      const model = config.models[p.id] || (list.length === 1 ? list[0] : "");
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

export function Settings({ snap, save, refresh }: { snap: Snapshot; save: (c: Config) => Promise<void>; refresh: () => Promise<void> }) {
  const c = snap.config;
  const set = (patch: Partial<Config>) => save({ ...c, ...patch }).then(refresh);
  const [stt, setStt] = useState(c.stt_model);
  useEffect(() => setStt(c.stt_model), [c.stt_model]);
  const speakers = snap.presets.filter((p) => p.stt || p.local);

  return (
    <div className="settings">
      <section>
        <h2>Models</h2>
        <div className="card">
          {snap.presets.map((p) => (
            <Provider key={p.id} p={p} snap={snap} save={save} refresh={refresh} />
          ))}
        </div>
        <p className="foot">Keys are kept in {snap.key_store} and sent only to the provider they belong to.</p>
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
          <Toggle on={c.vision} set={(vision) => set({ vision })} label="Send screenshots to the model" hint="Turn off for text-only models. It then works from the list of controls" />
        </div>
      </section>

      <section>
        <h2>Voice</h2>
        <div className="card">
          <div className="row">
            <span className="row-text">
              <span>Speech recognition</span>
              <small>Automatic uses a Groq, OpenAI, Gemini or Mistral key you've added</small>
            </span>
            <select aria-label="Speech recognition provider" value={c.stt_provider} onChange={(e) => set({ stt_provider: e.target.value, stt_model: "" })}>
              <option value="">Automatic</option>
              {speakers.map((p) => (
                <option key={p.id} value={p.id}>{p.name}</option>
              ))}
            </select>
          </div>
          {c.stt_provider && (
            <div className="row">
              <span className="row-text"><span>Speech model</span></span>
              <input aria-label="Speech model" value={stt} placeholder={snap.presets.find((p) => p.id === c.stt_provider)?.stt || "model name"} onChange={(e) => setStt(e.target.value)} onBlur={() => stt !== c.stt_model && set({ stt_model: stt.trim() })} spellCheck={false} />
            </div>
          )}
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
    </div>
  );
}
