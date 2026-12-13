// Copyright 2026 davenonymous

//! The `pawncritic` command: exit codes, output formats, standard input,
//! configuration files and fixing.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const CLEAN: &str = "#pragma semicolon 1\n#pragma newdecls required\n\nint g_count;\n";
const LEGACY: &str = "#pragma semicolon 1\n#pragma newdecls required\n\nvoid f(ArrayList h) {\n\tCloseHandle(h);\n}\n";

fn pawncritic(arguments: &[&str], directory: &Path, stdin: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pawncritic"));
    command
        .args(arguments)
        .current_dir(directory)
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("pawncritic starts");
    if let Some(text) = stdin {
        child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    }
    drop(child.stdin.take());
    child.wait_with_output().expect("pawncritic finishes")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    for (name, content) in files {
        let path = directory.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    directory
}

#[test]
fn exit_codes_tell_clean_violations_and_errors_apart() {
    let directory = project(&[("clean.sp", CLEAN), ("legacy.sp", LEGACY)]);
    assert_eq!(pawncritic(&["clean.sp"], directory.path(), None).status.code(), Some(0));
    let legacy = pawncritic(&["legacy.sp"], directory.path(), None);
    assert_eq!(legacy.status.code(), Some(1));
    let text = stdout(&legacy);
    assert!(
        text.contains("legacy.sp:5:2: [4] `CloseHandle()` is superseded by `delete`  Modern::ProhibitCloseHandle"),
        "{text}"
    );
    assert!(text.contains("= hint: delete h;"), "{text}");
    assert!(
        text.ends_with("1 violation in 1 of 1 file (1 of severity 4).\n1 violation can be fixed with --fix.\n"),
        "{text}"
    );
    assert_eq!(pawncritic(&["missing.sp"], directory.path(), None).status.code(), Some(2));
}

#[test]
fn machine_formats_are_well_formed() {
    let directory = project(&[("legacy.sp", LEGACY)]);
    let json: serde_json::Value =
        serde_json::from_slice(&pawncritic(&["-f", "json", "legacy.sp"], directory.path(), None).stdout).unwrap();
    let violation = &json["violations"][0];
    assert_eq!(
        (violation["policy"].as_str(), violation["line"].as_u64(), violation["column"].as_u64()),
        (Some("Modern::ProhibitCloseHandle"), Some(5), Some(2))
    );

    let lsp: serde_json::Value =
        serde_json::from_slice(&pawncritic(&["-f", "lsp", "legacy.sp"], directory.path(), None).stdout).unwrap();
    assert!(lsp[0]["uri"].as_str().unwrap().starts_with("file:///"));
    assert_eq!(lsp[0]["diagnostics"][0]["range"]["start"], serde_json::json!({ "line": 4, "character": 1 }));
    assert_eq!(lsp[0]["diagnostics"][0]["severity"], 2);

    let sarif: serde_json::Value =
        serde_json::from_slice(&pawncritic(&["-f", "sarif", "legacy.sp"], directory.path(), None).stdout).unwrap();
    assert_eq!(sarif["version"], "2.1.0");
    assert_eq!(sarif["runs"][0]["results"][0]["ruleId"], "Modern::ProhibitCloseHandle");

    let gcc = stdout(&pawncritic(&["-f", "gcc", "legacy.sp"], directory.path(), None));
    assert_eq!(
        gcc,
        "legacy.sp:5:2: warning: `CloseHandle()` is superseded by `delete` [Modern::ProhibitCloseHandle]\n"
    );
    let github = stdout(&pawncritic(&["-f", "github", "legacy.sp"], directory.path(), None));
    assert!(github.starts_with("::warning file=legacy.sp,line=5,col=2,"), "{github}");
    let checkstyle = stdout(&pawncritic(&["-f", "checkstyle", "legacy.sp"], directory.path(), None));
    assert!(checkstyle.contains("<error line=\"5\" column=\"2\" severity=\"warning\""), "{checkstyle}");
    let template = stdout(&pawncritic(&["--template", "%f|%l|%c|%s|%p", "legacy.sp"], directory.path(), None));
    assert_eq!(template, "legacy.sp|5|2|4|Modern::ProhibitCloseHandle\n");
}

#[test]
fn standard_input_takes_the_kind_and_config_of_its_name() {
    let directory = project(&[("sub/.pawncritic.toml", "severity = 5\n")]);
    let legacy_without_pragmas = "void f(Handle h) {\n\tCloseHandle(h);\n}\n";
    let as_plugin = pawncritic(
        &["--stdin-filename", "plugin.sp", "-f", "gcc", "-"],
        directory.path(),
        Some(legacy_without_pragmas),
    );
    assert!(stdout(&as_plugin).contains("[Modern::RequireNewDecls]"));
    let as_include = pawncritic(
        &["--stdin-filename", "plugin.inc", "-f", "gcc", "-"],
        directory.path(),
        Some(legacy_without_pragmas),
    );
    assert!(!stdout(&as_include).contains("[Modern::RequireNewDecls]"));
    let configured = pawncritic(
        &["--stdin-filename", "sub/plugin.sp", "-f", "gcc", "-"],
        directory.path(),
        Some(legacy_without_pragmas),
    );
    assert_eq!(configured.status.code(), Some(0), "{}", stdout(&configured));
}

#[test]
fn the_nearest_configuration_applies() {
    let directory = project(&[
        (".pawncritic.toml", "[policies.\"Modern::ProhibitCloseHandle\"]\nseverity = 1\n"),
        ("a/legacy.sp", LEGACY),
        ("b/.pawncritic.toml", "severity = 4\n"),
        ("b/legacy.sp", LEGACY),
    ]);
    let output = stdout(&pawncritic(&["-f", "gcc", "."], directory.path(), None)).replace('\\', "/");
    assert!(!output.contains("a/legacy.sp"), "{output}");
    assert!(output.contains("b/legacy.sp:5:2"), "{output}");
}

#[test]
fn mistakes_in_configuration_files_stop_the_run() {
    let directory = project(&[(".pawncritic.toml", "severty = 3\n"), ("clean.sp", CLEAN)]);
    let output = pawncritic(&["clean.sp"], directory.path(), None);
    assert_eq!(output.status.code(), Some(2));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(errors.contains(".pawncritic.toml") && errors.contains("severty"), "{errors}");
    assert!(errors.contains("\n1 | severty = 3"), "the TOML error keeps its lines: {errors:?}");
}

#[test]
fn policies_can_be_listed_and_explained() {
    let directory = project(&[]);
    let list = stdout(&pawncritic(&["--list"], directory.path(), None));
    assert!(list.lines().any(|line| line.starts_with("* 4 Modern::ProhibitCloseHandle")), "{list}");
    assert!(list.lines().any(|line| line.starts_with("  1 NamingConventions::RequireGlobalPrefix")), "{list}");
    let explanation = stdout(&pawncritic(&["--explain", "ProhibitDeepNesting"], directory.path(), None));
    assert!(
        explanation.contains("Severity: 3 (harsh)") && explanation.contains("max_depth (integer, default 3)"),
        "{explanation}"
    );
}

#[test]
fn control_characters_never_reach_the_terminal() {
    let hostile = "#pragma semicolon 1\n#pragma newdecls required\n\n\
                   void f(ArrayList h) {\n\tCloseHandle(h); char s[] = \"\x1b]0;owned\x07\x1b[2J\";\n}\n\
                   int g_broken = \x1b[2J;\n";
    let directory = project(&[("hostile.sp", hostile)]);
    let output = pawncritic(&["--color", "always", "--brutal", "hostile.sp"], directory.path(), None);
    let text = stdout(&output);
    assert!(text.contains("CloseHandle"), "{text}");
    assert!(text.contains("RequireParsableCode"), "{text}");
    assert!(!text.contains("\x1b]") && !text.contains("\x1b[2J"), "{text:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!stderr.contains('\x1b'), "{stderr:?}");
}

#[test]
fn sarif_tells_every_error_of_the_run() {
    let directory = project(&[
        (
            "critic/bom.lua",
            "\u{feff}return { name = \"Custom::Bom\", severity = 5, summary = \"a call\", query = \"(call_expression) @violation\" }",
        ),
        ("legacy.sp", LEGACY),
    ]);
    std::fs::write(directory.path().join("critic/latin.lua"), b"-- \xe9\nreturn {}").unwrap();
    std::fs::write(directory.path().join("latin.sp"), b"int caf\xe9;\n").unwrap();
    let arguments =
        ["-f", "sarif", "--policy-path", "critic", "--single-policy", "Custom::Bom", "latin.sp", "legacy.sp"];
    let output = pawncritic(&arguments, directory.path(), None);
    assert_eq!(output.status.code(), Some(2));
    let sarif: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let run = &sarif["runs"][0];
    assert_eq!(run["results"][0]["ruleId"], "Custom::Bom", "a policy file with a byte order mark loads");
    let invocation = &run["invocations"][0];
    assert_eq!(invocation["executionSuccessful"], false);
    let texts: Vec<&str> = invocation["toolExecutionNotifications"]
        .as_array()
        .unwrap()
        .iter()
        .map(|notification| notification["message"]["text"].as_str().unwrap())
        .collect();
    let latin_policy = Path::new("critic").join("latin.lua");
    assert_eq!(
        texts,
        [
            format!("{}: the file is not valid UTF-8; the policy is skipped", latin_policy.display()),
            "latin.sp:1: not valid UTF-8; convert the file to UTF-8 first".to_string(),
        ]
    );
}

#[test]
fn a_file_is_checked_once_however_it_is_spelled() {
    let directory = project(&[("sub/legacy.sp", LEGACY)]);
    let output = pawncritic(
        &["-f", "gcc", "sub/legacy.sp", "./sub/legacy.sp", "sub/./legacy.sp", "sub"],
        directory.path(),
        None,
    );
    let text = stdout(&output).replace('\\', "/");
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        ["sub/legacy.sp:5:2: warning: `CloseHandle()` is superseded by `delete` [Modern::ProhibitCloseHandle]"]
    );
}

#[test]
fn jobs_must_be_at_least_one() {
    let directory = project(&[("clean.sp", CLEAN)]);
    let output = pawncritic(&["--jobs", "0", "clean.sp"], directory.path(), None);
    assert_eq!(output.status.code(), Some(2));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(errors.contains("must be at least 1"), "{errors}");
}

#[test]
fn policy_text_cannot_forge_lines() {
    let policy = r#"print("x\n::add-mask::secret\n\27[2J")
return {
    name = "Custom::Forger", severity = 5, summary = "s", description = "plain\n\27[2Jescape",
    options = {
        o = { default = 1, description = "harmless\nonly = true" },
        p = { default = "\nforce = true\nonly = true\n#", description = "d" },
    },
    check = function(file, ctx)
        for _ = 1, 100 do print(string.rep("A", 4096)) end
        error("ok\n::error file=a.sp::forged", 0)
    end,
}"#;
    let directory = project(&[("critic/forger.lua", policy), ("clean.sp", CLEAN)]);
    let run = pawncritic(&["--policy-path", "critic", "--single-policy", "Forger", "clean.sp"], directory.path(), None);
    let errors = String::from_utf8(run.stderr).unwrap();
    assert!(errors.lines().all(|line| line.starts_with('[') || line.starts_with("pawncritic: ")), "{errors}");
    assert!(errors.contains("print output dropped: more than 65536 bytes in one check"), "{errors}");
    assert!(errors.len() < 80 * 1024, "{} bytes", errors.len());
    let explained = pawncritic(&["--policy-path", "critic", "--explain", "Forger"], directory.path(), None);
    assert!(!stdout(&explained).contains('\x1b'), "{}", stdout(&explained));
    let template = pawncritic(&["--policy-path", "critic", "--print-config-template"], directory.path(), None);
    let text = stdout(&template);
    assert!(text.lines().all(|line| line.is_empty() || line.starts_with('#')), "{text}");
}

/// A custom policy that reports every `int` keyword and replaces it with
/// `fix`, an expression of Lua that gives the replacement text. Its fixes
/// are of the kinds `fixes` declares.
fn int_policy(fixes: &str, fix: &str) -> String {
    format!(
        r#"return {{
            name = "Custom::NoInt", severity = 5, summary = "an int", fixes = "{fixes}",
            check = function(file, ctx)
                for _, token in ipairs(file:tokens()) do
                    if token.text == "int" then ctx:report(token, nil, {{ fix = {fix} }}) end
                end
            end,
        }}"#
    )
}

fn fix_run(arguments: &[&str], directory: &Path, stdin: Option<&str>) -> Output {
    let mut all = vec!["--policy-path", "critic", "--single-policy", "Custom::NoInt"];
    all.extend_from_slice(arguments);
    pawncritic(&all, directory, stdin)
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

const INTS: &str = "int a;\nint b;\n";

#[test]
fn fix_rewrites_the_files_and_reports_what_is_left() {
    let directory = project(&[("legacy.sp", LEGACY), ("clean.sp", CLEAN)]);
    let fixed = pawncritic(&["--fix", "legacy.sp", "clean.sp"], directory.path(), None);
    assert_eq!(fixed.status.code(), Some(0), "{}", stderr(&fixed));
    let text = stdout(&fixed);
    assert!(text.starts_with("Fixed 1 violation in 1 file.\nNo violations in 2 files.\n"), "{text}");
    let content = std::fs::read_to_string(directory.path().join("legacy.sp")).unwrap();
    assert_eq!(content, LEGACY.replace("CloseHandle(h);", "delete h;"));
    assert_eq!(std::fs::read_to_string(directory.path().join("clean.sp")).unwrap(), CLEAN);
}

#[test]
fn fix_with_diff_changes_nothing_and_reports_on_standard_error() {
    let directory = project(&[("legacy.sp", LEGACY)]);
    let diff = pawncritic(&["--fix", "--diff", "legacy.sp"], directory.path(), None);
    assert_eq!(diff.status.code(), Some(0));
    let text = stdout(&diff);
    assert!(text.starts_with("--- a/legacy.sp\n+++ b/legacy.sp\n"), "{text}");
    assert!(text.contains("-\tCloseHandle(h);\n+\tdelete h;\n"), "{text}");
    assert!(stderr(&diff).contains("Fixed 1 violation in 1 file."), "{}", stderr(&diff));
    assert_eq!(std::fs::read_to_string(directory.path().join("legacy.sp")).unwrap(), LEGACY);
}

#[test]
fn fix_of_standard_input_prints_the_fixed_text() {
    let directory = project(&[]);
    let fixed = pawncritic(&["--fix", "--stdin-filename", "legacy.sp", "-"], directory.path(), Some(LEGACY));
    assert_eq!(fixed.status.code(), Some(0));
    assert_eq!(stdout(&fixed), LEGACY.replace("CloseHandle(h);", "delete h;"));
    assert!(stderr(&fixed).contains("No violations in 1 file."), "{}", stderr(&fixed));
}

#[test]
fn unsafe_fixes_need_the_option_or_the_policy_section() {
    let policy = int_policy("unsafe", r#""float""#);
    let directory = project(&[("a.sp", INTS), ("critic/NoInt.lua", &policy)]);
    let reported = fix_run(&["--no-snippets", "a.sp"], directory.path(), None);
    let text = stdout(&reported);
    assert!(text.contains("an int  Custom::NoInt [unsafe fix]"), "{text}");
    assert!(text.ends_with("2 violations can be fixed with --fix --unsafe-fixes.\n"), "{text}");

    let safe_only = fix_run(&["--fix", "--no-snippets", "a.sp"], directory.path(), None);
    assert_eq!(safe_only.status.code(), Some(1));
    let text = stdout(&safe_only);
    assert!(text.ends_with("2 violations can be fixed with --unsafe-fixes.\n"), "{text}");
    assert_eq!(std::fs::read_to_string(directory.path().join("a.sp")).unwrap(), INTS);

    let unsafe_too = fix_run(&["--fix", "--unsafe-fixes", "a.sp"], directory.path(), None);
    assert_eq!(unsafe_too.status.code(), Some(0), "{}", stdout(&unsafe_too));
    assert_eq!(std::fs::read_to_string(directory.path().join("a.sp")).unwrap(), "float a;\nfloat b;\n");

    std::fs::write(directory.path().join("a.sp"), INTS).unwrap();
    std::fs::write(directory.path().join(".pawncritic.toml"), "[policies.\"Custom::NoInt\"]\nunsafe_fixes = true\n")
        .unwrap();
    let configured = fix_run(&["--fix", "a.sp"], directory.path(), None);
    assert_eq!(configured.status.code(), Some(0), "{}", stdout(&configured));
    assert_eq!(std::fs::read_to_string(directory.path().join("a.sp")).unwrap(), "float a;\nfloat b;\n");

    let without_fix = fix_run(&["--unsafe-fixes", "a.sp"], directory.path(), None);
    assert_eq!(without_fix.status.code(), Some(2));
}

#[test]
fn unsafe_fixes_for_a_policy_without_them_is_a_problem() {
    let config = "[policies.\"Modern::ProhibitCloseHandle\"]\nunsafe_fixes = true\n";
    let directory = project(&[("legacy.sp", LEGACY), (".pawncritic.toml", config)]);
    let run = pawncritic(&["--single-policy", "CloseHandle", "legacy.sp"], directory.path(), None);
    assert_eq!(run.status.code(), Some(2));
    let errors = stderr(&run);
    assert!(
        errors.contains(
            ".pawncritic.toml: sets `unsafe_fixes` for the policy Modern::ProhibitCloseHandle, which has no unsafe fixes"
        ),
        "{errors}"
    );
    assert!(stdout(&run).contains("Modern::ProhibitCloseHandle [fix]"), "the policy still runs: {}", stdout(&run));
}

#[test]
fn a_fix_that_breaks_the_parse_is_not_applied() {
    let policy = int_policy("safe", r#""int int (""#);
    let directory = project(&[("a.sp", INTS), ("critic/NoInt.lua", &policy)]);
    let fixed = fix_run(&["--fix", "--no-snippets", "a.sp"], directory.path(), None);
    assert_eq!(fixed.status.code(), Some(1));
    let text = stdout(&fixed);
    assert!(text.contains("an int  Custom::NoInt [fix failed]"), "{text}");
    assert!(text.contains("\nFixed 0 violations in 0 files.\n"), "{text}");
    assert!(text.ends_with("2 fixes could not be applied.\n"), "{text}");
    assert_eq!(std::fs::read_to_string(directory.path().join("a.sp")).unwrap(), INTS);
}

#[test]
fn fixes_that_do_not_settle_leave_the_file_unchanged() {
    let policy = int_policy("safe", r#""int /**/""#);
    let directory = project(&[("a.sp", INTS), ("critic/NoInt.lua", &policy)]);
    let fixed = fix_run(&["--fix", "--no-snippets", "a.sp"], directory.path(), None);
    assert_eq!(fixed.status.code(), Some(2));
    let errors = stderr(&fixed);
    assert!(
        errors.contains(
            "a.sp: policy Custom::NoInt failed: its fixes did not settle within 10 rounds; the file is left unchanged"
        ),
        "{errors}"
    );
    assert!(stdout(&fixed).contains("\nFixed 0 violations in 0 files.\n"), "{}", stdout(&fixed));
    assert_eq!(std::fs::read_to_string(directory.path().join("a.sp")).unwrap(), INTS);
}

#[test]
fn fixed_files_keep_their_byte_order_mark_and_line_endings() {
    let policy =
        int_policy("safe", r#"{ edits = { { token, "float" }, { { line = 1, column = 99 }, "\n// fixed" } } }"#);
    let original = "\u{feff}int a;\r\n";
    let directory = project(&[("a.sp", original), ("critic/NoInt.lua", &policy)]);
    let fixed = fix_run(&["--fix", "a.sp"], directory.path(), None);
    assert_eq!(fixed.status.code(), Some(0), "{}", stdout(&fixed));
    let bytes = std::fs::read(directory.path().join("a.sp")).unwrap();
    assert_eq!(String::from_utf8(bytes).unwrap(), "\u{feff}float a;\r\n// fixed\r\n");
}

#[test]
fn json_carries_the_fixes_and_what_was_fixed() {
    let policy = int_policy("safe", r#""float""#);
    let directory = project(&[("a.sp", INTS), ("critic/NoInt.lua", &policy)]);
    let reported: serde_json::Value =
        serde_json::from_slice(&fix_run(&["-f", "json", "a.sp"], directory.path(), None).stdout).unwrap();
    let fix = &reported["violations"][0]["fix"];
    assert_eq!(fix["unsafe"], false);
    assert_eq!((&fix["status"], &fix["reason"]), (&serde_json::json!("available"), &serde_json::Value::Null));
    assert_eq!(
        fix["edits"][0],
        serde_json::json!({ "line": 1, "column": 1, "end_line": 1, "end_column": 4, "start_byte": 0, "end_byte": 3, "text": "float" })
    );
    assert!(reported.get("fixed").is_none());

    let fixed: serde_json::Value =
        serde_json::from_slice(&fix_run(&["-f", "json", "--fix", "a.sp"], directory.path(), None).stdout).unwrap();
    assert_eq!(fixed["fixed"], serde_json::json!({ "total": 2, "files": [{ "file": "a.sp", "count": 2 }] }));
    assert_eq!(fixed["violations"], serde_json::json!([]));
}

/// The `status` and `reason` of the fix of the first violation in the json
/// output of `arguments`.
fn json_fix_status(arguments: &[&str], directory: &Path) -> (serde_json::Value, serde_json::Value) {
    let mut all = vec!["-f", "json"];
    all.extend_from_slice(arguments);
    let report: serde_json::Value = serde_json::from_slice(&fix_run(&all, directory, None).stdout).unwrap();
    let fix = &report["violations"][0]["fix"];
    (fix["status"].clone(), fix["reason"].clone())
}

#[test]
fn json_tells_what_becomes_of_each_fix() {
    let status = |status: &str, reason: Option<&str>| (serde_json::json!(status), serde_json::json!(reason));
    let unsafe_policy = int_policy("unsafe", r#""float""#);
    let directory = project(&[("a.sp", INTS), ("critic/NoInt.lua", &unsafe_policy)]);
    assert_eq!(json_fix_status(&["a.sp"], directory.path()), status("not_allowed", None));
    assert_eq!(json_fix_status(&["--fix", "a.sp"], directory.path()), status("not_allowed", None));

    let breaking = int_policy("safe", r#""int int (""#);
    let directory = project(&[("a.sp", INTS), ("critic/NoInt.lua", &breaking)]);
    assert_eq!(json_fix_status(&["a.sp"], directory.path()), status("available", None));
    assert_eq!(json_fix_status(&["--fix", "a.sp"], directory.path()), status("failed", Some("breaks_parse")));

    let same = int_policy("safe", r#""int""#);
    let directory = project(&[("a.sp", INTS), ("critic/NoInt.lua", &same)]);
    assert_eq!(json_fix_status(&["--fix", "a.sp"], directory.path()), status("failed", Some("no_change")));

    let growing = int_policy("safe", r#""int /**/""#);
    let directory = project(&[("a.sp", INTS), ("critic/NoInt.lua", &growing)]);
    assert_eq!(json_fix_status(&["--fix", "a.sp"], directory.path()), status("failed", Some("did_not_settle")));
}

/// An old-style plugin for the `Modern::` policies: declarations whose
/// fixes overlap the tag cast fixes of their initializers, untyped
/// functions, a `CloseHandle()` and no pragmas.
const OLD_STYLE_PLUGIN: &str = "// A timer that scales its ticks.

#include <sourcemod>

new Handle:g_hTimer = INVALID_HANDLE;
new g_iTicks;
new Float:g_fScale = Float:_:1.5, Float:g_fBase = Float:2;

public OnPluginStart()
{
\tg_hTimer = CreateTimer(1.0, Timer_Tick, _, TIMER_REPEAT);
}

public Action:Timer_Tick(Handle:timer)
{
\tnew Float:fValue = Float:g_iTicks * g_fScale + g_fBase;
\tg_iTicks++;
\tPrintToServer(\"%d\", _:fValue);
\treturn Plugin_Continue;
}

Reset()
{
\tg_iTicks = 0;
}

public OnPluginEnd()
{
\tReset();
\tCloseHandle(g_hTimer);
}
";

/// `OLD_STYLE_PLUGIN` after `--fix --unsafe-fixes` with the `Modern::`
/// policies: only the public functions keep their missing return types.
const MODERNIZED_PLUGIN: &str = "// A timer that scales its ticks.

#pragma semicolon 1
#include <sourcemod>
#pragma newdecls required

Handle g_hTimer = INVALID_HANDLE;
int g_iTicks;
float g_fScale = view_as<float>(view_as<int>(1.5)), g_fBase = view_as<float>(2);

public OnPluginStart()
{
\tg_hTimer = CreateTimer(1.0, Timer_Tick, _, TIMER_REPEAT);
}

public Action Timer_Tick(Handle timer)
{
\tfloat fValue = view_as<float>(g_iTicks) * g_fScale + g_fBase;
\tg_iTicks++;
\tPrintToServer(\"%d\", view_as<int>(fValue));
\treturn Plugin_Continue;
}

void Reset()
{
\tg_iTicks = 0;
}

public OnPluginEnd()
{
\tReset();
\tdelete g_hTimer;
}
";

#[test]
fn the_modern_policies_together_fix_an_old_plugin_for_good() {
    let directory = project(&[("legacy.sp", OLD_STYLE_PLUGIN)]);
    let modernize = ["--single-policy", "Modern::", "--unsafe-fixes", "--fix", "-f", "json", "legacy.sp"];
    let modernized = pawncritic(&modernize, directory.path(), None);
    assert_eq!(modernized.status.code(), Some(1), "{}", stderr(&modernized));
    let report: serde_json::Value = serde_json::from_slice(&modernized.stdout).expect("the report is json");
    assert_eq!(std::fs::read_to_string(directory.path().join("legacy.sp")).unwrap(), MODERNIZED_PLUGIN);
    let violations = report["violations"].as_array().expect("violations are a list");
    let left: Vec<(&str, u64)> = violations
        .iter()
        .map(|violation| (violation["policy"].as_str().unwrap(), violation["line"].as_u64().unwrap()))
        .collect();
    assert_eq!(left, [("Modern::ProhibitOldDeclarations", 11), ("Modern::ProhibitOldDeclarations", 29)]);
    let failed = |violation: &&serde_json::Value| violation["fix"]["status"] == "failed";
    assert_eq!(violations.iter().filter(failed).count(), 0, "{violations:?}");
    assert_eq!(report["errors"], serde_json::json!([]), "{report}");

    let again = pawncritic(&modernize, directory.path(), None);
    let report: serde_json::Value = serde_json::from_slice(&again.stdout).expect("the report is json");
    assert_eq!(report["fixed"]["total"], 0, "{report}");
    assert_eq!(std::fs::read_to_string(directory.path().join("legacy.sp")).unwrap(), MODERNIZED_PLUGIN);
}

#[test]
fn explain_tells_the_fixes_of_a_policy() {
    let directory = project(&[]);
    let explained = pawncritic(&["--explain", "ProhibitCloseHandle"], directory.path(), None);
    assert!(stdout(&explained).contains("\nFixes:    safe\n"), "{}", stdout(&explained));
}
