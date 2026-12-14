# Getting started

Install the crate, record counters, gauges, and histograms in a `PrometheusRegistry`, and attach `RecordHttpMetrics` to a Laravel for Rust application.

## Install

Use Rust 1.99 or later with Laravel for Rust 0.3.

```shellscript
cargo add laravel-rust-prometheus --git https://github.com/bowerbird-si/laravel-rust-prometheus
```

The default `laravel` feature includes `RecordHttpMetrics`, `HttpMetricsBuilder`, and `PrometheusRegistry::into_metrics_response`. To use only the registry without the framework, install with `--no-default-features`.

## Record custom metrics

The [quick-start example](../crates/laravel-rust-prometheus/examples/quickstart.rs) creates an empty `PrometheusRegistry`, registers a counter, gauge, and histogram, records samples, and renders Prometheus 0.0.4 text with `render_text()`.

- Counters and gauges can be registered up front with `register_counter` and `register_gauge` to set `# HELP` text, or auto-registered on first `inc_counter` or `set_gauge` call.
- Histograms require explicit registration with `register_histogram` so bucket boundaries are validated before any `observe_histogram` call.
- `PrometheusRegistry` is `Clone`; clones share the same underlying metrics store.

## Track Laravel HTTP requests and serve `/metrics`

See the [Laravel route example](../crates/laravel-rust-prometheus/examples/laravel.rs) for a complete setup. Register `RecordHttpMetrics::new(registry.clone())?` on your route group (such as `api` or `web`) so Laravel has already matched the route pattern, and mount `registry.into_metrics_response()` on `GET /metrics`.

| Default setting | Value |
| --- | --- |
| Request counter | `http_requests_total` |
| Duration histogram | `http_request_duration_seconds` |
| Duration buckets (seconds) | `0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0` |
| Labels | `method`, `route`, `status` |
| Scrape response headers | `Content-Type: text/plain; version=0.0.4; charset=utf-8`, `Cache-Control: no-store` |

Protect your `/metrics` endpoint at the network or route layer so internal operational metrics are not exposed publicly.

Read the [cookbook](cookbook.md) for custom prefixes, histogram buckets, and path exclusions.
