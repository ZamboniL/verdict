# Language pack cases

One file per built-in pack in `src/packs/`, named after it. Each case is a change
to one file and exactly the flags it should raise; `cargo test` runs them all
(`risk::tests::pack_cases`) and lists every case that misses.

```toml
pack = "rust"

[[case]]
name = "unwrap"            # shown when the case misses
path = "src/a.rs"          # must be a file this pack covers
old = ""                   # the file before; empty by default
new = '''
let v = x.unwrap();
'''
flags = ["escape_hatch"]   # exactly these, or [] for none
```

A pack that lists commands (`[commands]`) also has command cases: a shell line
and what it should count as, `test`, `lint`, `build` or `other` (an install, or
anything else):

```toml
[[command]]
run = 'composer require --dev phpunit/phpunit'
kind = "other"
```

A case with `deleted = true` deletes the whole file (`old` is what it held), for
a deleted test file.

A pack with failure patterns (`[commands] failure`) also has output cases: what
a check printed, and whether it shows a failure:

```toml
[[output]]
text = '''
FAILURES!
Tests: 5, Assertions: 7, Failures: 1.'''
failed = true
```

Cases can also be about a pack's manifests (`Cargo.toml`, `composer.json`) and the
files it marks as noise (`composer.lock`, `vendor/`), its test files (`*Test.php`)
and its tools' config (`phpstan.neon`), wherever they are.

`general.toml` holds the cases of the `general` pack, which covers no source files
and lists what belongs to no language (`make`, `brew install`, `vendor/`).

Flag names: `secret`, `test_removed`, `test_skipped`, `assert_weakened`,
`error_swallowed`, `ci_config`, `dependency`, `callers`, `out_of_scope`,
`escape_hatch`, `large_deletion`, `todo`, `debug`, `commented_out`.

A case that fails is a bug in the pack (or the engine): fix that, don't loosen the
case.
