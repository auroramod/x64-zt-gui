mod process;

pub use process::start_detached;

use crate::game::Game;
use crate::log::{Kind, Line, LineSplitter, Parser};
use crate::platform;
use crate::storage;
use crate::zonetool;
use process::ProcessTree;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const WORKER_THREAD: &str = "job";
const LOG_FILES_KEPT: usize = 20;
const LOG_EXTENSION: &str = "log";
const LOG_BUFFER_BYTES: usize = 64 * 1024;
const OUTPUT_BLOCK_BYTES: usize = 64 * 1024;
const HINT_INDENT: &str = "  ";

type Work = Box<dyn FnOnce(&mut Context) -> Result<Vec<Step>, String> + Send>;

pub enum Step {
    Run {
        title: String,
        exe: PathBuf,
        arguments: Vec<String>,
        working_directory: PathBuf,
    },
    Native {
        title: String,
        work: Work,
    },
}

impl Step {
    pub fn native(
        title: impl Into<String>,
        work: impl FnOnce(&mut Context) -> Result<(), String> + Send + 'static,
    ) -> Step {
        Step::planning(title, move |context| work(context).map(|()| Vec::new()))
    }

    pub fn planning(
        title: impl Into<String>,
        work: impl FnOnce(&mut Context) -> Result<Vec<Step>, String> + Send + 'static,
    ) -> Step {
        Step::Native {
            title: title.into(),
            work: Box::new(work),
        }
    }
}

pub struct Job {
    pub title: String,
    pub steps: Vec<Step>,
    pub log_folder: Option<PathBuf>,
    pub runner: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Done,
    Failed,
    Stopped,
}

#[derive(Default, Clone, Debug)]
pub struct After {
    pub select: Option<(Game, PathBuf)>,
    pub refresh: Vec<Game>,
    pub reveal: Option<PathBuf>,
}

#[derive(Default)]
pub struct Inbox {
    pub lines: Vec<Line>,
    pub partial: Option<(String, Instant)>,
    pub step: String,
    pub finished: Option<(Outcome, After)>,
    pub log_file: Option<PathBuf>,
}

struct Shared {
    inbox: Mutex<Inbox>,
    wake_pending: AtomicBool,
    stop_requested: AtomicBool,
    wake: Box<dyn Fn() + Send + Sync>,
    process: Mutex<Option<ProcessTree>>,
}

impl Shared {
    fn inbox(&self) -> MutexGuard<'_, Inbox> {
        self.inbox
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn process(&self) -> MutexGuard<'_, Option<ProcessTree>> {
        self.process
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn wake(&self) {
        if !self.wake_pending.swap(true, Ordering::AcqRel) {
            (self.wake)();
        }
    }

    fn stop_requested(&self) -> bool {
        self.stop_requested.load(Ordering::Acquire)
    }
}

pub struct Running {
    shared: Arc<Shared>,
    pub started: Instant,
}

impl Running {
    pub fn take_inbox(&self) -> Inbox {
        self.shared.wake_pending.store(false, Ordering::Release);
        let mut inbox = self.shared.inbox();
        Inbox {
            lines: std::mem::take(&mut inbox.lines),
            partial: inbox.partial.clone(),
            step: inbox.step.clone(),
            finished: inbox.finished.take(),
            log_file: inbox.log_file.clone(),
        }
    }

    pub fn stop(&self) {
        self.shared.stop_requested.store(true, Ordering::Release);
        if let Some(process) = self.shared.process().as_ref() {
            process.kill();
        }
    }
}

pub struct Context {
    shared: Arc<Shared>,
    log_file: Option<BufWriter<File>>,
    started: Instant,
    pub after: After,
}

impl Context {
    pub fn log(&mut self, kind: Kind, text: impl Into<String>) {
        let millis = self.millis();
        let line = Line::new(kind, text).at(millis);
        self.write_to_file(millis, format_args!("{}", line.message()));
        self.shared.inbox().lines.push(line);
        self.shared.wake();
    }

    fn log_output(&mut self, raw: &str, parser: &mut Parser) {
        let millis = self.millis();
        let (line, hint) = parser.parse(raw);
        self.write_to_file(millis, format_args!("{raw}"));
        self.shared.inbox().lines.push(line.at(millis));
        if let Some(hint) = hint {
            self.write_to_file(millis, format_args!("{HINT_INDENT}{}", hint.message()));
            self.shared.inbox().lines.push(hint.at(millis));
        }
    }

    fn millis(&self) -> u32 {
        u32::try_from(self.started.elapsed().as_millis()).unwrap_or(u32::MAX - 1)
    }

    fn write_to_file(&mut self, millis: u32, text: std::fmt::Arguments) {
        if let Some(file) = self.log_file.as_mut() {
            let time = millis_text(millis);
            let _ = writeln!(file, "[{time:>7}] {text}");
        }
    }

    fn fail(&mut self, message: impl Into<String>) -> bool {
        self.log(Kind::Error, message);
        false
    }
}

pub fn start(job: Job, wake: impl Fn() + Send + Sync + 'static) -> Running {
    let shared = Arc::new(Shared {
        inbox: Mutex::new(Inbox::default()),
        wake_pending: AtomicBool::new(false),
        stop_requested: AtomicBool::new(false),
        wake: Box::new(wake),
        process: Mutex::new(None),
    });
    let worker = shared.clone();
    let started = Instant::now();
    std::thread::Builder::new()
        .name(WORKER_THREAD.into())
        .spawn(move || run(job, worker, started))
        .expect("job thread starts");
    Running { shared, started }
}

fn run(job: Job, shared: Arc<Shared>, started: Instant) {
    let log_file = job
        .log_folder
        .as_deref()
        .and_then(|folder| open_log_file(folder, &job.title, &shared));
    let mut context = Context {
        shared: shared.clone(),
        log_file,
        started,
        after: After::default(),
    };
    let outcome = run_steps(job.steps, &job.runner, &mut context);
    match outcome {
        Outcome::Done => context.log(
            Kind::Done,
            format!("Done in {}", elapsed_text(started.elapsed())),
        ),
        Outcome::Failed => context.log(Kind::Failed, format!("Failed: {}", job.title)),
        Outcome::Stopped => context.log(Kind::Failed, "Stopped"),
    }
    if let Some(mut file) = context.log_file.take() {
        let _ = file.flush();
    }
    shared.inbox().finished = Some((outcome, context.after));
    shared.wake_pending.store(false, Ordering::Release);
    shared.wake();
}

fn run_steps(steps: Vec<Step>, runner: &str, context: &mut Context) -> Outcome {
    let shared = context.shared.clone();
    let mut queue = VecDeque::from(steps);
    while let Some(step) = queue.pop_front() {
        if shared.stop_requested() {
            return Outcome::Stopped;
        }
        let succeeded = match step {
            Step::Run {
                title,
                exe,
                arguments,
                working_directory,
            } => {
                shared.inbox().step = title;
                context.log(Kind::Step, zonetool::command_line(&exe, &arguments));
                run_process(context, &exe, &arguments, &working_directory, runner)
            }
            Step::Native { title, work } => {
                shared.inbox().step = title;
                match work(context) {
                    Ok(planned) => {
                        for step in planned.into_iter().rev() {
                            queue.push_front(step);
                        }
                        true
                    }
                    Err(message) => context.fail(message),
                }
            }
        };
        if !succeeded {
            return if shared.stop_requested() {
                Outcome::Stopped
            } else {
                Outcome::Failed
            };
        }
    }
    if shared.stop_requested() {
        Outcome::Stopped
    } else {
        Outcome::Done
    }
}

fn run_process(
    context: &mut Context,
    exe: &Path,
    arguments: &[String],
    working_directory: &Path,
    runner: &str,
) -> bool {
    let shared = context.shared.clone();
    let (mut child, mut output) =
        match process::spawn_piped(exe, arguments, working_directory, runner) {
            Ok(spawned) => spawned,
            Err(error) => {
                return context.fail(format!("Could not start {}: {error}", exe.display()));
            }
        };
    *shared.process() = Some(ProcessTree::adopt(&child));
    if shared.stop_requested() {
        if let Some(process) = shared.process().as_ref() {
            process.kill();
        }
    }

    let reported_failure = pump_output(context, &mut output);
    let status = child.wait();
    *shared.process() = None;
    if shared.stop_requested() {
        return false;
    }
    match status {
        Ok(status) if status.success() => !reported_failure,
        Ok(status) => context.fail(format!(
            "{} exited with code {}",
            platform::file_name(exe),
            exit_code_text(status)
        )),
        Err(error) => context.fail(format!("Could not wait for the process: {error}")),
    }
}

fn pump_output(context: &mut Context, output: &mut impl Read) -> bool {
    let shared = context.shared.clone();
    let mut splitter = LineSplitter::default();
    let mut parser = Parser::default();
    let mut block = vec![0u8; OUTPUT_BLOCK_BYTES];
    let mut lines = Vec::new();
    while let Ok(count @ 1..) = output.read(&mut block) {
        splitter.feed(&block[..count], |line| lines.push(line));
        for line in lines.drain(..) {
            context.log_output(&line, &mut parser);
        }
        let pending = splitter.pending();
        let mut inbox = shared.inbox();
        let unchanged = match (&inbox.partial, &pending) {
            (Some((shown, _)), Some(pending)) => shown == pending,
            (None, None) => true,
            _ => false,
        };
        if !unchanged {
            inbox.partial = pending.map(|text| (text, Instant::now()));
        }
        drop(inbox);
        shared.wake();
    }
    splitter.finish(|line| lines.push(line));
    for line in lines.drain(..) {
        context.log_output(&line, &mut parser);
    }
    shared.inbox().partial = None;
    parser.reported_failure
}

fn exit_code_text(status: ExitStatus) -> String {
    status
        .code()
        .map_or_else(|| "none".into(), |code| code.to_string())
}

pub fn elapsed_text(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub fn millis_text(millis: u32) -> String {
    elapsed_text(Duration::from_millis(u64::from(millis)))
}

fn open_log_file(folder: &Path, title: &str, shared: &Shared) -> Option<BufWriter<File>> {
    let folder = storage::log_folder(folder);
    std::fs::create_dir_all(&folder).ok()?;
    let slug: String = title
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let name = format!(
        "{}-{}.{LOG_EXTENSION}",
        platform::utc_stamp(),
        slug.trim_matches('-')
    );
    let path = folder.join(name);
    let file = File::create(&path).ok()?;
    shared.inbox().log_file = Some(path);
    remove_oldest_logs(&folder);
    Some(BufWriter::with_capacity(LOG_BUFFER_BYTES, file))
}

fn remove_oldest_logs(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut logs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| platform::has_extension(path, LOG_EXTENSION))
        .collect();
    logs.sort();
    let excess = logs.len().saturating_sub(LOG_FILES_KEPT);
    for log in &logs[..excess] {
        let _ = std::fs::remove_file(log);
    }
}
