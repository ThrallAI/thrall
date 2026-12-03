import { describe, expect, it } from "vitest";

import { pageLinks, readable } from "./components/Notebook";

describe("notebook pages", () => {
  it("lists each linked page once, in any case", () => {
    expect(pageLinks("See [[Sam]], [[Bin night|the bins]] and [[sam]].")).toEqual(["Sam", "Bin night"]);
    expect(pageLinks("No links here.")).toEqual([]);
  });

  it("shows links as their words", () => {
    expect(readable("Ask [[Sam]] about [[Bin night|the bins]].")).toBe("Ask **Sam** about **the bins**.");
  });
});
