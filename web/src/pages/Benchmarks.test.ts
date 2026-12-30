import { describe, expect, it } from "vitest";

import type { BenchRow, BenchRun } from "../api/client";
import { bestValue, compareRuns } from "./Benchmarks";

const row = (model: string, judges: number | null, eur: number, step_now: number | null = null): BenchRow => ({
  model,
  judges,
  same_method: judges,
  eur_per_episode: eur,
  step_now,
  judged_passages: 8,
  against: {},
});
const run = (name: string, rows: BenchRow[]): BenchRun => ({
  run: name,
  eur: 1,
  judges: [],
  in_use: {},
  warnings: [],
  rows,
});

describe("bestValue", () => {
  it("keeps the models no cheaper one beats", () => {
    const rows = [row("dear", 85, 0.6), row("sol", 84, 0.16), row("sonnet", 82, 0.27), row("terra", 82, 0.08)];
    expect([...bestValue([...rows, row("luna", 79, 0.01), row("luna+tv", 86, 0.01), row("unknown", null, 0.001)])]).toEqual([
      "luna",
      "terra",
      "sol",
      "dear",
    ]);
  });
});

describe("compareRuns", () => {
  it("puts runs side by side, oldest first, with the change of what was measured twice", () => {
    const { names, rows } = compareRuns([
      run("2026-12", [row("sol", 83, 0.16, 2), row("luna", 78, 0.008, 1), row("unknown", null, 0.1)]),
      run("2026-10", [row("gemini", 80, 0.1), row("luna", 79, 0.008)]),
    ]);
    expect(names).toEqual(["2026-10", "2026-12"]);
    expect(rows.map((r) => [r.model, r.cells.map((c) => c?.same_method ?? null), r.change, r.stepNow])).toEqual([
      ["sol", [null, 83], null, 2],
      ["gemini", [80, null], null, null],
      ["luna", [79, 78], -1, 1],
    ]);
  });
});
