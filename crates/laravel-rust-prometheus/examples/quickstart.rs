//! Record and print counter, gauge, and histogram samples.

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
