use super::*;

/// A folder of the test's own, removed when it ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("codync-changes-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("a folder");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // Left behind only in the temporary folder.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn git(dir: &Path, args: &[&str]) {
    let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
    let args: Vec<&str> = identity.into_iter().chain(args.iter().copied()).collect();
    crate::git::run(dir, &args, LIMIT).await.expect("git");
}

async fn repository() -> Folder {
    let dir = Folder::new();
    git(dir.path(), &["init", "-q", "-b", "main"]).await;
    std::fs::write(dir.path().join("a.txt"), "one\ntwo\n").expect("write");
    git(dir.path(), &["add", "."]).await;
    git(dir.path(), &["commit", "-qm", "first"]).await;
    dir
}

fn file<'a>(changes: &'a Changes, path: &str) -> &'a FileChange {
    changes.files.iter().find(|f| f.path == path).expect("the file")
}

#[test]
fn a_pull_requests_patch_is_split_into_its_files() {
    let patch = "diff --git a/a.txt b/a.txt\nindex 1..2 100644\n--- a/a.txt\n+++ b/a.txt\n@@ -1,2 +1,2 @@\n one\n-two\n+three\n\
        diff --git a/gone b/gone\ndeleted file mode 100644\n--- a/gone\n+++ /dev/null\n@@ -1 +0,0 @@\n-x\n\
        diff --git a/old b/new name\nsimilarity index 100%\nrename from old\nrename to new name\n\
        diff --git a/i.png b/i.png\nnew file mode 100644\nBinary files /dev/null and b/i.png differ\n";
    let (files, truncated) = from_patch(patch);
    assert!(!truncated);
    let seen: Vec<_> = files.iter().map(|f| (f.path.as_str(), f.added, f.removed, f.is_new, f.binary)).collect();
    assert_eq!(
        seen,
        [
            ("a.txt", 1, 1, false, false),
            ("gone", 0, 1, false, false),
            ("new name", 0, 0, false, false),
            ("i.png", 0, 0, true, true)
        ]
    );
    assert!(files[0].patch.starts_with("@@ -1,2 +1,2 @@"));
}

#[tokio::test]
async fn a_folder_outside_git_has_no_repository() {
    let dir = Folder::new();
    let changes = read(dir.path(), Scope::Uncommitted).await.expect("read");
    assert!(!changes.repo && changes.files.is_empty());
}

#[tokio::test]
async fn edited_and_new_files_are_listed_with_their_lines() {
    let dir = repository().await;
    std::fs::write(dir.path().join("a.txt"), "one\nTWO\n").expect("write");
    std::fs::write(dir.path().join("new é.txt"), "hello\n").expect("write");
    std::fs::write(dir.path().join("blob"), [0u8, 1, 2]).expect("write");
    let changes = read(dir.path(), Scope::Uncommitted).await.expect("read");
    assert_eq!(changes.branch.as_deref(), Some("main"));
    let edited = file(&changes, "a.txt");
    assert_eq!((edited.added, edited.removed, edited.is_new), (1, 1, false));
    assert!(edited.patch.starts_with("@@") && edited.patch.contains("\n+TWO\n"), "{}", edited.patch);
    assert_eq!(file(&changes, "new é.txt").patch, "@@ -0,0 +1,1 @@\n+hello\n");
    assert!(file(&changes, "blob").binary);
}

#[tokio::test]
async fn a_branch_counts_from_where_it_left_the_default_one() {
    let dir = repository().await;
    git(dir.path(), &["checkout", "-qb", "work"]).await;
    std::fs::write(dir.path().join("b.txt"), "b\n").expect("write");
    git(dir.path(), &["add", "."]).await;
    git(dir.path(), &["commit", "-qm", "second"]).await;
    assert!(read(dir.path(), Scope::Uncommitted).await.expect("read").files.is_empty());
    let changes = read(dir.path(), Scope::Branch).await.expect("read");
    assert_eq!(changes.base.as_deref(), Some("main"));
    assert!(file(&changes, "b.txt").is_new);
}

#[tokio::test]
async fn only_the_bots_folder_is_shown() {
    let dir = repository().await;
    let sub = dir.path().join("sub");
    std::fs::create_dir(&sub).expect("a folder");
    std::fs::write(sub.join("in.txt"), "in\n").expect("write");
    std::fs::write(dir.path().join("a.txt"), "changed\n").expect("write");
    std::fs::write(dir.path().join("out.txt"), "out\n").expect("write");
    let changes = read(&sub, Scope::Uncommitted).await.expect("read");
    let paths: Vec<_> = changes.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["in.txt"]);
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_is_never_followed() {
    let dir = repository().await;
    let outside = Folder::new();
    std::fs::write(outside.path().join("secret"), "secret\n").expect("write");
    std::os::unix::fs::symlink(outside.path().join("secret"), dir.path().join("link")).expect("link");
    let changes = read(dir.path(), Scope::Uncommitted).await.expect("read");
    assert_eq!(file(&changes, "link").patch, "");
}

#[cfg(unix)]
#[tokio::test]
async fn nothing_the_repository_configures_runs() {
    let dir = repository().await;
    let marks = Folder::new();
    let touch = |name: &str| format!("sh -c 'touch {}; cat' --", marks.path().join(name).display());
    for (key, name) in [
        ("core.fsmonitor", "fsmonitor"),
        ("diff.external", "external"),
        ("diff.evil.textconv", "textconv"),
        ("diff.evil.command", "command"),
        ("filter.evil.clean", "clean"),
        ("filter.evil.smudge", "smudge"),
        ("filter.slow.process", "process"),
    ] {
        git(dir.path(), &["config", key, &touch(name)]).await;
    }
    git(dir.path(), &["config", "filter.evil.required", "true"]).await;
    std::fs::write(dir.path().join(".gitattributes"), "a.txt filter=evil diff=evil\nb.txt filter=slow\n")
        .expect("write");
    std::fs::write(dir.path().join("a.txt"), "one\nchanged\n").expect("write");
    std::fs::write(dir.path().join("b.txt"), "b\n").expect("write");
    let changes = read(dir.path(), Scope::Uncommitted).await.expect("read");
    assert!(file(&changes, "a.txt").patch.contains("+changed"));
    let ran: Vec<_> = std::fs::read_dir(marks.path()).expect("marks").flatten().map(|e| e.file_name()).collect();
    assert!(ran.is_empty(), "ran: {ran:?}");
}

#[tokio::test]
async fn a_work_tree_elsewhere_is_refused() {
    let dir = repository().await;
    let elsewhere = Folder::new();
    git(dir.path(), &["config", "core.worktree", &elsewhere.path().to_string_lossy()]).await;
    assert!(read(dir.path(), Scope::Uncommitted).await.is_err());
}

#[tokio::test]
async fn a_large_file_is_cut_at_a_line() {
    let dir = repository().await;
    std::fs::write(dir.path().join("big.txt"), "0123456789\n".repeat(40_000)).expect("write");
    let changes = read(dir.path(), Scope::Uncommitted).await.expect("read");
    let big = file(&changes, "big.txt");
    assert!(changes.truncated && big.truncated && big.patch.len() <= MAX_PATCH && big.patch.ends_with('\n'));
}
