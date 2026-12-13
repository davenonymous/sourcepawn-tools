// Copyright 2026 davenonymous

//! Handing out changed files, as both tools do it: a [`ChangedFile`] is a
//! file as read with its new text, which is rewritten in place without
//! ever leaving the file half written, or shown as a unified diff,
//! colored for a terminal ([`print_diffs`]).

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

use anstyle::{AnsiColor, Style};

use super::write_stdout;
use crate::terminal::printable_lines;

/// A file as a tool read it, and the text the tool gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: PathBuf,
    /// The text as it was read, with its byte order mark and line endings.
    pub original: String,
    /// The new text.
    pub changed: String,
}

impl ChangedFile {
    /// Whether the new text differs from the text as read.
    pub fn is_changed(&self) -> bool {
        self.original != self.changed
    }

    /// The unified diff from the text as read to the new text, with three
    /// lines of context; empty when the text is the same. A relative path
    /// gets the `a/` and `b/` prefixes `git apply` expects; an absolute
    /// path is named as it is.
    pub fn diff(&self) -> String {
        let name = self.path.display().to_string();
        let (old_name, new_name) =
            if self.path.is_absolute() { (name.clone(), name) } else { (format!("a/{name}"), format!("b/{name}")) };
        let diff = similar::TextDiff::from_lines(&self.original, &self.changed);
        diff.unified_diff().context_radius(3).header(&old_name, &new_name).to_string()
    }

    /// Replaces the file with the new text, never leaving it half written
    /// and writing a symbolic link through to its target; the error is the
    /// whole message, `<path>: cannot write: <reason>`.
    pub fn write(&self) -> Result<(), String> {
        replace_file(&self.path, &self.changed)
            .map_err(|reason| format!("{}: cannot write: {reason}", self.path.display()))
    }
}

/// Writes the diffs of `files` to standard output, as a person or a tool
/// wants them: written to a file or a pipe, the diff stays a patch of the
/// exact bytes; shown on a terminal or colored (with `color`), a control
/// character in it must not command the terminal.
pub fn print_diffs<'a>(files: impl IntoIterator<Item = &'a ChangedFile>, color: bool) -> Result<(), String> {
    let diff: String = files.into_iter().map(ChangedFile::diff).collect();
    let is_shown = color || std::io::stdout().is_terminal();
    let text = if is_shown { printable_lines(&diff) } else { diff };
    if color { write_stdout(&colored_diff(&text), true) } else { write_stdout(&text, false) }
}

/// Replaces the file at `path` with `text`, through a temporary file next
/// to it, so the file is either the old or the new version, never half
/// written. A symbolic link is written through: the temporary file is
/// created next to the link's target and renamed onto the target, so the
/// link stays a link.
fn replace_file(path: &Path, text: &str) -> Result<(), String> {
    let target = std::fs::canonicalize(path).map_err(|error| error.to_string())?;
    let directory = target.parent().ok_or("the file has no directory")?;
    let permissions = std::fs::metadata(&target).map_err(|error| error.to_string())?.permissions();
    let mut temporary = tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
    temporary.write_all(text.as_bytes()).map_err(|error| error.to_string())?;
    temporary.as_file().sync_all().map_err(|error| error.to_string())?;
    std::fs::set_permissions(temporary.path(), permissions).map_err(|error| error.to_string())?;
    temporary.persist(&target).map_err(|error| error.error.to_string())?;
    Ok(())
}

/// The lines of a hunk of a unified diff not yet seen, counted down from
/// its `@@ -start,old +start,new @@` header.
#[derive(Debug, Clone, Copy, Default)]
struct HunkLines {
    old: usize,
    new: usize,
}

impl HunkLines {
    /// The counts of the hunk header `line`; a hunk without readable counts
    /// lasts until a line that cannot belong to a hunk.
    fn of_header(line: &str) -> HunkLines {
        let count = |prefix: char| -> Option<usize> {
            let range = line.split_whitespace().find_map(|part| part.strip_prefix(prefix))?;
            match range.split_once(',') {
                Some((_, count)) => count.parse().ok(),
                None => Some(1),
            }
        };
        match (count('-'), count('+')) {
            (Some(old), Some(new)) => HunkLines { old, new },
            _ => HunkLines { old: usize::MAX, new: usize::MAX },
        }
    }

    fn is_open(self) -> bool {
        self.old > 0 || self.new > 0
    }

    /// Counts `line`, a line of the hunk, off.
    fn take(&mut self, line: &str) {
        let (old, new) = match line.as_bytes().first() {
            Some(b' ') => (1, 1),
            Some(b'-') => (1, 0),
            Some(b'+') => (0, 1),
            _ => (0, 0),
        };
        self.old = self.old.saturating_sub(old);
        self.new = self.new.saturating_sub(new);
    }
}

/// A unified diff with its headers, hunk headers, additions and removals
/// colored. A `---` or `+++` line is a header only outside a hunk, so a
/// removed `--count;` or an added `++i;` is colored as a removal or an
/// addition.
fn colored_diff(text: &str) -> String {
    let paint = |style: Style, line: &str| format!("{style}{line}{style:#}");
    let mut colored = String::with_capacity(text.len());
    let mut hunk = HunkLines::default();
    for line in text.split_inclusive('\n') {
        let in_hunk = hunk.is_open() && line.starts_with([' ', '+', '-', '\\']);
        if in_hunk {
            hunk.take(line);
        } else {
            hunk = HunkLines::default();
        }
        let style = if in_hunk && line.starts_with('+') {
            Style::new().fg_color(Some(AnsiColor::Green.into()))
        } else if in_hunk && line.starts_with('-') {
            Style::new().fg_color(Some(AnsiColor::Red.into()))
        } else if in_hunk {
            colored.push_str(line);
            continue;
        } else if line.starts_with("@@") {
            hunk = HunkLines::of_header(line);
            Style::new().fg_color(Some(AnsiColor::Cyan.into()))
        } else if line.starts_with("+++") || line.starts_with("---") {
            Style::new().bold()
        } else {
            colored.push_str(line);
            continue;
        };
        let (content, ending) = line.strip_suffix('\n').map_or((line, ""), |content| (content, "\n"));
        colored.push_str(&paint(style, content));
        colored.push_str(ending);
    }
    colored
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changed(path: &str, original: &str, new: &str) -> ChangedFile {
        ChangedFile { path: PathBuf::from(path), original: original.to_string(), changed: new.to_string() }
    }

    #[test]
    fn relative_paths_get_git_prefixes() {
        let diff = changed("a.sp", "int a;\n", "int b;\n").diff();
        assert!(diff.starts_with("--- a/a.sp\n+++ b/a.sp\n"), "{diff}");
        assert!(diff.contains("-int a;\n+int b;\n"), "{diff}");
        assert_eq!(changed("a.sp", "same\n", "same\n").diff(), "");
    }

    #[test]
    fn colors_end_before_the_line_break() {
        let colored = colored_diff("@@ -1 +1,2 @@\n+added\n context\n");
        assert!(colored.ends_with("\u{1b}[0m\n context\n"), "{colored:?}");
    }

    #[test]
    fn only_lines_outside_a_hunk_are_headers() {
        let bold = |line: &str| format!("{}{line}{:#}", Style::new().bold(), Style::new().bold());
        let red = Style::new().fg_color(Some(AnsiColor::Red.into()));
        let green = Style::new().fg_color(Some(AnsiColor::Green.into()));
        let first = changed("a.sp", "--count;\n", "++i;\n").diff();
        let second = changed("b.sp", "x\n", "y\n").diff();
        let colored = colored_diff(&format!("{first}{second}"));
        assert!(colored.contains(&format!("{red}---count;{red:#}\n")), "{colored:?}");
        assert!(colored.contains(&format!("{green}+++i;{green:#}\n")), "{colored:?}");
        assert!(colored.contains(&bold("--- a/b.sp")) && colored.contains(&bold("+++ b/b.sp")), "{colored:?}");
    }

    #[test]
    fn a_written_file_has_the_new_text() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("a.sp");
        std::fs::write(&path, "old").unwrap();
        ChangedFile { path: path.clone(), original: "old".to_string(), changed: "new".to_string() }.write().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    }

    #[test]
    fn a_file_that_cannot_be_written_is_named() {
        let directory = tempfile::tempdir().unwrap();
        let missing = directory.path().join("missing.sp");
        let error =
            ChangedFile { path: missing.clone(), original: String::new(), changed: String::new() }.write().unwrap_err();
        assert!(error.starts_with(&format!("{}: cannot write: ", missing.display())), "{error}");
    }
}
