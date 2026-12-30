import {
  Bar,
  BarChart,
  CartesianGrid,
  Legend,
  Line,
  LineChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";

import type { Recommendations as Recs } from "../api/client";
import { useRecommendations } from "../api/queries";
import { Badge, Card, Kpi, Load, TodoList, scoreTone } from "../components/ui";
import { dateTime, euro, model, number, percent, shortDate } from "../format";

const TICK = { fill: "var(--muted)", fontSize: 12 };
const TOOLTIP = { background: "var(--surface)", border: "1px solid var(--border)", borderRadius: 8 };
const JOBS: Record<string, string> = { titles: "names titles", reasons: "writes reasons" };
/** The same checked colours as the models; a fifth person shares the last one and has the table. */
const COLORS = ["var(--model-1)", "var(--model-2)", "var(--model-3)", "var(--model-4)"];

export function Recommendations() {
  const query = useRecommendations();
  return (
    <Load query={query}>
      {(r) =>
        r ? (
          <View r={r} />
        ) : (
          <Card title="Recommendations">
            <p className="muted">No report found. Set RECS_DIR to the folder where the recommender writes report.json.</p>
          </Card>
        )
      }
    </Load>
  );
}

function View({ r }: { r: Recs }) {
  const active = r.people.filter((p) => p.taps > 0).length;
  return (
    <>
      <Card title="To do" actions={<span className="muted small">Last run {dateTime(r.last_run)}</span>}>
        <TodoList items={r.todo} links={false} />
      </Card>

      <div className="kpis">
        <Kpi
          label="Personal tips used"
          value={share(r.used, r.tips)}
          sub={`${number(r.used)} of ${number(r.tips)} requested or played`}
        />
        <Kpi
          label="Own choices we had suggested"
          value={share(r.seen_before, r.chosen)}
          sub={`${number(r.seen_before)} of ${number(r.chosen)} titles in 8 weeks`}
        />
        <Kpi label="People who tap" value={`${active} of ${r.people.length}`} sub="in the last 8 weeks" />
        <Kpi label="Costs this month" value={euro(r.eur_month)} sub={`${euro(r.eur_total)} in total, tests included`} />
      </div>

      <div className="grid-2">
        <Card title="Which row gets used">
          <Rows r={r} />
        </Card>
        <Card title="New and repeated tips per week">
          <Weeks r={r} />
        </Card>
      </div>

      <Card title="People">
        <People r={r} />
      </Card>

      {r.backtests.length > 0 && (
        <Card title="Would the score have found it?">
          <Backtests r={r} />
        </Card>
      )}
      <Card title="Which model">
        <Models r={r} />
      </Card>
    </>
  );
}

function share(part: number, whole: number): string {
  return whole ? percent((100 * part) / whole) : "–";
}

function Rows({ r }: { r: Recs }) {
  const max = Math.max(1, ...r.rows.map((x) => x.used_pct ?? 0));
  return (
    <>
      <ul className="bars wide">
        {r.rows.map((x) => (
          <li key={x.row}>
            <span>
              {x.label}
              {x.personal && <span className="muted small"> personal</span>}
            </span>
            <span className="bar">
              <span style={{ width: `${(100 * (x.used_pct ?? 0)) / max}%` }} />
            </span>
            <span className="num">
              {percent(x.used_pct)}{" "}
              <span className="muted small">
                {number(x.used)} of {number(x.tips)}
              </span>
            </span>
          </li>
        ))}
      </ul>
      <p className="muted small">
        Used: chosen after it was shown (a request, or else the first play). In their own list and Continue watching a later
        play counts. What people watch on a streaming service is not in here, so these are lower bounds.
      </p>
    </>
  );
}

function Weeks({ r }: { r: Recs }) {
  return (
    <>
      <div className="chart">
        <ResponsiveContainer width="100%" height={240}>
          <BarChart data={r.weeks} margin={{ top: 8, right: 8, left: 0, bottom: 0 }}>
            <CartesianGrid vertical={false} stroke="var(--grid)" />
            <XAxis dataKey="week" tickFormatter={shortDate} tick={TICK} minTickGap={16} />
            <YAxis tick={TICK} width={44} />
            <Tooltip cursor={{ fill: "var(--hover)" }} contentStyle={TOOLTIP} labelFormatter={(w) => shortDate(String(w))} />
            <Legend />
            <Bar dataKey="new" name="New" stackId="tips" fill="var(--model-1)" stroke="var(--surface)" maxBarSize={36} isAnimationActive={false} />
            <Bar dataKey="repeated" name="Shown before" stackId="tips" fill="var(--grey)" stroke="var(--surface)" maxBarSize={36} radius={[4, 4, 0, 0]} isAnimationActive={false} />
          </BarChart>
        </ResponsiveContainer>
      </div>
      <p className="muted small">The personal rows of everyone together. A page that stays the same gives no reason to come back.</p>
    </>
  );
}

function People({ r }: { r: Recs }) {
  return (
    <div className="table-wrap">
      <table>
        <thead>
          <tr>
            <th>Person</th>
            <th className="num">Tips used</th>
            <th className="num" title="Titles they chose themselves in the last 8 weeks that had been a tip">
              Own choices
            </th>
            <th className="num" title="In the last 8 weeks">
              Taps
            </th>
            <th className="num hide-sm">Not for me</th>
            <th className="num hide-sm">Known titles</th>
            <th className="hide-sm">History from</th>
            <th className="hide-sm">Last play</th>
          </tr>
        </thead>
        <tbody>
          {r.people.map((p) => (
            <tr key={p.name}>
              <td>{p.name}</td>
              <td className="num">
                {number(p.used)} <span className="muted small">of {number(p.tips)}</span>
              </td>
              <td className="num">
                {number(p.seen_before)} <span className="muted small">of {number(p.chosen)}</span>
              </td>
              <td className="num">{number(p.taps)}</td>
              <td className="num hide-sm">{number(p.nope)}</td>
              <td className="num hide-sm">{number(p.known_titles)}</td>
              <td className="hide-sm nowrap">{p.last_export ? shortDate(p.last_export) : "no export"}</td>
              <td className="hide-sm nowrap">{p.last_play ? shortDate(p.last_play) : "–"}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** One row per date with a percentage per person. */
export function backtestData(rows: Recs["backtests"]) {
  const people = [...new Set(rows.map((x) => x.person))];
  const dates = new Map<string, Record<string, number | string>>();
  for (const x of rows) {
    const row = dates.get(x.date) ?? { date: x.date };
    row[x.person] = 100 * x.hits12;
    dates.set(x.date, row);
  }
  return { people, data: [...dates.values()].sort((a, b) => String(a.date).localeCompare(String(b.date))) };
}

function Backtests({ r }: { r: Recs }) {
  const { people, data } = backtestData(r.backtests);
  const popular = r.backtests.reduce((sum, x) => sum + x.popular12, 0) / r.backtests.length;
  return (
    <>
      <div className="chart">
        <ResponsiveContainer width="100%" height={220}>
          <LineChart data={data} margin={{ top: 8, right: 16, left: 0, bottom: 0 }}>
            <CartesianGrid vertical={false} stroke="var(--grid)" />
            <XAxis dataKey="date" tickFormatter={shortDate} tick={TICK} minTickGap={24} />
            <YAxis tickFormatter={(v: number) => `${v}%`} tick={TICK} width={44} domain={[0, "auto"]} />
            <Tooltip contentStyle={TOOLTIP} labelFormatter={(d) => shortDate(String(d))} formatter={(v) => percent(Number(v))} />
            <Legend />
            {people.map((name, i) => (
              <Line key={name} dataKey={name} stroke={COLORS[Math.min(i, COLORS.length - 1)]} strokeWidth={2} dot={{ r: 3 }} connectNulls isAnimationActive={false} />
            ))}
          </LineChart>
        </ResponsiveContainer>
      </div>
      <p className="muted small">
        Share of the top 12 that people watched afterwards, with their history replayed at an earlier date. A list of popular
        titles gets {percent(100 * popular)} on average. It only counts titles from their exports, so it moves with a new export or a change in the score.
      </p>
    </>
  );
}

function Models({ r }: { r: Recs }) {
  // The newest run that tested naming titles: one with only reasons says too little.
  const run = r.benchmarks.find((b) => b.rows.some((m) => m.hidden != null)) ?? r.benchmarks[0];
  return (
    <>
      <p>
        {Object.entries(r.models).map(([job, name]) => (
          <span key={job} className="price">
            <strong>{model(name)}</strong> <span className="muted">{JOBS[job] ?? job}</span>
          </span>
        ))}
      </p>
      {run ? (
        <>
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th>Model</th>
                  <th className="num" title="Watched titles we hid from the model and that it named">
                    Found
                  </th>
                  <th className="num hide-sm" title="Titles people requested or played later">
                    Later choices
                  </th>
                  <th className="num hide-sm" title="Watched after an earlier date">
                    Watched later
                  </th>
                  <th className="num hide-sm" title="Hits in the 12 it picked from the candidates">
                    Pick of 12
                  </th>
                  <th className="num" title="A blind judge, 0-100">
                    Reasons
                  </th>
                  <th className="num" title="One call that names titles">
                    Per call
                  </th>
                </tr>
              </thead>
              <tbody>
                {run.rows.map((m) => (
                  <tr key={m.model}>
                    <td>
                      {model(m.model)} {m.jobs.map((job) => <Badge key={job}>{JOBS[job] ?? job}</Badge>)}
                    </td>
                    <td className="num">{number(m.hidden)}</td>
                    <td className="num hide-sm">{number(m.real)}</td>
                    <td className="num hide-sm">{number(m.later)}</td>
                    <td className="num hide-sm">{number(m.pick)}</td>
                    <td className={`num tone-text-${scoreTone(m.reasons) ?? "none"}`}>{number(m.reasons, 1)}</td>
                    <td className="num">{euro(m.eur_titles)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <p className="muted small">
            Benchmark of {shortDate(run.date)}, {euro(run.eur)}. A difference smaller than the square root of the hits is chance.
          </p>
        </>
      ) : (
        <p className="muted">No benchmark yet. bench_models.py in the recommender compares models on the same viewing history.</p>
      )}
    </>
  );
}
