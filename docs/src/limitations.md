# Limitations

- **Two sessions running shell commands in the same repo at the same time** can
  still see each other's edits. A shell command could have touched any file, so
  verdict can't attribute those edits to one session.
- **Risk flags and the scope check are heuristics.** They miss things and flag
  some that are fine; callers are found by searching for the function's name, in
  files with no uncommitted changes, and not at all when another function shares
  that name.
- **Line comments** can only point at lines inside a hunk, not at the unchanged
  code shown by the full-file view.
- **Symlinks and submodules** are skipped. **Binary files** can be approved or
  rejected as a whole, but not edited.
- **Rejecting part of a change can leave code that doesn't build.** For example,
  rejecting the hunk that removes a field while keeping the hunks that stop using
  it. The agent gets the rejection and usually fixes it, but verdict doesn't
  check.
- **Pull request reviews are snapshots.** `verdict pr` fetches the head when it
  starts; run it again for new commits. Posting with `--post` needs the GitHub
  CLI, and a comment on a line GitHub's diff doesn't show is refused by GitHub.
- **Patches without the old files** (outside a repository, or a repository that
  doesn't have the blobs) show blank lines between hunks in the full-file view,
  and highlighting starts at each hunk.
- **Pager mode** sees only what git prints: no untracked files.
