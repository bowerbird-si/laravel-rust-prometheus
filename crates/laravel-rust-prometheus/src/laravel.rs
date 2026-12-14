use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use ::laravel::axum::extract::MatchedPath;
use ::laravel::http::{IntoResponse, Middleware, Next, Request, Response, StatusCode};
use ::laravel::routing::CurrentRoute;

use crate::model::{Buckets, HistogramSeries, Labels, Metric};
use crate::{DEFAULT_HTTP_DURATION_BUCKETS, Family, MetricType, PROMETHEUS_TEXT_CONTENT_TYPE};
use crate::{PrometheusError, PrometheusRegistry};

impl PrometheusRegistry {
    /// Create a 200 OK scrape response with Prometheus content type and Cache-Control: no-store.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PROMETHEUS_TEXT_CONTENT_TYPE, PrometheusRegistry};
    /// let response = PrometheusRegistry::new().into_metrics_response();
    /// assert_eq!(response.status(), 200);
    /// assert_eq!(response.headers()["content-type"], PROMETHEUS_TEXT_CONTENT_TYPE);
    /// assert_eq!(response.headers()["cache-control"], "no-store");
    /// ```
    pub fn into_metrics_response(&self) -> Response {
        (
            StatusCode::OK,
            [
                ("content-type", PROMETHEUS_TEXT_CONTENT_TYPE),
                ("cache-control", "no-store"),
            ],
            self.render_text(),
        )
            .into_response()
    }
}

/// Records HTTP response counts and elapsed time until the response is returned.
///
/// The labels are `method`, `route`, and `status`. Route and group middleware can read
/// the Laravel URI pattern. The Axum matched path is used if available, followed by the
/// constant `unmatched` when no pattern is available, such as before global routing.
/// The nine standard HTTP methods retain their names and extension methods use `OTHER`.
///
/// ```
/// use laravel::Application;
/// use laravel_rust_prometheus::{PrometheusRegistry, RecordHttpMetrics};
///
/// let metrics = RecordHttpMetrics::new(PrometheusRegistry::new())?;
/// let app = Application::configure().with_middleware(move |middleware, _| {
///     middleware.api(|api| { api.prepend(metrics); });
/// });
/// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
/// ```
#[derive(Clone, Debug)]
pub struct RecordHttpMetrics {
    registry: PrometheusRegistry,
    counter: String,
    histogram: String,
    excluded_paths: BTreeSet<String>,
}

impl RecordHttpMetrics {
    /// Register the default HTTP metric families and construct middleware.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusRegistry, RecordHttpMetrics};
    /// let registry = PrometheusRegistry::new();
    /// let middleware = RecordHttpMetrics::new(registry.clone())?;
    /// assert!(registry.render_text().contains("# TYPE http_requests_total counter"));
    /// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
    /// ```
    pub fn new(registry: PrometheusRegistry) -> Result<Self, PrometheusError> {
        Self::builder(registry).build()
    }

    /// Configure HTTP metrics before registering their families.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusRegistry, RecordHttpMetrics};
    /// let middleware = RecordHttpMetrics::builder(PrometheusRegistry::new())
    ///     .with_prefix("api")
    ///     .exclude_path("/metrics")
    ///     .build()?;
    /// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
    /// ```
    pub fn builder(registry: PrometheusRegistry) -> HttpMetricsBuilder {
        HttpMetricsBuilder {
            registry,
            prefix: "http".into(),
            buckets: DEFAULT_HTTP_DURATION_BUCKETS.to_vec(),
            excluded_paths: BTreeSet::new(),
        }
    }

    fn record(&self, labels: Labels, duration: f64) -> Result<(), PrometheusError> {
        // Both metric families were installed at build time and retain their types.
        // Hold one lock so a concurrent scrape sees both updates together.
        let mut families = self.registry.write()?;
        if let Some(Family {
            metric: Metric::Counter(series),
            ..
        }) = families.0.get_mut(&self.counter)
        {
            let count = series.entry(labels.clone()).or_default();
            *count = count.saturating_add(1);
        }
        if let Some(Family {
            metric: Metric::Histogram(buckets, series),
            ..
        }) = families.0.get_mut(&self.histogram)
        {
            series
                .entry(labels)
                .or_insert_with(|| HistogramSeries::new(buckets.len()))
                .observe(buckets, duration);
        }
        Ok(())
    }
}

impl Middleware for RecordHttpMetrics {
    async fn handle(&self, request: Request, next: Next) -> ::laravel::Result<Response> {
        if self.excluded_paths.contains(request.path()) {
            return Ok(next.run(request).await);
        }

        let method = match request.method().as_str() {
            method @ ("GET" | "HEAD" | "POST" | "PUT" | "DELETE" | "CONNECT" | "OPTIONS" | "TRACE"
            | "PATCH") => method,
            _ => "OTHER",
        }
        .to_owned();
        let route = request
            .current_route()
            .map(CurrentRoute::uri)
            .or_else(|| request.extension::<MatchedPath>().map(MatchedPath::as_str))
            .unwrap_or("unmatched")
            .to_owned();

        let start = Instant::now();
        let response = next.run(request).await;
        let duration = start.elapsed().as_secs_f64();
        let status = response.status();
        let labels = [
            ("method", method.as_str()),
            ("route", route.as_str()),
            ("status", status.as_str()),
        ];
        if let Ok(labels) = Labels::new(&labels, MetricType::Histogram) {
            let _ = self.record(labels, duration);
        }
        Ok(response)
    }
}

/// Configures the two metric families used by [`RecordHttpMetrics`].
///
/// ```
/// use laravel_rust_prometheus::{HttpMetricsBuilder, PrometheusRegistry, RecordHttpMetrics};
/// let settings: HttpMetricsBuilder = RecordHttpMetrics::builder(PrometheusRegistry::new());
/// let middleware = settings.build()?;
/// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
/// ```
#[derive(Debug)]
pub struct HttpMetricsBuilder {
    registry: PrometheusRegistry,
    prefix: String,
    buckets: Vec<f64>,
    excluded_paths: BTreeSet<String>,
}

impl HttpMetricsBuilder {
    /// Set the prefix for both metric names. The default is `http`.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusRegistry, RecordHttpMetrics};
    /// let registry = PrometheusRegistry::new();
    /// let middleware = RecordHttpMetrics::builder(registry.clone()).with_prefix("api").build()?;
    /// assert!(registry.render_text().contains("# TYPE api_requests_total counter"));
    /// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
    /// ```
    pub fn with_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }

    /// Set the finite histogram bounds in seconds. Validation runs during [`Self::build`].
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusRegistry, RecordHttpMetrics};
    /// let middleware = RecordHttpMetrics::builder(PrometheusRegistry::new()).with_buckets(&[0.1, 1.0]).build()?;
    /// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
    /// ```
    pub fn with_buckets(mut self, buckets: &[f64]) -> Self {
        self.buckets = buckets.to_vec();
        self
    }

    /// Exclude requests matching this exact URI path, regardless of query string or method.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusRegistry, RecordHttpMetrics};
    /// let middleware = RecordHttpMetrics::builder(PrometheusRegistry::new()).exclude_path("/metrics").build()?;
    /// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
    /// ```
    pub fn exclude_path(mut self, path: impl Into<String>) -> Self {
        self.excluded_paths.insert(path.into());
        self
    }

    /// Add several exact URI path exclusions. By default all paths are recorded.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusRegistry, RecordHttpMetrics};
    /// let middleware = RecordHttpMetrics::builder(PrometheusRegistry::new())
    ///     .exclude_paths(["/metrics", "/health"])
    ///     .build()?;
    /// # Ok::<(), laravel_rust_prometheus::PrometheusError>(())
    /// ```
    pub fn exclude_paths(mut self, paths: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.excluded_paths.extend(paths.into_iter().map(Into::into));
        self
    }

    /// Validate the configuration and register both families together.
    ///
    /// A valid prefix follows the metric identifier grammar. Existing compatible families keep
    /// their help text and samples.
    ///
    /// ```
    /// use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry, RecordHttpMetrics};
    /// let result = RecordHttpMetrics::builder(PrometheusRegistry::new()).with_prefix("bad prefix").build();
    /// assert!(matches!(result, Err(PrometheusError::InvalidMetricName(_))));
    /// ```
    pub fn build(self) -> Result<RecordHttpMetrics, PrometheusError> {
        if !crate::model::valid_name(&self.prefix, true) {
            return Err(PrometheusError::InvalidMetricName(self.prefix));
        }
        let counter = format!("{}_requests_total", self.prefix);
        let histogram = format!("{}_request_duration_seconds", self.prefix);
        let metrics = [
            (
                &counter,
                "Completed HTTP requests.",
                Metric::Counter(BTreeMap::new()),
            ),
            (
                &histogram,
                "HTTP request duration in seconds.",
                Metric::Histogram(Buckets::new(&self.buckets)?, BTreeMap::new()),
            ),
        ];
        {
            let mut families = self.registry.write()?;
            for (name, _, metric) in &metrics {
                families.check_registration(name, metric)?;
            }
            for (name, help, metric) in metrics {
                families.0.entry(name.clone()).or_insert_with(|| Family {
                    help: help.into(),
                    metric,
                });
            }
        }
        Ok(RecordHttpMetrics {
            registry: self.registry,
            counter,
            histogram,
            excluded_paths: self.excluded_paths,
        })
    }
}
