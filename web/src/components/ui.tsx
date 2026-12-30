import type { UseQueryResult } from "@tanstack/react-query";
import type { ReactNode } from "react";

import type { Repair } from "../api/client";
import { model, repair } from "../format";

export type Tone = "good" | "warn" | "bad" | "neutral";

export function Card({ title, actions, children }: { title?: string; actions?: ReactNode; children: ReactNode }) {
  return (
    <section className="card">
      {(title || actions) && (
        <header className="card-head">
          {title && <h2>{title}</h2>}
          {actions}
        </header>
      )}
      {children}
    </section>
  );
}

export function Kpi({ label, value, sub, tone }: { label: string; value: string; sub?: string; tone?: Tone }) {
  return (
    <div className={`kpi ${tone ? `tone-${tone}` : ""}`}>
      <span className="kpi-label">{label}</span>
      <span className="kpi-value">{value}</span>
      {sub && <span className="kpi-sub">{sub}</span>}
    </div>
  );
}

export function Badge({ tone = "neutral", children }: { tone?: Tone; children: ReactNode }) {
  return <span className={`badge tone-${tone}`}>{children}</span>;
}

/** The model that made the first translation; which step it was is in the tooltip. */
export function StartBadge({ row }: { row: { start: number; start_model: string } }) {
  return (
    <span className="badge" title={`started at step ${row.start}`}>
      {model(row.start_model)}
    </span>
  );
}

export function RepairBadge({ value }: { value: Repair | null | undefined }) {
  if (!value) return null;
  return <Badge tone={value === "unfixed" ? "bad" : value === "whole-file" ? "warn" : "good"}>{repair(value)}</Badge>;
}

/** 80 on the judge's scale reads as good, below 70 as weak (the judge scores strictly: 72 is already decent). */
export function scoreTone(score: number | null | undefined): Tone | undefined {
  if (score == null) return undefined;
  return score >= 80 ? "good" : score >= 70 ? "warn" : "bad";
}

/** Loading and error states for a query, then its data. */
export function Load<T>({ query, children }: { query: UseQueryResult<T>; children: (data: T) => ReactNode }) {
  if (query.isPending) return <p className="muted">Loading…</p>;
  if (query.isError) return <p className="error">Could not load: {query.error.message}</p>;
  return <>{children(query.data)}</>;
}

const MODEL_COLORS: [string, string][] = [
  ["luna", "var(--model-1)"],
  ["sol", "var(--model-2)"],
  ["gemini", "var(--model-3)"],
  ["claude", "var(--model-4)"],
  ["sonnet", "var(--model-4)"],
];
const FALLBACK_COLORS = ["var(--pink)", "var(--indigo)", "var(--grey)"];

export function modelColor(name: string, index: number): string {
  const known = MODEL_COLORS.find(([part]) => name.toLowerCase().includes(part));
  return known ? known[1] : FALLBACK_COLORS[index % FALLBACK_COLORS.length]!;
}
