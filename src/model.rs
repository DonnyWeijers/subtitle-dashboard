//! Types shared by ingest (stored as JSON columns) and the API.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

/// Missing and `null` both become the default value.
pub fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// One issue the AI judge found in a translation.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Problem {
    pub line: Option<i64>,
    /// For example `meaning`, `untranslated`, `grammar`.
    #[serde(alias = "type", default)]
    #[schema(required = true)]
    pub kind: String,
    #[serde(default)]
    #[schema(required = true)]
    pub note: String,
}

/// The first translation of a file, when it failed a free check. subtrans then repairs it: only the failing batches,
/// by the step that started and then by the other one, and if the file still fails, all of it by that other step.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct FirstTry {
    pub model: Option<String>,
    /// Share of lines per check, 0–1.
    #[serde(default, deserialize_with = "null_default")]
    #[schema(required = true)]
    pub checks: BTreeMap<String, f64>,
    #[serde(default, deserialize_with = "null_default")]
    #[schema(required = true)]
    pub failed: Vec<String>,
    /// The repair passes, in order.
    #[serde(default, deserialize_with = "null_default")]
    #[schema(required = true)]
    pub redo: Vec<Redo>,
}

/// One repair pass.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Redo {
    pub model: Option<String>,
    /// Reasoning effort, for step 1's model.
    pub effort: Option<String>,
    /// How many 100-line batches were redone; `None` for the whole file.
    #[serde(default, deserialize_with = "batches")]
    pub batches: Option<i64>,
    /// Checks the file still failed after this pass.
    #[serde(default, deserialize_with = "null_default")]
    #[schema(required = true)]
    pub failed: Vec<String>,
}

/// subtrans writes a batch count, or `"all"` for the whole file.
fn batches<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_i64())
}

impl FirstTry {
    /// How the failure was repaired. `start` is the step that made this first translation, `final_failed` what the
    /// finished translation still fails.
    pub fn repair(&self, start: i64, final_failed: &[String]) -> Repair {
        if !final_failed.is_empty() {
            return Repair::Unfixed;
        }
        match self.redo.iter().find(|r| r.failed.is_empty()) {
            // No passes logged: before 2026-10-06 a failed file always went to the other step as a whole.
            None if self.redo.is_empty() => Repair::WholeFile,
            None => Repair::Unfixed,
            Some(r) if r.batches.is_none() => Repair::WholeFile,
            Some(r) if (r.model == self.model) == (start == 1) => Repair::Step1Batches,
            Some(_) => Repair::Step2Batches,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Repair {
    /// Step 1's model redid the failing batches.
    Step1Batches,
    /// Step 2's model redid the failing batches.
    Step2Batches,
    /// The step that didn't start redid the whole file.
    WholeFile,
    /// Still failing a check after every pass: a weak translation.
    Unfixed,
}

impl Repair {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Step1Batches => "step1-batches",
            Self::Step2Batches => "step2-batches",
            Self::WholeFile => "whole-file",
            Self::Unfixed => "unfixed",
        }
    }
}

/// One attempt on a subtitle, oldest first.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Attempt {
    #[serde(alias = "tier")]
    pub step: Option<i64>,
    pub score: Option<f64>,
    #[serde(default, deserialize_with = "null_default")]
    #[schema(required = true)]
    pub failed: Vec<String>,
    pub at: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn repair(start: i64, model: &str, redo: &[(&str, Value, &[&str])], final_failed: &[&str]) -> Repair {
        let redo: Vec<Value> = redo
            .iter()
            .map(|(model, batches, failed)| json!({"model": model, "effort": null, "batches": batches, "failed": failed}))
            .collect();
        let first: FirstTry =
            serde_json::from_value(json!({"model": model, "failed": ["shifted"], "redo": redo})).unwrap();
        first.repair(start, &final_failed.iter().map(ToString::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn started_at_step_1() {
        assert_eq!(repair(1, "luna", &[("luna", json!(2), &[])], &[]), Repair::Step1Batches);
        let both = [("luna", json!(2), &["shifted"][..]), ("sol", json!(1), &[])];
        assert_eq!(repair(1, "luna", &both, &[]), Repair::Step2Batches);
        let whole = [("sol", json!(1), &["missing"][..]), ("sol", json!("all"), &[])];
        assert_eq!(repair(1, "luna", &whole, &[]), Repair::WholeFile);
        assert_eq!(repair(1, "luna", &[("sol", json!("all"), &["missing"])], &["missing"]), Repair::Unfixed);
    }

    #[test]
    fn started_at_step_2() {
        assert_eq!(repair(2, "sol", &[("sol", json!(1), &[])], &[]), Repair::Step2Batches);
        let other = [("sol", json!(1), &["shifted"][..]), ("luna", json!(1), &[])];
        assert_eq!(repair(2, "sol", &other, &[]), Repair::Step1Batches);
        let whole = [("luna", json!(1), &["shifted"][..]), ("luna", json!("all"), &[])];
        assert_eq!(repair(2, "sol", &whole, &[]), Repair::WholeFile);
    }

    #[test]
    fn older_entries_without_passes() {
        assert_eq!(repair(1, "luna", &[], &[]), Repair::WholeFile);
        assert_eq!(repair(1, "luna", &[], &["missing"]), Repair::Unfixed);
    }
}
