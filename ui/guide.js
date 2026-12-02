/* CC Deck guide (the "?" button). Uses shared helpers from app.js: $, esc, modal, st, defAcc, accById. */

const GUIDE = [
  { id: "start", title: "Quick start", body: () => {
    const d = defAcc();
    return `
    <p>CC Deck runs Claude Code for you when you have <b>several accounts</b> (say, work and personal):
       every chat and project opens under the right account on its own, and chat history is shared.</p>
    <ol class="steps">
      <li><b>Claude Code.</b> If it's missing, CC Deck offers to install it (using the official command). Claude from the VS Code extension works too.</li>
      <li><b>A second account.</b> “+ Add account” → name → “Sign in”. In the terminal that opens, sign in with a <b>different</b> Claude account.</li>
      <li><b>VS Code.</b> Click “Set up VS Code” — without it, VS Code doesn't know which account you picked.</li>
      <li><b>Get to work.</b> Pick a chat → “Open”. To switch accounts, use the label to the right of “Open”.</li>
      <li><b>More than one computer?</b> Connect “Memory” and Claude's memory will be the same everywhere.</li>
    </ol>
    <p>Your default account is <b>${esc(d?.name || "—")}</b>: everything without a chosen account runs under it.</p>`;
  } },

  { id: "accounts", title: "Accounts", body: () => `
    <p>Each account is just a separate Claude <b>sign-in</b>. Everything else is shared: chats, projects, memory, skills, plugins, settings.
       That's why you can continue any chat under any account, right where you left off.</p>
    <ul class="g-list">
      <li><b>Default</b> — signed in via <code>~/.claude</code> (the same as plain <code>claude</code> in a terminal).</li>
      <li><b>Additional</b> — its own sign-in folder, e.g. <code>~/.claude-personal</code>; the shared folders inside are links to the default one.</li>
      <li><b>✓ next to the email</b> — the sign-in was verified with Anthropic. If two cards are signed in to the same account, CC Deck warns you.</li>
      <li><b>“Sign in again”</b> (✎ on the account) — change who is signed in.</li>
      <li><b>“Make default”</b> (✎) — the account that projects and chats use when none is chosen for them.</li>
    </ul>
    <p class="note">The Claude app signs in on its own and may overwrite the email in the shared <code>~/.claude.json</code> — that's fine. CC Deck shows the real sign-in, as verified with Anthropic.</p>` },

  { id: "chats", title: "Chats & projects", body: () => {
    const d = defAcc();
    return `
    <p><b>Which account a chat opens under</b> — the first one that has an account chosen wins:</p>
    <div class="chain"><span class="step">Chat</span><span class="arrow">→</span><span class="step">Project</span><span class="arrow">→</span><span class="step">Default: ${esc(d?.name || "")}</span></div>
    <ul class="g-list">
      <li><b>The chat's label</b> <span class="chip-demo" style="--c:${d?.color}"><span class="dot"></span>${esc(d?.name || "")} ▾</span> — the account it will open under.
          “· chat” means it's chosen for this chat, “· project” for the project, no suffix means the default.</li>
      <li><b>Change for a chat</b> — label → account. To go back to the project's account — label → “↩ Same as project”.</li>
      <li><b>Change for a project</b> — label → “Change the account for the whole project…”, or “Project account” in the project panel. It applies to subfolders too.</li>
      <li><b>New chat</b> — “+ New chat” at the top (<kbd>N</kbd>) or “+ Chat” on an account: with no project, in an existing folder, or in a new project.</li>
      <li><b>Worktrees</b> (<code>.claude/worktrees/…</code>) appear inside their project; the Claude app's temporary folders are in a collapsed group at the bottom.</li>
      <li><b>Search</b> looks through titles, prompts, paths and accounts; “Search message text” (<kbd>Ctrl+Enter</kbd>) searches the text of every message.</li>
      <li><b>“Open now”</b> — chats that are running right now; “● N open” on an account — the ones running under it.</li>
    </ul>
    <p class="note">A chat tab that's already open keeps the account it started with. If you changed the account, close the tab and click “Open” again.</p>`;
  } },

  { id: "editors", title: "Editors", body: () => {
    const apps = (st.apps || []).map((a) => a.name).join(", ") || "none found";
    return `
    <p>Found on this computer: <b>${esc(apps)}</b>. To choose where projects open, use the arrow on “Open in … ▾” in the project panel.</p>
    <table class="g-table">
      <tr><th></th><th>Account</th><th>Open a specific chat</th></tr>
      <tr><td><b>VS Code, Cursor</b></td><td>per chat and per project — via “Set up VS Code”</td><td>yes, with “Open”</td></tr>
      <tr><td><b>Zed</b></td><td>the project's account, if Zed is launched from CC Deck</td><td>in a terminal (⋯ → “Open in terminal”)</td></tr>
      <tr><td><b>WebStorm and other JetBrains IDEs</b></td><td>the project's account, if the IDE is launched from CC Deck</td><td>in a terminal</td></tr>
      <tr><td><b>Terminal</b></td><td>any, per chat</td><td>yes (<kbd>Shift+Enter</kbd>)</td></tr>
    </table>
    <p class="note">Zed and JetBrains IDEs pick up the account when they start. If the editor is already running, a new window joins the same process — with the old account. CC Deck will warn you about this.</p>`;
  } },

  { id: "limits", title: "Usage limits", body: () => `
    <ul class="g-list">
      <li><b>Bars on an account</b> — how much of the limit is used: the 5-hour window and the week. “Window reset” means the old value no longer applies.</li>
      <li><b>Where the numbers come from.</b> CC Deck asks Anthropic at startup and on “⟳ refresh” (at most once a minute); otherwise it uses Claude Code's cache.</li>
      <li><b>“No usage data”</b> — this account's sign-in hasn't been used for a while. Open any chat under it — Claude Code will refresh the sign-in and the usage limits will show up.</li>
      <li><b>Running out.</b> From 85% you get a warning above the list and ⚠ on the label. From 95%, clicking “Open” makes CC Deck offer to open the chat under another account — the conversation carries over.</li>
    </ul>` },

  { id: "memory", title: "Memory on all your computers", body: () => `
    <p>Claude Code keeps memory (project facts, agreed conventions) in each project's folder. CC Deck keeps a copy in your
       <b>private</b> git repository, so memory is the same on all your computers.</p>
    <ol class="steps">
      <li><b>First computer.</b> “Memory” → “Connect” → GitHub / GitLab / other → “Create private” (or paste a URL) → “Connect”.</li>
      <li><b>Second computer.</b> Same steps, but pick the <b>same</b> repository. Projects are matched automatically by their git repository URL; if a folder can't be found, use “Choose folder…”.</li>
    </ol>
    <ul class="g-list">
      <li><b>When it syncs</b> — on changes and every 5 minutes; “⟳” syncs right away.</li>
      <li><b>Conflict</b> — the same entry was changed on two computers: pick “this one”, “the other one” or “both”. The <code>MEMORY.md</code> index is merged automatically.</li>
      <li><b>Which projects</b> — ⚙ next to “Memory” → checkboxes. Temporary folders are off by default.</li>
      <li><b>Security</b> — only <code>memory/</code> folders are uploaded: no sign-ins, tokens or chat history. CC Deck won't upload memory to a public repository. Anything deleted on the other computer is first copied to the CC Deck trash.</li>
    </ul>` },

  { id: "keys", title: "Keyboard shortcuts", body: () => `
    <div class="keys">
      <kbd>/</kbd><span>search</span>
      <kbd>N</kbd><span>new chat or new project</span>
      <kbd>↑ ↓</kbd><span>select a chat (or <kbd>j</kbd> <kbd>k</kbd>)</span>
      <kbd>Enter</kbd><span>open the selected chat</span>
      <kbd>Shift+Enter</kbd><span>open in a terminal</span>
      <kbd>Ctrl+Enter</kbd><span>in search — search message text</span>
      <kbd>Esc</kbd><span>clear search / close project / close window</span>
      <kbd>F5</kbd><span>refresh everything</span>
    </div>` },

  { id: "faq", title: "Troubleshooting", body: () => `
    <dl class="faq">
      <dt>A chat opened under the wrong account</dt>
      <dd>Check the chat's label — it shows the account and where it came from. If the tab was already open, close it and click “Open” again. For VS Code, “Set up VS Code” must be done. To check from inside the chat, run <code>/status</code>.</dd>
      <dt>The VS Code extension header shows a different email</dt>
      <dd>The extension checks the sign-in from your home folder, not the project's. <code>/status</code> shows the chat's real account.</dd>
      <dt>“Claude Code is not installed” / the terminal shows an error</dt>
      <dd>Click “Install Claude Code” in the banner at the top; once it's installed, CC Deck picks it up on its own.</dd>
      <dt>An account shows no usage limits</dt>
      <dd>Its sign-in hasn't been used for a while — open any chat under it, then click “⟳ refresh”.</dd>
      <dt>MCP servers ask me to sign in again under the second account</dt>
      <dd>MCP server sign-ins (Notion, Atlassian…) are stored separately for each account. Sign in once under that account: <code>/mcp</code> in a chat.</dd>
      <dt>Memory: “No access to the repository”</dt>
      <dd>For an HTTPS URL, a sign-in window appears during the check. For an SSH URL, this computer's key must be added to GitHub/GitLab.</dd>
      <dt>CC Deck updates</dt>
      <dd>They arrive on their own (at startup and every 6 hours). To check manually, click the version number at the top left.</dd>
    </dl>` },
];

function openGuide(sectionId) {
  let cur = GUIDE.find((g) => g.id === sectionId) ? sectionId : store.get("ccdeck-guide") || "start";
  if (!GUIDE.find((g) => g.id === cur)) cur = "start";
  const html = () => `
    <div class="guide">
      <nav class="g-nav" aria-label="Guide sections">
        <div class="g-title">Guide</div>
        ${GUIDE.map((g) => `<button class="g-tab ${g.id === cur ? "on" : ""}" data-g="${g.id}" aria-current="${g.id === cur}">${esc(g.title)}</button>`).join("")}
        <div class="g-ver muted small">CC Deck ${esc(st.version || "")}</div>
      </nav>
      <section class="g-body">
        <h3>${esc(GUIDE.find((g) => g.id === cur).title)}</h3>
        ${GUIDE.find((g) => g.id === cur).body()}
        <div class="buttons"><button data-x class="primary">Got it</button></div>
      </section>
    </div>`;
  const bind = (card, close) => {
    card.querySelector("[data-x]").onclick = close;
    card.querySelectorAll("[data-g]").forEach((b) => (b.onclick = () => {
      cur = b.dataset.g;
      store.set("ccdeck-guide", cur);
      card.innerHTML = html();
      bind(card, close);
      card.querySelector(`[data-g="${cur}"]`)?.focus();
      card.querySelector(".g-body").scrollTop = 0;
    }));
  };
  modal(html(), bind);
  $("#modal-card").classList.add("wide", "guide-card");
}
