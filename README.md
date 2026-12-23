# laravel-rust-prometheus

<!-- kit:badges -->
[![CI](https://img.shields.io/github/actions/workflow/status/bowerbird-si/laravel-rust-prometheus/ci.yml?branch=main&style=flat&logo=githubactions&logoColor=white&label=CI)](https://github.com/bowerbird-si/laravel-rust-prometheus/actions/workflows/ci.yml) [![status: alpha](https://img.shields.io/badge/status-alpha-orange?style=flat)](#status-and-licence) [![crates.io](https://img.shields.io/crates/v/laravel-rust-prometheus?style=flat&logo=rust&label=crates.io)](https://crates.io/crates/laravel-rust-prometheus) [![docs.rs](https://img.shields.io/docsrs/laravel-rust-prometheus?style=flat&logo=docsdotrs&label=docs.rs)](https://docs.rs/laravel-rust-prometheus) [![MSRV 1.99](https://img.shields.io/badge/MSRV-1.99-blue?style=flat&logo=rust)](#compatibility) [![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue?style=flat)](LICENSE) [![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-brightgreen?style=flat&logo=rust)](https://github.com/bowerbird-si/laravel-rust-prometheus/blob/main/crates/laravel-rust-prometheus/src/lib.rs) [![Discord](https://img.shields.io/badge/community-Discord-5865F2?style=flat&logo=discord)](https://bowerbird.si/community)
<!-- /kit:badges -->

Prometheus 0.0.4 metrics registry and HTTP duration middleware for Laravel for Rust. Record counters, gauges, and histograms in memory, render valid text exposition, and track Laravel route requests and latencies.

## Quick start

```shellscript
cargo add laravel-rust-prometheus
```

```rust
use laravel_rust_prometheus::{PrometheusError, PrometheusRegistry};

fn main() -> Result<(), PrometheusError> {
    let registry = PrometheusRegistry::new();
    registry.register_counter("jobs_total", "Jobs processed.")?;
    registry.inc_counter("jobs_total", &[("outcome", "ok")], 1)?;
    registry.register_gauge("queue_depth", "Queued jobs.")?;
    registry.set_gauge("queue_depth", &[], 3.0)?;
    registry.register_histogram(
        "job_duration_seconds",
        "Job duration in seconds.",
        &[0.1, 0.5, 1.0],
    )?;
    registry.observe_histogram("job_duration_seconds", &[], 0.25)?;
    print!("{}", registry.render_text());
    Ok(())
}
```

See the [compiled example](https://github.com/bowerbird-si/laravel-rust-prometheus/blob/main/crates/laravel-rust-prometheus/examples/quickstart.rs).

## Installation and configuration

The default `laravel` feature provides `RecordHttpMetrics`, `HttpMetricsBuilder`, and `PrometheusRegistry::into_metrics_response`. Install with `--no-default-features` to use the registry without the framework.

Read [Getting started](https://oss.bowerbird.si/prometheus/docs/getting-started/) for Laravel middleware registration, custom prefixes, histogram buckets, and `/metrics` endpoint setup.

## Compatibility

<!-- kit:compatibility -->
| Crate | Framework | Lowest supported | Latest tested | MSRV |
| --- | --- | --- | --- | --- |
| `laravel-rust-prometheus` | `laravel-rust` 0.5 | 0.5.0 | 0.5.0 | 1.99 |
<!-- /kit:compatibility -->

<!-- kit:counts -->
19 tests (counted by `kit readme`)
<!-- /kit:counts -->

<!-- kit:related -->
## Related packages

- [`laravel-go-prometheus`](https://github.com/bowerbird-si/laravel-go-prometheus): the Go version of this package.
<!-- /kit:related -->

## Contributing

Issues and pull requests are welcome, of any size: bug reports, failing test cases, docs fixes, new
features. Contributions written with AI coding agents are welcome too; please say what you checked. Run
`scripts/kit ci` before opening a pull request, and see [CONTRIBUTING.md](https://github.com/bowerbird-si/laravel-rust-prometheus/blob/main/CONTRIBUTING.md). If you aren't
sure, open an issue first.

## Credits

Implements the [Prometheus text-based exposition format (0.0.4)](https://prometheus.io/docs/instrumenting/exposition_formats/) for Laravel for Rust.

## Status and licence

Maintenance status: active. MIT licensed, see [LICENSE](LICENSE).

Community package, not affiliated with Laravel.
