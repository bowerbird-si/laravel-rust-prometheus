# Prometheus 0.0.4 metrics registry and HTTP middleware

This package provides an in-memory Prometheus 0.0.4 text-exposition registry and Laravel for Rust 0.3 HTTP metrics middleware.

## Registry contract

- `PrometheusRegistry::new()` creates an empty, thread-safe registry with no application-specific default metrics. Clones share underlying state.
- Supports counters (`u64`, saturating), gauges (`f64`, including `NaN`, `+Inf`, and `-Inf`), and histograms (cumulative buckets with automatic `+Inf`, `_sum`, and `_count`).
- Validates metric names (`[a-zA-Z_:][a-zA-Z0-9_:]*`), label names (`[a-zA-Z_][a-zA-Z0-9_]*`, rejecting `__*` and `le` on histograms), duplicate labels, strictly increasing finite histogram buckets, and metric type or derived-name (`_bucket`, `_sum`, `_count`) conflicts.
- `render_text()` formats deterministic Prometheus 0.0.4 text exposition with properly escaped `# HELP` lines, `# TYPE` lines, and label values.
- A poisoned lock returns `PrometheusError::RegistryPoisoned` on writes and renders an empty string rather than panicking.

## Laravel integration

Enabled by default behind the `laravel` Cargo feature (disable default features for framework-free use):

- `PrometheusRegistry::into_metrics_response()` returns `200 OK`, `Content-Type: text/plain; version=0.0.4; charset=utf-8`, and `Cache-Control: no-store`.
- `RecordHttpMetrics` implements `laravel::http::Middleware`, registering `<prefix>_requests_total` (counter) and `<prefix>_request_duration_seconds` (histogram, defaulting to `DEFAULT_HTTP_DURATION_BUCKETS`) with `method`, `route`, and `status` labels.
- `HttpMetricsBuilder` configures the prefix (default `"http"`), histogram buckets, and exact-path exclusions.
- Route labels prefer the Laravel URI pattern, then Axum's matched path when available, then `"unmatched"`; non-standard HTTP methods are grouped as `"OTHER"` to keep label cardinality bounded.

## Scope

The package implements in-memory Prometheus 0.0.4 text exposition and HTTP request/duration collection. Process scrapers, push gateways, OpenMetrics exemplars, and authentication on `/metrics` belong in the application or deployment layer.
