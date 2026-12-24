import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api, Config, Outcome, RunState, Snapshot, VoicePhase } from "./api";
import { Horizon, Mood } from "./Horizon";
import { Icon } from "./icons";
import { Choice, Settings } from "./Settings";

interface Step { label: string; ok: boolean; ms: number }
interface Task {
  id: number;
  goal: string;
  plan: string;
  steps: Step[];
  status: Outcome | "running";
  message: string;
  ms: number;
  instant: boolean;
}

const secs = (ms: number) => (ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(1)} s`);

const STATE_TEXT: Record<RunState, string> = {
  thinking: "Looking at the screen",
  acting: "Working",
  paused: "Paused",
  yielded: "You have the mouse. I'll carry on when you stop",
  hearing: "Listening",
  approval: "Needs your OK",
};

const OUTCOME: Record<Outcome, string> = { done: "Done", failed: "Couldn't finish", stopped: "Stopped", question: "Question for you" };

export default function App() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [view, setView] = useState<"home" | "settings" | "bar">("home");
  const [tasks, setTasks] = useState<Task[]>([]);
  const [state, setState] = useState<RunState>("thinking");
  const [voice, setVoice] = useState<VoicePhase>("off");
  const [ask, setAsk] = useState("");
  const [typing, setTyping] = useState(false);
  const prompt = useRef<HTMLInputElement>(null);
  const [draft, setDraft] = useState("");
  const [voiceKeyboard, setVoiceKeyboard] = useState(false);
  const [picker, setPicker] = useState(false);
  const [toast, setToast] = useState("");
  const level = useRef(0);
  const indicator = useRef<HTMLDivElement>(null);
  const beat = useRef(-1e6);
  const speak = useRef(false);

  const refresh = useCallback(async () => setSnap(await api.snapshot()), []);
  const save = useCallback(async (c: Config) => {
    setSnap((s) => s && { ...s, config: c });
    await api.saveConfig(c);
  }, []);

  useEffect(() => {
    refresh();
    const patch = (f: (t: Task) => Task) => setTasks((l) => (l.length ? [...l.slice(0, -1), f(l[l.length - 1])] : l));
    const offs = [
      api.onEngine((e) => {
        switch (e.type) {
          case "started":
            setTasks((l) => [...l.slice(-29), { id: e.id, goal: e.goal, plan: "", steps: [], status: "running", message: "", ms: 0, instant: false }]);
            setState("thinking");
            setAsk("");
            setTyping(false);
            setToast("");
            setPicker(false);
            setView("bar");
            break;
          case "state":
            setState(e.state);
            if (e.state !== "approval") setAsk("");
            break;
          case "plan":
            patch((t) => ({ ...t, plan: e.text }));
            break;
          case "action":
            beat.current = performance.now();
            patch((t) => ({ ...t, steps: [...t.steps, { label: e.label, ok: e.ok, ms: e.ms }] }));
            break;
          case "steer":
            patch((t) => ({ ...t, steps: [...t.steps, { label: `You: ${e.text}`, ok: true, ms: 0 }] }));
            break;
          case "approval":
            setAsk(e.question);
            break;
          case "finished":
            setAsk("");
            patch((t) => ({ ...t, status: e.status, message: e.message, ms: e.ms, instant: e.instant }));
            if (speak.current && e.message) {
              speechSynthesis.cancel();
              speechSynthesis.speak(new SpeechSynthesisUtterance(e.message));
            }
            break;
          case "voice":
            setVoice(e.phase);
            if (e.phase === "off") setVoiceKeyboard(false);
            if (e.phase === "hearing") speechSynthesis.cancel();
            if (e.phase !== "hearing") level.current = 0;
            break;
          case "level":
            level.current = e.v;
            indicator.current?.style.setProperty("--level", String(Math.min(1, Math.max(0, e.v))));
            break;
          case "error":
            setToast(e.message);
            break;
        }
      }),
      api.onView((v) => (v === "steer" ? startTyping() : (setPicker(false), setView("home"), setTyping(false), refresh()))),
    ];
    return () => offs.forEach((o) => o.then((f) => f()));
  }, []);

  useLayoutEffect(() => {
    if (!snap) return;
    speak.current = snap.config.voice_replies;
    const mq = matchMedia("(prefers-color-scheme: light)");
    const apply = () => {
      const t = snap.config.theme;
      document.documentElement.dataset.theme = t === "system" ? (mq.matches ? "light" : "dark") : t;
    };
    apply();
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [snap]);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(""), 9000);
    return () => clearTimeout(t);
  }, [toast]);

  const startTyping = () => {
    setTyping(true);
    api.steering(true);
  };
  const stopTyping = async (text?: string) => {
    setTyping(false);
    setDraft("");
    await api.steering(false);
    if (text?.trim()) await api.submit(text);
  };

  const task = tasks[tasks.length - 1];
  const running = task?.status === "running";
  const mood: Mood = useMemo(() => {
    if (voice === "hearing" || voice === "transcribing") return "listen";
    if (running) return state === "thinking" ? "think" : state === "acting" ? "act" : "wait";
    if (view === "bar" && task) return task.status === "failed" ? "bad" : task.status === "question" ? "wait" : "good";
    return voice === "listening" ? "listen" : "rest";
  }, [voice, running, state, view, task]);

  const panel = view === "settings" || tasks.length > 0;
  const notice = !!toast && !picker;
  const listening = !panel && !notice && !picker && !draft && !voiceKeyboard && voice !== "off";
  useLayoutEffect(() => {
    if (snap && view !== "bar") api.homeLayout(panel, picker, notice, listening);
  }, [snap, view, panel, picker, notice, listening]);

  if (!snap) return null;
  const mic = (
    <button
      type="button"
      className={`icon mic ${voice !== "off" ? "live" : ""}`}
      aria-pressed={voice !== "off"}
      title={voice !== "off" ? "Stop listening" : "Talk to SkyShot"}
      onClick={() => api.voice(voice === "off")}
    >
      <Icon name={voice !== "off" ? "stop" : draft.trim() || view === "bar" ? "mic" : "wave"} />
    </button>
  );
  const horizon = <Horizon mood={mood} level={level} beat={beat} />;
  const beacon = (
    <div ref={indicator} className={`beacon ${mood}`} data-tauri-drag-region aria-hidden="true">
      <svg viewBox="0 0 24 24"><path d="M4 5.5Q3 2 6.5 3.5L21 10Q23 11 20 12L14 14L11 21Q10 23 9 20Z" /></svg>
    </div>
  );
  if (listening) {
    return (
      <main className="overlay" data-tauri-drag-region>
        {beacon}
        <div className="pill" data-tauri-drag-region>
          <button className="icon" title="Type instead" onClick={() => setVoiceKeyboard(true)}><Icon name="type" /></button>
          <strong role="status" data-tauri-drag-region>{voice === "transcribing" ? "Transcribing" : "Listening"}</strong>
          {mic}
        </div>
      </main>
    );
  }

  if (view === "bar" && task) {
    const lastStep = task.steps[task.steps.length - 1];
    let title: string;
    let sub: string;
    if (running) {
      title = state === "acting" && lastStep ? lastStep.label : STATE_TEXT[state];
      if (state === "thinking" && lastStep) title = lastStep.label;
      sub = task.plan || task.goal;
    } else {
      title = task.message || OUTCOME[task.status as Outcome];
      const n = task.steps.length;
      sub = [task.message && OUTCOME[task.status as Outcome], n > 0 && `${n} action${n === 1 ? "" : "s"}`, secs(task.ms), task.instant && "no model needed"].filter(Boolean).join(" · ");
    }
    const phase: Record<RunState, string> = {
      thinking: "Thinking", acting: "Working", paused: "Paused", yielded: "Waiting",
      hearing: "Listening", approval: "Approval",
    };
    const status = ask ? "Approval" : voice === "hearing" ? "Listening"
      : running ? phase[state] : OUTCOME[task.status as Outcome];
    if (voice === "hearing") title = "Listening";
    if (toast) [title, sub] = [toast, "Voice"];

    return (
      <main className="overlay bar" data-tauri-drag-region>
        {beacon}
        <div className={`pill ${typing ? "editing" : ""}`} data-tauri-drag-region>
          {mic}
          {typing ? (
            <form className="bar-type" onSubmit={(e) => { e.preventDefault(); stopTyping(draft); }}>
              <input autoFocus aria-label="Message" value={draft} onChange={(e) => setDraft(e.target.value)} onKeyDown={(e) => e.key === "Escape" && stopTyping()} placeholder={running ? "Change what I'm doing" : "What next?"} />
              <button className="icon solid" title="Send"><Icon name="send" /></button>
            </form>
          ) : (
            <>
              <strong data-tauri-drag-region title={sub}>{status}</strong>
              <button className="icon" title="Type a message" onClick={startTyping}><Icon name="type" /></button>
              {running ? (
                <>
                  <button className="icon" title={state === "paused" ? "Resume" : "Pause"} onClick={() => api.pause(state !== "paused")}>
                    <Icon name={state === "paused" ? "play" : "pause"} />
                  </button>
                  <button className="icon solid" title="Stop (Esc twice)" onClick={() => api.stop()}><Icon name="stop" /></button>
                </>
              ) : (
                <>
                  <button className="icon" title="Open SkyShot" onClick={() => api.home()}><Icon name="expand" /></button>
                  <button className="icon" title={`Hide (${snap.hotkey} brings it back)`} onClick={() => api.hide()}><Icon name="close" /></button>
                </>
              )}
            </>
          )}
        </div>
        {!ask && !typing && title !== status && <p className="reply" role="status" title={sub}>{title}</p>}
        {ask && (
          <div className="ask" role="alertdialog" aria-label="Approval needed">
            <p>{ask}</p>
            <button className="btn" onClick={() => api.approve(false)}>Don't</button>
            <button className="btn primary" onClick={() => api.approve(true)}>Allow</button>
          </div>
        )}
      </main>
    );
  }

  const send = (text: string) => {
    if (!text.trim()) return;
    setDraft("");
    api.submit(text);
  };

  const modelPicker = snap.connected[snap.config.provider] ? (
    <ModelPicker snap={snap} save={save} open={picker} setOpen={setPicker} onPicked={() => prompt.current?.focus()} />
  ) : view !== "settings" && (
    <button className="chip" title="Connect a model" onClick={() => setView("settings")}>{panel ? "Connect a model" : "Connect"} <Icon name="down" size={15} /></button>
  );
  const close = <button type="button" className="icon" title="Close to tray" onClick={() => api.hide()}><Icon name="close" /></button>;
  const input = (
    <input
      ref={prompt}
      autoFocus
      aria-label="What should SkyShot do?"
      value={draft}
      onChange={(e) => setDraft(e.target.value)}
      placeholder={voice === "off" ? "What can I do for you?" : voice === "transcribing" ? "Transcribing…" : "Listening…"}
    />
  );
  const actions = (
    <>
      {mic}
      {draft.trim() && <button className="icon solid" title="Send" type="submit"><Icon name="send" /></button>}
    </>
  );

  if (!panel) {
    return (
      <main className={`launcher ${picker || notice ? "expanded" : ""}`} data-tauri-drag-region>
        <div className="strip" data-tauri-drag-region>
          {modelPicker}
          <form className="composer" onSubmit={(e) => { e.preventDefault(); send(draft); }}>
            {input}
            {actions}
          </form>
          <button className="icon" title="Settings" onClick={() => setView("settings")}><Icon name="gear" /></button>
          {close}
        </div>
        {notice && <p className="toast" role="alert">{toast}</p>}
      </main>
    );
  }
  return (
    <main className="home panel" data-tauri-drag-region>
      <header data-tauri-drag-region>
        {view === "settings" && <button className="icon" title="Back" onClick={() => setView("home")}><Icon name="back" /></button>}
        <h1 data-tauri-drag-region>{view === "settings" ? "Settings" : "SkyShot"}</h1>
        <span className="gap" data-tauri-drag-region />
        {modelPicker}
        {view !== "settings" && <button className="icon" title="Settings" onClick={() => setView("settings")}><Icon name="gear" /></button>}
        {close}
      </header>
      {view === "settings" ? (
        <Settings snap={snap} save={save} refresh={refresh} />
      ) : (
        <>
          <div className="feed">
            <History tasks={tasks} clear={() => { setTasks([]); api.forget(); }} />
          </div>
          <form className="composer" onSubmit={(e) => { e.preventDefault(); send(draft); }} data-tauri-drag-region>
            <div className="composer-row" data-tauri-drag-region>
              {input}
              {actions}
            </div>
          </form>
          {mood !== "rest" && horizon}
          {notice && <p className="toast" role="alert">{toast}</p>}
        </>
      )}
    </main>
  );
}

function History({ tasks, clear }: { tasks: Task[]; clear: () => void }) {
  const [open, setOpen] = useState<number | null>(tasks[tasks.length - 1]?.id ?? null);
  return (
    <div className="history">
      <div className="history-head">
        <h2>This session</h2>
        <button className="btn quiet" onClick={clear}>Clear</button>
      </div>
      {[...tasks].reverse().map((t) => (
        <article key={t.id} className={t.status}>
          <button className="row" aria-expanded={open === t.id} onClick={() => setOpen(open === t.id ? null : t.id)}>
            <span className="row-text">
              <span>{t.goal}</span>
              <small>{t.message || (t.status === "running" ? "Working" : OUTCOME[t.status])}</small>
            </span>
            <time>{secs(t.ms)}</time>
            {t.steps.length > 0 && <Icon name="down" size={16} />}
          </button>
          {open === t.id && t.steps.length > 0 && (
            <ol>
              {t.steps.map((s, i) => (
                <li key={i} className={s.ok ? "" : "bad"}>
                  <span>{s.label}</span>
                  {s.ms > 0 && <time>{secs(s.ms)}</time>}
                </li>
              ))}
            </ol>
          )}
        </article>
      ))}
    </div>
  );
}

function ModelPicker({ snap, save, open, setOpen, onPicked }: { onPicked: () => void; open: boolean; setOpen: (v: boolean) => void; snap: Snapshot; save: (c: Config) => Promise<void> }) {
  const { config, presets, connected } = snap;
  const [provider, setProvider] = useState(config.provider);
  const [list, setList] = useState<string[] | null>(null);
  const [err, setErr] = useState("");
  const [q, setQ] = useState("");
  const box = useRef<HTMLDivElement>(null);
  const usable = presets.filter((p) => connected[p.id] && (!p.local || p.id === config.provider || config.models[p.id]));
  const name = presets.find((p) => p.id === config.provider)?.name;

  useEffect(() => {
    if (!open) return;
    let live = true;
    setList(null);
    setErr("");
    api.connect(provider, "").then((l) => live && setList(l), (e) => live && setErr(String(e)));
    return () => { live = false; };
  }, [open, provider]);

  useEffect(() => {
    if (!open) return;
    const away = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !box.current?.contains(e.target as Node)) setOpen(false);
    };
    addEventListener("pointerdown", away);
    addEventListener("keydown", away);
    return () => { removeEventListener("pointerdown", away); removeEventListener("keydown", away); };
  }, [open]);

  const words = q.toLowerCase().split(/\s+/);
  const shown = (list ?? []).filter((m) => words.every((w) => m.toLowerCase().includes(w)));
  const pick = (m: string) => {
    save({ ...config, provider, models: { ...config.models, [provider]: m } });
    setOpen(false);
    setQ("");
    onPicked();
  };

  return (
    <div className="picker" ref={box}>
      <button className="chip" title={config.models[config.provider] || "Choose a model"} aria-expanded={open} onClick={() => { setProvider(config.provider); setOpen(!open); }}>
        <span className="wordmark">SkyShot</span>
        <span className="model-name">{config.models[config.provider] || `Pick a ${name} model`}</span>
        <Icon name="down" size={14} />
      </button>
      {open && (
        <div className="menu">
          {usable.length > 1 && <Choice value={provider} set={setProvider} options={usable.map((p) => [p.id, p.name])} />}
          <input
            autoFocus
            aria-label="Find a model"
            value={q}
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && (shown[0] || q.trim()) && pick(shown[0] ?? q.trim())}
            placeholder="Find a model, or type its exact name"
            spellCheck={false}
          />
          <div className="menu-list">
            {err ? <p className="note bad">{err}</p> : !list ? <p className="note">Loading models</p> : shown.length === 0 ? <p className="note">{q ? `Press Enter to use “${q}”` : "No models found"}</p> : null}
            {shown.map((m) => (
              <button key={m} className={provider === config.provider && m === config.models[provider] ? "on" : ""} onClick={() => pick(m)}>
                {m}
                {provider === config.provider && m === config.models[provider] && <Icon name="check" size={15} />}
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
