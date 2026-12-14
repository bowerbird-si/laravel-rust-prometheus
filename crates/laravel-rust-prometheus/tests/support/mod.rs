//! Independent parser for the emitted subset of legacy Prometheus 0.0.4.
//!
//! It expects HELP and TYPE for every family, and samples without timestamps. The parser
//! shares no rendering or validation code with the library.

use std::collections::{BTreeMap, BTreeSet};

type Labels = BTreeMap<String, String>;

#[derive(Debug)]
pub struct Sample {
    name: String,
    labels: Labels,
    value: String,
}

#[derive(Debug)]
pub struct Family {
    pub help: String,
    kind: String,
    samples: Vec<Sample>,
}

impl Family {
    pub fn value(&self, name: &str, labels: &[(&str, &str)]) -> Option<&str> {
        self.samples
            .iter()
            .find(|sample| {
                sample.name == name
                    && sample.labels.len() == labels.len()
                    && labels
                        .iter()
                        .all(|(key, value)| sample.labels.get(*key).is_some_and(|s| s == value))
            })
            .map(|sample| sample.value.as_str())
    }
}

pub fn parse(input: &str) -> Result<BTreeMap<String, Family>, String> {
    if !input.is_empty() && !input.ends_with('\n') {
        return Err("missing final LF".into());
    }
    let mut families = BTreeMap::new();
    let mut lines = input.split_terminator('\n').peekable();
    while let Some(line) = lines.next() {
        let header = line.strip_prefix("# HELP ").ok_or("expected HELP")?;
        let (name, help) = header.split_once(' ').ok_or("expected HELP name and separator")?;
        if !identifier(name, true) {
            return Err(format!("invalid HELP name {name:?}"));
        }
        let header = lines
            .next()
            .and_then(|line| line.strip_prefix("# TYPE "))
            .ok_or("expected TYPE")?;
        let (type_name, kind) = header.split_once(' ').ok_or("expected TYPE name and kind")?;
        if type_name != name || !matches!(kind, "counter" | "gauge" | "histogram") {
            return Err("unexpected TYPE name or kind".into());
        }

        let mut samples = Vec::new();
        while lines.peek().is_some_and(|line| !line.starts_with('#')) {
            samples.push(sample(lines.next().ok_or("missing sample")?)?);
        }
        let family = Family {
            help: unescape_help(help)?,
            kind: kind.into(),
            samples,
        };
        validate(name, &family)?;
        if families.insert(name.into(), family).is_some() {
            return Err(format!("duplicate family {name}"));
        }
    }
    let mut sample_keys = BTreeSet::new();
    for family in families.values() {
        for sample in &family.samples {
            if !sample_keys.insert((&sample.name, &sample.labels)) {
                return Err("duplicate sample across families".into());
            }
        }
    }
    Ok(families)
}

fn identifier(input: &str, metric: bool) -> bool {
    let extra = if metric { "_:" } else { "_" };
    let mut characters = input.chars();
    characters
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || extra.contains(c))
        && characters.all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

fn unescape_help(input: &str) -> Result<String, String> {
    let mut chars = input.chars();
    let mut decoded = String::new();
    while let Some(character) = chars.next() {
        decoded.push(if character == '\\' {
            escaped(chars.next(), false)?
        } else {
            character
        });
    }
    Ok(decoded)
}

fn escaped(character: Option<char>, label: bool) -> Result<char, String> {
    match character {
        Some('n') => Ok('\n'),
        Some('\\') => Ok('\\'),
        Some('"') if label => Ok('"'),
        _ => Err("invalid escape".into()),
    }
}

fn sample(line: &str) -> Result<Sample, String> {
    let end = line.find(['{', ' ']).ok_or("expected a sample value")?;
    let (name, mut rest) = line.split_at(end);
    if !identifier(name, true) {
        return Err(format!("invalid sample name {name:?}"));
    }

    let mut labels = BTreeMap::new();
    if let Some(after_brace) = rest.strip_prefix('{') {
        rest = after_brace;
        loop {
            let (key, value) = rest.split_once("=\"").ok_or("expected quoted label pair")?;
            if !identifier(key, false) || key.starts_with("__") {
                return Err(format!("invalid label key {key:?}"));
            }
            let mut chars = value.chars();
            let mut decoded = String::new();
            loop {
                match chars.next() {
                    Some('"') => break,
                    Some('\\') => decoded.push(escaped(chars.next(), true)?),
                    Some(c) => decoded.push(c),
                    None => return Err("unterminated label value".into()),
                }
            }
            if labels.insert(key.into(), decoded).is_some() {
                return Err(format!("duplicate label {key}"));
            }
            rest = chars.as_str();
            if let Some(next_pair) = rest.strip_prefix(',') {
                rest = next_pair;
            } else {
                rest = rest.strip_prefix('}').ok_or("expected closing brace or comma")?;
                break;
            }
        }
    }
    let value = rest.strip_prefix(' ').ok_or("missing value separator")?;
    parse_float(value)?;
    Ok(Sample {
        name: name.into(),
        labels,
        value: value.into(),
    })
}

fn parse_float(token: &str) -> Result<f64, String> {
    match token {
        "NaN" => return Ok(f64::NAN),
        "+Inf" => return Ok(f64::INFINITY),
        "-Inf" => return Ok(f64::NEG_INFINITY),
        _ => {}
    }
    let value = token
        .parse::<f64>()
        .map_err(|_| format!("invalid sample value {token:?}"))?;
    if !value.is_finite() {
        return Err(format!("invalid nonfinite spelling {token:?}"));
    }
    Ok(value)
}

fn count(value: &str) -> Result<u64, String> {
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("expected unsigned integral count, got {value}"));
    }
    value.parse().map_err(|_| format!("invalid count {value}"))
}

#[derive(Default)]
struct Distribution {
    buckets: Vec<(f64, u64)>,
    sum: Option<f64>,
    count: Option<u64>,
}

fn validate(name: &str, family: &Family) -> Result<(), String> {
    let mut distributions = BTreeMap::<Labels, Distribution>::new();
    for sample in &family.samples {
        if family.kind != "histogram" {
            if sample.name != name {
                return Err("sample in the wrong family".into());
            }
            if family.kind == "counter" {
                count(&sample.value)?;
            }
            continue;
        }

        let suffix = sample
            .name
            .strip_prefix(name)
            .ok_or("histogram sample in the wrong family")?;
        let mut labels = sample.labels.clone();
        let bound = labels.remove("le");
        let distribution = distributions.entry(labels).or_default();
        match (suffix, bound) {
            ("_bucket", Some(bound)) if distribution.sum.is_none() && distribution.count.is_none() => {
                let bound = parse_float(&bound)?;
                if bound.is_nan() || bound == f64::NEG_INFINITY {
                    return Err("invalid histogram bucket bound".into());
                }
                distribution.buckets.push((bound, count(&sample.value)?));
            }
            ("_sum", None) if distribution.count.is_none() => {
                let sum = parse_float(&sample.value)?;
                if sum.is_nan() {
                    return Err("histogram sum is NaN".into());
                }
                distribution.sum = Some(sum);
            }
            ("_count", None) if distribution.sum.is_some() => {
                distribution.count = Some(count(&sample.value)?);
            }
            _ => return Err("invalid histogram suffix, ordering or labels".into()),
        }
    }
    for distribution in distributions.values() {
        let Some(&(f64::INFINITY, infinity_count)) = distribution.buckets.last() else {
            return Err("missing +Inf bucket".into());
        };
        if distribution.buckets.len() < 2
            || distribution.count != Some(infinity_count)
            || distribution.sum.is_none()
        {
            return Err("incomplete or inconsistent histogram".into());
        }
        for pair in distribution.buckets.windows(2) {
            if pair[0].0 >= pair[1].0 || pair[0].1 > pair[1].1 {
                return Err("buckets are unordered or noncumulative".into());
            }
        }
    }
    Ok(())
}
