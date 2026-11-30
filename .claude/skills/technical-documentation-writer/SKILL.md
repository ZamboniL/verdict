---
name: technical-documentation-writer
description: Style guide and checklist for writing verdict's documentation. Use every time you create or edit anything under site/src/content/docs/ (the Starlight docs in the Astro site), the landing page in site/src/pages/, README.md or CONTRIBUTING.md, including small edits that keep the docs in step with a code change (a new flag, key, config option, command, language pack or feedback-message change).
---

# Technical documentation writer

verdict's docs are Markdown pages in `site/src/content/docs/`, built by
Starlight as part of the Astro site in `site/` (the sidebar is in
`site/astro.config.mjs`), plus `README.md` and `CONTRIBUTING.md`. Each page's
title lives in its frontmatter, not in a `#` heading, next to
`slug: docs/<file name>`, which serves the page under `/docs/`. Link between pages by file
name (`[Keys](keys.md)`); the build turns those links into site URLs. Read this before
writing any of them.

**Don't copy the style of the existing pages.** Many of them were written by an
agent and have the habits listed under DON'Ts below. When you edit a page, fix
those habits in the paragraphs you touch. Don't rewrite whole pages unless the
user asks.

## The models

Write like these two, not like a product landing page.

### Jujutsu docs (https://docs.jj-vcs.dev/latest/)

- **Explain the model first, then the commands.** A jj page says what a concept
  *is* ("the working copy is a commit") before it lists commands, so the
  commands follow from it. For verdict: say "the git index holds what you
  approved" once, and staging, `--staged` and the empty review all make sense
  from there.
- **Calm, plain voice.** Speak to the reader as "you". Write full sentences.
  Hold opinions without selling. jj says plainly where it differs from git and
  why. It doesn't claim to be better.
- **Show real sessions.** Give a command, then its real output, then one or
  two sentences on what to notice in it.
- **Be honest about limits.** Name the rough edges and missing features
  directly, near the feature they affect.

### PHP manual (https://www.php.net/manual/)

- **Reference pages share one fixed shape.** Every function page has the same
  sections in the same order: Description (the signature), Parameters, Return
  Values, Errors/Exceptions, Changelog, Examples, Notes, See Also. You know
  where to look before you open the page.
- **Every parameter is documented.** Give its type, its default, what it does,
  and what happens at the edges (empty, negative, missing).
- **Every example runs.** Each one is a complete snippet with a title saying
  what it shows, followed by its exact output ("The above example will
  output:").
- **Notes and warnings are rare,** so they still get noticed when they appear.

### Tone: casual

Keep the structure and accuracy of jj and PHP, but write in a casual voice, like
a colleague explaining the tool at their desk.

- Use contractions ("it's", "you'll", "don't"), "you" for the reader, and "we"
  for the project ("we'd rather you open an issue first").
- Use everyday words: "use", "pick", "skip", "start", "show". Avoid
  "utilize", "select", "omit", "initiate" and "display".
- Use short sentences, the way you'd say them. "If the window doesn't open,
  check the hooks first."
- It's fine to give an opinion or a tip: "Most people leave this on." State it
  plainly, and only when it helps the reader decide something.
- Casual doesn't mean sloppy. Every sentence still has a subject and a verb,
  every fact is still exact, and the DON'Ts below still apply. Casual is not
  hype, slang, jokes or filler either: a sentence like "Pretty cool, right?!"
  tells the reader nothing.

### How this maps onto verdict

| Page kind | Model | Shape |
|---|---|---|
| Concepts (`how-it-works`, `reviewing`, `feedback`) | jj | the idea, then how it behaves, then an example |
| Reference (`cli`, `keys`, `configuration`, `notes-format`) | PHP | the same sections for every entry: what it does, arguments and defaults, example, edge cases, see also |
| Task pages (`install`, `quick-start`, `claude-code`, `troubleshooting`) | jj tutorial | numbered steps the reader runs, with what they should see after each one |
| README | — | what verdict is, one install path, one screenshot, links into the book. It is not a second copy of the book. |
| CONTRIBUTING | — | for contributors only: layout, rules, checks, how to send a change |

## DO

- **Say what you mean literally.** "Approving a hunk stages it with
  `git add -p`" is better than "Decisions are git operations".
- **Write full sentences, with articles and verbs.** "Shows the unchanged code
  between hunks" is better than "full file: unchanged code between the hunks".
  Tables may use short fragments. Paragraphs may not.
- **Define a term the first time it appears,** link to the page that owns it,
  and keep using the same word for it. A hunk isn't sometimes a "change" and
  sometimes a "chunk".
- **Give the exact command, flag, key, path or config key** in backticks, and
  check it against the code (`src/main.rs`, `src/commands/`, `src/config.rs`,
  `--help` output) before writing it down. Run the command if you can, and paste
  the real output.
- **State the defaults and the edge cases:** what happens with no argument,
  outside a git repo, with an empty diff, or on Windows/WSL.
- **Put each fact on one page** and link to it from everywhere else. The README
  and the book shouldn't each carry their own copy of the key table.
- **Lead with the common case.** Put the one command most people need first and
  the options after it.
- **Keep headings plain and descriptive.** "Commenting on lines", not
  "Line comments: precision feedback".
- **Keep code fences tagged** (`sh`, `toml`, `json`). Leave the output untagged
  or tag it `text`.
- **Update the sidebar in `site/astro.config.mjs`** when you add, rename or
  remove a page.
- **When you change a flag, key, option, command, language pack or the feedback
  message,** update the README, the matching `site/src/content/docs/` page and the `--help`
  text in the same change (CLAUDE.md requires this).

## DON'T (common AI pitfalls)

- **Bold lead-in on every bullet.** `- **It starts fast.** It's a single
  binary...` is the most common habit in the current docs. Use a plain list, a
  table or a paragraph instead. Bold is for the one thing on a page the reader
  must not miss.
- **Marketing voice.** Avoid "seamless", "powerful", "blazing fast", "effortless",
  "robust", "it stays out of the way", "simply", "just", "easily". Describe what
  verdict does and let the reader judge it.
- **Feature-list padding.** A "Why verdict?" or "Key features" section of
  bulleted claims. Say what it does in a paragraph and show a screenshot.
- **Algebraic contrasts.** Sentences built as a formula: "It's not X, it's Y",
  "X, not Y", "Not just X, but Y", "Less X, more Y", "X isn't Y. It's Z.", "Think
  of it as X for Y". They set up a contrast nobody asked about just to knock it
  down. Say what the thing is: "verdict reviews one hunk at a time", not "verdict
  isn't a diff viewer, it's a review tool". Keep a contrast only when the reader
  really would assume the wrong thing, and then explain it in a full sentence.
- **Groups of three.** "Fast, focused and flexible." Real lists are rarely
  exactly three items long.
- **Telegraphic compression.** Dropping articles and verbs to look terse ("Flagged
  files first, most severe first; lockfiles last, folded."). It reads like notes,
  not docs.
- **Colon-and-semicolon chains** used in place of sentences. Write two sentences
  instead.
- **Rhetorical questions as headings or openers** ("Why does this matter?").
  Troubleshooting entries are the exception: there, the heading states the
  symptom.
- **Restating the heading** in the first sentence, or ending a section with a
  summary of what it just said.
- **Throat-clearing:** "This page covers...", "In this section we will...",
  "It's worth noting that...", "Thanks for helping." Start with the content.
- **Hedging and filler:** "generally", "typically", "in most cases" when the
  behavior is actually exact. Find out the exact behavior and state it.
- **Made-up details.** Flags, config keys, output, version numbers or platform
  support you didn't check in the code. If you can't verify something, leave it
  out and tell the user.
- **Emoji, decorative em-dash asides, and "Note:"/"Tip:" boxes sprinkled around.**
  One admonition per page at most.
- **Copying content between pages** instead of linking to it, especially the
  README and the book.
- **Describing the change instead of the result.** Docs describe how verdict
  works now. "verdict now supports..." and "previously..." belong in the
  changelog or the commit message, not the docs.
- **Talking about the code's internals in user docs.** Module names and data
  structures belong in CONTRIBUTING, not in the user pages.

## Before and after

Before (current README):

```markdown
- **Decisions are git operations.** Approving stages the hunk. Rejecting reverts
  it.
```

After:

```markdown
Approving a hunk stages it, so the git index is the record of what you've
accepted. Rejecting a hunk reverts it in the working tree and sends your reason
to the agent.
```

Before (keys table cell): `full file: unchanged code between the hunks`

After: `show the whole file, including unchanged lines between hunks`

## Reference entry template (PHP-style)

Use it for each command in `cli.md` and each option in `configuration.md`. Skip a
section only when it truly doesn't apply.

````markdown
## `verdict show`

```text
verdict show [REV]
```

Reviews one commit against its parent. The review is feedback only: verdict
builds the feedback message but changes nothing in git.

**Arguments**

`REV`
: The commit to review, in any form `git rev-parse` accepts. Defaults to `HEAD`.

**Example**

```sh
verdict show HEAD~2
```

**Notes**

A merge commit is diffed against its first parent.

**See also** [Reviewing a change](reviewing.md), [`verdict RANGE`](#ranges).
````

(Check every claim in an entry like this against the code before writing it.
The notes above only show the shape.)

## Checklist before you finish

1. Read the changed text out loud in your head. Does any sentence sound like an
   ad, or like notes?
2. Search the diff for `**` at the start of a list item, for "just", "simply" and
   "seamless", for "not X, it's Y" / "X, not Y" / "not just" contrasts, and for
   em-dashes in prose.
3. Check every command, flag, key and path against the code or `--help`.
4. Make sure each fact lives on one page and is linked from the others.
5. If you added or renamed a page, update the sidebar in `site/astro.config.mjs`.
6. If the docs changed, run `pnpm build` in `site/` (after `pnpm install`), and
   fix any broken links or anchors it reports.
