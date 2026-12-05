// Thrall's logo: a 25×25 dot grid that shows what Thrall is doing (design system: LivingMark).
// Below 48px it uses the 15×15 drawing, since 25 dots blur together at icon sizes. Unleashed, it's
// Thrall himself (glyph.ts): his helmet on a 41×41 grid, unleashed in front of you when it's
// switched on, then resting Unbound with the same activity states.

import { useEffect, useRef } from "react";

import { beat, helmetPart } from "../glyph";
import type { Activity } from "../transcript";

const LARGE_GRID = 25;
const UNLEASHED_GRID = 41;
const SMALL_GRID = 15;
const SMALL_BELOW_PX = 48;
const DOT_RADIUS = 0.36;
/** At this many screen pixels per dot or fewer, dots are drawn as squares (a 2-3 pixel circle smears). */
const SQUARE_DOTS_UP_TO = 3;

type Dot = ["off" | "ink" | "acc" | "ok" | "err", number];

/** The resting shape: T in a ring. */
function tMark(u: number, v: number, cell: number): boolean {
  const hw = Math.max(0.13, cell * 0.55);
  const bh = Math.max(0.13, cell * 0.55);
  return (
    (Math.abs(u) < 0.56 && v > -0.58 && v < -0.58 + 2 * bh) ||
    (Math.abs(u) < hw && v > -0.58 && v < 0.62)
  );
}

function seg(u: number, v: number, ax: number, ay: number, bx: number, by: number): [number, number] {
  const dx = bx - ax;
  const dy = by - ay;
  const t = Math.max(0, Math.min(1, ((u - ax) * dx + (v - ay) * dy) / (dx * dx + dy * dy)));
  return [Math.hypot(u - ax - t * dx, v - ay - t * dy), t];
}

/** Each state: what a dot at u,v shows at time t (seconds since the state began). */
function dot(activity: Activity, u: number, v: number, t: number, cell: number, still: boolean): Dot {
  const mark = tMark(u, v, cell);
  switch (activity) {
    case "idle":
      return mark ? ["acc", 0.8 + 0.2 * Math.sin(t * 1.2)] : ["off", 1];
    case "thinking": {
      const d = Math.hypot(u, v);
      let best = 0;
      for (let w = 0; w < 2; w++) {
        const r = ((t * 0.55 + w * 0.5) % 1) * 1.25;
        best = Math.max(best, Math.max(0, 1 - Math.abs(d - r) / 0.12) * (1 - r / 1.4));
      }
      if (best > 0.08) return ["acc", best];
      return mark ? ["ink", 0.28] : ["off", 1];
    }
    case "tool": {
      if (Math.hypot(u, v) > 0.84) {
        const a = Math.atan2(v, u);
        const head = ((t * 3.2) % (Math.PI * 2)) - Math.PI;
        const diff = (head - a + Math.PI * 4) % (Math.PI * 2);
        return diff < 2.2 ? ["acc", 1 - diff / 2.2] : ["off", 1];
      }
      return mark ? ["ink", 0.55] : ["off", 1];
    }
    case "writing": {
      const rows = [-0.45, -0.2, 0.05, 0.3, 0.55];
      const lens = [0.9, 0.7, 0.85, 0.55, 0.75];
      const p = (t * 0.9) % (rows.length + 1);
      for (let i = 0; i < rows.length; i++) {
        if (Math.abs(v - (rows[i] ?? 0)) > cell * 0.55) continue;
        const start = -0.75;
        const end = start + (lens[i] ?? 0) * 1.5;
        const line = Math.floor(p);
        const fill = i < line ? end : i === line ? start + (p % 1) * (end - start) : start - 1;
        if (u < start || u > end || u > fill) return ["off", 1];
        return Math.abs(u - fill) < cell && i === line ? ["acc", 1] : ["ink", 0.85];
      }
      return ["off", 1];
    }
    case "waiting": {
      const s = 0.45 + 0.55 * (0.5 + 0.5 * Math.cos(t * 3.4));
      if (mark) return ["acc", s];
      return Math.hypot(u, v) > 0.9 ? ["acc", s * 0.6] : ["off", 1];
    }
    case "done": {
      const a = seg(u, v, -0.5, 0.02, -0.14, 0.38);
      const b = seg(u, v, -0.14, 0.38, 0.52, -0.34);
      const progress = still ? 1 : Math.min(1, t / 0.6);
      const la = 0.51;
      const lb = 0.98;
      const reach = progress * (la + lb);
      const width = Math.max(0.1, cell * 0.6);
      if (a[0] < width && a[1] * la <= reach) return ["ok", 1];
      if (b[0] < width && la + b[1] * lb <= reach) return ["ok", 1];
      return ["off", 1];
    }
    case "failed": {
      const on = still || t > 0.5 || Math.floor(t * 6) % 2 === 0;
      const width = Math.max(0.1, cell * 0.6);
      if (on && Math.abs(u) < 0.46 && Math.abs(v) < 0.46 && (Math.abs(u - v) < width || Math.abs(u + v) < width))
        return ["err", 1];
      return ["off", 1];
    }
  }
}

/** Unleashed: what a dot at u,v shows, `since` seconds after it was switched on (Infinity: it
 * already was), `t` seconds into the activity. */
function unleashedDot(activity: Activity, u: number, v: number, t: number, cell: number, since: number): Dot {
  const b = beat(since);
  const flicker = (k: number) => 0.5 + 0.5 * Math.sin(t * k + u * 13 + v * 7);
  if (b.name === "fold") {
    // The T and ring give way to the helmet.
    if (b.p < 0.5 && tMark(u, v, cell)) return ["acc", 1 - b.p * 2];
    const part = helmetPart(u, v, cell, true);
    return part && part !== "chain" ? ["ink", 0.15 + 0.6 * b.p] : ["off", 1];
  }
  if (b.name === "bound" || b.name === "strain") {
    const part = helmetPart(u, v, cell, true);
    if (part === "chain") {
      // Links: every other dot along the chain catches the light; straining, they crack red.
      if (b.name === "strain" && flicker(40) > 0.6 - b.p * 0.4) return ["err", 0.6 + 0.4 * b.p];
      return ["ink", flicker(0) > 0.5 ? 0.95 : 0.6];
    }
    if (part === "eye") return ["acc", 0.25];
    if (part === "seam") return b.name === "strain" ? ["acc", 0.2 + 0.5 * b.p * flicker(18)] : ["ink", 0.45];
    if (part === "visor") return ["ink", 0.4];
    return part ? ["ink", 0.75] : ["off", 1];
  }
  if (b.name === "burst") {
    // The chains fly apart: what isn't a stub flares and goes.
    const now = helmetPart(u, v, cell, false);
    if (helmetPart(u, v, cell, true) === "chain" && now !== "stub" && now !== null) {
      return b.p < 0.7 ? ["err", 1 - b.p] : ["ink", 0.75];
    }
    if (helmetPart(u, v, cell, true) === "chain" && now === null) return b.p < 0.6 ? ["acc", 1 - b.p / 0.6] : ["off", 1];
    if (now === "eye") return ["acc", 0.3];
    if (now === "seam") return ["acc", 0.6];
    if (now === "stub") return ["ink", 0.7];
    return now ? ["ink", now === "visor" ? 0.4 : 0.75] : ["off", 1];
  }
  const part = helmetPart(u, v, cell, false);
  if (b.name === "flare") {
    if (part === "eye") return ["acc", 0.3 + 0.7 * b.p];
    // The eye's light spills onto the helmet around it, then settles.
    if (part === "helm" && Math.abs(v + 0.09) < 0.12 && Math.abs(u) < 0.42) return ["acc", 0.6 * Math.sin(b.p * Math.PI)];
  }
  if (!part) return ["off", 1];
  const base: Dot =
    part === "eye" ? ["acc", 0.85 + 0.15 * Math.sin(t * 1.2)]
    : part === "seam" ? ["acc", 0.3 + 0.2 * flicker(1.5)]
    : part === "stub" ? ["ink", 0.75]
    : part === "visor" ? ["ink", 0.4]
    : ["ink", 0.8];
  switch (activity) {
    case "thinking": {
      // Thought pulses out from the eye through the armour.
      const d = Math.hypot(u, v + 0.09);
      const r = ((t * 0.6) % 1) * 1.3;
      const wave = Math.max(0, 1 - Math.abs(d - r) / 0.1);
      return wave > 0.15 ? ["acc", wave] : part === "eye" ? ["acc", 0.6] : [base[0], base[1] * 0.6];
    }
    case "tool": {
      // A light runs round the seams and along the broken chains.
      if (part !== "seam" && part !== "stub") return [base[0], base[1] * 0.7];
      const a = Math.atan2(v, u);
      const head = ((t * 3.2) % (Math.PI * 2)) - Math.PI;
      const diff = (head - a + Math.PI * 4) % (Math.PI * 2);
      return diff < 1.6 ? ["acc", 1 - diff / 1.6] : [base[0], 0.25];
    }
    case "writing": {
      // The eye slit fills from left to right, line after line.
      if (part !== "eye") return [base[0], base[1] * 0.7];
      const fill = -0.36 + ((t * 0.7) % 1) * 0.72;
      return u <= fill ? ["acc", 1] : ["ink", 0.3];
    }
    case "waiting": {
      const s = 0.45 + 0.55 * (0.5 + 0.5 * Math.cos(t * 3.4));
      return part === "eye" || part === "seam" ? ["acc", s] : base;
    }
    default:
      return base;
  }
}

function colours(): Record<Dot[0], string> {
  const s = getComputedStyle(document.documentElement);
  const get = (n: string) => s.getPropertyValue(n).trim();
  return { off: get("--unlit"), ink: get("--ink"), acc: get("--accent"), ok: get("--ok"), err: get("--danger") };
}

export function LivingMark({ activity, size, unleashed = false }: { activity: Activity; size: number; unleashed?: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  // When Unleashed was switched on while this mark was showing: the unleashing plays from then.
  // Already on when it first showed: he's simply there, resting Unbound.
  const was = useRef(unleashed);
  const unleashedAt = useRef<number | null>(null);
  if (unleashed && !was.current) unleashedAt.current = performance.now();
  if (!unleashed) unleashedAt.current = null;
  was.current = unleashed;

  useEffect(() => {
    const cv = canvas.current;
    if (!cv) return;
    const ctx = cv.getContext("2d");
    if (!ctx) return;
    const n = size < SMALL_BELOW_PX ? SMALL_GRID : unleashed ? UNLEASHED_GRID : LARGE_GRID;
    const cell = 2 / n;
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const began = performance.now();
    let frame = 0;
    let palette = colours();
    const theme = matchMedia("(prefers-color-scheme: light)");
    const recolour = () => {
      palette = colours();
      if (still) draw(performance.now());
    };
    theme.addEventListener("change", recolour);
    // The person's own theme choice (data-theme on <html>) changes the colours too.
    const picked = new MutationObserver(recolour);
    picked.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });

    const draw = (now: number) => {
      // Drawn in real screen pixels (Windows scaling included), with every dot a whole number
      // of pixels wide and starting on a pixel: a dot 2.6 pixels wide smears into its neighbours.
      const dpr = window.devicePixelRatio || 1;
      const px = Math.round(size * dpr);
      if (cv.width !== px) {
        cv.width = px;
        cv.height = px;
      }
      const step = Math.max(1, Math.floor(px / n));
      const off = Math.floor((px - step * n) / 2);
      const square = step <= SQUARE_DOTS_UP_TO;
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, px, px);
      const t = still ? 1.2 : (now - began) / 1000;
      const at = unleashedAt.current;
      const since = still || at === null ? Infinity : (now - at) / 1000;
      // Done and failed keep their tick and cross, unleashed or not.
      const helmet = unleashed && activity !== "done" && activity !== "failed";
      for (let i = 0; i < n; i++) {
        for (let j = 0; j < n; j++) {
          const u = -1 + cell * (i + 0.5);
          const v = -1 + cell * (j + 0.5);
          if (Math.hypot(u, v) > 1) continue;
          const [kind, strength] = helmet ? unleashedDot(activity, u, v, t, cell, since) : dot(activity, u, v, t, cell, still);
          ctx.globalAlpha = kind === "off" ? 1 : Math.max(0.15, strength);
          ctx.fillStyle = palette[kind];
          if (square) {
            // One pixel of gap, the rest dot.
            ctx.fillRect(off + step * i, off + step * j, Math.max(1, step - 1), Math.max(1, step - 1));
          } else {
            ctx.beginPath();
            ctx.arc(off + step * (i + 0.5), off + step * (j + 0.5), step * DOT_RADIUS, 0, Math.PI * 2);
            ctx.fill();
          }
        }
      }
      ctx.globalAlpha = 1;
      if (!still) frame = requestAnimationFrame(draw);
    };
    draw(performance.now());
    return () => {
      cancelAnimationFrame(frame);
      theme.removeEventListener("change", recolour);
      picked.disconnect();
    };
  }, [activity, size, unleashed]);

  return <canvas ref={canvas} style={{ width: size, height: size, display: "block", flex: "none" }} aria-hidden="true" />;
}

/** The state in words, for the label beside the mark and screen readers. */
export const ACTIVITY_LABELS: Record<Activity, string> = {
  idle: "Ready",
  thinking: "Thinking",
  tool: "Running a tool",
  writing: "Writing",
  waiting: "Needs you",
  done: "Done",
  failed: "Failed",
};
