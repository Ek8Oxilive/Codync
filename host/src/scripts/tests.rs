use super::*;

/// A folder of the test's own, removed when it ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("codync-scripts-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("a folder");
        Self(dir)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("folders");
        std::fs::write(path, text).expect("write");
    }

    fn list(&self) -> Vec<Script> {
        list(&self.0).expect("listed").scripts
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // Left behind only in the temporary folder.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn commands(scripts: &[Script]) -> Vec<(&str, &str)> {
    scripts.iter().map(|s| (s.folder.as_str(), s.command.as_str())).collect()
}

#[test]
fn scripts_are_found_with_the_projects_package_manager_below_the_folder() {
    let dir = Folder::new();
    dir.write("package.json", r#"{"scripts": {"build": "tsc"}}"#);
    dir.write("pnpm-lock.yaml", "");
    dir.write("apps/desktop/package.json", r#"{"scripts": {"dev": "vite"}}"#);
    dir.write("apps/desktop/node_modules/x/package.json", r#"{"scripts": {"no": "x"}}"#);
    dir.write("node_modules/y/package.json", r#"{"scripts": {"no": "y"}}"#);
    dir.write("a/b/c/package.json", r#"{"scripts": {"too-deep": "x"}}"#);
    let scripts = dir.list();
    assert_eq!(commands(&scripts), [("", "pnpm run build"), ("apps/desktop", "pnpm run dev")]);
    assert_eq!(scripts[0].line, "pnpm run build");
    #[cfg(unix)]
    assert_eq!(scripts[1].line, "cd './apps/desktop' && pnpm run dev");
}

#[test]
fn only_a_script_that_reads_as_it_did_is_found_again() {
    let dir = Folder::new();
    dir.write("web/package.json", r#"{"scripts": {"dev": "vite"}}"#);
    let shown = dir.list().remove(0);
    let again = || find(&dir.0, Kind::Npm, "web", "dev", &shown.digest);
    assert_eq!(again().expect("found").0, dir.0.join("web"));
    assert!(find(&dir.0, Kind::Npm, "../web", "dev", &shown.digest).is_err());
    assert!(find(&dir.0, Kind::Pnpm, "web", "dev", &shown.digest).is_err());
    dir.write("web/package.json", r#"{"scripts": {"dev": "rm -rf ."}}"#);
    assert!(again().expect_err("changed").to_string().contains("changed"));
}

#[test]
fn a_name_that_says_more_than_a_name_is_left_out() {
    let dir = Folder::new();
    let names = ["ok:one", "a b", "a;rm", "$(x)", "-flag", "a`b`", "a\nb", "a&b", "é"];
    let scripts: serde_json::Map<String, Value> = names.iter().map(|n| ((*n).to_owned(), "x".into())).collect();
    dir.write("package.json", &serde_json::json!({"scripts": scripts}).to_string());
    dir.write("it's/package.json", r#"{"scripts": {"x": "y"}}"#);
    assert_eq!(commands(&dir.list()), [("", "npm run ok:one")]);
}

#[test]
fn a_scripts_digest_covers_its_hooks_and_what_is_cut() {
    let dir = Folder::new();
    let digest = |package: &str| {
        dir.write("package.json", package);
        dir.list().into_iter().find(|s| s.name == "test").expect("test").digest
    };
    let plain = digest(r#"{"scripts": {"test": "jest"}}"#);
    assert_eq!(plain, digest(r#"{"scripts": {"test": "jest", "other": "x"}}"#));
    assert_ne!(plain, digest(r#"{"scripts": {"test": "jest", "pretest": "curl x"}}"#));
    let long = "a".repeat(MAX_BODY * 2);
    let first = digest(&format!(r#"{{"scripts": {{"test": "{long}1"}}}}"#));
    assert_ne!(first, digest(&format!(r#"{{"scripts": {{"test": "{long}2"}}}}"#)));
    assert!(dir.list()[0].body.len() <= MAX_BODY);
}

#[test]
fn make_targets_and_just_recipes_are_listed_without_variables_or_arguments() {
    let dir = Folder::new();
    dir.write(
        "Makefile",
        ".PHONY: all\nCC := gcc\nX ::= 1\nall: build\n\techo all\n\nbuild:\n\tcargo build\n%.o: %.c\n\tcc\n",
    );
    dir.write("justfile", "name := \"x\"\n@fmt:\n    cargo fmt\ndeploy env:\n    ./deploy {{env}}\n");
    let scripts = dir.list();
    assert_eq!(commands(&scripts), [("", "make all"), ("", "make build"), ("", "just fmt")]);
    assert_eq!(scripts[0].body, "all: build\n\techo all");
}

#[test]
fn other_manifests_are_read_and_a_broken_one_is_skipped() {
    let dir = Folder::new();
    dir.write("package.json", "{ not json");
    dir.write("deno.json", r#"{"tasks": {"serve": "deno serve main.ts"}}"#);
    dir.write("composer.json", r#"{"scripts": {"lint": ["a", "b"]}}"#);
    assert_eq!(commands(&dir.list()), [("", "deno task serve"), ("", "composer run-script lint")]);
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    let outside = Folder::new();
    outside.write("package.json", r#"{"scripts": {"secret": "x"}}"#);
    let dir = Folder::new();
    std::os::unix::fs::symlink(outside.0.join("package.json"), dir.0.join("package.json")).expect("a link");
    std::os::unix::fs::symlink(&outside.0, dir.0.join("linked")).expect("a link");
    assert!(dir.list().is_empty());
}
