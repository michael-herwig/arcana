//! The syntax highlighter behind the code part, on `syntect` with the
//! grammars of `two-face`. This is the only module that names syntect.
//!
//! [`Highlighter`] is the front the renderer calls: input caps first, then a
//! bounded queue to one worker thread, then a wait of at most the per-fence
//! budget. The worker runs a [`Highlight`] engine; tests replace the engine
//! with one that never returns.

use std::cell::Cell;
use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use syntect::html::{ClassStyle, ClassedHTMLGenerator};
use syntect::parsing::{SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

/// A fence over this many lines renders plain.
pub(super) const MAX_LINES: usize = 2_000;
/// A fence over this many bytes renders plain.
pub(super) const MAX_BYTES: usize = 64 * 1024;
/// A fence with a line over this many characters renders plain.
pub(super) const MAX_LINE_CHARS: usize = 2_000;
/// Fences waiting for the worker; a full queue renders plain at once.
const QUEUE: usize = 8;
/// Grammars the worker loads at start, so the first fence of each is warm.
const WARM_SET: [&str; 8] = [
    "json",
    "toml",
    "yaml",
    "bash",
    "rust",
    "typescript",
    "diff",
    "markdown",
];

/// The per-fence step budget: `bytes × lines / 50,000` ms, from 5 to 100 ms.
pub(super) fn budget(bytes: usize, lines: usize) -> Duration {
    let work = u64::try_from(bytes)
        .unwrap_or(u64::MAX)
        .saturating_mul(u64::try_from(lines).unwrap_or(u64::MAX));
    Duration::from_millis(work.checked_div(50_000).unwrap_or(0).clamp(5, 100))
}

/// The step budget for `text`, cut to the render deadline; `None` once the render is out of time.
fn step_wait(text: &str) -> Option<Duration> {
    let wait = budget(text.len(), text.lines().count());
    let Some(scope) = SCOPE.get() else {
        return Some(wait);
    };
    // A fence already timed out in this render: the worker is busy, so the rest stay plain.
    let wait = wait.min(scope.deadline.saturating_duration_since(Instant::now()));
    (!scope.slow && !wait.is_zero()).then_some(wait)
}

/// Why a fence renders as plain text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Plain {
    /// Over a cap: lines, bytes or one line's characters.
    TooLarge,
    /// The worker did not answer inside the step budget; its late result is dropped.
    TimeLimit,
    /// The queue was full.
    Busy,
    /// The grammar was not loaded yet; a load is queued and the next render highlights.
    Cold,
    /// No grammar covers the language.
    NoGrammar,
    /// The worker is gone, panicked or failed on the fence.
    Failed,
}

impl Plain {
    /// The chip the code part shows for this reason, if it has one.
    pub(super) fn chip(self) -> Option<&'static str> {
        match self {
            Self::TooLarge => Some("Not highlighted: too large"),
            Self::TimeLimit => Some("Not highlighted: time limit"),
            Self::Busy | Self::Cold | Self::NoGrammar | Self::Failed => None,
        }
    }
}

/// The result of one highlight call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Outcome {
    /// One HTML string per source line; the text of line `n` is the source line `n`.
    Lines(Vec<String>),
    /// Render the fence as plain text.
    Plain(Plain),
}

/// Whether an engine can highlight a language now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Readiness {
    Cold,
    Warm,
    Unknown,
}

/// An engine failed on a fence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Failed;

/// What the worker thread runs. The renderer never calls `run` itself.
pub(super) trait Highlight: Send + Sync {
    /// Non-blocking: the render thread asks before it queues a fence.
    fn readiness(&self, lang: &str) -> Readiness;
    /// Runs once on the worker before it takes a job.
    fn start(&self) {}
    /// Loads the grammar of `lang` on the worker.
    fn warm(&self, _lang: &str) {}
    /// Highlights `text` into one HTML string per line.
    fn run(&self, lang: &str, text: &str) -> Result<Vec<String>, Failed>;
    /// [`Self::run`] that gives up with `Failed` once `deadline` passes, so an
    /// abandoned fence frees the worker; an engine that cannot stop runs to the end.
    fn run_until(&self, lang: &str, text: &str, _deadline: Instant) -> Result<Vec<String>, Failed> {
        self.run(lang, text)
    }
}

enum Job {
    Lines {
        lang: String,
        text: String,
        deadline: Instant,
        reply: SyncSender<Result<Vec<String>, Failed>>,
    },
    Warm(String),
    #[cfg(test)]
    Barrier(SyncSender<()>),
}

/// Set once the worker finished `start`.
type Started = Arc<(Mutex<bool>, Condvar)>;

/// The front of the highlighter: caps, queue and budget around one worker.
pub(super) struct Highlighter {
    engine: Arc<dyn Highlight>,
    queue: SyncSender<Job>,
    #[cfg(test)]
    started: Started,
}

impl Highlighter {
    /// Spawns the worker thread over `engine`.
    pub(super) fn new(engine: Arc<dyn Highlight>) -> Self {
        let (queue, jobs) = sync_channel(QUEUE);
        let started: Started = Arc::new((Mutex::new(false), Condvar::new()));
        let worker = (Arc::clone(&engine), Arc::clone(&started));
        // A failed spawn drops `jobs`, so every call answers `Plain::Failed`.
        thread::Builder::new()
            .name("hex-highlight".to_owned())
            .spawn(move || work(worker.0.as_ref(), &jobs, &worker.1))
            .ok();
        Self {
            engine,
            queue,
            #[cfg(test)]
            started,
        }
    }

    /// Highlights `text` as `lang`, or says why it renders plain.
    pub(super) fn highlight(&self, lang: &str, text: &str) -> Outcome {
        if too_large(text) {
            return Outcome::Plain(Plain::TooLarge);
        }
        match self.engine.readiness(lang) {
            Readiness::Unknown => return Outcome::Plain(Plain::NoGrammar),
            Readiness::Cold => {
                // A full queue drops the load; the next render asks again.
                self.queue.try_send(Job::Warm(lang.to_owned())).ok();
                return Outcome::Plain(Plain::Cold);
            }
            Readiness::Warm => {}
        }
        let Some(wait) = step_wait(text) else {
            return Outcome::Plain(Plain::TimeLimit);
        };
        let (reply, answer) = sync_channel(1);
        let job = Job::Lines {
            lang: lang.to_owned(),
            text: text.to_owned(),
            deadline: Instant::now() + wait,
            reply,
        };
        match self.queue.try_send(job) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => return Outcome::Plain(Plain::Busy),
            Err(TrySendError::Disconnected(_)) => return Outcome::Plain(Plain::Failed),
        }
        match answer.recv_timeout(wait) {
            Ok(Ok(lines)) => Outcome::Lines(lines),
            Ok(Err(Failed)) | Err(RecvTimeoutError::Disconnected) => Outcome::Plain(Plain::Failed),
            // The worker stops at the fence's deadline; `answer` is dropped, so a late result is discarded.
            Err(RecvTimeoutError::Timeout) => {
                if let Some(scope) = SCOPE.get() {
                    SCOPE.set(Some(Scope {
                        slow: true,
                        ..scope
                    }));
                }
                Outcome::Plain(Plain::TimeLimit)
            }
        }
    }

    /// Whether the worker finished `start` (the warm set is loaded), waiting at most `limit`.
    #[cfg(test)]
    pub(super) fn wait_started(&self, limit: Duration) -> bool {
        let (lock, signal) = &*self.started;
        let guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let (guard, _) = signal
            .wait_timeout_while(guard, limit, |done| !*done)
            .unwrap_or_else(PoisonError::into_inner);
        *guard
    }

    /// Returns once the worker has taken every job queued before this call.
    #[cfg(test)]
    fn barrier(&self) {
        let (reply, done) = sync_channel(1);
        if self.queue.send(Job::Barrier(reply)).is_ok() {
            done.recv().ok();
        }
    }
}

/// The render a highlight call belongs to: its deadline, and whether a fence of it timed out.
#[derive(Debug, Clone, Copy)]
struct Scope {
    deadline: Instant,
    slow: bool,
}

thread_local! {
    static SCOPE: Cell<Option<Scope>> = const { Cell::new(None) };
}

/// Ends the render scope of [`bound_to`] when dropped.
pub(super) struct ScopeGuard(Option<Scope>);

impl Drop for ScopeGuard {
    fn drop(&mut self) {
        SCOPE.set(self.0);
    }
}

/// Bounds the highlight calls of this thread by `deadline` until the guard drops:
/// a wait never outlasts it, and after one time-out the rest of the render stays plain.
pub(super) fn bound_to(deadline: Instant) -> ScopeGuard {
    ScopeGuard(SCOPE.replace(Some(Scope {
        deadline,
        slow: false,
    })))
}

fn too_large(text: &str) -> bool {
    text.len() > MAX_BYTES
        || text.lines().count() > MAX_LINES
        || text
            .lines()
            .any(|line| line.chars().count() > MAX_LINE_CHARS)
}

fn work(engine: &dyn Highlight, jobs: &Receiver<Job>, started: &Started) {
    // A panic in the engine fails one fence, never the worker.
    let guarded = |run: &dyn Fn()| catch_unwind(AssertUnwindSafe(run)).is_ok();
    guarded(&|| engine.start());
    {
        let (lock, signal) = &**started;
        *lock.lock().unwrap_or_else(PoisonError::into_inner) = true;
        signal.notify_all();
    }
    while let Ok(job) = jobs.recv() {
        match job {
            Job::Warm(lang) => {
                guarded(&|| engine.warm(&lang));
            }
            Job::Lines {
                lang,
                text,
                deadline,
                reply,
            } => {
                let result = catch_unwind(AssertUnwindSafe(|| {
                    engine.run_until(&lang, &text, deadline)
                }))
                .unwrap_or(Err(Failed));
                // The renderer stopped waiting at its budget: the late result is discarded.
                reply.send(result).ok();
            }
            #[cfg(test)]
            Job::Barrier(reply) => {
                reply.send(()).ok();
            }
        }
    }
}

/// The highlighter of the running server, its worker warmed at first use.
pub(super) fn current() -> Arc<Highlighter> {
    #[cfg(test)]
    {
        if let Some(stub) = OVERRIDE.with(|slot| slot.borrow().clone()) {
            return stub;
        }
    }
    Arc::clone(GLOBAL.get_or_init(|| Arc::new(Highlighter::new(Arc::new(Syntect::default())))))
}

static GLOBAL: OnceLock<Arc<Highlighter>> = OnceLock::new();

/// Starts the worker and its warm-set load; the server calls it at start.
pub(crate) fn warm_up() {
    drop(current());
}

/// `Some(true)` once the worker has loaded its warm set, `Some(false)` when it
/// has not within `limit`, `None` while no one has started the worker.
#[cfg(test)]
pub(crate) fn warmed(limit: Duration) -> Option<bool> {
    GLOBAL.get().map(|worker| worker.wait_started(limit))
}

/// Whether a grammar covers `lang`. Loads the grammar set on first use, so it may block,
/// except inside a [`bound_to`] render: there an unloaded set counts as cold and answers yes,
/// and the fence takes the cold path of `Highlighter::highlight`.
pub(super) fn knows_language(lang: &str) -> bool {
    match SYNTAXES.get() {
        Some(set) => find(set, lang).is_some(),
        None if SCOPE.get().is_some() => true,
        None => find(syntaxes(), lang).is_some(),
    }
}

#[cfg(test)]
thread_local! {
    static OVERRIDE: std::cell::RefCell<Option<Arc<Highlighter>>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs `body` with `stub` as this thread's highlighter.
#[cfg(test)]
pub(super) fn with_highlighter<T>(stub: Arc<Highlighter>, body: impl FnOnce() -> T) -> T {
    OVERRIDE.with(|slot| *slot.borrow_mut() = Some(stub));
    let out = body();
    OVERRIDE.with(|slot| *slot.borrow_mut() = None);
    out
}

static SYNTAXES: OnceLock<SyntaxSet> = OnceLock::new();

fn syntaxes() -> &'static SyntaxSet {
    SYNTAXES.get_or_init(two_face::syntax::extra_newlines)
}

fn find<'a>(set: &'a SyntaxSet, lang: &str) -> Option<&'a SyntaxReference> {
    set.find_syntax_by_token(lang)
}

/// The engine over syntect: grammars load lazily, the warm set at start.
#[derive(Default)]
struct Syntect {
    warmed: Mutex<HashSet<String>>,
}

impl Highlight for Syntect {
    fn readiness(&self, lang: &str) -> Readiness {
        // Not loaded yet: ask the worker to load it, never block the render thread.
        let Some(set) = SYNTAXES.get() else {
            return Readiness::Cold;
        };
        if find(set, lang).is_none() {
            return Readiness::Unknown;
        }
        let warmed = self.warmed.lock().unwrap_or_else(PoisonError::into_inner);
        if warmed.contains(&lang.to_ascii_lowercase()) {
            Readiness::Warm
        } else {
            Readiness::Cold
        }
    }

    fn start(&self) {
        for lang in WARM_SET {
            self.warm(lang);
        }
    }

    fn warm(&self, lang: &str) {
        let set = syntaxes();
        let Some(syntax) = find(set, lang) else {
            return;
        };
        // One line parses the grammar's main context, which loads it.
        let mut generator = generator(syntax, set);
        if generator
            .parse_html_for_line_which_includes_newline("x\n")
            .is_ok()
        {
            self.warmed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(lang.to_ascii_lowercase());
        }
    }

    fn run(&self, lang: &str, text: &str) -> Result<Vec<String>, Failed> {
        self.run_until(lang, text, Instant::now() + Duration::from_secs(3_600))
    }

    fn run_until(&self, lang: &str, text: &str, deadline: Instant) -> Result<Vec<String>, Failed> {
        let set = syntaxes();
        let syntax = find(set, lang).ok_or(Failed)?;
        let mut generator = generator(syntax, set);
        for line in LinesWithEndings::from(text) {
            if Instant::now() >= deadline {
                return Err(Failed);
            }
            generator
                .parse_html_for_line_which_includes_newline(line)
                .map_err(|_| Failed)?;
        }
        // A last line without its newline parses with one added; the splitter drops the empty tail.
        if !text.is_empty() && !text.ends_with('\n') {
            generator
                .parse_html_for_line_which_includes_newline("\n")
                .map_err(|_| Failed)?;
        }
        Ok(split_lines(&generator.finalize()))
    }
}

fn generator<'a>(syntax: &'a SyntaxReference, set: &'a SyntaxSet) -> ClassedHTMLGenerator<'a> {
    ClassedHTMLGenerator::new_with_class_style(
        syntax,
        set,
        ClassStyle::SpacedPrefixed { prefix: "t-" },
    )
}

/// Splits highlighted HTML at its newlines, closing the open spans at the end of each line and
/// reopening them at the start of the next, so every line is balanced on its own.
fn split_lines(html: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut open: Vec<&str> = Vec::new();
    let mut rest = html;
    while let Some(first) = rest.chars().next() {
        if first == '<' {
            let end = rest.find('>').map_or(rest.len(), |at| at + 1);
            let (tag, after) = rest.split_at_checked(end).unwrap_or((rest, ""));
            if tag == "</span>" {
                open.pop();
            } else {
                open.push(tag);
            }
            line.push_str(tag);
            rest = after;
        } else if let Some(after) = rest.strip_prefix('\n') {
            for _ in &open {
                line.push_str("</span>");
            }
            lines.push(std::mem::take(&mut line));
            for tag in &open {
                line.push_str(tag);
            }
            rest = after;
        } else {
            let end = rest.find(['<', '\n']).unwrap_or(rest.len());
            let (text, after) = rest.split_at_checked(end).unwrap_or((rest, ""));
            line.push_str(text);
            rest = after;
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    use super::*;

    /// Visible text of one highlighted line.
    fn text_of(html: &str) -> String {
        let mut out = String::new();
        let mut in_tag = false;
        for c in html.chars() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                c if !in_tag => out.push(c),
                _ => {}
            }
        }
        out.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
    }

    /// A fence of 2,000 short lines: 64,000 bytes, so the budget is the 100 ms cap.
    fn big() -> String {
        "let v = 1;\n".repeat(2_000)
    }

    /// Never returns from `run`: the stub for a hung engine.
    struct Never;

    impl Highlight for Never {
        fn readiness(&self, _lang: &str) -> Readiness {
            Readiness::Warm
        }

        fn run(&self, _lang: &str, _text: &str) -> Result<Vec<String>, Failed> {
            loop {
                thread::park();
            }
        }
    }

    #[test]
    fn budget_follows_bytes_times_lines_clamped() {
        assert_eq!(budget(0, 1), Duration::from_millis(5));
        assert_eq!(budget(10_000, 100), Duration::from_millis(20));
        assert_eq!(budget(MAX_BYTES, MAX_LINES), Duration::from_millis(100));
    }

    #[test]
    fn caps_render_plain_before_any_work() {
        let high = Highlighter::new(Arc::new(Never));
        let lines = "a\n".repeat(MAX_LINES + 1);
        let bytes = format!("{}\n", "a".repeat(MAX_BYTES));
        let wide = "a".repeat(MAX_LINE_CHARS + 1);
        for text in [lines, bytes, wide] {
            assert_eq!(
                high.highlight("rust", &text),
                Outcome::Plain(Plain::TooLarge)
            );
        }
        assert_eq!(Plain::TooLarge.chip(), Some("Not highlighted: too large"));
    }

    #[test]
    fn a_line_at_the_cap_is_not_too_large() {
        assert!(!too_large(&"a".repeat(MAX_LINE_CHARS)));
        assert!(!too_large(&"a\n".repeat(MAX_LINES)));
    }

    /// A worker that never returns costs one budget, then the fence is plain
    /// with the time-limit chip, and a full queue answers at once.
    #[test]
    fn a_stub_that_never_returns_times_out_then_fills_the_queue() {
        let high = Highlighter::new(Arc::new(Never));
        let started = Instant::now();
        let first = high.highlight("rust", "fn main() {}\n");
        assert_eq!(first, Outcome::Plain(Plain::TimeLimit));
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(Plain::TimeLimit.chip(), Some("Not highlighted: time limit"));

        let mut seen = vec![first];
        for _ in 0..QUEUE + 4 {
            seen.push(high.highlight("rust", "fn main() {}\n"));
        }
        let busy = seen
            .iter()
            .position(|outcome| *outcome == Outcome::Plain(Plain::Busy))
            .unwrap_or_else(|| panic!("the queue never filled: {seen:?}"));
        assert!(
            seen.iter()
                .take(busy)
                .all(|outcome| *outcome == Outcome::Plain(Plain::TimeLimit)),
            "{seen:?}"
        );
    }

    /// An engine that answers `Warm`, records its jobs and returns one fixed line.
    struct Recorder {
        ready: Readiness,
        warmed: Mutex<Vec<String>>,
        runs: AtomicUsize,
    }

    impl Highlight for Recorder {
        fn readiness(&self, _lang: &str) -> Readiness {
            self.ready
        }

        fn warm(&self, lang: &str) {
            self.warmed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(lang.to_owned());
        }

        fn run(&self, _lang: &str, _text: &str) -> Result<Vec<String>, Failed> {
            self.runs.fetch_add(1, Ordering::SeqCst);
            Ok(vec!["ok".to_owned()])
        }
    }

    fn recorder(ready: Readiness) -> Arc<Recorder> {
        Arc::new(Recorder {
            ready,
            warmed: Mutex::new(Vec::new()),
            runs: AtomicUsize::new(0),
        })
    }

    #[test]
    fn a_cold_grammar_renders_plain_and_loads_for_the_next_render() {
        let engine = recorder(Readiness::Cold);
        let high = Highlighter::new(Arc::clone(&engine) as Arc<dyn Highlight>);
        assert_eq!(high.highlight("go", "x\n"), Outcome::Plain(Plain::Cold));
        high.barrier();
        let warmed = engine.warmed.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(*warmed, ["go"]);
        assert_eq!(engine.runs.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn an_unknown_language_renders_plain_without_a_job() {
        let engine = recorder(Readiness::Unknown);
        let high = Highlighter::new(Arc::clone(&engine) as Arc<dyn Highlight>);
        assert_eq!(
            high.highlight("foo", "x\n"),
            Outcome::Plain(Plain::NoGrammar)
        );
        high.barrier();
        assert_eq!(engine.runs.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_warm_fence_comes_back_from_the_worker() {
        let engine = recorder(Readiness::Warm);
        let high = Highlighter::new(engine);
        assert_eq!(
            high.highlight("rust", &big()),
            Outcome::Lines(vec!["ok".to_owned()])
        );
    }

    /// An engine whose first `run` waits for a release, then answers `late`; later runs answer
    /// `fresh` at once.
    struct Late {
        release: Mutex<Option<Receiver<()>>>,
    }

    impl Highlight for Late {
        fn readiness(&self, _lang: &str) -> Readiness {
            Readiness::Warm
        }

        fn run(&self, _lang: &str, _text: &str) -> Result<Vec<String>, Failed> {
            let gate = self
                .release
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            match gate {
                Some(release) => {
                    release.recv().ok();
                    Ok(vec!["late".to_owned()])
                }
                None => Ok(vec!["fresh".to_owned()]),
            }
        }
    }

    #[test]
    fn a_late_result_is_discarded() {
        let (release, gate) = sync_channel(1);
        let high = Highlighter::new(Arc::new(Late {
            release: Mutex::new(Some(gate)),
        }));
        assert_eq!(
            high.highlight("rust", "x\n"),
            Outcome::Plain(Plain::TimeLimit)
        );
        release.send(()).ok();
        high.barrier();
        assert_eq!(
            high.highlight("rust", &big()),
            Outcome::Lines(vec!["fresh".to_owned()])
        );
    }

    #[test]
    fn a_run_past_its_deadline_stops_between_lines() {
        let engine = Syntect::default();
        syntaxes();
        let started = Instant::now();
        assert_eq!(
            engine.run_until("rust", &big(), started),
            Err(Failed),
            "a passed deadline fails the fence at its first line"
        );
        assert!(started.elapsed() < Duration::from_millis(50));
        assert!(
            engine
                .run_until("rust", "fn a() {}\n", started + Duration::from_secs(60))
                .is_ok()
        );
    }

    #[test]
    fn after_one_time_out_the_rest_of_a_bound_render_stays_plain_at_once() {
        let high = Highlighter::new(Arc::new(Never));
        let _scope = bound_to(Instant::now() + Duration::from_secs(60));
        let started = Instant::now();
        let seen: Vec<Outcome> = (0..5).map(|_| high.highlight("rust", &big())).collect();
        assert!(
            seen.iter()
                .all(|outcome| *outcome == Outcome::Plain(Plain::TimeLimit)),
            "{seen:?}"
        );
        assert!(
            started.elapsed() < Duration::from_millis(350),
            "one 100 ms wait, not five: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn a_wait_never_outlasts_the_render_deadline() {
        let high = Highlighter::new(Arc::new(Never));
        let scope = bound_to(Instant::now() + Duration::from_millis(20));
        // The wait handed to `recv_timeout`, not the wall clock: a loaded runner oversleeps it by 100 ms and more.
        let wait = step_wait(&big());
        assert!(
            wait.is_some_and(|w| w <= Duration::from_millis(20)),
            "{wait:?}"
        );
        assert_eq!(
            high.highlight("rust", &big()),
            Outcome::Plain(Plain::TimeLimit)
        );
        drop(scope);
        assert_eq!(step_wait(&big()), Some(Duration::from_millis(100)));
        let started = Instant::now();
        assert_eq!(
            high.highlight("rust", &big()),
            Outcome::Plain(Plain::TimeLimit)
        );
        assert!(
            started.elapsed() >= Duration::from_millis(90),
            "an unbound call waits its budget"
        );
    }

    #[test]
    fn the_splitter_rebalances_spans_at_every_newline() {
        let html = "<span class=\"a\">x\ny</span>z\n";
        assert_eq!(
            split_lines(html),
            ["<span class=\"a\">x</span>", "<span class=\"a\">y</span>z"]
        );
        assert_eq!(split_lines("a\n\nb\n"), ["a", "", "b"]);
    }

    #[test]
    fn syntect_keeps_every_line_and_its_text() {
        let engine = Syntect::default();
        syntaxes();
        for (lang, source) in [
            ("toml", "[console]\nport = 8080\nhost = \"localhost\""),
            ("rust", "fn main() {\n    let a = 1 < 2 && true;\n}\n"),
            ("json", "{\"a\": [1, 2],\n \"b\": null}\n"),
            ("bash", "echo \"a\" | grep '<x>'\n"),
        ] {
            let lines = engine
                .run(lang, source)
                .unwrap_or_else(|_| panic!("{lang} failed"));
            let literal: Vec<&str> = source.lines().collect();
            assert_eq!(lines.len(), literal.len(), "{lang}: {lines:?}");
            for (html, text) in lines.iter().zip(&literal) {
                assert_eq!(&text_of(html), text, "{lang}: {html}");
                assert_eq!(
                    html.matches("<span").count(),
                    html.matches("</span>").count()
                );
            }
            assert!(
                lines.iter().any(|html| html.contains("class=\"t-")),
                "{lang}"
            );
        }
    }

    #[test]
    fn the_warm_set_is_warm_after_start_and_others_are_cold_then_warm() {
        let high = Highlighter::new(Arc::new(Syntect::default()));
        assert!(high.wait_started(Duration::from_secs(120)));
        let engine = Syntect::default();
        engine.start();
        for lang in WARM_SET {
            assert_eq!(engine.readiness(lang), Readiness::Warm, "{lang}");
        }
        assert_eq!(engine.readiness("nosuchlang"), Readiness::Unknown);
        assert!(knows_language("toml"));
        assert!(!knows_language("nosuchlang"));
        assert_eq!(engine.readiness("go"), Readiness::Cold);
        engine.warm("go");
        assert_eq!(engine.readiness("go"), Readiness::Warm);
    }

    #[test]
    fn warm_up_starts_the_global_worker() {
        warm_up();
        assert!(current().wait_started(Duration::from_secs(120)));
    }

    #[test]
    fn the_override_replaces_the_highlighter_of_this_thread_only() {
        let stub = Arc::new(Highlighter::new(Arc::new(Never)));
        let seen = with_highlighter(Arc::clone(&stub), || Arc::ptr_eq(&current(), &stub));
        assert!(seen);
        assert!(!Arc::ptr_eq(&current(), &stub));
    }
}
