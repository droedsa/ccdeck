# CC Deck

A desktop app for working with several Claude Code accounts (say, personal and work) and managing your chats.
Every chat and project opens in VS Code, Zed, JetBrains IDEs or a terminal under the right account, usage limits
are always in view, and Claude Code's per-project memory can be synced between computers through a private git repository.

Runs on Windows and macOS. Built with Tauri 2 (Rust + HTML/JS).

## How it works

- **Default account** — the regular `~/.claude`; `CLAUDE_CONFIG_DIR` is not set.
- **Additional accounts** — each has its own config folder (`~/.claude-work` by default) that stores only the **sign-in**.
  The `projects` (chat history and memory), `file-history`, `todos`, `plans`, `skills`, `agents`,
  `commands`, `plugins` and `output-styles` folders, as well as `settings.json`, `CLAUDE.md` and `keybindings.json`,
  are links to the default `~/.claude` (junctions on Windows, symlinks on macOS).
  Trusted folders and MCP servers are copied from `~/.claude.json` into the additional account, but the login is not.
- As a result, every chat is visible under every account and can be continued under any of them, right where you left off.

## Usage

1. **Chats are shared across accounts.** You can continue any chat under any account, right where you left off.
2. **Each chat has an account label on the right** (`● Work ▾`) showing the account it will open under. Click it to
   change the account **for this chat** or **for the whole project**. A bold border means the account was chosen for this chat specifically.
3. **Open** — opens VS Code with the project and that chat in a Claude tab
   (`vscode://anthropic.claude-code/open?session=<id>`). The ⋯ menu has "Open in terminal".
4. **New chat** — the "+ New chat" button at the top (`N` key) or "+ Chat" on an account card. The dialog lets you pick
   the account and the location: **no project** (a terminal in your home folder), **in a project** (an existing folder) or a
   **new project** (CC Deck creates the folder and remembers its account). Open it in VS Code or in a terminal.
   If a chat in an existing project is opened in VS Code under a different account, the project remembers that account
   (VS Code picks the account per project); in a terminal the account is passed directly and the project's account stays the same.
5. **Usage limits.** If the chat's account has used ≥ 95% of its limit, CC Deck offers to open the chat under another account.
   If the chat is already open under a different account, it warns you: close the tab and open it again.

Account resolution order: chosen for the chat → chosen for the project (also applies to subfolders) → default.
The default account is set in the account settings (✎). The "?" button at the top opens the in-app guide.

You need to click **"Set up VS Code"** (the banner above the list) once — without it, VS Code doesn't know which account you picked.

### How it works in VS Code

"Set up VS Code" adds this to your user `settings.json`:
`"claudeCode.claudeProcessWrapper": "<…>/ccdeck/bin/ccdeck-wrap(.exe)"`. Only this key is changed, comments are
left intact, and a `settings.json.ccdeck-bak` backup is created before the first edit.

The extension runs `ccdeck-wrap <claude> <args>` in the project folder. The wrapper takes the chat id from `--resume=<id>`,
looks up the chat/project choice in CC Deck's `config.json`, sets `CLAUDE_CONFIG_DIR` and launches the real `claude`
(stdin/stdout and the exit code are passed through unchanged; on Windows child processes are terminated together with the
wrapper via a Job Object, on macOS it uses `exec`).
This lets different windows of the same VS Code run under different accounts at the same time, with no reloads.

- `ccdeck-wrap` is a copy (Windows) or a symlink (macOS) of CC Deck itself; it switches behavior based on its file name.
- Launches are logged to `wrap-log.jsonl` (folder, account, why it was chosen, flag names — no values and no prompt text).
- Limitation: the extension checks the sign-in from your home folder, so its header may show the default account.
  `/status` shows the chat's real account.
- Chat tabs that are already open keep running under the account they started with.
- Cursor and VS Code Insiders are supported the same way (links open in them via their own URL schemes).

### Keyboard shortcuts

`/` — search, `N` — new chat, `↑ ↓` or `j k` — select a chat, `Enter` or double-click — open, `Shift+Enter` — open in a terminal,
`Ctrl+Enter` in search — search message text, `Esc` — clear search / close project, `F5` — refresh.

### Tray

The tray icon menu lists the 8 most recent chats (with project and account) — click one to open it in VS Code.

App settings: `%APPDATA%\ccdeck\config.json` (Windows), `~/Library/Application Support/ccdeck/config.json` (macOS).

## Syncing memory between computers

Claude Code keeps memory in each project's folder (`~/.claude/projects/<project>/memory/`). CC Deck keeps a copy
in **a single private git repository** and syncs it for you — on changes and every 5 minutes
(or via `ccdeck --sync-memory`, e.g. from Claude Code hooks).

- To connect, click "Memory" → "Connect" in the sidebar. The wizard checks for git, offers GitHub,
  GitLab or another service, creates a private repository (via the installed `gh`/`glab`) or opens the repository
  creation page, then verifies access and that the repository is **private** — memory is never uploaded to a public one.
- Layout: `projects/<key>/…` and `machines.json`. The key doesn't depend on the local path: it comes from the project's git URL
  (`gitlab.com-droedsa-hub`), or from the folder name if there's no git. So `D:\projects\hub` and `~/code/hub` are the same project.
- Merging is per file against a saved base: one-sided changes are carried over, `MEMORY.md` is merged line by line,
  and an entry changed on two computers becomes a conflict you resolve (this one / the other one / both). Entries deleted on
  the other computer are copied to the CC Deck trash before being removed. Force-push is never used.
- Only `memory/` folders are synced — no sign-in tokens and no chat history. The Claude app's temporary folders
  are off by default. Projects are turned on and off with checkboxes in the "Project memory" window.

## Installation and updates

Installers are on the [GitHub releases page](https://github.com/droedsa/ccdeck/releases/latest):
Windows `CC.Deck_*_x64-setup.exe`, macOS `.dmg` (aarch64 for Apple Silicon, x64 for Intel).

The app checks for updates on its own (at startup and every 6 hours; to check manually, click the version number
next to the app name). Updates are signed with the project key, and the app won't install an unsigned one.

## Repository

[github.com/droedsa/ccdeck](https://github.com/droedsa/ccdeck) — source code, builds (GitHub Actions: Windows + macOS)
and the releases the app updates from.

## Releasing a version

```bash
npm run release            # 0.1.0 → 0.1.1
npm run release -- minor   # → 0.2.0
npm run release -- 1.0.0
```

The script bumps the version in every file, commits, creates a `vX.Y.Z` tag and pushes to GitHub.
On the tag, GitHub Actions ([`.github/workflows/release.yml`](.github/workflows/release.yml)) builds
Windows and macOS, signs the updates and publishes a release with `latest.json` — about 15 minutes later,
installed copies offer to update.

**The update signing key** lives in `~/.tauri/ccdeck.key` (never committed) and is stored in the
`TAURI_SIGNING_PRIVATE_KEY` GitHub secret. Keep a backup: without it you can't ship an update that
existing installations will accept. The public key is in `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`).

## Building

Requires Rust (stable) and Node.js 18+.

```bash
npm install
npm run dev      # run in development mode
npm run build    # build the installer locally (requires TAURI_SIGNING_PRIVATE_KEY=~/.tauri/ccdeck.key)
```

### Windows

Requires Visual Studio Build Tools (C++) and WebView2 (already included in Windows 10/11).
Installer: `src-tauri/target/release/bundle/nsis/*.exe`.

If the project lives in a folder with a very long path, the linker fails with `LNK1104`. In that case, build
with a short target path:

```powershell
$env:CARGO_TARGET_DIR = "C:\t\ccdeck"; npm run build
```

### macOS

```bash
xcode-select --install                     # command line tools, if not installed yet
curl https://sh.rustup.rs -sSf | sh        # Rust, if not installed yet
npm install && npm run build
```

Output: `src-tauri/target/release/bundle/dmg/*.dmg` and `.app`.
The app isn't signed by Apple, so on first launch right-click the app → "Open",
or run `xattr -dr com.apple.quarantine "/Applications/CC Deck.app"`.

**What to check on a Mac:** on macOS, Claude Code stores tokens in the Keychain. After adding a second
account and signing in to it, make sure the default account is still signed in (`claude auth status` in a
regular terminal). If it got signed out, the current CLI version stores logins for different
`CLAUDE_CONFIG_DIR`s in a single Keychain entry, and macOS will need Keychain entry swapping.

## Debugging

```bash
cd src-tauri
cargo run -- --dump            # accounts, chats and running chats as JSON
cargo run -- --dump "text"     # same, plus full-text search
cargo test                     # tests for links, settings.json and the launch script
```

(Release builds on Windows have no console, so `--dump` prints nothing there.)
