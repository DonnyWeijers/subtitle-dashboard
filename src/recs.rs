//! The recommendations of llm-watch-recommender: who uses which row, what it costs and which model does best. Read on
//! request from `report.json`, which the recommender writes every day. It holds counts, never titles.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::status::{Level, Todo};

/// The report is written every day, the pages every week.
const REPORT_DAYS: i64 = 2;
const RUN_DAYS: i64 = 8;
const EXPORT_DAYS: i64 = 90;
/// Below this many titles a page is mostly general suggestions.
const FEW_TITLES: i64 = 10;
/// A row without a used tip says something from this many tips.
const MANY_TIPS: i64 = 100;
const MIN_CHOSEN: i64 = 10;
/// The window of the to-do list; the recommender uses the same one for taps and own choices.
const RECENT_DAYS: i64 = 56;
const LOW_REACH_PCT: f64 = 30.0;

// ---------- the file ----------

#[derive(Deserialize)]
struct Report {
    generated: String,
    last_run: Option<String>,
    #[serde(default)]
    errors: Vec<String>,
    #[serde(default)]
    models: BTreeMap<String, String>,
    rows: Vec<RowName>,
    people: Vec<PersonIn>,
    weeks: Vec<WeekIn>,
    #[serde(default)]
    costs: Vec<CostIn>,
    #[serde(default)]
    backtests: Vec<Backtest>,
    #[serde(default)]
    benchmarks: Vec<BenchIn>,
}

#[derive(Deserialize)]
struct RowName {
    row: String,
    label: String,
    /// Whether the recommender picked the titles for this person.
    personal: bool,
}

#[derive(Deserialize)]
struct PersonIn {
    name: String,
    known_titles: Option<i64>,
    last_export: Option<String>,
    last_play: Option<String>,
    taps: i64,
    nope: i64,
    chosen: Chosen,
}

#[derive(Deserialize)]
struct Chosen {
    total: i64,
    seen_before: i64,
}

#[derive(Deserialize)]
struct WeekIn {
    person: String,
    week: String,
    row: String,
    shown: i64,
    first: i64,
    used: i64,
}

#[derive(Deserialize)]
struct CostIn {
    month: String,
    usd: f64,
}

#[derive(Deserialize)]
struct BenchIn {
    date: String,
    usd: f64,
    results: BTreeMap<String, BTreeMap<String, Outcome>>,
}

/// One test of a model; which figures it has depends on the test.
#[derive(Deserialize, Default)]
struct Outcome {
    hits: Option<i64>,
    hits12: Option<i64>,
    judge: Option<f64>,
    usd_per_call: Option<f64>,
}

// ---------- the API ----------

#[derive(Serialize, ToSchema)]
pub struct Recommendations {
    generated: String,
    last_run: Option<String>,
    /// Job (`titles`, `reasons`) -> `model@effort`.
    models: BTreeMap<String, String>,
    /// The current month.
    eur_month: f64,
    eur_total: f64,
    /// Personal tips since the first week, counted once per person and row, and those chosen afterwards.
    tips: i64,
    used: i64,
    /// Titles people chose themselves in the last 8 weeks, and how many had been a tip by then.
    chosen: i64,
    seen_before: i64,
    /// Most used first.
    rows: Vec<RowUse>,
    weeks: Vec<Week>,
    people: Vec<Person>,
    backtests: Vec<Backtest>,
    /// Newest first.
    benchmarks: Vec<RecBench>,
    pub todo: Vec<Todo>,
}

#[derive(Serialize, ToSchema)]
pub struct RowUse {
    row: String,
    label: String,
    personal: bool,
    tips: i64,
    used: i64,
    used_pct: Option<f64>,
}

/// The personal rows of everyone together.
#[derive(Serialize, ToSchema)]
pub struct Week {
    week: String,
    /// Shown to someone for the first time.
    new: i64,
    /// On the page before.
    repeated: i64,
}

#[derive(Serialize, ToSchema)]
pub struct Person {
    name: String,
    known_titles: Option<i64>,
    last_export: Option<String>,
    last_play: Option<String>,
    /// Taps on the page in the last 8 weeks.
    taps: i64,
    /// "Not for me" in the last 8 weeks.
    nope: i64,
    tips: i64,
    used: i64,
    chosen: i64,
    seen_before: i64,
}

/// The history replayed at an earlier date: which share of the top 12 was watched afterwards (0-1).
#[derive(Clone, Serialize, Deserialize, ToSchema)]
pub struct Backtest {
    date: String,
    person: String,
    hits12: f64,
    /// The same for a list of popular titles.
    popular12: f64,
}

#[derive(Serialize, ToSchema)]
pub struct RecBench {
    date: String,
    eur: f64,
    /// Most hidden titles found first.
    rows: Vec<RecBenchRow>,
}

#[derive(Serialize, ToSchema)]
pub struct RecBenchRow {
    model: String,
    /// The jobs this setting has now: `titles`, `reasons`.
    jobs: Vec<String>,
    /// Watched titles that were hidden from the model and that it named.
    hidden: Option<i64>,
    /// Titles people requested or played later.
    real: Option<i64>,
    /// Titles watched after the cut in the history.
    later: Option<i64>,
    /// Hits in the top 12 it picked from the candidates.
    pick: Option<i64>,
    /// The judge's score for its reasons, 0-100.
    reasons: Option<f64>,
    eur_titles: Option<f64>,
    eur_reasons: Option<f64>,
}

/// `Ok(None)` without a report: the recommender isn't used here.
pub fn load(dir: &Path, eur_per_usd: f64, today: &str) -> Result<Option<Recommendations>, String> {
    let path = dir.join("report.json");
    let failed = |e: String| format!("{}: {e}", path.display());
    let bytes = match fs::read(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        read => read.map_err(|e| failed(e.to_string()))?,
    };
    let report: Report = serde_json::from_slice(&bytes).map_err(|e| failed(e.to_string()))?;
    Ok(Some(build(report, eur_per_usd, today)))
}

fn build(report: Report, rate: f64, today: &str) -> Recommendations {
    let personal: BTreeSet<&str> = report.rows.iter().filter(|r| r.personal).map(|r| r.row.as_str()).collect();
    let mine = || report.weeks.iter().filter(|w| personal.contains(w.row.as_str()));

    let mut rows: Vec<RowUse> = report
        .rows
        .iter()
        .map(|r| {
            let of_row = || report.weeks.iter().filter(|w| w.row == r.row);
            let (tips, used) = (of_row().map(|w| w.first).sum(), of_row().map(|w| w.used).sum());
            RowUse {
                row: r.row.clone(),
                label: r.label.clone(),
                personal: r.personal,
                tips,
                used,
                used_pct: pct(used, tips),
            }
        })
        .filter(|r| r.tips > 0)
        .collect();
    rows.sort_by(|a, b| {
        b.used_pct.partial_cmp(&a.used_pct).unwrap_or(std::cmp::Ordering::Equal).then(b.tips.cmp(&a.tips))
    });

    let mut weeks: BTreeMap<&str, Week> = BTreeMap::new();
    for w in mine() {
        let week = weeks.entry(&w.week).or_insert_with(|| Week { week: w.week.clone(), new: 0, repeated: 0 });
        week.new += w.first;
        week.repeated += w.shown - w.first;
    }

    let people: Vec<Person> = report
        .people
        .iter()
        .map(|p| Person {
            name: p.name.clone(),
            known_titles: p.known_titles,
            last_export: p.last_export.clone(),
            last_play: p.last_play.clone(),
            taps: p.taps,
            nope: p.nope,
            tips: mine().filter(|w| w.person == p.name).map(|w| w.first).sum(),
            used: mine().filter(|w| w.person == p.name).map(|w| w.used).sum(),
            chosen: p.chosen.total,
            seen_before: p.chosen.seen_before,
        })
        .collect();

    let eur =
        |month: &str| rate * report.costs.iter().filter(|c| c.month.starts_with(month)).map(|c| c.usd).sum::<f64>();
    let todo = todo(&report, &people, today);
    let mut benchmarks: Vec<RecBench> = report.benchmarks.iter().map(|b| bench(b, rate, &report.models)).collect();
    benchmarks.sort_by(|a, b| b.date.cmp(&a.date));

    Recommendations {
        eur_month: eur(today.get(..7).unwrap_or(today)),
        eur_total: eur(""),
        tips: mine().map(|w| w.first).sum(),
        used: mine().map(|w| w.used).sum(),
        chosen: people.iter().map(|p| p.chosen).sum(),
        seen_before: people.iter().map(|p| p.seen_before).sum(),
        weeks: weeks.into_values().collect(),
        todo,
        generated: report.generated,
        last_run: report.last_run,
        models: report.models,
        backtests: report.backtests,
        rows,
        people,
        benchmarks,
    }
}

fn bench(b: &BenchIn, rate: f64, models: &BTreeMap<String, String>) -> RecBench {
    let mut rows: Vec<RecBenchRow> = b
        .results
        .iter()
        .map(|(model, tests)| {
            let test = |name: &str| tests.get(name);
            let hits = |name: &str| test(name).and_then(|t| t.hits);
            let eur = |names: &[&str]| names.iter().find_map(|n| test(n)?.usd_per_call).map(|usd| usd * rate);
            RecBenchRow {
                jobs: models.iter().filter(|(_, m)| *m == model).map(|(job, _)| job.clone()).collect(),
                hidden: hits("hidden"),
                real: hits("real"),
                later: hits("time"),
                pick: test("pick").and_then(|t| t.hits12),
                reasons: test("reasons").and_then(|t| t.judge),
                eur_titles: eur(&["hidden", "real", "time"]),
                eur_reasons: eur(&["reasons"]),
                model: model.clone(),
            }
        })
        .collect();
    rows.sort_by(|a, b| b.hidden.cmp(&a.hidden).then(b.real.cmp(&a.real)));
    RecBench { date: b.date.clone(), eur: b.usd * rate, rows }
}

fn todo(r: &Report, people: &[Person], today: &str) -> Vec<Todo> {
    let mut list = Vec::new();
    let mut add = |level, title: String, detail: &str| {
        list.push(Todo { level, title, detail: detail.into(), link: Some("/recommendations".into()) });
    };
    let age = |date: &str| Some(day_number(today)? - day_number(date)?);
    let names = |people: Vec<&Person>| people.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");

    let recent = |date: &str| age(date).is_some_and(|days| days <= RECENT_DAYS);
    let newest = r.weeks.iter().map(|w| w.week.as_str()).max().unwrap_or_default();

    for e in &r.errors {
        add(Level::Bad, format!("The last run of the recommendations failed for {e}"), "See the recommender's log.");
    }
    if r.last_run.as_deref().and_then(age).is_none_or(|days| days > RUN_DAYS) {
        let last = r.last_run.as_deref().map_or("never", |d| d.get(..10).unwrap_or(d));
        add(
            Level::Bad,
            format!("The recommendations are not from this week (last run: {last})"),
            "The weekly job did not finish. See the recommender's log.",
        );
    } else if age(&r.generated).is_none_or(|days| days > REPORT_DAYS) {
        add(
            Level::Bad,
            format!("The numbers of the recommendations are from {}", r.generated.get(..10).unwrap_or(&r.generated)),
            "The daily job did not write its report. See the recommender's log.",
        );
    }
    let old: Vec<_> =
        people.iter().filter(|p| p.last_export.as_deref().and_then(age).is_some_and(|d| d > EXPORT_DAYS)).collect();
    if !old.is_empty() {
        add(
            Level::Warn,
            format!("Viewing history older than {EXPORT_DAYS} days: {}", names(old)),
            "Add a new export of their streaming services. Without it their page doesn't know what they saw since, and \
             their use of it can't be measured.",
        );
    }
    // Rows that are still on the page, and the tips of the last 8 weeks: a changed or dropped row leaves the list.
    let dead: Vec<(&str, i64)> = r
        .rows
        .iter()
        .filter(|x| x.personal && r.weeks.iter().any(|w| w.row == x.row && w.week == newest))
        .filter_map(|x| {
            let tips = || r.weeks.iter().filter(|w| w.row == x.row && recent(&w.week));
            let (shown, used) = (tips().map(|w| w.first).sum(), tips().map(|w| w.used).sum::<i64>());
            (used == 0 && shown >= MANY_TIPS).then_some((x.label.as_str(), shown))
        })
        .collect();
    if !dead.is_empty() {
        add(
            Level::Info,
            format!(
                "No tip used in 8 weeks from: {}",
                dead.iter().map(|(label, tips)| format!("{label} ({tips})")).collect::<Vec<_>>().join(", ")
            ),
            "Change these rows or drop them, so the rows that do work get their place.",
        );
    }
    // Only who has had a page for 8 weeks, and still has one.
    let quiet: Vec<_> = people
        .iter()
        .filter(|p| {
            let weeks = || r.weeks.iter().filter(|w| w.person == p.name).map(|w| w.week.as_str());
            p.taps == 0 && weeks().any(|w| w == newest) && weeks().min().is_some_and(|first| !recent(first))
        })
        .collect();
    if !quiet.is_empty() {
        add(
            Level::Info,
            format!("No tap on their page in 8 weeks: {}", names(quiet)),
            "They may not know the page. Ask them, or send them the link.",
        );
    }
    let unknown: Vec<_> = people.iter().filter(|p| p.known_titles.is_some_and(|n| n < FEW_TITLES)).collect();
    if !unknown.is_empty() {
        add(
            Level::Info,
            format!("Fewer than {FEW_TITLES} known titles: {}", names(unknown)),
            "Their page is mostly general suggestions. An export of a streaming service makes it personal.",
        );
    }
    let (chosen, seen) = (people.iter().map(|p| p.chosen).sum(), people.iter().map(|p| p.seen_before).sum::<i64>());
    if chosen >= MIN_CHOSEN && pct(seen, chosen).is_some_and(|p| p < LOW_REACH_PCT) {
        add(
            Level::Info,
            format!("Only {seen} of the {chosen} titles people chose in 8 weeks had been a tip"),
            "The suggestions miss what they want. Compare the models that name titles, or add a source.",
        );
    }
    list
}

fn pct(part: i64, whole: i64) -> Option<f64> {
    (whole > 0).then(|| (1000.0 * part as f64 / whole as f64).round() / 10.0)
}

/// Days since 1970 for a text that starts with YYYY-MM-DD (Howard Hinnant's `days_from_civil`).
fn day_number(text: &str) -> Option<i64> {
    let mut parts = text.get(..10)?.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    Some(era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_numbers() {
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(day_number("2024-02-29T10:00:00").zip(day_number("2024-03-01")).map(|(a, b)| b - a), Some(1));
        assert_eq!(day_number("2026-10-03").zip(day_number("2026-12-30")).map(|(a, b)| b - a), Some(88));
        assert_eq!(day_number("never"), None);
    }

    fn report(change: impl FnOnce(&mut Report)) -> Vec<String> {
        let person = |name: &str| PersonIn {
            name: name.into(),
            known_titles: Some(200),
            last_export: Some("2026-12-01".into()),
            last_play: None,
            taps: 3,
            nope: 0,
            chosen: Chosen { total: 6, seen_before: 3 },
        };
        let mut report = Report {
            generated: "2026-12-30T06:45:10".into(),
            last_run: Some("2026-12-27T07:22".into()),
            errors: vec![],
            models: BTreeMap::new(),
            rows: vec![
                RowName { row: "series".into(), label: "Series".into(), personal: true },
                RowName { row: "top".into(), label: "Top 10".into(), personal: false },
            ],
            people: vec![person("ann"), person("bob")],
            weeks: [("ann", "series"), ("ann", "top"), ("bob", "series"), ("bob", "top")]
                .iter()
                .flat_map(|(person, row)| {
                    ["2026-10-11", "2026-12-27"].map(|week| WeekIn {
                        person: (*person).into(),
                        week: week.into(),
                        row: (*row).into(),
                        shown: 130,
                        first: 120,
                        used: 1,
                    })
                })
                .collect(),
            costs: vec![],
            backtests: vec![],
            benchmarks: vec![],
        };
        change(&mut report);
        build(report, 1.0, "2026-12-30").todo.into_iter().map(|t| format!("{:?}: {}", t.level, t.title)).collect()
    }

    #[test]
    fn nothing_to_do() {
        assert!(report(|_| ()).is_empty());
        let unused = |r: &mut Report, row: &str| r.weeks.iter_mut().filter(|w| w.row == row).for_each(|w| w.used = 0);
        assert!(report(|r| unused(r, "top")).is_empty()); // not a personal row
        assert!(
            report(|r| {
                unused(r, "series");
                r.weeks.retain(|w| w.row != "series" || w.week != "2026-12-27");
            })
            .is_empty()
        ); // the row was dropped
        assert!(
            report(|r| {
                r.people[1].taps = 0;
                r.weeks.retain(|w| w.person != "bob" || w.week == "2026-12-27");
            })
            .is_empty()
        ); // a new page
    }

    #[test]
    fn stopped_jobs() {
        assert_eq!(
            report(|r| r.last_run = Some("2026-12-20T07:22".into())),
            ["Bad: The recommendations are not from this week (last run: 2026-12-20)"]
        );
        assert_eq!(
            report(|r| r.generated = "2026-12-27T06:45:10".into()),
            ["Bad: The numbers of the recommendations are from 2026-12-27"]
        );
    }

    #[test]
    fn people_and_rows() {
        let list = report(|r| {
            r.errors = vec!["bob".into()];
            r.people[0].last_export = Some("2026-09-01".into());
            r.people[1].last_export = None; // never had one: nothing to renew
            r.people[1].known_titles = Some(4);
            r.people[1].taps = 0;
            r.people[1].chosen.seen_before = 0;
            r.weeks.iter_mut().for_each(|w| w.used = 0);
        });
        assert_eq!(
            list,
            [
                "Bad: The last run of the recommendations failed for bob",
                "Warn: Viewing history older than 90 days: ann",
                "Info: No tip used in 8 weeks from: Series (240)",
                "Info: No tap on their page in 8 weeks: bob",
                "Info: Fewer than 10 known titles: bob",
                "Info: Only 3 of the 12 titles people chose in 8 weeks had been a tip",
            ]
        );
    }
}
