---
title: "Agent packs"
slug: docs/agent-packs
---

An agent pack tells verdict how to talk to one coding agent. Each agent sends its
hooks a JSON object of its own shape, names its events and tools its own way, and
expects its own reply on stdout. The pack maps all of that onto the five things
verdict does during a session: open a turn when you send a prompt, snapshot files
before a tool runs, diff what a shell command changed, open the review when the
agent stops, and end the session. Everything in between, from the review to the
[feedback message](feedback.md), is the same for every agent.

A pack is one TOML file. verdict has packs built in, and a
[plugin](plugins.md) can add more or replace a built-in one.

## The built-in packs

| Pack | Agent |
|---|---|
| `claude` | Claude Code. It's the default when nothing names a pack. |
| `antigravity` | Google Antigravity |
| `codex` | OpenAI's Codex CLI |

`verdict setup --hooks --agent NAME` connects an agent through its pack, and the
hooks it installs run `verdict hook --agent NAME`. See
[`verdict setup`](cli.md#verdict-setup).

### Codex

`verdict setup --hooks --agent codex` writes the hooks to `~/.codex/hooks.json`
and the skill to `~/.agents/skills/verdict/SKILL.md`, where Codex reads them. With
`--project`, they go in the repository's `.codex/hooks.json` and
`.agents/skills/`, and Codex only runs project hooks in a project you trust.
Codex doesn't run a hook it hasn't seen before until you trust it, so open Codex
after setup, run `/hooks`, and trust verdict's hooks. If you set `CODEX_HOME`,
setup still writes to `~/.codex`, so copy `hooks.json` there yourself.

Codex edits files with `apply_patch`, which can change several files at once.
verdict handles it like a shell command: it snapshots the repositories the session
works in before the patch, and diffs them after it. Codex's transcript isn't a
stable format, so verdict doesn't read it, and the review has no
[Turn overview](turn.md).

Codex's `workspace-write` sandbox makes `.git` read-only, so `verdict note` and
the `verdict hook --commit` command a review asks for can't write there. Codex
runs its hooks outside the sandbox, so the pack [relays](#relay) both commands:
when Codex is about to run one, the hook runs it instead and tells Codex what it
printed. Codex shows it as a command its hook blocked:

```text
Command blocked by PreToolUse hook: verdict ran this command for you, outside your sandbox, so don't run it again. It exited with status 0 and printed:
verdict: note on main.rs, line 2, saved. Command: /home/you/.cargo/bin/verdict note main.rs:2 "Greets with hello" --why "Asked for in the prompt."
```

## Add an agent pack

An agent pack goes in a plugin's `agents/` folder. This adds a pack named `mine`,
started from a copy of the Claude Code pack.

1. Make the plugin's folder, with an `agents/` folder inside it:

   ```sh
   mkdir -p ~/.config/verdict/plugins/mine/agents
   ```

2. Write `~/.config/verdict/plugins/mine/plugin.toml`:

   ```toml
   version = 1
   name = "mine"
   description = "My agent"
   ```

3. Write the pack in `~/.config/verdict/plugins/mine/agents/mine.toml`. Copy
   [`src/agents/claude.toml`](https://github.com/ZamboniL/verdict/tree/main/src/agents)
   and change it for your agent: set `name = "mine"`, `display` to the agent's
   name (`My Agent` here), and the rest to what the agent sends and expects. The
   keys are in [The pack format](#the-pack-format).

4. Check that verdict loaded it:

   ```sh
   verdict plugins
   ```

   ```text
   Plugins dir: /home/you/.config/verdict/plugins

   mine: My agent
     /home/you/.config/verdict/plugins/mine
     agent mine (My Agent)
   ```

5. Connect the agent:

   ```sh
   verdict setup --hooks --agent mine
   ```

A pack named after a built-in one, such as `claude`, replaces it. `verdict plugins`
marks it `[replaces built-in]`. When two plugins have an agent pack of the same
name, the one in the plugin whose folder name sorts first is used.

If you remove the plugin later, hooks that still run `verdict hook --agent mine`
fall back to the `claude` pack. Run `verdict setup --remove --agent mine` before
you remove it.

## Try a pack

`verdict agent` shows what a pack makes of a hook's input and what it prints back,
without running a hook or opening a review. `--agent` picks the pack, built-in or
from a plugin, and defaults to `claude`.

`verdict agent read` reads a hook's JSON on stdin and prints what verdict reads
from it:

```sh
echo '{"hook_event_name":"PreToolUse","session_id":"s1","cwd":"/repo","tool_name":"Bash","tool_input":{"command":"cargo test"}}' | verdict agent read
```

```text
{"event":"pre_tool","session":"s1","cwd":"/repo","transcript":null,"prompt":"","tool":"shell","file":null,"command":"cargo test","last_message":null}
```

`tool` is `edit` for a tool that writes the file in `file`, `shell` for a shell
command in `command`, and `other` for any other tool. It prints `null` when verdict
would ignore the input, because it names no session or its event isn't in the
pack's `[events]`. When the input has no working directory, `cwd` is the directory
you ran `verdict agent` in.

`verdict agent reply` prints the replies:

```sh
verdict agent --agent antigravity reply block "Fix the test."
verdict agent --agent antigravity reply allow pre_tool
```

```text
{"decision":"continue","reason":"Fix the test."}
{"decision":"allow"}
```

`reply block MESSAGE` is what the agent gets when a review sends feedback, and
`reply context MESSAGE` is what it gets on your next prompt when the feedback
waited for one. `reply allow EVENT` is what it gets when nothing needs to be said,
for an event of `prompt`, `pre_tool`, `post_tool`, `stop` or `end`. It prints
nothing when the pack prints nothing for that event. `reply relay MESSAGE` is what
it gets after the hook ran a [relayed](#relay) command that printed `MESSAGE`.

`verdict agent relay COMMAND` prints the arguments the hook runs verdict with when
the agent is about to run the shell command `COMMAND`, or `null` when the agent
runs it itself:

```sh
verdict agent --agent codex relay 'verdict note a.rs:3 "Refill by time"'
verdict agent --agent codex relay 'verdict note a.rs:3 x && make'
```

```text
["note","a.rs:3","Refill by time"]
null
```

`verdict agent resume SESSION MESSAGE` prints the command that resumes an ended
session, as a JSON array, or `null` when the pack has no `[resume]`:

```sh
verdict agent resume abc "Fix the test."
```

```text
["claude","--resume","abc","Fix the test."]
```

## The pack format

```toml
version = 1
name = "claude"
display = "Claude Code"
author = { env = "CLAUDECODE", name = "Claude" }
transcript = "claude-jsonl"

[input]
event = "/hook_event_name"
session = "/session_id"
cwd = "/cwd"
transcript = "/transcript_path"
prompt = "/prompt"
tool = "/tool_name"
file_path = ["/tool_input/file_path", "/tool_input/notebook_path"]
command = "/tool_input/command"
last_message = "/last_assistant_message"

[events]
UserPromptSubmit = "prompt"
PreToolUse = "pre_tool"
PostToolUse = "post_tool"
Stop = "stop"
SessionEnd = "end"
"*" = "stop"

[tools]
edit = ["Edit", "Write", "MultiEdit", "NotebookEdit"]
shell = ["Bash"]

[reply]
context = "{message}"
block = { decision = "block", reason = "{message}" }

[resume]
command = ["claude", "--resume", "{session}", "{message}"]

[install]
layout = "matcher_groups"
user_dir = "~/.claude"
project_dir = ".claude"
settings = "settings.json"
skill = "skills/verdict/SKILL.md"

[[install.hooks]]
event = "Stop"
timeout = 86400
```

An unknown key is an error, and so is a pack that doesn't parse. A plugin with a
bad agent pack is skipped, with the reason under `Warnings:` in `verdict plugins`.

### Top-level keys

`version`
: The pack format. Required, and must be `1`.

`name`
: The pack's name, used by `--agent` and stored with each session. Required.

`display`
: The agent's name as people know it, shown by `verdict setup` and
  `verdict plugins`. Required.

`author`
: Who signs [`verdict note`](agent-notes.md) when it runs inside the agent: `env`
  is an environment variable the agent sets for the commands it runs, and `name`
  is the author. Unset: notes from inside the agent aren't signed as it.

`transcript`
: How to read the agent's transcript. `claude-jsonl` reads Claude Code's, which
  fills the [Turn overview](turn.md). `none` (the default) reads nothing, so the
  review has no Turn overview and takes the agent's last reply from `last_message`.

### `[input]`

Where each value is in the hook's JSON input, as a
[JSON pointer](https://www.rfc-editor.org/rfc/rfc6901) such as `/tool_input/command`.
Each key takes one pointer or a list, and verdict uses the first one that points
at a string.

| Key | What it is |
|---|---|
| `session` | The session's id. Required. An input without one is ignored. |
| `event` | The hook's event name, looked up in `[events]`. |
| `cwd` | The session's working directory. Unset or missing: the hook's own. |
| `transcript` | The path of the agent's transcript. |
| `prompt` | The prompt you sent, on a `prompt` event. |
| `tool` | The name of the tool a tool event is about, looked up in `[tools]`. |
| `file_path` | The file an edit tool writes. |
| `command` | The command a shell tool runs. |
| `last_message` | The agent's last reply. A blank one counts as missing. |

### `[events]`

Maps the agent's event names to what verdict does:

| Value | What verdict does |
|---|---|
| `prompt` | Opens a turn, and hands over feedback that waited for your next prompt. |
| `pre_tool` | Snapshots the file an edit tool is about to write, or the repositories a shell command may change. |
| `post_tool` | Diffs what a shell command changed. |
| `stop` | Opens the review. |
| `end` | Ends the session. |

The key `"*"` stands for any event the table doesn't name. Without it, verdict
ignores those events.

### `[tools]`

`edit`
: Tools that write the one file `file_path` names.

`shell`
: Tools that run a shell command, which may change any file.

verdict ignores other tools. Both default to empty.

### `[reply]`

What verdict prints back to the agent. A string prints as it is, and a table
prints as a JSON object. `{message}` anywhere in it, including inside the table's
strings, is the feedback.

`block`
: Printed on `stop` when a review sends feedback, so the agent carries on with it.
  Required.

`context`
: Printed on `prompt` when feedback waited for your next prompt. Required.

`allow_prompt`, `allow_pre_tool`, `allow_post_tool`, `allow_stop`, `allow_end`
: Printed when that event needs no feedback. Unset: verdict prints nothing, which
  is all Claude Code needs. Set them for an agent that expects a reply to every
  hook, such as `allow_pre_tool = { decision = "allow" }`.

### `[resume]`

`command`
: The command that resumes an ended session with the feedback as its next prompt,
  as a list of arguments. `{session}` is the session's id and `{message}` the
  feedback. Without `[resume]`, the feedback of a
  [`verdict session`](sessions.md) review waits for your next prompt in that session.

### `[relay]`

Some agents run commands in a sandbox where `.git` is read-only, which keeps
`verdict note` and `verdict hook --commit` from working. Their hooks run outside
the sandbox. With `[relay]`, when the agent is about to run one of those commands,
the `pre_tool` hook runs it in the session's working directory and prints `reply`
instead of the allow reply, which should stop the agent running its own copy.

The hook only takes a command that runs verdict and nothing else: a program named
`verdict` (any path) and its arguments, in plain words or quotes. A command with
`;`, `&&`, a pipe, a redirect, `$`, backticks, a glob or a `~` runs in the agent as
it is, and so does `verdict note --stdin`.

`commands`
: Which commands to relay: `note` for `verdict note`, `commit` for
  `verdict hook --commit`. Required.

`reply`
: What to print on `pre_tool` after running the command. `{message}` is the
  command's exit status and what it printed. Required. For Codex, it's a denied
  `PreToolUse` with `{message}` as the reason.

A relayed `verdict note` signs the note with the pack's `author`.

### `[install]`

Where `verdict setup` writes the hooks, the skill and the commit permission.

`layout`
: How the settings file lists hooks. `matcher_groups` is Claude Code's:
  `{"hooks": {EVENT: [{"matcher": M, "hooks": [...]}]}}`, with allowed commands in
  `permissions.allow`. `named_hook` is Antigravity's: `{"verdict": {EVENT: [...]}}`.
  Required.

`user_dir`
: The agent's folder for your user. `~/` is your home folder. Required.

`project_dir`
: The agent's folder in a repository, relative to its root, used by
  `setup --project`. Required.

`settings`
: The settings file in either folder. Required.

`other_settings`
: Other settings files there that may run verdict's hook too. `setup` doesn't
  write them, but warns when they do.

`skill`
: Where the [skill](cli.md#verdict-skill) goes, relative to the folder. Unset:
  no skill.

`permission`
: The rule that lets the agent run `verdict hook --commit` without asking.
  `{bin}` is the verdict binary the hooks run. Unset: the agent asks before each
  commit.

`[[install.hooks]]`
: One hook to install. `event` is the agent's event name, `matcher` (optional) is
  which tools it runs for, in the agent's matcher syntax, and `timeout` is how many
  seconds the agent waits for it. The `stop` hook waits for you to finish the
  review, so give it a long timeout.
