//! Runs one script: JavaScript on QuickJS, with the objects of `prelude.js` and the state of a [`Session`].
//!
//! The script is the body of an async function, as in today's LibreSprite server: `await` and `return` work at
//! the top level. Each run starts with no open sprite. A run has a time limit and a memory limit.

mod host;
pub mod session;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rquickjs::context::EvalOptions;
use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Function, Object, Promise, Runtime, Value};

pub use session::{Saved, Selection, Session};

const PRELUDE: &str = include_str!("prelude.js");
pub const DEFAULT_TIME_LIMIT: Duration = Duration::from_secs(60);
/// The memory of the JavaScript part of one run. The pictures of the sprites are not in this number.
const MEMORY_LIMIT: usize = 1 << 30;
const SCRIPT_STACK: usize = 4 << 20;
const THREAD_STACK: usize = 64 << 20;
/// A source line in an error message has this number of characters at most.
const EXCERPT: usize = 160;

#[derive(Clone, Debug)]
pub struct RunOptions {
    /// The folder for a relative path. `None`: a relative path is an error.
    pub base_dir: Option<PathBuf>,
    pub time_limit: Duration,
    /// The folders that the script can read and write. The default is no limit.
    pub access: crate::access::Access,
}

impl Default for RunOptions {
    fn default() -> Self {
        RunOptions {
            base_dir: None,
            time_limit: DEFAULT_TIME_LIMIT,
            access: crate::access::Access::default(),
        }
    }
}

/// What one run gave.
pub struct Run {
    /// What the script printed, and the value that it returned.
    pub output: String,
    /// The error that stopped the script, with its line.
    pub error: Option<String>,
    /// The sprites that the script saved.
    pub saved: Vec<Saved>,
    /// What a file read could not keep.
    pub notes: Vec<String>,
}

impl Run {
    /// The whole result as text: the output, the notes, then the error.
    pub fn text(&self) -> String {
        let mut text = self.output.clone();
        for note in &self.notes {
            text.push_str(&format!("Note: {note}\n"));
        }
        if let Some(error) = &self.error {
            text.push_str(error);
            text.push('\n');
        }
        text
    }

    fn broken(error: String) -> Run {
        Run {
            output: String::new(),
            error: Some(format!("Error: {error}")),
            saved: Vec::new(),
            notes: Vec::new(),
        }
    }
}

/// The parts of a JavaScript error.
struct Failure {
    name: String,
    message: String,
    stack: String,
}

impl Failure {
    /// Reads a value that a script threw. `None`: the value is not an Error.
    fn of(value: &Value<'_>) -> Option<Failure> {
        let object = value.as_object()?;
        let message: String = object.get("message").ok()?;
        Some(Failure {
            name: object.get("name").unwrap_or_default(),
            message,
            stack: object.get("stack").unwrap_or_default(),
        })
    }
}

/// The line and the column of the script in a stack trace. The script is line 2 of the function around it.
fn position(stack: &str, lines: usize) -> Option<(usize, usize)> {
    for frame in stack.lines() {
        let Some(at) = frame.find("script:") else { continue };
        let mut numbers = frame[at + "script:".len()..].split(|c: char| !c.is_ascii_digit());
        let Some(Ok(line)) = numbers.next().map(str::parse::<usize>) else {
            continue;
        };
        let column = numbers.next().and_then(|text| text.parse::<usize>().ok()).unwrap_or(1);
        if line >= 2 {
            return Some(((line - 1).min(lines.max(1)), column));
        }
    }
    None
}

/// A source line for an error message. A long line gives the part around the column.
fn excerpt(line: &str, column: usize) -> String {
    let line = line.trim_end();
    let count = line.chars().count();
    if count <= EXCERPT {
        return line.to_string();
    }
    let start = column.saturating_sub(EXCERPT / 2).min(count - EXCERPT);
    let part: String = line.chars().skip(start).take(EXCERPT).collect();
    format!(
        "{}{part}{}",
        if start > 0 { "..." } else { "" },
        if start + EXCERPT < count { "..." } else { "" }
    )
}

/// The error text of a run, in the one form: the place, the cause, then the source line.
fn report(source: &str, failure: &Failure, note: &str) -> String {
    let cause = match (failure.name.is_empty(), failure.message.is_empty()) {
        (true, _) => failure.message.clone(),
        (false, true) => failure.name.clone(),
        (false, false) => format!("{}: {}", failure.name, failure.message),
    };
    match position(&failure.stack, source.lines().count()) {
        Some((line, column)) => {
            let text = source.lines().nth(line - 1).unwrap_or("");
            format!(
                "Error at line {line}, column {column}: {cause}{note}\n  {line} | {}",
                excerpt(text, column)
            )
        }
        None => format!("Error: {cause}{note}"),
    }
}

/// Runs a script to its end. The run has its own thread: a script with deep calls needs a large stack.
pub fn run(source: &str, options: &RunOptions) -> Run {
    let (source, options) = (source.to_string(), options.clone());
    let worker = std::thread::Builder::new()
        .name("script".into())
        .stack_size(THREAD_STACK)
        .spawn(move || run_here(&source, &options));
    match worker.map(|handle| handle.join()) {
        Ok(Ok(run)) => run,
        Ok(Err(_)) => Run::broken("the engine stopped with an internal error while the script ran".into()),
        Err(error) => Run::broken(format!("the engine could not start a thread for the script: {error}")),
    }
}

fn run_here(source: &str, options: &RunOptions) -> Run {
    let session = Rc::new(RefCell::new(Session::new(options.base_dir.clone(), options.access.clone())));
    let error = match execute(source, options, &session) {
        Ok(error) => error,
        Err(error) => Some(format!("Error: the script engine did not start: {error}")),
    };
    let mut session = session.borrow_mut();
    Run {
        output: session.take_output(),
        error,
        saved: std::mem::take(&mut session.saved),
        notes: std::mem::take(&mut session.notes),
    }
}

fn execute(source: &str, options: &RunOptions, session: &host::Shared) -> rquickjs::Result<Option<String>> {
    let runtime = Runtime::new()?;
    runtime.set_memory_limit(MEMORY_LIMIT);
    runtime.set_max_stack_size(SCRIPT_STACK);

    let deadline = Instant::now() + options.time_limit;
    let timed_out = Rc::new(Cell::new(false));
    let flag = timed_out.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || {
        let over = Instant::now() >= deadline;
        if over {
            flag.set(true);
        }
        over
    })));

    // A Promise that fails with no handler. A handler that comes later takes the Promise off the list.
    let rejected: Rc<Rejected> = Rc::new(RefCell::new(Vec::new()));
    let list = rejected.clone();
    runtime.set_host_promise_rejection_tracker(Some(Box::new(move |_ctx, promise, reason, handled| {
        // SAFETY: the pointer is only a number that tells one Promise from another. Nothing reads through it.
        let id = unsafe { rquickjs::qjs::JS_VALUE_GET_PTR(promise.as_raw()) } as usize;
        let mut list = list.borrow_mut();
        if handled {
            list.retain(|(other, _)| *other != id);
        } else {
            list.push((id, Failure::of(&reason)));
        }
    })));

    let context = Context::full(&runtime)?;
    context.with(|ctx| run_in(&ctx, source, options, session, &timed_out, &rejected))
}

type Rejected = RefCell<Vec<(usize, Option<Failure>)>>;

fn run_in<'js>(
    ctx: &Ctx<'js>,
    source: &str,
    options: &RunOptions,
    session: &host::Shared,
    timed_out: &Cell<bool>,
    rejected: &Rejected,
) -> rquickjs::Result<Option<String>> {
    let host = host::natives(ctx, session)?;
    let mut prelude = EvalOptions::default();
    prelude.strict = false;
    prelude.filename = Some("engine".into());
    let install: Function = ctx.eval_with_options(PRELUDE, prelude)?;
    let hooks: Object = install.call((host,))?;
    let show: Function = hooks.get("show")?;
    let shown = |value: Value<'js>| show.call::<_, String>((value,)).unwrap_or_else(|_| "a value".into());

    let wrapped = format!("(async function () {{\n{source}\n}})()");
    let mut script = EvalOptions::default();
    // Real scripts set variables that they did not declare, so the script is not in strict mode.
    script.strict = false;
    script.filename = Some("script".into());
    let outcome = (|| {
        let promise: Promise = ctx.eval_with_options(wrapped, script)?;
        promise.finish::<Value>()
    })()
    .catch(ctx);

    let limit = options.time_limit.as_secs_f64();
    // The message has no line: QuickJS records the place of a frame at a call, not inside a loop, so the line
    // of a stopped loop can be wrong.
    let stopped = || {
        format!(
            "Error: the script did not finish within {limit} s, and the engine stopped it. The usual cause is a loop that does not end."
        )
    };
    let error = match outcome {
        Ok(value) => {
            if !value.is_undefined() {
                let text = shown(value);
                session.borrow_mut().log(&text);
            }
            // Work that the script started and did not await runs to its end, as in LibreSprite.
            // A job that throws stops the queue once: the loop goes on with the jobs that are left.
            while ctx.drain_jobs().is_err() && !timed_out.get() {}
            if timed_out.get() {
                Some(stopped())
            } else {
                rejected.borrow().first().map(|(_, failure)| match failure {
                    Some(failure) => report(source, failure, " (in a Promise that the script did not await)"),
                    None => "Error: a Promise failed with a value that is not an Error, and the script did not await it".into(),
                })
            }
        }
        Err(CaughtError::Exception(exception)) => {
            let failure = Failure {
                name: exception.as_object().get("name").unwrap_or_default(),
                message: exception.message().unwrap_or_default(),
                stack: exception.stack().unwrap_or_default(),
            };
            if timed_out.get() {
                Some(stopped())
            } else if failure.message.contains("out of memory") {
                Some(report(
                    source,
                    &failure,
                    &format!(": the JavaScript part of a run has {} MB", MEMORY_LIMIT >> 20),
                ))
            } else {
                Some(report(source, &failure, ""))
            }
        }
        Err(CaughtError::Value(value)) => {
            if timed_out.get() {
                Some(stopped())
            } else {
                let text = match value.as_string().and_then(|text| text.to_string().ok()) {
                    Some(text) => format!("{text:?}"),
                    None => shown(value),
                };
                Some(format!(
                    "Error: the script threw the value {text}. Throw an Error to get the line: throw new Error(\"...\")"
                ))
            }
        }
        Err(CaughtError::Error(error)) => {
            if timed_out.get() {
                Some(stopped())
            } else if matches!(error, rquickjs::Error::WouldBlock) {
                Some("Error: the script waits for a Promise that never settles".into())
            } else {
                Some(format!("Error: {error}"))
            }
        }
    };
    Ok(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_position_is_the_first_frame_of_the_script() {
        let stack = "    at get (engine:95:15)\n    at <anonymous> (script:4:11)\n    at <eval> (script:1:1)\n";
        assert_eq!(position(stack, 10), Some((3, 11)));
        assert_eq!(position("    at script:3:5\n", 10), Some((2, 5)));
        assert_eq!(position("    at get (engine:95:15)\n", 10), None);
        // A syntax error at the end of the text is at the last line of the script.
        assert_eq!(position("    at script:9:1\n", 4), Some((4, 1)));
    }

    #[test]
    fn a_long_source_line_gives_the_part_around_the_column() {
        let line = "x".repeat(100) + "HERE" + &"y".repeat(400);
        let part = excerpt(&line, 101);
        assert!(part.contains("HERE") && part.chars().count() <= EXCERPT + 6, "{part}");
        assert_eq!(excerpt("  short line  ", 3), "  short line");
    }
}
