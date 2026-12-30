import { useState } from "react";
import { CartesianGrid, LabelList, Legend, ResponsiveContainer, Scatter, ScatterChart, Tooltip, XAxis, YAxis } from "recharts";

import type { BenchRow, BenchRun, Difference } from "../api/client";
import { useBenchmarks } from "../api/queries";
import { Badge, Card, Kpi, Load } from "../components/ui";
import { euro, model, month, number, signed } from "../format";

const REPO = "https://github.com/DonnyWeijers/llm-subtitle-translation";
const EVERY_MONTHS = 3;

export function Benchmarks() {
  const runs = useBenchmarks();
  return (
    <Load query={runs}>
      {(all) =>
        all.length === 0 ? (
          <Card title="Benchmarks">
            <p className="muted">
              No results found. Point BENCH_DIR at the benchmark's results folder (see the README).
            </p>
          </Card>
        ) : (
          <View runs={all} />
        )
      }
    </Load>
  );
}

function View({ runs }: { runs: BenchRun[] }) {
  const [picked, setPicked] = useState(runs[0]!.run);
  const run = runs.find((r) => r.run === picked) ?? runs[0]!;
  return (
    <>
      <Card
        title="Benchmarks"
        actions={
          <select value={run.run} onChange={(e) => setPicked(e.target.value)} aria-label="Run">
            {runs.map((r) => (
              <option key={r.run} value={r.run}>
                {month(r.run)}
              </option>
            ))}
          </select>
        }
      >
        <p className="muted">
          Every {EVERY_MONTHS} months the <a href={`${REPO}#benchmark`}>benchmark</a> has new models translate the same
          subtitles, and AI judges score them from 0 to 100 without knowing which model wrote what. This run cost{" "}
          {euro(run.eur)}; the next one is due in {month(runs[0]!.run, EVERY_MONTHS)}.
        </p>
      </Card>

      <div className="kpis">
        {[2, 1].map((step) => {
          const row = run.rows.find((r) => r.step_now === step);
          return (
            <Kpi
              key={step}
              label={step === 2 ? "Step 2 now: the better model" : "Step 1 now: the cheap model"}
              value={number(row?.judges, 1)}
              sub={row ? `${model(row.model)} · ${euro(row.eur_per_episode)} per episode` : "not in this run"}
            />
          );
        })}
        <Kpi label="Best score" value={number(run.rows[0]?.judges, 1)} sub={best(run)} />
        <Kpi label="Human subtitle" value={number(human(run)?.judges, 1)} sub="shorter on purpose, so it scores lower" />
      </div>

      <Card title="Quality against price">
        <ValueChart run={run} />
      </Card>
      {runs.length > 1 && <ThenAndNow runs={runs} />}
      <Ranking key={run.run} run={run} />
    </>
  );
}

const human = (run: BenchRun) => run.rows.find((r) => r.model === "human");
const best = (run: BenchRun) => {
  const row = run.rows[0];
  return row ? `${model(row.model)} · ${euro(row.eur_per_episode)} per episode` : undefined;
};

/** Models nothing cheaper beats: the only ones worth paying for. Prompt variants (`+name`) are left out. */
export function bestValue(rows: BenchRow[]): Set<string> {
  const found = new Set<string>();
  let top = -Infinity;
  const priced = rows.filter((r) => r.judges != null && r.eur_per_episode != null && !r.model.includes("+"));
  for (const r of priced.sort((a, b) => a.eur_per_episode! - b.eur_per_episode! || b.judges! - a.judges!)) {
    if (r.judges! > top) {
      top = r.judges!;
      found.add(r.model);
    }
  }
  return found;
}

function ValueChart({ run }: { run: BenchRun }) {
  const value = bestValue(run.rows);
  const points = run.rows
    .filter((r) => r.judges != null && r.eur_per_episode != null && !r.model.includes("+"))
    .map((r) => ({ ...r, label: r.step_now || value.has(r.model) ? model(r.model).split("@")[0] : "" }));
  const scores = points.map((p) => p.judges!);
  const [low, high] = [Math.floor(Math.min(...scores) / 5) * 5, Math.ceil((Math.max(...scores) + 1) / 5) * 5];
  const series: [string, string, typeof points][] = [
    ["In use now", "var(--blue)", points.filter((p) => p.step_now)],
    ["Best at its price", "var(--purple)", points.filter((p) => !p.step_now && value.has(p.model))],
    ["Other", "var(--grey)", points.filter((p) => !p.step_now && !value.has(p.model))],
  ];
  return (
    <>
      <div className="chart">
        <ResponsiveContainer width="100%" height={340}>
          <ScatterChart margin={{ top: 16, right: 24, left: 0, bottom: 8 }}>
            <CartesianGrid stroke="var(--grid)" />
            <XAxis
              type="number"
              dataKey="eur_per_episode"
              scale="log"
              domain={[0.001, 1]}
              ticks={[0.001, 0.01, 0.1, 1]}
              tickFormatter={(v: number) => euro(v)}
              tick={{ fill: "var(--muted)", fontSize: 12 }}
            />
            <YAxis
              type="number"
              dataKey="judges"
              domain={[low, high]}
              ticks={Array.from({ length: (high - low) / 5 + 1 }, (_, i) => low + 5 * i)}
              tick={{ fill: "var(--muted)", fontSize: 12 }}
              width={36}
            />
            <Tooltip cursor={false} content={({ payload }) => <PointTip row={payload?.[0]?.payload as BenchRow | undefined} />} />
            <Legend formatter={(name) => <span className="legend">{String(name)}</span>} />
            {series.map(([name, color, data]) => (
              <Scatter key={name} name={name} data={data} fill={color} stroke="var(--surface)" strokeWidth={2} isAnimationActive={false}>
                <LabelList dataKey="label" position="top" fill="var(--text)" fontSize={12} />
              </Scatter>
            ))}
          </ScatterChart>
        </ResponsiveContainer>
      </div>
      <p className="muted small">
        Score against the price of one episode, on a scale where each step is ten times the price. Best at its
        price: no cheaper model scores higher. Close dots are a tie; the ranking has the intervals.
      </p>
    </>
  );
}

function PointTip({ row }: { row: BenchRow | undefined }) {
  if (!row) return null;
  return (
    <div className="tip">
      <strong>{model(row.model)}</strong>
      <span>Score {number(row.judges, 1)}</span>
      <span>{euro(row.eur_per_episode)} per episode</span>
    </div>
  );
}

/** One row per setting with a comparable score in any run, runs oldest first. */
export function compareRuns(runs: BenchRun[]) {
  const names = [...runs].reverse();
  const rows = new Map<string, { model: string; stepNow: number | null; cells: (BenchRow | null)[]; change: number | null }>();
  names.forEach((run, i) => {
    for (const r of run.rows) {
      if (r.same_method == null) continue;
      const row = rows.get(r.model) ?? { model: r.model, stepNow: null, cells: names.map(() => null), change: null };
      row.cells[i] = r;
      row.stepNow = r.step_now ?? null;
      rows.set(r.model, row);
    }
  });
  for (const row of rows.values()) {
    const [now, before] = [...row.cells].reverse();
    if (now && before) row.change = now.same_method! - before.same_method!;
  }
  const score = (cells: (BenchRow | null)[]) => Math.max(...cells.map((c) => c?.same_method ?? 0));
  return { names: names.map((r) => r.run), rows: [...rows.values()].sort((a, b) => score(b.cells) - score(a.cells)) };
}

const FIRST = 12;

function ThenAndNow({ runs }: { runs: BenchRun[] }) {
  const [all, setAll] = useState(false);
  const { names, rows } = compareRuns(runs);
  const changes = rows.flatMap((r) => (r.change == null ? [] : [Math.abs(r.change)]));
  // Models in use and models with a history always show.
  const shown = all ? rows : rows.filter((r, i) => i < FIRST || r.stepNow || r.change != null);
  return (
    <Card title="Then and now">
      <p className="muted">
        Only the passages and judges that every run shares, so the columns compare.
        {changes.length > 0 &&
          ` The ${changes.length} settings measured twice moved by at most ${number(Math.max(...changes), 1)} points: read a smaller difference as a tie.`}
      </p>
      <div className="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Model</th>
              {names.map((n) => (
                <th key={n} className="num">
                  {month(n)}
                </th>
              ))}
              <th className="num hide-sm">Change</th>
              <th className="num">Per episode</th>
            </tr>
          </thead>
          <tbody>
            {shown.map((r) => (
              <tr key={r.model}>
                <td>
                  <Name model={r.model} step={r.stepNow} />
                </td>
                {r.cells.map((c, i) => (
                  <td key={names[i]} className="num">
                    {number(c?.same_method, 1)}
                  </td>
                ))}
                <td className="num muted hide-sm">{signed(r.change)}</td>
                <td className="num">{euro([...r.cells].reverse().find((c) => c)?.eur_per_episode)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {rows.length > shown.length && <button onClick={() => setAll(true)}>Show all {rows.length}</button>}
    </Card>
  );
}

function Name({ model: name, step }: { model: string; step: number | null | undefined }) {
  return (
    <>
      {name === "human" ? <em>human subtitle</em> : model(name)} {step && <Badge tone="good">step {step} now</Badge>}
    </>
  );
}

function Diff({ value }: { value: Difference | undefined }) {
  if (!value) return <>–</>;
  const tone = value.low > 0 ? "good" : value.high < 0 ? "bad" : "none";
  return (
    <span title={tone === "none" ? "a tie: the interval includes 0" : undefined}>
      <span className={`tone-text-${tone}`}>{signed(value.diff)}</span>{" "}
      <span className="muted small">
        ({signed(value.low)} to {signed(value.high)})
      </span>
    </span>
  );
}

function Ranking({ run }: { run: BenchRun }) {
  const judged = run.rows.filter((r) => r.judges != null);
  const rest = run.rows.filter((r) => r.judges == null);
  const against = Object.entries(run.in_use).filter(([step]) => judged.some((r) => r.against[step]));
  return (
    <Card title={`Ranking, ${month(run.run)}`}>
      <p className="muted">
        {against.length > 0
          ? "Against: the difference with a model that was in use at the time, on the same passages, with its 95 % interval. Green is better and red is worse than chance explains. "
          : ""}
        A model name ends with its reasoning effort (@low); + is another prompt.
      </p>
      <div className="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Model</th>
              <th className="num">Score</th>
              {against.map(([step, name]) => (
                <th key={step} className="num hide-sm">
                  Against {model(name).split("@")[0]}
                </th>
              ))}
              <th className="num">Per episode</th>
              <th className="num hide-sm">Failed passages</th>
              <th className="num hide-sm">s / 100 lines</th>
            </tr>
          </thead>
          <tbody>
            {judged.map((r) => (
              <tr key={r.model}>
                <td>
                  <Name model={r.model} step={r.step_now} />
                </td>
                <td className="num">
                  {number(r.judges, 1)} <span className="muted small">({r.judged_passages})</span>
                </td>
                {against.map(([step]) => (
                  <td key={step} className="num hide-sm">
                    <Diff value={r.against[step]} />
                  </td>
                ))}
                <td className="num">{euro(r.eur_per_episode)}</td>
                <td className="num hide-sm">{r.failed == null ? "–" : `${r.failed} of ${r.passages}`}</td>
                <td className="num hide-sm">{number(r.sec_per_100_lines)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {rest.length > 0 && (
        <details>
          <summary>{rest.length} models that went no further</summary>
          <p className="muted small">
            First look: one judge on three passages. A model without it was dropped on chrF, the overlap with the human
            subtitle, which turned out to say little about quality: its place is unknown, not low.
          </p>
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th>Model</th>
                  <th className="num">First look</th>
                  <th className="num">Per episode</th>
                  <th className="num hide-sm">Failed passages</th>
                </tr>
              </thead>
              <tbody>
                {rest.map((r) => (
                  <tr key={r.model}>
                    <td>{model(r.model)}</td>
                    <td className="num">{number(r.first_look, 1)}</td>
                    <td className="num">{euro(r.eur_per_episode)}</td>
                    <td className="num hide-sm">{r.failed == null ? "–" : `${r.failed} of ${r.passages}`}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </details>
      )}
    </Card>
  );
}
