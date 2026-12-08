//! P-9: is the command path (`hex hook` through the launch form) under p95 60 ms?

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::Instant;

use serde_json::{Value, json};

use super::live;
use super::p7::now_rfc3339;
use super::result::{
    Cost, Method, Percentiles, ProbeResult, percentile, percentiles, write_result,
};

/// The call count the probe measures.
pub(crate) const CALLS: usize = 1_000;

/// The p95 ceiling of one call, in milliseconds.
pub(crate) const P95_LIMIT_MS: f64 = 60.0;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Observations {
    /// One latency per call, in milliseconds.
    pub(crate) latency_ms: Vec<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decision {
    OcxLaunch,
    /// The direct binary path.
    DirectBinary,
}

impl Decision {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::OcxLaunch => "ocx_launch",
            Self::DirectBinary => "direct_binary",
        }
    }
}

/// `ocx_launch` when at least [`CALLS`] calls were measured and p95 is at most
/// [`P95_LIMIT_MS`]; else `direct_binary`.
pub(crate) fn decide(observations: &Observations) -> Decision {
    decide_from(
        observations.latency_ms.len(),
        percentile(&observations.latency_ms, 95),
    )
}

fn decide_from(calls: usize, p95: Option<f64>) -> Decision {
    let fast = p95.is_some_and(|p95| p95 <= P95_LIMIT_MS);
    if calls >= CALLS && fast {
        Decision::OcxLaunch
    } else {
        Decision::DirectBinary
    }
}

/// The package the probe pushes: `<registry>/hexprobe/probe-server:0.0.1`.
const IDENTIFIER: &str = "hexprobe/probe-server:0.0.1";
/// The platform the package is published for: the probe binary links glibc.
const PLATFORM: &str = "linux/amd64+libc.glibc";
const BUNDLE_METADATA: &str = r#"{"type":"bundle","version":1,"env":[{"key":"PATH","type":"path","required":true,"value":"${installPath}/bin","visibility":"public"}]}"#;
/// What a hook sends on stdin; the endpoint answers `{}` to any body.
const PAYLOAD: &[u8] = br#"{"hook_event_name":"PreToolUse","tool_name":"Bash","session_id":"p9"}"#;
/// Appended to the notes when the load average exceeds the core count.
const CAVEAT: &str = " The load average exceeded the core count, so the latencies measure CPU contention, not the path: rerun on an idle machine before trusting the decision.";
/// Calls made before the measured ones, so the page cache is warm.
const WARMUP: usize = 20;
/// Set to `1` to measure by composition: no docker, no local registry.
const COMPOSITION_VAR: &str = "HEX_PROBE_P9_COMPOSITION";
/// The public package the composition mode launches.
const PUBLIC_PACKAGE_DEFAULT: &str = "ocx.sh/astral-sh/uv:latest";

/// The C-001 platform form: `linux-x86_64`, `macos-aarch64`, `windows-x86_64`.
fn result_platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Per-call totals by composition: each percentile of the two samples added.
/// A pairwise sum of the samples is not a valid p95, so the sum is of the
/// percentiles, which bounds the path's percentile from above.
fn compose(ocx_ms: &[f64], hook_ms: &[f64]) -> Option<Percentiles> {
    let (a, b) = (percentiles(ocx_ms)?, percentiles(hook_ms)?);
    Some(Percentiles {
        p50: a.p50 + b.p50,
        p95: a.p95 + b.p95,
        p99: a.p99 + b.p99,
    })
}

/// The first number of `/proc/loadavg` (the 1-minute average).
fn parse_loadavg(text: &str) -> Option<f64> {
    text.split_whitespace().next()?.parse().ok()
}

fn load_avg() -> f64 {
    fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|text| parse_loadavg(&text))
        .unwrap_or(f64::NAN)
}

/// `registry:2` through the kit script; dropping it stops the container.
struct Registry {
    script: PathBuf,
    name: String,
}

impl Registry {
    fn start(name: String) -> (Self, String) {
        let script = live::project::kit_dir().join("registry.sh");
        let out = Command::new("bash")
            .arg(&script)
            .args(["start", &name])
            .output()
            .unwrap_or_else(|e| panic!("cannot run registry.sh: {e}"));
        // The guard exists before the answer is checked, so a bad answer still stops it.
        let guard = Self { script, name };
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let port = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        (guard, port)
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        drop(
            Command::new("bash")
                .arg(&self.script)
                .args(["stop", &self.name])
                .output(),
        );
    }
}

/// The `http` role; dropping it kills the process.
struct Endpoint(Child);

impl Drop for Endpoint {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

/// An ocx command in the probe's own home; a failure panics with ocx's words.
fn ocx(env: &[(&str, String)], args: &[&str]) -> Output {
    let out = Command::new("ocx")
        .args(args)
        .envs(env.iter().map(|(k, v)| (*k, v)))
        .output()
        .unwrap_or_else(|e| panic!("cannot run ocx: {e}"));
    assert!(
        out.status.success(),
        "ocx {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

/// One call of `program args`, feeding `stdin`; its wall time in milliseconds.
/// `expect` is the exact stdout the call must produce, when it has one.
fn timed(
    program: &Path,
    args: &[&str],
    env: &[(&str, String)],
    stdin: &[u8],
    expect: Option<&[u8]>,
) -> f64 {
    let started = Instant::now();
    let mut child = Command::new(program)
        .args(args)
        .envs(env.iter().map(|(k, v)| (*k, v)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("cannot run {}: {e}", program.display()));
    child
        .stdin
        .take()
        .map(|mut pipe| pipe.write_all(stdin))
        .transpose()
        .unwrap_or_else(|e| panic!("cannot feed the call: {e}"));
    let out = child
        .wait_with_output()
        .unwrap_or_else(|e| panic!("call wait: {e}"));
    let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
    assert!(
        out.status.success() && expect.is_none_or(|want| out.stdout == want),
        "the call did not succeed: exit {:?}, stdout {:?}, stderr {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    elapsed
}

/// One hook call through the launch form.
fn timed_call(env: &[(&str, String)], port_file: &Path) -> f64 {
    let port_file = port_file.to_string_lossy().into_owned();
    timed(
        Path::new("ocx"),
        &[
            "--offline",
            "package",
            "exec",
            IDENTIFIER,
            "--",
            "probe-server",
            "hook",
            "--port-file",
            &port_file,
        ],
        env,
        PAYLOAD,
        Some(b"{}"),
    )
}

fn client_version() -> String {
    Command::new("claude")
        .arg("--version")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|text| text.split_whitespace().next().map(str::to_owned))
        .unwrap_or_else(|| "unknown".to_owned())
}

/// What one run measured: a per-call sample, or composed percentiles.
struct Measured {
    calls: usize,
    p: Option<Percentiles>,
    observations: Value,
    method: Method,
    estimate: bool,
    what: String,
}

fn percentile_json(p: Option<Percentiles>) -> Value {
    json!({ "p50": p.map(|p| p.p50), "p95": p.map(|p| p.p95), "p99": p.map(|p| p.p99) })
}

fn local_measured(latency_ms: &[f64], load_before: f64, load_after: f64) -> Measured {
    let p = percentiles(latency_ms);
    Measured {
        calls: latency_ms.len(),
        p,
        observations: json!({
            "calls": latency_ms.len(),
            "latency_ms": percentile_json(p),
            "path": "local_package",
            "load_avg_1m_before": load_before,
            "load_avg_1m_after": load_after,
        }),
        method: Method::Offline,
        estimate: false,
        what: format!(
            "ocx 0.6.8 `--offline package exec` of the probe-server package pushed to a local plain-HTTP registry:2 \
             (OCX_INSECURE_REGISTRIES), one online resolve first, {WARMUP} warm-up calls, then {CALLS} calls against a running http role."
        ),
    }
}

fn composed_measured(
    ocx_ms: &[f64],
    hook_ms: &[f64],
    load_before: f64,
    load_after: f64,
) -> Measured {
    let p = compose(ocx_ms, hook_ms);
    Measured {
        calls: ocx_ms.len().min(hook_ms.len()),
        p,
        observations: json!({
            "calls": ocx_ms.len().min(hook_ms.len()),
            "latency_ms": percentile_json(p),
            "ocx_exec_ms": percentile_json(percentiles(ocx_ms)),
            "hook_ms": percentile_json(percentiles(hook_ms)),
            "path": "composition",
            "load_avg_1m_before": load_before,
            "load_avg_1m_after": load_after,
        }),
        method: Method::Composition,
        estimate: true,
        what: format!(
            "Composition estimate: {WARMUP} warm-up calls, then {CALLS} calls each of `ocx --offline package exec <public package> -- uv --version` \
             and of the probe-server hook role run directly against a running http role. Each composed percentile is p(ocx) + p(hook): \
             a pairwise sum of the samples is not a valid p95."
        ),
    }
}

fn write_report(started: Instant, m: Measured, load_before: f64, load_after: f64) {
    let decision = decide_from(m.calls, m.p.map(|p| p.p95));
    let cores = std::thread::available_parallelism().map_or(1.0, |n| {
        f64::from(u32::try_from(n.get()).unwrap_or(u32::MAX))
    });
    let busy = load_before.max(load_after) > cores;
    let caveat = if busy { CAVEAT } else { "" };
    let notes = format!(
        "{} p50/p95/p99 {:.1}/{:.1}/{:.1} ms; 1-minute load average {load_before:.2} before, {load_after:.2} after \
         (NaN where the platform has no /proc/loadavg).{caveat}",
        m.what,
        m.p.map_or(f64::NAN, |p| p.p50),
        m.p.map_or(f64::NAN, |p| p.p95),
        m.p.map_or(f64::NAN, |p| p.p99),
    );
    let result = ProbeResult {
        schema_version: 1,
        probe: "P-9".to_owned(),
        question: "Is the command path (hex hook through the ocx launch form) under p95 60 ms over 1,000 warm calls?".to_owned(),
        client: "claude-code".to_owned(),
        client_version: client_version(),
        platform: result_platform(),
        run_at: now_rfc3339(),
        method: m.method,
        runs: u32::try_from(CALLS).unwrap_or(u32::MAX),
        observations: m.observations,
        pass: decision == Decision::OcxLaunch,
        decision: decision.as_str().to_owned(),
        estimate: m.estimate,
        unverified_platforms: ["linux", "macos", "windows"]
            .into_iter()
            .filter(|os| *os != std::env::consts::OS)
            .map(str::to_owned)
            .collect(),
        cost: Cost { sessions: 0, usd_cap: 0.0, wall_s: started.elapsed().as_secs() },
        notes,
    };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/probes/results");
    fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("results dir: {e}"));
    write_result(&dir, &result).unwrap_or_else(|e| panic!("{e}"));
}

/// Composition mode: the public package through `ocx`, the hook role directly.
fn run_composition(started: Instant, probe_bin: &Path, root: &Path) {
    let package =
        std::env::var("OCX_PUBLIC_PACKAGE").unwrap_or_else(|_| PUBLIC_PACKAGE_DEFAULT.to_owned());
    let ocx_args = [
        "--offline",
        "package",
        "exec",
        package.as_str(),
        "--",
        "uv",
        "--version",
    ];
    let port_file = root.join("port");
    let port_arg = port_file.to_string_lossy().into_owned();
    let endpoint = Endpoint(
        Command::new(probe_bin)
            .args(["http", "--port-file", &port_arg])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|e| panic!("cannot start the http role: {e}")),
    );
    let ocx_call = || timed(Path::new("ocx"), &ocx_args, &[], b"", None);
    let hook_call = || {
        timed(
            probe_bin,
            &["hook", "--port-file", &port_arg],
            &[],
            PAYLOAD,
            Some(b"{}"),
        )
    };
    for _ in 0..WARMUP {
        ocx_call();
        hook_call();
    }
    let load_before = load_avg();
    let ocx_ms: Vec<f64> = (0..CALLS).map(|_| ocx_call()).collect();
    let hook_ms: Vec<f64> = (0..CALLS).map(|_| hook_call()).collect();
    let load_after = load_avg();
    drop(endpoint);
    let measured = composed_measured(&ocx_ms, &hook_ms, load_before, load_after);
    write_report(started, measured, load_before, load_after);
}

#[test]
#[ignore = "probe: needs HEX_PROBE_LIVE=1 and HEX_PROBE_SCRATCH"]
fn run() {
    let started = Instant::now();
    let scratch = live::require_opt_in();
    let composition = std::env::var(COMPOSITION_VAR).is_ok_and(|v| v == "1");
    let tools: &[&str] = if composition {
        &["ocx"]
    } else {
        &["docker", "ocx"]
    };
    live::project::require_tools(tools).unwrap_or_else(|e| panic!("{e}"));
    let probe_bin = live::project::probe_server_bin().unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(&scratch).unwrap_or_else(|e| panic!("scratch: {e}"));
    let work = tempfile::TempDir::new_in(&scratch).unwrap_or_else(|e| panic!("work dir: {e}"));
    let root = work.path();
    if composition {
        run_composition(started, &probe_bin, root);
        return;
    }

    let (registry, port) = Registry::start(format!("hex-probe-p9-{}", std::process::id()));
    let host = format!("127.0.0.1:{port}");
    let env = [
        ("OCX_HOME", root.join("home").to_string_lossy().into_owned()),
        ("OCX_NO_CONFIG", "1".to_owned()),
        ("OCX_NO_PROJECT", "1".to_owned()),
        ("OCX_INSECURE_REGISTRIES", host.clone()),
        ("OCX_DEFAULT_REGISTRY", host),
    ];

    // Package the probe binary, push it to the local plain-HTTP registry, resolve it once online.
    let content = root.join("pkg");
    fs::create_dir_all(content.join("bin")).unwrap_or_else(|e| panic!("package dir: {e}"));
    fs::copy(&probe_bin, content.join("bin/probe-server")).unwrap_or_else(|e| panic!("copy: {e}"));
    let (metadata, bundle) = (root.join("metadata.json"), root.join("probe.tar.gz"));
    fs::write(&metadata, BUNDLE_METADATA).unwrap_or_else(|e| panic!("metadata: {e}"));
    let path = |p: &Path| p.to_string_lossy().into_owned();
    ocx(
        &env,
        &[
            "package",
            "create",
            "-m",
            &path(&metadata),
            "-p",
            PLATFORM,
            "-i",
            IDENTIFIER,
            "-o",
            &path(&bundle),
            "-f",
            &path(&content),
        ],
    );
    ocx(
        &env,
        &[
            "package",
            "push",
            "-p",
            PLATFORM,
            "-i",
            IDENTIFIER,
            "-m",
            &path(&root.join("probe-metadata.json")),
            &path(&bundle),
        ],
    );
    ocx(&env, &["index", "update", "hexprobe/probe-server"]);
    ocx(&env, &["package", "install", IDENTIFIER]);

    let port_file = root.join("port");
    let endpoint = Endpoint(
        Command::new(&probe_bin)
            .args(["http", "--port-file", &path(&port_file)])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|e| panic!("cannot start the http role: {e}")),
    );
    for _ in 0..WARMUP {
        timed_call(&env, &port_file);
    }

    let load_before = load_avg();
    let latency_ms: Vec<f64> = (0..CALLS).map(|_| timed_call(&env, &port_file)).collect();
    let load_after = load_avg();
    drop(endpoint);
    drop(registry);

    let measured = local_measured(&latency_ms, load_before, load_after);
    write_report(started, measured, load_before, load_after);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loadavg_is_the_first_field() {
        assert_eq!(parse_loadavg("8.47 13.97 24.01 3/900 1234\n"), Some(8.47));
        assert_eq!(parse_loadavg(""), None);
    }

    #[test]
    fn composition_adds_percentiles_not_pairs() {
        let ocx: Vec<f64> = (1..=100).map(f64::from).collect();
        let hook: Vec<f64> = (1..=100).rev().map(|v| f64::from(v) / 10.0).collect();
        let p = compose(&ocx, &hook).expect("samples are not empty");
        assert!((p.p50 - 55.0).abs() < 1e-9);
        assert!((p.p95 - 104.5).abs() < 1e-9);
        assert!((p.p99 - 108.9).abs() < 1e-9);
        assert_eq!(compose(&[], &hook), None);
    }

    #[test]
    fn platform_has_the_c001_shape() {
        let platform = result_platform();
        assert!(
            ["linux-", "macos-", "windows-"]
                .iter()
                .any(|os| platform.starts_with(os)),
            "{platform}"
        );
        assert!(
            platform.ends_with("x86_64") || platform.ends_with("aarch64"),
            "{platform}"
        );
    }

    #[test]
    fn decide_needs_all_calls_and_a_fast_p95() {
        let fast = Observations {
            latency_ms: vec![10.0; CALLS],
        };
        assert_eq!(decide(&fast), Decision::OcxLaunch);
        let slow = Observations {
            latency_ms: vec![61.0; CALLS],
        };
        assert_eq!(decide(&slow), Decision::DirectBinary);
        let few = Observations {
            latency_ms: vec![1.0; CALLS - 1],
        };
        assert_eq!(decide(&few), Decision::DirectBinary);
    }
}
