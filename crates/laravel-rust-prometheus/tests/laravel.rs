//! Exercise the middleware and scrape route through Laravel's application router.
#![cfg(feature = "laravel")]

mod support;

use std::error::Error;
use std::time::Duration;

use http_body_util::BodyExt as _;
use laravel::Application;
use laravel::axum::{Router, body::Body, http::Request, response::Response};
use laravel::config::Env;
use laravel::http::StatusCode;
use laravel_rust_prometheus::{
    DEFAULT_HTTP_DURATION_BUCKETS, MetricType, PROMETHEUS_TEXT_CONTENT_TYPE, PrometheusError,
    PrometheusRegistry, RecordHttpMetrics,
};
use tower::ServiceExt as _;

use support::parse;

type TestResult = Result<(), Box<dyn Error>>;

fn app() -> laravel::foundation::ApplicationBuilder {
    Application::configure().replace_env(Env::from_iter([("APP_ENV", "testing")]))
}

async fn send(router: &Router, method: &str, uri: &str) -> Result<Response, Box<dyn Error>> {
    let request = Request::builder().method(method).uri(uri).body(Body::empty())?;
    Ok(router.clone().oneshot(request).await?)
}

#[tokio::test]
async fn api_group_records_matched_patterns_status_and_default_duration_buckets() -> TestResult {
    let registry = PrometheusRegistry::new();
    let middleware = RecordHttpMetrics::new(registry.clone())?;
    let untouched = parse(&registry.render_text())?;
    assert_eq!(untouched["http_requests_total"].help, "Completed HTTP requests.");
    assert_eq!(
        untouched["http_request_duration_seconds"].help,
        "HTTP request duration in seconds."
    );

    let router = app()
        .with_middleware(move |middleware_config, _| {
            middleware_config.api(|api| {
                api.prepend(middleware);
            });
        })
        .with_routing(|routing, _| {
            routing.api(|routes| {
                routes.get("/items/{id}", || async {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                    StatusCode::OK
                });
                routes.post("/items/{id}", || async { StatusCode::CREATED });
                routes.get("/unavailable", || async { laravel::abort(503) });
            });
        })
        .try_create()?
        .into_router();

    assert_eq!(
        send(&router, "GET", "/api/items/123?query=private")
            .await?
            .status(),
        200
    );
    assert_eq!(send(&router, "GET", "/api/items/456").await?.status(), 200);
    assert_eq!(send(&router, "POST", "/api/items/789").await?.status(), 201);
    assert_eq!(send(&router, "GET", "/api/unavailable").await?.status(), 503);

    let text = registry.render_text();
    let parsed = parse(&text)?;
    assert!(!text.contains("/api/items/123"));
    assert!(!text.contains("query=private"));

    let counter = &parsed["http_requests_total"];
    let histogram = &parsed["http_request_duration_seconds"];
    for (method, route, status, count) in [
        ("GET", "/api/items/{id}", "200", "2"),
        ("POST", "/api/items/{id}", "201", "1"),
        ("GET", "/api/unavailable", "503", "1"),
    ] {
        let labels = [("method", method), ("route", route), ("status", status)];
        assert_eq!(counter.value("http_requests_total", &labels), Some(count));
        assert_eq!(
            histogram.value("http_request_duration_seconds_count", &labels),
            Some(count)
        );
        for bound in DEFAULT_HTTP_DURATION_BUCKETS {
            let bound = bound.to_string();
            let bucket_labels = [labels[0], labels[1], labels[2], ("le", &bound)];
            assert!(
                histogram
                    .value("http_request_duration_seconds_bucket", &bucket_labels)
                    .is_some()
            );
        }
    }
    let get = [("method", "GET"), ("route", "/api/items/{id}"), ("status", "200")];
    let duration: f64 = histogram
        .value("http_request_duration_seconds_sum", &get)
        .ok_or("missing duration sum")?
        .parse()?;
    assert!(duration >= 0.02);
    Ok(())
}

#[tokio::test]
async fn metrics_endpoint_and_excluded_paths_work_through_global_middleware() -> TestResult {
    let registry = PrometheusRegistry::new();
    let middleware = RecordHttpMetrics::builder(registry.clone())
        .with_prefix("service")
        .with_buckets(&[0.0, 0.01, 1.0])
        .exclude_path("/metrics")
        .exclude_paths(["/quiet", "/ignore"])
        .build()?;
    let scrape_registry = registry.clone();
    let router = app()
        .with_middleware(move |middleware_config, _| {
            middleware_config.prepend(middleware);
        })
        .with_routing(move |routing, _| {
            routing.routes(move |routes| {
                routes.get("/metrics", move || {
                    let registry = scrape_registry.clone();
                    async move { registry.into_metrics_response() }
                });
                routes.get("/quiet", || async { StatusCode::OK });
                routes.get("/ignore", || async { StatusCode::OK });
                routes.get("/quiet/child", || async { StatusCode::ACCEPTED });
                routes.get("/slow", || async {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    StatusCode::CREATED
                });
            });
        })
        .try_create()?
        .into_router();

    assert_eq!(send(&router, "GET", "/quiet?a=1").await?.status(), 200);
    assert_eq!(send(&router, "GET", "/ignore").await?.status(), 200);
    assert_eq!(send(&router, "GET", "/quiet/child").await?.status(), 202);
    assert_eq!(send(&router, "GET", "/slow").await?.status(), 201);
    let response = send(&router, "GET", "/metrics?fresh=1").await?;
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], PROMETHEUS_TEXT_CONTENT_TYPE);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let bytes = response.into_body().collect().await?.to_bytes();
    let text = std::str::from_utf8(&bytes)?;
    assert_eq!(text, registry.render_text());
    let parsed = parse(text)?;
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed["service_requests_total"].help, "Completed HTTP requests.");

    let count = &parsed["service_requests_total"];
    let histogram = &parsed["service_request_duration_seconds"];
    let labels = |status| [("method", "GET"), ("route", "unmatched"), ("status", status)];
    assert_eq!(count.value("service_requests_total", &labels("200")), None);
    assert_eq!(count.value("service_requests_total", &labels("202")), Some("1"));
    assert_eq!(count.value("service_requests_total", &labels("201")), Some("1"));
    assert_eq!(
        histogram.value("service_request_duration_seconds_count", &labels("201")),
        Some("1")
    );
    for (bound, expected) in [("0", "0"), ("0.01", "0"), ("+Inf", "1")] {
        assert_eq!(
            histogram.value(
                "service_request_duration_seconds_bucket",
                &[
                    ("le", bound),
                    ("method", "GET"),
                    ("route", "unmatched"),
                    ("status", "201")
                ]
            ),
            Some(expected)
        );
    }
    let duration: f64 = histogram
        .value("service_request_duration_seconds_sum", &labels("201"))
        .ok_or("missing duration sum")?
        .parse()?;
    assert!(duration >= 0.02);
    Ok(())
}

#[tokio::test]
async fn global_middleware_bounds_unmatched_routes_and_extension_methods() -> TestResult {
    let registry = PrometheusRegistry::new();
    let middleware = RecordHttpMetrics::new(registry.clone())?;
    let router = app()
        .with_middleware(move |middleware_config, _| {
            middleware_config.prepend(middleware);
        })
        .with_routing(|routing, _| {
            routing.routes(|routes| {
                routes.get("/known", || async { StatusCode::OK });
            });
        })
        .try_create()?
        .into_router();
    for path in ["/missing-1", "/missing-2"] {
        assert_eq!(send(&router, "GET", path).await?.status(), 404);
    }
    assert_eq!(send(&router, "POST", "/known").await?.status(), 405);
    assert_eq!(send(&router, "CUSTOM-A", "/known").await?.status(), 405);
    assert_eq!(send(&router, "CUSTOM-B", "/known").await?.status(), 405);

    let text = registry.render_text();
    let parsed = parse(&text)?;
    assert!(!text.contains("missing-") && !text.contains("CUSTOM-"));
    let counter = &parsed["http_requests_total"];
    let histogram = &parsed["http_request_duration_seconds"];
    for (method, status, count) in [("GET", "404", "2"), ("POST", "405", "1"), ("OTHER", "405", "2")] {
        let labels = [("method", method), ("route", "unmatched"), ("status", status)];
        assert_eq!(counter.value("http_requests_total", &labels), Some(count));
        assert_eq!(
            histogram.value("http_request_duration_seconds_count", &labels),
            Some(count)
        );
    }
    Ok(())
}

#[test]
fn http_builder_validates_configuration_and_registers_atomically() -> TestResult {
    let registry = PrometheusRegistry::new();
    for prefix in ["", "invalid prefix", "9"] {
        assert!(matches!(
            RecordHttpMetrics::builder(registry.clone()).with_prefix(prefix).build(),
            Err(PrometheusError::InvalidMetricName(name)) if name == prefix
        ));
    }
    assert!(matches!(
        RecordHttpMetrics::builder(registry.clone())
            .with_buckets(&[2.0, 1.0])
            .build(),
        Err(PrometheusError::InvalidHistogramBuckets)
    ));
    assert!(parse(&registry.render_text())?.is_empty());

    registry.set_gauge("http_request_duration_seconds", &[], 1.0)?;
    assert!(matches!(
        RecordHttpMetrics::new(registry.clone()),
        Err(PrometheusError::TypeConflict {
            existing: MetricType::Gauge,
            requested: MetricType::Histogram,
            ..
        })
    ));
    let parsed = parse(&registry.render_text())?;
    assert!(!parsed.contains_key("http_requests_total"));

    registry.register_histogram("api_request_duration_seconds", "Custom help.", &[1.0])?;
    assert!(matches!(
        RecordHttpMetrics::builder(registry.clone()).with_prefix("api").with_buckets(&[0.5]).build(),
        Err(PrometheusError::HistogramBucketsConflict(name)) if name == "api_request_duration_seconds"
    ));
    assert!(!parse(&registry.render_text())?.contains_key("api_requests_total"));
    let _middleware = RecordHttpMetrics::builder(registry.clone())
        .with_prefix("api")
        .with_buckets(&[1.0])
        .build()?;
    assert_eq!(
        parse(&registry.render_text())?["api_request_duration_seconds"].help,
        "Custom help."
    );
    Ok(())
}
