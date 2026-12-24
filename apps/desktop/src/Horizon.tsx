import { useEffect, useRef } from "react";

export type Mood = "rest" | "listen" | "think" | "act" | "wait" | "good" | "bad";

/**
 * The horizon: a flat line at rest, your voice when you speak, a travelling glow while
 * the model thinks, and a ripple for every action. `level` and `beat` are refs so that
 * 16 updates a second never re-render React.
 */
export function Horizon({ mood, level, beat }: { mood: Mood; level: React.RefObject<number>; beat: React.RefObject<number> }) {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const cv = ref.current!;
    const cx = cv.getContext("2d")!;
    const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
    let raf = 0;
    let amp = 0;
    let drawn = "";

    const frame = (t: number) => {
      raf = requestAnimationFrame(frame);
      const dpr = devicePixelRatio;
      const w = cv.clientWidth;
      const h = cv.clientHeight;
      const css = getComputedStyle(cv);
      const sky = css.getPropertyValue("--sky").trim();
      const sun = css.getPropertyValue("--sun").trim();
      const line = css.getPropertyValue("--line").trim();

      const since = t - beat.current;
      const ripple = mood === "act" || mood === "think" ? Math.max(0, 1 - since / 520) : 0;
      const target = mood === "listen" ? 0.06 + level.current * 0.94 : 0;
      amp += (target - amp) * 0.22;

      // Nothing moves at rest, so don't repaint at rest.
      const still = mood !== "listen" && mood !== "think" && ripple === 0 && amp < 0.01;
      const key = `${mood}${w}${h}${sky}${dpr}`;
      if (still && key === drawn) return;
      drawn = still ? key : "";

      if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {
        cv.width = Math.round(w * dpr);
        cv.height = Math.round(h * dpr);
      }
      cx.setTransform(dpr, 0, 0, dpr, 0, 0);
      cx.clearRect(0, 0, w, h);
      const mid = h / 2;

      const g = cx.createLinearGradient(0, 0, w, 0);
      if (mood === "rest") {
        g.addColorStop(0, "transparent");
        g.addColorStop(0.5, line);
        g.addColorStop(1, "transparent");
      } else if (mood === "think" && !calm) {
        const p = (t / 1500) % 1.3;
        const at = (x: number) => Math.min(1, Math.max(0, x));
        g.addColorStop(0, line);
        g.addColorStop(at(p - 0.25), line);
        g.addColorStop(at(p - 0.08), sky);
        g.addColorStop(at(p), sun);
        g.addColorStop(at(p + 0.03), line);
        g.addColorStop(1, line);
      } else {
        const c = mood === "bad" ? css.getPropertyValue("--bad").trim() : mood === "wait" ? sun : sky;
        g.addColorStop(0, "transparent");
        g.addColorStop(0.2, c);
        g.addColorStop(0.5, mood === "good" || mood === "listen" || mood === "act" ? sun : c);
        g.addColorStop(0.8, c);
        g.addColorStop(1, "transparent");
      }
      cx.strokeStyle = g;
      cx.lineWidth = 1.6;
      cx.lineJoin = "round";
      cx.beginPath();
      for (let x = 0; x <= w; x += 3) {
        const u = x / w;
        const env = Math.sin(Math.PI * u) ** 2;
        const voice = calm ? 0 : amp * env * (Math.sin(u * 26 + t / 120) * 0.6 + Math.sin(u * 47 - t / 90) * 0.4);
        const d = Math.abs(u - 0.5) * 2;
        const front = 1 - ripple;
        const wave = calm ? 0 : ripple * Math.exp(-(((d - front) * 9) ** 2)) * 0.7;
        const y = mid - (voice + wave) * (mid - 2);
        x === 0 ? cx.moveTo(x, y) : cx.lineTo(x, y);
      }
      cx.stroke();
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  }, [mood, level, beat]);

  return <canvas ref={ref} className="horizon" aria-hidden="true" />;
}
