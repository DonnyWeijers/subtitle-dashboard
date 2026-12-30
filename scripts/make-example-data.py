#!/usr/bin/env python3
"""Writes a fake but realistic subtrans data folder to example/ (costs.jsonl, state.json, settings.json), for trying
the dashboard locally. Made-up shows, nothing from a real library. Stdlib only.

The data covers the last DAYS days up to today, so "this month" has data: run it again to move the dates.
Same seed, same shape: the numbers follow what subtrans does: 100-line batches, ~14% failing a free check and repaired
(mostly by redoing batches), an AI judge on ~20%. For the last SWITCH days files start at step 2, the better model, until
the month has cost BEST_FIRST_EUR; before that they always started at step 1 and step 2 was another model.

example/recs/ is what llm-watch-recommender's report looks like, with made-up people, models and numbers.
example/bench/ holds the real results of the benchmark in llm-subtitle-translation; this script leaves it alone.

    python3 scripts/make-example-data.py [--days 75] [--out example]
"""
import argparse
import datetime as dt
import json
import random
from pathlib import Path

STEP1 = "openai/gpt-6-luna"
STEP2 = "openai/gpt-6.2-sol"
OLD_STEP2 = "google/gemini-3.7-flash"
SWITCH = 40
BEST_FIRST_EUR, EUR_PER_USD = 2.0, 0.86
LIMITS = {"missing": 0.02, "untranslated": 0.03, "odd_length": 0.03, "shifted": 0.015}
JUDGE = "anthropic/claude-sonnet-5.5"
BATCH = 100
CHECKS = ["missing", "untranslated", "odd_length", "shifted"]

SERIES = {
    "Harbour Watch": (3, 12, ["Low Tide", "Fog", "Pilot", "Ballast", "The Lock", "Night Ferry", "Dry Dock", "Mooring"]),
    "The Night Bakery": (9, 10, ["Bread Week", "Pastry", "Semi Final", "The Final", "Biscuits", "Cake Week"]),
    "Northern Signal": (2, 8, ["Static", "Relay", "Blackout", "Frequency", "Dead Air"]),
    "Kitchen Brigade": (23, 14, ["Restaurant Wars", "Finale", "Street Food", "Quickfire", "Family Meal"]),
    "Ward 7": (12, 22, ["Triage", "Night Shift", "Code Blue", "Discharge", "Rounds"]),
    "Precinct 14": (14, 22, ["Stakeout", "Cold Case", "Badge", "Lineup", "Wiretap"]),
}
FILMS = ["Paper Lanterns (2016)", "The Long Crossing (2021)", "Glass Orchard (2019)", "Iron Meadow (2023)"]
NOTES = [
    ("meaning", "An idiom is translated word for word; the Dutch reads oddly."),
    ("meaning", "A joke depends on English wordplay and is lost."),
    ("fluency", "Stiff sentence; a native speaker would say it shorter."),
    ("grammar", "Wrong word order in a subordinate clause."),
    ("untranslated", "A short English line was left as is."),
    ("register", "Too formal ('u') for friends talking."),
]


def recommendations(now):
    """example/recs/report.json: made-up people, 13 weekly runs, ignored tips off the page after 3 runs since week 9."""
    rows = [("finds", "You may not know these", True, 8, 0.05), ("series", "Series", True, 12, 0.02),
            ("films", "Films", True, 12, 0.02), ("because", "Because you watched", True, 16, 0.0),
            ("top10", "Top 10 of the week", False, 10, 0.01), ("new", "New in the library", False, 12, 0.05),
            ("mylist", "Their own list", False, 5, 0.2), ("continue", "Continue watching", False, 3, 0.15)]
    people = [("Robin", 420, 20, 31, 2, (9, 4)), ("Sam", 95, 104, 12, 0, (7, 2)), ("Noor", 6, None, 0, 0, (4, 0))]
    run = now.date() - dt.timedelta(days=(now.weekday() + 1) % 7)
    runs = [run - dt.timedelta(weeks=12 - i) for i in range(13)]
    weeks = []
    for name, *_ in people:
        for row, _, personal, size, rate in rows:
            for i, week in enumerate(runs):
                if row == "finds" and i < 9:
                    continue
                new = size if i in (0, 9 if personal else 0) else round(size * random.uniform(*((0.3, 0.45) if personal and i > 9
                                                                                               else (0.08, 0.2))))
                weeks.append({"person": name, "week": f"{week}", "row": row, "shown": size, "first": new,
                              "used": sum(random.random() < rate for _ in range(new))})
    month = [f"{now:%Y-%m}", f"{now.replace(day=1) - dt.timedelta(days=1):%Y-%m}"]
    tests = {"example/large@low": (61, 9, 12, 14, 84, .031), "example/careful@low": (58, 8, 11, 13, 86, .034),
             "example/quick@high": (44, 6, 9, 11, 71, .004), "example/small@medium": (37, 5, 8, 10, 76, .001)}
    return {
        "generated": f"{now:%Y-%m-%dT%H:%M:%S}", "last_run": f"{run}T07:22", "errors": [],
        "models": {"titles": "example/quick@high", "reasons": "example/small@medium"},
        "rows": [{"row": row, "label": label, "personal": personal} for row, label, personal, *_ in rows],
        "people": [{"name": name, "known_titles": known,
                    "last_export": None if age is None else f"{now.date() - dt.timedelta(days=age)}",
                    "last_play": f"{now.date() - dt.timedelta(days=3)}", "taps": taps, "nope": nope,
                    "chosen": {"total": chosen[0], "seen_before": chosen[1]}} for name, known, age, taps, nope, chosen in people],
        "weeks": weeks,
        "costs": [{"month": m, "model": model, "usd": usd, "calls": n} for m in reversed(month)
                  for model, usd, n in (("example/quick", 0.14, 12), ("example/small", 0.06, 40))],
        "backtests": [{"date": f"{week}", "person": name, "watched": 60, "hits12": round(base + random.choice((0, 0, 1)) / 24, 3),
                       "popular12": 0.0, "candidates": 0.17} for week in runs for name, base in (("Robin", 0.29), ("Sam", 0.08))],
        "benchmarks": [{"date": f"{runs[6]}", "usd": 3.1, "results": {
            model: {"hidden": {"hits": hidden, "usd_per_call": usd}, "real": {"hits": real}, "time": {"hits": later},
                    "pick": {"hits12": pick}, "reasons": {"judge": judge, "usd_per_call": round(usd / 3, 5)}}
            for model, (hidden, real, later, pick, judge, usd) in tests.items()}}],
    }


def usd_step1(lines):
    return round(lines * random.uniform(9e-6, 1.6e-5), 7)


def usd_step2(lines, model=STEP2):
    low, high = (2.0e-4, 2.8e-4) if model == STEP2 else (1.2e-4, 1.9e-4)
    return round(lines * random.uniform(low, high), 7)


def check_shares(fail=()):
    shares = {"missing": 0.0, "untranslated": round(random.uniform(0, 0.02), 4),
              "odd_length": round(random.uniform(0, 0.025), 4), "shifted": round(random.uniform(0, 0.012), 4)}
    for name in fail:
        shares[name] = round(LIMITS[name] * random.uniform(1.3, 4), 4)
    return shares


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--days", type=int, default=75)
    ap.add_argument("--out", default="example")
    args = ap.parse_args()
    random.seed(72)

    now = dt.datetime.now().replace(microsecond=0)
    start = now - dt.timedelta(days=args.days)
    calls, state = [], {}

    def log(t, kind, model, usd, title):
        calls.append({"t": t.isoformat(), "kind": kind, "model": model, "usd": usd, "title": title})

    # Which subtitles to translate: a backlog early on, then a few a day.
    items = []
    for show, (season, count, names) in SERIES.items():
        for ep in range(1, count + 1):
            items.append(("series", show, season, ep, names[(ep - 1) % len(names)]))
    for film in FILMS:
        items.append(("movie", film, None, None, None))
    random.shuffle(items)

    planned = []
    for i, item in enumerate(items):
        # first third in the first days (catching up), the rest spread out
        day = random.uniform(0, 4) if i < len(items) // 3 else random.uniform(4, args.days)
        t = start + dt.timedelta(days=day, hours=random.uniform(0, 14))
        if t > now:
            t = now - dt.timedelta(minutes=random.randint(5, 600))
        planned.append((t.replace(microsecond=0), item))  # subtrans logs whole seconds

    for t, (kind, show, season, ep, name) in sorted(planned, key=lambda p: p[0]):
        if kind == "series":
            label = f"{show} - S{season:02d}E{ep:02d} - {name}"
            file = f"{label}.en.srt"
            path = f"/media/shows/{show}/Season {season}/{label}.nl.srt"
            lines = random.randint(450, 1100)
        else:
            label = show.rsplit(" (", 1)[0]
            file = f"{show}.en.hi.srt"
            path = f"/media/films/{show}/{show}.nl.srt"
            lines = random.randint(1100, 1800)
        title = f"{label} · {file}"
        batches = -(-lines // BATCH)

        month = t.isoformat()[:7]
        spent = EUR_PER_USD * sum(c["usd"] for c in calls if c["t"].startswith(month))
        switched = t > now - dt.timedelta(days=SWITCH)
        step2 = STEP2 if switched else OLD_STEP2
        begin = 2 if switched and spent < BEST_FIRST_EUR else 1
        model_of = {1: STEP1, 2: step2}

        usd, tier, models, first = 0.0, begin, {model_of[begin]}, None

        def call(step, size, seconds):
            cost = usd_step1(size) if step == 1 else usd_step2(size, step2)
            log(t + dt.timedelta(seconds=seconds), "translate", model_of[step], cost, title)
            return cost

        for b in range(batches):
            usd += call(begin, min(BATCH, lines - b * BATCH), 4 * b)
        failed, final_fail = [], []
        if random.random() < (0.14 if begin == 1 else 0.07):  # the first translation fails a free check
            failed = random.choices(CHECKS, weights=[1, 1, 1, 8])[:1]
            first = {"model": model_of[begin], "checks": check_shares(failed), "failed": failed, "redo": []}
            route = random.choices(["same", "other", "file", "unfixed"], weights=[68, 12, 10, 10])[0]
            bad, other = random.randint(1, 2), 3 - begin
            passes = [(begin, bad)] + [(other, bad)] * (route != "same") + [(other, "all")] * (route in ("file", "unfixed"))
            for n, (step, count) in enumerate(passes):
                last = n == len(passes) - 1
                still = failed if not last or route == "unfixed" else []
                usd += sum(call(step, BATCH, 60 + 20 * n + b) for b in range(batches if count == "all" else count))
                first["redo"].append({"model": model_of[step], "effort": "medium" if step == 1 and count != "all" else None,
                                      "batches": count, "failed": still})
                models.add(model_of[step])
                tier = step
            final_fail = failed if route == "unfixed" else []

        score = accuracy = fluency = None
        problems, judge_usd = [], 0.0
        if random.random() < 0.2:
            score = max(40, min(97, round(random.gauss(62 if final_fail else 86 if begin == 2 else 81, 6))))
            accuracy = max(40, min(99, score + random.randint(-4, 4)))
            fluency = max(40, min(99, score + random.randint(-5, 3)))
            problems = [{"line": random.randint(1, lines), "type": k, "note": note}
                        for k, note in random.sample(NOTES, k=random.choice([0, 1, 2, 3, 5]))]
            judge_usd = round(random.uniform(0.008, 0.016), 5)
            log(t + dt.timedelta(seconds=150), "judge", JUDGE, judge_usd, title)

        at = (t + dt.timedelta(seconds=160)).isoformat()
        state[path] = {
            "title": title, "lang": "Dutch", "start": begin, "tier": tier, "model": model_of[tier],
            "models_used": sorted(models),
            "lines": lines, "missing": random.randint(3, 20) if "missing" in final_fail else 0,
            "checks": check_shares(final_fail), "failed_checks": final_fail,
            "step1": first if begin == 1 else None, "step2": first if begin == 2 else None,
            "score": score, "accuracy": accuracy, "fluency": fluency, "problems": problems[:5],
            "weak": bool(final_fail), "usd": round(usd, 5), "judge_usd": judge_usd,
            "seconds": round(20 + lines / 25 + (90 if first else 0)), "at": at,
            "history": [{"tier": tier, "score": score, "failed": final_fail, "at": at}],
        }

    # One test run, like subtrans' own TEST entries.
    log(start + dt.timedelta(hours=2), "translate", STEP1, 0.0004, "TEST sample S01E01")
    calls.sort(key=lambda c: c["t"])

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    with open(out / "costs.jsonl", "w") as f:
        f.writelines(json.dumps(c) + "\n" for c in calls)
    with open(out / "state.json", "w") as f:
        json.dump(state, f, indent=1)
    with open(out / "settings.json", "w") as f:
        json.dump({"steps": {"1": STEP1, "2": STEP2}, "best_first_eur": BEST_FIRST_EUR, "limits": LIMITS, "judge": JUDGE,
                   "judge_rate": 0.2, "threshold": 72}, f, indent=1)
    (out / "recs").mkdir(exist_ok=True)
    with open(out / "recs/report.json", "w") as f:
        json.dump(recommendations(now), f, indent=1)
    print(f"{out}: {len(calls)} calls, {len(state)} translations, {start:%Y-%m-%d} to {now:%Y-%m-%d}")


if __name__ == "__main__":
    main()
