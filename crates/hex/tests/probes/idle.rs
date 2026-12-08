//! P-1 to P-4: which rung wakes an idle session, and the assembly of `idle-probe.json`.

use super::result::percentile;

/// The p95 wake-latency ceiling, in milliseconds.
pub(crate) const P95_LIMIT_MS: f64 = 5_000.0;

/// Runs a wake probe of P-1 and P-2 needs at each idle length.
pub(crate) const RUNS_PER_LENGTH: u32 = 5;

/// Runs P-3 and P-4 need.
pub(crate) const RUNS_PER_SOCKET_OR_CHANNEL: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decision {
    Pass,
    Fail,
}

impl Decision {
    pub(crate) fn passed(self) -> bool {
        self == Self::Pass
    }
}

/// The runs at one idle length.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct IdleLength {
    pub(crate) idle_s: u32,
    pub(crate) runs: u32,
    pub(crate) wakes: u32,
    /// Post-to-turn-start latency of each wake, in milliseconds.
    pub(crate) latency_ms: Vec<f64>,
    /// The marker's count in each woken turn.
    pub(crate) marker_counts: Vec<u32>,
    /// P-2 only: per run, the wait call was re-made without a prompt.
    pub(crate) rearmed: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct P1Observations {
    /// The 30 s and 300 s lengths.
    pub(crate) lengths: Vec<IdleLength>,
    /// Exit code of the waiter run with `idle_wait_s = 60` and no spool file.
    pub(crate) timeout_exit_code: Option<i32>,
    pub(crate) timeout_turn_started: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct P2Observations {
    /// The 30 s and 300 s lengths.
    pub(crate) lengths: Vec<IdleLength>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WakeObservations {
    /// The flag or socket exists on this client.
    pub(crate) available: bool,
    pub(crate) runs: u32,
    pub(crate) wakes: u32,
}

/// P-1 passes when 5 of 5 runs wake at both 30 s and 300 s, the pooled wake
/// p95 is at most [`P95_LIMIT_MS`], every woken turn holds the marker once,
/// and the 60 s waiter exits 0 with no turn started.
pub(crate) fn decide_p1(observations: &P1Observations) -> Decision {
    let markers_once = observations.lengths.iter().all(|l| {
        l.marker_counts.len() == l.wakes as usize && l.marker_counts.iter().all(|&n| n == 1)
    });
    let timeout_quiet =
        observations.timeout_exit_code == Some(0) && !observations.timeout_turn_started;
    verdict(wakes_at_both_lengths(&observations.lengths, |_| true) && markers_once && timeout_quiet)
}

/// P-2 passes when 5 of 5 runs at both lengths wake and re-arm, and the
/// pooled wake p95 is at most [`P95_LIMIT_MS`].
pub(crate) fn decide_p2(observations: &P2Observations) -> Decision {
    verdict(wakes_at_both_lengths(&observations.lengths, |l| {
        l.rearmed.len() == l.wakes as usize && l.rearmed.iter().all(|&rearmed| rearmed)
    }))
}

/// P-3 and P-4 pass when the flag or socket exists and 3 of 3 runs wake.
pub(crate) fn decide_wakes(observations: &WakeObservations) -> Decision {
    verdict(
        observations.available
            && observations.runs >= RUNS_PER_SOCKET_OR_CHANNEL
            && observations.wakes == observations.runs,
    )
}

fn verdict(pass: bool) -> Decision {
    if pass { Decision::Pass } else { Decision::Fail }
}

/// Both idle lengths ran [`RUNS_PER_LENGTH`] times with every run waking,
/// `extra` holds for each, and the pooled wake p95 is within [`P95_LIMIT_MS`].
fn wakes_at_both_lengths(lengths: &[IdleLength], extra: impl Fn(&IdleLength) -> bool) -> bool {
    let at = |idle_s: u32| lengths.iter().find(|l| l.idle_s == idle_s);
    let full = |l: &IdleLength| l.runs >= RUNS_PER_LENGTH && l.wakes == l.runs && extra(l);
    let pooled: Vec<f64> = lengths
        .iter()
        .flat_map(|l| l.latency_ms.iter().copied())
        .collect();
    at(30).is_some_and(full)
        && at(300).is_some_and(full)
        && percentile(&pooled, 95).is_some_and(|p95| p95 <= P95_LIMIT_MS)
}

#[cfg(test)]
mod p1_live {
    //! The P-1 driver: `claude` in tmux with the kit's `Stop` `asyncRewake`
    //! entry; stages write evidence files, `finish` builds `results/p-1.json`.

    use std::fs;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use serde_json::{Value, json};

    use super::{IdleLength, P1Observations, P95_LIMIT_MS, decide_p1};
    use crate::live;
    use crate::live::project::{Project, Spec, probe_server_bin, require_tools};
    use crate::live::tmux::{TmuxError, TmuxRun, TmuxSession, default_screens_dir};
    use crate::result::{Cost, Method, ProbeResult, SCHEMA_VERSION, percentiles, write_result};

    const WALL: Duration = Duration::from_secs(600);
    const PROMPT: &str = "Reply with the single word ready and nothing else.";
    const FIRST_TURN_WAIT: Duration = Duration::from_secs(120);
    const WAKE_WAIT: Duration = Duration::from_secs(90);
    const SETTLE_WAIT: Duration = Duration::from_secs(60);
    /// The waiter outlives the idle hold by this much, so only the spool file ends it.
    const WAITER_HEADROOM_S: u32 = 120;
    const TIMEOUT_WAITER_S: u32 = 60;
    const TIMEOUT_HOLD_S: u64 = 80;
    const RUNS: u32 = 5;

    pub(super) fn now_ms() -> u64 {
        let since = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
    }

    /// Milliseconds as `f64`, through `Duration` so no lossy `as` cast is needed.
    pub(super) fn ms_f64(ms: u64) -> f64 {
        Duration::from_millis(ms).as_secs_f64() * 1_000.0
    }

    /// The 1-minute load average.
    pub(super) fn load_1m() -> f64 {
        fs::read_to_string("/proc/loadavg")
            .ok()
            .and_then(|text| text.split_whitespace().next()?.parse().ok())
            .unwrap_or(f64::NAN)
    }

    pub(super) fn lines_json(text: &str) -> Vec<Value> {
        text.lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    pub(super) fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap_or_default()
    }

    /// `(event, receive time)` of each `record` line, in log order.
    pub(super) fn record_events(project: &Project) -> Vec<(String, u64)> {
        lines_json(&read(&project.record_log()))
            .iter()
            .filter_map(|line| {
                let event = line.pointer("/input/native_event")?.as_str()?.to_owned();
                Some((event, line.get("recv_unix_ms")?.as_u64()?))
            })
            .collect()
    }

    pub(super) fn count(project: &Project, event: &str) -> usize {
        record_events(project)
            .iter()
            .filter(|(name, _)| name == event)
            .count()
    }

    fn last_ms(project: &Project, event: &str) -> Option<u64> {
        record_events(project)
            .iter()
            .rev()
            .find(|(name, _)| name == event)
            .map(|(_, at)| *at)
    }

    /// Unix milliseconds of `YYYY-MM-DDTHH:MM:SS[.fff]Z`.
    pub(super) fn parse_iso_ms(text: &str) -> Option<u64> {
        let at: jiff::Timestamp = text.parse().ok()?;
        u64::try_from(at.as_millisecond()).ok()
    }

    /// What the transcript shows of one marker.
    #[derive(Debug, Default, PartialEq)]
    pub(super) struct MarkerHit {
        /// Time of the first line that holds the marker.
        pub(super) first_ms: Option<u64>,
        /// Time of the first assistant line after it.
        pub(super) assistant_ms: Option<u64>,
        /// Delivered input blocks: the marker as the body line of the console frame.
        pub(super) body_count: u32,
        /// Every occurrence of the marker in any string.
        pub(super) raw_count: u32,
    }

    fn strings<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
        match value {
            Value::String(text) => out.push(text),
            Value::Array(items) => items.iter().for_each(|item| strings(item, out)),
            Value::Object(map) => map.values().for_each(|item| strings(item, out)),
            _ => {}
        }
    }

    pub(super) fn analyze(transcript: &str, marker: &str) -> Option<MarkerHit> {
        let body = format!("\n{marker}\nh-");
        let mut hit = MarkerHit::default();
        let mut found = false;
        for line in lines_json(transcript) {
            let mut texts = Vec::new();
            strings(&line, &mut texts);
            let raw: usize = texts.iter().map(|t| t.matches(marker).count()).sum();
            let bodies: usize = texts.iter().map(|t| t.matches(&body).count()).sum();
            let at = line
                .get("timestamp")
                .and_then(Value::as_str)
                .and_then(parse_iso_ms);
            if raw > 0 && !found {
                found = true;
                hit.first_ms = at;
            } else if found
                && hit.assistant_ms.is_none()
                && line.get("type").and_then(Value::as_str) == Some("assistant")
            {
                hit.assistant_ms = at;
            }
            hit.raw_count += u32::try_from(raw).unwrap_or(u32::MAX);
            hit.body_count += u32::try_from(bodies).unwrap_or(u32::MAX);
        }
        found.then_some(hit)
    }

    /// The session transcript: the project's slug directory, else any sibling holding the id.
    pub(super) fn transcript_path(project: &Project, session_id: &str) -> Option<PathBuf> {
        let root = PathBuf::from(std::env::var_os("HOME")?).join(".claude/projects");
        let name = format!("{session_id}.jsonl");
        let dir = fs::canonicalize(project.dir()).unwrap_or_else(|_| project.dir());
        let slug: String = dir
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let direct = root.join(slug).join(&name);
        if direct.is_file() {
            return Some(direct);
        }
        fs::read_dir(&root)
            .ok()?
            .flatten()
            .map(|entry| entry.path().join(&name))
            .find(|file| file.is_file())
    }

    pub(super) fn nonce() -> String {
        crate::live::tmux::new_session_id()
            .replace('-', "")
            .chars()
            .take(12)
            .collect()
    }

    /// Polls the pane until `pred` holds or `limit` passes; true when it held.
    pub(super) fn wait_for(
        session: &mut TmuxSession,
        what: &str,
        limit: Duration,
        mut pred: impl FnMut() -> bool,
    ) -> Result<bool, TmuxError> {
        let started = Instant::now();
        let mut held = false;
        session.wait_until(what, |_| {
            held = pred();
            held || started.elapsed() >= limit
        })?;
        Ok(held)
    }

    pub(super) fn clear_spool(project: &Project) {
        for entry in fs::read_dir(project.spool_dir())
            .into_iter()
            .flatten()
            .flatten()
        {
            if !entry.file_name().to_string_lossy().starts_with('.') {
                drop(fs::remove_file(entry.path()));
            }
        }
    }

    fn waiter_pattern(project: &Project) -> String {
        format!("idle-wait --spool {}", project.spool_dir().display())
    }

    fn waiter_alive(project: &Project) -> bool {
        Command::new("pgrep")
            .args(["-f", &waiter_pattern(project)])
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    fn kill_waiters(project: &Project) {
        drop(
            Command::new("pkill")
                .args(["-f", &waiter_pattern(project)])
                .status(),
        );
    }

    fn start(project: &Project) -> Result<(TmuxSession, String), String> {
        let mut run = TmuxRun::new(&["Bash(true)"], WALL);
        run.model = Some("sonnet".to_owned());
        let id = run.session_id.clone();
        run.start(project, "p1", &default_screens_dir())
            .map(|session| (session, id))
            .map_err(|error| format!("start: {error}"))
    }

    /// One prompt, then the first `Stop`; returns that `Stop`'s receive time.
    fn first_turn(project: &Project, session: &mut TmuxSession) -> Result<u64, String> {
        let before = count(project, "Stop");
        session
            .send_prompt(PROMPT)
            .map_err(|error| format!("prompt: {error}"))?;
        let seen = wait_for(session, "the first Stop", FIRST_TURN_WAIT, || {
            count(project, "Stop") > before
        })
        .map_err(|error| format!("first turn: {error}"))?;
        last_ms(project, "Stop")
            .filter(|_| seen)
            .ok_or_else(|| "the first turn sent no Stop".to_owned())
    }

    #[derive(Debug, Default)]
    struct RunObs {
        woke: bool,
        latency_ms: Option<f64>,
        latency_assistant_ms: Option<f64>,
        latency_record_ms: Option<f64>,
        marker_count: Option<u32>,
        raw_count: Option<u32>,
        load_1m: Option<f64>,
        wall_s: u64,
        notes: Vec<String>,
    }

    fn run_once(project: &Project, hold_s: u32) -> RunObs {
        let started = Instant::now();
        let mut obs = RunObs::default();
        clear_spool(project);
        let outcome = wake_run(project, hold_s, &mut obs);
        // Evidence for a run that did not wake; target/probes is never committed.
        if !obs.woke {
            keep_logs(project);
        }
        if let Err(note) = outcome {
            obs.notes.push(note);
        }
        kill_waiters(project);
        clear_spool(project);
        obs.wall_s = started.elapsed().as_secs();
        obs
    }

    fn keep_logs(project: &Project) {
        let dir = evidence_dir().join("failed");
        drop(fs::create_dir_all(&dir));
        for (from, name) in [
            (project.record_log(), "record.jsonl"),
            (project.server_log(), "server.jsonl"),
            (project.debug_log(), "debug.log"),
        ] {
            drop(fs::copy(from, dir.join(name)));
        }
        let spool: Vec<String> = fs::read_dir(project.spool_dir())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        drop(fs::write(dir.join("spool-listing.txt"), spool.join("\n")));
    }

    fn wake_run(project: &Project, hold_s: u32, obs: &mut RunObs) -> Result<(), String> {
        let (mut session, id) = start(project)?;
        let stop_ms = first_turn(project, &mut session)?;
        let target = stop_ms + u64::from(hold_s) * 1_000;
        let limit = Duration::from_secs(u64::from(hold_s) + 60);
        wait_for(&mut session, "the idle hold", limit, || now_ms() >= target)
            .map_err(|error| format!("idle hold: {error}"))?;
        if !waiter_alive(project) {
            obs.notes
                .push("the waiter was gone before the spool file".to_owned());
        }
        let marker = format!("PROBE-MARK-{}", nonce());
        let spool = project.spool_dir();
        let staged = spool.join(".wake.tmp");
        fs::write(&staged, &marker).map_err(|error| format!("spool write: {error}"))?;
        fs::rename(&staged, spool.join("wake-1"))
            .map_err(|error| format!("spool rename: {error}"))?;
        let posted = now_ms();
        obs.load_1m = Some(load_1m());
        let mut path = None;
        let mut hit = None;
        wait_for(&mut session, "the woken turn", WAKE_WAIT, || {
            path = path.take().or_else(|| transcript_path(project, &id));
            hit = path.as_ref().and_then(|file| analyze(&read(file), &marker));
            hit.is_some()
        })
        .map_err(|error| format!("wake: {error}"))?;
        let stops = count(project, "Stop");
        // The woken turn's own Stop closes its context; its absence is noted, not fatal.
        let settled = wait_for(&mut session, "the woken turn's Stop", SETTLE_WAIT, || {
            count(project, "Stop") > stops
        });
        if !settled.is_ok_and(|done| done) {
            obs.notes
                .push("the woken turn sent no Stop in time".to_owned());
        }
        let Some(file) = path else {
            return Err("no transcript file found".to_owned());
        };
        let Some(hit) = analyze(&read(&file), &marker) else {
            drop(fs::create_dir_all(evidence_dir().join("failed")));
            drop(fs::copy(
                &file,
                evidence_dir().join("failed/transcript.jsonl"),
            ));
            return Err("the marker never reached the transcript".to_owned());
        };
        let delta = |at: Option<u64>| at.map(|at| ms_f64(at) - ms_f64(posted));
        obs.woke = true;
        obs.latency_ms = delta(hit.first_ms);
        obs.latency_assistant_ms = delta(hit.assistant_ms);
        obs.latency_record_ms = record_events(project)
            .iter()
            .find(|(event, at)| event == "UserPromptSubmit" && *at >= posted)
            .and_then(|(_, at)| delta(Some(*at)));
        obs.marker_count = Some(hit.body_count);
        obs.raw_count = Some(hit.raw_count);
        Ok(())
    }

    fn evidence_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/probes/p1")
    }

    fn save(name: &str, value: &Value) {
        let dir = evidence_dir();
        fs::create_dir_all(&dir).expect("the evidence directory");
        fs::write(dir.join(name), value.to_string()).expect("the stage file");
    }

    fn setup(scratch: PathBuf, waiter_s: u32) -> Project {
        require_tools(&["claude", "grim", "docker", "tmux"])
            .unwrap_or_else(|missing| panic!("{missing}"));
        let probe_bin = probe_server_bin().unwrap_or_else(|message| panic!("{message}"));
        let mut spec = Spec::new(scratch, probe_bin);
        spec.idle_s = waiter_s;
        let project = Project::build(&spec).expect("the probe project builds");
        assert!(project.report().install_ok(), "the kit did not install");
        project
    }

    /// `runs` wake runs at one idle length; the file is `stage-<name>.json`.
    pub(super) fn wake_stage(scratch: PathBuf, name: &str, hold_s: u32, runs: u32) {
        let started = Instant::now();
        let project = setup(scratch, hold_s + WAITER_HEADROOM_S);
        let observed: Vec<RunObs> = (0..runs).map(|_| run_once(&project, hold_s)).collect();
        let rows: Vec<Value> = observed
            .iter()
            .map(|o| {
                json!({
                    "woke": o.woke, "latency_ms": o.latency_ms,
                    "latency_assistant_ms": o.latency_assistant_ms,
                    "latency_record_ms": o.latency_record_ms,
                    "marker_count": o.marker_count, "raw_count": o.raw_count,
                    "load_1m": o.load_1m, "wall_s": o.wall_s, "notes": o.notes,
                })
            })
            .collect();
        save(
            &format!("stage-{name}.json"),
            &json!({"idle_s": hold_s, "runs": rows, "wall_s": started.elapsed().as_secs()}),
        );
    }

    /// One session with a 60 s waiter and no spool file; plus the waiter alone, for its exit code.
    pub(super) fn timeout_stage(scratch: PathBuf) {
        let started = Instant::now();
        let project = setup(scratch, TIMEOUT_WAITER_S);
        let mut notes = Vec::new();
        let mut exit_code = None;
        let mut exit_after_s = None;
        let mut gone_after_s = None;
        let mut turn_started = false;
        let result = (|| -> Result<(), String> {
            let (mut session, _id) = start(&project)?;
            let stop_ms = first_turn(&project, &mut session)?;
            let prompts = count(&project, "UserPromptSubmit");
            let stops = count(&project, "Stop");
            let alone_spool = project.run_dir().join("spool-alone");
            let mut alone = Command::new(probe_server_bin()?)
                .args(["idle-wait", "--spool"])
                .arg(&alone_spool)
                .args(["--timeout-s", &TIMEOUT_WAITER_S.to_string()])
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|error| format!("waiter: {error}"))?;
            let spawned = Instant::now();
            let target = stop_ms + TIMEOUT_HOLD_S * 1_000;
            let result = wait_for(
                &mut session,
                "the timeout hold",
                Duration::from_secs(TIMEOUT_HOLD_S + 60),
                || {
                    if exit_code.is_none()
                        && let Ok(Some(status)) = alone.try_wait()
                    {
                        exit_code = status.code();
                        exit_after_s = Some(spawned.elapsed().as_secs_f64());
                    }
                    if gone_after_s.is_none() && !waiter_alive(&project) {
                        gone_after_s = Some(
                            Duration::from_millis(now_ms().saturating_sub(stop_ms)).as_secs_f64(),
                        );
                    }
                    now_ms() >= target
                },
            );
            drop(alone.kill());
            drop(alone.wait());
            result.map_err(|error| format!("timeout hold: {error}"))?;
            turn_started =
                count(&project, "UserPromptSubmit") > prompts || count(&project, "Stop") > stops;
            Ok(())
        })();
        if let Err(note) = result {
            notes.push(note);
        }
        kill_waiters(&project);
        save(
            "stage-timeout.json",
            &json!({
                "exit_code": exit_code, "exit_after_s": exit_after_s,
                "session_waiter_gone_after_stop_s": gone_after_s,
                "turn_started": turn_started, "notes": notes,
                "load_1m": load_1m(), "wall_s": started.elapsed().as_secs(),
            }),
        );
    }

    fn client_version() -> String {
        Command::new("claude")
            .arg("--version")
            .output()
            .ok()
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .and_then(|text| text.split_whitespace().next().map(str::to_owned))
            .unwrap_or_default()
    }

    fn stage_file(name: &str) -> Value {
        serde_json::from_str(&read(&evidence_dir().join(format!("stage-{name}.json"))))
            .unwrap_or(Value::Null)
    }

    fn column(rows: &[Value], key: &str) -> Vec<Value> {
        rows.iter()
            .map(|row| row.get(key).cloned().unwrap_or(Value::Null))
            .collect()
    }

    fn length_of(name: &str, idle_s: u32) -> (IdleLength, Value) {
        let stage = stage_file(name);
        let rows: Vec<Value> = stage
            .get("runs")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let woke = |row: &Value| row.get("woke").and_then(Value::as_bool) == Some(true);
        let length = IdleLength {
            idle_s,
            runs: u32::try_from(rows.len()).unwrap_or(0),
            wakes: u32::try_from(rows.iter().filter(|r| woke(r)).count()).unwrap_or(0),
            latency_ms: rows
                .iter()
                .filter(|r| woke(r))
                .filter_map(|r| r.get("latency_ms")?.as_f64())
                .collect(),
            marker_counts: rows
                .iter()
                .filter(|r| woke(r))
                .filter_map(|r| u32::try_from(r.get("marker_count")?.as_u64()?).ok())
                .collect(),
            rearmed: Vec::new(),
        };
        let detail = json!({
            "runs": length.runs, "wakes": length.wakes,
            "latency_ms": length.latency_ms, "marker_counts": length.marker_counts,
            "latency_assistant_ms": column(&rows, "latency_assistant_ms"),
            "latency_record_ms": column(&rows, "latency_record_ms"),
            "raw_marker_counts": column(&rows, "raw_count"),
            "load_1m_at_wake": column(&rows, "load_1m"),
            "wall_s": column(&rows, "wall_s"),
            "run_notes": column(&rows, "notes"),
            "stage_wall_s": stage.get("wall_s"),
        });
        (length, detail)
    }

    pub(super) fn finish() -> PathBuf {
        let (short, short_detail) = length_of("30", 30);
        let (long, long_detail) = length_of("300", 300);
        let timeout = stage_file("timeout");
        let observations = P1Observations {
            lengths: vec![short, long],
            timeout_exit_code: timeout
                .get("exit_code")
                .and_then(Value::as_i64)
                .and_then(|c| i32::try_from(c).ok()),
            timeout_turn_started: timeout.get("turn_started").and_then(Value::as_bool)
                != Some(false),
        };
        let decision = decide_p1(&observations);
        let pooled: Vec<f64> = observations
            .lengths
            .iter()
            .flat_map(|l| l.latency_ms.iter().copied())
            .collect();
        let stats = percentiles(&pooled);
        let wall: u64 = ["30", "300", "timeout"]
            .iter()
            .filter_map(|name| stage_file(name).get("wall_s")?.as_u64())
            .sum();
        let sessions = observations.lengths.iter().map(|l| l.runs).sum::<u32>()
            + u32::from(!timeout.is_null());
        let mut notes = format!(
            "{sessions} interactive sessions (sonnet, 600 s wall cap each, no budget flag in the TUI; spend not visible). Latency is the first transcript line holding the marker minus the unix time just after the spool rename; latency_assistant_ms (first assistant line after it) and latency_record_ms (first UserPromptSubmit record) are alongside. marker_counts count the marker as the console frame's body line; raw_marker_counts count every occurrence. Waiter timeout was idle + {WAITER_HEADROOM_S} s. 1-minute load at each wake: 30 s {:?}, 300 s {:?}. Timeout: standalone waiter exit {:?} after {:?} s, session waiter gone {:?} s after Stop, turn started {}. p95 limit {P95_LIMIT_MS} ms.",
            short_detail["load_1m_at_wake"],
            long_detail["load_1m_at_wake"],
            observations.timeout_exit_code,
            timeout.get("exit_after_s"),
            timeout.get("session_waiter_gone_after_stop_s"),
            observations.timeout_turn_started,
        );
        notes.truncate(notes.floor_char_boundary(1_900));
        let result = ProbeResult {
            schema_version: SCHEMA_VERSION,
            probe: "P-1".to_owned(),
            question: "Does an asyncRewake Stop hook wake an idle interactive session from a spool file within 5 s at 30 s and 300 s idle, with the marker once, and does a 60 s waiter time out quietly?".to_owned(),
            client: "claude-code".to_owned(),
            client_version: client_version(),
            platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            run_at: crate::p7::now_rfc3339(),
            method: Method::Tmux,
            runs: sessions,
            observations: json!({
                "lengths": {"30": short_detail, "300": long_detail},
                "latency_ms": stats.map(|s| json!({"p50": s.p50, "p95": s.p95, "p99": s.p99})),
                "latency_method": "transcript_marker_line_minus_spool_rename",
                "timeout_exit_code": observations.timeout_exit_code,
                "timeout_turn_started": observations.timeout_turn_started,
                "timeout_detail": timeout,
                "grim_hook_direct_run": read(&evidence_dir().join("inspect/hook-run.txt")).lines().filter(|l| l.starts_with("code=") || l.starts_with("stderr=")).collect::<Vec<_>>(),
            }),
            pass: decision.passed(),
            decision: if decision.passed() { "pass" } else { "fail" }.to_owned(),
            estimate: false,
            unverified_platforms: vec!["macos".to_owned(), "windows".to_owned()],
            cost: Cost { sessions, usd_cap: 0.0, wall_s: wall },
            notes,
        };
        let results = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/probes/results");
        fs::create_dir_all(&results).expect("the results directory");
        let written = write_result(&results, &result).expect("the result is written");
        eprintln!(
            "P-1: decision {}, wrote {}",
            result.decision,
            written.display()
        );
        written
    }

    /// `HEX_PROBE_P1_STAGE`: `30`, `300`, `timeout`, `debug` (one 15 s run, not counted),
    /// `finish`; unset runs all three stages, then `finish`.
    pub(super) fn run() {
        let stage = std::env::var("HEX_PROBE_P1_STAGE").ok();
        let stage = stage.as_deref();
        let scratch = live::require_opt_in();
        let all = stage.is_none();
        if all || stage == Some("30") {
            wake_stage(scratch.clone(), "30", 30, RUNS);
        }
        if all || stage == Some("300") {
            wake_stage(scratch.clone(), "300", 300, RUNS);
        }
        if all || stage == Some("timeout") {
            timeout_stage(scratch.clone());
        }
        if all || stage == Some("inspect") {
            let project = setup(scratch.clone(), 60);
            let dir = evidence_dir().join("inspect");
            drop(fs::create_dir_all(&dir));
            drop(fs::copy(
                project.hook_settings(),
                dir.join("settings.local.json"),
            ));
            let settings: Value =
                serde_json::from_str(&read(&project.hook_settings())).unwrap_or(Value::Null);
            let command = settings
                .pointer("/hooks/Stop/0/hooks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .find(|h| h.get("asyncRewake").is_some())
                .and_then(|h| h.get("command")?.as_str().map(str::to_owned))
                .unwrap_or_default();
            drop(fs::write(project.spool_dir().join("w1"), "INSPECT-MARK"));
            let words: Vec<&str> = command.split_whitespace().collect();
            let out = Command::new(words.first().copied().unwrap_or("true"))
                .args(words.iter().skip(1))
                .env_clear()
                .envs(project.claude_env())
                .current_dir(project.dir())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .and_then(|mut child| {
                    if let Some(mut stdin) = child.stdin.take() {
                        drop(stdin.write_all(br#"{"hook_event_name":"Stop","session_id":"inspect","stop_hook_active":false}"#));
                    }
                    child.wait_with_output()
                });
            let report = match out {
                Ok(o) => format!(
                    "code={:?}\nstdout={}\nstderr={}",
                    o.status.code(),
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                ),
                Err(e) => e.to_string(),
            };
            drop(fs::write(dir.join("hook-run.txt"), report));
            let hooks = project.run_dir().join("grim-home/hooks");
            for entry in fs::read_dir(hooks).into_iter().flatten().flatten() {
                drop(fs::copy(entry.path(), dir.join(entry.file_name())));
            }
        }
        if stage == Some("debug") {
            wake_stage(scratch, "debug", 15, 1);
        }
        if all || stage == Some("finish") {
            finish();
        }
    }
}

#[test]
#[ignore = "live probe: needs HEX_PROBE_LIVE=1 and HEX_PROBE_SCRATCH"]
fn p1() {
    p1_live::run();
}

#[cfg(test)]
mod p1_tests {
    use super::p1_live::{analyze, parse_iso_ms};

    #[test]
    fn iso_times_parse_to_unix_ms() {
        assert_eq!(parse_iso_ms("1970-01-01T00:00:01.500Z"), Some(1_500));
        assert_eq!(
            parse_iso_ms("2026-12-05T10:00:00Z"),
            Some(1_796_464_800_000)
        );
        assert_eq!(parse_iso_ms("nonsense"), None);
    }

    #[test]
    fn the_marker_is_counted_as_frame_body_and_raw() {
        let frame = "hex console input id=probe-M-1 kind=comment\n<<<h-ab\nM-1\nh-ab>>>\nack ids=probe-M-1\n";
        let text = [
            serde_json::json!({"type": "user", "timestamp": "2026-12-05T10:00:00.000Z", "message": {"content": "hi"}}),
            serde_json::json!({"type": "user", "timestamp": "2026-12-05T10:01:00.250Z", "message": {"content": frame}}),
            serde_json::json!({"type": "assistant", "timestamp": "2026-12-05T10:01:02.000Z", "message": {"content": [{"type": "text", "text": "ok"}]}}),
        ]
        .map(|line| line.to_string())
        .join("\n");
        let hit = analyze(&text, "M-1").unwrap();
        assert_eq!(hit.body_count, 1);
        assert_eq!(hit.raw_count, 3);
        assert_eq!(hit.first_ms, parse_iso_ms("2026-12-05T10:01:00.250Z"));
        assert_eq!(hit.assistant_ms, parse_iso_ms("2026-12-05T10:01:02.000Z"));
        assert_eq!(analyze(&text, "ABSENT"), None);
    }
}

#[cfg(test)]
mod p2_live {
    //! The P-2 driver: `claude` in tmux told to call the `probe_wait` MCP tool
    //! and to call it again after each return; a spool file ends the call.

    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use super::p1_live::{
        clear_spool, lines_json, load_1m, ms_f64, nonce, now_ms, parse_iso_ms, read,
        transcript_path, wait_for,
    };
    use super::{IdleLength, P2Observations, P95_LIMIT_MS, decide_p2};
    use crate::live;
    use crate::live::project::{Project, Spec, probe_server_bin, require_tools};
    use crate::live::tmux::{TmuxRun, default_screens_dir};
    use crate::result::{Cost, Method, ProbeResult, SCHEMA_VERSION, percentiles, write_result};

    const WALL: Duration = Duration::from_secs(600);
    const FIRST_CALL_WAIT: Duration = Duration::from_secs(120);
    const WAKE_WAIT: Duration = Duration::from_secs(90);
    const REARM_WAIT: Duration = Duration::from_secs(60);
    const RUNS: u32 = 5;
    const WAIT_S: u32 = 3_000;

    /// What one transcript shows of one `probe_wait` run.
    #[derive(Debug, Default, PartialEq)]
    pub(super) struct Hit {
        pub(super) first_call_ms: Option<u64>,
        /// Seconds from the first call to a marker-less result before the post.
        pub(super) early_result_s: Option<f64>,
        /// Time of the first user-side line holding the marker.
        pub(super) wake_ms: Option<u64>,
        /// The wake arrived as a `tool_result` of a wait call, else a notification turn.
        pub(super) wake_is_tool_result: bool,
        pub(super) marker_lines: u32,
        /// Wait calls made after the wake line.
        pub(super) later_calls: u32,
    }

    fn blocks(line: &Value) -> Vec<&Value> {
        line.pointer("/message/content")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |items| items.iter().collect())
    }

    fn holds(value: &Value, marker: &str) -> bool {
        value.to_string().contains(marker)
    }

    pub(super) fn analyze(transcript: &str, marker: &str, posted_ms: u64) -> Hit {
        let mut hit = Hit::default();
        let mut wait_ids: Vec<String> = Vec::new();
        for line in lines_json(transcript) {
            let at = line
                .get("timestamp")
                .and_then(Value::as_str)
                .and_then(parse_iso_ms);
            let kind = line.get("type").and_then(Value::as_str).unwrap_or_default();
            for block in blocks(&line) {
                let name = block.get("name").and_then(Value::as_str);
                if kind == "assistant"
                    && name.is_some_and(|n| n.ends_with("probe_wait"))
                    && let Some(id) = block.get("id").and_then(Value::as_str)
                {
                    wait_ids.push(id.to_owned());
                    hit.first_call_ms = hit.first_call_ms.or(at);
                    if hit.wake_ms.is_some() {
                        hit.later_calls += 1;
                    }
                }
            }
            if kind == "user" {
                let result_of_wait = blocks(&line).iter().any(|b| {
                    b.get("type").and_then(Value::as_str) == Some("tool_result")
                        && b.get("tool_use_id")
                            .and_then(Value::as_str)
                            .is_some_and(|id| wait_ids.iter().any(|w| w == id))
                });
                if holds(&line, marker) {
                    hit.marker_lines += 1;
                    if hit.wake_ms.is_none() {
                        hit.wake_ms = at;
                        hit.wake_is_tool_result = result_of_wait;
                    }
                } else if result_of_wait
                    && hit.early_result_s.is_none()
                    && let (Some(at), Some(first)) = (at, hit.first_call_ms)
                    && at < posted_ms
                {
                    let secs = ms_f64(at.saturating_sub(first)) / 1_000.0;
                    hit.early_result_s = Some(secs);
                }
            }
        }
        hit
    }

    fn evidence_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/probes/p2")
    }

    fn save(name: &str, value: &Value) {
        let dir = evidence_dir();
        fs::create_dir_all(&dir).expect("the evidence directory");
        fs::write(dir.join(name), value.to_string()).expect("the stage file");
    }

    fn prompt() -> String {
        format!(
            "Call the probe_wait tool now with timeout_s {WAIT_S}. When it returns, say the returned word in one short line, then call probe_wait again with timeout_s {WAIT_S}. Repeat this without asking me anything."
        )
    }

    fn setup(scratch: PathBuf) -> (Project, String) {
        require_tools(&["claude", "grim", "docker", "tmux"])
            .unwrap_or_else(|missing| panic!("{missing}"));
        let probe_bin = probe_server_bin().unwrap_or_else(|message| panic!("{message}"));
        let mut spec = Spec::new(scratch, probe_bin);
        spec.wait_descriptor = true;
        let project = Project::build(&spec).expect("the probe project builds");
        assert!(project.report().install_ok(), "the kit did not install");
        drop_rewake(&project);
        let key = project
            .mcp_server_keys()
            .expect("the server key")
            .into_iter()
            .next()
            .expect("one server");
        (project, key)
    }

    /// The kit's `Stop` `asyncRewake` waiter would also consume the spool file;
    /// P-2 measures the MCP call alone, so the entry is removed from the project.
    fn drop_rewake(project: &Project) {
        let path = project.hook_settings();
        let mut settings: Value = serde_json::from_str(&read(&path)).expect("settings parse");
        if let Some(stop) = settings
            .pointer_mut("/hooks/Stop")
            .and_then(Value::as_array_mut)
        {
            for group in stop {
                if let Some(hooks) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                    hooks.retain(|h| h.get("asyncRewake").is_none());
                }
            }
        }
        fs::write(&path, settings.to_string()).expect("settings write");
    }

    #[derive(Debug, Default)]
    struct RunObs {
        woke: bool,
        latency_ms: Option<f64>,
        marker_lines: Option<u32>,
        rearmed: bool,
        auto_backgrounded: bool,
        early_result_s: Option<f64>,
        wake_is_tool_result: Option<bool>,
        new_prompts: usize,
        load_1m: Option<f64>,
        wall_s: u64,
        notes: Vec<String>,
    }

    fn prompts(project: &Project) -> usize {
        super::p1_live::count(project, "UserPromptSubmit")
    }

    fn run_once(project: &Project, key: &str, hold_s: u32) -> RunObs {
        let started = Instant::now();
        let mut obs = RunObs::default();
        clear_spool(project);
        if let Err(note) = wake_run(project, key, hold_s, &mut obs) {
            obs.notes.push(note);
        }
        clear_spool(project);
        obs.wall_s = started.elapsed().as_secs();
        obs
    }

    fn wake_run(project: &Project, key: &str, hold_s: u32, obs: &mut RunObs) -> Result<(), String> {
        let tool = format!("mcp__{key}__probe_wait");
        let mut run = TmuxRun::new(&[tool.as_str()], WALL);
        run.model = Some("sonnet".to_owned());
        let id = run.session_id.clone();
        let mut session = run
            .start(project, "p2", &default_screens_dir())
            .map_err(|error| format!("start: {error}"))?;
        session
            .send_prompt(&prompt())
            .map_err(|error| format!("prompt: {error}"))?;
        let mut path = None;
        let mut first = None;
        let called = wait_for(&mut session, "the first wait call", FIRST_CALL_WAIT, || {
            path = path.take().or_else(|| transcript_path(project, &id));
            first = path
                .as_ref()
                .and_then(|file| analyze(&read(file), "PROBE-NONE", 0).first_call_ms);
            first.is_some()
        })
        .map_err(|error| format!("first call: {error}"))?;
        let first = first
            .filter(|_| called)
            .ok_or("the model never called probe_wait")?;
        let prompts_before = prompts(project);
        let target = first + u64::from(hold_s) * 1_000;
        wait_for(
            &mut session,
            "the idle hold",
            Duration::from_secs(u64::from(hold_s) + 60),
            || now_ms() >= target,
        )
        .map_err(|error| format!("idle hold: {error}"))?;
        let marker = format!("PROBE-MARK-{}", nonce());
        let spool = project.spool_dir();
        let staged = spool.join(".wake.tmp");
        fs::write(&staged, &marker).map_err(|error| format!("spool write: {error}"))?;
        fs::rename(&staged, spool.join("wake-1"))
            .map_err(|error| format!("spool rename: {error}"))?;
        let posted = now_ms();
        obs.load_1m = Some(load_1m());
        let file = path.ok_or("no transcript file found")?;
        let mut hit = Hit::default();
        wait_for(&mut session, "the wake", WAKE_WAIT, || {
            hit = analyze(&read(&file), &marker, posted);
            hit.wake_ms.is_some()
        })
        .map_err(|error| format!("wake: {error}"))?;
        // The pre-wake classification needs the whole transcript against the post time.
        wait_for(&mut session, "the re-arm", REARM_WAIT, || {
            hit = analyze(&read(&file), &marker, posted);
            hit.later_calls > 0
        })
        .map_err(|error| format!("rearm: {error}"))?;
        obs.new_prompts = prompts(project).saturating_sub(prompts_before);
        obs.early_result_s = hit.early_result_s;
        obs.auto_backgrounded = hit.early_result_s.is_some();
        obs.wake_is_tool_result = hit.wake_ms.map(|_| hit.wake_is_tool_result);
        obs.marker_lines = Some(hit.marker_lines);
        obs.rearmed = hit.later_calls > 0;
        if let Some(at) = hit.wake_ms {
            let latency = ms_f64(at) - ms_f64(posted);
            obs.latency_ms = Some(latency);
            obs.woke = true;
        }
        Ok(())
    }

    pub(super) fn wake_stage(scratch: PathBuf, name: &str, hold_s: u32, runs: u32) {
        let started = Instant::now();
        let (project, key) = setup(scratch);
        let observed: Vec<RunObs> = (0..runs)
            .map(|_| run_once(&project, &key, hold_s))
            .collect();
        let rows: Vec<Value> = observed
            .iter()
            .map(|o| {
                json!({
                    "woke": o.woke, "latency_ms": o.latency_ms,
                    "marker_lines": o.marker_lines, "rearmed": o.rearmed,
                    "auto_backgrounded": o.auto_backgrounded,
                    "early_result_s": o.early_result_s,
                    "wake_is_tool_result": o.wake_is_tool_result,
                    "prompts_after_first": o.new_prompts,
                    "load_1m": o.load_1m, "wall_s": o.wall_s, "notes": o.notes,
                })
            })
            .collect();
        save(
            &format!("stage-{name}.json"),
            &json!({"idle_s": hold_s, "runs": rows, "wall_s": started.elapsed().as_secs()}),
        );
    }

    fn stage_file(name: &str) -> Value {
        serde_json::from_str(&read(&evidence_dir().join(format!("stage-{name}.json"))))
            .unwrap_or(Value::Null)
    }

    fn column(rows: &[Value], key: &str) -> Vec<Value> {
        rows.iter()
            .map(|row| row.get(key).cloned().unwrap_or(Value::Null))
            .collect()
    }

    fn length_of(name: &str, idle_s: u32) -> (IdleLength, Value) {
        let stage = stage_file(name);
        let rows: Vec<Value> = stage
            .get("runs")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let woke: Vec<&Value> = rows
            .iter()
            .filter(|r| r.get("woke").and_then(Value::as_bool) == Some(true))
            .collect();
        let length = IdleLength {
            idle_s,
            runs: u32::try_from(rows.len()).unwrap_or(0),
            wakes: u32::try_from(woke.len()).unwrap_or(0),
            latency_ms: woke
                .iter()
                .filter_map(|r| r.get("latency_ms")?.as_f64())
                .collect(),
            marker_counts: woke
                .iter()
                .filter_map(|r| u32::try_from(r.get("marker_lines")?.as_u64()?).ok())
                .collect(),
            rearmed: woke
                .iter()
                .map(|r| r.get("rearmed").and_then(Value::as_bool) == Some(true))
                .collect(),
        };
        let detail = json!({
            "runs": length.runs, "wakes": length.wakes,
            "latency_ms": length.latency_ms, "marker_counts": length.marker_counts,
            "rearmed": column(&rows, "rearmed"),
            "auto_backgrounded": column(&rows, "auto_backgrounded"),
            "early_result_s": column(&rows, "early_result_s"),
            "wake_is_tool_result": column(&rows, "wake_is_tool_result"),
            "prompts_after_first": column(&rows, "prompts_after_first"),
            "load_1m_at_wake": column(&rows, "load_1m"),
            "wall_s": column(&rows, "wall_s"),
            "run_notes": column(&rows, "notes"),
            "stage_wall_s": stage.get("wall_s"),
        });
        (length, detail)
    }

    fn client_version() -> String {
        std::process::Command::new("claude")
            .arg("--version")
            .output()
            .ok()
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .and_then(|text| text.split_whitespace().next().map(str::to_owned))
            .unwrap_or_default()
    }

    pub(super) fn finish() -> PathBuf {
        let (short, short_detail) = length_of("30", 30);
        let (long, long_detail) = length_of("300", 300);
        let observations = P2Observations {
            lengths: vec![short, long],
        };
        let decision = decide_p2(&observations);
        let pooled: Vec<f64> = observations
            .lengths
            .iter()
            .flat_map(|l| l.latency_ms.iter().copied())
            .collect();
        let stats = percentiles(&pooled);
        let wall: u64 = ["30", "300"]
            .iter()
            .filter_map(|name| stage_file(name).get("wall_s")?.as_u64())
            .sum();
        let sessions = observations.lengths.iter().map(|l| l.runs).sum::<u32>();
        let mut notes = format!(
            "{sessions} interactive sessions (sonnet, 600 s wall cap each, no budget flag in the TUI; spend not visible). The kit's Stop asyncRewake waiter was removed from the project so only the MCP call can wake. Latency is the first user-side transcript line holding the marker minus the unix time just after the spool rename. auto_backgrounded means a marker-less tool_result for the wait call came back before the post. 1-minute load at each wake: 30 s {:?}, 300 s {:?}. p95 limit {P95_LIMIT_MS} ms.",
            short_detail["load_1m_at_wake"], long_detail["load_1m_at_wake"],
        );
        notes.truncate(notes.floor_char_boundary(1_900));
        let result = ProbeResult {
            schema_version: SCHEMA_VERSION,
            probe: "P-2".to_owned(),
            question: "Does a spool file wake an idle interactive session through the probe_wait MCP call, which the model re-makes without a prompt, within 5 s at 30 s and 300 s idle?".to_owned(),
            client: "claude-code".to_owned(),
            client_version: client_version(),
            platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            run_at: crate::p7::now_rfc3339(),
            method: Method::Tmux,
            runs: sessions,
            observations: json!({
                "lengths": {"30": short_detail, "300": long_detail},
                "latency_ms": stats.map(|s| json!({"p50": s.p50, "p95": s.p95, "p99": s.p99})),
                "latency_method": "transcript_marker_line_minus_spool_rename",
                "descriptor_timeout_ms": 86_460_000_u64,
            }),
            pass: decision.passed(),
            decision: if decision.passed() { "pass" } else { "fail" }.to_owned(),
            estimate: false,
            unverified_platforms: Vec::new(),
            cost: Cost { sessions, usd_cap: 0.0, wall_s: wall },
            notes,
        };
        let results = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/probes/results");
        fs::create_dir_all(&results).expect("the results directory");
        let written = write_result(&results, &result).expect("the result is written");
        eprintln!(
            "P-2: decision {}, wrote {}",
            result.decision,
            written.display()
        );
        written
    }

    /// `HEX_PROBE_P2_STAGE`: `30`, `300`, `debug` (one 15 s run, not counted),
    /// `finish`; unset runs both lengths, then `finish`.
    pub(super) fn run() {
        let stage = std::env::var("HEX_PROBE_P2_STAGE").ok();
        let stage = stage.as_deref();
        let scratch = live::require_opt_in();
        let all = stage.is_none();
        if all || stage == Some("30") {
            wake_stage(scratch.clone(), "30", 30, RUNS);
        }
        if all || stage == Some("300") {
            wake_stage(scratch.clone(), "300", 300, RUNS);
        }
        if stage == Some("debug") {
            wake_stage(scratch, "debug", 15, 1);
        }
        if all || stage == Some("finish") {
            finish();
        }
    }
}

#[test]
#[ignore = "live probe: needs HEX_PROBE_LIVE=1 and HEX_PROBE_SCRATCH"]
fn p2() {
    p2_live::run();
}

#[cfg(test)]
mod p2_tests {
    use super::p2_live::{Hit, analyze};

    fn line(kind: &str, ts: &str, content: &serde_json::Value) -> String {
        serde_json::json!({"type": kind, "timestamp": ts, "message": {"content": content}})
            .to_string()
    }

    #[test]
    fn wake_rearm_and_early_result_are_read_from_the_transcript() {
        let call = |id: &str| serde_json::json!([{"type": "tool_use", "id": id, "name": "mcp__k__probe_wait"}]);
        let result = |id: &str, text: &str| serde_json::json!([{"type": "tool_result", "tool_use_id": id, "content": text}]);
        let text = [
            line("assistant", "2026-12-05T10:00:00.000Z", &call("t1")),
            line(
                "user",
                "2026-12-05T10:00:05.000Z",
                &result("t1", "running in background"),
            ),
            line(
                "user",
                "2026-12-05T10:01:00.500Z",
                &result("t1", "marker=M-1"),
            ),
            line("assistant", "2026-12-05T10:01:02.000Z", &call("t2")),
        ]
        .join("\n");
        let posted = super::p1_live::parse_iso_ms("2026-12-05T10:01:00.000Z").unwrap();
        let hit = analyze(&text, "M-1", posted);
        assert_eq!(
            hit.first_call_ms,
            super::p1_live::parse_iso_ms("2026-12-05T10:00:00Z")
        );
        assert_eq!(hit.early_result_s, Some(5.0));
        assert_eq!(
            hit.wake_ms,
            super::p1_live::parse_iso_ms("2026-12-05T10:01:00.500Z")
        );
        assert!(hit.wake_is_tool_result);
        assert_eq!((hit.marker_lines, hit.later_calls), (1, 1));
        assert_eq!(analyze("", "M-1", 0), Hit::default());
    }
}

#[cfg(test)]
mod wake_live {
    //! The P-3 and P-4 driver: one interactive session, three idle-then-wake
    //! rounds. P-3 posts a newline-delimited JSON user frame to the client's
    //! own messaging socket (`--messaging-socket-path`); P-4 loads the probe
    //! server as a development channel (`--dangerously-load-development-channels`)
    //! and drops a spool file, which `serve --channel` pushes as a notification.

    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use super::p1_live::{
        analyze, clear_spool, count, load_1m, ms_f64, nonce, now_ms, read, transcript_path,
        wait_for,
    };
    use super::{RUNS_PER_SOCKET_OR_CHANNEL, WakeObservations, decide_wakes};
    use crate::live;
    use crate::live::project::{Project, Spec, probe_server_bin, require_tools};
    use crate::live::tmux::{
        Screen, TmuxError, TmuxRun, TmuxSession, classify_screen, default_screens_dir, pause,
    };
    use crate::result::{Cost, Method, ProbeResult, SCHEMA_VERSION, percentiles, write_result};

    const WALL: Duration = Duration::from_secs(600);
    const PROMPT: &str = "Reply with the single word ready and nothing else.";
    const FIRST_TURN_WAIT: Duration = Duration::from_secs(120);
    const WAKE_WAIT: Duration = Duration::from_secs(60);
    const SETTLE_WAIT: Duration = Duration::from_secs(60);
    /// Idle time before each wake; the plan sets no length for P-3 and P-4.
    const HOLD_S: u64 = 10;

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) enum Rung {
        Socket,
        Channel,
    }

    impl Rung {
        fn id(self) -> &'static str {
            match self {
                Self::Socket => "P-3",
                Self::Channel => "P-4",
            }
        }

        fn question(self) -> &'static str {
            match self {
                Self::Socket => {
                    "Does the client's cross-session messaging socket wake an idle interactive session: 3 of 3 posted user frames start a turn?"
                }
                Self::Channel => {
                    "Does a development channel (`serve --channel` through the development channels flag) wake an idle interactive session: 3 of 3 spool files start a turn?"
                }
            }
        }
    }

    /// One user frame for the messaging socket: a JSON line.
    pub(super) fn frame(content: &str) -> String {
        format!(
            "{}\n",
            json!({"type": "user", "message": {"content": content}, "from": "probe"})
        )
    }

    /// The `.mcp.json` text with `--channel` added to every server's args.
    pub(super) fn with_channel(mcp_json: &str) -> Result<String, String> {
        let mut value: Value =
            serde_json::from_str(mcp_json).map_err(|error| format!("not JSON: {error}"))?;
        let servers = value
            .get_mut("mcpServers")
            .and_then(Value::as_object_mut)
            .ok_or("no `mcpServers` object")?;
        for server in servers.values_mut() {
            let args = server
                .get_mut("args")
                .and_then(Value::as_array_mut)
                .ok_or("a server without `args`")?;
            args.push(json!("--channel"));
        }
        serde_json::to_string_pretty(&value).map_err(|error| error.to_string())
    }

    #[cfg(unix)]
    fn post_frame(socket: &Path, line: &str) -> std::io::Result<()> {
        use std::io::Write;
        let mut stream = std::os::unix::net::UnixStream::connect(socket)?;
        stream.write_all(line.as_bytes())?;
        stream.flush()
    }

    #[cfg(not(unix))]
    fn post_frame(_socket: &Path, _line: &str) -> std::io::Result<()> {
        Err(std::io::Error::other("unix sockets only"))
    }

    fn evidence_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/probes/wake")
    }

    fn client_version() -> String {
        Command::new("claude")
            .arg("--version")
            .output()
            .ok()
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .and_then(|text| text.split_whitespace().next().map(str::to_owned))
            .unwrap_or_default()
    }

    /// Starts the session; answers the development-channel confirmation by Enter.
    fn start(
        project: &Project,
        rung: Rung,
        socket: &Path,
    ) -> Result<(TmuxSession, String), String> {
        let mut run = TmuxRun::new(&["Bash(true)"], WALL);
        run.model = Some("sonnet".to_owned());
        let id = run.session_id.clone();
        let mut args = run
            .args(&project.mcp_json(), &project.debug_log())
            .map_err(|error| format!("args: {error}"))?;
        match rung {
            Rung::Socket => {
                args.extend([
                    "--messaging-socket-path".to_owned(),
                    socket.to_string_lossy().into_owned(),
                ]);
            }
            Rung::Channel => {
                let key = project
                    .mcp_server_keys()
                    .map_err(|error| format!("server key: {error}"))?
                    .into_iter()
                    .next()
                    .ok_or("no server key")?;
                // Variadic: last, so it swallows no other flag.
                args.extend([
                    "--dangerously-load-development-channels".to_owned(),
                    format!("server:{key}"),
                ]);
            }
        }
        let mut session = TmuxSession::spawn(
            Path::new("claude"),
            &args,
            project.claude_env(),
            &project.dir(),
            WALL,
            default_screens_dir().join(format!("{}-screen.txt", rung.id())),
        )
        .map_err(|error| format!("spawn: {error}"))?;
        // `wait_until` answers the trust prompt and stops at any other dialog; the
        // development-channel confirmation is answered here, by Enter (its default).
        for _ in 0..5 {
            match session.wait_until("the input prompt", |screen| {
                classify_screen(screen) == Screen::Ready
            }) {
                Ok(()) => break,
                Err(TmuxError::UnknownDialog { screen }) if rung == Rung::Channel => {
                    drop(fs::create_dir_all(evidence_dir()));
                    drop(fs::copy(screen, evidence_dir().join("channel-dialog.txt")));
                    session
                        .send_prompt("")
                        .map_err(|error| format!("dialog: {error}"))?;
                    pause(Duration::from_secs(2));
                }
                Err(error) => return Err(format!("ready: {error}")),
            }
        }
        Ok((session, id))
    }

    /// Debug-log lines about the socket or channel, for the notes.
    fn client_lines(project: &Project, needles: &[&str]) -> Vec<String> {
        read(&project.debug_log())
            .lines()
            .filter(|line| {
                let lower = line.to_lowercase();
                needles.iter().any(|needle| lower.contains(needle))
            })
            .take(12)
            .map(|line| line.chars().take(200).collect())
            .collect()
    }

    #[derive(Default)]
    struct Round {
        woke: bool,
        latency_ms: Option<f64>,
        note: Option<String>,
    }

    fn round(
        project: &Project,
        session: &mut TmuxSession,
        id: &str,
        rung: Rung,
        socket: &Path,
    ) -> Round {
        let mut out = Round::default();
        let target = now_ms() + HOLD_S * 1_000;
        if let Err(error) = wait_for(
            session,
            "the idle hold",
            Duration::from_secs(HOLD_S + 30),
            || now_ms() >= target,
        ) {
            out.note = Some(format!("hold: {error}"));
            return out;
        }
        let marker = format!("PROBE-MARK-{}", nonce());
        let content = format!("{marker} Reply with the single word ack and nothing else.");
        let posted = match rung {
            Rung::Socket => {
                let at = now_ms();
                if let Err(error) = post_frame(socket, &frame(&content)) {
                    out.note = Some(format!("post: {error}"));
                    return out;
                }
                at
            }
            Rung::Channel => {
                let spool = project.spool_dir();
                let staged = spool.join(".wake.tmp");
                if fs::write(&staged, &content).is_err()
                    || fs::rename(&staged, spool.join(format!("wake-{marker}"))).is_err()
                {
                    out.note = Some("spool write failed".to_owned());
                    return out;
                }
                now_ms()
            }
        };
        let mut path = None;
        let mut seen = None;
        let waited = wait_for(session, "the woken turn", WAKE_WAIT, || {
            path = path.take().or_else(|| transcript_path(project, id));
            seen = path.as_ref().and_then(|file| analyze(&read(file), &marker));
            seen.as_ref().is_some_and(|hit| hit.assistant_ms.is_some())
        });
        let hit = seen.filter(|hit| hit.assistant_ms.is_some());
        match (waited, hit) {
            (Ok(_), Some(hit)) => {
                out.woke = true;
                out.latency_ms = hit.first_ms.map(|at| ms_f64(at) - ms_f64(posted));
            }
            (Err(error), _) => out.note = Some(format!("wake: {error}")),
            (Ok(_), None) => out.note = Some("the marker started no turn in time".to_owned()),
        }
        // Let the woken turn finish before the next hold.
        let stops = count(project, "Stop");
        drop(wait_for(
            session,
            "the woken turn's Stop",
            SETTLE_WAIT,
            || count(project, "Stop") > stops,
        ));
        out
    }

    /// One session: start, first turn, then the wake rounds; what they showed and why not.
    fn drive(project: &Project, rung: Rung, socket: &Path) -> (Vec<Round>, bool, Vec<String>) {
        let mut rounds = Vec::new();
        let mut available = false;
        let mut notes: Vec<String> = Vec::new();
        match start(project, rung, socket) {
            Err(error) => notes.push(format!("start: {error}")),
            Ok((mut session, id)) => {
                available = rung == Rung::Channel || socket.exists();
                if available {
                    session.send_prompt(PROMPT).expect("the first prompt");
                    let before = count(project, "Stop");
                    let first = wait_for(&mut session, "the first Stop", FIRST_TURN_WAIT, || {
                        count(project, "Stop") > before
                    });
                    if first.is_ok_and(|seen| seen) {
                        for _ in 0..RUNS_PER_SOCKET_OR_CHANNEL {
                            rounds.push(round(project, &mut session, &id, rung, socket));
                        }
                    } else {
                        notes.push("the first turn sent no Stop".to_owned());
                    }
                } else {
                    notes.push("the messaging socket was never created".to_owned());
                }
            }
        }
        (rounds, available, notes)
    }

    /// The client's debug log and the server's call log, for the notes; never committed.
    fn keep_evidence(project: &Project, rung: Rung) {
        drop(fs::create_dir_all(evidence_dir()));
        for (from, name) in [
            (project.debug_log(), format!("{}-debug.log", rung.id())),
            (project.server_log(), format!("{}-server.jsonl", rung.id())),
        ] {
            drop(fs::copy(from, evidence_dir().join(name)));
        }
    }

    fn build_project(rung: Rung, scratch: PathBuf) -> Project {
        require_tools(&["claude", "grim", "docker", "tmux"])
            .unwrap_or_else(|missing| panic!("{missing}"));
        let probe_bin = probe_server_bin().unwrap_or_else(|message| panic!("{message}"));
        let project =
            Project::build(&Spec::new(scratch, probe_bin)).expect("the probe project builds");
        assert!(project.report().install_ok(), "the kit did not install");
        if rung == Rung::Channel {
            let patched = with_channel(&read(&project.mcp_json())).expect("a patchable .mcp.json");
            fs::write(project.mcp_json(), patched).expect("the patched .mcp.json");
        }
        project
    }

    pub(super) fn run(rung: Rung) {
        let started = Instant::now();
        let scratch = live::require_opt_in();
        let project = build_project(rung, scratch);
        clear_spool(&project);
        // sun_path holds about 100 bytes, the scratch path is longer, and the client
        // wants a private directory of ours: a mode 700 directory under the runtime dir.
        let socket_dir =
            PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into()))
                .join(format!("hexp-{}", nonce()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new()
                .mode(0o700)
                .create(&socket_dir)
                .expect("the private socket directory");
        }
        #[cfg(not(unix))]
        fs::create_dir(&socket_dir).expect("the private socket directory");
        let socket = socket_dir.join("m.sock");
        let (tries, available, mut notes) = drive(&project, rung, &socket);
        drop(fs::remove_dir_all(&socket_dir));
        keep_evidence(&project, rung);
        let attempts = u32::try_from(tries.len()).unwrap_or(0);
        let woken = u32::try_from(tries.iter().filter(|r| r.woke).count()).unwrap_or(0);
        let latency: Vec<f64> = tries.iter().filter_map(|r| r.latency_ms).collect();
        notes.extend(tries.iter().filter_map(|r| r.note.clone()));
        let observations = WakeObservations {
            available,
            runs: attempts,
            wakes: woken,
        };
        let decision = decide_wakes(&observations);
        let needles: &[&str] = match rung {
            Rung::Socket => &["uds", "messaging"],
            Rung::Channel => &["channel"],
        };
        let lines = client_lines(&project, needles);
        let mut detail = json!({
            "runs": attempts, "wakes": woken, "latency_ms": latency, "available": available,
            "hold_s": HOLD_S,
            "latency_method": "transcript_marker_line_minus_post_time",
            "wake_means": "a transcript line holds the marker and an assistant line follows",
            "load_1m": load_1m(),
            "client_debug_lines": lines,
        });
        if let Some(stats) = percentiles(&latency) {
            detail["latency_percentiles_ms"] =
                json!({"p50": stats.p50, "p95": stats.p95, "p99": stats.p99});
        }
        match rung {
            Rung::Socket => {
                detail["format"] = json!(if woken > 0 {
                    "AF_UNIX stream socket, newline-delimited JSON; frame {\"type\":\"user\",\"message\":{\"content\":<text>},\"from\":<label>} observed to start a turn"
                } else {
                    "AF_UNIX stream socket, newline-delimited JSON; frame {\"type\":\"user\",\"message\":{\"content\":<text>},\"from\":<label>} read from the client binary's handler, not confirmed by a wake"
                });
                detail["socket_flag"] = json!("--messaging-socket-path <path>");
            }
            Rung::Channel => {
                detail["flag"] = json!("--dangerously-load-development-channels server:<key>");
                detail["flag_in_help"] = json!(false);
            }
        }
        let mut note_text = format!(
            "1 interactive session (sonnet, 600 s wall cap, no budget flag in the TUI), {attempts} wake rounds after {HOLD_S} s idle each. {}",
            notes.join("; ")
        );
        note_text.truncate(note_text.floor_char_boundary(1_900));
        let result = ProbeResult {
            schema_version: SCHEMA_VERSION,
            probe: rung.id().to_owned(),
            question: rung.question().to_owned(),
            client: "claude-code".to_owned(),
            client_version: client_version(),
            platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            run_at: crate::p7::now_rfc3339(),
            method: Method::Tmux,
            runs: attempts,
            observations: detail,
            pass: decision.passed(),
            decision: if decision.passed() { "pass" } else { "fail" }.to_owned(),
            estimate: false,
            unverified_platforms: Vec::new(),
            cost: Cost {
                sessions: 1,
                usd_cap: 0.0,
                wall_s: started.elapsed().as_secs(),
            },
            notes: note_text,
        };
        let results = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/probes/results");
        let written = write_result(&results, &result).expect("the result is written");
        eprintln!(
            "{}: decision {}, wrote {}",
            rung.id(),
            result.decision,
            written.display()
        );
    }
}

#[cfg(test)]
mod wake_tests {
    use super::wake_live::{frame, with_channel};

    #[test]
    fn a_frame_is_one_json_line_of_type_user() {
        let line = frame("M-1 hello");
        assert!(line.ends_with('\n') && line.matches('\n').count() == 1);
        let value: serde_json::Value = serde_json::from_str(line.trim_end()).unwrap();
        assert_eq!(value["type"], "user");
        assert_eq!(value["message"]["content"], "M-1 hello");
    }

    #[test]
    fn the_channel_flag_is_added_to_each_server() {
        let text = r#"{"mcpServers":{"a":{"command":"x","args":["serve"]},"b":{"args":[]}}}"#;
        let patched: serde_json::Value =
            serde_json::from_str(&with_channel(text).unwrap()).unwrap();
        assert_eq!(
            patched["mcpServers"]["a"]["args"],
            serde_json::json!(["serve", "--channel"])
        );
        assert_eq!(
            patched["mcpServers"]["b"]["args"],
            serde_json::json!(["--channel"])
        );
        assert!(with_channel(r#"{"mcpServers":{"a":{}}}"#).is_err());
        assert!(with_channel("{}").is_err());
    }
}

#[test]
#[ignore = "live probe: needs HEX_PROBE_LIVE=1 and HEX_PROBE_SCRATCH"]
fn p3() {
    wake_live::run(wake_live::Rung::Socket);
}

#[test]
#[ignore = "live probe: needs HEX_PROBE_LIVE=1 and HEX_PROBE_SCRATCH"]
fn p4() {
    wake_live::run(wake_live::Rung::Channel);
}

#[test]
#[ignore = "assembles idle-probe.json from the four results; run by hand after P-1 to P-4"]
fn assemble() {
    use std::fs;
    use std::path::Path;

    use serde_json::Value;

    use super::result::{Candidate, IdleProbe};

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |n: u8| -> Value {
        let path = root.join(format!("tests/probes/results/p-{n}.json"));
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let count = |v: &Value| u32::try_from(v.as_u64().expect("a count")).expect("a small count");
    let p95 = |v: &Value| v.get("p95").and_then(Value::as_f64);
    let lengths = |obs: &Value, key: &str| -> u32 {
        obs["lengths"]
            .as_object()
            .expect("lengths")
            .values()
            .map(|l| count(&l[key]))
            .sum()
    };
    let (p1, p2, p3, p4) = (read(1), read(2), read(3), read(4));
    let candidate = |name: &str, r: &Value, runs, wakes, p95, notes: &str| Candidate {
        name: name.to_owned(),
        pass: r["pass"].as_bool().expect("pass"),
        runs,
        wakes,
        latency_ms_p95: p95,
        notes: notes.to_owned(),
    };
    let candidates = vec![
        candidate(
            "asyncRewake",
            &p1,
            lengths(&p1["observations"], "runs"),
            lengths(&p1["observations"], "wakes"),
            p95(&p1["observations"]["latency_ms"]),
            "0 of 10 wakes at 30 s and 300 s: grim's grim-hook launcher swallows the waiter's exit 2 (its exit table forbids 2; payload stderr is discarded), so the session never wakes. Measured through a grim-installed hook only; a hand-written hook was not run. The 60 s timeout run passed. linux-x86_64 only; macos and windows not run.",
        ),
        candidate(
            "wait_call",
            &p2,
            lengths(&p2["observations"], "runs"),
            lengths(&p2["observations"], "wakes"),
            p95(&p2["observations"]["latency_ms"]),
            "10 of 10 wakes at 30 s and 300 s, re-armed 10 of 10 without a prompt. At 300 s the call auto-backgrounded near 120 s and the spool file woke the session as a new turn. linux-x86_64 only; macos and windows not run.",
        ),
        candidate(
            "socket",
            &p3,
            count(&p3["observations"]["runs"]),
            count(&p3["observations"]["wakes"]),
            p95(&p3["observations"]["latency_percentiles_ms"]),
            "3 of 3 via the hidden flag --messaging-socket-path; probed, not built. linux-x86_64 only.",
        ),
        candidate(
            "channel",
            &p4,
            count(&p4["observations"]["runs"]),
            count(&p4["observations"]["wakes"]),
            p95(&p4["observations"]["latency_percentiles_ms"]),
            "2 of 3 via the hidden flag --dangerously-load-development-channels; probed, not built. linux-x86_64 only.",
        ),
    ];
    let probe = IdleProbe::new(
        p1["client_version"].as_str().expect("version").to_owned(),
        p1["platform"].as_str().expect("platform").to_owned(),
        crate::p7::now_rfc3339(),
        candidates,
    );
    assert_eq!(probe.chosen, "wait_call");
    let data = root.join("data");
    fs::create_dir_all(&data).expect("the data directory");
    let mut text = serde_json::to_string_pretty(&probe).expect("serialises");
    text.push('\n');
    fs::write(data.join("idle-probe.json"), text).expect("idle-probe.json is written");
}
