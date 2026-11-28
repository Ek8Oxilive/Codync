use super::*;

#[test]
fn only_plain_github_addresses_name_a_repository() {
    for url in [
        "https://github.com/me/site",
        "https://github.com/me/site.git",
        "https://x-access-token:secret@github.com/me/site.git",
        "git@github.com:me/site.git",
        "ssh://git@github.com/me/site/",
    ] {
        assert_eq!(github_name(url).as_deref(), Some("me/site"), "{url}");
    }
    for url in [
        "https://example.com/me/site",
        "https://github.com.evil.test/me/site",
        "https://evil.test/@github.com/me/site",
        "git@evil.test:me/site",
        "/home/me/site",
        "https://github.com/me",
        "https://github.com/me/site/extra",
        "https://github.com/-me/site",
        "https://github.com/me/--web",
        "https://github.com/me/..",
        "https://github.com/me/a b",
    ] {
        assert_eq!(github_name(url), None, "{url}");
    }
}

fn remote(remote: &str, name: &str) -> Remote {
    Remote { remote: remote.into(), name: name.into() }
}

#[test]
fn a_client_picks_only_among_the_folders_remotes() {
    let remotes = [remote("origin", "me/site"), remote("up", "them/site")];
    assert_eq!(pick(&remotes, None).expect("first"), Some(&remotes[0]));
    assert_eq!(pick(&remotes, Some("up")).expect("up"), Some(&remotes[1]));
    assert!(pick(&remotes, Some("them/site")).is_err());
    assert!(pick(&[], None).expect("none").is_none());
}

fn pull(number: u64, owner: &str) -> Summary {
    Summary { number, head_repository_owner: Some(Author { login: owner.into() }), ..Summary::default() }
}

#[test]
fn the_branchs_pull_requests_come_first_and_a_strangers_branch_of_that_name_does_not() {
    let repos = [remote("origin", "Me/site"), remote("up", "them/site")];
    let listed = merged(vec![pull(3, "me"), pull(2, "stranger")], vec![pull(4, "x"), pull(3, "me")], &repos);
    assert_eq!(listed.iter().map(|p| (p.number, p.current)).collect::<Vec<_>>(), [(3, true), (4, false)]);
}

#[test]
fn what_gh_prints_is_read_with_fields_it_may_leave_out() {
    let pulls: Vec<Summary> = serde_json::from_str(
        r#"[{"number":1,"title":"t","author":{"login":"a","is_bot":false},"isDraft":true,"headRepositoryOwner":null,"current":true}]"#,
    )
    .expect("read");
    assert!(pulls[0].is_draft && !pulls[0].current);
}

/// A stand-in for `gh`, as its exit codes and output are what is read.
#[cfg(unix)]
async fn ran(script: &str) -> Result<(Vec<u8>, bool), Failure> {
    let mut cmd = tokio::process::Command::new("/bin/sh");
    cmd.args(["-c", script]).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    run(cmd).await
}

#[cfg(unix)]
#[tokio::test]
async fn how_gh_ends_says_what_happened() {
    assert_eq!(ran("echo hi").await.expect("ran").0, b"hi\n");
    assert!(matches!(ran("exit 4").await, Err(Failure::SignedOut)));
    let Err(Failure::Other(error)) = ran("echo 'no such pull request' >&2; echo more >&2; exit 1").await else {
        panic!("an error")
    };
    assert_eq!(error.to_string(), "no such pull request");
    let (out, cut) = ran("head -c 5000000 /dev/zero").await.expect("cut");
    assert!(cut && out.len() == MAX_OUTPUT);
}

#[tokio::test]
async fn a_folder_outside_git_has_no_pull_requests() {
    let dir = std::env::temp_dir().join(format!("codync-pulls-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let pulls = list(&dir, None).await;
    std::fs::remove_dir_all(&dir).expect("removed");
    assert_eq!(pulls.expect("listed").status, Status::NoRepository);
}
