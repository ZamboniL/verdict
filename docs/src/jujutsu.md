# Jujutsu

```sh
verdict jj          # the working-copy commit (@)
verdict jj @-       # its parent
verdict jj xyz      # any revision jj understands
```

verdict runs `jj diff --git -r REV` in the workspace and reviews the result,
feedback only. In a colocated repository (one with a `.git`), whole files come
from git's object store, as for a [patch](pager.md); in other workspaces each file
is rebuilt from the diff.

To use verdict as jj's pager for `jj diff`:

```toml
# jj config edit --user
[ui]
pager = ["verdict", "pager"]
diff-formatter = ":git"
```
