---
title: "Pull requests"
slug: docs/pull-requests
---

`verdict pr` reviews a GitHub pull request or a GitLab merge request in your local
repository:

```sh
verdict pr 123
verdict pr owner/repo#123
verdict pr https://github.com/owner/repo/pull/123
verdict pr https://gitlab.com/group/project/-/merge_requests/45
```

verdict fetches the pull request's head with plain `git fetch`
(`refs/pull/N/head` on GitHub, `refs/merge-requests/N/head` on GitLab), so a
public repository needs no token and no extra tool. It then diffs the head from
the point where it left its base branch, which is what GitHub's "Files changed"
tab shows.

Because the commits are now in your repository, the review has whole files to work
with: the full-file view, highlighting from the first line, and the
[callers check](risk-flags.md#the-callers-check) all work. Like other reviews of
commits, it's feedback only. The feedback is printed when you submit.

The review is a snapshot of the head when verdict started. Run it again to see
newer commits.

## Which remote

For `owner/repo#N` and URLs, verdict fetches from the remote whose URL names that
repository. If none does, it fetches from `https://<host>/owner/repo.git`
(`github.com` for `owner/repo#N`). For a bare number, it uses `origin`, or your
first remote if there's no `origin`. A private repository needs git credentials
for that remote.

## Which base branch

verdict picks the base branch in this order:

1. `--base BRANCH`, if you give it.
2. What `gh pr view` says, when the GitHub CLI is installed and signed in.
3. The remote's default branch (`refs/remotes/origin/HEAD` for `origin`).
4. `main`, then `master`.

verdict fetches the base branch too, so the merge base is current.

## Post the review to GitHub

```sh
verdict pr 123 --post
```

With `--post`, submitting also posts your review to the pull request as a GitHub
review, through `gh api`. You need the [GitHub CLI](https://cli.github.com/),
signed in. In the review:

- each rejection, comment and question becomes a review comment on the hunk's
  changed lines (removed lines are commented on the left side);
- line comments keep their exact lines or ranges;
- whole-file comments and your general message go in the review's body.

The review requests changes when you rejected anything, approves when you approved
every hunk and wrote nothing, and comments otherwise. If you neither approved
anything nor wrote anything, verdict posts nothing. After posting, verdict prints
`verdict: review posted to owner/repo#123` and the review's URL.

GitHub doesn't let you approve or request changes on your own pull request. There,
verdict posts the review as a comment, with its verdict at the top of the body. If
posting fails for another reason, verdict saves the review in
`.git/verdict-review-N.json` and prints the `gh api` command that posts it.

`--post` only works for GitHub. For a pull request given as a bare number, verdict
posts to the repository named by the remote's URL.
