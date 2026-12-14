use thiserror::Error;

use crate::MetricType;

/// An invalid metric operation or an unavailable registry.
///
/// ```
/// use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry};
/// let registry = PrometheusRegistry::new();
/// assert!(matches!(
///     registry.inc_counter("bad name", &[], 1),
///     Err(PrometheusError::InvalidMetricName(_))
/// ));
/// ```
#[derive(Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum PrometheusError {
    /// A metric name did not match the legacy Prometheus identifier grammar.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry};
    /// assert!(matches!(PrometheusRegistry::new().register_gauge("9bad", ""), Err(PrometheusError::InvalidMetricName(_))));
    /// ```
    #[error("invalid metric name {0:?}")]
    InvalidMetricName(String),

    /// A label name did not match the identifier grammar or began with `__`.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry};
    /// assert!(matches!(PrometheusRegistry::new().set_gauge("g", &[("__bad", "")], 0.0), Err(PrometheusError::InvalidLabelName(_))));
    /// ```
    #[error("invalid or reserved label name {0:?}")]
    InvalidLabelName(String),

    /// A label name occurred more than once in a single call.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry};
    /// assert!(matches!(PrometheusRegistry::new().inc_counter("c", &[("x", "1"), ("x", "2")], 1), Err(PrometheusError::DuplicateLabelName(_))));
    /// ```
    #[error("duplicate label name {0:?}")]
    DuplicateLabelName(String),

    /// A histogram observation supplied the `le` label, which is reserved for bucket bounds.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry};
    /// assert_eq!(PrometheusRegistry::new().observe_histogram("h", &[("le", "1")], 0.0), Err(PrometheusError::ReservedHistogramLabel));
    /// ```
    #[error("label \"le\" is reserved for histogram bucket bounds")]
    ReservedHistogramLabel,

    /// The metric was already registered under another type.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry};
    /// let registry = PrometheusRegistry::new();
    /// registry.register_counter("m", "")?;
    /// assert!(matches!(registry.register_gauge("m", ""), Err(PrometheusError::TypeConflict { .. })));
    /// # Ok::<(), PrometheusError>(())
    /// ```
    #[error("metric {name:?} is registered as {existing:?}, requested {requested:?}")]
    TypeConflict {
        /// The metric family name.
        name: String,
        /// The registered type.
        existing: MetricType,
        /// The type requested by the caller.
        requested: MetricType,
    },

    /// A family name conflicts with a histogram's derived sample name.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry};
    /// let registry = PrometheusRegistry::new();
    /// registry.register_histogram("h", "", &[1.0])?;
    /// assert!(matches!(registry.register_gauge("h_count", ""), Err(PrometheusError::HistogramNameConflict { .. })));
    /// # Ok::<(), PrometheusError>(())
    /// ```
    #[error("metric {name:?} conflicts with {conflicting:?} through a histogram suffix")]
    HistogramNameConflict {
        /// The metric name requested by the caller.
        name: String,
        /// The existing family or derived sample name.
        conflicting: String,
    },

    /// Bucket bounds were empty, nonfinite, or out of strictly increasing order.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry};
    /// assert_eq!(PrometheusRegistry::new().register_histogram("h", "", &[]), Err(PrometheusError::InvalidHistogramBuckets));
    /// ```
    #[error("histogram buckets must be nonempty, finite, and strictly increasing")]
    InvalidHistogramBuckets,

    /// The histogram was already registered with different bucket bounds.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry};
    /// let registry = PrometheusRegistry::new();
    /// registry.register_histogram("h", "", &[1.0])?;
    /// assert_eq!(registry.register_histogram("h", "", &[2.0]), Err(PrometheusError::HistogramBucketsConflict("h".into())));
    /// # Ok::<(), PrometheusError>(())
    /// ```
    #[error("histogram {0:?} is registered with different buckets")]
    HistogramBucketsConflict(String),

    /// A histogram must be registered before observations can be recorded.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry};
    /// assert_eq!(PrometheusRegistry::new().observe_histogram("h", &[], 1.0), Err(PrometheusError::UnregisteredHistogram("h".into())));
    /// ```
    #[error("histogram {0:?} is not registered")]
    UnregisteredHistogram(String),

    /// A histogram observation was NaN or infinite.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry};
    /// let registry = PrometheusRegistry::new();
    /// registry.register_histogram("h", "", &[1.0])?;
    /// assert_eq!(registry.observe_histogram("h", &[], f64::NAN), Err(PrometheusError::NonFiniteObservation));
    /// # Ok::<(), PrometheusError>(())
    /// ```
    #[error("histogram observations must be finite")]
    NonFiniteObservation,

    /// A panic while holding the registry's write lock made it unavailable.
    ///
    /// ```
    /// use laravel_rust_prometheus::PrometheusError;
    /// assert_eq!(PrometheusError::RegistryPoisoned.to_string(), "metrics registry lock is poisoned");
    /// ```
    #[error("metrics registry lock is poisoned")]
    RegistryPoisoned,
}
