// The unleashed glyph: Thrall himself in dots (design system: LivingMark, Unleashed). The T and
// ring fold into his helmet, the chains on his shoulders strain, crack and burst, and the eye
// slit flares violet. He then rests Unbound: broken chain stubs at the collar and shoulders,
// violet light at the seams. Coordinates are -1..1, v down (as the dot grid is drawn).

/** One part of the helmet drawing. */
export type Part = "helm" | "eye" | "visor" | "seam" | "chain" | "stub" | null;

/** How far the drawing is lifted in the circle (so the shoulders fit). */
const LIFT = 0.07;

/** How long the unleashing takes, and when each beat starts (seconds). */
export const UNLEASH = {
  fold: 0.6,
  bound: 1.3,
  strain: 2.1,
  burst: 2.7,
  flare: 3.3,
} as const;

function seg(u: number, v: number, ax: number, ay: number, bx: number, by: number): [number, number] {
  const dx = bx - ax;
  const dy = by - ay;
  const t = Math.max(0, Math.min(1, ((u - ax) * dx + (v - ay) * dy) / (dx * dx + dy * dy)));
  return [Math.hypot(u - ax - t * dx, v - ay - t * dy), t];
}

/** Inside the helmet and shoulders (the silhouette). */
function solid(u: number, v: number): boolean {
  // Dome: an ellipse over the head.
  const dome = (u / 0.5) ** 2 + ((v + 0.12) / 0.62) ** 2 <= 1 && v < 0.2;
  // Face plate: narrowing from the cheeks to the chin.
  const half = 0.5 - ((v - 0.2) / 0.35) * 0.22;
  const face = v >= 0.2 && v <= 0.55 && Math.abs(u) <= half;
  // Shoulders: two pauldrons and the collar between them.
  const pauldron = ((Math.abs(u) - 0.56) / 0.36) ** 2 + ((v - 0.72) / 0.2) ** 2 <= 1;
  const collar = v >= 0.55 && v <= 0.92 && Math.abs(u) <= 0.62;
  return dome || face || pauldron || collar;
}

/** The chains wound across the shoulders while he's bound: two diagonals and the collar. */
function chainAt(u: number, v: number, cell: number): number | null {
  const width = Math.max(0.045, cell * 0.5);
  const lines: [number, number, number, number][] = [
    [-0.9, 0.58, 0.9, 0.9],
    [0.9, 0.58, -0.9, 0.9],
    [-0.62, 0.6, 0.62, 0.6],
  ];
  for (const [ax, ay, bx, by] of lines) {
    const [d, t] = seg(u, v, ax, ay, bx, by);
    if (d < width) return t;
  }
  return null;
}

/** What's left of the chains once broken: short stubs hanging from the collar and shoulders. */
function stubAt(u: number, v: number, cell: number): boolean {
  const width = Math.max(0.045, cell * 0.5);
  const stubs: [number, number, number, number][] = [
    [-0.3, 0.6, -0.36, 0.86],
    [0.3, 0.6, 0.36, 0.86],
    [-0.82, 0.62, -0.92, 0.82],
    [0.82, 0.62, 0.92, 0.82],
  ];
  return stubs.some(([ax, ay, bx, by]) => seg(u, v, ax, ay, bx, by)[0] < width);
}

/**
 * The part of the helmet at u,v. `bound`: the chains are whole (before they burst); else the
 * stubs. `cell` is one dot's size, so thin lines stay at least one dot wide.
 */
export function helmetPart(u: number, x: number, cell: number, bound: boolean): Part {
  // The drawing sits a little high in the circle, so the shoulders aren't cut off.
  const v = x + LIFT;
  const line = Math.max(0.06, cell * 0.55);
  if (bound) {
    if (chainAt(u, v, cell) !== null) return "chain";
  } else if (stubAt(u, v, cell)) {
    return "stub";
  }
  if (!solid(u, v)) return null;
  // The eye slit: a horizontal visor line across the face.
  if (Math.abs(v + 0.02) < line * 0.9 && Math.abs(u) < 0.36) return "eye";
  // The T: the old mark's stem, folded into the visor's breathing slit.
  if (Math.abs(u) < line * 0.6 && v > 0.04 && v < 0.42) return "visor";
  // Seams: the helmet's edge and the line between helmet and shoulders.
  const edge = Math.max(0.05, cell * 0.9);
  const inner = solid(u - edge, v) && solid(u + edge, v) && solid(u, v - edge) && solid(u, v + edge);
  if (!inner) return "seam";
  if (Math.abs(v - 0.56) < line * 0.6 && Math.abs(u) < 0.4) return "seam";
  return "helm";
}

/** How far along the unleashing is at `t` seconds: which beat, and how far into it (0..1). */
export function beat(t: number): { name: "fold" | "bound" | "strain" | "burst" | "flare" | "rest"; p: number } {
  if (t < UNLEASH.fold) return { name: "fold", p: t / UNLEASH.fold };
  if (t < UNLEASH.bound) return { name: "bound", p: (t - UNLEASH.fold) / (UNLEASH.bound - UNLEASH.fold) };
  if (t < UNLEASH.strain) return { name: "strain", p: (t - UNLEASH.bound) / (UNLEASH.strain - UNLEASH.bound) };
  if (t < UNLEASH.burst) return { name: "burst", p: (t - UNLEASH.strain) / (UNLEASH.burst - UNLEASH.strain) };
  if (t < UNLEASH.flare) return { name: "flare", p: (t - UNLEASH.burst) / (UNLEASH.flare - UNLEASH.burst) };
  return { name: "rest", p: 1 };
}
