---
title: "Plugins"
slug: docs/plugins
---

A plugin adds to verdict without rebuilding it. It's a folder in the `plugins/`
folder of your [config directory](configuration.md), with a `plugin.toml` that
names it. A plugin can carry [language packs](language-packs.md) and
[agent packs](agent-packs.md): packs for languages or agents verdict doesn't know,
or your own version of a built-in pack.

## Add a plugin

This adds a pack for Elixir, which has no built-in pack.

1. Make the plugin's folder, with a `packs/` folder inside it:

   ```sh
   mkdir -p ~/.config/verdict/plugins/elixir/packs
   ```

2. Write `~/.config/verdict/plugins/elixir/plugin.toml`:

   ```toml
   version = 1
   name = "elixir"
   description = "Elixir and mix"
   ```

3. Write the pack in `~/.config/verdict/plugins/elixir/packs/elixir.toml`. The
   format is in [The pack format](language-packs.md#the-pack-format):

   ```toml
   version = 1
   name = "elixir"
   extensions = ["ex", "exs"]
   line_comments = ["#"]

   [commands]
   test = ["mix test"]

   [[rule]]
   kind = "debug"
   pattern = 'IO\.inspect'
   ```

4. Check that verdict loaded it:

   ```sh
   verdict plugins
   ```

   ```text
   Plugins dir: /home/you/.config/verdict/plugins

   elixir: Elixir and mix
     /home/you/.config/verdict/plugins/elixir
     pack elixir (.ex, .exs)
   ```

5. Try the pack on a change. In a repository where you added an `IO.inspect` call
   to `lib/app.ex`, run `verdict pack flags`:

   ```text
   lib/app.ex	debug
   ```

   `verdict pack command mix test` prints `test`, so the
   [Turn overview](turn.md) counts `mix test` as a test run. The other
   `verdict pack` commands are in [See what the packs make of
   something](language-packs.md#see-what-the-packs-make-of-something).

The next review picks the plugin up. You don't have to restart anything.

An agent pack goes in the plugin's `agents/` folder instead. The steps are in
[Add an agent pack](agent-packs.md#add-an-agent-pack).

## `plugin.toml`

`version`
: The plugin format. Required, and must be `1`.

`name`
: The plugin's name, shown by `verdict plugins`. Required. Two plugins can't
  share a name: verdict loads the first, by folder name, and skips the other.

`description`
: One line about the plugin, shown by `verdict plugins`. Defaults to empty.

`packs`
: The plugin's language pack files, as paths relative to its folder. Defaults to
  every `.toml` file in its `packs/` folder.

`agents`
: The plugin's agent pack files, as paths relative to its folder. Defaults to
  every `.toml` file in its `agents/` folder.

An unknown key is an error.

## How plugin packs combine with the built-in ones

A plugin's pack is checked before the built-in packs. When a plugin pack and a
built-in pack both claim a file extension, the plugin pack covers those files.

The same goes for agent packs: a plugin's agent pack named after a built-in one
replaces it, and the plugin that sorts first wins a name both use.

A plugin pack named after a built-in pack replaces it entirely. verdict doesn't
merge the two, so start from the built-in file in
[`src/packs/`](https://github.com/ZamboniL/verdict/tree/main/src/packs) and change
your copy. `verdict plugins` marks such a pack `[replaces built-in]`.

When two plugins have a pack of the same name, the one in the plugin whose folder
name sorts first is used.

## When a plugin doesn't load

verdict skips a plugin that it can't read and keeps going. The reason shows under
`Warnings:` at the end of `verdict plugins`:

```text
Warnings:
  /home/you/.config/verdict/plugins/notes: no plugin.toml, skipped
  /home/you/.config/verdict/plugins/elixir/packs/elixir.toml: rule 1: `IO\.inspect(`: Parsing error at position 12: Opening parenthesis without closing parenthesis
```

One bad pack skips its whole plugin, including the plugin's other packs. Reviews
don't show these warnings, so run `verdict plugins` after you change a plugin.

Plugins only load from your config directory. verdict doesn't read plugins from
the repository under review, so a repository can't change what verdict flags in
it.
