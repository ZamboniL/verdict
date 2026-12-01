---
title: "Notes file format"
slug: docs/notes-format
---

[Agent notes](agent-notes.md) are stored in `.git/verdict/notes.json`, and
`verdict note --stdin` and `--agent-context FILE` read the same JSON format. It's
the agent-context format of the Hunk review tool, so a file written for Hunk works
with verdict unchanged.

## The notes file

```json
{
  "version": 1,
  "summary": "Refill the limiter in proportion to elapsed time.",
  "files": [
    {
      "path": "src/limiter.rs",
      "summary": "Proportional refill for the token bucket",
      "annotations": [
        {
          "newRange": [30, 33],
          "summary": "Refill by elapsed time instead of all at once",
          "rationale": "A burst after a long idle period used to refill everything.",
          "author": "Claude",
          "confidence": "medium"
        },
        { "oldRange": [29, 30], "summary": "The old all-at-once refill" },
        { "hunk": 1, "summary": "Temporary debug output" },
        { "summary": "A note on the whole file" }
      ]
    }
  ]
}
```

| Field | Required | Meaning |
|---|---|---|
| `version` | no | `1` |
| `summary` | no | the whole change, shown in the Turn overview |
| `files[].path` | yes | the file, relative to the repository root, with `/` separators. For a renamed file, either path works. |
| `files[].summary` | no | the file, shown under its file heading |
| `annotations[].summary` | yes | the note's headline |
| `annotations[].newRange` | no | `[first, last]` lines of the new version, starting at 1, both included |
| `annotations[].oldRange` | no | the same, for the old version |
| `annotations[].hunk` | no | a hunk number, starting at 1, as numbered in the review. Hunk's format doesn't have this field. |
| `annotations[].rationale` | no | the reasoning, shown under the headline |
| `annotations[].author` | no | the note's label. Without it, the note shows as `Agent`. |
| `annotations[].confidence` | no | `low`, `medium` or `high` |

A note with a range goes on the hunk that shows those lines, or the nearest one. A
note with neither a range nor a hunk goes on its file. Other fields, such as Hunk's
`id`, `tags`, `source`, `createdAt` and `markup`, are accepted and ignored. A bare
JSON array of `files` entries works too.

verdict refuses the whole input, and saves none of it, if a file entry has no
path, a note has an empty summary, or a range starts at 0 or ends before it
starts:

```text
verdict note: a file entry has no path
```

## The live-comment batch

`verdict note --stdin` and `--agent-context` also read the batch format of Hunk's
live comments:

```json
{ "comments": [
  { "filePath": "README.md", "newLine": 103, "summary": "Tighten this wording" },
  { "filePath": "src/a.rs", "hunk": 2, "summary": "Why this changed", "rationale": "..." }
] }
```

Each item needs `filePath` and `summary`. It can have one of `newLine`, `oldLine`
or `hunk` (`hunkNumber` works too), plus `rationale` and `author`.

```sh
echo '{"comments":[{"filePath":"src/limiter.rs","newLine":20,"summary":"batch"}]}' | verdict note --stdin
```

```text
verdict: added 1 note(s)
```
