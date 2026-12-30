import { Ref } from "react";

export type Mood = "rest" | "listen" | "think" | "act" | "wait" | "good" | "bad";

const SPARKS = ["M2 12h2v-1h3v2H5v1H2z", "M1 5h3v1h2v2H3V7H1z", "M7 0h2v2h1v2H8V3H7z", "M15 1h2v2h-1v2h-2V3h1z"];

/**
 * The SkyShot logo on a piece of sky. Its click sparks say what is going on: they run round
 * while the model thinks, go off with every action, and follow your voice. The cursor is `away`
 * while it is out on the screen, doing the work.
 */
export function Logo({ ref, mood, beat, away }: { ref: Ref<HTMLDivElement>; mood: Mood; beat: number; away: boolean }) {
  return (
    <div ref={ref} className={`mark ${mood} ${away ? "away" : ""}`} data-tauri-drag-region aria-hidden="true">
      <svg viewBox="0 0 29 28" shapeRendering="crispEdges">
        <g key={beat} className="sparks">{SPARKS.map((d) => <path key={d} d={d} />)}</g>
        <g className="arrow">
        <path fill="#111315" d="M8 6h3v1h2v1h2v1h2v1h2v1h2v1h2v1h2v1h2v3h-6v1h-3v3h-1v3h-1v3h-3v-2h-1v-3h-1v-3h-1v-3h-1v-3H9v-3H8z" />
        <path fill="#fff" d="M10 9h3v1h2v1h2v1h2v1h2v1h2v1h-4v1h-3v4h-1v2h-1v-3h-1v-3h-1v-3h-1v-2h-1z" />
        <path fill="#a4b2c8" d="M14 16h2v4h-1v2h-1zm2-2h5v1h-2v1h-3z" />
        </g>
      </svg>
    </div>
  );
}
