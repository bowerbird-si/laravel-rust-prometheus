# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.4.0] - 2026-12-27

Requires `laravel-rust` 0.7 (was 0.5).

### Changed

- **Breaking:** requires `laravel-rust` 0.7 (was 0.5).

### Migration from 0.3
Update your dependencies in `Cargo.toml`.
Before:

```toml
[dependencies]
laravel-rust = "0.5"
laravel-rust-prometheus = "0.3"
```

After:

```toml
[dependencies]
laravel-rust = "0.7"
laravel-rust-prometheus = "0.4"
```

## [0.3.0] - 2026-12-23

Requires `laravel-rust` 0.5 (was 0.4).

### Changed

- **Breaking:** requires `laravel-rust` 0.5 (was 0.4).

### Added

- A Discord community badge, a "Questions and help" contact in the issue chooser and `SUPPORT.md`.

### Fixed

- The requirement line in the getting-started guide names the current framework version.

### Migration from 0.2

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
laravel-rust = "0.4"
laravel-rust-prometheus = "0.2"
```

After:

```toml
[dependencies]
laravel-rust = "0.5"
laravel-rust-prometheus = "0.3"
```

## [0.2.0] - 2026-12-17

Requires `laravel-rust` 0.4 (was 0.3).

### Changed

- **Breaking:** requires `laravel-rust` 0.4 (was 0.3).

### Migration from 0.1

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
laravel-rust = "0.3"
laravel-rust-prometheus = "0.1"
```

After:

```toml
[dependencies]
laravel-rust = "0.4"
laravel-rust-prometheus = "0.2"
```


## [0.1.0] - 2026-12-14

### Added

- In-memory Prometheus 0.0.4 text-exposition registry (`PrometheusRegistry`, `MetricType`, `PrometheusError`) supporting counters, gauges, and cumulative histograms with strict name, label, and bucket validation.
- Laravel for Rust 0.3 HTTP metrics middleware (`RecordHttpMetrics`, `HttpMetricsBuilder`) and scrape response helper (`PrometheusRegistry::into_metrics_response`) with configurable prefixes, duration buckets, and path exclusions.
- Framework-free mode via `--no-default-features`, independent Prometheus 0.0.4 exposition conformance tests, compiled examples, and documentation.
