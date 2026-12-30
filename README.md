# subtitle-dashboard

A dashboard for the costs, the quality and the choice of models of two LLM services on my homelab:
[subtrans](https://github.com/DonnyWeijers/llm-subtitle-translation), which translates missing Dutch subtitles, and the
[watch recommendations](https://github.com/DonnyWeijers/llm-watch-recommender).

| Page | Answers |
|---|---|
| Overview | Does anything need me, and is the month within budget? A to-do list with links, the budget and the model new files start with, costs per model |
| Translations | What is wrong with this file? Search and filters, the judge's notes per line, the checks before and after the repair |
| Quality | How often does a translation fail, on which check, how was it repaired, and which model does best on real files? |
| Shows | Which show costs the most, scores lowest or fails most? |
| Benchmarks | Are the models in use still the right ones for the money? Every run of the benchmark side by side |
| Tips | Does anyone use the recommendations, which row works, who needs a new export, which model names the best titles? |

- **Rust** API (axum + SQLite) that reads subtrans' own log files
- **React + TypeScript** frontend, with types generated from the API's OpenAPI spec
- One small container: a static binary and the built frontend on a distroless image (~20 MB)

All amounts are in euros.

## Getting started

The repo includes a fake subtrans data folder in `example/` (made-up shows, ~90 translations over 75 days) and the real
benchmark results, so you can try the dashboard without subtrans. To run it on your own subtrans data, see
[Run it next to subtrans](#run-it-next-to-subtrans-homelab).

### Option 1: Docker

Needs Docker with Compose. Nothing else.

```sh
git clone https://github.com/DonnyWeijers/subtitle-dashboard.git
cd subtitle-dashboard
python3 scripts/make-example-data.py   # optional: move the example dates up to today
docker compose up --build
```

Open <http://localhost:8795>. Stop it with `Ctrl+C`, or `docker compose down` when it runs in the background (`-d`).

### Option 2: locally, without Docker

Needs [Rust](https://rustup.rs) (stable) and [Node.js](https://nodejs.org) 24.

```sh
git clone https://github.com/DonnyWeijers/subtitle-dashboard.git
cd subtitle-dashboard
cd web && npm ci && npm run build && cd ..   # build the frontend into web/dist
DATA_DIR=example BENCH_DIR=example/bench RECS_DIR=example/recs MAX_EUR=5 cargo run --release         # API and frontend on http://localhost:8080
```

### Option 3: development, with hot reload

Two terminals:

```sh
DATA_DIR=example BENCH_DIR=example/bench RECS_DIR=example/recs MAX_EUR=5 cargo run           # 1: API on http://localhost:8080
cd web && npm ci && npm run dev      # 2: frontend on http://localhost:5173, /api proxied to :8080
```

The frontend reloads on save; restart `cargo run` after an API change.

### About the example data

The summary shows *this* month, so the example data ages. `python3 scripts/make-example-data.py` (Python 3, no
packages) writes it again with dates up to today; the numbers stay the same (fixed seed).

## Screenshots

![Overview: a to-do list, the month's budget, five figures, costs per model, quality scores and the latest translations](docs/screenshots/overview.png)

![Benchmarks: score against price, the two runs side by side and the ranking](docs/screenshots/benchmarks.png)

<details>
<summary>More screenshots: tips, quality, translations, detail, phone</summary>

**Tips**: use per row and per person, new against repeated tips, the backtest and the model comparison

![Tips page](docs/screenshots/recommendations.png)

**Quality**: which check fails, how it was repaired, what the judge found, and every model on real files

![Quality page](docs/screenshots/quality.png)

**Translations**: search, filter on show, starting step, failed at first or weak, sort on any column

![Translations table](docs/screenshots/translations.png)

**Detail**: the judge's notes per line, the free checks and the repair passes

![Detail of one translation](docs/screenshots/detail.png)

**On a phone**

<img src="docs/screenshots/phone.png" alt="Overview on a phone" width="390">

</details>

The screenshots use the example data in `example/` (made-up shows).

## Tech stack

| Part | Built with |
|---|---|
| API | [Rust](https://www.rust-lang.org) (2024 edition), [axum](https://github.com/tokio-rs/axum) on [Tokio](https://tokio.rs), [tower-http](https://github.com/tower-rs/tower-http) for the static files |
| Data | [SQLite](https://sqlite.org) in memory via [rusqlite](https://github.com/rusqlite/rusqlite) (bundled), [serde](https://serde.rs) for the JSON files |
| API spec | [utoipa](https://github.com/juhaku/utoipa): OpenAPI 3.1 from the Rust types, served at `/api/openapi.json` |
| Frontend | [React](https://react.dev) 19, [TypeScript](https://www.typescriptlang.org), [Vite](https://vite.dev), [React Router](https://reactrouter.com) |
| Data fetching | [TanStack Query](https://tanstack.com/query) with [openapi-fetch](https://openapi-ts.dev/openapi-fetch/): typed calls, types generated by [openapi-typescript](https://openapi-ts.dev) |
| Charts | [Recharts](https://recharts.org) |
| Styling | Plain CSS with colour tokens; dark by default, light with a button (remembered per browser); works at phone width |
| Tests | `cargo test` (unit + API tests on fixtures), [Vitest](https://vitest.dev) + [Testing Library](https://testing-library.com) |
| Quality | rustfmt, Clippy, [ESLint](https://eslint.org) + typescript-eslint, `tsc --strict` |
| Container | Multi-stage Dockerfile: Node builds the frontend, Rust builds a static musl binary, [distroless](https://github.com/GoogleContainerTools/distroless) `static` runtime as non-root (~20 MB) |
| CI/CD | GitHub Actions, [cargo-deny](https://github.com/EmbarkStudios/cargo-deny), `npm audit`, [Trivy](https://trivy.dev) image scan, images to GHCR on a `v*` tag |
| Updates | [Renovate](https://docs.renovatebot.com) for cargo, npm, Docker and Actions |
| Example data | Python 3 (stdlib only) |

MIT licence, see [LICENSE](LICENSE).

## How it works

```
subtrans' data folder (read-only)      subtitle-dashboard                         browser
  costs.jsonl  one line per API call ─┐
                                      ├─▶ ingest every 15 s ─▶ SQLite (memory) ─▶ /api/* ─▶ React
  state.json   one entry per subtitle ┤
  settings.json  models and budget   ─┘
```

- subtrans is never written to; the folder is mounted read-only.
- `costs.jsonl` is append-only: only new, complete lines are read, from the byte offset reached last time.
  A line without its newline is still being written and waits for the next poll. A file that got shorter was
  replaced and is read again from the start.
- `state.json` is re-read when its modification time or size changes. A file caught mid-write doesn't parse;
  the old data stays until the next poll.
- `settings.json` (from subtrans, written when it starts) names the models in use and the budget for the better one.
  Without it, the model of a step is the last one seen there and the budget is unknown.
- SQLite runs in memory: it is a cache that is rebuilt from the files on every start, so there is nothing to back up.
- subtrans logs OpenRouter's exact cost in dollars; it is converted at `EUR_PER_USD` (the same rate subtrans uses).
- Test runs are counted in the costs but left out of everything about translations, like subtrans' own stats.

### The to-do list

`GET /api/status` lists what needs a person, most urgent first. Files count for 30 days, so an item goes away by itself.

| Item | When |
|---|---|
| Files still failing a check | Every repair failed |
| A show that keeps failing | Half or more of at least 4 files failed at first: usually its English subtitles |
| Many files failing | More than 25% of at least 8 files failed at first: a model probably changed |
| Files with a low score | Below subtrans' `THRESHOLD` |
| Over the limit | The month's costs, or what they are heading for, reach `MAX_EUR` |
| A model in use stops | The last benchmark found an end date for it |
| Benchmark due | The last run is 3 months old |
| Cheaper models without a score | The last run never had a judge look at them |
| Budget for step 2 used up | New files start with the cheap model until next month |

The expected costs follow subtrans' own rule: at the pace of the last 30 days, each file costs what step 2 costs until
the month reaches `BEST_FIRST_EUR`, and what step 1 costs after that. A model without files yet gets its price from the
benchmark.

### The repair route

subtrans starts a file at step 2 (the better model) while the month's budget lasts, and otherwise at step 1 (the cheap
one). Four free checks run on every translation: missing lines, English left in, odd line lengths, lines shifted onto
their neighbours. When a file fails one, the step that started redoes the failing 100-line batches, then the other step
does, and if it still fails, the other step redoes the whole file.

| `repair` | |
|---|---|
| `step1-batches` | Step 1's model redid the failing batches |
| `step2-batches` | Step 2's model redid the failing batches |
| `whole-file` | The step that didn't start redid the whole file |
| `unfixed` | Still failing a check after every pass: a weak translation |

### Benchmarks

`BENCH_DIR` holds one JSON file per run, from
[`bench/results/`](https://github.com/DonnyWeijers/llm-subtitle-translation/tree/main/bench/results) in the service's
repository. A new file shows up without a restart. *Then and now* uses only the passages and judges that every run shares.
"Step 1 now" and "step 2 now" come from subtrans' `settings.json`, so they follow a change of model.

### Recommendations

`RECS_DIR` holds `report.json`, which the recommender's daily job writes. It has counts per person, row and week, the costs,
the backtests and the model benchmarks, and no titles. `example/recs/report.json` shows the format. Without the file the
page says so, and the rest of the dashboard works as before.

A tip counts in the week someone first saw it, and as used when they chose it from then on: their request, or else their first
play. In their own rows (list, Continue watching) a later play counts. These items go on
the to-do list:

| Item | When |
|---|---|
| The last run failed, or is not from this week | An error in the report, or a run older than 8 days |
| The numbers are old | The report is older than 2 days |
| Viewing history is old | A person's last export is older than 90 days |
| No tip used from a row | A personal row that is still on the page, with at least 100 tips in 8 weeks and none used |
| No tap on their page | A person who has had a page for 8 weeks and tapped nothing in that time |
| Few known titles | A person with fewer than 10 |
| Choices that were never suggested | Under 30% of at least 10 titles people chose in 8 weeks had been a tip |

## Performance

Measured with v0.1.4 on the homelab (Intel i5-13500), release build, against subtrans' real data (150 translations, 1,970 calls)
and a 30× larger copy of the example data (4,600 translations, 43,450 calls):

| | Real data | 30× larger |
|---|---|---|
| Memory (RSS) | 2.8 MiB idle in the container, 18 MiB after the load test | 83 MiB after the load test |
| Start, files read and serving | 23 ms | 254 ms |
| API response, one client (p50) | 0.03–1.7 ms per endpoint | 2–33 ms per endpoint |
| API throughput, 16 clients | 550–2,400 requests/s per endpoint (33,000/s for `/api/health`) | 23–620 requests/s |
| Frontend (`/`), one client (p50) | 0.36 ms | 0.36 ms |
| Image | 20 MB | |

- Queries share one in-memory SQLite connection behind a mutex, so they run one at a time; with a single user and
  data that changes every few minutes that is plenty. The slowest queries scan all calls (`/api/costs?group=day`,
  `/api/checks`); a cache per ingest would make them as fast as `/api/health` if the data ever grows that far.
- Sockets use `TCP_NODELAY`. Without it, file responses (headers and body written separately) waited ~40 ms each
  for the client's delayed ACK.

**How fresh is the data?** The API reads new lines from subtrans' files every 15 s (`POLL_SECONDS`). The pages
refetch every 60 s, and when the browser tab gets focus again.

## API

`GET /api/openapi.json` has the full spec.

| Endpoint | |
|---|---|
| `GET /api/status` | The month's budget, the model a new file starts with, and the to-do list |
| `GET /api/summary?month=YYYY-MM` | Totals for a month (default: this month) and the score distribution |
| `GET /api/costs?group=day\|month\|model\|show&from=&to=` | Costs; `day` and `month` are split per model |
| `GET /api/translations?show=&weak=&failed=&start=&q=&sort=at\|score\|eur\|show&order=&page=&per_page=` | Paged list |
| `GET /api/translations/{id}` | One translation; the id is a stable hash of the subtitle's path |
| `GET /api/checks?days=30` | The free checks, the repairs and what the judge found |
| `GET /api/models?days=30` | Every model on real files: score, failures, price, speed |
| `GET /api/benchmarks` | Every benchmark run, newest first |
| `GET /api/recommendations` | Use of the recommendations, people, costs, backtests and benchmarks; `null` without a report |
| `GET /api/shows` | Per show |
| `GET /api/health` | Rows read, lines skipped, last read, last error |

## Configuration

| Variable | Default | |
|---|---|---|
| `DATA_DIR` | `/data` | subtrans' data folder |
| `BENCH_DIR` | `/bench` | The benchmark's results; without it the Benchmarks page is empty |
| `RECS_DIR` | `/recs` | The folder with the recommender's `report.json`; without it the Tips page is empty |
| `MAX_EUR` | | The most a month may cost, for the budget bar and the to-do list |
| `EUR_PER_USD` | `0.86` | Same rate as subtrans |
| `PORT` | `8080` | |
| `POLL_SECONDS` | `15` | |
| `STATIC_DIR` | `web/dist` (`/app/web` in the image) | Not found: the API only |
| `TZ` | | subtrans writes local time; set the same zone so "this month" matches |

## Run it next to subtrans (homelab)

[`compose.yaml`](compose.yaml) reads its settings from a `.env` next to it. Copy
[`.env.example`](.env.example) and point it at subtrans' data folder:

```sh
cp .env.example .env
# SUBTRANS_DATA=<subtrans' data folder, with costs.jsonl, state.json and settings.json>
# BENCH_RESULTS=<bench/results in a clone of llm-subtitle-translation>
# RECS_REPORT=<the folder with the recommender's report.json>
# RUN_AS=<uid:gid that can read those files, e.g. the user subtrans runs as>
# BIND=<the host address your reverse proxy connects to>, PORT=<a free port>
# TAG=<version>, e.g. 0.1.0
docker compose up -d --build
```

- The folder is mounted read-only and the container runs read-only, without capabilities, with its own health check
  (`subtitle-dashboard --healthcheck`; the distroless image has no curl).
- There is no login: put it behind a reverse proxy with authentication (it shows what is being watched).
- Updating: `git pull`, set the new `TAG`, `docker compose up -d --build`. The in-memory database is rebuilt from
  subtrans' files on start, so there is nothing to migrate or back up.
- Released images are also on GHCR (`ghcr.io/donnyweijers/subtitle-dashboard:<version>`, from a `v*` tag): replace
  `build: .` with that image to skip the local build.

## Development

- `cargo test`: unit tests (title parsing, repair route, to-do lists, budget) and API tests against `fixtures/` (a small fake dataset
  with exact expected numbers), including half-written and replaced files
- `cd web && npm test && npm run lint && npm run typecheck`
- `scripts/gen-api.sh`: after an API change, regenerates `openapi.json` and `web/src/api/schema.d.ts`; CI fails when
  they are out of date
- `scripts/make-example-data.py`: regenerates `example/` (fixed seed, dates up to today)

CI (GitHub Actions) runs `fmt`, `clippy`, the tests, `cargo deny` (advisories, licences), ESLint, `tsc`, Vitest and
`npm audit`, then builds the image and scans it with Trivy (fails on HIGH or CRITICAL). A `v*` tag pushes the image
to GHCR. Renovate keeps cargo, npm, Docker and Actions up to date.
