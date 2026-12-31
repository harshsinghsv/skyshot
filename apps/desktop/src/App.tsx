import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Select } from "./Select";
import { api, mine, Fresh, Config, Outcome, RunState, Snapshot, Speech, VoicePhase } from "./api";
import { Icon } from "./icons";
import { Logo, Mood } from "./Logo";
import { Choice, Settings, own } from "./Settings";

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
type Tab = "session" | "settings";

const secs = (ms: number) => (ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(1)} s`);

const STATE: Record<RunState, string> = {
  thinking: "Thinking", acting: "Working", paused: "Paused", yielded: "Your turn", hearing: "Listening", approval: "Approval",
};
const OUTCOME: Record<Outcome, string> = { done: "Done", failed: "Couldn't finish", stopped: "Stopped", question: "Question" };

/** Must match `transition` on .shell. */
const MORPH = 280;

export default function App() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [state, setState] = useState<RunState>("thinking");
  const [voice, setVoice] = useState<VoicePhase>("off");
  const [ask, setAsk] = useState("");
  const [open, setOpen] = useState(true);
  const [panel, setPanel] = useState<Tab | null>(null);
  const [seen, setSeen] = useState(true);
  const [draft, setDraft] = useState("");
  const [picker, setPicker] = useState(false);
  const [toast, setToast] = useState("");
  /** What voice last understood: null for nothing new, "" when no words came through. */
  const [heard, setHeard] = useState<string | null>(null);
  // What is being said, as it comes in.
  const [words, setWords] = useState("");
  const [toVoice, setToVoice] = useState(false);
  const [away, setAway] = useState(false);
  /** The microphone was clicked, and nothing here can hear yet. */
  const [offer, setOffer] = useState(false);
  const [tongue, setTongue] = useState("");
  const prompt = useRef<HTMLTextAreaElement>(null);
  const mark = useRef<HTMLDivElement>(null);
  const speak = useRef(false);

  const fresh = useFresh();
  const refresh = useCallback(async () => setSnap(await api.snapshot()), []);
  const speech = useSpeech(refresh, setToast);
  const save = useCallback(async (c: Config) => {
    setSnap((s) => s && { ...s, config: c });
    await api.saveConfig(c);
  }, []);

  /** Shrinks back to the pill. `back` returns the keyboard to the app the user came from. */
  const fold = (back: boolean) => {
    setOffer(false);
    setOpen(false);
    setPanel(null);
    setPicker(false);
    api.steering(false, back);
  };
  const type = () => {
    setPanel(null);
    setOpen(true);
    setSeen(true);
    api.steering(true, false);
  };
  const show = (tab: Tab, voice = false) => {
    setOffer(false);
    setPicker(false);
    setToVoice(voice);
    setPanel(tab);
    api.steering(true, false);
  };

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
            setOffer(false);
            setOpen(false);
            setPanel(null);
            setPicker(false);
            setToast("");
            setSeen(false);
            setSnap((s) => s && { ...s, unfinished: null });
            break;
          case "state":
            setState(e.state);
            if (e.state !== "approval") setAsk("");
            break;
          case "plan":
            patch((t) => ({ ...t, plan: e.text }));
            break;
          case "action":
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
            if (e.phase === "hearing") {
              speechSynthesis.cancel();
              setHeard(null);
              setWords("");
            }
            else mark.current?.style.setProperty("--level", "0");
            break;
          case "level":
            mark.current?.style.setProperty("--level", String(Math.min(1, Math.max(0, e.v))));
            break;
          case "words":
            setWords(e.text);
            break;
          case "heard":
            setHeard(e.text);
            break;
          case "unnamed":
            setToast(e.name_only ? "I heard you. Start with “SkyShot” and I’ll do it." : "That didn’t sound like it was for me. If it was, start with “SkyShot”.");
            break;
          case "error":
            setToast(e.message);
            break;
        }
      }),
      api.onCursor(setAway),
      api.onView((v) => {
        if (v === "steer") type();
        else {
          setPanel(null);
          setOpen(true);
          setSeen(true);
          refresh();
          prompt.current?.focus();
        }
      }),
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

  useEffect(() => {
    if (heard === null) return;
    const t = setTimeout(() => setHeard(null), 5000);
    return () => clearTimeout(t);
  }, [heard]);

  const task = tasks[tasks.length - 1];
  const running = task?.status === "running";
  const ended = !!task && !running && !seen;

  // A finished task stays up long enough to read. A question or a failure waits for the user.
  useEffect(() => {
    if (!ended || task.status === "failed" || task.status === "question") return;
    const t = setTimeout(() => setSeen(true), 8000 + task.message.length * 45);
    return () => clearTimeout(t);
  }, [ended, task]);

  const cut = !running && !ask && !panel ? snap?.unfinished : null;
  const pickUp = (yes: boolean) => {
    setSnap((s) => s && { ...s, unfinished: null });
    api.pickUp(yes);
  };
  const mode = ask || cut || offer ? "ask" : panel ? "panel" : open ? "card" : "pill";

  // Clicking elsewhere puts an unused card away.
  useEffect(() => {
    if (mode !== "card" || draft.trim()) return;
    const away = () => fold(false);
    addEventListener("blur", away);
    return () => removeEventListener("blur", away);
  }, [mode, draft]);

  useEffect(() => {
    if (picker || (mode !== "card" && mode !== "panel" && !offer)) return;
    const key = (e: KeyboardEvent) => e.key === "Escape" && fold(true);
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [mode, picker, offer]);

  useLayoutEffect(() => {
    const p = prompt.current;
    if (!p) return;
    p.style.height = "0";
    p.style.height = `${Math.min(p.scrollHeight, 136)}px`;
  }, [draft, mode, snap]);

  const mood: Mood = useMemo(() => {
    if (voice === "hearing" || voice === "transcribing") return "listen";
    if (running) return state === "thinking" ? "think" : state === "acting" ? "act" : "wait";
    if (ended) return task.status === "failed" ? "bad" : task.status === "question" ? "wait" : "good";
    return voice === "listening" || voice === "waiting" ? "listen" : "rest";
  }, [voice, running, state, ended, task]);

  const waiting = voice === "listening" && !running;
  const speaking = voice === "hearing" || voice === "transcribing";
  const reply = mode === "panel" || mode === "ask" ? "" : speaking && mode === "pill" && words ? words : voice === "hearing" ? "" : toast
    || (mode === "card" ? ""
      : heard ? `“${heard}”`
      : speech.news && voice === "off" && !running && !ended ? "Voice is ready. Press the wave button and talk."
      : running ? (state === "yielded" ? "You have the mouse. I'll wait." : "")
      : waiting && heard === "" ? "I didn't catch that. Try again."
      : ended ? task.message
      : waiting && !tasks.length ? "Say what you need. I start when you pause."
      : voice === "waiting" && !running && !tasks.length ? "Say “SkyShot”, then what you need." : "");
  const { face, size, low } = useMorph(mode, reply, !!snap);

  if (!snap) return null;

  const send = async (text: string) => {
    if (!text.trim()) return;
    setDraft("");
    setOpen(false);
    if (running) await api.steering(false, true);
    api.submit(text);
  };
  const connected = snap.connected[snap.config.provider];
  const updating = fresh.percent !== null;
  const micOn = voice !== "off";
  const talk = () => {
    if (!micOn && !snap.voice_by) {
      // They picked a service that isn't set up yet, or it's already on its way.
      if (snap.config.stt_provider && snap.config.stt_provider !== "local" || speech.percent !== null) return show("settings", true);
      return setOffer(true);
    }
    if (!micOn && mode === "card" && !draft.trim()) fold(true);
    api.voice(!micOn);
  };
  const mic = (cls = "") => (
    <button type="button" className={`icon ${cls} ${micOn ? "live" : ""}`} aria-pressed={micOn} title={micOn ? "Stop listening" : "Talk to SkyShot"}
      onClick={talk}>
      <Icon name={micOn ? "stop" : "wave"} />
    </button>
  );

  let label = "SkyShot";
  if (voice === "hearing") label = "Listening";
  else if (voice === "transcribing") label = "Got it";
  else if (running) label = STATE[state];
  else if (ended) label = OUTCOME[task.status as Outcome];
  else if (updating) label = `Updating ${fresh.percent}%`;
  else if (speech.percent !== null) label = `Voice ${speech.percent}%`;
  else if (voice === "listening") label = "Listening";
  else if (voice === "waiting") label = "Say “SkyShot”";
  else if (!connected) label = "Connect";
  const detail = running ? task.steps[task.steps.length - 1]?.label || task.plan || task.goal
    : ended ? [`${task.steps.length} action${task.steps.length === 1 ? "" : "s"}`, secs(task.ms), task.instant && "no model needed"].filter(Boolean).join(" · ")
    : `${snap.hotkey} opens SkyShot`;

  let content;
  if (cut) {
    content = (
      <div className="ask-in" role="alertdialog" aria-label="Unfinished task" data-tauri-drag-region>
        <p>SkyShot closed in the middle of this:{"\n"}“{cut}”</p>
        <div>
          <button className="btn" onClick={() => pickUp(false)}>Drop it</button>
          <button className="btn primary" onClick={() => pickUp(true)}>Go on</button>
        </div>
      </div>
    );
  } else if (ask) {
    content = (
      <div className="ask-in" role="alertdialog" aria-label="Approval needed" data-tauri-drag-region>
        <p>{ask}{micOn && !snap.config.name_only && <small>Click, or say “SkyShot, yes”</small>}</p>
        <div>
          <button className="btn" onClick={() => api.approve(false)}>Don't</button>
          <button className="btn primary" onClick={() => api.approve(true)}>Allow</button>
        </div>
      </div>
    );
  } else if (offer) {
    const lang = snap.languages.find((l) => l.code === tongue) ?? mine(snap.languages);
    content = (
      <div className="ask-in" role="dialog" aria-label="Set up voice" data-tauri-drag-region>
        <p>Which language do you speak to SkyShot? It's a free download of {lang.size} MB, once.
          <small>What you say stays on this computer. Or <button className="link" onClick={() => show("settings", true)}>use an online service</button> with a key.</small>
        </p>
        <Select label="Your language" value={lang.code} set={setTongue} options={snap.languages.map((l) => ({ id: l.code, name: l.name, hint: own(l.code) !== l.name ? own(l.code) : "" }))} />
        <div>
          <button className="btn" onClick={() => fold(true)}>Not now</button>
          <button className="btn primary" onClick={() => { fold(true); speech.get(lang.code); }}>{lang.here ? "Use it" : "Download"}</button>
        </div>
      </div>
    );
  } else if (mode === "panel") {
    content = (
      <div className="panel-in">
        <header data-tauri-drag-region>
          <Choice value={panel!} set={setPanel} options={[["session", "Session"], ["settings", "Settings"]]} />
          <button className="icon" title="Close" onClick={() => fold(true)}><Icon name="close" /></button>
        </header>
        {panel === "settings" ? <Settings snap={snap} save={save} refresh={refresh} toVoice={toVoice} fresh={fresh} speech={speech} />
          : <div className="feed"><History tasks={tasks} clear={() => { setTasks([]); api.forget(); }} /></div>}
      </div>
    );
  } else if (mode === "card") {
    content = (
      <form className="card-in" onSubmit={(e) => { e.preventDefault(); send(draft); }} data-tauri-drag-region>
        <textarea
          ref={prompt}
          autoFocus
          rows={1}
          aria-label={running ? "Change what SkyShot is doing" : "What should SkyShot do?"}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); send(draft); } }}
          placeholder={running ? "Change what I'm doing" : "What can I do for you?"}
        />
        <div className="tools" data-tauri-drag-region>
          {connected ? <ModelPicker snap={snap} save={save} open={picker} setOpen={setPicker} onPicked={() => prompt.current?.focus()} />
            : <button type="button" className="chip" onClick={() => show("settings")}>Connect a model</button>}
          <span className="gap" data-tauri-drag-region />
          <button type="button" className="icon" title="Session and settings" onClick={() => show(connected ? "session" : "settings")}><Icon name="gear" /></button>
          {mic()}
          <button className="icon solid" title="Send" type="submit" disabled={!draft.trim()}><Icon name="send" /></button>
        </div>
        {(speech.percent !== null || speech.error || speech.news && !micOn) && !updating && !running && !picker ? (
          <div className="news" role="status">
            <p className={speech.error ? "bad" : ""}>{speech.percent !== null ? "Getting voice ready" : speech.error || "Voice is ready"}</p>
            {speech.percent !== null ? <time>{speech.percent}%</time> : <button type="button" className="btn" onClick={speech.error ? () => speech.get(speech.lang) : talk}>{speech.error ? "Try again" : "Talk"}</button>}
            {speech.percent !== null && <i style={{ scale: `${speech.percent / 100} 1` }} />}
          </div>
        ) : fresh.version && !running && !picker && (
          <div className="news" role="status">
            <p className={fresh.error && !updating ? "bad" : ""}>{updating ? `Getting SkyShot ${fresh.version}` : fresh.error || `SkyShot ${fresh.version} is ready`}</p>
            {updating ? <time>{fresh.percent}%</time> : <button type="button" className="btn" onClick={fresh.install}>{fresh.error ? "Try again" : "Update"}</button>}
            {updating && <i style={{ scale: `${fresh.percent! / 100} 1` }} />}
          </div>
        )}
      </form>
    );
  } else {
    content = (
      <div className={reply ? "talk" : "bar"} data-tauri-drag-region>
      <div className="pill-in" title={detail} data-tauri-drag-region>
        <div className="swap" data-tauri-drag-region>
          <strong role="status">{label}</strong>
          <span className="more">
            <button className="icon" title={running ? "Type a change" : "Type"} onClick={type}><Icon name="type" /></button>
            {running ? (
              <>
                <button className={`icon ${micOn ? "live" : ""}`} aria-pressed={micOn} title={micOn ? "Stop listening" : "Talk to SkyShot"} onClick={talk}><Icon name="mic" /></button>
                <button className="icon" title={state === "paused" ? "Resume" : "Pause"} onClick={() => api.pause(state !== "paused")}><Icon name={state === "paused" ? "play" : "pause"} /></button>
              </>
            ) : (
              <>
                <button className="icon" title="Session and settings" onClick={() => show(connected ? "session" : "settings")}><Icon name="gear" /></button>
                <button className="icon" title={`Hide (${snap.hotkey} brings it back)`} onClick={() => api.hide()}><Icon name="close" /></button>
              </>
            )}
          </span>
        </div>
        {running ? <button className="icon solid" title="Stop (Esc twice)" onClick={() => api.stop()}><Icon name="stop" /></button> : mic("solid")}
      </div>
      {reply && <p className={`reply ${toast && reply === toast ? "bad" : ""}`} role={toast && reply === toast ? "alert" : "status"}>{reply}</p>}
      </div>
    );
  }

  return (
    <main className={low ? "low" : ""}>
      <div className={`shell ${mode}`} style={size}>
        <Logo ref={mark} mood={mood} beat={running ? task.steps.length : 0} away={away} />
        <div className="face" key={mode} ref={face}>{content}</div>
      </div>
    </main>
  );
}

/** Looks for a newer SkyShot at the start and every few hours, and installs it when asked. */
function useFresh(): Fresh {
  const [version, setVersion] = useState("");
  const [percent, setPercent] = useState<number | null>(null);
  const [error, setError] = useState("");
  const check = useCallback(async () => {
    setError("");
    setVersion((await api.updateCheck()) ?? "");
  }, []);
  const install = useCallback(async () => {
    setError("");
    setPercent(0);
    try {
      await api.updateInstall();
    } catch (e) {
      setError(String(e));
    }
    setPercent(null);
  }, []);
  useEffect(() => {
    // Being offline is no news, so only a check the user asks for reports trouble.
    const quiet = () => { check().catch(() => {}); };
    quiet();
    const t = setInterval(quiet, 4 * 3600e3);
    const off = api.onUpdate(setPercent);
    return () => { clearInterval(t); off.then((f) => f()); };
  }, [check]);
  return { version, percent, error, check, install };
}

/** Fetches speech for this computer. It goes on whatever is showing in the meantime. */
function useSpeech(refresh: () => Promise<void>, tell: (problem: string) => void): Speech {
  const [percent, setPercent] = useState<number | null>(null);
  const [error, setError] = useState("");
  const [news, setNews] = useState(false);
  const [lang, setLang] = useState("");
  useEffect(() => {
    const offs = [api.onSpeech(setPercent), api.onEngine((e) => { if (e.type === "voice" && e.phase !== "off") setNews(false); })];
    return () => offs.forEach((o) => o.then((f) => f()));
  }, []);
  const run = useCallback(async (f: () => Promise<void>, got: boolean) => {
    setError("");
    setNews(false);
    try {
      await f();
      setNews(got);
    } catch (e) {
      setError(String(e));
      if (got) tell(String(e));
    }
    setPercent(null);
    await refresh();
  }, [refresh, tell]);
  const get = useCallback((l: string) => { setLang(l); setPercent(0); return run(() => api.speechGet(l), true); }, [run]);
  const remove = useCallback((l: string) => run(() => api.speechRemove(l), false), [run]);
  return { percent, error, news, lang, get, remove };
}

/**
 * Measures what is showing, animates the shell to that size, and fits the window around it.
 * The window grows before the animation and shrinks after it, so nothing is ever cut off.
 */
function useMorph(mode: string, reply: string, ready: boolean) {
  const face = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<{ width: number; height: number }>();
  const [low, setLow] = useState(false);
  const now = useRef([0, 0]);
  const timer = useRef(0);

  useLayoutEffect(() => {
    if (!ready || !face.current) return;
    const measure = () => {
      const f = face.current;
      if (!f) return;
      const { offsetWidth: width, offsetHeight: height } = f;
      setSize((s) => (s?.width === width && s.height === height ? s : { width, height }));
      // Room for the shadow: 14 at each side, 8 above and 18 below.
      const want = [width + 28, height + 26];
      const fit = ([w, h]: number[]) => {
        now.current = [w, h];
        api.fit(w, h).then(setLow);
      };
      const [w, h] = now.current;
      clearTimeout(timer.current);
      if (want[0] > w || want[1] > h) fit([Math.max(want[0], w), Math.max(want[1], h)]);
      if (want[0] < now.current[0] || want[1] < now.current[1]) timer.current = window.setTimeout(() => fit(want), MORPH + 40);
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(face.current);
    return () => ro.disconnect();
  }, [mode, reply, ready]);

  return { face, size, low };
}

function History({ tasks, clear }: { tasks: Task[]; clear: () => void }) {
  const [open, setOpen] = useState<number | null>(tasks[tasks.length - 1]?.id ?? null);
  if (!tasks.length) return <p className="empty">Nothing yet. What you ask for shows up here.</p>;
  return (
    <div className="history">
      <div className="history-head">
        <h2>{tasks.length} task{tasks.length === 1 ? "" : "s"}</h2>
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
  const best = snap.tested[provider];
  const shown = (list ?? []).filter((m) => words.every((w) => m.toLowerCase().includes(w))).sort((a, b) => +(b === best) - +(a === best));
  const pick = (m: string) => {
    save({ ...config, provider, models: { ...config.models, [provider]: m } });
    setOpen(false);
    setQ("");
    onPicked();
  };

  return (
    <div className="picker" ref={box}>
      <button type="button" className="chip" title={config.models[config.provider] || "Choose a model"} aria-expanded={open} onClick={() => { setProvider(config.provider); setOpen(!open); }}>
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
            onKeyDown={(e) => {
              if (e.key !== "Enter") return;
              e.preventDefault(); // it sits inside the prompt's form
              if (shown[0] || q.trim()) pick(shown[0] ?? q.trim());
            }}
            placeholder="Find a model, or type its exact name"
            spellCheck={false}
          />
          <div className="menu-list">
            {err ? <p className="note bad">{err}</p> : !list ? <p className="note">Loading models</p> : shown.length === 0 ? <p className="note">{q ? `Press Enter to use “${q}”` : "No models found"}</p> : null}
            {shown.map((m) => (
              <button type="button" key={m} className={provider === config.provider && m === config.models[provider] ? "on" : ""} onClick={() => pick(m)}>
                {m}
                {m === best && <span className="tag ok">Suggested</span>}
                {provider === config.provider && m === config.models[provider] && <Icon name="check" size={15} />}
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
