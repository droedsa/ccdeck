/* Claude Code memory sync between computers (see src-tauri/src/memsync.rs).
   Uses shared helpers from app.js: $, esc, ago, toast, call, modal, choose, normPath, baseName, st. */

const mem = { status: null, busy: false };

async function loadMemory() {
  mem.status = await invoke("memory_status").catch(() => null);
}

const MEM_STATE = {
  synced: { icon: "✓", text: "synced", cls: "ok" },
  pending: { icon: "↑", text: "waiting to upload", cls: "" },
  conflict: { icon: "⚠", text: "conflict", cls: "warn" },
  off: { icon: "—", text: "not synced", cls: "muted" },
  "remote-only": { icon: "?", text: "in the repository, not matched", cls: "warn" },
};

/* ---------------------------------------------------------------- sidebar row */
function renderMemory() {
  const el = $("#memory-card");
  if (!el) return;
  const s = mem.status;
  if (!s) { el.innerHTML = ""; return; }
  if (!s.connected) {
    el.innerHTML = `<div class="svc-row" title="The same Claude memory on all your computers">
      <span class="svc-ic" aria-hidden="true">☁</span>
      <span class="svc-main"><b>Memory</b><span class="svc-sub">on all your computers</span></span>
      <button class="svc-btn" id="mem-connect">Connect</button></div>`;
    return;
  }
  const on = s.projects.filter((p) => p.enabled).length;
  const unmapped = s.projects.filter((p) => p.state === "remote-only").length;
  const busy = s.syncing || mem.busy;
  const when = busy ? "syncing…" : s.last_sync_ms ? ago(s.last_sync_ms) : "not synced yet";
  el.innerHTML = `<div class="svc-row" title="Sync project memory between computers">
      <span class="svc-ic ${s.last_error ? "warn" : s.conflicts.length ? "warn" : "ok"}" aria-hidden="true">${busy ? `<span class="spin">⟳</span>` : "☁"}</span>
      <span class="svc-main"><b>Memory</b><span class="svc-sub">${on} ${plural(on, "project", "projects")} · ${esc(when)}</span></span>
      <button class="icon-btn" id="mem-sync" title="Sync now" aria-label="Sync memory now" ${busy ? "disabled" : ""}>⟳</button>
      <button class="icon-btn" id="mem-open" title="Projects and sync settings" aria-label="Memory sync projects and settings">⚙</button></div>
    ${s.last_error && !busy ? `<div class="svc-note warn">${esc(s.last_error)}</div>` : ""}
    ${s.conflicts.length ? `<button class="mem-alert" id="mem-conflicts">⚠ ${s.conflicts.length} ${plural(s.conflicts.length, "conflict", "conflicts")} — resolve</button>` : ""}
    ${unmapped ? `<button class="mem-alert" id="mem-open2">${unmapped} ${plural(unmapped, "project", "projects")} from another computer — match</button>` : ""}`;
}

/** English plural: plural(2, "project", "projects") → "projects". */
function plural(n, one, many) {
  return n === 1 ? one : many;
}

/** Memory line for the project panel. */
function memoryBadge(path) {
  const s = mem.status;
  if (!s?.connected || !path) return "";
  const p = s.projects.find((x) => x.cwd && normPath(x.cwd) === normPath(path));
  if (!p) return `<span class="muted small" title="This project has no memory entries yet">Memory: no entries</span>`;
  const m = MEM_STATE[p.state] || MEM_STATE.pending;
  return `<button class="link mem-badge ${m.cls}" data-memopen title="Project memory sync">Memory: ${m.icon} ${m.text}</button>`;
}

document.addEventListener("click", async (e) => {
  const t = e.target;
  if (t.closest("#mem-connect")) connectWizard();
  else if (t.closest("#mem-sync")) syncNow(true);
  else if (t.closest("#mem-open, #mem-open2, [data-memopen]")) openMemory();
  else if (t.closest("#mem-conflicts")) openConflicts();
});

async function syncNow(manual) {
  mem.busy = true;
  renderMemory();
  await call("memory_sync").catch(() => {});
}

/* ---------------------------------------------------------------- background sync events */
listen?.("memory-status", async () => { mem.busy = true; renderMemory(); });
listen?.("memory-synced", async (ev) => {
  mem.busy = false;
  await loadMemory();
  renderMemory();
  renderProjectBar();
  refreshMemoryModal();
  const [r, manual] = ev.payload || [];
  if (!r) return;
  const got = r.pulled.length + r.merged.length;
  if (r.conflicts) toast(`Memory: ${r.conflicts} ${plural(r.conflicts, "conflict", "conflicts")} — an entry was changed on two computers. Open Project memory to choose.`, true);
  else if (manual || got) {
    toast(r.offline ? "Can't reach the repository — will sync when you're back online"
      : got ? `Memory updated: ${got} ${plural(got, "change", "changes")} from another computer`
      : r.pushed.length ? `Memory uploaded: ${r.pushed.length} ${plural(r.pushed.length, "file", "files")}`
      : "Memory is in sync, no changes");
  }
});
listen?.("memory-error", async (ev) => {
  mem.busy = false;
  await loadMemory();
  renderMemory();
  refreshMemoryModal();
  const [err, manual] = ev.payload || [];
  if (manual) toast(`Memory: ${err}`, true);
});

/* ---------------------------------------------------------------- "Project memory" window */
let memModalOpen = false;

function memoryModalHtml() {
  const s = mem.status;
  const rows = s.projects.map((p) => {
    const m = MEM_STATE[p.state] || MEM_STATE.pending;
    const remoteOnly = p.state === "remote-only";
    return `<li class="mem-row ${p.enabled ? "" : "off"}">
      ${remoteOnly
        ? `<span class="mem-check"></span>`
        : `<input type="checkbox" class="mem-check" data-memkey="${esc(p.key)}" data-temp="${p.temporary}" ${p.enabled ? "checked" : ""} aria-label="Sync ${esc(p.name)}">`}
      <span class="mem-name" title="${esc(p.cwd || p.folder || "")}">${esc(p.name)}<span class="muted small"> ${esc(p.key)}</span></span>
      <span class="mem-files muted small">${p.files ? `${p.files} ${plural(p.files, "file", "files")}` : ""}</span>
      <span class="mem-state ${m.cls}">${m.icon} ${m.text}</span>
      ${remoteOnly ? `<button data-memmap="${esc(p.key)}">Choose folder…</button>` : ""}
    </li>`;
  }).join("");
  return `<h3>Project memory</h3>
    <p>Claude memory entries from your project folders are synced through <b>${s.web_url ? `<a href="#" data-url="${esc(s.web_url)}">${esc(s.web_url.replace("https://", ""))}</a>` : esc(s.repo_url || "")}</b>.
       This computer: <b>${esc(s.host)}</b>. Sign-in tokens and chat history are never uploaded — only <code>memory/</code> folders.</p>
    <div class="mem-head">
      <label class="check"><input type="checkbox" id="mem-auto" ${s.auto ? "checked" : ""}> Automatically: on changes and every 5 minutes</label>
      <span class="spacer"></span>
      <button class="primary" id="mem-sync-now" ${s.syncing || mem.busy ? "disabled" : ""}>${s.syncing || mem.busy ? "Syncing…" : "Sync now"}</button>
    </div>
    <div class="mem-sub">${s.last_error ? `<span class="warn">${esc(s.last_error)}</span>` : s.last_sync_ms ? `Last synced ${esc(ago(s.last_sync_ms))}.` : ""}</div>
    ${s.conflicts.length ? `<button class="mem-alert" data-conflicts>⚠ ${s.conflicts.length} ${plural(s.conflicts.length, "conflict", "conflicts")} — resolve</button>` : ""}
    <ul class="mem-list">${rows || `<li class="muted">No projects with memory yet.</li>`}</ul>
    <p class="small">The Claude app's temporary folders aren't synced by default — tick them if you need them.</p>
    <div class="buttons">
      <button class="danger" data-disconnect style="margin-right:auto">Disconnect this computer</button>
      <button data-x class="primary">Done</button>
    </div>`;
}

async function openMemory() {
  await loadMemory();
  if (!mem.status?.connected) return connectWizard();
  memModalOpen = true;
  modal(memoryModalHtml(), bindMemoryModal, () => { memModalOpen = false; });
  $("#modal-card").classList.add("wide");
}

async function refreshMemoryModal() {
  if (!memModalOpen || $("#modal").hidden || !mem.status?.connected) return;
  const card = $("#modal-card");
  const scroll = card.querySelector(".mem-list")?.scrollTop || 0;
  card.innerHTML = memoryModalHtml();
  bindMemoryModal(card, () => { memModalOpen = false; $("#modal").hidden = true; });
  card.querySelector(".mem-list").scrollTop = scroll;
}

function bindMemoryModal(card, close) {
  card.querySelector("[data-x]").onclick = () => { memModalOpen = false; close(); };
  card.querySelector("#mem-sync-now").onclick = () => { syncNow(true); refreshMemoryModal(); };
  card.querySelector("#mem-auto").onchange = async (e) => { mem.status = await call("memory_set_auto", { auto: e.target.checked }); };
  card.querySelector("[data-conflicts]")?.addEventListener("click", () => { memModalOpen = false; openConflicts(); });
  card.querySelector("[data-url]")?.addEventListener("click", (e) => { e.preventDefault(); call("reveal", { path: e.target.dataset.url }); });
  card.querySelectorAll("[data-memkey]").forEach((cb) => {
    cb.onchange = async () => {
      mem.status = await call("memory_set_project", { key: cb.dataset.memkey, enabled: cb.checked, temporary: cb.dataset.temp === "true" });
      refreshMemoryModal();
      renderMemory();
    };
  });
  card.querySelectorAll("[data-memmap]").forEach((b) => {
    b.onclick = async () => {
      const path = await invoke("pick_folder", { start: null }).catch(() => null);
      if (!path) return;
      mem.status = await call("memory_map", { key: b.dataset.memmap, projectPath: path });
      toast(`“${b.dataset.memmap}” → ${path}. Fetching memory…`);
      refreshMemoryModal();
    };
  });
  card.querySelector("[data-disconnect]").onclick = async () => {
    memModalOpen = false;
    const ok = await choose("Turn off memory sync?",
      `<p>This computer will stop uploading and receiving memory. Memory entries in your projects and the repository stay as they are — you can reconnect at any time.</p>`,
      [{ label: "Cancel", value: false }, { label: "Disconnect", value: true, cls: "danger" }]);
    if (!ok) return;
    mem.status = await call("memory_disconnect");
    renderMemory();
  };
}

/* ---------------------------------------------------------------- conflicts */
async function openConflicts() {
  await loadMemory();
  const list = mem.status?.conflicts || [];
  if (!list.length) return toast("No conflicts");
  const c = list[0];
  const r = await new Promise((resolve) => {
    modal(`<h3>Entry changed on two computers</h3>
      <p><b>${esc(c.name)}</b> · <code>${esc(c.file)}</code>${list.length > 1 ? ` · ${list.length - 1} more` : ""}</p>
      <div class="diff">
        <div><div class="diff-head">This computer</div><pre>${esc(c.local_text)}</pre></div>
        <div><div class="diff-head">${esc(c.remote_host || "The other computer")}</div><pre>${esc(c.remote_text)}</pre></div>
      </div>
      <div class="buttons">
        <button data-c="" style="margin-right:auto">Later</button>
        <button data-c="remote">Take from ${esc(c.remote_host || "the other computer")}</button>
        <button data-c="local">Keep this one</button>
        <button data-c="both" class="primary">Keep both</button>
      </div>
      <p class="after">“Keep both” puts both versions into one entry so you can tidy it up later. The replaced version is saved to the CC Deck trash.</p>`,
      (card, close) => {
        card.querySelectorAll("[data-c]").forEach((b) => (b.onclick = () => { close(); resolve(b.dataset.c || null); }));
      }, () => resolve(null));
    $("#modal-card").classList.add("wide");
  });
  if (!r) return;
  await call("memory_resolve", { key: c.key, file: c.file, choice: r });
  toast("Done — uploading the chosen version");
  if (list.length > 1) setTimeout(openConflicts, 400);
}

/* ---------------------------------------------------------------- connect wizard */
const PROVIDERS = {
  github: { name: "GitHub", host: "github.com", cli: "gh", newUrl: "https://github.com/new?name=claude-memory&visibility=private&description=Claude+Code+memory" },
  gitlab: { name: "GitLab", host: "gitlab.com", cli: "glab", newUrl: "https://gitlab.com/projects/new#blank_project" },
  other: { name: "Other git", host: "", cli: null, newUrl: null },
};

async function connectWizard() {
  const w = { step: "tools", tools: null, provider: null, url: "", check: null, busy: false, name: "claude-memory" };
  const render = () => {
    const card = $("#modal-card");
    card.innerHTML = wizardHtml(w);
    bindWizard(card, w, render);
  };
  modal(`<h3>Memory sync</h3><p>Checking what's installed on this computer…</p>`, null);
  $("#modal-card").classList.add("wide");
  w.tools = await invoke("memory_tools").catch(() => ({ git: false }));
  w.step = w.tools.git ? "provider" : "nogit";
  render();
}

function wizardHtml(w) {
  const steps = `<ol class="wiz-steps"><li class="${w.step === "provider" ? "on" : ""}">Where to store</li><li class="${w.step === "repo" ? "on" : ""}">Repository</li><li class="${w.step === "check" ? "on" : ""}">Check</li></ol>`;
  const intro = `<p>Claude keeps memory in each project's folder on every computer. To make it the same everywhere, CC Deck keeps a copy in your <b>private</b> git repository and syncs it for you.</p>`;
  if (w.step === "nogit") {
    const mac = navigator.userAgent.includes("Mac");
    return `<h3>Git is required</h3>
      <p>Memory sync needs Git, and it isn't installed on this computer yet.</p>
      <p>${mac ? `Open Terminal and run <code>xcode-select --install</code>.`
        : `Install Git for Windows: <a href="#" data-url="https://git-scm.com/download/win">git-scm.com</a> (keep all the defaults), or run <code>winget install Git.Git</code> in a terminal.`}</p>
      <div class="buttons"><button data-x>Cancel</button><button class="primary" data-recheck>Check again</button></div>`;
  }
  if (w.step === "provider") {
    return `<h3>Memory sync</h3>${steps}${intro}
      <p><b>Where should it be stored?</b></p>
      <div class="wiz-choices">
        ${Object.entries(PROVIDERS).map(([id, p]) => `<button class="wiz-choice" data-provider="${id}">
          <b>${p.name}</b><span class="muted small">${id === "other" ? "your own server, Bitbucket, Gitea — by repository URL"
            : w.tools[p.cli] ? `signed in: ${esc(w.tools[p.cli])}` : "you'll need a " + p.name + " account"}</span></button>`).join("")}
      </div>
      <div class="buttons"><button data-x>Cancel</button></div>`;
  }
  const p = PROVIDERS[w.provider];
  if (w.step === "repo") {
    const login = p.cli && w.tools[p.cli];
    return `<h3>Memory repository</h3>${steps}
      ${login ? `<div class="wiz-box">
          <b>Create a new private repository</b>
          <p class="small">In the <b>${esc(login)}</b> ${p.name} account, using the installed <code>${p.cli}</code>. Make sure it's the right account (not your work one if this memory is personal).</p>
          <div class="wiz-row"><input type="text" id="wiz-name" value="${esc(w.name)}" aria-label="Repository name"><button class="primary" data-create ${w.busy ? "disabled" : ""}>${w.busy ? "Creating…" : "Create private"}</button></div>
        </div>` : p.newUrl ? `<div class="wiz-box">
          <b>Create an empty private repository</b>
          <p class="small">A ${p.name} page will open. Name it something like <code>claude-memory</code>, choose <b>Private</b>, don't add anything (no README), and click “Create”. Then copy the repository URL and paste it below.</p>
          <button data-url="${esc(p.newUrl)}">Open ${p.name} ↗</button>
        </div>` : ""}
      <div class="wiz-box">
        <b>${login || p.newUrl ? "Or use a repository I already have" : "Repository URL"}</b>
        <div class="wiz-row"><input type="text" id="wiz-url" placeholder="${p.host ? `https://${p.host}/you/claude-memory.git` : "https://… or git@…"}" value="${esc(w.url)}" aria-label="Repository URL">
          <button class="${login ? "" : "primary"}" data-checkurl ${w.busy ? "disabled" : ""}>Check</button></div>
        <p class="small">Use the URL from the “Code” / “Clone” button on the repository page. If ${p.name || "the service"} asks you to sign in, a sign-in window will open.</p>
      </div>
      <div class="buttons"><button data-back>Back</button><button data-x>Cancel</button></div>`;
  }
  if (w.step === "check") {
    const c = w.check || {};
    const priv = c.private === true ? `<li class="ok">✓ The repository is private</li>`
      : c.private === false ? `<li class="bad">✗ The repository is <b>public</b> — memory can't be uploaded there. Make it private in the repository settings or create a new one.</li>`
      : `<li class="warn">? Couldn't check whether it's private. <label class="check"><input type="checkbox" id="wiz-sure"> I'm sure this repository is private</label></li>`;
    const ok = c.reachable && c.private === true;
    return `<h3>Checking the repository</h3>${steps}
      <p><code>${esc(w.url)}</code></p>
      ${w.busy ? `<p><span class="spin">⟳</span> Checking… If a sign-in window appears, sign in.</p>` : `<ul class="wiz-checks">
        ${c.reachable ? `<li class="ok">✓ Access granted</li>` : `<li class="bad">✗ ${esc(c.error || "No access")}</li>`}
        ${priv}
        ${c.reachable ? (c.empty ? `<li class="ok">✓ The repository is empty — this is your first computer, so memory from all projects will be uploaded.</li>`
          : `<li class="ok">✓ The repository already has data — this computer will be connected and its memory fetched. Projects are matched automatically by their git repository URL.</li>`) : ""}
      </ul>`}
      <div class="buttons"><button data-back>Back</button><button data-x>Cancel</button>
        <button class="primary" data-connect ${!ok || w.busy ? "disabled" : ""}>Connect</button></div>`;
  }
  return "";
}

function bindWizard(card, w, rerender) {
  const q = (s) => card.querySelector(s);
  card.querySelectorAll("[data-x]").forEach((b) => (b.onclick = () => closeModalByUser()));
  card.querySelectorAll("[data-url]").forEach((b) => (b.onclick = (e) => { e.preventDefault(); call("reveal", { path: b.dataset.url }); }));
  q("[data-recheck]")?.addEventListener("click", async () => {
    w.tools = await invoke("memory_tools").catch(() => ({ git: false }));
    w.step = w.tools.git ? "provider" : "nogit";
    rerender();
  });
  card.querySelectorAll("[data-provider]").forEach((b) => (b.onclick = () => { w.provider = b.dataset.provider; w.step = "repo"; rerender(); }));
  q("[data-back]")?.addEventListener("click", () => { w.step = w.step === "check" ? "repo" : "provider"; w.check = null; rerender(); });
  const check = async () => {
    w.step = "check"; w.busy = true; rerender();
    w.check = await invoke("memory_check", { url: w.url }).catch((e) => ({ reachable: false, error: String(e) }));
    w.busy = false; rerender();
  };
  q("[data-create]")?.addEventListener("click", async () => {
    w.name = (q("#wiz-name").value || "claude-memory").trim();
    w.busy = true; rerender();
    try {
      w.url = await invoke("memory_create_repo", { tool: PROVIDERS[w.provider].cli, name: w.name });
      toast(`Created private repository ${w.name}`);
      w.busy = false;
      await check();
    } catch (e) {
      w.busy = false; rerender();
      toast(String(e), true);
    }
  });
  q("[data-checkurl]")?.addEventListener("click", () => {
    w.url = q("#wiz-url").value.trim();
    if (!w.url) return toast("Paste the repository URL", true);
    check();
  });
  q("#wiz-url")?.addEventListener("keydown", (e) => { if (e.key === "Enter") q("[data-checkurl]").click(); });
  q("#wiz-sure")?.addEventListener("change", (e) => { q("[data-connect]").disabled = !(e.target.checked && w.check?.reachable); });
  q("[data-connect]")?.addEventListener("click", async () => {
    w.busy = true; rerender();
    try {
      mem.status = await invoke("memory_connect", { url: w.url });
      closeModalByUser();
      renderMemory();
      toast("Memory sync is connected — the first sync is already running");
      setTimeout(openMemory, 300);
    } catch (e) {
      w.busy = false; rerender();
      toast(String(e), true);
    }
  });
}

/* ---------------------------------------------------------------- startup */
window.addEventListener("focus", async () => { await loadMemory(); renderMemory(); });
setInterval(async () => { await loadMemory(); renderMemory(); }, 30000);
loadMemory().then(() => { renderMemory(); renderProjectBar(); });
