---
title: "Risk flags"
slug: docs/risk-flags
---

A risk flag marks a hunk or a file that's worth a closer look: a deleted test, a
swallowed error, a possible secret. verdict finds them with patterns, so they point
you at code to read. They don't prove anything is wrong, and they miss things. They
never go to the agent.

Flags show in the file's heading and rail row, colored by severity, and hunk-level
flags appear in the hunk's context strip above the code. Files with flags come first
in the review. `verdict pack flags` prints the flags for your unreviewed changes
without opening a review:

```sh
verdict pack flags
```

```text
Cargo.toml	dependency
```

## The flags

| Name | Shown as | Severity | Raised when |
|---|---|---|---|
| `secret` | possible secret | high | an added line looks like a key or token: AWS and GitHub tokens, `sk-` and Slack tokens, private key headers, or a long quoted value assigned to a name like `api_key`, `secret`, `password` or `auth_token` |
| `test_removed` | test removed | high | a test definition is removed, or a file that holds tests is deleted ([Deleted files](#deleted-files)) |
| `test_skipped` | test skipped | high | a test is marked as skipped (`#[ignore]`, `.skip(`, and the like) |
| `assert_weakened` | assertions removed | high | a hunk removes more assertions than it adds, or adds an assertion that can't fail |
| `error_swallowed` | error swallowed | high | an error handler that does nothing is added (`except: pass`, an empty `catch`) |
| `ci_config` | CI or tooling config | high | a CI file, or the config of a linter, formatter or type checker, changes |
| `dependency` | dependencies changed | medium | a line is added in the dependency section of a manifest (`Cargo.toml`, `package.json`, `requirements.txt`, ...) |
| `callers` | callers not updated | medium | a function's signature changes, and files without uncommitted changes still call it |
| `escape_hatch` | escape hatch | medium | an added line uses a way around the type checker or error handling (`unwrap()`, `any`, `@ts-ignore`, `#[allow(...)]`) |
| `large_deletion` | large deletion | medium | a hunk removes at least 30 lines and adds fewer than a third as many |
| `todo` | TODO left | low | an added comment has a `TODO`, `FIXME`, `XXX` or `HACK` marker |
| `debug` | debug output | low | an added line prints debug output (`dbg!`, `console.log`, `var_dump`, ...) |
| `commented_out` | commented-out code | low | an added comment reads as code, such as `// foo(bar);` or `// let x = 1;`. A call needs its `(` right after the name, so `// Deprecated (use bar instead)` reads as prose. |

Debug output and escape hatches in test files don't raise flags.

## Which files get which flags

`secret`, `todo`, `large_deletion`, deleted test files, CI files and
dependency manifests are checked in every file. The other flags depend on what one
language's code looks like, so they come from verdict's [language
packs](language-packs.md), and a pack's patterns only run on its own language's
files. JavaScript's `.skip(` never flags a Rust iterator, for example.

verdict has packs for Rust, JavaScript and TypeScript, Python, Go, Java and Kotlin,
PHP, Ruby, shell and CSS. Files in other languages only get the flags that every
file gets.

Patterns about code only look at code. verdict uses the file's syntax highlighting
grammar to tell code from strings and comments, so `unwrap()` inside a string
doesn't count, and a `TODO` only counts in a comment.

## The callers check

When a hunk changes the parameters of a function, verdict searches the files that
have no uncommitted changes for calls to it by name. Those calls weren't updated
along with the signature. The search skips names that are too common to search
for (`new`, `default`, `__construct`), and skips a function when another function
has the same name, because their calls can't be told apart. It doesn't flag a
signature that a formatter only spread over more lines.

## Deleted files

A file deleted as a whole gets no flags for what it removes. Deleting a file
removes its tests, its assertions and all of its lines, and its diff already shows
that the whole file is gone. The one exception is a deleted file that holds tests,
which gets `test_removed`. That's a file matched by a test file pattern that names
the file itself (`*_test.go`, `test_*.py`, `*.spec.*`), or a source file of a
language pack inside a test directory (`tests/cli.rs`, `src/__tests__/a.ts`). A
fixture, a README or other data in a test directory (`tests/fixtures/a.json`,
`testdata/in.txt`) doesn't count.
