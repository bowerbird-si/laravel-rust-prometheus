use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::PrometheusError;

/// The kind of samples in a metric family.
///
/// ```
/// use laravel_rust_prometheus::MetricType;
/// assert_ne!(MetricType::Counter, MetricType::Gauge);
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum MetricType {
    /// An unsigned, monotonically increasing count.
    ///
    /// ```
    /// assert_eq!(laravel_rust_prometheus::MetricType::Counter.as_str(), "counter");
    /// ```
    Counter,
    /// A floating-point value that may increase or decrease.
    ///
    /// ```
    /// assert_eq!(laravel_rust_prometheus::MetricType::Gauge.as_str(), "gauge");
    /// ```
    Gauge,
    /// A distribution of observations across cumulative buckets.
    ///
    /// ```
    /// assert_eq!(laravel_rust_prometheus::MetricType::Histogram.as_str(), "histogram");
    /// ```
    Histogram,
}

impl MetricType {
    /// Return the Prometheus 0.0.4 type token.
    ///
    /// ```
    /// assert_eq!(laravel_rust_prometheus::MetricType::Counter.as_str(), "counter");
    /// ```
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Counter => "counter",
            Self::Gauge => "gauge",
            Self::Histogram => "histogram",
        }
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Labels(Vec<(String, String)>);

impl Labels {
    pub(super) fn new(labels: &[(&str, &str)], kind: MetricType) -> Result<Self, PrometheusError> {
        let mut labels = labels.to_vec();
        labels.sort_unstable_by_key(|&(name, _)| name);

        let mut previous = None;
        for &(name, _) in &labels {
            if !valid_name(name, false) || name.starts_with("__") {
                return Err(PrometheusError::InvalidLabelName(name.into()));
            }
            if kind == MetricType::Histogram && name == "le" {
                return Err(PrometheusError::ReservedHistogramLabel);
            }
            if previous == Some(name) {
                return Err(PrometheusError::DuplicateLabelName(name.into()));
            }
            previous = Some(name);
        }

        Ok(Self(
            labels
                .into_iter()
                .filter(|&(_, value)| !value.is_empty())
                .map(|(name, value)| (name.into(), value.into()))
                .collect(),
        ))
    }

    fn render(&self, out: &mut String, bound: Option<&str>) {
        if self.0.is_empty() && bound.is_none() {
            return;
        }

        out.push('{');
        for (index, (name, value)) in self.0.iter().enumerate() {
            if index != 0 {
                out.push(',');
            }
            let value = escape(value, true);
            let _ = write!(out, "{name}=\"{value}\"");
        }
        if let Some(bound) = bound {
            if !self.0.is_empty() {
                out.push(',');
            }
            let _ = write!(out, "le=\"{bound}\"");
        }
        out.push('}');
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct Buckets(Vec<f64>);

impl Buckets {
    pub(super) fn new(bounds: &[f64]) -> Result<Self, PrometheusError> {
        if bounds.is_empty()
            || bounds.iter().any(|bound| !bound.is_finite())
            || bounds.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(PrometheusError::InvalidHistogramBuckets);
        }
        Ok(Self(bounds.to_vec()))
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }
}

#[derive(Debug)]
pub(super) struct HistogramSeries {
    /// Noncumulative counts. The last slot counts observations above all finite bounds.
    counts: Vec<u64>,
    sum: f64,
}

impl HistogramSeries {
    pub(super) fn new(bucket_count: usize) -> Self {
        Self {
            counts: vec![0; bucket_count + 1],
            sum: 0.0,
        }
    }

    pub(super) fn observe(&mut self, buckets: &Buckets, value: f64) {
        let index = buckets.0.partition_point(|bound| *bound < value);
        self.counts[index] = self.counts[index].saturating_add(1);
        self.sum += value;
    }

    fn render(&self, out: &mut String, name: &str, labels: &Labels, buckets: &Buckets) {
        let mut cumulative = 0_u64;
        for (bound, count) in buckets.0.iter().zip(&self.counts) {
            cumulative = cumulative.saturating_add(*count);
            render_bucket(out, name, labels, &bound.to_string(), cumulative);
        }
        cumulative = cumulative.saturating_add(self.counts[buckets.len()]);
        render_bucket(out, name, labels, "+Inf", cumulative);

        let _ = write!(out, "{name}_sum");
        labels.render(out, None);
        let _ = writeln!(out, " {}", float_text(self.sum));

        let _ = write!(out, "{name}_count");
        labels.render(out, None);
        let _ = writeln!(out, " {cumulative}");
    }
}

fn render_bucket(out: &mut String, name: &str, labels: &Labels, bound: &str, count: u64) {
    let _ = write!(out, "{name}_bucket");
    labels.render(out, Some(bound));
    let _ = writeln!(out, " {count}");
}

#[derive(Debug)]
pub(super) enum Metric {
    Counter(BTreeMap<Labels, u64>),
    Gauge(BTreeMap<Labels, f64>),
    Histogram(Buckets, BTreeMap<Labels, HistogramSeries>),
}

impl Metric {
    pub(super) fn kind(&self) -> MetricType {
        match self {
            Self::Counter(_) => MetricType::Counter,
            Self::Gauge(_) => MetricType::Gauge,
            Self::Histogram(..) => MetricType::Histogram,
        }
    }

    pub(super) fn render(&self, out: &mut String, name: &str) {
        match self {
            Self::Counter(series) => {
                for (labels, count) in series {
                    out.push_str(name);
                    labels.render(out, None);
                    let _ = writeln!(out, " {count}");
                }
            }
            Self::Gauge(series) => {
                for (labels, value) in series {
                    out.push_str(name);
                    labels.render(out, None);
                    let _ = writeln!(out, " {}", float_text(*value));
                }
            }
            Self::Histogram(buckets, series) => {
                for (labels, histogram) in series {
                    histogram.render(out, name, labels, buckets);
                }
            }
        }
    }
}

pub(super) fn valid_name(name: &str, allow_colon: bool) -> bool {
    let valid_start = |byte: u8| byte.is_ascii_alphabetic() || byte == b'_' || (allow_colon && byte == b':');
    let mut bytes = name.bytes();
    bytes.next().is_some_and(valid_start) && bytes.all(|byte| valid_start(byte) || byte.is_ascii_digit())
}

pub(super) fn escape(value: &str, quotes: bool) -> Cow<'_, str> {
    let needs_escape = |character| matches!(character, '\\' | '\n') || (quotes && character == '"');
    if !value.contains(needs_escape) {
        return Cow::Borrowed(value);
    }

    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '"' if quotes => escaped.push_str("\\\""),
            _ => escaped.push(character),
        }
    }
    Cow::Owned(escaped)
}

fn float_text(value: f64) -> Cow<'static, str> {
    if value.is_nan() {
        Cow::Borrowed("NaN")
    } else if value == f64::INFINITY {
        Cow::Borrowed("+Inf")
    } else if value == f64::NEG_INFINITY {
        Cow::Borrowed("-Inf")
    } else {
        Cow::Owned(value.to_string())
    }
}
