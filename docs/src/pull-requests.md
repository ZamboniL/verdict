# Pull requests

```sh
verdict pr 123
verdict pr owner/repo#123
verdict pr https://github.com/owner/repo/pull/123
verdict pr https://gitlab.com/group/project/-/merge_requests/45
```

verdict fetches the pull request's head with plain `git fetch` (GitHub's
`refs/pull/N/head`, GitLab's `refs/merge-requests/N/head`), so it needs no token
for a public repository and no extra tool. It then diffs the head from where it
left its base branch, like GitHub's "Files changed" tab.

Because it's a real git range, the review has everything a local one has: whole
files for the full-file view, highlighting from line 1, risk flags, the callers
check, word-level highlights. And because the commits are now in your repository,
`git log FETCH_HEAD` and friends work on them too.

## Which base

The base branch is, in order:

1. `--base BRANCH`, if you give it;
2. what `gh pr view` says, when the GitHub CLI is installed and signed in;
3. the remote's default branch (`refs/remotes/origin/HEAD`), else `main` or
   `master`.

## Which remote

For `owner/repo#N` and URLs, verdict uses the remote whose URL names that
repository, or fetches straight from `https://github.com/owner/repo.git`. For a
bare number it uses `origin`.

## Posting the review back

```sh
verdict pr 123 --post
```

On submit, your review is posted to the pull request as a GitHub review, through
`gh api` (the GitHub CLI, signed in):

- each **rejection**, **comment** and **question** becomes a review comment on the
  hunk's changed lines (removed lines are commented on the left side);
- **line comments** keep their exact lines or ranges;
- whole-file notes and your general message go in the review's body, with a
  one-line tally;
- the review **requests changes** when you rejected anything, **approves** when
  you approved every hunk and wrote nothing, and **comments** otherwise.

GitHub doesn't let you approve or request changes on your own pull request. There,
the review is posted as a comment, with its verdict at the top of the body. If
posting fails for any other reason, the review is saved in
`.git/verdict-review-N.json`, and verdict prints the `gh api` command that posts
it.

The feedback message is still printed, so you can also hand it to an agent.
