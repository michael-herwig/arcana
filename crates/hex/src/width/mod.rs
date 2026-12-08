//! `hex width`: the derived worker width of a phase.

use clap::{Args as ClapArgs, ValueEnum};

use std::path::Path;

use serde_json::{Map, Number, Value};

use crate::cli::Ctx;
use crate::config::resolved::resolve;
use crate::envelope::Outcome;
use crate::plan::graph;
use crate::py::py_strip;
use crate::state::homes::homes;
use crate::state::memory::find_memory;

const GB: f64 = 1024.0 * 1024.0 * 1024.0;

/// What the phase's workers do.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum Kind {
    Build,
    Free,
}

/// Arguments of `hex width`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true, allow_negative_numbers = true)]
pub(crate) struct Args {
    /// What the phase's workers do.
    #[arg(long, value_enum, default_value = "build")]
    kind: Kind,
    /// How many items the phase has.
    #[arg(long)]
    items: Option<i64>,
    /// A plan whose pipelines are the items.
    #[arg(long, value_name = "PLAN")]
    plan: Option<String>,
    /// The width preference, overriding hex.md.
    #[arg(long)]
    preference: Option<String>,
    /// Cores one worker needs (default 2).
    #[arg(long)]
    cores_per_worker: Option<f64>,
    /// Memory one worker needs, in GB (default 4).
    #[arg(long)]
    ram_per_worker_gb: Option<f64>,
    /// Disk one worker needs, in GB (default 10).
    #[arg(long)]
    disk_per_worker_gb: Option<f64>,
    /// The most workers this caller may use.
    #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
    share: Option<u64>,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    json: bool,
}

impl Args {
    /// True when `--json` was given.
    pub(crate) fn json(&self) -> bool {
        self.json
    }
}

/// The machine figures a build-bound width reads.
#[derive(Debug, Clone)]
pub(crate) struct Machine {
    pub(crate) cores: u64,
    pub(crate) ram_gb: Option<f64>,
    pub(crate) disk_free_gb: Option<f64>,
    pub(crate) disk_path: String,
    pub(crate) wsl: bool,
}

/// Per-worker costs, and the share a caller caps the width at; `None` keeps the
/// assumed cost default, which prints as an integer.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Costs {
    pub(crate) cores: Option<f64>,
    pub(crate) ram_gb: Option<f64>,
    pub(crate) disk_gb: Option<f64>,
    pub(crate) share: Option<u64>,
}

/// Counts the CPUs of a `Cpus_allowed_list` value such as `0-3,8,10-11`; `None` when it does not parse or is empty.
fn count_cpu_list(list: &str) -> Option<u64> {
    let mut total = 0_u64;
    for part in list.trim().split(',') {
        let (lo, hi) = part.split_once('-').unwrap_or((part, part));
        let (lo, hi): (u64, u64) = (lo.trim().parse().ok()?, hi.trim().parse().ok()?);
        total += hi.checked_sub(lo)? + 1;
    }
    (total > 0).then_some(total)
}

/// `len(os.sched_getaffinity(0))`: the affinity mask, not the cgroup quota `available_parallelism` applies.
#[must_use]
pub(crate) fn cores() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|text| {
            let line = text
                .lines()
                .find_map(|l| l.strip_prefix("Cpus_allowed_list:"))?;
            count_cpu_list(line)
        })
        .unwrap_or_else(|| {
            std::thread::available_parallelism().map_or(1, |n| u64::try_from(n.get()).unwrap_or(1))
        })
}

fn is_wsl() -> bool {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    release.to_lowercase().contains("microsoft")
        || std::env::var_os("WSL_DISTRO_NAME").is_some_and(|v| !v.is_empty())
}

// shortcut: no sysconf fallback off Linux, so ram is unknown there; add one if a non-Linux host needs the bound.
fn meminfo_gb() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = text.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(to_f64(kb) / (1024.0 * 1024.0))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "byte and kB counts stay far below 2^53"
)]
fn to_f64(n: u64) -> f64 {
    n as f64
}

/// Reads the machine: cores, available memory and the free disk under the worktrees home.
#[must_use]
pub(crate) fn machine(root: &Path) -> Machine {
    let wsl = is_wsl();
    let home = homes(find_memory(root).as_deref())
        .path(root, "worktrees")
        .unwrap_or_else(|| root.join(".agents/worktrees"));
    let mut probe = home;
    while !probe.exists() {
        match probe.parent() {
            Some(parent) if parent != probe => probe = parent.to_path_buf(),
            _ => break,
        }
    }
    if wsl && Path::new("/mnt/c").is_dir() {
        probe = Path::new("/mnt/c").to_path_buf();
    }
    let disk_free_gb = fs4::available_space(&probe).ok().map(|b| to_f64(b) / GB);
    Machine {
        cores: cores(),
        ram_gb: meminfo_gb(),
        disk_free_gb,
        disk_path: probe.display().to_string(),
        wsl,
    }
}

fn bound(figure: Option<f64>, cost: f64) -> Option<u64> {
    let floored = (figure? / cost).floor();
    // Digits of the floored value; saturates past u64 where Python's int keeps going.
    Some(
        format!("{floored:.0}")
            .parse::<u64>()
            .unwrap_or(u64::MAX)
            .max(1),
    )
}

fn fail(error: &str) -> Map<String, Value> {
    let mut res = Map::new();
    res.insert("ok".to_owned(), Value::Bool(false));
    res.insert("command".to_owned(), Value::from("width"));
    res.insert("error".to_owned(), Value::from(error));
    res
}

fn opt(n: Option<u64>) -> Value {
    n.map_or(Value::Null, Value::from)
}

fn float(n: Option<f64>) -> Value {
    n.and_then(Number::from_f64)
        .map_or(Value::Null, Value::Number)
}

/// Items from `--items`, else the ready pipelines of `plan`.
fn read_items(
    root: &Path,
    items: Option<i64>,
    plan: Option<&str>,
    kind_name: &str,
) -> Result<(i64, &'static str), Map<String, Value>> {
    let (n, source) = match (items, plan) {
        (Some(n), _) => (n, "flag"),
        (None, None) => {
            return Err(fail(&format!(
                "{kind_name} width needs --items N or --plan PLAN"
            )));
        }
        (None, Some(plan)) => match graph::args(root, Path::new(plan)) {
            Ok(g) => (i64::try_from(g.ready.len()).unwrap_or(i64::MAX), "plan"),
            Err(invalid) => {
                let msgs: Vec<String> = invalid
                    .errors
                    .iter()
                    .map(|e| match e.get("message").and_then(Value::as_str) {
                        Some(m) => m.to_owned(),
                        None => e.to_string(),
                    })
                    .collect();
                let detail = if msgs.is_empty() {
                    "no ready list".to_owned()
                } else {
                    msgs.join("; ")
                };
                return Err(fail(&format!(
                    "cannot read the ready pipelines of {plan}: {detail}"
                )));
            }
        },
    };
    if n < 0 {
        return Err(fail("--items must be >= 0"));
    }
    Ok((n, source))
}

/// The preference as printed, where it came from, and its bound (`None` for `auto`).
struct Preference {
    value: Value,
    source: &'static str,
    bound: Option<u64>,
}

fn read_preference(root: &Path, flag: Option<&str>) -> Result<Preference, Map<String, Value>> {
    let bad = || fail("--preference must be 'auto' or an integer >= 1");
    let (value, source, text) = if let Some(p) = flag {
        (Value::from(p), "flag", p.to_owned())
    } else {
        let resolved = resolve(root);
        let entry = resolved
            .values()
            .get("limits.max-workers")
            .ok_or_else(bad)?;
        let text = entry.value.py_str();
        let json = text
            .parse::<u64>()
            .map_or_else(|_| Value::from(text.as_str()), Value::from);
        let source = if entry.source.as_str() == "default" {
            "default"
        } else {
            "config"
        };
        (json, source, text)
    };
    let bound = if text == "auto" {
        None
    } else {
        match py_strip(&text).parse::<i128>() {
            Ok(n) if n >= 1 => Some(u64::try_from(n).unwrap_or(u64::MAX)),
            _ => return Err(bad()),
        }
    };
    Ok(Preference {
        value,
        source,
        bound,
    })
}

/// The `inputs` object: the request, the per-worker costs and the machine figures.
fn inputs_json(
    items: (i64, &str),
    pref: &Preference,
    costs: Costs,
    mach: Option<&Machine>,
) -> Map<String, Value> {
    // The assumed defaults are Python ints; a flag value is a float.
    let cost = |given: Option<f64>, default: u64| {
        given.map_or_else(|| Value::from(default), |v| float(Some(v)))
    };
    let mut inputs = Map::new();
    inputs.insert("items".to_owned(), Value::from(items.0));
    inputs.insert("items_source".to_owned(), Value::from(items.1));
    inputs.insert("preference".to_owned(), pref.value.clone());
    inputs.insert("preference_source".to_owned(), Value::from(pref.source));
    inputs.insert("assumed".to_owned(), Value::Bool(true));
    inputs.insert("cores_per_worker".to_owned(), cost(costs.cores, 2));
    inputs.insert("ram_per_worker_gb".to_owned(), cost(costs.ram_gb, 4));
    inputs.insert("disk_per_worker_gb".to_owned(), cost(costs.disk_gb, 10));
    inputs.insert("cores".to_owned(), opt(mach.map(|m| m.cores)));
    inputs.insert("ram_gb".to_owned(), float(mach.and_then(|m| m.ram_gb)));
    inputs.insert(
        "disk_free_gb".to_owned(),
        float(mach.and_then(|m| m.disk_free_gb)),
    );
    inputs.insert(
        "disk_path".to_owned(),
        mach.map_or(Value::Null, |m| Value::from(m.disk_path.as_str())),
    );
    inputs.insert(
        "wsl".to_owned(),
        mach.map_or(Value::Null, |m| Value::Bool(m.wsl)),
    );
    inputs
}

/// The width of a phase (`width.width`): items, preference and, for a build phase, the machine.
///
/// Costs that are not finite and positive, a missing item count, an unreadable
/// plan and a bad preference answer `ok: false` with an `error`.
pub(crate) fn width(
    root: &Path,
    kind: Kind,
    items: Option<i64>,
    plan: Option<&str>,
    preference: Option<&str>,
    machine_info: Option<&Machine>,
    costs: Costs,
) -> Map<String, Value> {
    let kind_name = match kind {
        Kind::Build => "build",
        Kind::Free => "free",
    };
    let [core_cost, ram_cost, disk_cost] = [
        costs.cores.unwrap_or(2.0),
        costs.ram_gb.unwrap_or(4.0),
        costs.disk_gb.unwrap_or(10.0),
    ];
    if ![core_cost, ram_cost, disk_cost]
        .iter()
        .all(|c| c.is_finite() && *c > 0.0)
    {
        return fail("per-worker costs must be finite and positive");
    }
    let (items, items_source) = match read_items(root, items, plan, kind_name) {
        Ok(read) => read,
        Err(res) => return res,
    };
    let pref = match read_preference(root, preference) {
        Ok(pref) => pref,
        Err(res) => return res,
    };
    let items_n = u64::try_from(items).unwrap_or(0);
    let mach =
        matches!(kind, Kind::Build).then(|| machine_info.cloned().unwrap_or_else(|| machine(root)));
    let m = mach.as_ref();
    let machine_bounds = [
        (
            "cores",
            m.and_then(|m| bound(Some(to_f64(m.cores)), core_cost)),
        ),
        ("ram", m.and_then(|m| bound(m.ram_gb, ram_cost))),
        ("disk", m.and_then(|m| bound(m.disk_free_gb, disk_cost))),
    ];
    let named = [("items", Some(items_n)), ("preference", pref.bound)]
        .into_iter()
        .chain(machine_bounds)
        .chain(costs.share.map(|n| ("share", Some(n))))
        .collect::<Vec<_>>();
    let unknown: Vec<Value> = machine_bounds
        .iter()
        .filter(|(_, b)| m.is_some() && b.is_none())
        .map(|(n, _)| Value::from(*n))
        .collect();
    let w = if items_n == 0 {
        0
    } else {
        named
            .iter()
            .filter_map(|(_, b)| *b)
            .min()
            .unwrap_or(1)
            .max(1)
    };
    let inputs = inputs_json((items, items_source), &pref, costs, m);
    let mut bounds = Map::new();
    for (name, b) in &named {
        bounds.insert((*name).to_owned(), opt(*b));
    }
    let bound_by: Vec<Value> = named
        .iter()
        .filter(|(_, b)| *b == Some(w))
        .map(|(n, _)| Value::from(*n))
        .collect();
    let mut res = Map::new();
    res.insert("ok".to_owned(), Value::Bool(true));
    res.insert("command".to_owned(), Value::from("width"));
    res.insert("kind".to_owned(), Value::from(kind_name));
    res.insert("width".to_owned(), Value::from(w));
    res.insert("inputs".to_owned(), Value::Object(inputs));
    res.insert("bounds".to_owned(), Value::Object(bounds));
    res.insert("bound_by".to_owned(), Value::Array(bound_by));
    res.insert("unknown".to_owned(), Value::Array(unknown));
    res
}

/// The text lines of a width answer (`format_width`).
fn format_width(res: &Map<String, Value>) -> Vec<String> {
    if res.get("ok") != Some(&Value::Bool(true)) {
        return vec![format!("width: {}", res["error"].as_str().unwrap_or(""))];
    }
    let names = |key: &str| -> Vec<&str> {
        res[key]
            .as_array()
            .map_or_else(Vec::new, |a| a.iter().filter_map(Value::as_str).collect())
    };
    let bounds: Vec<String> = res["bounds"].as_object().map_or_else(Vec::new, |m| {
        m.iter()
            .map(|(k, v)| {
                format!(
                    "{k} {}",
                    v.as_u64().map_or_else(|| "-".to_owned(), |n| n.to_string())
                )
            })
            .collect()
    });
    let by = names("bound_by").join(", ");
    let mut out = vec![
        format!(
            "width: {} ({})",
            res["width"],
            res["kind"].as_str().unwrap_or("")
        ),
        format!("  bounds: {}", bounds.join(", ")),
        format!("  bound by: {}", if by.is_empty() { "-" } else { &by }),
    ];
    let unknown = names("unknown");
    if !unknown.is_empty() {
        out.push(format!("  unknown (dropped): {}", unknown.join(", ")));
    }
    out
}

/// Runs `hex width`.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    let res = match args.preference.as_deref() {
        Some(p) if p != "auto" && (p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) => {
            fail("--preference must be 'auto' or an integer >= 1")
        }
        _ => width(
            ctx.root(),
            args.kind,
            args.items,
            args.plan.as_deref(),
            args.preference.as_deref(),
            None,
            Costs {
                cores: args.cores_per_worker,
                ram_gb: args.ram_per_worker_gb,
                disk_gb: args.disk_per_worker_gb,
                share: args.share,
            },
        ),
    };
    let code = if res.get("ok") == Some(&Value::Bool(true)) {
        0
    } else {
        2
    };
    let lines = format_width(&res);
    Outcome::envelope_with(res, lines, code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed() -> Machine {
        Machine {
            cores: 8,
            ram_gb: Some(16.0),
            disk_free_gb: Some(100.0),
            disk_path: "/".into(),
            wsl: false,
        }
    }

    #[test]
    fn cpu_list_counts_ranges_and_singles() {
        assert_eq!(count_cpu_list("0-3,8,10-11\n"), Some(7));
        assert_eq!(count_cpu_list("5"), Some(1));
        assert_eq!(count_cpu_list("0-0"), Some(1));
        assert_eq!(count_cpu_list(" 0-15"), Some(16));
        assert_eq!(count_cpu_list(""), None);
        assert_eq!(count_cpu_list("3-1"), None);
        assert_eq!(count_cpu_list("a-b"), None);
    }

    #[test]
    fn machine_bounds_take_the_minimum() {
        let res = width(
            Path::new("/nonexistent-hex-selftest"),
            Kind::Build,
            Some(9),
            None,
            Some("auto"),
            Some(&fixed()),
            Costs::default(),
        );
        assert_eq!(res["width"], 4);
        assert_eq!(res["bound_by"], serde_json::json!(["cores", "ram"]));
    }

    #[test]
    fn zero_items_and_bad_costs() {
        let root = Path::new("/nonexistent-hex-selftest");
        let free = width(
            root,
            Kind::Free,
            Some(0),
            None,
            Some("auto"),
            None,
            Costs::default(),
        );
        assert_eq!(free["width"], 0);
        let bad = Costs {
            cores: Some(f64::NAN),
            ..Costs::default()
        };
        let res = width(root, Kind::Free, Some(1), None, Some("auto"), None, bad);
        assert_eq!(res["error"], "per-worker costs must be finite and positive");
    }
}
