import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";

import { Recommendations, backtestData } from "./Recommendations";

function renderWith(body: unknown) {
  vi.stubGlobal("fetch", vi.fn(async () => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } })));
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <MemoryRouter>
        <Recommendations />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe("Recommendations", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("explains an empty page", async () => {
    renderWith(null);
    expect(await screen.findByText(/No report found/)).toBeTruthy();
  });

  it("shows use per row and per person", async () => {
    renderWith({
      generated: "2026-12-30T06:45:00",
      last_run: "2026-12-27T07:22",
      models: { titles: "a/cheap@high" },
      eur_month: 0.2,
      eur_total: 1.3,
      tips: 200,
      used: 1,
      chosen: 0,
      seen_before: 0,
      costs: [],
      rows: [{ row: "new", label: "New in the library", personal: false, tips: 163, used: 6, used_pct: 3.7 }],
      weeks: [],
      people: [
        { name: "Robin", known_titles: 3, last_export: null, last_play: null, taps: 0, nope: 0, tips: 80, used: 1, chosen: 0, seen_before: 0 },
      ],
      backtests: [],
      benchmarks: [],
      todo: [{ level: "warn", title: "Look here", detail: "Do this.", link: "/recommendations" }],
    });
    expect(await screen.findByText("6 of 163")).toBeTruthy();
    expect(screen.getByText("no export")).toBeTruthy();
    expect(screen.getByText("Look here").tagName).toBe("STRONG"); // no link to the page you are on
    expect(screen.getByText("0 of 1")).toBeTruthy(); // nobody taps
    expect(screen.getByText(/No benchmark yet/)).toBeTruthy();
  });

  it("puts the backtests of a date in one row", () => {
    const row = (date: string, person: string, hits12: number) => ({ date, person, hits12, popular12: 0, watched: 9, candidates: null });
    expect(backtestData([row("2026-12-20", "a", 0.25), row("2026-12-13", "a", 0.5), row("2026-12-20", "b", 0)])).toEqual({
      people: ["a", "b"],
      data: [
        { date: "2026-12-13", a: 50 },
        { date: "2026-12-20", a: 25, b: 0 },
      ],
    });
  });
});
