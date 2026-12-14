//! An in-memory Prometheus 0.0.4 registry with optional Laravel HTTP middleware.
//!
//! ```
//! use laravel_rust_prometheus::PrometheusRegistry;
//!
//! let metrics = PrometheusRegistry::new();
//! metrics.inc_counter("jobs_total", &[("outcome", "ok")], 1)?;
//! assert!(metrics.render_text().contains("jobs_total{outcome=\"ok\"} 1\n"));
//! # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod error;
#[cfg(feature = "laravel")]
mod laravel;
mod model;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::{Arc, RwLock, RwLockWriteGuard};

pub use error::PrometheusError;
#[cfg(feature = "laravel")]
pub use laravel::{HttpMetricsBuilder, RecordHttpMetrics};
pub use model::MetricType;

use model::{Buckets, HistogramSeries, Labels, Metric};

/// Default finite bucket boundaries for HTTP durations, in seconds.
///
/// ```
/// use laravel_rust_prometheus::{DEFAULT_HTTP_DURATION_BUCKETS, PrometheusRegistry};
/// let registry = PrometheusRegistry::new();
/// registry.register_histogram("request_seconds", "Request duration.", DEFAULT_HTTP_DURATION_BUCKETS)?;
/// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
/// ```
pub const DEFAULT_HTTP_DURATION_BUCKETS: &[f64] =
    &[0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0];

/// HTTP content type for UTF-8 Prometheus 0.0.4 exposition.
///
/// ```
/// assert_eq!(
///     laravel_rust_prometheus::PROMETHEUS_TEXT_CONTENT_TYPE,
///     "text/plain; version=0.0.4; charset=utf-8",
/// );
/// ```
pub const PROMETHEUS_TEXT_CONTENT_TYPE: &str = "text/plain; version=0.0.4; charset=utf-8";

/// The version of this crate.
///
/// ```
/// assert!(!laravel_rust_prometheus::version().is_empty());
/// ```
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// An in-memory metrics registry. Clones share the same data.
///
/// ```
/// use laravel_rust_prometheus::PrometheusRegistry;
/// let metrics = PrometheusRegistry::new();
/// metrics.clone().inc_counter("jobs_total", &[], 2)?;
/// assert!(metrics.render_text().ends_with("jobs_total 2\n"));
/// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
/// ```
#[derive(Clone, Debug, Default)]
pub struct PrometheusRegistry {
    families: Arc<RwLock<Families>>,
}

impl PrometheusRegistry {
    /// Create an empty registry.
    ///
    /// ```
    /// assert!(laravel_rust_prometheus::PrometheusRegistry::new().render_text().is_empty());
    /// ```
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a counter or update the help text for an existing counter.
    ///
    /// ```
    /// let metrics = laravel_rust_prometheus::PrometheusRegistry::new();
    /// metrics.register_counter("jobs_total", "Jobs processed.")?;
    /// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
    /// ```
    pub fn register_counter(&self, name: &str, help: &str) -> Result<(), PrometheusError> {
        self.register(name, help, Metric::Counter(BTreeMap::new()))
    }

    /// Register a gauge or update the help text for an existing gauge.
    ///
    /// ```
    /// let metrics = laravel_rust_prometheus::PrometheusRegistry::new();
    /// metrics.register_gauge("queue_depth", "Queued jobs.")?;
    /// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
    /// ```
    pub fn register_gauge(&self, name: &str, help: &str) -> Result<(), PrometheusError> {
        self.register(name, help, Metric::Gauge(BTreeMap::new()))
    }

    /// Register a histogram with finite, strictly increasing bucket bounds.
    ///
    /// Repeating registration with the same bounds updates the help text and preserves samples.
    ///
    /// ```
    /// let metrics = laravel_rust_prometheus::PrometheusRegistry::new();
    /// metrics.register_histogram("job_seconds", "Job duration.", &[0.1, 1.0])?;
    /// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
    /// ```
    pub fn register_histogram(&self, name: &str, help: &str, buckets: &[f64]) -> Result<(), PrometheusError> {
        self.register(
            name,
            help,
            Metric::Histogram(Buckets::new(buckets)?, BTreeMap::new()),
        )
    }

    /// Add to a counter, saturating at `u64::MAX`. Auto-registers with empty help text.
    ///
    /// ```
    /// let metrics = laravel_rust_prometheus::PrometheusRegistry::new();
    /// metrics.inc_counter("jobs_total", &[("outcome", "ok")], 1)?;
    /// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
    /// ```
    pub fn inc_counter(
        &self,
        name: &str,
        labels: &[(&str, &str)],
        delta: u64,
    ) -> Result<(), PrometheusError> {
        let labels = Labels::new(labels, MetricType::Counter)?;
        let mut families = self.write()?;
        let metric =
            families.get_or_insert(name, MetricType::Counter, || Metric::Counter(BTreeMap::new()))?;
        if let Metric::Counter(series) = metric {
            let count = series.entry(labels).or_default();
            *count = count.saturating_add(delta);
        }
        Ok(())
    }

    /// Set a gauge, accepting all floating-point values. Auto-registers with empty help text.
    ///
    /// ```
    /// let metrics = laravel_rust_prometheus::PrometheusRegistry::new();
    /// metrics.set_gauge("queue_depth", &[], 12.0)?;
    /// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
    /// ```
    pub fn set_gauge(&self, name: &str, labels: &[(&str, &str)], value: f64) -> Result<(), PrometheusError> {
        let labels = Labels::new(labels, MetricType::Gauge)?;
        let mut families = self.write()?;
        let metric = families.get_or_insert(name, MetricType::Gauge, || Metric::Gauge(BTreeMap::new()))?;
        if let Metric::Gauge(series) = metric {
            series.insert(labels, value);
        }
        Ok(())
    }

    /// Record a finite observation in a registered histogram.
    ///
    /// ```
    /// let metrics = laravel_rust_prometheus::PrometheusRegistry::new();
    /// metrics.register_histogram("job_seconds", "Job duration.", &[0.1, 1.0])?;
    /// metrics.observe_histogram("job_seconds", &[("queue", "default")], 0.25)?;
    /// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
    /// ```
    pub fn observe_histogram(
        &self,
        name: &str,
        labels: &[(&str, &str)],
        value: f64,
    ) -> Result<(), PrometheusError> {
        let labels = Labels::new(labels, MetricType::Histogram)?;
        if !value.is_finite() {
            return Err(PrometheusError::NonFiniteObservation);
        }
        let mut families = self.write()?;
        families.check_name(name, MetricType::Histogram)?;
        let Some(family) = families.0.get_mut(name) else {
            return Err(PrometheusError::UnregisteredHistogram(name.into()));
        };
        if let Metric::Histogram(buckets, series) = &mut family.metric {
            series
                .entry(labels)
                .or_insert_with(|| HistogramSeries::new(buckets.len()))
                .observe(buckets, value);
        }
        Ok(())
    }

    /// Render a consistent snapshot in Prometheus 0.0.4 text format.
    ///
    /// Families without samples emit metadata only. A poisoned registry renders an empty body.
    ///
    /// ```
    /// let metrics = laravel_rust_prometheus::PrometheusRegistry::new();
    /// metrics.register_counter("jobs_total", "Jobs processed.")?;
    /// metrics.inc_counter("jobs_total", &[], 42)?;
    /// assert_eq!(
    ///     metrics.render_text(),
    ///     "# HELP jobs_total Jobs processed.\n# TYPE jobs_total counter\njobs_total 42\n",
    /// );
    /// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
    /// ```
    pub fn render_text(&self) -> String {
        let mut text = String::new();
        if let Ok(families) = self.families.read() {
            for (name, family) in &families.0 {
                let help = model::escape(&family.help, false);
                let kind = family.metric.kind().as_str();
                let _ = write!(text, "# HELP {name} {help}\n# TYPE {name} {kind}\n");
                family.metric.render(&mut text, name);
            }
        }
        text
    }

    fn register(&self, name: &str, help: &str, metric: Metric) -> Result<(), PrometheusError> {
        let mut families = self.write()?;
        families.check_registration(name, &metric)?;
        match families.0.get_mut(name) {
            Some(family) => help.clone_into(&mut family.help),
            None => {
                families.0.insert(
                    name.into(),
                    Family {
                        help: help.into(),
                        metric,
                    },
                );
            }
        }
        Ok(())
    }

    fn write(&self) -> Result<RwLockWriteGuard<'_, Families>, PrometheusError> {
        self.families
            .write()
            .map_err(|_| PrometheusError::RegistryPoisoned)
    }
}

#[derive(Debug)]
struct Family {
    help: String,
    metric: Metric,
}

#[derive(Debug, Default)]
struct Families(BTreeMap<String, Family>);

impl Families {
    fn check_name(&self, name: &str, requested: MetricType) -> Result<(), PrometheusError> {
        const HISTOGRAM_SUFFIXES: &[&str] = &["_bucket", "_sum", "_count"];
        if !model::valid_name(name, true) {
            return Err(PrometheusError::InvalidMetricName(name.into()));
        }
        if let Some(family) = self.0.get(name) {
            let existing = family.metric.kind();
            return if existing == requested {
                Ok(())
            } else {
                Err(PrometheusError::TypeConflict {
                    name: name.into(),
                    existing,
                    requested,
                })
            };
        }
        for suffix in HISTOGRAM_SUFFIXES {
            if let Some(base) = name.strip_suffix(suffix)
                && self
                    .0
                    .get(base)
                    .is_some_and(|family| family.metric.kind() == MetricType::Histogram)
            {
                return Err(PrometheusError::HistogramNameConflict {
                    name: name.into(),
                    conflicting: base.into(),
                });
            }
            if requested == MetricType::Histogram {
                let derived = format!("{name}{suffix}");
                if self.0.contains_key(&derived) {
                    return Err(PrometheusError::HistogramNameConflict {
                        name: name.into(),
                        conflicting: derived,
                    });
                }
            }
        }
        Ok(())
    }

    fn check_registration(&self, name: &str, metric: &Metric) -> Result<(), PrometheusError> {
        self.check_name(name, metric.kind())?;
        if let Metric::Histogram(requested, _) = metric
            && let Some(Family {
                metric: Metric::Histogram(existing, _),
                ..
            }) = self.0.get(name)
            && existing != requested
        {
            return Err(PrometheusError::HistogramBucketsConflict(name.into()));
        }
        Ok(())
    }

    fn get_or_insert(
        &mut self,
        name: &str,
        kind: MetricType,
        create: impl FnOnce() -> Metric,
    ) -> Result<&mut Metric, PrometheusError> {
        self.check_name(name, kind)?;
        Ok(&mut self
            .0
            .entry(name.into())
            .or_insert_with(|| Family {
                help: String::new(),
                metric: create(),
            })
            .metric)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    #[test]
    fn version_is_set() {
        assert_eq!(version(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn poisoned_registry_errors_on_writes_and_renders_empty() -> Result<(), PrometheusError> {
        let registry = PrometheusRegistry::new();
        registry.inc_counter("jobs_total", &[], 1)?;
        let guard = registry.write()?;
        let result = catch_unwind(AssertUnwindSafe(move || {
            let _guard = guard;
            panic!("poison registry");
        }));
        assert!(result.is_err());
        assert_eq!(
            registry.inc_counter("jobs_total", &[], 1),
            Err(PrometheusError::RegistryPoisoned)
        );
        assert!(registry.render_text().is_empty());
        Ok(())
    }
}
