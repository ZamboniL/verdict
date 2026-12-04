---
title: "Language packs"
slug: docs/language-packs
---

A language pack tells verdict what one language's code looks like: how it writes
tests, assertions, comments and function signatures, which calls are escape
hatches or debug output, which files are lockfiles and tool configs, and which
commands run its tests, linters and builds. Most [risk flags](risk-flags.md) and
the [Turn overview](turn.md)'s list of checks come from the packs.

The packs also drive [code navigation](keys.md). `Ctrl+P` with `@` finds the symbols a
change defines, and `d` tells definitions from references, by each pack's
`definition` patterns and `[[symbol]]` entries. When `d` offers a hunk's
identifiers to pick from, the pack's `keywords` go last. A file no pack covers
is read with every pack's patterns and keywords.

## The built-in packs

| Pack | Files |
|---|---|
| `rust` | `.rs` |
| `javascript` | `.js`, `.jsx`, `.mjs`, `.cjs`, `.ts`, `.tsx`, `.mts`, `.cts` |
| `python` | `.py`, `.pyi` |
| `go` | `.go` |
| `java` | `.java`, `.kt`, `.kts` (Java and Kotlin) |
| `ruby` | `.rb`, `.rake` |
| `shell` | `.sh`, `.bash`, `.zsh`, and scripts whose grammar is `shellscript` (from a `#!` line) |
| `css` | `.css`, `.scss`, `.less` |
| `php` | `.php`, `.phtml`, but not Blade templates (`.blade.php`) |
| `general` | no source files: the commands, noise and config files that belong to no language (`make`, `brew install`, `vendor/`, `.gitlab-ci.yml`) |

The built-in packs are compiled into verdict. To add a pack, or use your own
version of a built-in one, without rebuilding verdict, put it in a
[plugin](plugins.md). To add a pack to verdict itself, follow [Add a language
pack](#add-a-language-pack).

## See what the packs make of something

`verdict pack` prints what the packs make of a change, a command or a check's
output, without opening a review:

```sh
verdict pack flags
```

```text
Cargo.toml	dependency
```

`verdict pack flags [PATH]` prints one line per flag on the unreviewed changes of
the repository that holds `PATH`: the file, a tab, and the flag's name.

```sh
verdict pack command cargo test
```

```text
test
```

`verdict pack command COMMAND...` prints what a shell command counts as when the
agent runs it: `test`, `lint`, `build` or `other`.

```sh
cargo test 2>&1 | verdict pack output
```

`verdict pack output` reads a check's output on stdin and prints `failed` or
`passed`, from the packs' failure patterns.

## Add a language pack

This adds a pack to verdict itself, for everyone. For a pack only you use, write a
[plugin](plugins.md) instead. You need a checkout of verdict and a Rust toolchain (see [Build from
source](install.md#build-from-source)).

1. Write the pack. Create `src/packs/<name>.toml`, starting from the pack closest
   to your language. `php.toml` and `rust.toml` use most of the
   [format](#the-pack-format).

2. Register it. Add a line to `BUILTIN` in `src/packs/mod.rs`:

   ```rust
   ("kotlin", include_str!("kotlin.toml")),
   ```

3. Write its test cases in `tests/packs/<name>.toml`. For each pattern, add a
   change it should flag and a similar one it shouldn't. A pack with `[commands]`
   also needs `[[command]]` cases, and a pack with `failure` patterns needs
   `[[output]]` cases. The case format is in
   [`tests/packs/README.md`](https://github.com/ZamboniL/verdict/blob/main/tests/packs/README.md).

4. Run the pack's cases, then everything:

   ```sh
   cargo test --test packs -- kotlin/
   cargo test
   ```

   Each case is its own test, named `<pack>/<case>`. `cargo test` also fails if a
   built-in pack has no case file.

5. Try it on a real change. Make a change in a scratch repository, run
   `cargo run -- pack flags` there, then `cargo run -- .` to see it in a review.

A case that fails is a bug in the pack or in verdict. Fix that rather than
loosening the case.

## The pack format

A pack is a TOML file. Every key except `version` and `name` is optional, and an
unknown key is an error. Patterns are regular expressions in
[fancy-regex](https://docs.rs/fancy-regex) syntax, so lookaround works. Write them
in single quotes (`'...'`) so backslashes need no escaping. Globs match paths
relative to the repository root, and `**` crosses folders.

This is the whole `css` pack:

```toml
version = 1
name = "css"
extensions = ["css", "scss", "less"]
grammars = ["css", "scss", "less"]

noise = ["**/*.min.css"]
config = ["**/.stylelintrc*", "**/stylelint.config.*"]

[commands]
failure = ['✖ [1-9]\d* problems?']
lint = ["stylelint"]

[[rule]]
kind = "escape_hatch"
pattern = '!important\b'
```

### Top-level keys

| Key | Type | Meaning |
|---|---|---|
| `version` | integer | the pack format; must be `1` |
| `name` | string | the pack's name, the same as its file name |
| `extensions` | strings | file extensions it covers, without the dot |
| `grammars` | strings | grammar names it covers, for files whose extension says nothing, such as a script with a `#!` line. `verdict lang FILE` shows a file's grammar. |
| `exclude` | globs | paths it doesn't cover even though their extension matches (`**/*.blade.php`) |
| `line_comments` | strings | what starts a line comment |
| `doc_comments` | strings | what starts a doc comment, which counts as prose even when it shows code |
| `use_grammar` | bool | tell code, strings and comments apart with the file's grammar. Default `true`. Set it to `false` when the grammar treats too much as a string, as the shell grammar does. |
| `single_quote_strings` | bool | `'...'` is a string. Default `true`. Rust sets `false`, because `'a` is a lifetime there. |
| `raw_strings` | bool | Rust's `r"..."` and `r#"..."#` strings. Default `false`. |
| `test_region` | string | where test code sits inside other files. The one value is `"cfg_test_mod"`: from a `#[cfg(test)]` module to the end of the file. |
| `noise` | globs | lockfiles, generated and vendored files to fold and sort last |
| `test_paths` | globs | test files (`**/*_test.go`) and test directories (`**/tests/**`). Debug output and escape hatches in them don't raise flags, and deleting a test file raises `test_removed`. |
| `config` | globs | the config files of its tools (`**/tsconfig*.json`), which raise `ci_config` when they change |
| `common_names` | strings | function names too common to search for callers by name (`new`, `__construct`) |
| `keywords` | strings | the language's words (`let`, `def`, `nil`), which go last when `d` offers a hunk's identifiers. The `general` pack's keywords count for every file. |

### `[roles]`

Patterns verdict uses in its own checks. Each is a list of regular expressions.

| Key | Matches |
|---|---|
| `test_def` | a line that defines a test |
| `assert` | a line that asserts something. A hunk that removes more of these than it adds raises `assert_weakened`. |
| `definition` | a line that defines a function, with the name captured as `(?<n>...)`. Quick-open's `@` and `d` use it too. |
| `method` | a definition of a method, which is called on something rather than by its bare name |
| `swallow_open` | an error handler left open at the end of its line (`except:`, `catch (e) {`) |
| `swallow_body` | what closes that handler on the next line of code without doing anything (`pass`, `}`) |
| `code_like` | text after a comment marker that reads as code, for `commented_out` |

### `[signature]`

How a function signature is written, so a changed signature can be told from one
that a formatter only spread over several lines.

| Key | Default | Meaning |
|---|---|---|
| `params` | `"()"` | the two brackets around the parameters, or `""` for a language that separates them with spaces |
| `ends` | `"{;"` | the characters that end a signature, outside its parameters |

### `[commands]`

The commands of the language's tools, as words matched against the commands the
agent ran. They decide what the Turn overview counts as a test, a lint or a build.

| Key | Meaning |
|---|---|
| `test` | runs tests (`cargo test`, `pytest`) |
| `lint` | checks without running (`cargo clippy`, `ruff`) |
| `build` | compiles (`cargo build`, `tsc`) |
| `install` | installs packages. A command that matches here counts as `other`, even when it names a test tool (`composer require --dev phpunit/phpunit`). |
| `failure` | regular expressions for what a failed run prints (`test result: FAILED`), to catch a failure a pipe hid from the exit code |

### `[[manifest]]`

A file that declares dependencies. Each added line inside a dependency section
raises `dependency`.

| Key | Meaning |
|---|---|
| `file` | the file name, as a glob (`Cargo.toml`, `requirements*.txt`) |
| `format` | how the file is written: `toml`, `json`, `yaml`, `lines` or `any` |
| `dependencies` | the tables, keys or line starts that hold dependencies |

| Format | An added line counts when |
|---|---|
| `toml` | it's inside a table, or a `key = [` array, named by one of the keys (`[dependencies]`, `[target.'cfg(unix)'.dependencies]`) |
| `json` | it's inside an object whose key is one of the keys (`"require": {`) |
| `yaml` | it's under one of the keys, at any depth, by indentation |
| `lines` | it starts with one of the keys (`gem`), or it's inside a block opened by one (`require (` ... `)`). With no keys, every line that isn't a comment counts. |
| `any` | always |

### `[[rule]]`

A flag to raise when a pattern matches part of an added line.

| Key | Meaning |
|---|---|
| `kind` | `test_skipped`, `assert_weakened`, `error_swallowed`, `escape_hatch`, `todo` or `debug` |
| `pattern` | one regular expression, or a list of them |
| `on` | which part of the line to match: `code` (default: string contents emptied, comments removed), `comment` (the comment text only) or `raw` (the line as written) |

### `[[symbol]]`

A line that defines something other than a function: a type, a constant, a
module or a macro. Quick-open's `@` lists these with their kind, and `d` counts
them as definitions. The first entry whose pattern matches wins, so list a
narrow pattern before a wide one.

| Key | Meaning |
|---|---|
| `kind` | `struct`, `enum`, `trait`, `interface`, `class`, `type`, `const`, `module` or `macro` |
| `pattern` | one regular expression, or a list of them, with the name captured as `(?<n>...)` |

```toml
[[symbol]]
kind = "struct"
pattern = '^\s*(pub(\([^)]*\))?\s+)?(struct|union)\s+(?<n>\w+)'
```

The `general` pack's entries cover languages without a pack of their own, such
as C's `#define` and C#'s `class`. They don't apply to files another pack covers.
