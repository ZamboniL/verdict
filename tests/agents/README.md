# Agent pack cases

One file per built-in agent pack in `src/agents/`, named after it. `tests/agents.rs`
runs every case against the built binary through `verdict agent`, as its own test
named after the pack and the case. One runs on its own with
`cargo test --test agents -- --exact claude/edit` (without `--exact`, a filter
matches by substring), and `cargo test --test agents -- --list` shows every name.
`agents::tests::agent_case_files` checks that each built-in pack has its file, and
that it has a case for each event in the pack's `[events]`, each tool in its
`[tools]`, its `block` and `context` replies, each `allow_*` reply it sets, and
its resume command.

```toml
agent = "claude"

# A hook's JSON input, piped to `verdict agent read`.
[[input]]
name = "edit"              # shown when the case fails
json = '{"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Edit","tool_input":{"file_path":"/repo/a.rs"}}'
want = { event = "pre_tool", tool = "edit", file = "/repo/a.rs" }
```

`want` checks only the fields it lists: `event`, `session`, `cwd`, `transcript`,
`prompt`, `tool` (`edit`, `shell` or `other`), `file`, `command` and
`last_message`. `""` is a field verdict didn't find. An input verdict should
ignore (no session, or an event the pack doesn't map) has `ignored = true`
instead of `want`.

```toml
# What `verdict agent reply` prints, exactly, without the final newline.
[[reply]]
kind = "block"             # block, context or allow
message = "Fix it."        # for block and context
want = '{"decision":"block","reason":"Fix it."}'

[[reply]]
kind = "allow"
event = "pre_tool"         # prompt, pre_tool, post_tool, stop or end
want = ""                  # "" when the pack prints nothing

# The command that resumes an ended session; [] when the pack can't.
[[resume]]
session = "abc"
message = "Fix it."
want = ["claude", "--resume", "abc", "Fix it."]
```

A case that fails is a bug in the pack (or the engine): fix that, don't loosen the
case.
