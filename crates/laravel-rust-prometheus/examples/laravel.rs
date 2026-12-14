//! Serve a Laravel route and expose its metrics at GET /metrics.

use std::process::ExitCode;

use laravel::Application;
use laravel_rust_prometheus::{PrometheusRegistry, RecordHttpMetrics};

fn main() -> ExitCode {
    let registry = PrometheusRegistry::new();
    let middleware = match RecordHttpMetrics::new(registry.clone()) {
        Ok(middleware) => middleware,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    Application::configure()
        .with_middleware(move |middleware_config, _| {
            middleware_config.api(|api| {
                api.prepend(middleware);
            });
        })
        .with_routing(move |routing, _| {
            routing.api(|routes| {
                routes.get("/items/{item}", || async { "Item" });
            });
            routing.routes(move |routes| {
                routes.get("/metrics", move || {
                    let registry = registry.clone();
                    async move { registry.into_metrics_response() }
                });
            });
        })
        .run()
}
