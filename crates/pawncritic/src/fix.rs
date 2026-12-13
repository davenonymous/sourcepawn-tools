// Copyright 2026 davenonymous

//! Fixes: the edits a policy attaches to a violation to remove it, which
//! kinds of fixes a policy declares, whether a run applies them, and the
//! fixing of one file in rounds ([`fix_file`]): each round applies the
//! fixes that fit together, a fix that collides with another waits for the
//! next round, a fix that makes the file parse worse is dropped, and the
//! file is checked again after each round.

use std::rc::Rc;

use pawn_core::{LineEnding, ParsedFile, SourceFile, Span};

use crate::analyzed::AnalyzedFile;
use crate::check::Failure;
use crate::engine::{PolicyFailure, Violation};

/// The kinds of fixes a policy declares in its `fixes` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixKinds {
    /// Only fixes that keep the meaning of the code.
    Safe,
    /// Only fixes that change what the code does.
    Unsafe,
    Both,
}

impl FixKinds {
    pub const NAMES: &'static [&'static str] = &["safe", "unsafe", "both"];

    pub fn parse(name: &str) -> Option<FixKinds> {
        match name {
            "safe" => Some(FixKinds::Safe),
            "unsafe" => Some(FixKinds::Unsafe),
            "both" => Some(FixKinds::Both),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            FixKinds::Safe => "safe",
            FixKinds::Unsafe => "unsafe",
            FixKinds::Both => "both",
        }
    }

    /// Whether a policy that declares these kinds may attach a fix that is
    /// unsafe (`true`) or safe (`false`).
    pub fn allows(self, is_unsafe: bool) -> bool {
        match self {
            FixKinds::Safe => !is_unsafe,
            FixKinds::Unsafe => is_unsafe,
            FixKinds::Both => true,
        }
    }

    /// Whether a fix that does not say is unsafe: only for a policy whose
    /// fixes all are.
    pub fn default_unsafe(self) -> bool {
        self == FixKinds::Unsafe
    }
}

/// One replacement of a fix: the text `span` is replaced with. An empty
/// span inserts the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub span: Span,
    pub text: String,
}

/// The fix of a violation: edits in order of position that neither
/// overlap nor start at the same byte, so they apply in one defined way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    edits: Vec<Edit>,
    is_unsafe: bool,
}

impl Fix {
    /// A fix of `edits`, in any order; an error when there are none or two
    /// of them collide.
    pub fn new(mut edits: Vec<Edit>, is_unsafe: bool) -> Result<Fix, String> {
        if edits.is_empty() {
            return Err("a fix needs at least one edit".to_string());
        }
        edits.sort_by_key(|edit| (edit.span.start, edit.span.end));
        if let Some(pair) = edits.windows(2).find(|pair| collide(pair[0].span, pair[1].span)) {
            return Err(format!(
                "the edits at bytes {}..{} and {}..{} of a fix overlap",
                pair[0].span.start, pair[0].span.end, pair[1].span.start, pair[1].span.end
            ));
        }
        Ok(Fix { edits, is_unsafe })
    }

    pub fn edits(&self) -> &[Edit] {
        &self.edits
    }

    pub fn is_unsafe(&self) -> bool {
        self.is_unsafe
    }

    /// From the start of the first edit to the end of the last.
    fn extent(&self) -> Span {
        let first = self.edits.first().expect("a fix has edits");
        let last = self.edits.last().expect("a fix has edits");
        Span::new(first.span.start, last.span.end.max(first.span.end))
    }
}

/// Whether span `later`, which does not start before `earlier`, collides
/// with it: it starts inside it, or both start at the same byte, where the
/// order of the two would be a guess.
fn collide(earlier: Span, later: Span) -> bool {
    later.start < earlier.end || later.start == earlier.start
}

/// A violation's fix and what becomes of it in this run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViolationFix {
    pub fix: Fix,
    pub status: FixStatus,
}

impl ViolationFix {
    /// The fix of a violation as its check gives it: available, unless it
    /// is unsafe and its policy may not apply its unsafe fixes.
    pub fn new(fix: Fix, allows_unsafe_fixes: bool) -> ViolationFix {
        let status = if !fix.is_unsafe() || allows_unsafe_fixes { FixStatus::Available } else { FixStatus::NotAllowed };
        ViolationFix { fix, status }
    }
}

/// What becomes of a fix in this run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FixStatus {
    /// The run allows the fix: `--fix` would apply it. A run that fixes
    /// leaves no fix available; it applies it or it fails.
    Available,
    /// The fix is unsafe, and its policy may not apply its unsafe fixes.
    NotAllowed,
    /// `--fix` could not apply the fix.
    Failed(FixFailure),
}

impl FixStatus {
    /// The name of the status in the `json` format.
    pub fn name(self) -> &'static str {
        match self {
            FixStatus::Available => "available",
            FixStatus::NotAllowed => "not_allowed",
            FixStatus::Failed(_) => "failed",
        }
    }
}

/// Why `--fix` could not apply a fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FixFailure {
    /// The file parses worse with the fix.
    BreaksParse,
    /// The fix leaves the text as it is, alone or with the other fixes of
    /// its round.
    NoChange,
    /// The fixes of the file did not settle within [`MAX_FIX_ROUNDS`].
    DidNotSettle,
}

impl FixFailure {
    /// The name of the reason in the `json` format.
    pub fn name(self) -> &'static str {
        match self {
            FixFailure::BreaksParse => "breaks_parse",
            FixFailure::NoChange => "no_change",
            FixFailure::DidNotSettle => "did_not_settle",
        }
    }
}

/// Whether a run applies fixes: a fact of the whole run, the same for
/// every profile. Which unsafe fixes a policy may apply is its own
/// allowance (`EnabledPolicy::allows_unsafe_fixes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fixing {
    /// Report the fixes, apply none.
    #[default]
    Off,
    /// Apply the safe fixes, and the unsafe ones of the policies whose
    /// section allows them (`--fix`).
    On,
    /// Apply every fix, unsafe ones too (`--fix --unsafe-fixes`).
    WithUnsafeFixes,
}

impl Fixing {
    pub fn is_on(self) -> bool {
        self != Fixing::Off
    }

    /// Whether every policy may apply its unsafe fixes.
    pub fn allows_every_unsafe_fix(self) -> bool {
        self == Fixing::WithUnsafeFixes
    }
}

/// The most rounds of fixing one file gets: each round checks the file
/// again, so fixes that collided in one round apply in the next. A file
/// whose fixes would still change it after this many rounds did not
/// settle and is left as it was read.
pub const MAX_FIX_ROUNDS: usize = 10;

/// Which policies a check while fixing runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckScope {
    /// Every policy of the profile: the first check, and the last one
    /// after any fix applied, so the report is complete.
    AllPolicies,
    /// Only the policies that can contribute a fix in this run: the checks
    /// between rounds, since only fixes decide the next round.
    FixingPolicies,
}

/// What one check of a file gives the fixing loop.
#[derive(Debug, Clone, Default)]
pub struct FileCheck {
    pub violations: Vec<Violation>,
    pub failures: Vec<PolicyFailure>,
}

/// Why fixing a file stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// No violation has a fix this run may apply.
    NoFixLeft,
    /// Fixes are left, but none of them can be applied: each makes the file
    /// parse worse, or they leave the text as it is.
    FixesFailed,
    /// The fixes would still change the file after [`MAX_FIX_ROUNDS`]
    /// rounds; the file is left as it was read.
    DidNotSettle,
}

/// What fixing a file gives.
pub struct FixOutcome {
    /// The fixed file; the file as it was read when no fix applied or the
    /// fixes did not settle.
    pub file: Rc<AnalyzedFile>,
    /// The violations of `file`, checked by every policy of the profile;
    /// none has an available fix, each fix left failed or is not allowed.
    pub violations: Vec<Violation>,
    /// The policy failures of every check, the first of each policy, and
    /// for fixes that did not settle a failure of each policy whose fixes
    /// were still pending.
    pub failures: Vec<PolicyFailure>,
    /// How many fixes `file` has applied, one per violation.
    pub applied: usize,
    pub stop: Stop,
}

/// Fixes `file` in rounds: `check` checks a file with the policies of a
/// scope, and the allowed fixes of its violations are applied, as many
/// per round as fit, until none is left, none can be applied, or the
/// fixes do not settle within [`MAX_FIX_ROUNDS`]. `None` when `check`
/// gives `None`, which ends fixing at once.
pub fn fix_file(
    file: Rc<AnalyzedFile>,
    mut check: impl FnMut(&Rc<AnalyzedFile>, CheckScope) -> Option<FileCheck>,
) -> Option<FixOutcome> {
    let first = check(&file, CheckScope::AllPolicies)?;
    let mut failures = Vec::new();
    keep_first_failures(&mut failures, first.failures);
    let original = (file.clone(), first.violations.clone());
    let (mut file, mut violations, mut scope) = (file, first.violations, CheckScope::AllPolicies);
    let (mut applied, mut rounds) = (0, 0);
    loop {
        let (fixable, fixes): (Vec<usize>, Vec<&Fix>) = available_fixes(&violations).unzip();
        let round = apply_round(&file.parsed, &fixes);
        if let Some(fixed) = round.fixed {
            if rounds == MAX_FIX_ROUNDS {
                failures.extend(unsettled_failures(&violations));
                let (file, mut violations) = original;
                for violation in &mut violations {
                    fail_available_fix(violation, FixFailure::DidNotSettle);
                }
                return Some(FixOutcome { file, violations, failures, applied: 0, stop: Stop::DidNotSettle });
            }
            rounds += 1;
            applied += round.applied;
            file = Rc::new(AnalyzedFile::new(fixed));
            scope = CheckScope::FixingPolicies;
        } else if scope == CheckScope::FixingPolicies {
            scope = CheckScope::AllPolicies;
        } else {
            for (candidate, &index) in fixable.iter().enumerate() {
                let failure =
                    if round.breaks_parse[candidate] { FixFailure::BreaksParse } else { FixFailure::NoChange };
                fail_available_fix(&mut violations[index], failure);
            }
            let stop = if fixable.is_empty() { Stop::NoFixLeft } else { Stop::FixesFailed };
            return Some(FixOutcome { file, violations, failures, applied, stop });
        }
        let checked = check(&file, scope)?;
        keep_first_failures(&mut failures, checked.failures);
        violations = checked.violations;
    }
}

/// The available fixes of `violations`, with the index of their violation.
fn available_fixes(violations: &[Violation]) -> impl Iterator<Item = (usize, &Fix)> {
    violations.iter().enumerate().filter_map(|(index, violation)| {
        let fix = violation.fix.as_ref().filter(|fix| fix.status == FixStatus::Available)?;
        Some((index, &fix.fix))
    })
}

/// Marks the fix of `violation`, when it is available, as failed for
/// `failure`.
fn fail_available_fix(violation: &mut Violation, failure: FixFailure) {
    if let Some(fix) = violation.fix.as_mut().filter(|fix| fix.status == FixStatus::Available) {
        fix.status = FixStatus::Failed(failure);
    }
}

/// Adds to `kept` the failures of policies that have none there yet: the
/// first failure of a policy explains the later ones, such as a policy
/// that ran out of its limits and is skipped from then on.
fn keep_first_failures(kept: &mut Vec<PolicyFailure>, failures: Vec<PolicyFailure>) {
    for failure in failures {
        if !kept.iter().any(|known| known.policy == failure.policy) {
            kept.push(failure);
        }
    }
}

/// A failure for each policy with an available fix among `violations`,
/// the violations when the fixes did not settle.
fn unsettled_failures(violations: &[Violation]) -> Vec<PolicyFailure> {
    let mut policies: Vec<&str> =
        available_fixes(violations).map(|(index, _)| violations[index].policy.as_str()).collect();
    policies.sort_unstable();
    policies.dedup();
    let message = format!("its fixes did not settle within {MAX_FIX_ROUNDS} rounds; the file is left unchanged");
    policies
        .into_iter()
        .map(|policy| {
            let failure = Failure::error(message.as_str());
            PolicyFailure { policy: policy.to_string(), kind: failure.kind, message: failure.message }
        })
        .collect()
}

/// What one round of fixing gives.
struct Round {
    /// The file with the round's fixes applied, parsed; `None` when no fix
    /// applied or the applied ones left the text as it was.
    fixed: Option<ParsedFile>,
    /// How many fixes `fixed` has applied.
    applied: usize,
    /// For each fix the round was given, whether it was dropped because
    /// the file parses worse with it.
    breaks_parse: Vec<bool>,
}

/// Applies as many of `fixes` to `file` as fit, in order of position. A
/// fix that leaves the text as it is is no candidate. A fix that collides
/// with one taken before waits for the next round, on the new text. When
/// the fixes taken together make the file parse worse, the culprits are
/// found by splitting the set: a part with which the file parses no worse
/// is accepted, any other part is split again, and a single fix that makes
/// the file parse worse is dropped;
/// the fixes that collided only with dropped ones get their turn in the
/// same round.
fn apply_round(file: &ParsedFile, fixes: &[&Fix]) -> Round {
    let (text, line_ending) = (file.text(), file.source.line_ending());
    let mut selection = Selection::new(file, fixes);
    let mut candidates: Vec<usize> =
        (0..fixes.len()).filter(|&index| changes_text(fixes[index], text, line_ending)).collect();
    candidates.sort_by_key(|&index| (fixes[index].extent().start, fixes[index].extent().end));
    let mut decided = vec![false; fixes.len()];
    loop {
        let group = selection.next_group(&candidates, &decided);
        if group.is_empty() {
            break;
        }
        for &index in &group {
            decided[index] = true;
        }
        selection.settle(&group);
    }
    selection.into_round()
}

/// Whether applying `fix` to `text` changes it.
fn changes_text(fix: &Fix, text: &str, line_ending: LineEnding) -> bool {
    fix.edits().iter().any(|edit| with_line_ending(&edit.text, line_ending) != text[edit.span.range()])
}

/// The fixes a round accepts, built up group by group; fixes are named by
/// their index in `fixes`.
struct Selection<'round> {
    file: &'round ParsedFile,
    fixes: &'round [&'round Fix],
    errors_before: usize,
    /// In order of position, none colliding with another.
    accepted: Vec<usize>,
    /// The file with the accepted fixes applied, parsed.
    parsed: Option<ParsedFile>,
    breaks_parse: Vec<bool>,
}

impl<'round> Selection<'round> {
    fn new(file: &'round ParsedFile, fixes: &'round [&'round Fix]) -> Selection<'round> {
        let errors_before = if fixes.is_empty() { 0 } else { file.syntax.errors(file.text()).len() };
        let breaks_parse = vec![false; fixes.len()];
        Selection { file, fixes, errors_before, accepted: Vec::new(), parsed: None, breaks_parse }
    }

    fn extent(&self, index: usize) -> Span {
        self.fixes[index].extent()
    }

    /// The undecided `candidates`, in order of position, that collide
    /// neither with an accepted fix nor with each other, taken greedily.
    fn next_group(&self, candidates: &[usize], decided: &[bool]) -> Vec<usize> {
        let mut group: Vec<usize> = Vec::new();
        for &index in candidates {
            if decided[index] || !self.fits(index) {
                continue;
            }
            let fits_group = group.last().is_none_or(|&last| !collide(self.extent(last), self.extent(index)));
            if fits_group {
                group.push(index);
            }
        }
        group
    }

    /// Whether fix `index` collides with no accepted fix. The accepted
    /// fixes do not overlap, so only the neighbors of its position can
    /// collide.
    fn fits(&self, index: usize) -> bool {
        let extent = self.extent(index);
        let after = self.accepted.partition_point(|&taken| self.extent(taken).start <= extent.start);
        let fits_previous = after == 0 || !collide(self.extent(self.accepted[after - 1]), extent);
        let fits_next = self.accepted.get(after).is_none_or(|&next| !collide(extent, self.extent(next)));
        fits_previous && fits_next
    }

    /// Accepts `group` when the file parses no worse with it; otherwise
    /// splits it and settles the halves, and drops a single fix.
    fn settle(&mut self, group: &[usize]) {
        let mut trial: Vec<usize> = self.accepted.iter().chain(group).copied().collect();
        trial.sort_by_key(|&index| self.extent(index).start);
        let trial_fixes: Vec<&Fix> = trial.iter().map(|&index| self.fixes[index]).collect();
        let parsed = ParsedFile::parse(with_fixes(&self.file.source, &trial_fixes));
        if parsed.syntax.errors(parsed.text()).len() <= self.errors_before {
            self.accepted = trial;
            self.parsed = Some(parsed);
            return;
        }
        if let [single] = group {
            self.breaks_parse[*single] = true;
            return;
        }
        let (left, right) = group.split_at(group.len() / 2);
        self.settle(left);
        self.settle(right);
    }

    fn into_round(self) -> Round {
        let fixed = self.parsed.filter(|parsed| parsed.text() != self.file.text());
        let applied = if fixed.is_some() { self.accepted.len() } else { 0 };
        Round { fixed, applied, breaks_parse: self.breaks_parse }
    }
}

/// `source` with `fixes` applied; they must be in order and must not
/// collide. Line breaks in the new text follow the file's line ending, and
/// a byte order mark stays.
fn with_fixes(source: &SourceFile, fixes: &[&Fix]) -> SourceFile {
    let text = source.text();
    let line_ending = source.line_ending();
    let mut fixed = String::with_capacity(text.len());
    if source.has_bom() {
        fixed.push('\u{feff}');
    }
    let mut copied_to = 0;
    for edit in fixes.iter().flat_map(|fix| fix.edits()) {
        fixed.push_str(&text[copied_to..edit.span.start]);
        fixed.push_str(&with_line_ending(&edit.text, line_ending));
        copied_to = edit.span.end;
    }
    fixed.push_str(&text[copied_to..]);
    SourceFile::from_text(source.name(), fixed)
}

fn with_line_ending(text: &str, line_ending: LineEnding) -> String {
    let unified = text.replace("\r\n", "\n");
    match line_ending {
        LineEnding::Lf => unified,
        LineEnding::CrLf => unified.replace('\n', "\r\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::FailureKind;
    use crate::severity::Severity;
    use std::path::Path;

    /// A fake policy: its name, and the edit of its one violation in a
    /// text, if the text has the violation.
    type Rule = (&'static str, fn(&str) -> Option<(usize, usize, &'static str)>);

    fn analyzed(text: &str) -> Rc<AnalyzedFile> {
        Rc::new(AnalyzedFile::new(ParsedFile::parse(SourceFile::from_text(Path::new("a.sp"), text.to_string()))))
    }

    /// A check that runs `rules` as policies and records the scope of
    /// every call in `scopes`.
    fn check_with<'a>(
        rules: &'a [Rule],
        scopes: &'a mut Vec<CheckScope>,
    ) -> impl FnMut(&Rc<AnalyzedFile>, CheckScope) -> Option<FileCheck> + 'a {
        move |file, scope| {
            scopes.push(scope);
            let violations = rules
                .iter()
                .filter_map(|(policy, find)| {
                    let (start, end, text) = find(file.text())?;
                    let span = Span::new(start, end);
                    let (start_position, end_position) = file.positions(span);
                    let edit = Edit { span, text: text.to_string() };
                    Some(Violation {
                        policy: policy.to_string(),
                        severity: Severity::HIGHEST,
                        message: "m".to_string(),
                        hint: None,
                        span,
                        start: start_position,
                        end: end_position,
                        fix: Some(ViolationFix::new(Fix::new(vec![edit], false).unwrap(), false)),
                    })
                })
                .collect();
            Some(FileCheck { violations, failures: Vec::new() })
        }
    }

    fn fix_text(text: &str, rules: &[Rule]) -> (FixOutcome, Vec<CheckScope>) {
        let mut scopes = Vec::new();
        let outcome = fix_file(analyzed(text), check_with(rules, &mut scopes)).unwrap();
        (outcome, scopes)
    }

    /// The policy and the fix status of each violation of `outcome`.
    fn statuses(outcome: &FixOutcome) -> Vec<(&str, FixStatus)> {
        outcome
            .violations
            .iter()
            .map(|violation| (violation.policy.as_str(), violation.fix.as_ref().expect("a fix").status))
            .collect()
    }

    /// Inserts `#pragma semicolon 1` at the start when the text lacks it.
    fn semicolon_pragma(text: &str) -> Option<(usize, usize, &'static str)> {
        (!text.contains("#pragma semicolon")).then_some((0, 0, "#pragma semicolon 1\n"))
    }

    /// Inserts `#pragma newdecls required` at the start when the text lacks
    /// it.
    fn newdecls_pragma(text: &str) -> Option<(usize, usize, &'static str)> {
        (!text.contains("#pragma newdecls")).then_some((0, 0, "#pragma newdecls required\n"))
    }

    #[test]
    fn edits_of_a_fix_must_not_collide() {
        let edit = |start, end| Edit { span: Span::new(start, end), text: String::new() };
        assert!(Fix::new(vec![edit(4, 6), edit(0, 2)], false).is_ok());
        assert!(Fix::new(vec![edit(2, 4), edit(4, 4)], false).is_ok());
        assert!(Fix::new(vec![edit(0, 3), edit(2, 4)], false).unwrap_err().contains("overlap"));
        assert!(Fix::new(vec![edit(2, 2), edit(2, 2)], false).is_err());
        assert!(Fix::new(Vec::new(), false).is_err());
    }

    #[test]
    fn colliding_fixes_wait_for_the_next_round() {
        let rules: [Rule; 2] = [("A::Semicolon", semicolon_pragma), ("A::Newdecls", newdecls_pragma)];
        let (outcome, scopes) = fix_text("int a;\n", &rules);
        assert_eq!(outcome.file.text(), "#pragma newdecls required\n#pragma semicolon 1\nint a;\n");
        assert_eq!((outcome.applied, outcome.stop), (2, Stop::NoFixLeft));
        assert!(outcome.violations.is_empty());
        use CheckScope::{AllPolicies, FixingPolicies};
        assert_eq!(scopes, [AllPolicies, FixingPolicies, FixingPolicies, AllPolicies]);
    }

    #[test]
    fn a_file_without_fixes_is_checked_once() {
        let rules: [Rule; 1] = [("A::Semicolon", semicolon_pragma)];
        let (outcome, scopes) = fix_text("#pragma semicolon 1\nint a;\n", &rules);
        assert_eq!((outcome.applied, outcome.stop), (0, Stop::NoFixLeft));
        assert_eq!(scopes, [CheckScope::AllPolicies]);
    }

    #[test]
    fn a_fix_that_breaks_the_parse_does_not_block_an_overlapping_good_fix() {
        let rules: [Rule; 2] = [
            ("A::Breaks", |text| text.starts_with("int a").then_some((0, 10, "int int ("))),
            ("A::Three", |text| text.find("= 1").map(|at| (at + 2, at + 3, "3"))),
        ];
        let (outcome, scopes) = fix_text("int a = 1;\n", &rules);
        assert_eq!(outcome.file.text(), "int a = 3;\n");
        assert_eq!((outcome.applied, outcome.stop), (1, Stop::FixesFailed));
        assert_eq!(statuses(&outcome), [("A::Breaks", FixStatus::Failed(FixFailure::BreaksParse))]);
        assert_eq!(scopes, [CheckScope::AllPolicies, CheckScope::FixingPolicies, CheckScope::AllPolicies]);
    }

    #[test]
    fn fixes_fine_alone_but_breaking_together_apply_as_far_as_they_parse() {
        let rules: [Rule; 2] = [
            ("A::AddCall", |text| {
                (!text.contains("i();")).then(|| text.find("g();").map(|at| (at + 4, at + 4, " i();")))?
            }),
            ("A::AddElse", |text| {
                (!text.contains("else")).then(|| text.find("h();").map(|at| (at, at + 4, "else h();")))?
            }),
        ];
        let text = "void f() {\n\tif (a) g();\n\th();\n}\n";
        let (outcome, _) = fix_text(text, &rules);
        assert_eq!(outcome.file.text(), "void f() {\n\tif (a) g(); i();\n\th();\n}\n");
        assert_eq!((outcome.applied, outcome.stop), (1, Stop::FixesFailed));
        assert_eq!(statuses(&outcome), [("A::AddElse", FixStatus::Failed(FixFailure::BreaksParse))]);
    }

    #[test]
    fn a_fix_that_never_removes_its_violation_does_not_settle() {
        let rules: [Rule; 1] = [("A::Grows", |text| text.find("int ").map(|at| (at, at + 4, "int  ")))];
        let (outcome, scopes) = fix_text("int a;\n", &rules);
        assert_eq!(outcome.file.text(), "int a;\n");
        assert_eq!((outcome.applied, outcome.stop), (0, Stop::DidNotSettle));
        assert_eq!(statuses(&outcome), [("A::Grows", FixStatus::Failed(FixFailure::DidNotSettle))]);
        assert_eq!(outcome.violations[0].end.column, 5, "the violation of the file as read");
        let failures: Vec<(&str, &str)> =
            outcome.failures.iter().map(|failure| (failure.policy.as_str(), failure.message.as_str())).collect();
        assert_eq!(failures, [("A::Grows", "its fixes did not settle within 10 rounds; the file is left unchanged")]);
        assert_eq!(scopes.len(), MAX_FIX_ROUNDS + 1);
    }

    #[test]
    fn a_fix_that_changes_nothing_is_not_applied() {
        let rules: [Rule; 1] = [("A::Same", |text| text.find("int").map(|at| (at, at + 3, "int")))];
        let (outcome, scopes) = fix_text("int a;\n", &rules);
        assert_eq!(outcome.file.text(), "int a;\n");
        assert_eq!((outcome.applied, outcome.stop), (0, Stop::FixesFailed));
        assert_eq!(statuses(&outcome), [("A::Same", FixStatus::Failed(FixFailure::NoChange))]);
        assert_eq!(scopes, [CheckScope::AllPolicies]);
    }

    #[test]
    fn the_first_failure_of_a_policy_is_kept() {
        let rules: [Rule; 1] = [("A::Semicolon", semicolon_pragma)];
        let mut calls = 0;
        let mut inner_scopes = Vec::new();
        let mut inner = check_with(&rules, &mut inner_scopes);
        let check = |file: &Rc<AnalyzedFile>, scope| {
            calls += 1;
            let mut checked = inner(file, scope)?;
            let message = if calls == 1 { "ran out of its limits" } else { "skipped: on an earlier file" };
            let kind = if calls == 1 { FailureKind::Exhausted } else { FailureKind::Skipped };
            checked.failures.push(PolicyFailure {
                policy: "B::Broken".to_string(),
                kind,
                message: message.to_string(),
            });
            Some(checked)
        };
        let outcome = fix_file(analyzed("int a;\n"), check).unwrap();
        assert_eq!(outcome.applied, 1);
        let messages: Vec<&str> = outcome.failures.iter().map(|failure| failure.message.as_str()).collect();
        assert_eq!(messages, ["ran out of its limits"]);
    }

    #[test]
    fn line_endings_and_the_byte_order_mark_stay() {
        let rules: [Rule; 1] = [("A::Semicolon", semicolon_pragma)];
        let (outcome, _) = fix_text("\u{feff}int a;\r\nint b;\r\n", &rules);
        assert_eq!(outcome.file.parsed.source.text_as_read(), "\u{feff}#pragma semicolon 1\r\nint a;\r\nint b;\r\n");
    }
}
