import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Status } from "../api/client";
import { Overview, costChartData } from "./Overview";

const status: Status = {
  month: "2026-12",
  eur_month: 0.8,
  best_first_eur: 2,
  max_eur: 5,
  projected_eur: 1.6,
  typical_eur: 2.1,
  pace: 30,
  files_left: 8,
  start_step: 2,
  steps: [
    { step: 1, model: "openai/gpt-6-luna", eur_per_file: 0.01, from_benchmark: false },
    { step: 2, model: "openai/gpt-6.2-sol", eur_per_file: 0.16, from_benchmark: true },
  ],
  todo: [
    { level: "bad", title: "1 translation still failing a check", detail: "Try another release.", link: "/translations?weak=true" },
  ],
};

function show(status: Status) {
  // Only /api/status answers; the other cards stay in their loading state.
  vi.stubGlobal(
    "fetch",
    vi.fn((request: Request) =>
      request.url.endsWith("/api/status")
        ? Promise.resolve(new Response(JSON.stringify(status), { headers: { "Content-Type": "application/json" } }))
        : new Promise(() => {}),
    ),
  );
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter>
        <Overview />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe("Overview", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("links each to-do item to its rows", async () => {
    show(status);
    const link = await screen.findByRole("link", { name: "1 translation still failing a check" });
    expect(link.getAttribute("href")).toBe("/translations?weak=true");
  });

  it("says which model new files start with, and what is left for it", async () => {
    show(status);
    expect(await screen.findByText(/for about 8 more files; then gpt-6-luna/)).toBeTruthy();
    expect(screen.getByText(/from the benchmark/)).toBeTruthy();
  });

  it("says when the better model's budget is used up, and when there is nothing to do", async () => {
    show({ ...status, eur_month: 2.1, start_step: 1, files_left: 0, todo: [] });
    expect(await screen.findByText(/for gpt-6.2-sol is used up/)).toBeTruthy();
    expect(screen.getByText("Nothing needs attention.")).toBeTruthy();
  });
});

describe("costChartData", () => {
  it("stacks models per day, most expensive first, with empty keys", () => {
    const { models, data } = costChartData(
      [
        { key: "2026-10-01", model: "openai/gpt-6-luna", eur: 0.01, calls: 3 },
        { key: "2026-10-01", model: "google/gemini-3.7-flash", eur: 0.1, calls: 1 },
        { key: "2026-10-03", model: "openai/gpt-6-luna", eur: 0.02, calls: 4 },
      ],
      ["2026-10-01", "2026-10-02", "2026-10-03"],
    );
    expect(models).toEqual(["google/gemini-3.7-flash", "openai/gpt-6-luna"]);
    expect(data).toEqual([
      { key: "2026-10-01", "openai/gpt-6-luna": 0.01, "google/gemini-3.7-flash": 0.1 },
      { key: "2026-10-02" },
      { key: "2026-10-03", "openai/gpt-6-luna": 0.02 },
    ]);
  });
});
