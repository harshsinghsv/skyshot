import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Effort = "instant" | "balanced" | "deep";

export interface Config {
  provider: string;
  models: Record<string, string>;
  bases: Record<string, string>;
  effort: Effort;
  vision: boolean;
  ask_first: boolean;
  voice_replies: boolean;
  name_only: boolean;
  stt_provider: string;
  stt_model: string;
  /** The language to listen for when speech is worked out on this computer. */
  speech_lang: string;
  theme: "system" | "dark" | "light";
}

export interface Preset {
  id: string;
  name: string;
  base: string;
  key_url: string;
  local: boolean;
  /** Signs in with an account instead of a key. */
  sign_in: boolean;
  stt: string;
}

export interface Snapshot {
  config: Config;
  presets: Preset[];
  /** The model to suggest, by provider. */
  tested: Record<string, string>;
  connected: Record<string, boolean>;
  hotkey: string;
  key_store: string;
  version: string;
  running: boolean;
  voice: boolean;
  /** Id of the service that turns speech into text. Empty when none is set up. */
  voice_by: string;
  /** Whose ChatGPT plan is in use. */
  account: string;
  /** The languages that can be understood on this computer, once fetched. By name. */
  languages: Language[];
  /** A task that was cut off when SkyShot closed. */
  unfinished: string | null;
}

export type RunState = "thinking" | "acting" | "paused" | "yielded" | "hearing" | "approval";
export type VoicePhase = "off" | "waiting" | "listening" | "hearing" | "transcribing";
export type Outcome = "done" | "failed" | "stopped" | "question";

export type EngineEvent =
  | { type: "started"; id: number; goal: string; model: string }
  | { type: "state"; state: RunState }
  | { type: "plan"; text: string }
  | { type: "action"; n: number; label: string; ok: boolean; ms: number }
  | { type: "steer"; text: string }
  | { type: "approval"; question: string }
  | { type: "finished"; status: Outcome; message: string; ms: number; actions: number; instant: boolean }
  | { type: "voice"; phase: VoicePhase }
  | { type: "level"; v: number }
  | { type: "heard"; text: string }
  | { type: "words"; text: string }
  | { type: "unnamed"; name_only: boolean }
  | { type: "error"; message: string };

/** `version` is the newer one, once found. `percent` is null unless it is being fetched. */
export interface Fresh {
  version: string;
  percent: number | null;
  error: string;
  check: () => Promise<void>;
  install: () => Promise<void>;
}

export interface Language {
  code: string;
  name: string;
  /** Its download in MB. */
  size: number;
  /** On this computer already. */
  here: boolean;
}

/** The language on that list which this computer is set to, or English. */
export function mine(all: Language[]): Language {
  const same: Record<string, string> = { "zh-cn": "zh-Hans", "zh-sg": "zh-Hans", zh: "zh-Hans", "zh-tw": "zh-Hant", "zh-hk": "yue", nb: "no-Bokmål", nn: "no-Nynorsk", no: "no-Bokmål", uz: "uz-Latn" };
  for (const l of navigator.languages) {
    const [full, short] = [l.toLowerCase(), l.split("-")[0].toLowerCase()];
    const hit = [full, short].map((c) => all.find((x) => x.code.toLowerCase() === (same[c] ?? c).toLowerCase())).find(Boolean);
    if (hit) return hit;
  }
  return all.find((x) => x.code === "en")!;
}

/** Speech for this computer. `percent` is null unless it is being fetched. */
export interface Speech {
  percent: number | null;
  error: string;
  /** It came in just now, and hasn't been used yet. */
  news: boolean;
  /** The language asked for last. */
  lang: string;
  /** Switches to a language, and fetches it first if need be. */
  get: (lang: string) => Promise<void>;
  remove: (lang: string) => Promise<void>;
}

export const api = {
  snapshot: () => invoke<Snapshot>("snapshot"),
  saveConfig: (config: Config) => invoke<void>("save_config", { config }),
  connect: (provider: string, key: string) => invoke<string[]>("connect", { provider, key }),
  signIn: () => invoke<string[]>("sign_in"),
  signInCancel: () => invoke<void>("sign_in_cancel"),
  disconnect: (provider: string) => invoke<void>("disconnect", { provider }),
  submit: (text: string) => invoke<void>("submit", { text }),
  pickUp: (yes: boolean) => invoke<void>("pick_up", { yes }),
  stop: () => invoke<void>("stop"),
  pause: (on: boolean) => invoke<void>("pause", { on }),
  approve: (yes: boolean) => invoke<void>("approve", { yes }),
  voice: (on: boolean) => invoke<void>("voice", { on }),
  forget: () => invoke<void>("forget"),
  steering: (on: boolean, back: boolean) => invoke<void>("steering", { on, back }),
  /** Fits the window around what is showing. True when it sits in the lower half of the screen. */
  fit: (width: number, height: number) => invoke<boolean>("fit", { width, height }),
  hide: () => invoke<void>("hide"),
  keyPage: (provider: string) => invoke<void>("key_page", { provider }),
  speechGet: (lang: string) => invoke<void>("speech_get", { lang }),
  speechCancel: () => invoke<void>("speech_cancel"),
  speechRemove: (lang: string) => invoke<void>("speech_remove", { lang }),
  onSpeech: (f: (percent: number) => void) => listen<number>("speech", (e) => f(e.payload)),
  updateCheck: () => invoke<string | null>("update_check"),
  updateInstall: () => invoke<void>("update_install"),
  onUpdate: (f: (percent: number) => void) => listen<number>("update", (e) => f(e.payload)),
  onEngine: (f: (e: EngineEvent) => void) => listen<EngineEvent>("engine", (e) => f(e.payload)),
  /** Whether the cursor has left the logo. */
  onCursor: (f: (out: boolean) => void) => listen<boolean>("cursor", (e) => f(e.payload)),
  onView: (f: (v: string) => void) => listen<string>("view", (e) => f(e.payload)),
};
