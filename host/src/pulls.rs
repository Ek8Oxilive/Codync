//! The pull requests of the repository a bot works in (`botPullRequests`, `botPullRequest`), read with the user's
//! `gh`. Read only: only `gh pr list`, `view` and `diff` run, and nothing is published. The repository is not
//! trusted: git reads its remotes behind the guards of [`crate::changes`], `gh` runs outside it and is told the
//! repository (github.com only, a plain `owner/name` that is one of its remotes), and answers are bounded. What a
//! pull request says was written by anyone: it is data to show.

use crate::changes::{FileChange, Repo};
use anyhow::{Context as _, Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt as _;

const LIMIT: Duration = Duration::from_secs(30);
/// What one `gh` call may print; more is cut off.
const MAX_OUTPUT: usize = 4 * 1024 * 1024;
const MAX_ERROR: u64 = 4 * 1024;
const MAX_REMOTES: usize = 10;
const MAX_TEXT: usize = 20 * 1024;
/// Comments, and reviews, shown.
const MAX_REMARKS: usize = 50;
/// What `gh` ends with when nobody is signed in.
const SIGNED_OUT: i32 = 4;
const FIELDS: &str = "number,title,author,state,isDraft,headRefName,baseRefName,headRepositoryOwner,updatedAt,url";

/// Why there is a list, or why not.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    #[default]
    Ok,
    NoRepository,
    /// No remote of the repository is on github.com.
    NoGithub,
    NoGh,
    SignedOut,
}

/// A remote of the repository on github.com.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Remote {
    remote: String,
    /// `owner/name`.
    name: String,
}

impl Remote {
    fn owner(&self) -> &str {
        self.name.split('/').next().unwrap_or_default()
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Author {
    login: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Summary {
    number: u64,
    title: String,
    author: Option<Author>,
    state: String,
    is_draft: bool,
    head_ref_name: String,
    base_ref_name: String,
    #[serde(skip_serializing)]
    head_repository_owner: Option<Author>,
    updated_at: String,
    url: String,
    /// It is the pull request of the branch checked out here.
    #[serde(skip_deserializing)]
    current: bool,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pulls {
    pub status: Status,
    repos: Vec<Remote>,
    /// The remote whose pull requests these are.
    remote: Option<String>,
    branch: Option<String>,
    #[serde(rename = "pulls")]
    listed: Vec<Summary>,
    /// Only the newest are listed.
    truncated: bool,
}

/// A comment or a review.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Remark {
    author: Option<Author>,
    body: String,
    /// A review's verdict; empty for a comment.
    state: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct View {
    number: u64,
    title: String,
    author: Option<Author>,
    state: String,
    is_draft: bool,
    head_ref_name: String,
    base_ref_name: String,
    updated_at: String,
    url: String,
    body: String,
    additions: u64,
    deletions: u64,
    comments: Vec<Remark>,
    reviews: Vec<Remark>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    #[serde(flatten)]
    view: View,
    files: Vec<FileChange>,
    truncated: bool,
    /// GitHub refuses the diff of a very large pull request.
    diff_error: Option<String>,
}

/// How a `gh` call ended, when it didn't print what was asked.
#[derive(Debug)]
enum Failure {
    NoGh,
    SignedOut,
    Other(anyhow::Error),
}

impl From<Failure> for anyhow::Error {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::NoGh => anyhow!("GitHub's gh isn't installed on this computer"),
            Failure::SignedOut => anyhow!("sign in to GitHub on this computer: gh auth login"),
            Failure::Other(error) => error,
        }
    }
}

/// The repository's github.com remotes (`origin` first) and the branch checked out; none outside a repository.
async fn project(folder: &Path) -> Result<Option<(Vec<Remote>, Option<String>)>> {
    let Some(repo) = Repo::open(folder).await? else { return Ok(None) };
    let branch = repo.line(&["symbolic-ref", "--quiet", "--short", "HEAD"]).await;
    let names = repo.line(&["remote"]).await.unwrap_or_default();
    let mut remotes = Vec::new();
    for remote in names.lines().filter(|name| !name.starts_with('-')).take(MAX_REMOTES) {
        let Some(url) = repo.line(&["remote", "get-url", remote]).await else { continue };
        // The address may carry a token: only `owner/name` leaves here.
        if let Some(name) = github_name(&url) {
            remotes.push(Remote { remote: remote.to_owned(), name });
        }
    }
    remotes.sort_by_key(|r| r.remote != "origin");
    Ok(Some((remotes, branch)))
}

/// `owner/name` of a github.com address, each part only what GitHub allows.
fn github_name(url: &str) -> Option<String> {
    let path = if let Some(rest) = url.strip_prefix("git@github.com:") {
        rest
    } else {
        let rest = ["https://", "ssh://", "git://"].iter().find_map(|scheme| url.strip_prefix(scheme))?;
        let (authority, path) = rest.split_once('/')?;
        let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
        (host.eq_ignore_ascii_case("github.com")).then_some(path)?
    };
    let path = path.trim_end_matches('/');
    let (owner, name) = path.strip_suffix(".git").unwrap_or(path).split_once('/')?;
    let part = |p: &str| {
        p.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.')
            && p != "."
            && p != ".."
            && p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    (part(owner) && part(name)).then(|| format!("{owner}/{name}"))
}

/// The remote the client named, one of the repository's; the first without a name.
fn pick<'a>(remotes: &'a [Remote], asked: Option<&str>) -> Result<Option<&'a Remote>> {
    match asked {
        Some(asked) => remotes.iter().find(|r| r.remote == asked).map(Some).context("unknown remote"),
        None => Ok(remotes.first()),
    }
}

struct Gh {
    program: PathBuf,
    /// `github.com/owner/name`: the host is said, whatever `gh` is set to.
    repo: String,
}

impl Gh {
    fn new(remote: &Remote) -> Result<Self, Failure> {
        let program = codync_agent::backends::which("gh").ok_or(Failure::NoGh)?;
        Ok(Self { program, repo: format!("github.com/{}", remote.name) })
    }

    fn command(&self, args: &[&str]) -> tokio::process::Command {
        let mut cmd = tokio::process::Command::new(&self.program);
        // Outside the bot's folder, so nothing in it reaches `gh`.
        if let Some(home) = dirs::home_dir() {
            cmd.current_dir(home);
        }
        for key in ["GH_REPO", "GH_HOST", "GH_FORCE_TTY", "GH_DEBUG", "DEBUG"] {
            cmd.env_remove(key);
        }
        for (key, value) in
            [("GH_PROMPT_DISABLED", "1"), ("GH_NO_UPDATE_NOTIFIER", "1"), ("GH_PAGER", "cat"), ("NO_COLOR", "1")]
        {
            cmd.env(key, value);
        }
        cmd.arg("pr").args(args).args(["--repo", &self.repo]);
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        cmd
    }

    /// What `gh pr <args>` printed, up to [`MAX_OUTPUT`] bytes, and whether it was cut there.
    async fn output(&self, args: &[&str]) -> Result<(Vec<u8>, bool), Failure> {
        tokio::time::timeout(LIMIT, run(self.command(args)))
            .await
            .map_err(|_| Failure::Other(anyhow!("GitHub took too long to answer")))?
    }

    async fn json<T: for<'de> Deserialize<'de>>(&self, args: &[&str]) -> Result<T, Failure> {
        let (out, cut) = self.output(args).await?;
        if cut {
            return Err(Failure::Other(anyhow!("GitHub's answer is too large to show")));
        }
        serde_json::from_slice(&out).map_err(|e| Failure::Other(anyhow!(e).context("reading gh's answer")))
    }
}

async fn run(mut cmd: tokio::process::Command) -> Result<(Vec<u8>, bool), Failure> {
    let other = |e: std::io::Error| Failure::Other(anyhow!(e).context("running gh"));
    let mut child = cmd.spawn().map_err(other)?;
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(Failure::Other(anyhow!("gh's output")));
    };
    // Both together: a full pipe would stop `gh` while the other is being read.
    let (mut out, said) =
        tokio::try_join!(drain(stdout, MAX_OUTPUT as u64 + 1), drain(stderr, MAX_ERROR)).map_err(other)?;
    if out.len() > MAX_OUTPUT {
        out.truncate(MAX_OUTPUT);
        child.kill().await.map_err(other)?;
        return Ok((out, true));
    }
    let status = child.wait().await.map_err(other)?;
    if status.success() {
        return Ok((out, false));
    }
    if status.code() == Some(SIGNED_OUT) {
        return Err(Failure::SignedOut);
    }
    let said = String::from_utf8_lossy(&said);
    let first = said.lines().find(|line| !line.trim().is_empty()).unwrap_or("gh failed");
    Err(Failure::Other(anyhow!("{}", first.trim())))
}

/// Up to `limit` bytes of `pipe`, which is then closed: what writes more is stopped rather than left waiting.
async fn drain(pipe: impl tokio::io::AsyncRead + Unpin, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut read = Vec::new();
    pipe.take(limit).read_to_end(&mut read).await?;
    Ok(read)
}

/// The open pull requests of one of the repository's remotes, with those of the branch checked out, whatever their
/// state, first.
pub async fn list(folder: &Path, remote: Option<&str>) -> Result<Pulls> {
    const SHOWN: usize = 50;
    let Some((repos, branch)) = project(folder).await? else {
        return Ok(Pulls { status: Status::NoRepository, ..Pulls::default() });
    };
    let Some(picked) = pick(&repos, remote)?.cloned() else {
        return Ok(Pulls { status: Status::NoGithub, branch, ..Pulls::default() });
    };
    let mut answer = Pulls { remote: Some(picked.remote.clone()), repos, branch, ..Pulls::default() };
    let read = async {
        let gh = Gh::new(&picked)?;
        let limit = SHOWN.to_string();
        let open: Vec<Summary> = gh.json(&["list", "--state", "open", "--limit", &limit, "--json", FIELDS]).await?;
        let own: Vec<Summary> = match &answer.branch {
            Some(branch) => {
                let head = format!("--head={branch}");
                gh.json(&["list", &head, "--state", "all", "--limit", "20", "--json", FIELDS]).await?
            }
            None => Vec::new(),
        };
        Ok::<_, Failure>((open, own))
    };
    match read.await {
        Ok((open, own)) => {
            answer.truncated = open.len() >= SHOWN;
            answer.listed = merged(own, open, &answer.repos);
        }
        Err(Failure::NoGh) => answer.status = Status::NoGh,
        Err(Failure::SignedOut) => answer.status = Status::SignedOut,
        Err(error) => return Err(error.into()),
    }
    Ok(answer)
}

/// `own`, the pull requests with the branch's name, then the open ones, each once. Only one from a repository the
/// folder knows is the branch's: anyone's fork can have a branch of that name.
fn merged(own: Vec<Summary>, open: Vec<Summary>, repos: &[Remote]) -> Vec<Summary> {
    let known = |pull: &Summary| {
        pull.head_repository_owner
            .as_ref()
            .is_some_and(|owner| repos.iter().any(|r| r.owner().eq_ignore_ascii_case(&owner.login)))
    };
    let mut pulls: Vec<Summary> = own.into_iter().filter(known).map(|pull| Summary { current: true, ..pull }).collect();
    let listed: Vec<u64> = pulls.iter().map(|p| p.number).collect();
    pulls.extend(open.into_iter().filter(|p| !listed.contains(&p.number)));
    pulls
}

/// One pull request: what it says and what it changes.
pub async fn detail(folder: &Path, remote: Option<&str>, number: u64) -> Result<Detail> {
    ensure!(number > 0, "not a pull request number");
    let (repos, _) = project(folder).await?.context("this folder is not in a git repository")?;
    let picked = pick(&repos, remote)?.context("the repository has no GitHub remote")?;
    let gh = Gh::new(picked)?;
    let number = number.to_string();
    let fields = format!("{},body,additions,deletions,comments,reviews", FIELDS.replace(",headRepositoryOwner", ""));
    let mut view: View = gh.json(&["view", &number, "--json", &fields]).await?;
    view.cut();
    let (files, truncated, diff_error) = match gh.output(&["diff", &number, "--color", "never"]).await {
        Ok((patch, cut)) => {
            let (files, truncated) = crate::changes::from_patch(&String::from_utf8_lossy(&patch));
            (files, truncated || cut, None)
        }
        Err(error) => (Vec::new(), false, Some(anyhow::Error::from(error).to_string())),
    };
    Ok(Detail { view, files, truncated, diff_error })
}

impl View {
    /// Keeps the answer small: long texts are cut, and only the newest remarks stay.
    fn cut(&mut self) {
        let cut = |text: &mut String| text.truncate(text.floor_char_boundary(MAX_TEXT));
        cut(&mut self.body);
        for remarks in [&mut self.comments, &mut self.reviews] {
            remarks.drain(..remarks.len().saturating_sub(MAX_REMARKS));
            for remark in remarks {
                cut(&mut remark.body);
            }
        }
    }
}

/// What a client sends as `remote`.
pub fn remote_arg(body: &Value) -> Option<&str> {
    body["remote"].as_str()
}

#[cfg(test)]
mod tests;
