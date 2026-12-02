# CC Deck UX/UI audit

Date: 2026-11-19 · Version: 0.1.7 + local commit `8e661c3` · Reviewed: `ui/index.html`, `ui/app.js`, `ui/style.css`, commands in `src-tauri/src/lib.rs`.
Based on the checklists from the `design:design-critique`, `design:ux-copy` and `design:accessibility-review` skills (WCAG 2.1 AA; for target sizes, 2.5.8 from WCAG 2.2).

> **Limitation.** The app was not run live: `npm run dev` opens a window on the user's screen, and this session can't take a screenshot of a native Tauri window. Everything below comes from the code. Contrast was calculated with the WCAG formula from the CSS tokens (`style.css:1-30`). Before making changes, walk through scenarios 1–6 by hand and verify these findings.
>
> **Note on this translation.** The audit was written against the original Russian UI. UI strings quoted below are given in English translation; line numbers refer to the code as of the audited commit.

---

## Summary: top 5 problems

1. **The "chat account → project account → default" model is invisible.** The label next to "Open" shows only the account name. Where it came from can only be told from the border thickness (`.chip.own`) and the tooltip. The label menu has no "same as project" item, so it's unclear how to return a chat to the project's account. This is exactly where the "I don't get how this works" feeling comes from.
2. **Some choices are silently remembered forever.** "VS Code ▸ → under account X" and the "Open under …" button in the limit dialog actually **reassign the account** of the project or chat (`openProject`, `app.js:659`; `preflight`, `app.js:587-590`). People think they picked an account just once, and are then surprised that the project has "moved".
3. **Keyboard support is weak, and a lot is only visible on hover.** A project's "VS Code ▸" button only appears on mouse hover (`style.css:338`). Projects in the sidebar are `div`s that can't take focus. Menus can't be navigated with the keyboard. Modals have no focus trap and no `dialog` role. There is no visible `:focus-visible` at all, and the search box and inputs have their outline turned off (`outline: none`).
4. **Insufficient contrast in the light theme.** White text on the accent color is **3.12:1** (every `primary` button and "Open" on hover). Warnings in `--warn` are **2.9:1** and **2.5:1**. The account name on a project, in the account color, is **2.1–3.1:1**. Small gray text in the sidebar is **4.04:1**. Button borders are **1.2–1.3:1**, so "ghost" buttons barely stand out from the background.
5. **Copy is partly technical and inconsistent.** "Config folder (CLAUDE_CONFIG_DIR)", "History is not shared with the default account", "Repair", raw backend errors in toasts, a first-person "I opened a terminal" next to impersonal phrasing. Users are constantly asked to "click ⟳", even though accounts are re-read anyway when the window regains focus (`app.js:1004`).

---

## Findings by priority

### 🔴 Critical

#### C1. You can't see why a chat has this account, and can't return it to "same as project"
- **Where:** the `chip()` label on every chat (`app.js:566`, `790`). The `chatAccountMenu` menu (`app.js:534-555`). The `WHY` tooltips (`app.js:757-761`).
- **Problem:** the three levels (chat, project, default) differ only by border thickness (`.chip.own`, `style.css:282`). The tooltip appears only on hover, which is too late and unreliable. The menu has two identical account lists under different headings ("Open this chat under:" and "Whole project …:"), and it's easy to click the wrong one. The only way to reset a chat's choice is to pick the account that matches the project's account (`setChatAccount`, `app.js:517`). This isn't mentioned anywhere.
- **Suggestion:**
  - Show the source right in the label, as a small second line or a suffix: `Personal · chat`, `Work · same as project`, `Work · default`. If space is tight, an icon is enough: 📌 for chat, 📁 for project, no icon for default.
  - Rework the menu:
    ```
    Open this chat under:
      ● Work               32%  ✓
      ● Personal           81%
      ─────────────
      ↩ Same as project (Work)      ← only if the chat has its own choice
    ─────────────
    Change the account for the whole project "ccdeck"…
    ```
    Move the second list into a separate item that opens the project menu. That way one menu never shows two identical lists.
  - In the guide ("?"), draw the chain instead of describing it: **Chat → Project → Default**, "the first one with an account chosen wins".

#### C2. A "one-time" choice is silently remembered
- **Where:** `openProjectMenu` and `openProject` (`app.js:643-669`): picking a different account calls `setProjectAccount`. The limit dialog in `preflight` (`app.js:584-590`): "Open under "X"" calls `setChatAccount` or `setProjectAccount`.
- **Problem:** the menu heading "Open "ccdeck" in VS Code under:" reads like a one-off action. In fact all future chats in the project will also use the new account. After hitting a limit, the chat stays on the second account even long after the first account's limit has reset.
- **Suggestion:** say so honestly in the UI.
  - Menu note (`app.js:647`): "The project will remember this account — new chats will use it too. History is shared."
  - Toast after choosing (`app.js:668`): "ccdeck opened in VS Code under "Personal". This is now the project's account."
  - In the limit dialog: "Open under "Personal"" plus a line under the buttons: "The chat will remember "Personal". You can change it back in the chat's account label." A third option could be a hint in the label, "limit reset — switch back to "Work"?", once the original account's limit recovers.

#### C3. Important things are mouse-only and hover-only
- **Where:** `.proj .proj-open { display:none }`, shown on `:hover` (`style.css:334-339`). `.proj` is a `div` with a click handler (`app.js:691`). The `openMenu` menu (`app.js:813`). Modals (`app.js:161`). There isn't a single `:focus-visible` rule, and `.search input` and `.card input` have `outline: none` (`style.css:128`, `197`).
- **Problem:** scenario 3 ("open the whole project") can't be found in the sidebar until you happen to move the mouse over that exact project row. It can't be reached with the keyboard (WCAG 2.1.1). Focus on buttons isn't visible (2.4.7). Menus open, but arrow keys and Tab don't move through them. Tab escapes a modal into the list underneath (2.4.3). Esc in a `choose()` dialog closes the window, but the promise never settles (`app.js:945`), so `preflight` hangs. The user doesn't see it, but "stuck" actions pile up.
- **Suggestion:**
  - Make projects buttons (`<button class="proj">`) and always show "VS Code ▸", dimmed (`opacity:.0 → .55`, 1 on hover/focus), or at least show it on `:focus-within`.
  - Add a global `:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }` rule and remove `outline:none` from inputs.
  - Menus: `role="menu"`, `role="menuitem"`, up/down arrow keys, Esc returning focus to the button that opened the menu.
  - Modals: `role="dialog" aria-modal="true" aria-labelledby`, a Tab trap and focus return. Call `resolve(null)` on Esc.

### 🟡 Important

#### I1. Contrast (light theme)
| Element | Color / background | Contrast | Required | Result |
|---|---|---|---|---|
| White text on `--accent` (`primary`, "Open" on hover, "VS Code ▸", "Set up VS Code") | #fff / #d97757 | 3.12 | 4.5 | ❌ |
| `--warn`: "Signed in to the same account…", "data from …", the "limit 97%" badge | #c98a1b / #fff and #efede8 | 2.94 / 2.52 | 4.5 | ❌ |
| Account name on a project, `.pacc` (11 px, account color) | palette / #efede8 | 2.07–3.14 | 4.5 | ❌ |
| `--muted` in the sidebar: "ACCOUNTS", email, usage rows (11–12 px) | #76736d / #efede8 | 4.04 | 4.5 | ❌ |
| `--muted` on the list background (chat meta, previews) | #76736d / #f7f6f3 | 4.37 | 4.5 | ❌ (barely) |
| `--ok` ("✓ VS Code is set up", the "● open" badge) | #3f8f5a / #fff | 3.97 | 4.5 | ❌ |
| Button borders, `--line` | #e2dfd8 / #fff | 1.33 | 3.0 | ❌ |
| `--danger` | #c4483a / #fff | 4.84 | 4.5 | ✅ |

The dark theme mostly passes: muted 5.3–5.9, warn 7.3, ok 6.1, account colors 4.5–6.8. Exceptions: white on accent **3.12** (the accent isn't overridden in the dark theme), the error toast (white on #e0695b) **3.31**, borders **1.25–1.38**.

**Suggestion:** `--accent-strong: #b85a3c` as the background of `primary` buttons (≈4.6:1 with white), `--warn: #9a6608` in the light theme, `--ok: #2f7547`, `--muted: #6a6761`, and `--line` for button borders ≈ `#bdb8ae`. Render the account name on a project in `--text` and show the account color as a dot, like in the label (`.chip`). In the dark theme, use dark text on `--danger` for the error toast, or `--danger: #b5473b`.

#### I2. "Open" is the main button but doesn't look like it at rest
- **Where:** `.row .actions .go` (`style.css:160`, `244`, `283-284`: three different rules, the last one overrides the others).
- **Problem:** while a row isn't selected, "Open" is a gray button next to a colored label, and the label looks more important. The accent color only appears on hover. The row's left stripe uses the account color while the button uses the accent, so the visual link "this opens under this account" breaks.
- **Suggestion:** keep a single rule. At rest — a visible accent outline; on hover — a fill. Or color "Open" with the chat account's color, so the label and button read as one unit ("Open ● Personal"). Check white-on-palette contrast first: it's currently 2.4–3.7, so the palette would need darkening.

#### I3. The "hit the limit" scenario kicks in late and relies on stale data
- **Where:** `LIMIT_WARN = 95` (`app.js:5`), the row badge (`app.js:800`), `preflight` (`app.js:575`), the `usageAge` tooltip (`app.js:273`).
- **Problem:** the usage bar turns red at 85%, but the warning and the offer to switch accounts appear only at 95%. Usage limits are refreshed at startup, via ⟳ and via "Check usage", but not before opening a chat. A chat may open under an account that's already exhausted, and the user only finds out in VS Code. If **both** accounts are exhausted, `preflight` still offers the second one.
- **Suggestion:**
  - Before "Open", quietly refresh the account's usage limits if the data is older than 15 minutes (the backend is already protected by the "Just checked…" throttle, `lib.rs:105`).
  - Keep the offer threshold at 95, but show the row badge from 85: ""Work" has 10% left".
  - If both are bad, use separate copy: "Both accounts are almost out of usage. "Work" resets in 1 h 20 min, "Personal" on Fri."
  - The "Open anyway" text in the "Chat is already open" dialog (`app.js:600`) is unclear: which account will it open under? Better: "Open anyway (stays on "Work")", or simply a "Got it, I'll close the tab" button.

#### I4. First run: the steps don't form a single path
- **Where:** the guide opens automatically on first run (`app.js:1013`). The `renderBanner` banner (`app.js:460-479`). `addAccount` (`app.js:368-405`).
- **Problem:**
  - The guide's "change a chat's account" pops up even when there's only one account and nothing to switch to.
  - The banner only suggests "install Claude Code" and "set up VS Code". There's no "add a second account" step, even though the app is useless without it.
  - "Last step" is wrong if the second account hasn't been added yet or isn't signed in.
  - After "Create", a report opens with a list of technical lines, "Done" (the primary button) and a separate "Sign in now" block. Two primary buttons compete, and it's easier to click "Done" and skip signing in.
- **Suggestion:**
  - Turn the banner into a 3–4 item checklist: "✓ Claude Code installed · ✓ Second account added · ○ Signed in to "Personal" · ○ VS Code set up", with a button on the first unfinished item. Hide the banner once everything is done.
  - Show the guide automatically only once there are two accounts.
  - Post-creation dialog: title "Account "Personal" created", text "One step left — a terminal will open; sign in with a **different** account than the one in "Work".", buttons "Later" / **"Sign in"**. Hide the technical report under "Details".

#### I5. Users are asked to "click ⟳" even though the app can refresh itself
- **Where:** toasts in `app.js:312`, `400`, `427`, `491`. The install banner text (`app.js:466`).
- **Problem:** when the window regains focus (`focus`, `app.js:1004`), accounts and the integration are already re-read. "Click ⟳" makes people hunt for a small unlabeled icon in the top right. And if they don't click it, nothing seems to change, even though everything would have refreshed anyway.
- **Suggestion:** drop "click ⟳" from the copy. After sign-in or installation, poll `get_accounts` / `claude_status` every 3 s until the status changes, and show a toast "Signed in to "Personal" ✓". Copy: "A terminal will open — sign in to your account. CC Deck will pick up the sign-in on its own."

#### I6. Search: an empty result leads nowhere, hidden chats aren't visible
- **Where:** `renderList` (`app.js:776`, `808`). `#hide-missing` (`index.html:35`).
- **Problem:** "Nothing found" is a dead end, even though message-text search (scenario 5) is right there. The "120 chats" counter doesn't say that N more chats are hidden by the "Hide chats without a folder" checkbox. Search ignores the account name, even though "chats under Personal" is a natural query.
- **Suggestion:**
  - Empty state: "Nothing in titles and paths matches "oauth". **[Search message text]**". If something is hidden: "3 more chats are hidden — their folder is missing. [Show]".
  - Counter: "120 chats · 14 hidden".
  - Include the account name in the filter (`chatAccount(s).acc.name`).

#### I7. Opening a project: the main button doesn't look like a menu and duplicates the sidebar button
- **Where:** the project panel (`app.js:727-729`).
- **Problem:** "Open project in VS Code" looks like an action but opens an account picker menu. Next to it are three more buttons and a label. "New chat in VS Code" and "New chat in terminal" carry the same visual weight as the main action.
- **Suggestion:** "Open project in VS Code ▾", or open straight away under the project's account and leave account choice to the "Project account" label that's already next to it. Merge "New chat" into a single menu button, "New chat ▾ (VS Code / terminal)".

#### I8. Errors are shown raw and then disappear
- **Where:** `call()` and `toast(String(e), true)` (`app.js:77-84`). Toasts disappear after 7 s with no close button and no `aria-live` (`index.html:49`).
- **Problem:** backend messages can be technical ("VS Code: <OS error>", `lib.rs:463`, "No account {id}", `lib.rs:46`). A long error can't be read in time, and it can't be copied.
- **Suggestion:** for errors, a toast with "×" and "Copy" buttons and no auto-hide. Add `role="status" aria-live="polite"` (`role="alert"` for errors). On the frontend, wrap known errors as "what happened + what to do", e.g. "Couldn't find VS Code or Cursor with the Claude Code extension. Install the extension and click "Set up VS Code" again."

#### I9. The account card is overloaded
- **Where:** `renderAccounts` (`app.js:283-301`).
- **Problem:** one card has up to 9 lines: name, badge, ✎, email with ✓, two usage bars, "updated …", the "Check usage" link, warnings and buttons. What "✓" means is only clear from the tooltip. To answer scenario 6's question ("which account is running where"), you have to match the "● 2" counter on the card with the badges in the list.
- **Suggestion:**
  - Email line: "user@mail.ru ✓", with a visible hover caption on the ✓ and `aria-label="sign-in verified"`.
  - Merge the update time and "Check usage" into one line: "updated 5 min ago · ⟳ refresh".
  - Make the "● 2 open" counter clickable: it filters the list to "open under this account".
  - Plus a persistent filter in the header: "All · Open · By account".

### 🟢 Minor

| # | Where | Problem | Suggestion |
|---|---|---|---|
| M1 | `.acc .icon-btn` ✎ (`style.css:85`), `.more` ⋯ (`161`), "?" | Targets are ~20×22 px, smaller than 24×24 (WCAG 2.5.8) | `min-width/height: 28px` |
| M2 | Icon buttons ✎ ⋯ ⟳ 📂 ✕ ? | Only a `title`, no `aria-label` (4.1.2) | Add an `aria-label` with the same text |
| M3 | Colored dots in the color picker (`app.js:348`) | No label; the selected one is shown only by a border | `aria-label="Orange"`, `aria-pressed` |
| M4 | 10.5–11 px fonts (`.acc-head .badge`, `.meter-row`, `.section-label`, `.pacc`) | Hard to read, especially with low contrast | At least 11.5–12 px |
| M5 | Shortcuts j/k, Enter, Shift+Enter (terminal), Ctrl+Enter | Nobody will discover them | Add a "Keyboard shortcuts" section to the "?" guide |
| M6 | The version in the header = "check for updates" (`app.js:991`) | Hidden action | A "Check for updates" item in the guide, or a hover caption "Click to check for updates" |
| M7 | "reset" for deep search is an `<a href="#">` (`app.js:772`) | A link instead of a button, styled differently from `.link` | `<button class="link">Reset</button>` |
| M8 | Dead and duplicated CSS: `.pdot*` is unused; `.vs-hint`, `.row .actions .go`, `#project-bar` are defined 2–3 times | Styles break easily when edited | Clean up during the next styling pass |
| M9 | `meter-age`: "from server 5 min ago" and "updated 5 min ago" | Two phrases for the same thing | Always "updated 5 min ago"; the source goes in the tooltip |
| M10 | `#count` while loading: "loading…" | Small and off to the side; on a cold start the list is empty and looks like "No chats yet" (`app.js:776`) | Until chats are loaded, show "Loading chats…" in the list instead of the empty state |
| M11 | The project row's `title` = the full path | The tooltip also shows over the "VS Code ▸" button | Put the path on the project name only |

---

## Copy

Consistent terms: **"default account"**, **"project account"**, **"chat account"**, **"sign-in"** (not "login"), **"remove account"** (from the list; files stay) and **"delete chat"** (to the trash). Address the user directly and neutrally, never in the first person.

| Where | Current | Proposed |
|---|---|---|
| `app.js:312`, `427` | I opened a terminal for sign-in. After signing in, click ⟳ | A terminal is open — sign in to "Personal". CC Deck will pick up the sign-in on its own. |
| `app.js:400` | After signing in, click ⟳ | (same, see I5) |
| `app.js:491` | Installing in the terminal. When it's done, click ⟳ | Installing in the terminal. CC Deck will notice when it's done. |
| `app.js:378` | Config folder (CLAUDE_CONFIG_DIR) | Sign-in folder · `CLAUDE_CONFIG_DIR` in the tooltip; collapse the field under "Advanced" |
| `app.js:376` | It will have its own folder that stores only the sign-in. Chats, projects, memory, skills and settings are shared. | Good, keep it. Add: "Sign in with a **different** Claude account." |
| `app.js:296` | History is not shared with the default account | This account can't see the shared chats. Click "Fix" to connect the shared history. |
| `app.js:299` | Repair | Fix |
| `app.js:295` | Config folder not found | Account folder not found: `…`. Remove the account or sign in again. |
| `app.js:294` | Signed in to the same account as "X". Click ✎ → "Change sign-in" and sign in with the right account. | "Personal" and "Work" are signed in to the same Claude account. [Sign in again] ← a button right here |
| `app.js:292` | no usage data yet | Usage limits will appear after the first request |
| `app.js:289` | signed in / not signed in | (without an email) Signed in / Not signed in |
| `app.js:415` | Default: everything without a chosen account runs under it | Make default — chats and projects without a chosen account open under it |
| `app.js:538` | This chat open under: | Open this chat under: |
| `app.js:551`, `562` | Project "x" → Personal | Project "x" now opens under "Personal" |
| `app.js:547` | The chat will open under "X" | Good, keep it |
| `app.js:599` | …close its tab in VS Code (or the terminal window) and click "Open" again. | Good. Rename the "Open anyway" button → "Open the tab as is" |
| `app.js:583` | Open this chat under "Y"? History is shared — it will continue where it left off. | Continue this chat under "Y"? The conversation carries over. The chat will remember "Y". |
| `app.js:475` | Last step: set up VS Code. | Set up VS Code so chats open under the right account. |
| `app.js:776` | Nothing found | Nothing in titles matches "…". [Search message text] |
| `app.js:776` | No chats yet | No chats yet. Start a chat in VS Code or a terminal and it will show up here. |
| `index.html:35` | Hide chats without a folder | Hide chats from deleted projects |
| `index.html:30` | Search chats and projects…  ( / ) | Find a chat or project  / |
| `app.js:973` | You have the latest version | The latest version is installed (0.1.7) |
| `app.js:983` | Update and restart | Good, keep it |

---

## Quick wins (minutes each)

1. A global `:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px }` and remove `outline:none` from inputs (`style.css:128`, `197`).
2. Call `resolve(null)` on Esc in `choose()` (`app.js:945`).
3. `aria-label` for ✎ ⋯ ⟳ 📂 ✕ ?; `role="status" aria-live="polite"` on `#toast`.
4. Darken the light-theme tokens: `--muted #6a6761`, `--warn #9a6608`, `--ok #2f7547`. Introduce `--accent-strong #b85a3c` for the `primary` background.
5. Render `.pacc` in `--text` with a colored dot.
6. Show "VS Code ▸" on `.proj:focus-within` too, and make projects `button`s (or `tabindex="0"` with an Enter handler).
7. Add "▾" to "Open project in VS Code" (`app.js:727`).
8. A note in the "Open under" menu: "The project will remember this account…" (`app.js:647`).
9. A search empty state with a "Search message text" button.
10. Remove "click ⟳" from 4 toasts. Refresh on focus already exists.
11. A "↩ Same as project (X)" item in the chat label menu when the chat has its own choice.
12. A "Keyboard shortcuts" section in the "?" guide.

## What's already good

- The account label right next to "Open" and the `WHY` tooltips are the right idea — it just needs to be visible without hovering.
- The limit dialog suggests a specific other account with percentages and reset time — exactly what scenario 2 needs.
- The "Remove account?" and "Delete chat?" dialogs describe the consequences honestly, and the buttons are named after the action ("Move to trash", "Remove").
- The dark theme passes AA contrast almost everywhere.
- There's a keyboard flow for the list (/, arrows, Enter, Esc); it just needs to be made discoverable and extended to menus, modals and the sidebar.
