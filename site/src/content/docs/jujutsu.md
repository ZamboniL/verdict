---
title: "Jujutsu"
slug: docs/jujutsu
---

`verdict jj` reviews a Jujutsu revision:

```sh
verdict jj          # the working-copy commit (@)
verdict jj @-       # its parent
verdict jj xyz      # any revision jj understands
```

verdict finds the workspace with `jj root`, runs
`jj diff --git --color=never -r REV` there, and reviews the result. Like a
[patch](pager.md#patch-files), the review is feedback only, and the feedback is
printed when you submit.

In a colocated workspace (one with a `.git` directory), verdict reads whole files
from git's object store, so the full-file view and highlighting work as in a git
review. In other workspaces, it rebuilds each file from the diff.

`jj` has to be on your `PATH`. Without it, verdict stops with
`verdict: could not run jj root`.
