import { useState } from "react";
import { Link } from "react-router";
import { Bar, BarChart, CartesianGrid, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";

import type { Checks as ChecksData } from "../api/client";
import { useChecks, useModels } from "../api/queries";
import { Card, Kpi, Load, RepairBadge, scoreTone } from "../components/ui";
import { check, euro, model, number, percent } from "../format";

const WINDOWS = [7, 30, 90, 365];

export function Quality() {
  const [days, setDays] = useState(30);
  const query = useChecks(days);
  return (
    <>
      <Card
        title="Quality"
        actions={
          <select value={days} onChange={(e) => setDays(Number(e.target.value))} aria-label="Period">
            {WINDOWS.map((d) => (
              <option key={d} value={d}>
                Last {d} days
              </option>
            ))}
          </select>
        }
      >
        <p className="muted">
          Every translation gets four free checks: missing lines, English left in, odd line lengths and lines shifted
          onto their neighbours. When a file fails one, subtrans redoes the failing batches with the model that started,
          then with the other one, and only then the whole file. An AI judge scores one in five.
        </p>
      </Card>
      <Load query={query}>{(c) => <View c={c} />}</Load>
      <Models days={days} />
    </>
  );
}

function View({ c }: { c: ChecksData }) {
  const weeks = c.by_week.map((w) => ({ ...w, pct: w.checked ? (100 * w.failed) / w.checked : 0 }));
  return (
    <>
      <div className="kpis">
        <Kpi label="Checked" value={number(c.checked)} sub={`translations in ${c.days} days`} />
        <Kpi
          label="Failed at first"
          value={percent(c.fail_pct)}
          sub={`${number(c.failed)} repaired or tried`}
          tone={(c.fail_pct ?? 0) > 25 ? "warn" : "good"}
        />
        <Kpi
          label="Still weak"
          value={number(c.still_weak)}
          sub="failing after every repair"
          tone={c.still_weak > 0 ? "bad" : "good"}
        />
      </div>

      <div className="grid-3">
        <Card title="Which check failed">
          {c.by_check.length === 0 ? (
            <p className="muted">Nothing failed.</p>
          ) : (
            <Bars rows={c.by_check.map((b) => [check(b.check), b.failed])} />
          )}
        </Card>
        <Card title="How it was repaired">
          {c.by_repair.length === 0 ? (
            <p className="muted">Nothing to repair.</p>
          ) : (
            <ul className="list">
              {c.by_repair.map((r) => (
                <li key={r.repair} className="list-row">
                  <RepairBadge value={r.repair} />
                  <span className="num">{number(r.count)}</span>
                </li>
              ))}
            </ul>
          )}
        </Card>
        <Card title="What the judge found">
          {c.by_problem.length === 0 ? (
            <p className="muted">Nothing judged in this period.</p>
          ) : (
            <Bars rows={c.by_problem.map((p) => [p.kind, p.count])} />
          )}
        </Card>
      </div>

      {weeks.length > 0 && (
        <Card title="Share that failed at first, per week">
          <div className="chart">
            <ResponsiveContainer width="100%" height={220}>
              <BarChart data={weeks} margin={{ top: 8, right: 8, left: 0, bottom: 0 }}>
                <CartesianGrid vertical={false} stroke="var(--grid)" />
                <XAxis dataKey="week" tick={{ fill: "var(--muted)", fontSize: 12 }} />
                <YAxis tickFormatter={(v: number) => `${v}%`} tick={{ fill: "var(--muted)", fontSize: 12 }} width={44} />
                <Tooltip
                  cursor={{ fill: "var(--hover)" }}
                  contentStyle={{ background: "var(--surface)", border: "1px solid var(--border)", borderRadius: 8 }}
                  formatter={(value, _name, item) => [
                    `${percent(Number(value))} (${item.payload.failed} of ${item.payload.checked})`,
                    "failed",
                  ]}
                />
                <Bar dataKey="pct" fill="var(--orange)" maxBarSize={40} radius={[4, 4, 0, 0]} isAnimationActive={false} />
              </BarChart>
            </ResponsiveContainer>
          </div>
        </Card>
      )}
    </>
  );
}

/** Horizontal bars, relative to the longest. */
function Bars({ rows }: { rows: [string, number][] }) {
  const max = Math.max(1, ...rows.map(([, n]) => n));
  return (
    <ul className="bars">
      {rows.map(([label, n]) => (
        <li key={label}>
          <span>{label}</span>
          <span className="bar">
            <span style={{ width: `${(100 * n) / max}%` }} />
          </span>
          <span className="num">{number(n)}</span>
        </li>
      ))}
    </ul>
  );
}

function Models({ days }: { days: number }) {
  const models = useModels(days);
  return (
    <Card title="Models on real files" actions={<Link to="/benchmarks">Benchmarks →</Link>}>
      <Load query={models}>
        {(rows) =>
          rows.length === 0 ? (
            <p className="muted">No translations in this period.</p>
          ) : (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Started with</th>
                    <th className="num">Files</th>
                    <th className="num">Avg score</th>
                    <th className="num">Failed at first</th>
                    <th className="num hide-sm">Weak</th>
                    <th className="num" title="Repairs and the judge included">
                      Per file
                    </th>
                    <th className="num hide-sm">s / 100 lines</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map((m) => (
                    <tr key={`${m.step} ${m.model}`}>
                      <td>
                        {model(m.model)} <span className="muted small">step {m.step}</span>
                      </td>
                      <td className="num">{number(m.translations)}</td>
                      <td className={`num tone-text-${scoreTone(m.avg_score) ?? "none"}`}>
                        {number(m.avg_score, 1)}
                        {m.judged > 0 && <span className="muted small"> ({m.judged})</span>}
                      </td>
                      <td className="num">{percent(m.fail_pct)}</td>
                      <td className="num hide-sm">{number(m.weak)}</td>
                      <td className="num">{euro(m.eur_per_file)}</td>
                      <td className="num hide-sm">{number(m.sec_per_100_lines, 1)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )
        }
      </Load>
    </Card>
  );
}
