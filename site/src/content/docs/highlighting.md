---
title: "Syntax highlighting"
slug: docs/highlighting
---

verdict highlights code with [giallo](https://github.com/getzola/giallo), which
runs VS Code's TextMate grammars and color themes as they are. It comes with 260
languages and 65 themes. `verdict langs` lists the languages with their aliases,
and `verdict themes` lists the themes, with `*` on the active one:

```sh
verdict themes
```

```text
  andromeeda
  aurora-x
  ayu-dark
...
```

To change the syntax highlighting theme, set `theme` in
[`[highlight]`](configuration.md#highlight). In the window, that theme applies to
the default **Graphite** dark palette; switching to **Stone Light** via the sun/moon
button in the top bar uses `light-plus` while light mode is active.

## Add a language or a theme

verdict loads grammars, themes and VS Code extensions from folders in its config
directory each time it starts, so a change takes effect with the next review.

1. Create the config directory and its folders, if you haven't:

   ```sh
   verdict init
   ```

2. Put the file in the matching folder:

   | Folder | Takes |
   |---|---|
   | `grammars/` | TextMate grammars: `.tmLanguage`, `.tmLanguage.json` |
   | `themes/` | VS Code color themes (`.json`) and `.tmTheme` files |
   | `extensions/` | unpacked VS Code extensions |

   A `.vsix` file is a zip archive. Unzip it into its own folder under
   `extensions/`:

   ```sh
   unzip svelte-vscode.vsix -d ~/.config/verdict/extensions/svelte
   ```

3. Check that verdict found it:

   ```sh
   verdict langs | grep user
   ```

   Languages you added are marked `[user]`. Grammars that failed to load are
   listed under `Warnings:` at the end of `verdict langs`.

From an extension, verdict reads the `contributes` section of its `package.json`:
`grammars` for the grammars, `languages` for the file extensions, file names and
first-line patterns each grammar applies to, and `themes` for color themes.

Grammars and themes load without conversion. JSON files may have comments and
trailing commas, a theme may `include` another, and a grammar may embed another
language by its scope (`source.js`). Sublime Text's `.sublime-syntax` format isn't
supported.

## Choose a file's language

verdict picks a file's language in this order:

1. Your associations in [`[languages]`](configuration.md#languages).
2. File names that your extensions declare, then file names verdict knows
   (`Dockerfile`, `Makefile`, `Gemfile`, ...).
3. The file's extension. The longest match wins, so `d.ts` beats `ts`.
4. The first line, for shebangs and similar markers.

Languages you added take priority over the built-in ones at each step.
`verdict lang FILE` prints the language a file gets:

```sh
verdict lang src/types.d.ts
```

```text
typescript
```

A file no rule matches is shown as plain text.

An association's value can be a language name or alias from `verdict langs`, a
file extension (`ts`), or the scope of a grammar you added (`source.svelte`).
`verdict langs` warns about values that match no language.

A grammar you add replaces a built-in one for its own files, but built-in grammars
that embed that language keep using the built-in version.
