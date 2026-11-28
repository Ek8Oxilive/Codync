//! What changed in the folder a bot works in (`botChanges`): its git diff, read only. The repository is the
//! bot's to write, so nothing it configures may run a command here (see [`Repo::guards`]), no path comes from the
//! client, links are never followed and the answer is bounded.

use anyhow::{Context as _, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncReadExt as _;

const LIMIT: Duration = Duration::from_secs(20);
const MAX_FILES: usize = 200;
/// One file's patch.
const MAX_PATCH: usize = 200 * 1024;
/// Every patch of an answer together.
const MAX_TOTAL: usize = 1024 * 1024;
/// What one git call may print; more is cut off.
const MAX_OUTPUT: usize = 4 * 1024 * 1024;

/// Which changes to show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    /// What isn't committed yet.
    #[default]
    Uncommitted,
    /// Everything since the branch left the default one, committed or not.
    Branch,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    /// False when the folder isn't in a git repository.
    repo: bool,
    branch: Option<String>,
    /// What a branch's changes are counted from; none when there is no default branch to compare with.
    base: Option<String>,
    files: Vec<FileChange>,
    /// Files or lines were left out to keep the answer small.
    truncated: bool,
}

/// One changed file, shaped as a permission's diff so the apps draw both alike.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    /// Relative to the bot's folder.
    path: String,
    added: u64,
    removed: u64,
    is_new: bool,
    /// The line the patch starts at; its hunk headers say the others.
    start_line: u64,
    /// Hunks only; empty for a binary file, a link or one left out.
    patch: String,
    binary: bool,
    truncated: bool,
}

/// The changes under `folder`.
pub async fn read(folder: &Path, scope: Scope) -> Result<Changes> {
    tokio::time::timeout(LIMIT, collect(folder, scope)).await.context("reading the changes took too long")?
}

async fn collect(folder: &Path, scope: Scope) -> Result<Changes> {
    let Some(repo) = Repo::open(folder).await? else { return Ok(Changes::default()) };
    let branch = repo.line(&["symbolic-ref", "--quiet", "--short", "HEAD"]).await;
    let (base, from) = match scope {
        Scope::Uncommitted => (None, repo.head().await?),
        Scope::Branch => match repo.fork_point().await {
            Some((name, commit)) => (Some(name), commit),
            None => return Ok(Changes { repo: true, branch, ..Changes::default() }),
        },
    };
    let mut changes = Changes { repo: true, branch, base, ..Changes::default() };
    repo.tracked(&from, &mut changes).await?;
    repo.untracked(&mut changes).await?;
    changes.files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(changes)
}

/// A repository read without letting its configuration run anything.
pub(crate) struct Repo {
    git: PathBuf,
    folder: PathBuf,
    /// `-c` settings that keep the repository's configuration from running anything.
    guards: Vec<String>,
}

impl Repo {
    /// The repository `folder` is in, if any. One whose work tree is elsewhere (`core.worktree`) is refused: it
    /// would show files outside the bot's folder.
    pub(crate) async fn open(folder: &Path) -> Result<Option<Self>> {
        let git = crate::git::program().await.context("git isn't installed")?;
        ensure!(folder.is_dir(), "the bot's folder is gone");
        let mut repo = Self { git, folder: folder.to_owned(), guards: Vec::new() };
        let Some(top) = repo.line(&["rev-parse", "--show-toplevel"]).await else { return Ok(None) };
        let (folder, top) = (folder.to_owned(), PathBuf::from(top));
        let inside =
            tokio::task::spawn_blocking(move || anyhow::Ok(folder.canonicalize()?.starts_with(top.canonicalize()?)))
                .await??;
        ensure!(inside, "the repository's work tree is outside the bot's folder");
        repo.guards = repo.filter_guards().await?;
        Ok(Some(repo))
    }

    /// Content filters run their command while git compares a file with its stored form: each configured one is
    /// switched off.
    async fn filter_guards(&self) -> Result<Vec<String>> {
        let (names, _) = self.output(&["config", "--list", "--name-only", "-z"]).await?;
        let mut guards = Vec::new();
        for name in names.split(|b| *b == 0) {
            let name = String::from_utf8_lossy(name);
            let Some((driver, key)) = name.strip_prefix("filter.").and_then(|rest| rest.rsplit_once('.')) else {
                continue;
            };
            if matches!(key, "clean" | "smudge" | "process" | "required") {
                // `-c` splits at the first `=`, so such a name can't be overridden: don't read this repository.
                ensure!(!driver.contains('='), "this repository's filter names can't be switched off safely");
                for (key, value) in [("clean", ""), ("smudge", ""), ("process", ""), ("required", "false")] {
                    guards.push(format!("filter.{driver}.{key}={value}"));
                }
            }
        }
        guards.sort();
        guards.dedup();
        Ok(guards)
    }

    fn command(&self) -> tokio::process::Command {
        let mut cmd = crate::git::command(&self.git, &self.folder);
        // No index refresh written back, nothing fetched for a partial clone.
        cmd.env("GIT_OPTIONAL_LOCKS", "0").env("GIT_NO_LAZY_FETCH", "1");
        cmd.args(["--no-pager", "--literal-pathspecs"]);
        let fixed = [
            "core.fsmonitor=false",
            "core.hooksPath=/dev/null",
            "core.quotePath=false",
            "diff.noprefix=false",
            "diff.mnemonicPrefix=false",
        ];
        for setting in fixed.into_iter().chain(self.guards.iter().map(String::as_str)) {
            cmd.args(["-c", setting]);
        }
        cmd
    }

    /// What `git <args>` printed, up to [`MAX_OUTPUT`] bytes, and whether it was cut there.
    async fn output(&self, args: &[&str]) -> Result<(Vec<u8>, bool)> {
        let mut child = self
            .command()
            .args(args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .context("starting git")?;
        let mut out = Vec::new();
        let stdout = child.stdout.take().context("git's output")?;
        stdout.take(MAX_OUTPUT as u64 + 1).read_to_end(&mut out).await?;
        if out.len() > MAX_OUTPUT {
            out.truncate(MAX_OUTPUT);
            child.kill().await?;
            return Ok((out, true));
        }
        if !child.wait().await?.success() {
            bail!("git {} failed", args.first().copied().unwrap_or_default());
        }
        Ok((out, false))
    }

    /// A one-line answer, none when git fails or says nothing.
    pub(crate) async fn line(&self, args: &[&str]) -> Option<String> {
        let (out, _) = self.output(args).await.ok()?;
        Some(String::from_utf8_lossy(&out).trim().to_owned()).filter(|s| !s.is_empty())
    }

    /// The last commit, or the empty tree in a repository without one.
    async fn head(&self) -> Result<String> {
        if let Some(head) = self.line(&["rev-parse", "--verify", "--quiet", "HEAD"]).await {
            return Ok(head);
        }
        self.line(&["hash-object", "-t", "tree", "--stdin"]).await.context("the empty tree")
    }

    /// The default branch and the commit this one left it at.
    async fn fork_point(&self) -> Option<(String, String)> {
        let remote = self.line(&["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"]).await;
        let known = ["origin/main", "origin/master", "main", "master"].map(str::to_owned);
        for name in remote.into_iter().chain(known) {
            if let Some(commit) = self.line(&["merge-base", "HEAD", &name]).await {
                return Some((name, commit));
            }
        }
        None
    }

    async fn tracked(&self, from: &str, changes: &mut Changes) -> Result<()> {
        // Neither an external diff nor a text conversion, and no look into submodules (their own configuration).
        let diff = |format: &'static str| {
            [
                "diff",
                format,
                "--no-ext-diff",
                "--no-textconv",
                "--no-renames",
                "--no-color",
                "--ignore-submodules=all",
                "--relative",
                "--src-prefix=a/",
                "--dst-prefix=b/",
            ]
        };
        let mut numstat = diff("--numstat").to_vec();
        numstat.extend(["-z", from, "--"]);
        let (numbers, cut) = self.output(&numstat).await?;
        let mut full = diff("--patch").to_vec();
        full.extend([from, "--"]);
        let (text, text_cut) = self.output(&full).await?;
        changes.truncated |= cut || text_cut;
        let text = String::from_utf8_lossy(&text);
        let chunks = chunks(&text);
        for entry in numbers.split(|b| *b == 0).filter(|e| !e.is_empty()) {
            let entry = String::from_utf8_lossy(entry);
            let mut fields = entry.splitn(3, '\t');
            let (Some(added), Some(removed), Some(path)) = (fields.next(), fields.next(), fields.next()) else {
                continue;
            };
            let header = format!("diff --git a/{path} b/{path}");
            // A file that changed its kind (a file become a link) has two chunks.
            let own: Vec<&str> = chunks.iter().filter(|(h, _)| *h == header).map(|(_, body)| *body).collect();
            let is_new = own.iter().any(|body| body.starts_with("new file mode"));
            let hunks: String = own.iter().filter_map(|body| body.find("\n@@").map(|at| &body[at + 1..])).collect();
            // git prints `-` for a binary file's counts.
            let binary = added == "-";
            changes.push(FileChange {
                path: path.to_owned(),
                added: added.parse().unwrap_or(0),
                removed: removed.parse().unwrap_or(0),
                is_new,
                start_line: 1,
                patch: hunks,
                binary,
                truncated: false,
            });
        }
        Ok(())
    }

    /// Files git doesn't track yet: every line added.
    async fn untracked(&self, changes: &mut Changes) -> Result<()> {
        let (names, cut) = self.output(&["ls-files", "--others", "--exclude-standard", "-z", "--"]).await?;
        changes.truncated |= cut;
        for name in names.split(|b| *b == 0).filter(|n| !n.is_empty()) {
            if changes.files.len() >= MAX_FILES {
                changes.truncated = true;
                break;
            }
            let Ok(path) = std::str::from_utf8(name) else { continue };
            // A repository inside this one is listed as a folder.
            if path.ends_with('/') {
                continue;
            }
            let (folder, path) = (self.folder.clone(), path.to_owned());
            let change = tokio::task::spawn_blocking(move || new_file(&folder, path)).await??;
            changes.push(change);
        }
        Ok(())
    }
}

impl Changes {
    /// Adds `file`, its patch cut to what still fits.
    fn push(&mut self, mut file: FileChange) {
        if self.files.len() >= MAX_FILES {
            self.truncated = true;
            return;
        }
        let used: usize = self.files.iter().map(|f| f.patch.len()).sum();
        let room = MAX_PATCH.min(MAX_TOTAL.saturating_sub(used));
        if file.patch.len() > room {
            let end = file.patch.floor_char_boundary(room);
            // Whole lines only.
            let end = file.patch[..end].rfind('\n').map_or(0, |at| at + 1);
            file.patch.truncate(end);
            file.truncated = true;
        }
        self.truncated |= file.truncated;
        self.files.push(file);
    }
}

/// The files of a patch that isn't read from the bot's folder (a pull request's), shaped and bounded as the folder's
/// own changes, and whether something was left out.
pub(crate) fn from_patch(patch: &str) -> (Vec<FileChange>, bool) {
    let mut changes = Changes::default();
    for (header, body) in chunks(patch) {
        let hunks = body.find("\n@@").map_or("", |at| &body[at + 1..]);
        let top = body.find("\n@@").map_or(body, |at| &body[..at]);
        // The new name, the old one for a removed file, else what the header says (a binary file, a mode change).
        let named = |prefix: &str| {
            top.lines().find_map(|line| line.strip_prefix(prefix)).map(|name| name.trim_matches(['"', '\t']))
        };
        let file = named("+++ b/")
            .or_else(|| named("--- a/"))
            .or_else(|| named("rename to "))
            .or_else(|| header.rsplit_once(" b/").map(|(_, name)| name))
            .unwrap_or(header);
        let count = |sign: char| hunks.lines().filter(|line| line.starts_with(sign)).count() as u64;
        changes.push(FileChange {
            path: file.to_owned(),
            added: count('+'),
            removed: count('-'),
            is_new: top.starts_with("new file mode"),
            start_line: 1,
            patch: hunks.to_owned(),
            binary: top.lines().any(|line| line.starts_with("Binary files ")),
            truncated: false,
        });
    }
    (changes.files, changes.truncated)
}

/// A patch's files: each `diff --git` line and what follows it.
fn chunks(patch: &str) -> Vec<(&str, &str)> {
    let mut starts: Vec<usize> = patch.match_indices("\ndiff --git ").map(|(at, _)| at + 1).collect();
    if patch.starts_with("diff --git ") {
        starts.insert(0, 0);
    }
    let ends = starts.iter().copied().skip(1).chain([patch.len()]);
    starts.iter().copied().zip(ends).filter_map(|(start, end)| patch[start..end].split_once('\n')).collect()
}

/// An untracked file as a change. Only a plain file inside `folder` is read: never what a link points at.
fn new_file(folder: &Path, path: String) -> Result<FileChange> {
    use std::io::Read as _;
    let mut change = FileChange {
        path,
        added: 0,
        removed: 0,
        is_new: true,
        start_line: 1,
        patch: String::new(),
        binary: false,
        truncated: false,
    };
    let full = folder.join(&change.path);
    // Gone since git listed it, a link, a pipe…: named, not read.
    if !std::fs::symlink_metadata(&full).is_ok_and(|m| m.is_file()) {
        return Ok(change);
    }
    if !full.canonicalize()?.starts_with(folder.canonicalize()?) {
        return Ok(change);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&full)?.take(MAX_PATCH as u64 + 1).read_to_end(&mut bytes)?;
    change.truncated = bytes.len() > MAX_PATCH;
    if bytes.contains(&0) {
        change.binary = true;
        change.truncated = false;
        return Ok(change);
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines = text.lines().count();
    change.added = lines as u64;
    if lines > 0 {
        change.patch = format!("@@ -0,0 +1,{lines} @@\n");
        for line in text.lines() {
            change.patch.push('+');
            change.patch.push_str(line);
            change.patch.push('\n');
        }
    }
    Ok(change)
}

#[cfg(test)]
mod tests;
