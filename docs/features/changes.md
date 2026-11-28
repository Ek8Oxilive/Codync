# Changes tab

A fork feature of the desktop app (no iPhone, Android or terminal UI view). The panel beside a chat or a thread has a **Changes** tab (key `g`) showing the git diff of the folder the bot works in: the thread's folder, else the bot's default project, else its own folder.

- **Uncommitted**: what differs from the last commit, untracked files included.
- **Branch**: everything since the branch left the default one (`origin/HEAD`, else `origin/main`, `origin/master`, `main`, `master`), committed or not.
- A click on a line writes a comment; it is sent to the bot (into the thread, beside one) as an ordinary message: `path:line`, the quoted line, the comment.

## Host: `botChanges`

`{botId, scope?: "uncommitted" | "branch"}` → `{repo, branch, base, files: [{path, added, removed, isNew, startLine, patch, binary, truncated}], truncated}` (`host/src/changes.rs`). It is additive: no `minApp` change.

Read only, and the repository is not trusted:

- the client names a bot, never a path; only what is under the bot's folder is shown, and a work tree elsewhere (`core.worktree`) is refused;
- no external diff or text conversion, content filters switched off one by one, no fsmonitor or hooks, no submodules, no lazy fetch, no index writes;
- links are not followed;
- bounded: 200 files, 200 KB per patch, 1 MB in all, 20 s.

Any device with the `control` scope may call it. Its [fork](../fork-features.md) neighbours, [Pull requests](pull-requests.md) and [Scripts](project-scripts.md), are for this computer only.
