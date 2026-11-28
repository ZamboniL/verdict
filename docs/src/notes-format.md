# Notes file format

Agent notes are stored in `.git/verdict/notes.json`, and `verdict note --stdin`
and `--agent-context FILE` read the same format. It's
[Hunk](https://hunk.dev)'s agent-context sidecar format, so a file written for
Hunk works with verdict unchanged.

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
| `summary` | no | the whole change, shown in the turn panel |
| `files[].path` | yes | repo-relative, `/`-separated; for a rename, either side's path |
| `files[].summary` | no | the file, shown at the top of its card |
| `annotations[].summary` | yes | the note's headline |
| `annotations[].newRange` | no | `[first, last]` lines of the new version, 1-based, inclusive |
| `annotations[].oldRange` | no | the same, of the old version |
| `annotations[].hunk` | no | a hunk number, 1-based, as numbered in the review (verdict's addition) |
| `annotations[].rationale` | no | why, shown after the headline |
| `annotations[].author` | no | shown as the note's label (default "Agent") |
| `annotations[].confidence` | no | `low`, `medium` or `high` |

Other fields (Hunk's `id`, `tags`, `source`, `createdAt`, `markup`) are accepted
and ignored. A note with a range goes to the hunk that shows those lines, or the
nearest one; a note with neither a range nor a hunk goes on its file.

A summary that's empty, a missing path, or a range whose end comes before its start
is rejected, and the whole batch with it.

## Hunk's live-comment batch

`verdict note --stdin` also reads the batch Hunk's `hunk session comment apply`
takes:

```json
{ "comments": [
  { "filePath": "README.md", "newLine": 103, "summary": "Tighten this wording" },
  { "filePath": "src/a.rs", "hunk": 2, "summary": "Why this changed", "rationale": "..." }
] }
```

Each item needs `filePath` and `summary`, and may have one of `newLine`,
`oldLine` or `hunk` (`hunkNumber`), plus `rationale` and `author`.
