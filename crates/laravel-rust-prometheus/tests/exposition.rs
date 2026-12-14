//! Black-box conformance checks for Prometheus 0.0.4 text exposition.

mod support;

use std::error::Error;
use std::sync::Barrier;
use std::thread;

use laravel_rust_prometheus::{MetricType, PrometheusError as E, PrometheusRegistry as Registry};
use support::parse;

type TestResult = Result<(), Box<dyn Error>>;

#[test]
fn empty_registry_and_metadata_only_family() -> TestResult {
    let registry = Registry::new();
    assert!(parse(&registry.render_text())?.is_empty());
    registry.register_counter("jobs_total", "Jobs processed.")?;
    let text = registry.render_text();
    let parsed = parse(&text)?;
    assert_eq!(parsed["jobs_total"].help, "Jobs processed.");
    assert_eq!(parsed["jobs_total"].value("jobs_total", &[]), None);
    assert_eq!(
        text,
        "# HELP jobs_total Jobs processed.\n# TYPE jobs_total counter\n"
    );
    Ok(())
}

#[test]
fn help_and_labels_round_trip_with_deterministic_order() -> TestResult {
    let registry = Registry::new();
    let help = "First \\ section\nSecond \"section\" — résumé";
    let value = "C:\\work\n\"notes\", } = 空";
    registry.inc_counter(":work_9", &[("z_9", value), ("_a", "ok")], 3)?;
    registry.inc_counter(":work_9", &[("_a", "ok"), ("z_9", value)], 2)?;
    registry.register_counter(":work_9", help)?;
    registry.set_gauge("_ready", &[], 12.5)?;
    let text = registry.render_text();
    let parsed = parse(&text)?;
    assert_eq!(parsed[":work_9"].help, help);
    assert_eq!(
        parsed[":work_9"].value(":work_9", &[("_a", "ok"), ("z_9", value)]),
        Some("5")
    );
    assert_eq!(parsed["_ready"].value("_ready", &[]), Some("12.5"));
    assert!(text.contains(concat!(
        r#":work_9{_a="ok",z_9="C:\\work\n\"notes\", } = 空"} 5"#,
        "\n"
    )));
    assert_eq!(text, registry.render_text());
    Ok(())
}

#[test]
fn counters_saturate_and_gauges_support_nonfinite_values() -> TestResult {
    let registry = Registry::new();
    registry.inc_counter("total", &[], u64::MAX - 1)?;
    registry.inc_counter("total", &[], 42)?;
    registry.set_gauge("g", &[("case", "finite")], 5.0)?;
    registry.set_gauge("g", &[("case", "finite")], -0.5)?;
    for (case, value) in [
        ("nan", f64::NAN),
        ("pos", f64::INFINITY),
        ("neg", f64::NEG_INFINITY),
    ] {
        registry.set_gauge("g", &[("case", case)], value)?;
    }
    let parsed = parse(&registry.render_text())?;
    assert_eq!(parsed["total"].value("total", &[]), Some("18446744073709551615"));
    for (case, token) in [
        ("finite", "-0.5"),
        ("nan", "NaN"),
        ("pos", "+Inf"),
        ("neg", "-Inf"),
    ] {
        assert_eq!(parsed["g"].value("g", &[("case", case)]), Some(token));
    }
    Ok(())
}

#[test]
fn histograms_record_distinct_series_and_cumulative_inclusive_buckets() -> TestResult {
    let registry = Registry::new();
    registry.register_histogram("duration", "Duration.", &[-1.0, 0.0, 0.5, 1.0])?;
    for value in [-1.0, -0.5, 0.5, 1.0, 9.0] {
        registry.observe_histogram("duration", &[], value)?;
    }
    registry.observe_histogram("duration", &[("zone", "a"), ("node", "01")], 0.25)?;
    registry.observe_histogram("duration", &[("node", "01"), ("zone", "a")], 4.0)?;
    let parsed = parse(&registry.render_text())?;
    let family = &parsed["duration"];
    for (bound, count) in [("-1", "1"), ("0", "2"), ("0.5", "3"), ("1", "4"), ("+Inf", "5")] {
        assert_eq!(family.value("duration_bucket", &[("le", bound)]), Some(count));
    }
    let labeled = [("node", "01"), ("zone", "a")];
    assert_eq!(family.value("duration_sum", &[]), Some("9"));
    assert_eq!(family.value("duration_count", &[]), Some("5"));
    assert_eq!(
        family.value("duration_bucket", &[("le", "0.5"), ("node", "01"), ("zone", "a")]),
        Some("1")
    );
    assert_eq!(family.value("duration_sum", &labeled), Some("4.25"));
    assert_eq!(family.value("duration_count", &labeled), Some("2"));
    Ok(())
}

#[test]
fn histogram_sum_overflow_has_a_valid_float_token() -> TestResult {
    let registry = Registry::new();
    registry.register_histogram("h", "", &[1.0])?;
    for _ in 0..2 {
        registry.observe_histogram("h", &[], f64::MAX)?;
    }
    let parsed = parse(&registry.render_text())?;
    assert_eq!(parsed["h"].value("h_sum", &[]), Some("+Inf"));
    assert_eq!(parsed["h"].value("h_count", &[]), Some("2"));
    Ok(())
}

#[test]
fn invalid_metric_names_and_labels_leave_no_samples() -> TestResult {
    let registry = Registry::new();
    for name in ["", "8total", "foo.bar", "bad name", "é", "line\nbreak"] {
        assert_eq!(
            registry.register_counter(name, ""),
            Err(E::InvalidMetricName(name.into()))
        );
        assert_eq!(
            registry.set_gauge(name, &[], 0.0),
            Err(E::InvalidMetricName(name.into()))
        );
    }
    for name in ["", "4label", "a:b", "a-b", "é", "__name__", "__reserved", "x\ny"] {
        assert_eq!(
            registry.inc_counter("c", &[(name, "v")], 1),
            Err(E::InvalidLabelName(name.into()))
        );
    }
    let duplicates = [("z", "1"), ("q", "1"), ("z", "2")];
    assert_eq!(
        registry.set_gauge("g", &duplicates, 1.0),
        Err(E::DuplicateLabelName("z".into()))
    );
    assert!(parse(&registry.render_text())?.is_empty());
    registry.register_histogram("h", "", &[1.0])?;
    assert_eq!(
        registry.observe_histogram("h", &[("le", "1")], 0.0),
        Err(E::ReservedHistogramLabel)
    );
    assert_eq!(
        registry.observe_histogram("h", &duplicates, 0.0),
        Err(E::DuplicateLabelName("z".into()))
    );
    assert_eq!(parse(&registry.render_text())?["h"].value("h_count", &[]), None);
    registry.set_gauge("g", &[("le", "gauge label")], 1.0)?;
    assert_eq!(
        parse(&registry.render_text())?["g"].value("g", &[("le", "gauge label")]),
        Some("1")
    );
    Ok(())
}

#[test]
fn bucket_configuration_and_observations_are_validated() -> TestResult {
    let registry = Registry::new();
    for bounds in [
        &[][..],
        &[1.0, 0.0],
        &[1.0, 1.0],
        &[-0.0, 0.0],
        &[f64::NAN],
        &[f64::INFINITY],
        &[f64::NEG_INFINITY],
    ] {
        assert_eq!(
            registry.register_histogram("h", "", bounds),
            Err(E::InvalidHistogramBuckets)
        );
    }
    assert_eq!(
        registry.observe_histogram("h", &[], 1.0),
        Err(E::UnregisteredHistogram("h".into()))
    );
    registry.register_histogram("h", "Old help.", &[1.0])?;
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            registry.observe_histogram("h", &[], value),
            Err(E::NonFiniteObservation)
        );
    }
    registry.observe_histogram("h", &[], 1.0)?;
    assert_eq!(
        registry.register_histogram("h", "Different help.", &[0.0, 1.0]),
        Err(E::HistogramBucketsConflict("h".into()))
    );
    assert_eq!(parse(&registry.render_text())?["h"].help, "Old help.");
    registry.register_histogram("h", "Updated help.", &[1.0])?;
    let parsed = parse(&registry.render_text())?;
    assert_eq!(parsed["h"].help, "Updated help.");
    assert_eq!(parsed["h"].value("h_count", &[]), Some("1"));
    Ok(())
}

#[test]
fn type_conflicts_cover_registration_and_recording() -> TestResult {
    let registry = Registry::new();
    registry.inc_counter("m", &[], 1)?;
    let expected = |requested| E::TypeConflict {
        name: "m".into(),
        existing: MetricType::Counter,
        requested,
    };
    assert_eq!(registry.register_gauge("m", ""), Err(expected(MetricType::Gauge)));
    assert_eq!(
        registry.set_gauge("m", &[], 1.0),
        Err(expected(MetricType::Gauge))
    );
    assert_eq!(
        registry.register_histogram("m", "", &[1.0]),
        Err(expected(MetricType::Histogram))
    );
    assert_eq!(
        registry.observe_histogram("m", &[], 0.0),
        Err(expected(MetricType::Histogram))
    );

    registry.register_histogram("h", "", &[1.0])?;
    assert_eq!(
        registry.inc_counter("h", &[], 0),
        Err(E::TypeConflict {
            name: "h".into(),
            existing: MetricType::Histogram,
            requested: MetricType::Counter,
        })
    );
    assert_eq!(parse(&registry.render_text())?["m"].value("m", &[]), Some("1"));
    Ok(())
}

#[test]
fn all_histogram_suffix_collisions_are_rejected_in_both_directions() -> TestResult {
    for suffix in ["bucket", "sum", "count"] {
        let name = format!("h_{suffix}");
        let registry = Registry::new();
        registry.register_histogram("h", "", &[1.0])?;
        let expected = || E::HistogramNameConflict {
            name: name.clone(),
            conflicting: "h".into(),
        };
        assert_eq!(registry.register_gauge(&name, ""), Err(expected()));
        assert_eq!(registry.inc_counter(&name, &[], 1), Err(expected()));
        assert_eq!(registry.register_histogram(&name, "", &[1.0]), Err(expected()));
        assert_eq!(registry.observe_histogram(&name, &[], 0.0), Err(expected()));
        assert_eq!(parse(&registry.render_text())?.len(), 1);

        let registry = Registry::new();
        registry.set_gauge(&name, &[], 2.0)?;
        assert_eq!(
            registry.register_histogram("h", "", &[1.0]),
            Err(E::HistogramNameConflict {
                name: "h".into(),
                conflicting: name.clone(),
            })
        );
        let parsed = parse(&registry.render_text())?;
        assert_eq!(parsed[&name].value(&name, &[]), Some("2"));
        assert!(!parsed.contains_key("h"));
    }
    Ok(())
}

#[test]
fn concurrent_recording_and_scraping_keep_histograms_consistent() -> TestResult {
    let registry = Registry::new();
    registry.register_histogram("h", "", &[0.0, 1.0])?;
    let start = Barrier::new(5);
    thread::scope(|scope| -> TestResult {
        let handles: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| -> Result<(), E> {
                    start.wait();
                    for _ in 0..500 {
                        registry.inc_counter("total", &[], 1)?;
                        registry.observe_histogram("h", &[("worker", "same series")], 0.5)?;
                    }
                    Ok(())
                })
            })
            .collect();
        start.wait();
        for _ in 0..32 {
            parse(&registry.render_text())?;
        }
        for handle in handles {
            handle.join().map_err(|_| "worker panicked")??;
        }
        Ok(())
    })?;
    let parsed = parse(&registry.render_text())?;
    assert_eq!(parsed["total"].value("total", &[]), Some("2000"));
    assert_eq!(
        parsed["h"].value("h_count", &[("worker", "same series")]),
        Some("2000")
    );
    assert_eq!(
        parsed["h"].value("h_sum", &[("worker", "same series")]),
        Some("1000")
    );
    Ok(())
}

#[test]
fn concurrent_conflicting_first_writes_register_one_family() -> TestResult {
    let registry = Registry::new();
    let barrier = Barrier::new(2);
    thread::scope(|scope| -> TestResult {
        let counter = scope.spawn(|| {
            barrier.wait();
            registry.inc_counter("race", &[], 1)
        });
        let gauge = scope.spawn(|| {
            barrier.wait();
            registry.set_gauge("race", &[], 2.0)
        });
        let results = (
            counter.join().map_err(|_| "counter panicked")?,
            gauge.join().map_err(|_| "gauge panicked")?,
        );
        assert!(matches!(
            results,
            (Ok(()), Err(E::TypeConflict { .. })) | (Err(E::TypeConflict { .. }), Ok(()))
        ));
        Ok(())
    })?;
    let parsed = parse(&registry.render_text())?;
    assert!(matches!(parsed["race"].value("race", &[]), Some("1" | "2")));
    Ok(())
}

#[test]
fn independent_parser_rejects_malformed_exposition() {
    let histogram = concat!(
        "# HELP h Histogram.\n# TYPE h histogram\n",
        "h_bucket{le=\"1\"} 1\nh_bucket{le=\"2\"} 2\nh_bucket{le=\"+Inf\"} 2\nh_sum 3\nh_count 2\n",
    );
    assert!(parse(histogram).is_ok());
    let collision =
        format!("{histogram}# HELP h_count Conflicting sample.\n# TYPE h_count counter\nh_count 2\n");
    assert!(parse(&collision).is_err());
    for (from, to) in [
        ("Histogram.", "wrong\\q"),
        ("h histogram", "different histogram"),
        ("le=\"1\"", "le=\"3\""),
        ("le=\"1\"} 1", "le=\"1\"} 3"),
        ("le=\"1\"", "le=\"1\",le=\"1\""),
        ("le=\"1\"", "le=\"1\",__internal=\"yes\""),
        ("le=\"+Inf\"", "le=\"inf\""),
        ("h_bucket{le=\"+Inf\"} 2\n", ""),
        ("h_sum 3\n", ""),
        ("h_count 2", "h_count 1"),
        ("h_count 2\n", "h_count 2"),
    ] {
        assert!(
            parse(&histogram.replace(from, to)).is_err(),
            "accepted {from:?} replaced by {to:?}"
        );
    }
}

#[test]
fn empty_label_values_merge_with_omitted_labels_while_preserving_validation() -> TestResult {
    let registry = Registry::new();
    registry.register_counter("jobs_total", "Processed jobs.")?;
    registry.inc_counter("jobs_total", &[], 1)?;
    registry.inc_counter("jobs_total", &[("outcome", "")], 2)?;
    registry.inc_counter("jobs_total", &[("queue", "mail"), ("outcome", "")], 4)?;
    registry.inc_counter("jobs_total", &[("queue", "mail")], 5)?;

    registry.register_gauge("queue_depth", "Queued items.")?;
    registry.set_gauge("queue_depth", &[], 1.0)?;
    registry.set_gauge("queue_depth", &[("worker", "")], 7.5)?;

    registry.register_histogram("job_duration_seconds", "Job duration.", &[0.5, 1.0])?;
    registry.observe_histogram("job_duration_seconds", &[], 0.25)?;
    registry.observe_histogram("job_duration_seconds", &[("outcome", "")], 0.75)?;

    assert!(matches!(
        registry.inc_counter("jobs_total", &[("outcome", ""), ("outcome", "ok")], 1),
        Err(E::DuplicateLabelName(name)) if name == "outcome"
    ));
    assert!(matches!(
        registry.inc_counter("jobs_total", &[("__reserved", "")], 1),
        Err(E::InvalidLabelName(name)) if name == "__reserved"
    ));
    assert!(matches!(
        registry.observe_histogram("job_duration_seconds", &[("le", "")], 0.5),
        Err(E::ReservedHistogramLabel)
    ));

    let text = registry.render_text();
    assert!(!text.contains("=\"\""), "empty label value emitted:\n{text}");
    let parsed = parse(&text)?;
    assert_eq!(parsed["jobs_total"].value("jobs_total", &[]), Some("3"));
    assert_eq!(
        parsed["jobs_total"].value("jobs_total", &[("queue", "mail")]),
        Some("9")
    );
    assert_eq!(parsed["queue_depth"].value("queue_depth", &[]), Some("7.5"));
    let hist = &parsed["job_duration_seconds"];
    assert_eq!(
        hist.value("job_duration_seconds_bucket", &[("le", "0.5")]),
        Some("1")
    );
    assert_eq!(
        hist.value("job_duration_seconds_bucket", &[("le", "1")]),
        Some("2")
    );
    assert_eq!(
        hist.value("job_duration_seconds_bucket", &[("le", "+Inf")]),
        Some("2")
    );
    assert_eq!(hist.value("job_duration_seconds_sum", &[]), Some("1"));
    assert_eq!(hist.value("job_duration_seconds_count", &[]), Some("2"));
    Ok(())
}
