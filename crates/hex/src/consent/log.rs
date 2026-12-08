//! `hex consent log`: the gate's audit log, one line per entry.

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};

use super::LogArgs;
use super::reason::{Failure, Reason};
use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::gate::audit;
use crate::paths;
use crate::queue::verbs::show::flat;

/// A consent clicked sooner than this after it was shown is flagged.
const SHORT_DWELL_MS: u64 = 3_000;

/// The chain fields that only the log's own bookkeeping needs.
const CHAIN_KEYS: [&str; 5] = ["v", "seq", "ts", "event", "prev"];

/// The first millisecond `text` names: an RFC 3339 time, or a date from midnight UTC.
fn since_ms(text: &str) -> Option<i64> {
    let stamp = text.parse::<Timestamp>().ok().or_else(|| {
        let day = text.parse::<Date>().ok()?;
        TimeZone::UTC.to_timestamp(day.at(0, 0, 0, 0)).ok()
    })?;
    Some(stamp.as_millisecond())
}

/// One entry as printed: the line's own fields, plus `flags` when a consent was fast.
struct Item {
    seq: u64,
    ts: i64,
    event: String,
    fields: Map<String, Value>,
    short_dwell: bool,
}

impl Item {
    fn read(entry: &audit::Entry) -> Option<Self> {
        let Value::Object(fields) = serde_json::from_slice(&entry.raw).ok()? else {
            return None;
        };
        let ts = fields.get("ts")?.as_i64()?;
        let short_dwell = entry.event == "consent"
            && fields
                .get("dwell_ms")
                .and_then(Value::as_u64)
                .is_some_and(|dwell| dwell < SHORT_DWELL_MS);
        Some(Self {
            seq: entry.seq,
            ts,
            event: entry.event.clone(),
            fields,
            short_dwell,
        })
    }

    fn json(&self) -> Value {
        let mut fields = self.fields.clone();
        if self.short_dwell {
            fields.insert("flags".to_owned(), json!(["short_dwell"]));
        }
        Value::Object(fields)
    }

    fn line(&self) -> String {
        let when = Timestamp::from_millisecond(self.ts)
            .map_or_else(|_| self.ts.to_string(), |stamp| stamp.to_string());
        let detail: Vec<String> = self
            .fields
            .iter()
            .filter(|(key, _)| !CHAIN_KEYS.contains(&key.as_str()))
            .map(|(key, value)| match value {
                Value::String(text) => format!("{key}={}", flat(text)),
                other => format!("{key}={}", flat(&other.to_string())),
            })
            .collect();
        let flag = if self.short_dwell {
            "  <- dwell under 3 s"
        } else {
            ""
        };
        format!(
            "{} {when} {} {}{flag}",
            self.seq,
            self.event,
            detail.join(" ")
        )
    }
}

fn list(args: &LogArgs, since: Option<i64>) -> Result<Outcome, Failure> {
    let dir = paths::dirs()
        .map_err(|error| Failure::new(Reason::LogUnreadable, error.to_string()))?
        .state();
    let entries = audit::read(dir, 1, u64::MAX)
        .map_err(|error| Failure::new(Reason::LogUnreadable, error.to_string()))?;
    let items: Vec<Item> = entries
        .iter()
        .map(|entry| {
            Item::read(entry).ok_or_else(|| {
                Failure::new(
                    Reason::LogUnreadable,
                    format!("audit line {} does not parse", entry.seq),
                )
            })
        })
        .collect::<Result<_, _>>()?;
    let shown: Vec<&Item> = items
        .iter()
        .filter(|item| since.is_none_or(|from| item.ts >= from))
        .collect();
    let short = shown.iter().filter(|item| item.short_dwell).count();
    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(true));
    result.insert("command".to_owned(), Value::from("consent log"));
    if let Some(text) = &args.since {
        result.insert("since".to_owned(), Value::from(text.as_str()));
    }
    result.insert(
        "entries".to_owned(),
        Value::Array(shown.iter().map(|item| item.json()).collect()),
    );
    result.insert("short_dwell".to_owned(), Value::from(short));
    let mut lines: Vec<String> = shown.iter().map(|item| item.line()).collect();
    lines.push(format!(
        "{} entries, {short} consents with a dwell under 3 s",
        shown.len()
    ));
    Ok(Outcome::envelope(result, lines))
}

/// Lists the log `args` asks for.
pub(super) fn run(_ctx: &Ctx, args: &LogArgs) -> Outcome {
    let since = match args.since.as_deref().map(|text| (text, since_ms(text))) {
        Some((text, None)) => {
            return Outcome::Refused {
                stderr: format!(
                    "Error: {} is not a date or an RFC 3339 time\nFix: pass --since 2026-12-01",
                    flat(text)
                ),
                code: 2,
            };
        }
        Some((_, Some(from))) => Some(from),
        None => None,
    };
    match list(args, since) {
        Ok(outcome) => outcome,
        Err(failure) => failure.outcome("consent log"),
    }
}
