# Pull requests tab

A fork feature of the desktop app (no iPhone, Android or terminal UI view). The panel beside a chat or a thread has a **Pull requests** tab (key `p`) for the GitHub repository of the folder the bot works in (the thread's folder, else the bot's default project, else its own).

- **List:** the pull requests of the branch checked out, whatever their state, marked **This branch**; then the open ones (the newest 50). A branch of the same name in a repository the folder has no remote for isn't "this branch".
- With several github.com remotes (a fork and its upstream) a menu picks one; `origin` comes first.
- **One pull request:** title, state, author, description, reviews and comments (as plain text, the newest 50 of each), and its diff, file by file. **Open on GitHub** opens its page in the browser.
- A click on a line writes a comment; it goes to the **bot** as a message (`Pull request #n`, `path:line`, the quoted line, the comment). Nothing is published on GitHub.

It needs [`gh`](https://cli.github.com) on the computer, signed in (`gh auth login`).

## Host: `botPullRequests`, `botPullRequest`

`{botId, remote?}` → `{status, repos: [{remote, name}], remote, branch, pulls, truncated}` and `{botId, remote?, number}` → the pull request with `files` shaped as [`botChanges`](changes.md) gives them (`host/src/pulls.rs`). Additive: no `minApp` change.

Read only, and neither the repository nor what GitHub says is trusted:

- **this computer only** (loopback, an SSH tunnel included): paired phones can't call them;
- only `gh pr list`, `gh pr view` and `gh pr diff` run, with prompts off and nothing on stdin;
- the repository's remotes are read with the same git guards as Changes; `gh` runs outside the folder and is told `github.com/owner/name`, validated, and only for a remote of that folder. The client names a bot, a remote's name and a number;
- a token in a remote's address stays on the host;
- bounded: 30 s and 4 MB per call, 200 files, 200 KB per patch, 1 MB of patches, long texts cut.

What remains: a bot that rewrites the folder's remotes chooses which repository the tab shows, among those the user's GitHub sign-in can read; and a diff line quoted in a comment is text someone else may have written, given to the bot like any pasted text.
