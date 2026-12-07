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

verdict runs `jj diff --git` in your workspace and opens the result for review.
Like a [patch](pager.md#patch-files), the review is feedback only and prints
your notes when you submit.

In a colocated workspace (one with a `.git` directory), verdict reads full
files from git so full-file view and highlighting work normally. In
non-colocated workspaces, it builds each file from the diff.

`jj` must be on your `PATH`.
