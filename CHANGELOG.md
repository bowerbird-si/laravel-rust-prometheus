# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.1.0] - 2026-12-14

### Added

- In-memory Prometheus 0.0.4 text-exposition registry (`PrometheusRegistry`, `MetricType`, `PrometheusError`) supporting counters, gauges, and cumulative histograms with strict name, label, and bucket validation.
- Laravel for Rust 0.3 HTTP metrics middleware (`RecordHttpMetrics`, `HttpMetricsBuilder`) and scrape response helper (`PrometheusRegistry::into_metrics_response`) with configurable prefixes, duration buckets, and path exclusions.
- Framework-free mode via `--no-default-features`, independent Prometheus 0.0.4 exposition conformance tests, compiled examples, and documentation.
