# Troubleshooting

Resolve common Prometheus metric registration errors, label validation failures, and unexpected `route="unmatched"` labels in Laravel for Rust.

| Symptom | Cause | Fix |
| --- | --- | --- |
| `route="unmatched"` appears on every request | `RecordHttpMetrics` was attached to the global middleware stack, which runs before Laravel matches routes. | Attach `RecordHttpMetrics` to the `api` or `web` middleware group (or individual routes) so the matched URI pattern is available. |
| `PrometheusError::UnregisteredHistogram` | `observe_histogram` was called before `register_histogram`. | Call `registry.register_histogram(name, help, buckets)?` at startup before recording observations. |
| `PrometheusError::ReservedHistogramLabel` | A label named `le` was passed to `observe_histogram`. | Rename the label; Prometheus reserves `le` for cumulative histogram bucket bounds. |
| `PrometheusError::InvalidMetricName` or `InvalidLabelName` | Metric names must match `[a-zA-Z_:][a-zA-Z0-9_:]*`; label names must match `[a-zA-Z_][a-zA-Z0-9_]*` and cannot start with `__`. | Use ASCII letters, digits, underscores (and colons for metric names), avoiding the reserved `__` label prefix. |
| `PrometheusError::TypeConflict` or `HistogramNameConflict` | Two metrics share a name with different types, or a metric collides with a histogram's `_bucket`, `_sum`, or `_count` series. | Give each metric family a distinct base name that does not collide with generated histogram suffixes. |
| `PrometheusError::InvalidHistogramBuckets` or `HistogramBucketsConflict` | Buckets were empty, contained `NaN`/`±Inf`, were not strictly increasing, or differed from an earlier registration of the same histogram. | Pass finite, strictly increasing bucket bounds; `+Inf` is added automatically. |
| `PrometheusError::NonFiniteObservation` | `NaN`, `+Inf`, or `-Inf` was passed to `observe_histogram`. | Guard observations with `value.is_finite()` before recording. Gauges accept `NaN` and infinities. |
