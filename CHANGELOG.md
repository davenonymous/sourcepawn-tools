# Changelog

The release workflow takes the section of a version as the text of its GitHub release: a `## X.Y.Z` heading and
everything up to the next one.

## 0.3.0

- pawncritic: `--fix` applies the fixes policies attach to their violations, rewrites the files and reports the
  violations left. `--fix --diff` changes no file and prints the fixes as a unified diff; `--fix -` prints the fixed
  text of standard input. The report goes to standard error in both cases. Fixes are applied in rounds, with the
  file checked again after each; a fix that collides with another waits for the next round, and a fix that makes the
  file parse worse or changes nothing is not applied, without holding back the others. A file whose fixes still
  change it after 10 rounds is left unchanged, and each policy whose fixes did not settle fails on it (exit status
  2). Fixes of violations silenced by `no critic` are not applied, and the layout is left to pawntidy.
- pawncritic: unsafe fixes, which change what the code does, are applied only with `--unsafe-fixes` or with the new
  policy section key `unsafe_fixes = true`. `unsafe_fixes` can no longer name an option of a policy, and
  `unsafe_fixes = true` in the section of a policy without unsafe fixes is reported as a configuration problem (exit
  status 2).
- pawncritic: the `human` format marks violations with `[fix]`, `[unsafe fix]` or `[fix failed]`, and a line after
  the summary counts them; with `--fix`, `Fixed <n> violations in <m> files.` comes first. The `json` format has a
  `fix` object (or `null`) in every violation, with its edits, whether it is unsafe, its `status` (`available`,
  `not_allowed` or `failed`) and, for a failed fix, the `reason` (`breaks_parse`, `no_change` or `did_not_settle`);
  with `--fix`, the document has a `fixed` object. Its version stays 1.
  `--explain` shows a `Fixes:` line for a policy with fixes.
- pawncritic: built-in policies with fixes. Safe: `Modern::ProhibitCloseHandle`, `Modern::ProhibitOldDeclarations`,
  `Modern::ProhibitOldTypeTags`, `Modern::ProhibitTagCasts`. Unsafe: `Bugs::RequireInclusiveMaxClients`,
  `Modern::RequireNewDecls`, `Modern::RequireSemicolons`, `Security::ProhibitNonLiteralFormat`. Both:
  `Malicious::ProhibitObfuscatedStrings`.
- pawncritic: policies declare their fixes with the new policy table key `fixes` (`"safe"`, `"unsafe"` or `"both"`)
  and attach them with `fix` in the `extra` table of `ctx:report`: a replacement string, or a list of edits.
  `ctx:report` checks a fix table fully: an unknown key of a fix table or an edit, a hole in `fix.edits` and an
  `unsafe` that is no boolean are errors of the policy, and errors about an edit name its index. Other keys of
  `extra` stay ignored.
- pawncritic: library members for writing fixes: `lines.code_start` and `lines.insertion`, which gives no edit
  where the new line would start inside a token such as a block comment; `tags.type_name` and `tags.type_edit`,
  the new-style type of an old tag and the edit that writes it; `calls.literal_pieces`, `calls.decode_literal` and
  `calls.encode_literal`, a string literal's escapes as the compiler reads and writes them;
  `declarations.variables_by_name`, `declarations.visible_declaration`, `declarations.declared_type` and
  `declarations.is_const`, the declaration a name refers to and the type it declares. `calls.string_value`
  decodes escapes as the compiler does too: a hex escape takes at most two digits, so `\x4g` is the character of
  code 4 and a `g`.
- Action: the inputs `fix` and `unsafe-fixes` show what `pawncritic --fix` would change, as a diff in the job summary
  and as the patch artifact `pawncritic-fixes`, without changing the checkout. New outputs `fixable` and
  `fix-patch`.
- pawn-core: rewriting files in place and showing unified diffs moved from pawntidy into pawn-core, shared by
  `pawntidy --write`, `pawntidy --diff` and `pawncritic --fix`.
- pawntidy: the colored `--diff` no longer shows a removed line that starts with `--`, such as `--count;`, or an added
  line that starts with `++`, such as `++i;`, as a bold header; only the `---` and `+++` lines before a file's first
  hunk are headers.

## 0.2.1

- pawn-core: a `//` comment ends at its line break also after a backslash, as for the compiler (which reports error
  49); the next line is code again. A directive continues after a backslash also when spaces or tabs follow it, as
  for the compiler.
- pawntidy: a line whose comment ends in a backslash and a space, such as a Windows path, no longer makes the file
  fail verification. A directive continued after a backslash and whitespace keeps its item as it is (reason
  `line_splice`), since the parser does not continue it.
- pawncritic: `Malicious::ProhibitObfuscatedStrings` reports a char array of character codes that ends in the
  terminator `0`; the `0` does not count toward `min_length`.
- pawncritic: a `no critic` after only comments on its line, such as `/* header */ // no critic`, counts as on a line
  of its own, so it covers the rest of the block or, before the first code, the whole file.
- pawncritic: the hint of `Modern::ProhibitTagCasts` no longer doubles the parentheses of a parenthesized value, and
  the hint of `Security::ProhibitCommandInjection` fits input that is not a player.
- docs: the documentation is rewritten for readers, and every example in it is checked against the release build.

## 0.2.0

- Breaking: pawncritic's `CodeLayout::RequireTabIndentation` is replaced by `CodeLayout::ProhibitMixedIndentation`
  (severity 4), which reports a file that mixes tabs and spaces, against the style most of its lines use or the one
  set by its option `indent_style`. There is no alias: a `.pawncritic.toml` that names the old policy is now a
  configuration error, and `no critic` annotations naming it no longer silence anything.
- pawntidy: indentation with spaces, with the new keys `indent_style` (`"tabs"`, the default, or `"spaces"`) and
  `indent_width` in `.pawntidy.toml`.
- pawncritic: 16 new policies that report security risks and malicious code, with the new themes `security` and
  `malicious`. `Malicious::` (severity 5): `ProhibitClientSlowhack`, `ProhibitDangerousDownloads`,
  `ProhibitObfuscatedStrings`, `ProhibitPasswordConVars`, `ProhibitSteamIdBackdoors`, `ProhibitVguiCommandBypass`.
  `Security::`: `ProhibitAbsolutePaths`, `ProhibitCodeFileWrites`, `ProhibitCommandInjection`,
  `ProhibitHardcodedEndpoints`, `ProhibitNonLiteralFormat`, `ProhibitPathTraversal`, `ProhibitSecretFileAccess`,
  `ProhibitServerControlCommands`, `ProhibitShellExecution`, `ProhibitSqlInjection`.
- pawncritic: the Lua libraries `calls`, `paths` and `taint` for policies.

## 0.1.0

- First release: pawncritic and pawntidy for Linux and Windows (x86_64), and the GitHub Action SourcePawn Lint.
