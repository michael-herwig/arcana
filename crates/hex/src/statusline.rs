//! `hex statusline`: the client's status line command, which also records spend.

use std::io::{self, Read};

use clap::Args as ClapArgs;
use jiff::Timestamp;
use serde_json::Value;

use crate::cli::Ctx;
use crate::envelope::{self, Outcome};
use crate::py::utc_stamp_of;
use crate::rundir::{self, RunDirError};
use crate::spend::{self, Sample};

/// The most stdin bytes read; a larger payload is refused whole.
const STDIN_LIMIT: usize = 64 * 1024;

/// Arguments of `hex statusline`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct Args {
    /// Record the spend reading without printing a status line, for a
    /// status line command of your own.
    #[arg(long)]
    pub record: bool,
}

/// What the client reported on stdin.
#[derive(Debug, PartialEq)]
struct Status {
    session_id: Option<String>,
    sample: Sample,
}

/// Prints the status line and writes the spend file. Never fails: every
/// problem becomes a `not recorded` note on the line and a line on stderr.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    let status = read_limited(io::stdin().lock()).and_then(|bytes| parse(&bytes));
    let saved = status
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|s| save(ctx, s));
    if let Err(why) = &saved {
        envelope::warn(&format!("hex statusline: {}", strip_controls(why)));
    }
    let stdout = if args.record {
        String::new()
    } else {
        line(status.as_ref().ok(), saved.is_ok())
    };
    Outcome::Raw { stdout, code: 0 }
}

fn read_limited(input: impl Read) -> Result<Vec<u8>, String> {
    let cap = u64::try_from(STDIN_LIMIT).unwrap_or(u64::MAX);
    let mut bytes = Vec::new();
    input
        .take(cap.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read stdin: {error}"))?;
    if bytes.len() > STDIN_LIMIT {
        return Err(format!("stdin is larger than {STDIN_LIMIT} bytes"));
    }
    Ok(bytes)
}

/// True for the control characters JSON allows between tokens.
fn is_space(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\t')
}

fn strip_controls(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

fn parse(bytes: &[u8]) -> Result<Status, String> {
    // Controls go before the parse so one inside a string cannot reach the id.
    let text: String = String::from_utf8_lossy(bytes)
        .chars()
        .filter(|c| !c.is_control() || is_space(*c))
        .collect();
    let value: Value =
        serde_json::from_str(&text).map_err(|error| format!("stdin is not JSON: {error}"))?;
    let at = |path: &[&str]| path.iter().try_fold(&value, |v, key| v.get(*key));
    let figure = |path: &[&str]| at(path).and_then(Value::as_f64);
    Ok(Status {
        session_id: at(&["session_id"])
            .and_then(Value::as_str)
            .map(str::to_owned),
        sample: Sample {
            cost_usd: figure(&["cost", "total_cost_usd"]),
            five_hour_pct: figure(&["rate_limits", "five_hour", "used_percentage"]),
            seven_day_pct: figure(&["rate_limits", "seven_day", "used_percentage"]),
            resets_at: at(&["rate_limits", "five_hour", "resets_at"]).and_then(reset_time),
        },
    })
}

/// A reset time as RFC 3339 UTC: the client sends epoch seconds; a time string is normalised.
fn reset_time(value: &Value) -> Option<String> {
    let moment = match value {
        Value::Number(seconds) => Timestamp::from_second(seconds.as_i64()?).ok()?,
        Value::String(text) => text.parse().ok()?,
        _ => return None,
    };
    Some(utc_stamp_of(moment))
}

fn save(ctx: &Ctx, status: &Status) -> Result<(), String> {
    let id = status
        .session_id
        .as_deref()
        .ok_or_else(|| "no session_id on stdin".to_owned())?;
    let common = rundir::common_dir(&ctx.start_dir()).map_err(|error| error.to_string())?;
    match spend::record(&common, id, &status.sample, Timestamp::now()) {
        // A racing writer published a reading a moment ago; it is as fresh.
        Ok(()) | Err(RunDirError::Exists(_)) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

/// The one status line, newline included.
fn line(status: Option<&Status>, recorded: bool) -> String {
    let mut parts = vec!["hex".to_owned()];
    if let Some(status) = status {
        let sample = &status.sample;
        parts.extend(sample.cost_usd.map(|usd| format!("${usd:.2}")));
        parts.extend(sample.five_hour_pct.map(|pct| format!("5h {pct:.0}%")));
        parts.extend(sample.seven_day_pct.map(|pct| format!("7d {pct:.0}%")));
    }
    if !recorded {
        parts.push("not recorded".to_owned());
    }
    format!("{}\n", strip_controls(&parts.join(" | ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_json_becomes_a_status() {
        let json = r#"{"session_id":"s1","cost":{"total_cost_usd":1.5},
            "rate_limits":{"five_hour":{"used_percentage":12,"resets_at":1790000000},
            "seven_day":{"used_percentage":3.4}}}"#;
        let status = parse(json.as_bytes()).expect("parses");
        assert_eq!(status.session_id.as_deref(), Some("s1"));
        assert_eq!(status.sample.cost_usd, Some(1.5));
        assert_eq!(status.sample.five_hour_pct, Some(12.0));
        assert_eq!(status.sample.seven_day_pct, Some(3.4));
        assert_eq!(
            status.sample.resets_at.as_deref(),
            Some("2026-09-21T14:13:20Z")
        );
        assert_eq!(line(Some(&status), true), "hex | $1.50 | 5h 12% | 7d 3%\n");
    }

    #[test]
    fn a_reset_time_string_is_normalised_and_a_bad_one_dropped() {
        let reset = |v: Value| reset_time(&v);
        assert_eq!(
            reset(Value::from("2026-09-21T16:13:20+02:00")).as_deref(),
            Some("2026-09-21T14:13:20Z")
        );
        assert_eq!(reset(Value::from("soon")), None);
        assert_eq!(reset(Value::from(true)), None);
    }

    #[test]
    fn the_cap_is_inclusive_and_an_excess_byte_is_refused() {
        assert_eq!(
            read_limited(&vec![b' '; STDIN_LIMIT][..]).map(|b| b.len()),
            Ok(STDIN_LIMIT)
        );
        assert!(read_limited(&vec![b' '; STDIN_LIMIT + 1][..]).is_err());
    }

    #[test]
    fn a_line_without_a_status_says_so_in_one_line() {
        assert_eq!(line(None, false), "hex | not recorded\n");
    }
}
