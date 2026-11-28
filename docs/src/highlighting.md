# Syntax highlighting

verdict highlights with [giallo](https://github.com/getzola/giallo), which runs
VS Code's TextMate grammars and themes as they are, so code looks the way it does
in VS Code. Its 220+ grammars and ~65 themes come from shiki's curated set. Run
`verdict langs` and `verdict themes` to see what's available.

## Extending it

Run `verdict init` to create `~/.config/verdict` (or `$XDG_CONFIG_HOME/verdict`):

| Path | Accepts |
|---|---|
| `config.toml` | interface choice, theme and file associations |
| `grammars/` | TextMate grammars: `.tmLanguage`, `.tmLanguage.json` |
| `themes/` | VS Code color themes (`.json`), `.tmTheme` |
| `extensions/` | unpacked VS Code extensions |

Grammars and themes load without any conversion. JSON may have comments and
trailing commas, themes may `include` another, and a grammar may embed any other
language by its scope (`source.js`). Sublime's `.sublime-syntax` format isn't
supported.

**VS Code extensions.** A `.vsix` file is a zip archive. Unzip it into
`extensions/`:

```sh
unzip svelte-vscode.vsix -d ~/.config/verdict/extensions/svelte
verdict langs | grep user
```

verdict reads the `contributes` section of each extension's `package.json`:

- `grammars`: the TextMate grammars
- `languages`: the extensions, filenames and first-line patterns that decide
  which files a grammar applies to
- `themes`: color themes

**config.toml**

```toml
[highlight]
theme = "one-dark-pro"

[languages]                          # like VS Code's files.associations
"*.mdx" = "markdown"                 # no "/": matches the file name
"Justfile" = "make"
"docker/**/*.env" = "shellscript"    # with "/": repo-relative path
```

Association values can be a language name or alias from `verdict langs`, an
extension (`ts`), or the scope of a grammar you added (`source.svelte`).
`verdict langs` warns about values that match nothing.

**How a language is chosen:**

1. Your associations.
2. File names declared by extensions.
3. The file extension. The longest match wins, so `d.ts` beats `ts`.
4. The first line, for shebangs and similar.

Languages you add take priority over builtin ones.

`verdict lang path/to/file` shows which language a file gets.

**Known limits:**

- A grammar you add replaces a builtin one for its own files, but builtin
  grammars that embed that language keep using the builtin version.
- Vue templates aren't fully highlighted: `{{ }}` and directive values like
  `:class="…"` show as plain text and strings. The Vue grammars as packaged
  target a scope name the main Vue grammar doesn't use.

Compiled user grammars are cached in `~/.cache/verdict` and rebuild automatically
when a file changes.

