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
  stt_provider: string;
  stt_model: string;
  theme: "system" | "dark" | "light";
}

export interface Preset {
  id: string;
  name: string;
  base: string;
  key_url: string;
  local: boolean;
  stt: string;
}

export interface Snapshot {
  config: Config;
  presets: Preset[];
  connected: Record<string, boolean>;
  hotkey: string;
  key_store: string;
  running: boolean;
  voice: boolean;
  /** Id of the service that turns speech into text. Empty when none is set up. */
  voice_by: string;
}

export type RunState = "thinking" | "acting" | "paused" | "yielded" | "hearing" | "approval";
export type VoicePhase = "off" | "listening" | "hearing" | "transcribing";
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
  | { type: "error"; message: string };

export const api = {
  snapshot: () => invoke<Snapshot>("snapshot"),
  saveConfig: (config: Config) => invoke<void>("save_config", { config }),
  connect: (provider: string, key: string) => invoke<string[]>("connect", { provider, key }),
  disconnect: (provider: string) => invoke<void>("disconnect", { provider }),
  submit: (text: string) => invoke<void>("submit", { text }),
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
  onEngine: (f: (e: EngineEvent) => void) => listen<EngineEvent>("engine", (e) => f(e.payload)),
  onView: (f: (v: string) => void) => listen<string>("view", (e) => f(e.payload)),
};
