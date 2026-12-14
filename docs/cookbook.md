# Cookbook

Configure custom metric prefixes and histogram buckets, exclude scrape or health-check endpoints from HTTP metrics, and use the registry without Laravel.

## Customize prefixes, buckets, and excluded paths

Use `RecordHttpMetrics::builder(registry)` when your application needs a service-specific prefix, custom latency buckets, or paths omitted from HTTP metrics (such as `/metrics` or `/health`).

```rust
use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry, RecordHttpMetrics};

fn build_middleware(registry: PrometheusRegistry) -> Result<RecordHttpMetrics, PrometheusError> {
    RecordHttpMetrics::builder(registry)
        .with_prefix("api_http")
        .with_buckets(&[0.01, 0.05, 0.25, 1.0, 5.0])
        .exclude_paths(["/metrics", "/health"])
        .build()
}
```

- `build()` validates the prefix and bucket boundaries and registers `<prefix>_requests_total` and `<prefix>_request_duration_seconds` atomically.
- Path exclusions match the exact request URI path regardless of HTTP method or query string.
- Non-standard HTTP extension methods are grouped under `method="OTHER"` to prevent unbounded label cardinality.

## Share one registry across handlers and middleware

Clone `PrometheusRegistry` into both `RecordHttpMetrics` and your application state or route closures. Every clone writes to and scrapes the same shared metrics store:

```rust
use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry};

fn record_order(registry: &PrometheusRegistry, region: &str) -> Result<(), PrometheusError> {
    registry.inc_counter("orders_created_total", &[("region", region)], 1)
}
```

## Use without Laravel for Rust

Disable default features to pull in only the registry and error types for background workers or CLI binaries:

```shellscript
cargo add laravel-rust-prometheus --no-default-features --git https://github.com/bowerbird-si/laravel-rust-prometheus
```

Call `registry.render_text()` to write the Prometheus 0.0.4 exposition string to any HTTP server, file collector, or test assertion.
