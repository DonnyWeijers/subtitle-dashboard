//! Results of the benchmark that picks subtrans' models: one JSON file per run, written by
//! `bench/quarterly.py` in llm-subtitle-translation. Read on request: a few small files that change every 3 months.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

use crate::model::null_default;

/// One run of the benchmark.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct BenchRun {
    /// YYYY-MM
    pub run: String,
    /// What the run cost.
    #[serde(rename(deserialize = "usd"))]
    pub eur: f64,
    #[serde(default, deserialize_with = "null_default")]
    #[schema(required = true)]
    pub judges: Vec<String>,
    /// Step -> the setting it had at the time.
    #[serde(default, deserialize_with = "null_default")]
    #[schema(required = true)]
    pub in_use: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "null_default")]
    #[schema(required = true)]
    pub warnings: Vec<String>,
    /// Best score first; models without a score last.
    #[serde(rename(deserialize = "models"))]
    pub rows: Vec<BenchRow>,
}

/// One model setting in a run. `null` = not measured.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct BenchRow {
    /// `model@effort`, with `+name` for another prompt; `human` is the human subtitle.
    pub model: String,
    /// The step this setting has in subtrans today, not at the time of the run.
    #[serde(default)]
    pub step_now: Option<i64>,
    /// The judges' average, 0-100.
    pub judges: Option<f64>,
    #[serde(default)]
    #[schema(required = true)]
    pub judged_passages: i64,
    /// The average on the passages and with the judges every run shares: the figure to compare runs with.
    #[serde(rename(deserialize = "judges_round1"))]
    pub same_method: Option<f64>,
    /// One judge on three passages, for models that went no further.
    pub first_look: Option<f64>,
    pub passages: Option<i64>,
    /// Passages that failed a free check.
    pub failed: Option<i64>,
    pub eur_per_episode: Option<f64>,
    pub sec_per_100_lines: Option<f64>,
    /// Difference with the model that was step 1 or 2 at the time, on the same passages; left out
    /// without passages in common.
    #[serde(default, deserialize_with = "known")]
    #[schema(required = true)]
    pub against: BTreeMap<String, Difference>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Difference {
    pub diff: f64,
    /// 95 % interval.
    pub low: f64,
    pub high: f64,
}

/// Leaves out the `null` values.
fn known<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Difference>, D::Error> {
    let all: BTreeMap<String, Option<Difference>> = null_default(d)?;
    Ok(all.into_iter().filter_map(|(step, diff)| Some((step, diff?))).collect())
}

impl BenchRow {
    /// Whether this is `model` the way subtrans runs it: any effort, but the normal prompt and OpenRouter.
    pub fn is(&self, model: &str) -> bool {
        self.model.split('@').next() == Some(model) && !self.model.contains('+')
    }

    pub fn never_judged(&self) -> bool {
        self.judges.is_none() && self.first_look.is_none()
    }
}

/// Every run in `dir`, newest first. `steps` are the models subtrans uses now.
pub fn load(dir: &Path, eur_per_usd: f64, steps: &BTreeMap<i64, String>) -> Vec<BenchRun> {
    let mut runs: Vec<BenchRun> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .filter_map(|path| match serde_json::from_slice(&fs::read(&path).ok()?) {
            Ok(run) => Some(run),
            Err(e) => {
                tracing::warn!("skipping {}: {e}", path.display());
                None
            }
        })
        .collect();
    for run in &mut runs {
        run.eur *= eur_per_usd;
        run.rows.sort_by(|a, b| {
            let score = |r: &BenchRow| (r.judges.unwrap_or(-1.0), r.first_look.unwrap_or(-1.0));
            score(b).partial_cmp(&score(a)).unwrap_or(std::cmp::Ordering::Equal)
        });
        for row in &mut run.rows {
            row.step_now = steps.iter().find(|(_, model)| row.is(model)).map(|(step, _)| *step);
        }
    }
    runs.sort_by(|a, b| b.run.cmp(&a.run));
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_a_setting_to_the_model_in_use() {
        let row = |model: &str| BenchRow { model: model.into(), ..Default::default() };
        assert!(row("openai/gpt-6-luna@low").is("openai/gpt-6-luna"));
        assert!(row("google/gemini-3.7-flash").is("google/gemini-3.7-flash"));
        assert!(!row("google/gemini-3.7-flash (Google direct)").is("google/gemini-3.7-flash"));
        assert!(!row("openai/gpt-6-luna@low+tv").is("openai/gpt-6-luna"));
        assert!(!row("openai/gpt-6-luna-pro@low").is("openai/gpt-6-luna"));
    }
}
