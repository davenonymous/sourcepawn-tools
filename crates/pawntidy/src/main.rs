// Copyright 2026 davenonymous

//! The `pawntidy` command.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use clap::{Parser, ValueEnum};
use pawn_core::ParsedFile;
use pawn_core::cli::changes::{self, ChangedFile};
use pawn_core::cli::{
    ColorWhen, ConfigCache, ConfigChoice, Configured, Input, InputSource, default_threads, parse_jobs, write_stdout,
};
use pawn_core::discover::DiscoverOptions;
use pawn_core::terminal::printable;
use pawntidy::{KeptRegion, Style};
use serde_json::json;

const EXIT_CHANGES: u8 = 1;
const EXIT_ERROR: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum OutputFormat {
    Human,
    Json,
}

/// A formatter for SourcePawn, in the spirit of perltidy.
///
/// Indents with tabs (four columns wide) or, as a .pawntidy.toml chooses, spaces, aligns continued
/// lines with spaces after the indentation, puts opening braces at the end of their line, wraps
/// every body of a condition or loop in braces and breaks lines longer than the limit (120 columns
/// by default). A .pawntidy.toml sets the rest.
///
/// Without --write, --check or --diff the formatted file is printed. Exit status: 0 on success,
/// 1 when --check or --diff found files that would change, 2 on errors.
#[derive(Debug, Parser)]
#[command(name = "pawntidy", version, max_term_width = 100)]
struct Arguments {
    /// Files and directories to format; directories are searched for .sp and .inc files. `-`
    /// reads standard input. Without paths, the current directory is used.
    paths: Vec<PathBuf>,

    /// Rewrite the files that change, in place.
    #[arg(short, long, conflicts_with_all = ["check", "diff"])]
    write: bool,
    /// Change nothing; list the files that would change and exit with 1 if there are any.
    #[arg(short, long, conflicts_with = "diff")]
    check: bool,
    /// Change nothing; print the changes as a unified diff and exit with 1 if there are any.
    #[arg(short, long)]
    diff: bool,

    /// Use this configuration file for every file instead of the nearest .pawntidy.toml or
    /// pawntidy.toml.
    #[arg(long, value_name = "FILE", conflicts_with = "no_config")]
    config: Option<PathBuf>,
    /// Use no configuration file: the default style.
    #[arg(long)]
    no_config: bool,
    /// Print the style that applies to the first path (or the current directory; for `-` with
    /// --stdin-filename, to that name) as TOML.
    #[arg(long)]
    print_style: bool,

    /// The name standard input is formatted under: it decides the configuration file and
    /// appears in messages.
    #[arg(long, value_name = "NAME")]
    stdin_filename: Option<PathBuf>,
    /// Also format files that .gitignore and .ignore files leave out, and hidden files.
    #[arg(long)]
    no_ignore: bool,
    /// How many files to format at once, at least 1; the default is the number of processors.
    #[arg(short, long, value_name = "N", value_parser = parse_jobs)]
    jobs: Option<usize>,

    /// How --check, --diff and --write report: human, or json for tools.
    #[arg(short, long, value_name = "FORMAT", default_value = "human")]
    format: OutputFormat,
    /// Color the diff: auto (when standard output is a terminal, NO_COLOR is unset or empty and
    /// TERM is not dumb), always or never.
    #[arg(long, value_name = "WHEN", default_value = "auto")]
    color: ColorWhen,
    /// Leave out the summary line and the list of rewritten files.
    #[arg(short, long)]
    quiet: bool,
}

/// A file to format and its style.
type Job = (Input, Arc<Style>);

/// What became of one file.
struct Outcome {
    path: PathBuf,
    result: Result<FormattedFile, Unformatted>,
    /// Why --write could not write the formatted text.
    write_error: Option<String>,
}

/// A formatted file: its text as read and as formatted, and the lines
/// kept as they are.
struct FormattedFile {
    file: ChangedFile,
    kept: Vec<KeptRegion>,
}

/// A file that could not be read or formatted.
struct Unformatted {
    error: String,
    /// The text as read; `None` when the file could not be read.
    original: Option<String>,
}

impl Outcome {
    fn formatted(&self) -> Option<&FormattedFile> {
        self.result.as_ref().ok()
    }

    /// Why the file could not be formatted or written.
    fn error(&self) -> Option<&str> {
        let unformatted = self.result.as_ref().err().map(|unformatted| unformatted.error.as_str());
        unformatted.or(self.write_error.as_deref())
    }

    /// Whether formatting changes the file and nothing failed: the file
    /// would change, or with --write, was rewritten.
    fn changes(&self) -> bool {
        self.error().is_none() && self.formatted().is_some_and(|formatted| formatted.file.is_changed())
    }

    /// What printing the result writes: the formatted text, or the text as
    /// read when it could not be formatted.
    fn printed_text(&self) -> Option<&str> {
        match &self.result {
            Ok(formatted) => Some(&formatted.file.changed),
            Err(unformatted) => unformatted.original.as_deref(),
        }
    }
}

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    match run(&arguments) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            report_error(&message);
            ExitCode::from(EXIT_ERROR)
        }
    }
}

fn report_error(message: &str) {
    pawn_core::cli::report_error("pawntidy", message);
}

fn run(arguments: &Arguments) -> Result<u8, String> {
    let choice = ConfigChoice::from_options(arguments.config.as_deref(), arguments.no_config);
    let mut styles = ConfigCache::<Style>::new(choice).map_err(|error| error.to_string())?;
    if arguments.print_style {
        let anchor = style_anchor(arguments);
        let configured = if anchor.is_dir() { styles.for_directory(&anchor) } else { styles.for_file(&anchor) };
        write_stdout(&style_toml(&configured.map_err(|error| error.to_string())?), false)?;
        return Ok(0);
    }
    let inputs = collect_inputs(arguments)?;
    let prints_result = !(arguments.write || arguments.check || arguments.diff);
    if prints_result && inputs.len() > 1 {
        return Err(
            "printing the formatted text works on one file; use --write, --check or --diff for several".to_string()
        );
    }
    let mut jobs = Vec::with_capacity(inputs.len());
    for input in inputs {
        let style = styles.for_file(&input.path).map_err(|error| error.to_string())?.config;
        jobs.push((input, style));
    }
    let threads = arguments.jobs.unwrap_or_else(default_threads);
    let mut outcomes = format_all(jobs, threads);

    for outcome in &outcomes {
        match &outcome.result {
            Err(unformatted) => report_error(&unformatted.error),
            Ok(formatted) => {
                for region in &formatted.kept {
                    let (first, last) = (region.first_line, region.last_line);
                    let lines = if first == last { format!("line {first}") } else { format!("lines {first}-{last}") };
                    eprintln!(
                        "pawntidy: warning: {}: {lines} kept as they are; {}",
                        printable(&outcome.path.display().to_string()),
                        region.reason.describe()
                    );
                }
            }
        }
    }

    if prints_result {
        if let Some(text) = outcomes.first().and_then(Outcome::printed_text) {
            write_stdout(text, false)?;
        }
        return Ok(if outcomes.iter().any(|outcome| outcome.error().is_some()) { EXIT_ERROR } else { 0 });
    }

    if arguments.write {
        outcomes = outcomes.into_iter().map(|outcome| write_changed(outcome, arguments.quiet)).collect();
    }
    let had_errors = outcomes.iter().any(|outcome| outcome.error().is_some());
    let changed: Vec<&Outcome> = outcomes.iter().filter(|outcome| outcome.changes()).collect();
    if arguments.format == OutputFormat::Json {
        write_stdout(&json_report(&outcomes, arguments.diff), false)?;
    } else if arguments.diff {
        let files = changed.iter().filter_map(|outcome| outcome.formatted()).map(|formatted| &formatted.file);
        changes::print_diffs(files, arguments.color.is_enabled())?;
    } else if arguments.check {
        let mut text = String::new();
        for outcome in &changed {
            text.push_str(&format!("would reformat {}\n", printable(&outcome.path.display().to_string())));
        }
        write_stdout(&text, false)?;
    }
    if !arguments.quiet && arguments.format == OutputFormat::Human {
        eprintln!("{}", summary(&outcomes, changed.len(), arguments.write));
    }
    let reports_changes = (arguments.check || arguments.diff) && !changed.is_empty();
    Ok(if had_errors {
        EXIT_ERROR
    } else if reports_changes {
        EXIT_CHANGES
    } else {
        0
    })
}

/// The path --print-style reports the style for: the first path, the name
/// of standard input for `-`, or the current directory.
fn style_anchor(arguments: &Arguments) -> PathBuf {
    match (arguments.paths.first(), &arguments.stdin_filename) {
        (None, _) => PathBuf::from("."),
        (Some(path), Some(name)) if path.as_os_str() == "-" => name.clone(),
        (Some(path), _) => path.clone(),
    }
}

fn collect_inputs(arguments: &Arguments) -> Result<Vec<Input>, String> {
    let source = InputSource::from_arguments(&arguments.paths, arguments.stdin_filename.as_deref())
        .map_err(|error| error.to_string())?;
    if arguments.write && matches!(source, InputSource::Stdin { .. }) {
        return Err("--write cannot rewrite standard input; leave it out to print the result".to_string());
    }
    let options = DiscoverOptions { respect_ignore_files: !arguments.no_ignore };
    source.collect(options, std::io::stdin().lock()).map_err(|error| error.to_string())
}

fn format_one(input: &Input, style: &Style) -> Outcome {
    let path = input.path.clone();
    let source = match input.load() {
        Ok(source) => source,
        Err(error) => {
            let unformatted = Unformatted { error: error.to_string(), original: None };
            return Outcome { path, result: Err(unformatted), write_error: None };
        }
    };
    let original = source.text_as_read();
    let result = match pawntidy::format_parsed(&ParsedFile::parse(source), style) {
        Ok(formatted) => {
            let file = ChangedFile { path: path.clone(), original, changed: formatted.text };
            Ok(FormattedFile { file, kept: formatted.kept })
        }
        Err(error) => Err(Unformatted { error: error.to_string(), original: Some(original) }),
    };
    Outcome { path, result, write_error: None }
}

fn format_all(jobs: Vec<Job>, threads: usize) -> Vec<Outcome> {
    let jobs: Vec<Mutex<Option<Job>>> = jobs.into_iter().map(|job| Mutex::new(Some(job))).collect();
    let outcomes: Mutex<Vec<Option<Outcome>>> = Mutex::new((0..jobs.len()).map(|_| None).collect());
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, jobs.len().max(1)) {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(slot) = jobs.get(index) else { break };
                    let (input, style) =
                        slot.lock().expect("no job lock is poisoned").take().expect("every job is taken once");
                    let outcome = format_one(&input, &style);
                    outcomes.lock().expect("no outcome lock is poisoned")[index] = Some(outcome);
                }
            });
        }
    });
    outcomes
        .into_inner()
        .expect("all threads have finished")
        .into_iter()
        .map(|outcome| outcome.expect("every job ran"))
        .collect()
}

/// Rewrites the file of `outcome` if it changes (see
/// [`ChangedFile::write`]). A file that cannot be written comes back with
/// its `write_error`.
fn write_changed(outcome: Outcome, quiet: bool) -> Outcome {
    let Some(formatted) = outcome.formatted().filter(|_| outcome.changes()) else { return outcome };
    if let Err(error) = formatted.file.write() {
        report_error(&error);
        return Outcome { write_error: Some(error), ..outcome };
    }
    if !quiet {
        eprintln!("reformatted {}", printable(&outcome.path.display().to_string()));
    }
    outcome
}

fn json_report(outcomes: &[Outcome], with_diff: bool) -> String {
    let files: Vec<serde_json::Value> = outcomes
        .iter()
        .map(|outcome| {
            let kept: Vec<serde_json::Value> = outcome
                .formatted()
                .map(|formatted| {
                    formatted
                        .kept
                        .iter()
                        .map(|region| json!({ "first_line": region.first_line, "last_line": region.last_line, "reason": region.reason.name() }))
                        .collect()
                })
                .unwrap_or_default();
            let mut entry = json!({
                "path": outcome.path.display().to_string(),
                "changed": outcome.changes(),
                "kept": kept,
                "error": outcome.error(),
            });
            if let Some(formatted) = outcome.formatted().filter(|_| with_diff && outcome.changes()) {
                entry["diff"] = json!(formatted.file.diff());
            }
            entry
        })
        .collect();
    let mut text =
        serde_json::to_string_pretty(&json!({ "version": 1, "files": files })).expect("JSON values always serialize");
    text.push('\n');
    text
}

fn summary(outcomes: &[Outcome], changed: usize, wrote: bool) -> String {
    let failed = outcomes.iter().filter(|outcome| outcome.error().is_some()).count();
    let files = |count: usize| if count == 1 { "1 file".to_string() } else { format!("{count} files") };
    let verb = if wrote { "reformatted" } else { "would be reformatted" };
    let mut text = format!("{} {verb}, {} left unchanged", files(changed), files(outcomes.len() - changed - failed));
    if failed > 0 {
        text.push_str(&format!(", {} failed", files(failed)));
    }
    text.push('.');
    text
}

/// The style of --print-style, after a comment that says where it comes
/// from.
fn style_toml(configured: &Configured<Style>) -> String {
    let source = match &configured.path {
        Some(path) => format!("# from {}\n", printable(&path.display().to_string())),
        None => "# the default style; no .pawntidy.toml applies\n".to_string(),
    };
    format!("{source}{}", configured.config.to_toml())
}
