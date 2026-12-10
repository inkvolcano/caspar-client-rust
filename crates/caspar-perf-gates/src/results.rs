//! One run's measurements, as the JSON file `perf-gates run` writes and
//! `perf-gates compare` and `perf-gates history` read.
//!
//! ```json
//! {"schema": 1, "commit": "94847ea", "label": "head", "when": 1765353600,
//!  "metrics": {"rundown_open_2000_ms": {"value": 41.2, "samples": [40.9, 41.2, 43.0]}}}
//! ```
//!
//! `value` is the median of `samples`. Files from several runs of the same
//! build are pooled sample by sample before comparing ([`Results::pool`]).

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{json, Map, Value};

/// The file format's version.
pub const SCHEMA: u64 = 1;

/// One metric's samples.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Metric {
    /// Every measurement, in the order taken.
    pub samples: Vec<f64>,
}

impl Metric {
    /// A metric with these samples.
    pub fn new(samples: Vec<f64>) -> Self {
        Self { samples }
    }

    /// The median (the mean of the middle two for an even count); NaN when
    /// there are no samples.
    pub fn median(&self) -> f64 {
        median(&self.samples)
    }
}

/// The median of `values`, NaN when empty.
pub fn median(values: &[f64]) -> f64 {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| !v.is_nan()).collect();
    if sorted.is_empty() {
        return f64::NAN;
    }
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[mid]
    } else {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    }
}

/// One run.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Results {
    /// The commit measured (short hash), when known.
    pub commit: String,
    /// What the run was (`base`, `head`, `main`, `nightly`).
    pub label: String,
    /// Seconds since 1970 when the run ended.
    pub when: u64,
    /// Metric name to samples.
    pub metrics: BTreeMap<String, Metric>,
}

impl Results {
    /// Adds samples to a metric.
    pub fn add(&mut self, name: &str, samples: impl IntoIterator<Item = f64>) {
        self.metrics
            .entry(name.to_string())
            .or_default()
            .samples
            .extend(samples);
    }

    /// The median of a metric, if it was measured.
    pub fn value(&self, name: &str) -> Option<f64> {
        self.metrics
            .get(name)
            .map(Metric::median)
            .filter(|v| !v.is_nan())
    }

    /// A figure of a metric's samples, if it was measured.
    pub fn stat(&self, name: &str, stat: crate::gates::Stat) -> Option<f64> {
        self.metrics
            .get(name)
            .map(|m| stat.of(&m.samples))
            .filter(|v| !v.is_nan())
    }

    /// Several runs of the same build as one: samples appended in order.
    /// The first run's commit and label are kept, and the latest time.
    pub fn pool(runs: &[Results]) -> Results {
        let mut pooled = runs.first().cloned().unwrap_or_default();
        pooled.metrics.clear();
        for run in runs {
            pooled.when = pooled.when.max(run.when);
            for (name, metric) in &run.metrics {
                pooled.add(name, metric.samples.iter().copied());
            }
        }
        pooled
    }

    /// As JSON.
    pub fn to_json(&self) -> Value {
        let metrics: Map<String, Value> = self
            .metrics
            .iter()
            .map(|(name, metric)| {
                let value = metric.median();
                (
                    name.clone(),
                    json!({
                        "value": if value.is_nan() { Value::Null } else { json!(round(value)) },
                        "samples": metric.samples.iter().map(|s| round(*s)).collect::<Vec<_>>(),
                    }),
                )
            })
            .collect();
        json!({
            "schema": SCHEMA,
            "commit": self.commit,
            "label": self.label,
            "when": self.when,
            "metrics": metrics,
        })
    }

    /// From JSON written by [`to_json`](Self::to_json). A metric with no
    /// samples but a value (a history line trimmed by hand) keeps the value
    /// as its one sample.
    pub fn from_json(value: &Value) -> Result<Results, String> {
        let schema = value.get("schema").and_then(Value::as_u64).unwrap_or(0);
        if schema != SCHEMA {
            return Err(format!("schema {schema}, expected {SCHEMA}"));
        }
        let text = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let mut results = Results {
            commit: text("commit"),
            label: text("label"),
            when: value.get("when").and_then(Value::as_u64).unwrap_or(0),
            metrics: BTreeMap::new(),
        };
        let Some(metrics) = value.get("metrics").and_then(Value::as_object) else {
            return Err("no \"metrics\" object".into());
        };
        for (name, metric) in metrics {
            let mut samples: Vec<f64> = metric
                .get("samples")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_default();
            if samples.is_empty() {
                samples.extend(metric.get("value").and_then(Value::as_f64));
            }
            results.add(name, samples);
        }
        Ok(results)
    }

    /// Reads a file written by `perf-gates run`.
    pub fn read(path: &Path) -> Result<Results, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let value: Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        Results::from_json(&value).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Writes it, pretty-printed.
    pub fn write(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(&self.to_json()).map_err(|e| e.to_string())?;
        std::fs::write(path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Three decimals is well below any metric's noise and keeps files short.
fn round(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn medians() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), 2.5);
        assert!(median(&[]).is_nan());
    }

    #[test]
    fn json_round_trip_and_pool() {
        let mut a = Results {
            commit: "abc".into(),
            label: "head".into(),
            when: 10,
            ..Results::default()
        };
        a.add("x_ms", [1.0, 2.0, 30.0]);
        let back = Results::from_json(&a.to_json()).unwrap();
        assert_eq!(back, a);
        assert_eq!(back.value("x_ms"), Some(2.0));

        let mut b = a.clone();
        b.when = 20;
        b.metrics.clear();
        b.add("x_ms", [3.0]);
        b.add("y", [7.0]);
        let pooled = Results::pool(&[a, b]);
        assert_eq!(pooled.when, 20);
        assert_eq!(pooled.metrics["x_ms"].samples, vec![1.0, 2.0, 30.0, 3.0]);
        assert_eq!(pooled.value("x_ms"), Some(2.5));
        assert_eq!(pooled.value("y"), Some(7.0));
        assert_eq!(pooled.value("z"), None);
    }

    #[test]
    fn value_only_lines_and_wrong_schema() {
        let line = json!({"schema": 1, "metrics": {"x": {"value": 4.5}}});
        assert_eq!(Results::from_json(&line).unwrap().value("x"), Some(4.5));
        assert!(Results::from_json(&json!({"schema": 2, "metrics": {}})).is_err());
    }
}
