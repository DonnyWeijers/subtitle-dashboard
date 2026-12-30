//! Where the month stands and what needs a person: the budget, the model a new file starts with, and a to-do list.

use std::collections::BTreeMap;

use rusqlite::Connection;
use serde::Serialize;
use utoipa::ToSchema;

use crate::bench::BenchRun;
use crate::db::{Settings, not_test};

/// Days back for the to-do list and the pace.
const RECENT: i64 = 30;
/// Below these numbers of files a share says nothing.
const MIN_FILES: i64 = 8;
const MIN_FILES_SHOW: i64 = 4;
const HIGH_FAIL_PCT: f64 = 25.0;
const BENCH_EVERY_MONTHS: i64 = 3;

#[derive(Serialize, ToSchema)]
pub struct Status {
    /// YYYY-MM
    month: String,
    eur_month: f64,
    /// New files start at step 2 until the month has cost this much; 0 = always at step 1.
    best_first_eur: f64,
    /// The most a month may cost (`MAX_EUR`).
    max_eur: Option<f64>,
    /// The month's costs at the pace of the last 30 days.
    projected_eur: f64,
    /// A full month at that pace.
    typical_eur: f64,
    /// Files per 30 days.
    pace: i64,
    /// How many more files can start at step 2 this month.
    files_left: Option<i64>,
    /// The step a new Dutch file starts at now.
    start_step: i64,
    steps: Vec<StepNow>,
    /// Most urgent first; empty when nothing needs attention.
    todo: Vec<Todo>,
}

#[derive(Serialize, ToSchema)]
pub struct StepNow {
    step: i64,
    model: String,
    /// Judge and repairs included; from the benchmark while production has no file yet.
    eur_per_file: Option<f64>,
    from_benchmark: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Bad,
    Warn,
    Info,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Todo {
    pub level: Level,
    pub title: String,
    /// What to do about it.
    pub detail: String,
    /// A page of the dashboard with the matching rows.
    pub link: Option<String>,
}

impl Todo {
    pub fn unreadable(title: &str, error: String) -> Self {
        Self { level: Level::Bad, title: title.into(), detail: error, link: None }
    }
}

impl Status {
    /// More items, each after the ones of the same level that are there.
    pub fn add(&mut self, more: Vec<Todo>) {
        self.todo.extend(more);
        self.todo.sort_by_key(|t| t.level);
    }
}

/// The model of each step: from subtrans' settings, or else the last one seen at that step.
pub fn steps(conn: &Connection, settings: &Settings) -> rusqlite::Result<BTreeMap<i64, String>> {
    let set: BTreeMap<i64, String> =
        settings.steps.iter().filter_map(|(step, model)| Some((step.parse().ok()?, model.clone()))).collect();
    if !set.is_empty() {
        return Ok(set);
    }
    // SQLite takes the bare column from the row with MAX(at).
    let sql = format!("SELECT step, model, MAX(at) FROM translations WHERE {} GROUP BY step", not_test());
    conn.prepare(&sql)?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}

pub fn status(
    conn: &Connection,
    settings: &Settings,
    max_eur: Option<f64>,
    runs: &[BenchRun],
    last_error: Option<&str>,
) -> rusqlite::Result<Status> {
    let (month, days_left): (String, i64) = conn.query_row(
        "SELECT strftime('%Y-%m', 'now', 'localtime'),
                CAST(strftime('%d', 'now', 'localtime', 'start of month', '+1 month', '-1 day') AS INTEGER)
                - CAST(strftime('%d', 'now', 'localtime') AS INTEGER)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let eur_month: f64 =
        conn.query_row("SELECT COALESCE(SUM(eur), 0) FROM calls WHERE month = ?1", [&month], |r| r.get(0))?;
    let recent =
        format!("{} AND at >= strftime('%Y-%m-%dT%H:%M:%S', 'now', 'localtime', '-{RECENT} days')", not_test());
    let (pace, weak, poor, checked, failed): (i64, i64, i64, i64, i64) = conn.query_row(
        &format!(
            "SELECT COUNT(*), COALESCE(SUM(weak), 0), COALESCE(SUM(score < ?1 AND NOT weak), 0),
                    COUNT(checks), COALESCE(SUM(first_try IS NOT NULL AND checks IS NOT NULL), 0)
             FROM translations WHERE {recent}"
        ),
        [settings.threshold.unwrap_or(0.0)],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    let failing_shows = conn
        .prepare(&format!(
            "SELECT show, COUNT(*), SUM(first_try IS NOT NULL) AS failed FROM translations
             WHERE {recent} AND checks IS NOT NULL
             GROUP BY show HAVING COUNT(*) >= {MIN_FILES_SHOW} AND 2 * failed >= COUNT(*) ORDER BY failed DESC"
        ))?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;

    let models = steps(conn, settings)?;
    let mut steps = Vec::new();
    for (&step, model) in &models {
        let measured: Option<f64> = conn.query_row(
            &format!(
                "SELECT AVG(eur + judge_eur) FROM translations WHERE {} AND start = ?1 AND start_model = ?2",
                not_test()
            ),
            (step, model),
            |r| r.get(0),
        )?;
        let benchmark = || runs.iter().flat_map(|r| &r.rows).find(|r| r.is(model)).and_then(|r| r.eur_per_episode);
        steps.push(StepNow {
            step,
            model: model.clone(),
            eur_per_file: measured.or_else(benchmark),
            from_benchmark: measured.is_none(),
        });
    }
    let price = |step: i64| steps.iter().find(|s| s.step == step).and_then(|s| s.eur_per_file);
    let costs = Costs { best_first: settings.best_first_eur, step1: price(1), step2: price(2) };
    let start_step = if costs.starts_at_step_2(eur_month) { 2 } else { 1 };
    let projected_eur = costs.after(eur_month, (pace * days_left + RECENT / 2) / RECENT);

    let todo = todo(&Facts {
        month: &month,
        weak,
        poor,
        threshold: settings.threshold.unwrap_or(0.0),
        checked,
        failed,
        failing_shows,
        eur_month,
        projected_eur,
        max_eur,
        budget_used: settings.best_first_eur > 0.0 && start_step == 1,
        best_first_eur: settings.best_first_eur,
        models: &models,
        latest: runs.first(),
        last_error,
    });
    Ok(Status {
        eur_month,
        best_first_eur: settings.best_first_eur,
        max_eur,
        projected_eur,
        typical_eur: costs.after(0.0, pace),
        pace,
        files_left: costs.files_left(eur_month),
        start_step,
        steps,
        todo,
        month,
    })
}

/// What files cost, by the step they start at.
struct Costs {
    best_first: f64,
    step1: Option<f64>,
    step2: Option<f64>,
}

impl Costs {
    fn starts_at_step_2(&self, spent: f64) -> bool {
        spent < self.best_first
    }

    /// The month's costs after `files` more: step 2 until the budget is used, then step 1, like subtrans does.
    fn after(&self, spent: f64, files: i64) -> f64 {
        (0..files).fold(spent, |spent, _| {
            spent + if self.starts_at_step_2(spent) { self.step2 } else { self.step1 }.unwrap_or(0.0)
        })
    }

    fn files_left(&self, spent: f64) -> Option<i64> {
        let price = self.step2.filter(|p| *p > 0.0 && self.best_first > 0.0)?;
        Some(((self.best_first - spent).max(0.0) / price).ceil() as i64)
    }
}

struct Facts<'a> {
    month: &'a str,
    weak: i64,
    poor: i64,
    threshold: f64,
    checked: i64,
    failed: i64,
    /// Show, files, files that failed.
    failing_shows: Vec<(String, i64, i64)>,
    eur_month: f64,
    projected_eur: f64,
    max_eur: Option<f64>,
    budget_used: bool,
    best_first_eur: f64,
    models: &'a BTreeMap<i64, String>,
    latest: Option<&'a BenchRun>,
    last_error: Option<&'a str>,
}

fn todo(f: &Facts) -> Vec<Todo> {
    let mut list = Vec::new();
    let mut add = |level, title: String, detail: String, link: Option<String>| {
        list.push(Todo { level, title, detail, link });
    };
    let bench = || Some("/benchmarks".to_string());

    if let Some(e) = f.last_error {
        add(Level::Bad, "The dashboard can't read subtrans' files".into(), e.into(), None);
    }
    if let Some(max) = f.max_eur {
        if f.eur_month >= max {
            add(
                Level::Bad,
                format!("This month cost more than {}", euro(max)),
                "Find the show that caused it, and check the cap of the API key.".into(),
                Some("/shows".into()),
            );
        } else if f.projected_eur >= max {
            add(
                Level::Warn,
                format!("This month is heading for {}, over the limit of {}", euro(f.projected_eur), euro(max)),
                "Lower BEST_FIRST_EUR, or hold back a large batch of new episodes until next month.".into(),
                None,
            );
        }
    }
    if f.weak > 0 {
        add(
            Level::Bad,
            format!("{} still failing a check", files(f.weak)),
            "Lines are missing, English or on the wrong moment. Try another release of the episode.".into(),
            Some("/translations?weak=true".into()),
        );
    }
    for (show, count, failed) in &f.failing_shows {
        add(
            Level::Warn,
            format!("{show}: {failed} of {count} files failed at first"),
            "So many failures in one show usually point at its English subtitles. Try another source.".into(),
            Some(format!("/translations?failed=true&show={}", encode(show))),
        );
    }
    let fail_pct = 100.0 * f.failed as f64 / f.checked.max(1) as f64;
    if f.checked >= MIN_FILES && fail_pct > HIGH_FAIL_PCT {
        add(
            Level::Warn,
            format!("{fail_pct:.0}% of the files failed a check at first"),
            format!("Above {HIGH_FAIL_PCT:.0}% a model has probably changed. See which check and which model."),
            Some("/quality".into()),
        );
    }
    if f.poor > 0 {
        add(
            Level::Warn,
            format!("{} scored below {:.0}", files(f.poor), f.threshold),
            "Fine for the free checks, but not for the judge. Read its notes on the page of the file.".into(),
            Some("/translations?sort=score&order=asc".into()),
        );
    }
    if let Some(run) = f.latest {
        for warning in run.warnings.iter().filter(|w| f.models.values().any(|m| w.contains(m.as_str()))) {
            add(Level::Warn, warning.clone(), "Pick its replacement from the benchmark.".into(), bench());
        }
        if months(f.month).zip(months(&run.run)).is_some_and(|(now, then)| now - then >= BENCH_EVERY_MONTHS) {
            add(
                Level::Warn,
                format!("The last benchmark is from {}", run.run),
                "Run it again: new models come out every few weeks.".into(),
                bench(),
            );
        }
        let limit = run.rows.iter().find(|r| r.step_now == Some(2)).and_then(|r| r.eur_per_episode);
        let unknown = run
            .rows
            .iter()
            .filter(|r| r.never_judged() && r.eur_per_episode.zip(limit).is_some_and(|(price, limit)| price < limit))
            .count();
        if unknown > 0 {
            add(
                Level::Info,
                format!(
                    "{unknown} cheaper model{} never got a score from a judge",
                    if unknown == 1 { "" } else { "s" }
                ),
                "They may be better value than step 2. The next benchmark gives each of them a first look.".into(),
                bench(),
            );
        }
    }
    if f.budget_used {
        add(
            Level::Info,
            format!("The {} for step 2 is used up", euro(f.best_first_eur)),
            format!(
                "New files start with {} until next month. Raise BEST_FIRST_EUR for more of the better model.",
                f.models.get(&1).map_or("step 1", |m| m.rsplit('/').next().unwrap_or(m))
            ),
            None,
        );
    }
    list.sort_by_key(|t| t.level); // stable: the order above within a level
    list
}

/// Written the way the pages do.
fn euro(value: f64) -> String {
    format!("€ {value:.2}").replace('.', ",")
}

fn files(n: i64) -> String {
    format!("{n} translation{}", if n == 1 { "" } else { "s" })
}

/// Months since year 0, for YYYY-MM.
fn months(text: &str) -> Option<i64> {
    let (year, month) = text.split_once('-')?;
    Some(year.parse::<i64>().ok()? * 12 + month.parse::<i64>().ok()?)
}

/// For a value in a query string.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else { format!("%{b:02X}") })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::BenchRow;

    #[test]
    fn costs_follow_the_budget() {
        let costs = Costs { best_first: 2.0, step1: Some(0.01), step2: Some(0.5) };
        assert!((costs.after(0.0, 3) - 1.5).abs() < 1e-9);
        assert!((costs.after(0.0, 10) - 2.06).abs() < 1e-9); // 4 at step 2, 6 at step 1
        assert_eq!(costs.files_left(0.9), Some(3)); // the one that crosses the line still starts at step 2
        assert_eq!(costs.files_left(2.5), Some(0));
        let step_1_only = Costs { best_first: 0.0, ..costs };
        assert!((step_1_only.after(0.0, 10) - 0.1).abs() < 1e-9);
        assert_eq!(step_1_only.files_left(0.0), None);
    }

    fn titles<'a>(change: impl FnOnce(&mut Facts<'a>)) -> Vec<String> {
        let models: &'static _ =
            Box::leak(Box::new(BTreeMap::from([(1, "openai/luna".to_string()), (2, "openai/sol".to_string())])));
        let mut facts = Facts {
            month: "2026-12",
            weak: 0,
            poor: 0,
            threshold: 72.0,
            checked: 20,
            failed: 2,
            failing_shows: vec![],
            eur_month: 1.0,
            projected_eur: 2.0,
            max_eur: Some(5.0),
            budget_used: false,
            best_first_eur: 2.0,
            models,
            latest: None,
            last_error: None,
        };
        change(&mut facts);
        todo(&facts).into_iter().map(|t| format!("{:?}: {}", t.level, t.title)).collect()
    }

    #[test]
    fn nothing_to_do() {
        assert!(titles(|_| ()).is_empty());
        assert!(titles(|f| (f.checked, f.failed) = (3, 3)).is_empty()); // too few to say anything
    }

    #[test]
    fn most_urgent_first() {
        let list = titles(|f| {
            f.budget_used = true;
            f.failed = 8;
            f.poor = 1;
            f.weak = 2;
        });
        assert_eq!(
            list,
            [
                "Bad: 2 translations still failing a check",
                "Warn: 40% of the files failed a check at first",
                "Warn: 1 translation scored below 72",
                "Info: The € 2,00 for step 2 is used up",
            ]
        );
    }

    #[test]
    fn budget() {
        assert_eq!(titles(|f| f.eur_month = 5.2), ["Bad: This month cost more than € 5,00"]);
        assert_eq!(
            titles(|f| f.projected_eur = 6.0),
            ["Warn: This month is heading for € 6,00, over the limit of € 5,00"]
        );
    }

    #[test]
    fn benchmark() {
        let row = |model: &str, step_now, judges, price| BenchRow {
            model: model.into(),
            step_now,
            judges,
            eur_per_episode: Some(price),
            ..Default::default()
        };
        let run = BenchRun {
            run: "2026-09".into(),
            warnings: vec!["openai/sol stops on 2027-01-28".into(), "google/old stops on 2027-01-28".into()],
            rows: vec![
                row("openai/sol@low", Some(2), Some(84.0), 0.16),
                row("a/cheap", None, None, 0.01),
                row("a/dear", None, None, 0.3),
                row("a/judged", None, Some(60.0), 0.01),
            ],
            ..Default::default()
        };
        assert_eq!(
            titles(|f| f.latest = Some(&run)),
            [
                "Warn: openai/sol stops on 2027-01-28", // not google/old: it isn't in use
                "Warn: The last benchmark is from 2026-09",
                "Info: 1 cheaper model never got a score from a judge",
            ]
        );
    }

    #[test]
    fn show_names_in_links() {
        assert_eq!(encode("Ward 7 & Co"), "Ward%207%20%26%20Co");
    }
}
