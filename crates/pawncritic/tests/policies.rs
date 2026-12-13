// Copyright 2026 davenonymous

//! Runs every policy fixture in `tests/policies/`. A fixture starts with
//! header comments:
//!
//! ```text
//! // policy: Modern::ProhibitCloseHandle
//! // options: check_includes = true      (TOML, optional, repeatable)
//! // expect: 5 9 9                       (the lines reported, in order)
//! // fix: unsafe                         (optional: the .fixed file allows unsafe fixes)
//! // fix-fails: 7                        (optional: the lines whose fix fails, in order)
//! ```
//!
//! and runs that one policy alone, with `no critic` annotations honored.
//! A fixture `NAME.sp` or `NAME.inc` with a `NAME.fixed` next to it is
//! also fixed, and the result must equal that file byte for byte and stay
//! as it is when it is fixed again. A violation whose fix could not be
//! applied fails the fixture unless `fix-fails` lists its line, in the
//! fixed text.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pawn_core::cli::{Configured, Input};
use pawncritic::config::{Config, PolicyConfig};
use pawncritic::engine::{Catalog, FileReport, Selection, policy_pattern};
use pawncritic::fix::{FixStatus, Fixing};
use pawncritic::lua::sandbox::Limits;
use pawncritic::run::Plan;

struct Fixture {
    path: PathBuf,
    policy: String,
    options: BTreeMap<String, toml::Value>,
    expected_lines: Vec<usize>,
    unsafe_fixes: bool,
    expected_fix_failures: Vec<usize>,
}

fn fixture_files(directory: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(directory).expect("the fixture directory exists") {
        let path = entry.expect("the fixture directory is readable").path();
        if path.is_dir() {
            files.extend(fixture_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "sp" || extension == "inc") {
            files.push(path);
        }
    }
    files.sort();
    files
}

fn read_fixture(path: &Path) -> Fixture {
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut policy = None;
    let mut options = String::new();
    let mut expected_lines = None;
    let mut unsafe_fixes = false;
    let mut expected_fix_failures = Vec::new();
    let without_bom = text.trim_start_matches('\u{feff}');
    for line in without_bom.lines().take_while(|line| line.starts_with("//")) {
        let header = line.trim_start_matches('/').trim();
        if let Some(name) = header.strip_prefix("policy:") {
            policy = Some(name.trim().to_string());
        } else if let Some(option) = header.strip_prefix("options:") {
            options.push_str(option.trim());
            options.push('\n');
        } else if let Some(kind) = header.strip_prefix("fix:") {
            assert_eq!(kind.trim(), "unsafe", "{}: `// fix:` takes `unsafe`", path.display());
            unsafe_fixes = true;
        } else if let Some(lines) = header.strip_prefix("fix-fails:") {
            expected_fix_failures = line_numbers(lines, path);
        } else if let Some(lines) = header.strip_prefix("expect:") {
            expected_lines = Some(line_numbers(lines, path));
        }
    }
    let options: toml::Table =
        toml::from_str(&options).unwrap_or_else(|error| panic!("{}: options: {error}", path.display()));
    Fixture {
        path: path.to_path_buf(),
        policy: policy.unwrap_or_else(|| panic!("{}: no `// policy:` header", path.display())),
        options: options.into_iter().collect(),
        expected_lines: expected_lines.unwrap_or_else(|| panic!("{}: no `// expect:` header", path.display())),
        unsafe_fixes,
        expected_fix_failures,
    }
}

/// The line numbers of a header, separated by whitespace.
fn line_numbers(text: &str, path: &Path) -> Vec<usize> {
    text.split_whitespace()
        .map(|number| number.parse().unwrap_or_else(|_| panic!("{}: `{number}` is no line number", path.display())))
        .collect()
}

/// The report of running the fixture's policy alone on `content` (the
/// fixture file itself when `None`), fixing it when `fixing`.
fn run_fixture(fixture: &Fixture, content: Option<Vec<u8>>, fixing: bool) -> FileReport {
    let mut config = Config::default();
    config
        .policies
        .insert(fixture.policy.clone(), PolicyConfig { options: fixture.options.clone(), ..PolicyConfig::default() });
    let selection = Selection {
        single_policy: Some(policy_pattern(&format!("^{}$", regex::escape(&fixture.policy))).unwrap()),
        fixing: match (fixing, fixture.unsafe_fixes) {
            (false, _) => Fixing::Off,
            (true, false) => Fixing::On,
            (true, true) => Fixing::WithUnsafeFixes,
        },
        ..Selection::default()
    };
    let configured = Configured { path: None, config: Arc::new(config) };
    let input = Input { path: fixture.path.clone(), content };
    let plan = Plan::for_config(vec![input], &configured, &selection);
    assert!(plan.problems().is_empty(), "{}: {:?}", fixture.path.display(), plan.problems());
    let result = plan.run(1);
    assert_eq!(result.policies.len(), 1, "{}: the policy {} is unknown", fixture.path.display(), fixture.policy);
    let report = result.reports.into_iter().next().expect("one report per input");
    assert!(report.failures.is_empty(), "{}: {:?}", fixture.path.display(), report.failures);
    report
}

fn reported_lines(fixture: &Fixture) -> Vec<usize> {
    run_fixture(fixture, None, false).violations.iter().map(|violation| violation.start.line).collect()
}

/// The `.fixed` file of the fixture at `path`, if it has one.
fn fixed_file(path: &Path) -> Option<PathBuf> {
    Some(path.with_extension("fixed")).filter(|fixed| fixed.is_file())
}

/// The fixture's text after fixing, and the lines of the violations whose
/// fix failed.
fn fixed_text(fixture: &Fixture, content: Option<Vec<u8>>) -> (String, Vec<usize>) {
    let report = run_fixture(fixture, content, true);
    let failed_lines = report
        .violations
        .iter()
        .filter(|violation| matches!(violation.fix.as_ref().map(|fix| fix.status), Some(FixStatus::Failed(_))))
        .map(|violation| violation.start.line)
        .collect();
    (report.source.expect("a checked file has its source").text_as_read(), failed_lines)
}

fn fixture_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/policies")
}

#[test]
fn every_fixture_reports_the_expected_lines() {
    let mut failures = Vec::new();
    for path in fixture_files(&fixture_directory()) {
        let fixture = read_fixture(&path);
        let reported = reported_lines(&fixture);
        if reported != fixture.expected_lines {
            failures.push(format!(
                "{}: expected lines {:?}, reported {reported:?}",
                path.display(),
                fixture.expected_lines
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_fixture_with_a_fixed_file_is_fixed_to_it() {
    let mut failures = Vec::new();
    for path in fixture_files(&fixture_directory()) {
        let fixture = read_fixture(&path);
        let Some(fixed_path) = fixed_file(&path) else {
            if !fixture.expected_fix_failures.is_empty() {
                failures.push(format!("{}: `// fix-fails:` needs a .fixed file", path.display()));
            }
            continue;
        };
        let expected = std::fs::read(&fixed_path).expect("the .fixed file is readable");
        let expected = String::from_utf8(expected).expect("a .fixed file is UTF-8");
        let (fixed, failed_lines) = fixed_text(&fixture, None);
        if fixed != expected {
            failures.push(format!("{}: fixed to\n{fixed}\nexpected\n{expected}", path.display()));
            continue;
        }
        if failed_lines != fixture.expected_fix_failures {
            failures.push(format!(
                "{}: the fixes of lines {failed_lines:?} failed, expected {:?}",
                path.display(),
                fixture.expected_fix_failures
            ));
        }
        let (fixed_again, _) = fixed_text(&fixture, Some(expected.clone().into_bytes()));
        if fixed_again != expected {
            failures.push(format!("{}: fixing it again gives\n{fixed_again}", fixed_path.display()));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn every_built_in_policy_with_fixes_has_a_fixed_fixture() {
    let fixed: BTreeSet<String> = fixture_files(&fixture_directory())
        .iter()
        .filter(|path| fixed_file(path).is_some())
        .map(|path| read_fixture(path).policy)
        .collect();
    let (catalog, _) = Catalog::load(&[], Limits::default());
    let missing: Vec<&str> = catalog
        .entries()
        .iter()
        .filter(|entry| entry.info.fixes.is_some())
        .map(|entry| entry.info.name.as_str())
        .filter(|name| !fixed.contains(*name))
        .collect();
    assert!(missing.is_empty(), "policies with fixes but without a .fixed fixture: {missing:?}");
}

#[test]
fn the_fix_column_of_the_policy_table_matches_the_policies() {
    let documentation = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/pawncritic.md");
    let text = std::fs::read_to_string(&documentation).expect("docs/pawncritic.md exists");
    let (catalog, _) = Catalog::load(&[], Limits::default());
    let mut wrong = Vec::new();
    for entry in catalog.entries() {
        let name = &entry.info.name;
        let row = format!("| `{name}` |");
        let Some(line) = text.lines().find(|line| line.starts_with(&row)) else { continue };
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let documented = cells.get(4).copied().unwrap_or_default();
        let declared = entry.info.fixes.map_or("", |fixes| fixes.name());
        if documented != declared {
            wrong.push(format!("{name}: the Fix column says `{documented}`, the policy declares `{declared}`"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_built_in_policy_has_a_fixture() {
    let covered: BTreeSet<String> =
        fixture_files(&fixture_directory()).iter().map(|path| read_fixture(path).policy).collect();
    let (catalog, problems) = Catalog::load(&[], Limits::default());
    assert!(problems.is_empty(), "{problems:?}");
    let missing: Vec<&str> = catalog
        .entries()
        .iter()
        .map(|entry| entry.info.name.as_str())
        .filter(|name| !covered.contains(*name))
        .collect();
    assert!(missing.is_empty(), "policies without a fixture: {missing:?}");
}

#[test]
fn every_built_in_policy_is_documented() {
    let documentation = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/pawncritic.md");
    let text = std::fs::read_to_string(&documentation).expect("docs/pawncritic.md exists");
    let (catalog, _) = Catalog::load(&[], Limits::default());
    let missing: Vec<&str> = catalog
        .entries()
        .iter()
        .map(|entry| entry.info.name.as_str())
        .filter(|name| !text.contains(&format!("| `{name}` |")))
        .collect();
    assert!(missing.is_empty(), "policies missing from the table in docs/pawncritic.md: {missing:?}");
}

#[test]
fn a_long_run_of_spaces_inside_a_line_costs_linear_time() {
    let policy = "CodeLayout::ProhibitTrailingWhitespace";
    let selection =
        Selection { single_policy: Some(policy_pattern(&format!("^{policy}$")).unwrap()), ..Selection::default() };
    let line = format!("int g_Value ={}1;\n", " ".repeat(200_000));
    let input = Input { path: PathBuf::from("spaces.sp"), content: Some(line.into_bytes()) };
    let plan = Plan::for_config(vec![input], &Configured::defaults(), &selection);
    assert!(plan.problems().is_empty(), "{:?}", plan.problems());

    let reports = plan.run(1).reports;

    assert!(reports[0].failures.is_empty(), "{:?}", reports[0].failures);
    assert!(reports[0].violations.is_empty(), "{:?}", reports[0].violations);
}
