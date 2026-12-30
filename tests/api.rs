//! The API against the fake data in `fixtures/` (no real viewing data).

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use subtitle_dashboard::{AppState, app};
use tower::ServiceExt;

const RATE: f64 = 0.86;

fn fixtures() -> AppState {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures");
    let state = AppState {
        bench_dir: PathBuf::from(dir).join("bench"),
        recs_dir: PathBuf::from(dir).join("recs"),
        max_eur: Some(5.0),
        ..AppState::new(dir, RATE).unwrap()
    };
    state.ingest().unwrap();
    state
}

async fn get(state: &AppState, uri: &str) -> (StatusCode, Value) {
    let response = app(state.clone(), None).oneshot(Request::get(uri).body(Body::empty()).unwrap()).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn eur(v: &Value) -> f64 {
    v.as_f64().expect("a number")
}

fn assert_eur(actual: &Value, usd: f64) {
    let expected = usd * RATE;
    assert!((eur(actual) - expected).abs() < 1e-9, "{actual} != {expected}");
}

#[tokio::test]
async fn health_counts_rows_and_skips() {
    let (status, body) = get(&fixtures(), "/api/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["calls"], 12);
    assert_eq!(body["translations"], 6); // the test run is stored, only left out of the views
    assert_eq!(body["skipped"], 2); // one broken costs line, one broken state entry
    assert_eq!(body["last_error"], Value::Null);
}

#[tokio::test]
async fn summary_for_a_month() {
    let (status, s) = get(&fixtures(), "/api/summary?month=2026-10").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(s["month"], "2026-10");
    assert_eur(&s["eur_month"], 0.2191);
    assert_eur(&s["eur_month_judge"], 0.038);
    assert_eur(&s["eur_prev_month"], 0.012);
    assert_eur(&s["eur_total"], 0.2311);
    assert_eq!(s["calls_month"], 10);
    assert_eq!(s["translations"], 5);
    assert_eq!(s["translations_month"], 4);
    assert_eq!(s["judged"], 4);
    assert_eq!(s["avg_score"], 76.3);
    assert_eq!(s["first_failed"], 3);
    assert_eq!(s["first_failed_pct"], 75.0); // of the 4 that had the checks
    assert_eq!(s["weak"], 1);
    assert_eq!(s["last_translation_at"], "2026-10-11T22:00:00");
    let buckets: Vec<i64> =
        s["score_buckets"].as_array().unwrap().iter().map(|b| b["count"].as_i64().unwrap()).collect();
    assert_eq!(buckets, [0, 0, 0, 0, 0, 1, 0, 1, 1, 1]);
}

#[tokio::test]
async fn bad_parameters_are_400() {
    let state = fixtures();
    assert_eq!(get(&state, "/api/summary?month=october").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(get(&state, "/api/costs?from=2026-1-1").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(get(&state, "/api/costs?group=year").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(get(&state, "/api/translations?sort=title").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(get(&state, "/api/nope").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn costs_grouped() {
    let state = fixtures();

    let (_, rows) = get(&state, "/api/costs?group=model").await;
    let keys: Vec<&str> = rows.as_array().unwrap().iter().map(|r| r["key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["google/gemini-3.7-flash", "anthropic/claude-sonnet-5.5", "openai/gpt-6-luna"]);
    assert_eur(&rows[0]["eur"], 0.17);
    assert_eq!(rows[0]["model"], Value::Null);

    let (_, rows) = get(&state, "/api/costs?group=show").await;
    assert_eq!(rows[0]["key"], "Harbour Watch");
    assert_eur(&rows[0]["eur"], 0.198);
    assert_eq!(rows[0]["calls"], 7);
    assert!(rows.as_array().unwrap().iter().any(|r| r["key"] == "Tests"));

    let (_, rows) = get(&state, "/api/costs?group=day&from=2026-10-05&to=2026-10-05").await;
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 3); // Gemini, Claude and Luna that day
    assert!(rows.iter().all(|r| r["key"] == "2026-10-05" && r["model"].is_string()));

    let (_, rows) = get(&state, "/api/costs?group=month").await;
    let months: Vec<&str> = rows.as_array().unwrap().iter().map(|r| r["key"].as_str().unwrap()).collect();
    assert_eq!(months.first(), Some(&"2026-09"));
    assert_eq!(months.last(), Some(&"2026-10"));
}

#[tokio::test]
async fn translations_filter_sort_and_page() {
    let state = fixtures();

    let (_, page) = get(&state, "/api/translations").await;
    assert_eq!(page["total"], 5);
    assert_eq!(page["items"][0]["show"], "Paper Lanterns"); // newest first
    assert_eq!(page["items"][0]["show_kind"], "movie");

    let (_, page) = get(&state, "/api/translations?weak=true").await;
    assert_eq!(page["total"], 1);
    assert_eq!(page["items"][0]["episode_title"], "Fog");
    assert_eq!(page["items"][0]["first_failed"], serde_json::json!(["missing", "untranslated"]));
    assert_eq!(page["items"][0]["repair"], "unfixed");

    let (_, page) = get(&state, "/api/translations?failed=true&start=1&sort=show&order=asc").await;
    let episodes: Vec<i64> = page["items"].as_array().unwrap().iter().map(|r| r["episode"].as_i64().unwrap()).collect();
    assert_eq!(episodes, [2, 3, 9]);
    assert_eq!(get(&state, "/api/translations?start=2").await.1["total"], 0);

    let (_, page) = get(&state, "/api/translations?sort=score&order=asc").await;
    assert_eq!(page["items"][0]["score"], 58.0);
    assert_eq!(page["items"][4]["score"], Value::Null); // unjudged last

    let (_, page) = get(&state, "/api/translations?q=lantern").await;
    assert_eq!(page["total"], 1);
    let (_, page) = get(&state, "/api/translations?q=%25").await; // a literal %, not a wildcard
    assert_eq!(page["total"], 0);

    let (_, page) = get(&state, "/api/translations?show=Harbour%20Watch&per_page=2&page=2").await;
    assert_eq!((page["total"].as_i64(), page["items"].as_array().unwrap().len()), (Some(3), 1));
}

#[tokio::test]
async fn translation_detail() {
    let state = fixtures();
    let (_, page) = get(&state, "/api/translations?weak=true").await;
    let id = page["items"][0]["id"].as_str().unwrap().to_string();

    let (status, d) = get(&state, &format!("/api/translations/{id}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(d["show"], "Harbour Watch");
    assert_eq!(d["missing"], 14);
    assert_eur(&d["judge_eur"], 0.012);
    assert_eur(&d["eur"], 0.102);
    assert_eq!(d["problems"].as_array().unwrap().len(), 2);
    assert_eq!(d["problems"][0]["kind"], "untranslated");
    assert_eq!(d["first_try"]["failed"], serde_json::json!(["missing", "untranslated"]));
    assert_eq!(d["first_try"]["redo"].as_array().unwrap().len(), 3);
    assert_eq!(d["first_try"]["redo"][2]["batches"], Value::Null); // the whole file
    assert_eq!(d["history"][0]["step"], 2);
    assert_eq!(d["history"][0]["failed"], serde_json::json!(["missing"]));
    assert_eq!(d["checks"]["missing"], 0.024);

    assert_eq!(get(&state, "/api/translations/0000000000000000").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn checks_and_shows() {
    let state = fixtures();

    let (_, c) = get(&state, "/api/checks?days=3650").await;
    assert_eq!((c["checked"].as_i64(), c["failed"].as_i64(), c["still_weak"].as_i64()), (Some(4), Some(3), Some(1)));
    assert_eq!(c["fail_pct"], 75.0);
    let by_repair: Vec<(&str, i64)> = c["by_repair"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["repair"].as_str().unwrap(), r["count"].as_i64().unwrap()))
        .collect();
    assert_eq!(by_repair, [("step1-batches", 1), ("step2-batches", 1), ("unfixed", 1)]);
    let by_check: Vec<(&str, i64)> = c["by_check"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["check"].as_str().unwrap(), r["failed"].as_i64().unwrap()))
        .collect();
    assert_eq!(by_check, [("shifted", 2), ("missing", 1), ("untranslated", 1)]);
    assert_eq!(
        c["by_problem"],
        serde_json::json!([{"kind": "grammar", "count": 1}, {"kind": "meaning", "count": 1}, {"kind": "untranslated", "count": 1}])
    );

    let (_, shows) = get(&state, "/api/shows").await;
    let names: Vec<&str> = shows.as_array().unwrap().iter().map(|r| r["show"].as_str().unwrap()).collect();
    assert_eq!(names, ["Paper Lanterns", "The Night Bakery", "Harbour Watch"]);
    let harbour = &shows[2];
    assert_eq!((harbour["translations"].as_i64(), harbour["weak"].as_i64()), (Some(3), Some(1)));
    assert_eq!(harbour["first_failed"], 2);
    assert_eur(&harbour["eur"], 0.194);
    assert_eur(&harbour["eur_spent"], 0.198);
    assert_eq!(harbour["avg_score"], 71.0);
}

#[tokio::test]
async fn models_on_real_files() {
    let (_, rows) = get(&fixtures(), "/api/models?days=3650").await;
    assert_eq!(rows.as_array().unwrap().len(), 1); // step 2 only repaired, it never made a first translation
    let luna = &rows[0];
    assert_eq!((luna["step"].as_i64(), luna["model"].as_str()), (Some(1), Some("openai/gpt-6-luna")));
    assert_eq!(
        (luna["translations"].as_i64(), luna["failed"].as_i64(), luna["weak"].as_i64()),
        (Some(5), Some(3), Some(1))
    );
    assert_eq!((luna["avg_score"].as_f64(), luna["fail_pct"].as_f64()), (Some(76.3), Some(75.0)));
    assert_eur(&luna["eur_per_file"], (0.179 + 0.048) / 5.0);
    assert_eq!(luna["sec_per_100_lines"], 9.4); // 370 s for 3,950 lines
}

#[tokio::test]
async fn benchmarks_newest_first() {
    let (_, runs) = get(&fixtures(), "/api/benchmarks").await;
    let names: Vec<&str> = runs.as_array().unwrap().iter().map(|r| r["run"].as_str().unwrap()).collect();
    assert_eq!(names, ["2026-10", "2026-07"]); // the broken file is left out
    assert_eur(&runs[0]["eur"], 10.0);
    let rows = runs[0]["rows"].as_array().unwrap();
    let models: Vec<&str> = rows.iter().map(|r| r["model"].as_str().unwrap()).collect();
    assert_eq!(
        models,
        ["b/best@low", "openai/gpt-6-luna@low", "google/gemini-3.7-flash", "human", "a/looked@low", "a/cheap@low"]
    );
    assert_eq!(rows[0]["same_method"], 83.0);
    assert_eq!(rows[0]["against"]["1"]["low"], 1.0);
    // Without settings.json: the models last seen at each step.
    let steps: Vec<Option<i64>> = rows.iter().map(|r| r["step_now"].as_i64()).collect();
    assert_eq!(steps, [None, Some(1), Some(2), None, None, None]);
}

#[tokio::test]
async fn status_follows_subtrans_settings() {
    let dir = scratch("settings");
    fs::write(
        dir.join("settings.json"),
        r#"{"steps": {"1": "openai/gpt-6-luna", "2": "b/best"}, "best_first_eur": 2.0, "threshold": 72}"#,
    )
    .unwrap();
    let state = AppState { bench_dir: fixtures().bench_dir, max_eur: Some(5.0), ..AppState::new(&dir, RATE).unwrap() };
    state.ingest().unwrap();
    let (status, s) = get(&state, "/api/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!((s["best_first_eur"].as_f64(), s["max_eur"].as_f64()), (Some(2.0), Some(5.0)));
    assert_eq!((s["start_step"].as_i64(), s["files_left"].as_i64()), (Some(2), Some(10))); // €2 at €0.20
    assert_eur(&s["steps"][0]["eur_per_file"], (0.179 + 0.048) / 5.0);
    assert_eq!(
        s["steps"][1],
        serde_json::json!({"step": 2, "model": "b/best", "eur_per_file": 0.2, "from_benchmark": true})
    );
    let titles: Vec<&str> = s["todo"].as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap()).collect();
    assert!(titles.contains(&"1 cheaper model never got a score from a judge"), "{titles:?}");
    assert!(!titles.iter().any(|t| t.contains("gemini")), "{titles:?}"); // stops, but is no longer in use
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn files_that_start_at_step_2() {
    let dir = scratch("start");
    let first = r#"{"model": "sol", "failed": ["shifted"], "checks": {}, "redo": [{"model": "sol", "effort": null, "batches": 1, "failed": []}]}"#;
    fs::write(
        dir.join("state.json"),
        format!(
            r#"{{"/m/a.srt": {{"title": "A - S01E01 - B", "lang": "Japanese", "tier": 2, "start": 2, "model": "sol", "checks": {{}}, "step1": null, "step2": {first}, "at": "2026-12-30T10:00:00"}}}}"#
        ),
    )
    .unwrap();
    let state = AppState::new(&dir, RATE).unwrap();
    state.ingest().unwrap();
    let (_, page) = get(&state, "/api/translations?start=2&failed=true").await;
    let row = &page["items"][0];
    assert_eq!((row["start"].as_i64(), row["start_model"].as_str()), (Some(2), Some("sol")));
    assert_eq!((row["repair"].as_str(), row["lang"].as_str()), (Some("step2-batches"), Some("Japanese")));
    let (_, c) = get(&state, "/api/checks?days=3650").await;
    assert_eq!((c["checked"].as_i64(), c["failed"].as_i64()), (Some(1), Some(1)));
    fs::remove_dir_all(dir).unwrap();
}

/// Copies the fixtures to a temp folder the test can change.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("subtitle-dashboard-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for file in ["costs.jsonl", "state.json"] {
        fs::copy(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(file), dir.join(file)).unwrap();
    }
    dir
}

#[tokio::test]
async fn reads_only_new_complete_lines() {
    let dir = scratch("append");
    let state = AppState::new(&dir, RATE).unwrap();
    state.ingest().unwrap();

    let mut costs = fs::OpenOptions::new().append(true).open(dir.join("costs.jsonl")).unwrap();
    costs.write_all(br#"{"t": "2026-10-12T10:00:00", "kind": "translate", "model": "openai/gpt-6-luna", "usd": 1.0, "title": "Harbour Watch - S01E04 - Rain"}"#).unwrap();
    state.ingest().unwrap();
    assert_eq!(get(&state, "/api/health").await.1["calls"], 12); // no newline yet: still being written

    costs.write_all(b"\n").unwrap();
    state.ingest().unwrap();
    assert_eq!(get(&state, "/api/health").await.1["calls"], 13);
    state.ingest().unwrap();
    assert_eq!(get(&state, "/api/health").await.1["calls"], 13); // nothing read twice

    // A replaced, shorter file is read from the start.
    fs::write(
        dir.join("costs.jsonl"),
        "{\"t\": \"2026-10-12T10:00:00\", \"kind\": \"judge\", \"model\": \"m\", \"usd\": 1.0, \"title\": \"x\"}\n",
    )
    .unwrap();
    state.ingest().unwrap();
    assert_eq!(get(&state, "/api/health").await.1["calls"], 1);
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn keeps_old_state_while_the_file_is_half_written() {
    let dir = scratch("state");
    let state = AppState::new(&dir, RATE).unwrap();
    state.ingest().unwrap();

    fs::write(dir.join("state.json"), "{\"/media/shows/a.srt\": {\"title\": ").unwrap();
    state.ingest().unwrap();
    assert_eq!(get(&state, "/api/translations").await.1["total"], 5);

    fs::write(
        dir.join("state.json"),
        r#"{"/media/shows/a.srt": {"title": "A - S01E01 - B", "tier": 1, "model": "m", "at": "2026-10-20T10:00:00"}}"#,
    )
    .unwrap();
    state.ingest().unwrap();
    let (_, page) = get(&state, "/api/translations").await;
    assert_eq!((page["total"].as_i64(), page["items"][0]["show"].as_str()), (Some(1), Some("A")));
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn missing_files_are_fine() {
    let dir = std::env::temp_dir().join(format!("subtitle-dashboard-empty-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let state = AppState::new(&dir, RATE).unwrap();
    state.ingest().unwrap();
    let (status, s) = get(&state, "/api/summary").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!((s["translations"].as_i64(), s["avg_score"].clone()), (Some(0), Value::Null));
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn openapi_lists_every_endpoint() {
    let (_, spec) = get(&fixtures(), "/api/openapi.json").await;
    for path in [
        "/api/status",
        "/api/models",
        "/api/benchmarks",
        "/api/summary",
        "/api/costs",
        "/api/translations",
        "/api/translations/{id}",
        "/api/checks",
        "/api/shows",
        "/api/health",
    ] {
        assert!(spec["paths"][path].is_object(), "{path} missing");
    }
}

#[tokio::test]
async fn recommendations() {
    let (status, r) = get(&fixtures(), "/api/recommendations").await;
    assert_eq!(status, StatusCode::OK);
    assert_eur(&r["eur_total"], 0.3);
    assert_eq!((&r["tips"], &r["used"]), (&26.into(), &1.into())); // the personal rows only
    assert_eq!((&r["chosen"], &r["seen_before"]), (&6.into(), &2.into()));
    let rows: Vec<_> = r["rows"].as_array().unwrap().iter().map(|x| (&x["label"], &x["used_pct"])).collect();
    assert_eq!(rows, [(&"New in the library".into(), &25.0.into()), (&"Series".into(), &3.8.into())]); // no films shown
    assert_eq!(r["weeks"][1], serde_json::json!({"week": "2026-10-11", "new": 14, "repeated": 8}));
    assert_eq!((&r["people"][0]["tips"], &r["people"][0]["used"]), (&16.into(), &1.into()));

    let bench = &r["benchmarks"][0]["rows"];
    assert_eq!((&bench[0]["model"], &bench[0]["hidden"]), (&"a/cheap@high".into(), &31.into()));
    assert_eq!(bench[0]["jobs"], serde_json::json!(["titles"]));
    assert_eq!((&bench[1]["pick"], &bench[1]["reasons"], &bench[1]["real"]), (&7.into(), &81.5.into(), &Value::Null));
    assert_eur(&bench[1]["eur_reasons"], 0.01);
}

#[tokio::test]
async fn recommendations_are_on_the_to_do_list() {
    let state = fixtures();
    let on_list = |s: &Value| s["todo"].as_array().unwrap().iter().any(|t| t["link"] == "/recommendations");
    assert!(on_list(&get(&state, "/api/status").await.1)); // the fixture's last run is long ago

    let without = AppState { recs_dir: PathBuf::from("/nowhere"), ..state };
    assert_eq!(get(&without, "/api/recommendations").await, (StatusCode::OK, Value::Null));
    assert!(!on_list(&get(&without, "/api/status").await.1));
}

#[tokio::test]
async fn a_broken_report_is_reported() {
    let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/recs-broken"));
    let state = AppState { recs_dir: dir, ..fixtures() };
    assert_eq!(get(&state, "/api/recommendations").await.0, StatusCode::INTERNAL_SERVER_ERROR);
    let (status, body) = get(&state, "/api/status").await;
    assert_eq!(status, StatusCode::OK); // the rest of the list still works
    assert_eq!(body["todo"][0]["title"], "The dashboard can't read the recommender's report");
}
