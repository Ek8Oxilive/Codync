//! The scripts of the project a bot works in (`botScripts`): `package.json` and the like, read only. The folder is
//! the bot's to write, so its files are data: nothing in it runs to list them, links are never followed, names that
//! could mean more than a name to a shell are left out, and the answer is bounded. A script runs only when the user
//! asks for it, named by what the list showed, and only if it still reads as it did.

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use std::path::{Path, PathBuf};

/// Folders below the bot's own that are looked into (`apps/desktop`).
const DEPTH: usize = 2;
const MAX_FOLDERS: usize = 200;
const MAX_SCRIPTS: usize = 200;
const MAX_FILE: u64 = 256 * 1024;
/// What of a script is shown; its digest covers all of it.
const MAX_BODY: usize = 2000;
const MAX_NAME: usize = 100;
/// Folders of installed or built files, whose scripts aren't the project's.
const SKIPPED: &[&str] = &["node_modules", "target", "dist", "build", "out", "vendor"];

/// The tool that runs a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Npm,
    Pnpm,
    Yarn,
    Bun,
    Deno,
    Composer,
    Make,
    Just,
}

impl Kind {
    /// The command that runs script `name`, which [`safe_name`] has passed.
    fn command(self, name: &str) -> String {
        let runner = match self {
            Self::Npm => "npm run",
            Self::Pnpm => "pnpm run",
            Self::Yarn => "yarn run",
            Self::Bun => "bun run",
            Self::Deno => "deno task",
            Self::Composer => "composer run-script",
            Self::Make => "make",
            Self::Just => "just",
        };
        format!("{runner} {name}")
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Script {
    pub kind: Kind,
    /// Relative to the bot's folder, `/` between parts; empty for the folder itself.
    pub folder: String,
    pub name: String,
    /// What the project's file says it runs, cut to [`MAX_BODY`].
    body: String,
    /// Of the whole body: a start names it, so a script changed since it was shown doesn't run.
    pub digest: String,
    pub command: String,
    /// What a terminal opened in the bot's folder is given to run it.
    line: String,
}

impl Script {
    fn new(kind: Kind, folder: &str, name: &str, body: &str) -> Self {
        let command = kind.command(name);
        let line = if folder.is_empty() {
            command.clone()
        } else if cfg!(windows) {
            format!("cd '{folder}'; if ($?) {{ {command} }}")
        } else {
            format!("cd './{folder}' && {command}")
        };
        let digest = format!("{:x}", Digest256(Sha256::digest(format!("{command}\n{body}")).to_vec()));
        let shown = &body[..body.floor_char_boundary(MAX_BODY)];
        Self { kind, folder: folder.to_owned(), name: name.to_owned(), body: shown.to_owned(), digest, command, line }
    }
}

/// A hash written as hex.
struct Digest256(Vec<u8>);

impl std::fmt::LowerHex for Digest256 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scripts {
    pub scripts: Vec<Script>,
    /// Folders or scripts were left out to keep the answer small.
    truncated: bool,
}

/// The scripts under `root`. Blocking.
pub fn list(root: &Path) -> Result<Scripts> {
    let root = root.canonicalize().context("the bot's folder is gone")?;
    let mut found = Scripts::default();
    let mut queue = std::collections::VecDeque::from([(root.clone(), String::new(), 0)]);
    let mut visited = 0;
    while let Some((folder, relative, depth)) = queue.pop_front() {
        if visited == MAX_FOLDERS {
            found.truncated = true;
            break;
        }
        visited += 1;
        for script in in_folder(&root, &folder, &relative) {
            if found.scripts.len() == MAX_SCRIPTS {
                found.truncated = true;
                return Ok(found);
            }
            found.scripts.push(script);
        }
        if depth < DEPTH {
            for (path, name) in folders(&folder) {
                let below = if relative.is_empty() { name } else { format!("{relative}/{name}") };
                queue.push_back((path, below, depth + 1));
            }
        }
    }
    Ok(found)
}

/// The script the user picked from the list, with the folder it runs in: found again, and only as it read then.
/// Blocking.
pub fn find(root: &Path, kind: Kind, folder: &str, name: &str, digest: &str) -> Result<(PathBuf, Script)> {
    let script = list(root)?
        .scripts
        .into_iter()
        .find(|s| s.kind == kind && s.folder == folder && s.name == name)
        .context("that script is gone; refresh the list")?;
    anyhow::ensure!(script.digest == digest, "the script changed since it was listed; check it and start it again");
    // `folder` is one the list found below `root`, not a path of the client's.
    Ok((root.components().chain(Path::new(&script.folder).components()).collect(), script))
}

/// The folders directly in `folder` worth looking into, in name order. A link to a folder isn't one.
fn folders(folder: &Path) -> Vec<(PathBuf, String)> {
    // A folder that can't be listed has no scripts to offer.
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut folders: Vec<(PathBuf, String)> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| Some((entry.path(), entry.file_name().into_string().ok()?)))
        .filter(|(_, name)| !name.starts_with(['.', '-']) && !SKIPPED.contains(&name.as_str()))
        // The name goes between single quotes in a terminal.
        .filter(|(_, name)| !name.chars().any(|c| c == '\'' || c == '\\' || c.is_control()))
        .collect();
    folders.sort_by(|a, b| a.1.cmp(&b.1));
    folders
}

/// A plain file inside `root`, as text: never what a link points at, and nothing larger than [`MAX_FILE`].
fn text(root: &Path, path: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE || !path.canonicalize().ok()?.starts_with(root) {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// A name that is only a name on a command line: no option, space, quote or shell character.
fn safe_name(name: &str) -> bool {
    name.len() <= MAX_NAME
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '/' | '@' | '-'))
}

fn in_folder(root: &Path, folder: &Path, relative: &str) -> Vec<Script> {
    let json = |file: &str| text(root, &folder.join(file)).and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let first = |files: &[&str]| files.iter().find_map(|file| text(root, &folder.join(file)));
    let mut found: Vec<(Kind, String, String)> = Vec::new();
    if let Some(package) = json("package.json")
        && let Some(scripts) = package["scripts"].as_object()
    {
        let kind = package_manager(root, folder);
        for (name, body) in scripts {
            let Some(body) = body.as_str() else { continue };
            // The runner may run `pre<name>` and `post<name>` around it, so they are part of what it runs.
            let hook = |prefix: &str| scripts.get(&format!("{prefix}{name}")).and_then(Value::as_str);
            let body = [
                hook("pre").map(|h| format!("pre{name}: {h}")),
                Some(body.to_owned()),
                hook("post").map(|h| format!("post{name}: {h}")),
            ];
            found.push((kind, name.clone(), body.into_iter().flatten().collect::<Vec<_>>().join("\n")));
        }
    }
    for (file, key, kind) in [("deno.json", "tasks", Kind::Deno), ("composer.json", "scripts", Kind::Composer)] {
        if let Some(manifest) = json(file)
            && let Some(scripts) = manifest[key].as_object()
        {
            for (name, body) in scripts {
                let body = body.as_str().map_or_else(|| body.to_string(), str::to_owned);
                found.push((kind, name.clone(), body));
            }
        }
    }
    if let Some(makefile) = first(&["GNUmakefile", "makefile", "Makefile"]) {
        found.extend(recipes(&makefile, false).into_iter().map(|(name, body)| (Kind::Make, name, body)));
    }
    if let Some(justfile) = first(&["justfile", "Justfile", ".justfile"]) {
        found.extend(recipes(&justfile, true).into_iter().map(|(name, body)| (Kind::Just, name, body)));
    }
    found
        .into_iter()
        .filter(|(_, name, _)| safe_name(name))
        .map(|(kind, name, body)| Script::new(kind, relative, &name, &body))
        .collect()
}

/// The package manager of the closest lock file, from `folder` up to `root`; npm without one.
fn package_manager(root: &Path, folder: &Path) -> Kind {
    const LOCKS: &[(&str, Kind)] = &[
        ("pnpm-lock.yaml", Kind::Pnpm),
        ("yarn.lock", Kind::Yarn),
        ("bun.lock", Kind::Bun),
        ("bun.lockb", Kind::Bun),
        ("package-lock.json", Kind::Npm),
    ];
    folder
        .ancestors()
        .take_while(|at| at.starts_with(root))
        .find_map(|at| LOCKS.iter().find(|(file, _)| at.join(file).is_file()).map(|(_, kind)| *kind))
        .unwrap_or(Kind::Npm)
}

/// The targets of a Makefile, or the recipes of a justfile that need no argument: each name with its own line and
/// the indented lines under it.
fn recipes(file: &str, just: bool) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    // The recipe the indented lines belong to.
    let mut open: Option<usize> = None;
    for line in file.lines() {
        if line.starts_with([' ', '\t']) {
            if let Some((_, body)) = open.and_then(|at| found.get_mut(at)) {
                body.push('\n');
                body.push_str(line.trim_end());
            }
            continue;
        }
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        open = None;
        let Some((head, rest)) = line.split_once(':') else { continue };
        // `name := value` sets a variable.
        if rest.starts_with('=') || rest.starts_with(":=") {
            continue;
        }
        let name = if just { head.trim_start_matches('@') } else { head }.trim_end();
        if !safe_name(name) {
            continue;
        }
        // A target given twice (`a: dep` then its recipe) is one script.
        let at = found.iter().position(|(known, _)| known == name).unwrap_or_else(|| {
            found.push((name.to_owned(), String::new()));
            found.len() - 1
        });
        if let Some((_, body)) = found.get_mut(at) {
            if !body.is_empty() {
                body.push('\n');
            }
            body.push_str(line.trim_end());
        }
        open = Some(at);
    }
    found
}

#[cfg(test)]
mod tests;
