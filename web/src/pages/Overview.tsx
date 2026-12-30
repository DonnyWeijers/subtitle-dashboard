import { useState } from "react";
import { Link } from "react-router";
import { Bar, BarChart, CartesianGrid, Legend, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";

import type { CostRow, Status, Summary } from "../api/client";
import { useCosts, useStatus, useSummary, useTranslations } from "../api/queries";
import { Badge, Card, Kpi, Load, RepairBadge, StartBadge, modelColor, scoreTone } from "../components/ui";
import { dateTime, dayRange, daysAgo, episode, euro, isoDay, model, month, number, percent, shortDate } from "../format";

const DAYS = 30;

export function Overview() {
  const status = useStatus();
  const summary = useSummary();
  const recent = useTranslations({ per_page: 8 });

  return (
    <>
      <div className="grid-2">
        <Card title="To do">
          <Load query={status}>{(s) => <Todo s={s} />}</Load>
        </Card>
        <Card title="Budget this month">
          <Load query={status}>{(s) => <Budget s={s} />}</Load>
        </Card>
      </div>
      <Load query={summary}>{(s) => <Kpis s={s} />}</Load>

      <div className="grid-2">
        <Costs />
        <Card title="Quality scores">
          <Load query={summary}>{(s) => <ScoreChart s={s} />}</Load>
        </Card>
      </div>

      <Card title="Latest translations" actions={<Link to="/translations">All translations →</Link>}>
        <Load query={recent}>
          {(page) => (
            <ul className="list">
              {page.items.map((t) => (
                <li key={t.id}>
                  <Link to={`/translations/${t.id}`} className="list-row">
                    <span className="list-main">
                      <strong>{t.show}</strong> <span className="muted">{episode(t)}</span>
                      <span className="list-sub">{dateTime(t.at)}</span>
                    </span>
                    <span className="list-tags">
                      <StartBadge row={t} />
                      <RepairBadge value={t.repair} />
                      {t.weak && t.repair !== "unfixed" && <span className="badge tone-bad">weak</span>}
                      <span className="num">{euro(t.eur)}</span>
                    </span>
                  </Link>
                </li>
              ))}
            </ul>
          )}
        </Load>
      </Card>
    </>
  );
}

const LEVELS = { bad: "Fix", warn: "Look at", info: "Know" } as const;

function Todo({ s }: { s: Status }) {
  if (s.todo.length === 0) return <p>Nothing needs attention.</p>;
  return (
    <ul className="todo">
      {s.todo.map((t) => (
        <li key={t.title}>
          <Badge tone={t.level === "info" ? "neutral" : t.level}>{LEVELS[t.level]}</Badge>
          <div>
            {t.link ? <Link to={t.link}>{t.title}</Link> : <strong>{t.title}</strong>}
            <p className="muted small">{t.detail}</p>
          </div>
        </li>
      ))}
    </ul>
  );
}

function Budget({ s }: { s: Status }) {
  const name = (step: number) => model(s.steps.find((x) => x.step === step)?.model);
  // The bar runs to the limit, or without one to whatever is largest.
  const end = s.max_eur ?? Math.max(s.best_first_eur, s.projected_eur, 0.01);
  const share = (eur: number) => `${Math.min(100, (100 * eur) / end)}%`;
  const tone = s.max_eur == null ? "" : s.eur_month >= s.max_eur ? "bad" : s.projected_eur >= s.max_eur ? "warn" : "";
  return (
    <>
      <p className="hero">
        {euro(s.eur_month)}
        {s.max_eur != null && <span className="muted"> of at most {euro(s.max_eur)}</span>}
      </p>
      <div className="meter" role="img" aria-label={`${euro(s.eur_month)} spent, ${euro(s.projected_eur)} expected`}>
        <span className="expected" style={{ width: share(s.projected_eur) }} />
        <span className={`spent ${tone}`} style={{ width: share(s.eur_month) }} />
        {s.best_first_eur > 0 && s.best_first_eur < end && (
          <span className="mark" style={{ left: share(s.best_first_eur) }} title={`${euro(s.best_first_eur)} for step 2`} />
        )}
      </div>
      <dl className="facts">
        <dt>New files start with</dt>
        <dd>
          <strong>{name(s.start_step)}</strong>
          {s.best_first_eur > 0 &&
            (s.start_step === 2
              ? `, for about ${number(s.files_left)} more files; then ${name(1)}`
              : `, the ${euro(s.best_first_eur)} for ${name(2)} is used up`)}
        </dd>
        <dt>Per file</dt>
        <dd>
          {[...s.steps].reverse().map((x) => (
            <span key={x.step} className="price">
              {model(x.model)} {euro(x.eur_per_file)}
              {x.from_benchmark && <span className="muted small"> (from the benchmark)</span>}
            </span>
          ))}
        </dd>
        <dt>Expected</dt>
        <dd>
          {euro(s.projected_eur)} by the end of {month(s.month)}; {euro(s.typical_eur)} in a full month of{" "}
          {number(s.pace)} files, the pace of the last 30 days
        </dd>
      </dl>
    </>
  );
}

function Kpis({ s }: { s: Summary }) {
  return (
    <div className="kpis">
      <Kpi label="Costs in total" value={euro(s.eur_total)} sub={`${euro(s.eur_prev_month)} last month`} />
      <Kpi
        label="Translations this month"
        value={number(s.translations_month)}
        sub={`${number(s.translations)} in total · last ${dateTime(s.last_translation_at)}`}
      />
      <Kpi
        label="Average quality score"
        value={number(s.avg_score, 1)}
        sub={`${number(s.judged)} judged by AI`}
        tone={scoreTone(s.avg_score)}
      />
      <Kpi
        label="Failed a check at first"
        value={percent(s.first_failed_pct)}
        sub={`${number(s.first_failed)} files, repaired right away`}
        tone={(s.first_failed_pct ?? 0) > 25 ? "warn" : "good"}
      />
      <Kpi
        label="Weak translations"
        value={number(s.weak)}
        sub="still failing a check"
        tone={s.weak > 0 ? "bad" : "good"}
      />
    </div>
  );
}

function Costs() {
  const [group, setGroup] = useState<"day" | "month">("day");
  const from = daysAgo(DAYS - 1);
  const costs = useCosts(group === "day" ? { group, from } : { group });
  return (
    <Card
      title="Costs per model"
      actions={
        <select value={group} onChange={(e) => setGroup(e.target.value as typeof group)} aria-label="Per">
          <option value="day">Per day, last {DAYS} days</option>
          <option value="month">Per month</option>
        </select>
      }
    >
      <Load query={costs}>
        {(rows) => {
          const keys = group === "day" ? dayRange(from, isoDay(new Date())) : [...new Set(rows.map((r) => r.key))];
          return <CostChart rows={rows} keys={keys} label={group === "day" ? shortDate : month} />;
        }}
      </Load>
    </Card>
  );
}

/** Stacked per model, one row per key (a day or month); keys without calls are shown as empty. */
export function costChartData(rows: CostRow[], keys: string[]) {
  const totals = new Map<string, number>();
  for (const r of rows) if (r.model) totals.set(r.model, (totals.get(r.model) ?? 0) + r.eur);
  const models = [...totals.keys()].sort((a, b) => (totals.get(b) ?? 0) - (totals.get(a) ?? 0));
  const byKey = new Map<string, Record<string, number | string>>(keys.map((key) => [key, { key }]));
  for (const r of rows) {
    const row = byKey.get(r.key);
    if (row && r.model) row[r.model] = r.eur;
  }
  return { models, data: [...byKey.values()] };
}

function CostChart({ rows, keys, label }: { rows: CostRow[]; keys: string[]; label: (key: string) => string }) {
  const { models, data } = costChartData(rows, keys);
  if (models.length === 0) return <p className="muted">No calls in this period.</p>;
  return (
    <div className="chart">
      <ResponsiveContainer width="100%" height={260}>
        <BarChart data={data} margin={{ top: 8, right: 8, left: 0, bottom: 0 }}>
          <CartesianGrid vertical={false} stroke="var(--grid)" />
          <XAxis dataKey="key" tickFormatter={label} tick={{ fill: "var(--muted)", fontSize: 12 }} minTickGap={24} />
          <YAxis tickFormatter={(v: number) => euro(v)} tick={{ fill: "var(--muted)", fontSize: 12 }} width={72} />
          <Tooltip
            cursor={{ fill: "var(--hover)" }}
            contentStyle={{ background: "var(--surface)", border: "1px solid var(--border)", borderRadius: 8 }}
            labelFormatter={(key) => label(String(key))}
            formatter={(value, name) => [euro(Number(value)), model(String(name))]}
          />
          <Legend formatter={(name) => <span className="legend">{model(String(name))}</span>} />
          {models.map((m, i) => (
            <Bar key={m} dataKey={m} stackId="eur" fill={modelColor(m, i)} maxBarSize={24} stroke="var(--surface)" isAnimationActive={false} />
          ))}
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}

function ScoreChart({ s }: { s: Summary }) {
  if (s.judged === 0) return <p className="muted">No translations judged yet.</p>;
  const data = s.score_buckets.filter((b) => b.from >= 40 || b.count > 0);
  return (
    <div className="chart">
      <ResponsiveContainer width="100%" height={260}>
        <BarChart data={data} margin={{ top: 8, right: 8, left: 0, bottom: 0 }}>
          <CartesianGrid vertical={false} stroke="var(--grid)" />
          <XAxis dataKey="from" tickFormatter={(v: number) => `${v}+`} tick={{ fill: "var(--muted)", fontSize: 12 }} />
          <YAxis allowDecimals={false} tick={{ fill: "var(--muted)", fontSize: 12 }} width={32} />
          <Tooltip
            cursor={{ fill: "var(--hover)" }}
            contentStyle={{ background: "var(--surface)", border: "1px solid var(--border)", borderRadius: 8 }}
            labelFormatter={(from) => `Score ${from}–${Number(from) + 9}`}
            formatter={(value) => [value, "translations"]}
          />
          <Bar dataKey="count" fill="var(--blue)" maxBarSize={40} radius={[4, 4, 0, 0]} isAnimationActive={false} />
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}
