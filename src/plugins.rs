// SPDX-License-Identifier: GPL-3.0-or-later
//! Plugins: what the user adds to verdict without rebuilding it.
//!
//! A plugin is a folder of the config dir's `plugins/` with a `plugin.toml` that
//! names it and lists what it contributes:
//!
//!   plugins/
//!     elixir/
//!       plugin.toml       version, name, description, packs, agents
//!       packs/elixir.toml a language pack (see [`crate::packs`])
//!       agents/my.toml    an agent pack (see [`crate::agents`])
//!
//! Each kind of contribution gets its own key in `plugin.toml`, so new kinds can
//! be added without changing the ones there are. A plugin that fails to load is
//! skipped with a warning, never an error: `verdict plugins` shows the warnings.

use crate::agents::{self, Agent};
use crate::packs::{self, Pack};
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// The `plugin.toml` format this build reads.
const VERSION: u32 = 1;

/// The file that makes a folder a plugin.
pub const MANIFEST: &str = "plugin.toml";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestFile {
    version: u32,
    name: String,
    #[serde(default)]
    description: String,
    /// Pack files, relative to the plugin's folder. Unset: every `packs/*.toml`.
    #[serde(default)]
    packs: Option<Vec<String>>,
    /// Agent pack files, relative to the plugin's folder. Unset: every `agents/*.toml`.
    #[serde(default)]
    agents: Option<Vec<String>>,
}

/// A plugin that loaded, with what it contributes.
#[derive(Debug)]
pub struct Plugin {
    pub name: String,
    pub description: String,
    pub dir: PathBuf,
    pub packs: Vec<Pack>,
    pub agents: Vec<Agent>,
}

/// The plugins of a config dir, and what went wrong reading them.
#[derive(Debug, Default)]
pub struct Plugins {
    pub plugins: Vec<Plugin>,
    pub warnings: Vec<String>,
}

/// `<config dir>/plugins`.
pub fn dir() -> PathBuf {
    crate::highlight::config_dir().join("plugins")
}

/// Read every plugin in `dir`, in folder name order. A missing `dir` has none.
pub fn load(dir: &Path) -> Plugins {
    let mut out = Plugins::default();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut folders: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    folders.sort();
    for folder in folders {
        let manifest = folder.join(MANIFEST);
        if !manifest.is_file() {
            out.warnings
                .push(format!("{}: no {MANIFEST}, skipped", folder.display()));
            continue;
        }
        match load_one(&folder, &manifest) {
            Ok(p) => {
                if out.plugins.iter().any(|q| q.name == p.name) {
                    out.warnings.push(format!(
                        "{}: another plugin is named `{}`, skipped",
                        folder.display(),
                        p.name
                    ));
                } else {
                    out.plugins.push(p);
                }
            }
            Err(e) => out.warnings.push(e),
        }
    }
    out
}

fn load_one(folder: &Path, manifest: &Path) -> Result<Plugin, String> {
    let shown = manifest.display();
    let text = std::fs::read_to_string(manifest).map_err(|e| format!("{shown}: {e}"))?;
    let m: ManifestFile = toml::from_str(&text).map_err(|e| format!("{shown}: {e}"))?;
    if m.version != VERSION {
        return Err(format!(
            "{shown}: plugin version {} (this verdict reads version {VERSION})",
            m.version
        ));
    }
    let files = collect_toml(folder, m.packs.as_deref(), "packs");
    let mut packs = Vec::new();
    for f in files {
        let origin = f.display().to_string();
        let text = std::fs::read_to_string(&f).map_err(|e| format!("{origin}: {e}"))?;
        packs.push(packs::parse(&origin, &text)?);
    }
    let agent_files = collect_toml(folder, m.agents.as_deref(), "agents");
    let mut agents = Vec::new();
    for f in agent_files {
        let origin = f.display().to_string();
        let text = std::fs::read_to_string(&f).map_err(|e| format!("{origin}: {e}"))?;
        agents.push(agents::parse(&origin, &text)?);
    }
    Ok(Plugin {
        name: m.name,
        description: m.description,
        dir: folder.to_owned(),
        packs,
        agents,
    })
}

fn collect_toml(folder: &Path, listed: Option<&[String]>, default_sub: &str) -> Vec<PathBuf> {
    match listed {
        Some(list) => list.iter().map(|f| folder.join(f)).collect(),
        None => {
            let mut v: Vec<PathBuf> = std::fs::read_dir(folder.join(default_sub))
                .into_iter()
                .flatten()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|e| e == "toml"))
                .collect();
            v.sort();
            v
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::temp_dir;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    const PACK: &str = "version = 1\nname = \"elixir\"\nextensions = [\"ex\"]\n";

    #[test]
    fn loads_plugins_and_skips_broken_ones() {
        let d = temp_dir("plugins");
        write(
            &d.join("elixir/plugin.toml"),
            "version = 1\nname = \"elixir\"\ndescription = \"Elixir\"\n",
        );
        write(&d.join("elixir/packs/elixir.toml"), PACK);
        write(
            &d.join("listed/plugin.toml"),
            "version = 1\nname = \"listed\"\npacks = [\"my.toml\"]\n",
        );
        write(&d.join("listed/my.toml"), &PACK.replace("elixir", "lisp"));
        write(&d.join("no-manifest/packs/x.toml"), PACK);
        write(
            &d.join("future/plugin.toml"),
            "version = 2\nname = \"future\"\n",
        );
        write(
            &d.join("bad-pack/plugin.toml"),
            "version = 1\nname = \"bad\"\n",
        );
        write(&d.join("bad-pack/packs/x.toml"), "version = 1\n");
        write(
            &d.join("twin/plugin.toml"),
            "version = 1\nname = \"elixir\"\n",
        );

        let p = load(&d);
        let names: Vec<_> = p.plugins.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["elixir", "listed"]);
        assert_eq!(p.plugins[0].description, "Elixir");
        assert_eq!(p.plugins[0].packs[0].extensions, ["ex"]);
        assert_eq!(p.plugins[1].packs[0].name, "lisp");
        let w = p.warnings.join("\n");
        assert!(
            w.contains("no-manifest") && w.contains("no plugin.toml"),
            "{w}"
        );
        assert!(w.contains("plugin version 2"), "{w}");
        assert!(w.contains("bad-pack") && w.contains("name"), "{w}");
        assert!(w.contains("another plugin is named `elixir`"), "{w}");
        assert!(load(&d.join("missing")).plugins.is_empty());
    }

    #[test]
    fn loads_agent_packs_and_skips_a_plugin_with_a_broken_one() {
        let d = temp_dir("plugin-agents");
        let agent =
            include_str!("agents/claude.toml").replace("name = \"claude\"", "name = \"mine\"");
        write(
            &d.join("mine/plugin.toml"),
            "version = 1\nname = \"mine\"\n",
        );
        write(&d.join("mine/agents/mine.toml"), &agent);
        write(&d.join("mine/packs/elixir.toml"), PACK);
        write(
            &d.join("listed/plugin.toml"),
            "version = 1\nname = \"listed\"\nagents = [\"a.toml\"]\n",
        );
        write(
            &d.join("listed/a.toml"),
            &agent.replace("\"mine\"", "\"listed\""),
        );
        write(
            &d.join("broken/plugin.toml"),
            "version = 1\nname = \"broken\"\n",
        );
        write(
            &d.join("broken/agents/b.toml"),
            &agent.replace("version = 1", "version = 7"),
        );

        let p = load(&d);
        let names: Vec<_> = p.plugins.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["listed", "mine"]);
        assert_eq!(p.plugins[0].agents[0].name, "listed");
        assert_eq!(p.plugins[1].agents[0].name, "mine");
        assert_eq!(p.plugins[1].packs[0].name, "elixir");
        let w = p.warnings.join("\n");
        assert!(
            w.contains("b.toml") && w.contains("agent pack version 7"),
            "{w}"
        );
    }
}
