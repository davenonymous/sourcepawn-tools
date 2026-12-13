# The GitHub Action

SourcePawn Lint runs pawncritic, and on request `pawntidy --check`, in a GitHub Actions workflow.
Without it, each workflow would have to download and verify the tools and turn their output into
GitHub annotations and a summary itself. One step installs the tools, checks the SourcePawn files of
the checkout, and reports the result: as GitHub annotations on the lines of a pull request or as
code scanning alerts, in a job summary, and in step outputs. On request it also shows what
`pawncritic --fix` would change, as a diff and a patch. The step fails on violations, on files that
would be reformatted, and on runs that could not be completed.

```yaml
- uses: actions/checkout@v5
- uses: davenonymous/sourcepawn-tools@v0
```

The action is defined in `action.yml` at the root of this repository; its logic is `action/lint.py`.
The options of the tools themselves are documented in [pawncritic.md](pawncritic.md) and
[pawntidy.md](pawntidy.md). This page covers what the action adds.

- [Examples](#examples)
- [Inputs](#inputs)
- [Outputs](#outputs)
- [Versions and downloads](#versions-and-downloads)
- [Reporting](#reporting)
- [Job summary](#job-summary)
- [Fixes](#fixes)
- [Changed files only](#changed-files-only)
- [When the step fails](#when-the-step-fails)
- [Runner requirements](#runner-requirements)

## Examples

The action checks the files of the workspace, so every job runs `actions/checkout` first, without
its `path` input: the checkout must be the workspace root. The first three examples are complete
workflow files for `.github/workflows/`; the others show only the steps that differ.

### Minimal

Checks every `.sp` and `.inc` file of the repository that pawncritic's [ignore
rules](pawncritic.md#ignore-rules) leave in, with pawncritic's defaults or the nearest
`.pawncritic.toml`, and fails on any violation:

```yaml
name: lint

on: [push, pull_request]

jobs:
  lint:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v5
      - uses: davenonymous/sourcepawn-tools@v0
```

### A plugin repository

A repository with plugins in `scripting/` and its own include files in `scripting/include/`. It
keeps its choices in `.pawncritic.toml` and `.pawntidy.toml` at the root, so the editor, the Git
hook and CI all check the same way. Pull requests check only the files they change. Pushes to `main`
check everything:

```yaml
name: lint

on:
  push:
    branches: [main]
  pull_request:

jobs:
  lint:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v5
      - uses: davenonymous/sourcepawn-tools@v0
        with:
          paths: scripting
          tidy: true
          changed-only: ${{ github.event_name == 'pull_request' }}
```

With `tidy: true`, pawntidy checks the layout, so the layout policies would report the same lines
twice. The `.pawncritic.toml` of such a repository leaves them out:

```toml
theme = "!tidy"
```

### Uploading to code scanning (SARIF)

Uploads the violations to code scanning instead of writing GitHub annotations. Code scanning keeps
them in the repository's Security tab, tracks them across commits and shows new ones in pull
requests. The permissions are explained in [SARIF and code scanning](#sarif-and-code-scanning):

```yaml
name: lint

on:
  push:
    branches: [main]
  pull_request:

jobs:
  lint:
    runs-on: ubuntu-latest
    permissions:
      contents: read
      security-events: write
    steps:
      - uses: actions/checkout@v5
      - uses: davenonymous/sourcepawn-tools@v0
        with:
          paths: scripting
          sarif: true
```

### Checking the formatting with pawntidy

Checks two directories with pawncritic and pawntidy. The step also fails when pawntidy would
reformat a file:

```yaml
- uses: actions/checkout@v5
- uses: davenonymous/sourcepawn-tools@v0
  with:
    paths: |
      scripting
      extra/include
    tidy: true
```

### Checking only the changed files of a pull request

In a workflow `on: pull_request`, checks only the `.sp` and `.inc` files below `scripting` that the
pull request adds or changes. This keeps the feedback on a large, older code base to what the pull
request touched:

```yaml
- uses: actions/checkout@v5
- uses: davenonymous/sourcepawn-tools@v0
  with:
    paths: scripting
    tidy: true
    changed-only: true
```

### Reporting without failing, using the outputs

With `fail-on-violations: false`, the step reports violations and unformatted files but passes.
Later steps read the counts from the [outputs](#outputs). This one fails the job only above 10
violations, a way to keep a legacy code base from getting worse while it is cleaned up:

```yaml
- uses: actions/checkout@v5
- id: lint
  uses: davenonymous/sourcepawn-tools@v0
  with:
    paths: scripting
    tidy: true
    fail-on-violations: false
- name: Print the counts
  env:
    VERSION: ${{ steps.lint.outputs.version }}
    VIOLATIONS: ${{ steps.lint.outputs.violations }}
    UNFORMATTED: ${{ steps.lint.outputs.unformatted }}
  run: echo "sourcepawn-tools $VERSION found $VIOLATIONS violations and $UNFORMATTED unformatted files"
- name: Allow at most 10 violations
  if: fromJSON(steps.lint.outputs.violations) > 10
  run: |
    echo "::error::${{ steps.lint.outputs.violations }} violations, at most 10 are allowed"
    exit 1
```

A run that pawncritic or pawntidy cannot complete still fails the step; see [When the step
fails](#when-the-step-fails).

### Showing the fixes

With `fix: true`, the job summary shows what `pawncritic --fix` would change as a diff, and the
patch is attached to the workflow run as the artifact `pawncritic-fixes`. The checkout is not
changed, so a contributor applies the patch locally, or runs `pawncritic --fix` there:

```yaml
- uses: actions/checkout@v5
- uses: davenonymous/sourcepawn-tools@v0
  with:
    paths: scripting
    fix: true
```

`unsafe-fixes: true` adds the [unsafe fixes](pawncritic.md#safe-and-unsafe-fixes). An artifact name
can be used once per workflow run, so in a matrix give `fix: true` to one job only:

```yaml
jobs:
  lint:
    strategy:
      matrix:
        os: [ubuntu-latest, windows-latest]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v5
      - uses: davenonymous/sourcepawn-tools@v0
        with:
          paths: scripting
          fix: ${{ matrix.os == 'ubuntu-latest' }}
```

See [Fixes](#fixes) for the summary section, the artifact and how to apply the patch.

### Custom policies, severity and themes

Loads the custom policies below `tools/critic` as well, reports down to severity 2, and leaves out
the policies of the `tidy` theme (because pawntidy runs) and of the `naming` theme:

```yaml
- uses: actions/checkout@v5
- uses: davenonymous/sourcepawn-tools@v0
  with:
    paths: scripting
    severity: cruel
    theme: "!tidy && !naming"
    args: --policy-path tools/critic
    tidy: true
```

A theme expression such as `core && !tidy` would leave out custom policies that do not declare
`core`. The same choices can live in a `.pawncritic.toml` (`severity`, `theme`, `policy_paths`),
which the action reads as the command line does; see [The configuration
file](pawncritic.md#the-configuration-file). How to write a custom policy is in [Writing
policies](writing-policies.md).

### Pinning a version

What `@v0` runs is described in [Releases](#releases). To keep a workflow on one release, reference
the release tag:

```yaml
- uses: davenonymous/sourcepawn-tools@v0.2.1
  with:
    paths: scripting
```

Or keep the action at `@v0` and pin only the tools with the `version` input:

```yaml
- uses: davenonymous/sourcepawn-tools@v0
  with:
    paths: scripting
    version: "0.2.1"
```

See [How the version is chosen](#how-the-version-is-chosen).

## Inputs

All inputs are optional.

| Input | Default | What it does |
|---|---|---|
| [`paths`](#input-paths) | `.` | Files and directories to check, one per line. |
| [`version`](#input-version) | empty | The release of the tools to run, or `source`. |
| [`severity`](#input-severity) | empty | pawncritic `--severity`. |
| [`theme`](#input-theme) | empty | pawncritic `--theme`. |
| [`config`](#input-config) | empty | pawncritic `--config`. |
| [`args`](#input-args) | empty | Further pawncritic arguments. |
| [`tidy`](#input-tidy) | `false` | Also run `pawntidy --check`. |
| [`tidy-args`](#input-tidy-args) | empty | Further pawntidy arguments. |
| [`sarif`](#input-sarif) | `false` | Upload SARIF to code scanning instead of writing GitHub annotations. |
| [`changed-only`](#input-changed-only) | `false` | Check only the changed SourcePawn files. |
| [`fail-on-violations`](#input-fail-on-violations) | `true` | Fail on violations and unformatted files. |
| [`fix`](#input-fix) | `false` | Show what `pawncritic --fix` would change, as a diff and a patch artifact. |
| [`unsafe-fixes`](#input-unsafe-fixes) | `false` | With `fix`, also show the unsafe fixes. |

### Input: `paths`

The files and directories to check, one per line, relative to the workspace. Leading and trailing
whitespace of each line is removed, and empty lines are skipped. A line is one path even when it
contains spaces.

Globs are not expanded. Directories are searched for `.sp` and `.inc` files as pawncritic and
pawntidy search them (see [Paths and file discovery](pawncritic.md#paths-and-file-discovery)).

A path that does not exist stops pawncritic and pawntidy before they check any file, also the files
of the other paths, and the step fails (see [When the step fails](#when-the-step-fails)).

### Input: `version`

The sourcepawn-tools release to run, without the leading `v`, such as `0.2.1`. Empty runs the
release whose version the action's own `Cargo.toml` states. The value `source` builds the tools from
the action's own sources instead of downloading a release, which is meant for testing the action
itself. See [Versions and downloads](#versions-and-downloads).

### Input: `severity`

Passed to pawncritic as `--severity`: `1` to `5`, or `gentle`, `stern`, `harsh`, `cruel` or
`brutal`. Empty passes nothing, so the `severity` of the nearest configuration file applies, or the
default 3. See [Severities](pawncritic.md#severities).

### Input: `theme`

Passed to pawncritic as `--theme`, a theme expression such as `modern || bugs` or
`!tidy && !naming`. Empty passes nothing. Quote the value in YAML when it starts with `!`, which
YAML otherwise reads as a tag. See [Theme expressions](pawncritic.md#theme-expressions).

### Input: `config`

Passed to pawncritic as `--config`: one configuration file for every checked file, instead of the
nearest `.pawncritic.toml`. Empty passes nothing. pawntidy takes its configuration file through
[`tidy-args`](#input-tidy-args).

### Input: `args`

Further pawncritic arguments, split like a POSIX shell command line:

- whitespace, including line breaks, separates arguments;
- single quotes and double quotes group them;
- a backslash escapes the next character, so write Windows paths with forward slashes;
- `#` does not start a comment, variables are not expanded and globs are not matched.

The arguments come after those of `severity`, `theme` and `config`, and before the paths. The
options are listed in [Command line options](pawncritic.md#command-line-options). The action chooses
the output format itself (see [Reporting](#reporting)), so do not pass `--format` or `--template`.
Do not pass `--fix`, `--diff` or `--unsafe-fixes` either: every run of pawncritic gets these
arguments, and `--fix` would rewrite the files of the checkout. Use the inputs [`fix`](#input-fix)
and [`unsafe-fixes`](#input-unsafe-fixes) instead.

### Input: `tidy`

`true` also runs `pawntidy --check` over the same files. See [Input booleans](#input-booleans).

### Input: `tidy-args`

Further pawntidy arguments, split like [`args`](#input-args), such as `--config ci/.pawntidy.toml`.
The action passes `--check` and `--format json` itself, so do not pass `--write`, `--diff` or
`--format`. Without `tidy: true` the input has no effect.

```yaml
- uses: davenonymous/sourcepawn-tools@v0
  with:
    paths: scripting
    config: ci/strict.pawncritic.toml
    tidy: true
    tidy-args: --config ci/.pawntidy.toml
```

### Input: `sarif`

`true` writes the violations as SARIF and uploads them to code scanning, instead of writing GitHub
annotations. See [SARIF and code scanning](#sarif-and-code-scanning) and [Input
booleans](#input-booleans).

### Input: `changed-only`

`true` checks only the `.sp` and `.inc` files below `paths` that the pull request or push changed.
See [Changed files only](#changed-files-only) and [Input booleans](#input-booleans).

### Input: `fail-on-violations`

`true` fails the step when pawncritic reports a violation or pawntidy would reformat a file. `false`
reports them and passes. A run that pawncritic or pawntidy cannot complete fails the step either
way. See [When the step fails](#when-the-step-fails) and [Input booleans](#input-booleans).

### Input: `fix`

`true` runs pawncritic once more with `--fix --diff`, which changes no file, and shows the diff
in the job summary and as the artifact `pawncritic-fixes`. The checkout stays as it is. It does not
change which violations are reported or whether the step fails. See [Fixes](#fixes) and [Input
booleans](#input-booleans).

### Input: `unsafe-fixes`

`true` passes `--unsafe-fixes` to the run of [`fix`](#input-fix), so the diff also holds the
[unsafe fixes](pawncritic.md#safe-and-unsafe-fixes) of every policy. It needs `fix: true`; without
it, the action stops with `input unsafe-fixes needs fix: true`. A policy section with
`unsafe_fixes = true` in the configuration file allows the unsafe fixes of that policy without this
input. See [Input booleans](#input-booleans).

### Input booleans

`tidy`, `sarif`, `changed-only`, `fail-on-violations`, `fix` and `unsafe-fixes` take `true` or
`false`, in any letter case. Any other value stops the action; see [Errors of the action
itself](#errors-of-the-action-itself).

## Outputs

| Output | Value |
|---|---|
| `violations` | The number of violations pawncritic reported. `0` when no file was checked. |
| `unformatted` | The number of files pawntidy would reformat. `0` without `tidy: true` or when no file was checked. |
| `sarif-file` | The path of the SARIF file, `$RUNNER_TEMP/pawncritic.sarif`, with `sarif: true`. Empty without it, when `changed-only` left no file to check, and when pawncritic stopped before writing the file. |
| `fixable` | The number of files `pawncritic --fix` would change, with `fix: true`. `0` without it, when no fix applies, when no file was checked, and when the run of `--fix --diff` could not be completed. |
| `fix-patch` | The path of the patch file, `$RUNNER_TEMP/pawncritic-fixes.patch`, with `fix: true` when a fix applies. Empty otherwise. |
| `version` | The sourcepawn-tools version that ran, such as `0.2.1`. With `version: source`, the version in the action's `Cargo.toml`. |

`sarif-file` lets a later step keep the report, for example as an artifact of the run:

```yaml
- id: lint
  uses: davenonymous/sourcepawn-tools@v0
  with:
    sarif: true
    fail-on-violations: false
- if: steps.lint.outputs.sarif-file != ''
  uses: actions/upload-artifact@v4
  with:
    name: pawncritic-sarif
    path: ${{ steps.lint.outputs.sarif-file }}
```

The outputs are strings, as all step outputs are; compare the counts as numbers with `fromJSON()`.
When the action stops with an error of its own, it sets none of them; see [Errors of the action
itself](#errors-of-the-action-itself).

## Versions and downloads

### Releases

Every release of this repository is a tag `vX.Y.Z` whose version matches the workspace version in
`Cargo.toml`. Its assets are listed in [From a release](../BUILD.md#from-a-release).

The major tag `vX` moves to the commit of every release when it is published, so `@v0` points to the
most recently published 0.x release.

### How the version is chosen

| `version` input | Tools that run |
|---|---|
| empty | The release named by `workspace.package.version` in the `Cargo.toml` of the action's ref: `@v0.2.1` runs 0.2.1, `@v0` the release `v0` points to. |
| `X.Y.Z` | The release `vX.Y.Z`, whatever the action's ref. |
| `source` | Built with `cargo build --release --locked` from the action's ref. |

A branch or commit whose `Cargo.toml` names an unreleased version fails with
`gh release download ... failed with status 1`. A ref whose `Cargo.toml` names a released version
runs that release's tools, whatever else changed at that ref.

### Where releases are downloaded from

The action downloads from the releases of the repository it comes from (`github.action_repository`).
With `uses: ./`, where the action is part of the workflow's own checkout, it downloads from the
workflow's own repository. When `github.action_repository` is empty, as it can be inside composite
actions, the action takes `OWNER/REPO` from the path the runner checked the action out to,
`<...>/_actions/OWNER/REPO/REF`.

### Download, SHA-256 check and tool cache

The tools of a version are kept in the runner's tool cache:

| Path | Content |
|---|---|
| `$RUNNER_TOOL_CACHE/sourcepawn-tools/X.Y.Z/<platform>/` | The unpacked archive: `pawncritic`, `pawntidy` and the files beside them. |
| `$RUNNER_TOOL_CACHE/sourcepawn-tools/X.Y.Z/<platform>.complete` | An empty marker file, created after a complete download. |

`<platform>` is `linux-x86_64` or `windows-x86_64`. Only when the marker file exists does the action
use the cached tools; it then logs:

```
Using sourcepawn-tools 0.2.1 from the tool cache
```

Without the marker file, the action:

1. logs `Downloading <archive> from <repository> release vX.Y.Z`, and downloads the archive for the
   runner and `SHA256SUMS` with `gh release download` and the workflow's `github.token`;
2. checks the archive's SHA-256 against its line in `SHA256SUMS`, and stops when the line is missing
   or the hash differs;
3. unpacks the archive into the tool cache, replacing what was there, and creates the marker file.

GitHub-hosted runners start every job on a fresh machine, so they download the tools in every job. A
self-hosted runner keeps the tool cache between jobs and downloads each version once. Tools taken
from the cache are not checked against `SHA256SUMS` again.

## Reporting

pawncritic runs once over the files with `--format json`. Its result gives the GitHub annotations,
the job summary, the outputs and the decision whether the step fails. With `sarif: true` it runs a
second time over the same files with `--format sarif`, and with `fix: true` once more with
`--fix --diff` (see [Fixes](#fixes)). Problems that make pawncritic's result incomplete appear in
the step log, from the first run.

### GitHub annotations

With `sarif: false`, the default, the action writes the violations to the step log as workflow
commands, byte for byte as pawncritic's [`--format github`](output-formats.md#--format-github)
writes them. GitHub turns each into a GitHub annotation on its line, as an error, warning or notice
by its [diagnostic level](output-formats.md#severity-and-diagnostic-level).

The step log of a run on `tests/action/dirty` with `tidy: true`, with the tools in the tool cache:

```
Using sourcepawn-tools 0.2.1 from the tool cache
::warning file=tests/action/dirty/dirty.sp,line=9,col=1,endLine=9,endColumn=5,title=CodeLayout%3A%3AProhibitMixedIndentation::mixed indentation; 1 line is not indented with tabs
::warning file=tests/action/dirty/dirty.sp,line=9,col=27,endLine=9,endColumn=49,title=CodeLayout%3A%3ARequireBracedBlocks::the body of `if` is not in braces
::warning file=tests/action/dirty/dirty.sp,line=9,col=27,endLine=9,endColumn=48,title=Modern%3A%3AProhibitCloseHandle::`CloseHandle()` is superseded by `delete`
would reformat tests/action/dirty/dirty.sp
::error title=SourcePawn Lint::pawncritic reported 3 violations
```

Each `would reformat <path>` line names a file pawntidy would reformat. The last line is the
action's own GitHub error annotation; see [When the step fails](#when-the-step-fails). Without the
tools in the tool cache, the first line is
`Downloading sourcepawn-tools-0.2.1-linux-x86_64.tar.gz from davenonymous/sourcepawn-tools release v0.2.1`,
followed by the output of `gh`.

GitHub shows at most 10 GitHub annotations of each type (error, warning, notice) per step and 50 per
job. The action's own GitHub error annotation counts towards these limits. The [job
summary](#job-summary) lists the violations regardless.

### SARIF and code scanning

With `sarif: true`, pawncritic writes its violations with `--format sarif` to
`$RUNNER_TEMP/pawncritic.sarif`, and the action uploads that file with
`github/codeql-action/upload-sarif@v4` under the category `pawncritic`. No GitHub annotations of
violations are written, and the step log does not list the violations. The results appear in the
repository's Security tab and, in a pull request, on the lines the pull request changes.

The upload needs:

- the job permissions `contents: read` (for the checkout) and `security-events: write`; private
  repositories also need `actions: read`;
- code scanning for the repository; private repositories need GitHub Code Security (Advanced
  Security);
- a token that may write. On pull requests from forks and from Dependabot, `GITHUB_TOKEN` is
  read-only, so the upload fails.

When `changed-only` left no file to check, or pawncritic stopped before writing the SARIF file,
nothing is uploaded.

A failed upload does not fail the step. The action writes this warning and carries on:

```
The SARIF upload failed (does the job have security-events: write, and code scanning on this repository?); the job summary lists the first 200 violations.
```

Do not combine `sarif: true` with `changed-only: true` on `push` events. Each upload replaces the
previous analysis of the category `pawncritic`, so the results of the files a push did not change
would be closed as fixed.

## Job summary

Each run of the action appends a section `SourcePawn Lint` to the job summary, the page GitHub shows
for a workflow run. It is written also when the step fails because of violations, unformatted files
or an incomplete run. It contains:

1. The sourcepawn-tools version that ran.
2. With `changed-only: true`, when a base commit was found or fetched:
   `Changed SourcePawn files checked: <n>`. When `<n>` is 0, the line
   `No SourcePawn file changed; nothing to check.` follows, and the section ends.
3. Under `pawncritic`, one of:
   - `No violations.`;
   - `pawncritic could not complete the run; its errors are in the log of this step.`, when
     pawncritic stopped before checking any file;
   - `pawncritic reported problems before checking any file; they are in the log of this step.`,
     when it ended with status 2 without violations or errors in its report;
   - otherwise: a table of the number of violations per severity, from 5 down; a table of the number
     of violations per policy, the most frequent first, ties by name; and a table of the first 200
     violations with location (`file:line:column`), severity, policy and message. When there are
     more, the line `<n> more violations are not shown; the log of this step has them all.` follows,
     or with `sarif: true`
     `<n> more violations are not shown; the SARIF file has them all; code scanning has them once the upload succeeds.`
     Then, under `Errors (the result is incomplete):`, every file pawncritic could not load and
     every policy that failed on a file, with its file and policy. Problems found before checking,
     such as a custom policy that could not be loaded, are not in pawncritic's [JSON
     output](output-formats.md#--format-json) and only in the step log.
4. With `fix: true`, under `Fixes`, one of:
   - `pawncritic --fix would change nothing.`;
   - `pawncritic --fix could not complete the run; its errors are in the log of this step.`, when
     the run of `--fix --diff` wrote no report;
   - otherwise `` `pawncritic --fix` would fix <n> violations in <m> files. ``, followed by
     ``The patch is the artifact `pawncritic-fixes` of this run.``, and the diff in a collapsed
     block `The diff`. See [Fixes](#fixes).
5. With `tidy: true`, under `pawntidy`, one of:
   - `Every file is formatted.`;
   - `pawntidy could not complete the run; its errors are in the log of this step.`, when pawntidy
     stopped before checking any file;
   - otherwise the list of files pawntidy would reformat, and under `Errors:` every file pawntidy
     could not format, with the reason.

A tool stops before checking any file on a wrong argument, a missing path or a broken `--config`
file. The problem is then only in the step log, and the step fails.

The job summary of a run on `tests/action/dirty` with `tidy: true`:

```markdown
## SourcePawn Lint

sourcepawn-tools 0.2.1

### pawncritic

| Severity | Violations |
|---:|---:|
| 4 | 2 |
| 3 | 1 |

| Policy | Violations |
|---|---:|
| `CodeLayout::ProhibitMixedIndentation` | 1 |
| `CodeLayout::RequireBracedBlocks` | 1 |
| `Modern::ProhibitCloseHandle` | 1 |

| Location | Severity | Policy | Message |
|---|---:|---|---|
| `tests/action/dirty/dirty.sp:9:1` | 4 | `CodeLayout::ProhibitMixedIndentation` | mixed indentation; 1 line is not indented with tabs |
| `tests/action/dirty/dirty.sp:9:27` | 3 | `CodeLayout::RequireBracedBlocks` | the body of `if` is not in braces |
| `tests/action/dirty/dirty.sp:9:27` | 4 | `Modern::ProhibitCloseHandle` | `CloseHandle()` is superseded by `delete` |

### pawntidy

Files pawntidy would reformat (1; `pawntidy --write` fixes them):

- `tests/action/dirty/dirty.sp`
```

## Fixes

Many violations come with a [fix](pawncritic.md#fixing) that pawncritic can apply by itself. With
`fix: true`, the action shows those fixes, so a contributor sees the remedy next to the violation
and can apply it in one step. The action never changes the checkout and never commits: it only
shows the change.

After its first run, the action runs pawncritic once more over the same files with the same
`severity`, `theme`, `config` and `args`, adding `--fix --diff --color never --format json`, and
`--unsafe-fixes` with `unsafe-fixes: true`. `--diff` keeps pawncritic from writing any file; it
prints the diff of the fixes instead. This run does not change the reported violations, the
[outputs](#outputs) other than `fixable` and `fix-patch`, or whether the step fails.

### The Fixes section of the job summary

The [job summary](#job-summary) gets a section `Fixes` after the one of pawncritic. When a fix
applies, it names the counts, points to the artifact, and holds the diff in a collapsed block,
which GitHub shows as `The diff` until it is opened. A diff longer than 200000 characters is cut
there and followed by `The diff is cut here; the patch file has all of it.` The job summary of a run
on `tests/action/dirty` with `fix: true`:

````markdown
### Fixes

`pawncritic --fix` would fix 1 violation in 1 file. The patch is the artifact `pawncritic-fixes` of this run.

<details><summary>The diff</summary>

```diff
--- a/tests/action/dirty/dirty.sp
+++ b/tests/action/dirty/dirty.sp
@@ -6,6 +6,6 @@
 Handle g_hTimer;
 
 public void OnPluginEnd() {
-    if (g_hTimer != null) CloseHandle(g_hTimer);
+    if (g_hTimer != null) delete g_hTimer;
 	g_hTimer = null;
 }
```

</details>
````

### The patch artifact

When a fix applies, the action writes the diff to `$RUNNER_TEMP/pawncritic-fixes.patch`, sets the
output `fix-patch` to that path, and uploads the file with `actions/upload-artifact@v4` as the
artifact `pawncritic-fixes` of the workflow run. The upload needs no permissions beyond the
defaults. It runs also when the step then fails because of violations.

An artifact name can be used once per workflow run. In a matrix, give `fix: true` to one job only
(see [Showing the fixes](#showing-the-fixes)). A failed upload does not fail the step; the action
writes this warning and carries on:

```
The upload of the patch artifact pawncritic-fixes failed (artifact names are unique per workflow run: give fix: true to one job of a matrix); the job summary shows the diff.
```

To apply the patch, download the artifact from the page of the workflow run, unpack it and apply it
at the root of the repository:

```sh
git apply pawncritic-fixes.patch
```

The paths in the patch have the `a/` and `b/` prefixes `git apply` expects when the
[`paths`](#input-paths) are relative, as they are by default. Running `pawncritic --fix` locally,
with the same configuration, gives the same change.

## Changed files only

On a large, older code base, a pull request should get feedback on what it touched, not on every old
violation. With `changed-only: true`, the action compares a base commit with the checked-out commit
(`HEAD`) and checks the files that are:

- in the diff between the two commits and not deleted (added, modified, renamed, copied or with a
  changed type);
- named with the extension `.sp` or `.inc` in any letter case, as the directory search of the tools
  matches them;
- a path of the [`paths`](#input-paths) input or below one.

The action passes these files to the tools by name, so the [ignore
rules](pawncritic.md#ignore-rules) for `.gitignore`, `.ignore` and hidden files do not apply to
them.

The base commit depends on the event that started the workflow:

| Event | Base commit |
|---|---|
| `pull_request`, `pull_request_target` | The pull request's base commit (`pull_request.base.sha`). |
| `push` | The commit before the push (`before`). |
| `push` that created the branch (`before` is all zeros) | None. |
| Every other event | None. |

Without a base commit, the action checks every file below `paths` and logs:

```
changed-only: no base commit on a <event> event, checking all paths
```

When the base commit is not in the checkout, the action fetches it with
`git fetch --no-tags --depth=1`, so a shallow checkout, the default of `actions/checkout`, is
enough. When that fetch fails, the action checks every file below `paths` and writes the notice
`changed-only: could not fetch <sha>, checking all paths`.

When no file is left to check, neither tool runs, the counts and `fixable` are `0`, `sarif-file` and
`fix-patch` are empty and the step passes.

On `pull_request`, `actions/checkout` checks out the merge commit, so the diff holds the pull
request's changes. On `pull_request_target`, it checks out the base branch, so the diff is empty or
holds only base-branch commits, not the pull request's changes.

> **Do not check out the pull request's head under `pull_request_target`.** The step would run with
> a token that may write, and a `.pawncritic.toml` from the pull request can load Lua policies
> through `policy_paths`. Use `pull_request`.

## When the step fails

The step fails with a GitHub error annotation titled `SourcePawn Lint` in these cases. Only one
reason is given: the first that applies, in this order.

| Case | Message | Fails with `fail-on-violations: false` |
|---|---|---|
| pawncritic could not complete the run: exit status 2. | `pawncritic could not complete the run (status 2); its errors are in the log` | yes |
| pawntidy could not complete the run: exit status 2. | `pawntidy could not complete the run (status 2); its errors are in the log` | yes |
| pawncritic reported at least one violation. | `pawncritic reported <n> violations` (`1 violation`) | no |
| pawntidy would reformat at least one file (only with `tidy: true`). | `pawntidy would reformat <n> files` (`1 file`) | no |

Exit status 2 has the causes listed in pawncritic's [Exit status](pawncritic.md#exit-status) and
pawntidy's [Exit status](pawntidy.md#exit-status). For a path `nope`, pawncritic logs:

```
pawncritic: error: nope: no such file or directory
```

With `sarif: true`, when pawncritic checked files, the SARIF upload runs before the step fails, so
the results reach code scanning. When pawncritic stopped before checking any file, it wrote no SARIF
file, `sarif-file` is empty and nothing is uploaded.

### Errors of the action itself

The action stops at once, whatever `fail-on-violations` says, with one of these GitHub error
annotations titled `SourcePawn Lint`:

| Message | Cause |
|---|---|
| `input paths is empty: give at least one path, one per line` | [`paths`](#input-paths) has no path. |
| `input <name> must be true or false, not '<value>'` | A [boolean input](#input-booleans) has another value. |
| `input unsafe-fixes needs fix: true` | [`unsafe-fixes`](#input-unsafe-fixes) is `true` and `fix` is not. |
| `no release build for <os> <arch>; supported runners: Linux X64, Windows X64` | The runner is not supported; see [Runner requirements](#runner-requirements). |
| `cannot tell which repository the action comes from: github.action_repository is empty and <path> is not below _actions/OWNER/REPO/REF` | GitHub did not name the action's repository, the action is not in the workspace, and its path names no repository; see [Where releases are downloaded from](#where-releases-are-downloaded-from). |
| `SHA256SUMS of the release lists no <archive>` | The release's `SHA256SUMS` has no line for the archive. |
| `<archive> has SHA-256 <actual>, but SHA256SUMS says <expected>` | The downloaded archive does not match `SHA256SUMS`. |
| `<archive> holds an entry the data filter refuses: <error>` | The release archive holds an entry that `tarfile`'s data filter does not unpack, such as a link out of the archive. |
| `<archive> holds <name>, which is neither a regular file nor a directory`, `<archive> holds the absolute path <name>`, `<archive> holds <name>, which leaves the archive's directory` | On a Python without `tarfile`'s data filter, the release archive holds an entry the action does not unpack. |
| `program not found: <program>` | `gh`, `git` or `cargo` is needed but not installed, or a tool is missing from its directory. |
| `pawncritic ended with status <n>`, `pawncritic --fix --diff ended with status <n>`, `pawntidy ended with status <n>` | A tool ended with an exit status other than 0, 1 or 2. |
| `pawncritic wrote output that is not JSON: <error>`, `pawntidy wrote output that is not JSON: <error>` | A tool's `--format json` output could not be read, also the report of `--fix --diff` on standard error. |
| `<cargo.toml> has no version = "..." in [workspace.package]` | The action's `Cargo.toml` names no workspace version. |
| `<command> failed with status <n>` | `gh release download` failed (such as for a version without a release), the build with `version: source` failed, or `git diff` failed with `changed-only: true`. |

In these cases the action writes no job summary, sets no outputs and uploads nothing. When the error
comes from pawntidy, the GitHub annotations of pawncritic's violations may already be in the log.

Any other failure of the script is reported as `unexpected error: <type>: <message>`. Only a Python
older than 3.9, which cannot run the script, fails the step without a GitHub annotation titled
`SourcePawn Lint`.

## Runner requirements

| Requirement | Needed for |
|---|---|
| Linux x86_64 or Windows x86_64 (`RUNNER_OS` `Linux` or `Windows`, `RUNNER_ARCH` `X64`) | Always, also with `version: source`. Any other runner, such as macOS or ARM64, stops the action. |
| Python 3.9 or newer, as `python3` on Linux and `python` on Windows | Always. |
| `bash` | Always. |
| `gh` | Downloading a release. |
| `git` | `changed-only: true`. |
| Rust 1.91 or newer, cargo and a C compiler (MSVC on Windows) | `version: source`. |

GitHub's hosted `ubuntu-latest` and `windows-latest` runners come with Python, bash, `gh` and `git`.
On Windows, use `runs-on: windows-latest`; the inputs are the same.

When the runner's default Python is older than 3.9, set up 3.9 or newer before the action:

```yaml
- uses: actions/checkout@v5
- uses: actions/setup-python@v5
  with:
    python-version: "3.9"
- uses: davenonymous/sourcepawn-tools@v0
```
