# 0001. Prometheus 0.0.4 text exposition and bounded label cardinality

## Decision

- Start `PrometheusRegistry::new()` empty with no pre-registered default metrics.
- Require explicit registration for histograms so bucket boundaries are chosen deliberately before observations are recorded, while allowing counters and gauges to auto-register on first write.
- In `RecordHttpMetrics`, label routes by Laravel's matched route URI pattern (falling back to Axum's matched path or `"unmatched"`), and collapse unknown HTTP extension methods to `"OTHER"`.

## Consequences

- Applications never leak unrelated or hardcoded metric names into their scrape output.
- Histogram bucket boundaries are validated once at registration and cannot silently drift across observations.
- Raw request paths with user IDs or random 404 paths never explode Prometheus series cardinality. Attaching `RecordHttpMetrics` to route groups (such as `api` or `web`) records route patterns; attaching it globally runs before routing and records `"unmatched"`.
