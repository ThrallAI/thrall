import { describe, expect, it } from "vitest";

import { beat, helmetPart, UNLEASH } from "./glyph";

const CHARS: Record<string, string> = { helm: "#", eye: "=", visor: "|", seam: "+", chain: "o", stub: "o" };

function picture(n: number, bound: boolean): string[] {
  const cell = 2 / n;
  const rows: string[] = [];
  for (let j = 0; j < n; j++) {
    let row = "";
    for (let i = 0; i < n; i++) {
      const u = -1 + cell * (i + 0.5);
      const v = -1 + cell * (j + 0.5);
      const part = Math.hypot(u, v) > 1 ? null : helmetPart(u, v, cell, bound);
      row += part ? CHARS[part] : ".";
    }
    rows.push(row);
  }
  return rows;
}

describe("the unleashed glyph", () => {
  it("draws a helmet with an eye slit at both sizes, chained and unbound", () => {
    for (const n of [41, 15]) {
      for (const bound of [true, false]) {
        const rows = picture(n, bound);
        const all = rows.join("");
        expect(all).toContain("=");
        expect(all).toContain("#");
        expect(all).toContain("o");
        // Symmetric left to right.
        for (const row of rows) expect(row).toBe([...row].reverse().join(""));
      }
    }
  });

  it("goes through its beats in order, then rests", () => {
    expect(beat(0).name).toBe("fold");
    expect(beat(UNLEASH.fold + 0.01).name).toBe("bound");
    expect(beat(UNLEASH.bound + 0.01).name).toBe("strain");
    expect(beat(UNLEASH.strain + 0.01).name).toBe("burst");
    expect(beat(UNLEASH.burst + 0.01).name).toBe("flare");
    expect(beat(UNLEASH.flare + 1).name).toBe("rest");
  });
});
