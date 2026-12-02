/* Синхронизация памяти Claude Code между компьютерами (см. src-tauri/src/memsync.rs).
   Использует общие функции из app.js: $, esc, ago, toast, call, modal, choose, normPath, baseName, st. */

const mem = { status: null, busy: false };

async function loadMemory() {
  mem.status = await invoke("memory_status").catch(() => null);
}

const MEM_STATE = {
  synced: { icon: "✓", text: "синхронизирована", cls: "ok" },
  pending: { icon: "↑", text: "ждёт отправки", cls: "" },
  conflict: { icon: "⚠", text: "конфликт", cls: "warn" },
  off: { icon: "—", text: "не синхронизируется", cls: "muted" },
  "remote-only": { icon: "?", text: "есть в репозитории, не сопоставлена", cls: "warn" },
};

/* ---------------------------------------------------------------- карточка в боковой панели */
function renderMemory() {
  const el = $("#memory-card");
  if (!el) return;
  const s = mem.status;
  if (!s) { el.innerHTML = ""; return; }
  if (!s.connected) {
    el.innerHTML = `<div class="svc-row" title="Одна и та же память Claude на всех ваших компьютерах">
      <span class="svc-ic" aria-hidden="true">☁</span>
      <span class="svc-main"><b>Память</b><span class="svc-sub">на всех компьютерах</span></span>
      <button class="svc-btn" id="mem-connect">Подключить</button></div>`;
    return;
  }
  const on = s.projects.filter((p) => p.enabled).length;
  const unmapped = s.projects.filter((p) => p.state === "remote-only").length;
  const busy = s.syncing || mem.busy;
  const when = busy ? "синхронизирую…" : s.last_sync_ms ? ago(s.last_sync_ms) : "ещё не было";
  el.innerHTML = `<div class="svc-row" title="Синхронизация памяти проектов между компьютерами">
      <span class="svc-ic ${s.last_error ? "warn" : s.conflicts.length ? "warn" : "ok"}" aria-hidden="true">${busy ? `<span class="spin">⟳</span>` : "☁"}</span>
      <span class="svc-main"><b>Память</b><span class="svc-sub">${on} ${plural(on, "проект", "проекта", "проектов")} · ${esc(when)}</span></span>
      <button class="icon-btn" id="mem-sync" title="Синхронизировать сейчас" aria-label="Синхронизировать память сейчас" ${busy ? "disabled" : ""}>⟳</button>
      <button class="icon-btn" id="mem-open" title="Проекты и настройки синхронизации" aria-label="Проекты и настройки синхронизации памяти">⚙</button></div>
    ${s.last_error && !busy ? `<div class="svc-note warn">${esc(s.last_error)}</div>` : ""}
    ${s.conflicts.length ? `<button class="mem-alert" id="mem-conflicts">⚠ ${s.conflicts.length} ${plural(s.conflicts.length, "конфликт", "конфликта", "конфликтов")} — разобрать</button>` : ""}
    ${unmapped ? `<button class="mem-alert" id="mem-open2">${unmapped} ${plural(unmapped, "проект", "проекта", "проектов")} с другого компьютера — сопоставить</button>` : ""}`;
}

function plural(n, one, few, many) {
  const m10 = n % 10, m100 = n % 100;
  if (m10 === 1 && m100 !== 11) return one;
  if (m10 >= 2 && m10 <= 4 && (m100 < 10 || m100 >= 20)) return few;
  return many;
}

/** Строка о памяти для панели проекта. */
function memoryBadge(path) {
  const s = mem.status;
  if (!s?.connected || !path) return "";
  const p = s.projects.find((x) => x.cwd && normPath(x.cwd) === normPath(path));
  if (!p) return `<span class="muted small" title="У проекта пока нет записей памяти">Память: нет записей</span>`;
  const m = MEM_STATE[p.state] || MEM_STATE.pending;
  return `<button class="link mem-badge ${m.cls}" data-memopen title="Синхронизация памяти проекта">Память: ${m.icon} ${m.text}</button>`;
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

/* ---------------------------------------------------------------- события фоновой синхронизации */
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
  if (r.conflicts) toast(`Память: ${r.conflicts} ${plural(r.conflicts, "конфликт", "конфликта", "конфликтов")} — запись изменена на двух компьютерах. Откройте «Память проектов», чтобы выбрать.`, true);
  else if (manual || got) {
    toast(r.offline ? "Нет связи с репозиторием — синхронизируем, когда появится сеть"
      : got ? `Память обновлена: пришло ${got} ${plural(got, "изменение", "изменения", "изменений")} с другого компьютера`
      : r.pushed.length ? `Память отправлена: ${r.pushed.length} ${plural(r.pushed.length, "файл", "файла", "файлов")}`
      : "Память синхронизирована, изменений нет");
  }
});
listen?.("memory-error", async (ev) => {
  mem.busy = false;
  await loadMemory();
  renderMemory();
  refreshMemoryModal();
  const [err, manual] = ev.payload || [];
  if (manual) toast(`Память: ${err}`, true);
});

/* ---------------------------------------------------------------- окно «Память проектов» */
let memModalOpen = false;

function memoryModalHtml() {
  const s = mem.status;
  const rows = s.projects.map((p) => {
    const m = MEM_STATE[p.state] || MEM_STATE.pending;
    const remoteOnly = p.state === "remote-only";
    return `<li class="mem-row ${p.enabled ? "" : "off"}">
      ${remoteOnly
        ? `<span class="mem-check"></span>`
        : `<input type="checkbox" class="mem-check" data-memkey="${esc(p.key)}" data-temp="${p.temporary}" ${p.enabled ? "checked" : ""} aria-label="Синхронизировать ${esc(p.name)}">`}
      <span class="mem-name" title="${esc(p.cwd || p.folder || "")}">${esc(p.name)}<span class="muted small"> ${esc(p.key)}</span></span>
      <span class="mem-files muted small">${p.files ? `${p.files} ${plural(p.files, "файл", "файла", "файлов")}` : ""}</span>
      <span class="mem-state ${m.cls}">${m.icon} ${m.text}</span>
      ${remoteOnly ? `<button data-memmap="${esc(p.key)}">Указать папку…</button>` : ""}
    </li>`;
  }).join("");
  return `<h3>Память проектов</h3>
    <p>Записи памяти Claude из папок проектов синхронизируются через <b>${s.web_url ? `<a href="#" data-url="${esc(s.web_url)}">${esc(s.web_url.replace("https://", ""))}</a>` : esc(s.repo_url || "")}</b>.
       Этот компьютер: <b>${esc(s.host)}</b>. Токены входа и история чатов не отправляются — только папки <code>memory/</code>.</p>
    <div class="mem-head">
      <label class="check"><input type="checkbox" id="mem-auto" ${s.auto ? "checked" : ""}> Автоматически: при изменениях и раз в 5 минут</label>
      <span class="spacer"></span>
      <button class="primary" id="mem-sync-now" ${s.syncing || mem.busy ? "disabled" : ""}>${s.syncing || mem.busy ? "Синхронизирую…" : "Синхронизировать сейчас"}</button>
    </div>
    <div class="mem-sub">${s.last_error ? `<span class="warn">${esc(s.last_error)}</span>` : s.last_sync_ms ? `Последняя синхронизация ${esc(ago(s.last_sync_ms))}.` : ""}</div>
    ${s.conflicts.length ? `<button class="mem-alert" data-conflicts>⚠ ${s.conflicts.length} ${plural(s.conflicts.length, "конфликт", "конфликта", "конфликтов")} — разобрать</button>` : ""}
    <ul class="mem-list">${rows || `<li class="muted">Пока нет проектов с памятью.</li>`}</ul>
    <p class="small">Временные папки приложения Claude по умолчанию не синхронизируются — включите галочкой, если нужно.</p>
    <div class="buttons">
      <button class="danger" data-disconnect style="margin-right:auto">Отключить на этом компьютере</button>
      <button data-x class="primary">Готово</button>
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
      toast(`«${b.dataset.memmap}» → ${path}. Забираю память…`);
      refreshMemoryModal();
    };
  });
  card.querySelector("[data-disconnect]").onclick = async () => {
    memModalOpen = false;
    const ok = await choose("Отключить синхронизацию памяти?",
      `<p>Этот компьютер перестанет отправлять и получать память. Записи памяти в проектах и репозиторий останутся как есть — подключиться снова можно в любой момент.</p>`,
      [{ label: "Отмена", value: false }, { label: "Отключить", value: true, cls: "danger" }]);
    if (!ok) return;
    mem.status = await call("memory_disconnect");
    renderMemory();
  };
}

/* ---------------------------------------------------------------- конфликты */
async function openConflicts() {
  await loadMemory();
  const list = mem.status?.conflicts || [];
  if (!list.length) return toast("Конфликтов нет");
  const c = list[0];
  const r = await new Promise((resolve) => {
    modal(`<h3>Запись изменена на двух компьютерах</h3>
      <p><b>${esc(c.name)}</b> · <code>${esc(c.file)}</code>${list.length > 1 ? ` · ещё ${list.length - 1}` : ""}</p>
      <div class="diff">
        <div><div class="diff-head">Этот компьютер</div><pre>${esc(c.local_text)}</pre></div>
        <div><div class="diff-head">${esc(c.remote_host || "Другой компьютер")}</div><pre>${esc(c.remote_text)}</pre></div>
      </div>
      <div class="buttons">
        <button data-c="" style="margin-right:auto">Позже</button>
        <button data-c="remote">Взять с ${esc(c.remote_host || "другого компьютера")}</button>
        <button data-c="local">Оставить эту</button>
        <button data-c="both" class="primary">Оставить обе</button>
      </div>
      <p class="after">«Оставить обе» — обе версии окажутся в одной записи, потом её можно поправить. Заменённая версия сохраняется в корзине CC Deck.</p>`,
      (card, close) => {
        card.querySelectorAll("[data-c]").forEach((b) => (b.onclick = () => { close(); resolve(b.dataset.c || null); }));
      }, () => resolve(null));
    $("#modal-card").classList.add("wide");
  });
  if (!r) return;
  await call("memory_resolve", { key: c.key, file: c.file, choice: r });
  toast("Готово — отправляю выбранную версию");
  if (list.length > 1) setTimeout(openConflicts, 400);
}

/* ---------------------------------------------------------------- мастер подключения */
const PROVIDERS = {
  github: { name: "GitHub", host: "github.com", cli: "gh", newUrl: "https://github.com/new?name=claude-memory&visibility=private&description=%D0%9F%D0%B0%D0%BC%D1%8F%D1%82%D1%8C+Claude+Code" },
  gitlab: { name: "GitLab", host: "gitlab.com", cli: "glab", newUrl: "https://gitlab.com/projects/new#blank_project" },
  other: { name: "Другой git", host: "", cli: null, newUrl: null },
};

async function connectWizard() {
  const w = { step: "tools", tools: null, provider: null, url: "", check: null, busy: false, name: "claude-memory" };
  const render = () => {
    const card = $("#modal-card");
    card.innerHTML = wizardHtml(w);
    bindWizard(card, w, render);
  };
  modal(`<h3>Синхронизация памяти</h3><p>Проверяю, что есть на этом компьютере…</p>`, null);
  $("#modal-card").classList.add("wide");
  w.tools = await invoke("memory_tools").catch(() => ({ git: false }));
  w.step = w.tools.git ? "provider" : "nogit";
  render();
}

function wizardHtml(w) {
  const steps = `<ol class="wiz-steps"><li class="${w.step === "provider" ? "on" : ""}">Где хранить</li><li class="${w.step === "repo" ? "on" : ""}">Репозиторий</li><li class="${w.step === "check" ? "on" : ""}">Проверка</li></ol>`;
  const intro = `<p>Память Claude хранится в папках проектов на каждом компьютере. Чтобы она была одинаковой везде, CC Deck держит её копию в вашем <b>приватном</b> git-репозитории и синхронизирует сам.</p>`;
  if (w.step === "nogit") {
    const mac = navigator.userAgent.includes("Mac");
    return `<h3>Нужен Git</h3>
      <p>Для синхронизации памяти нужен Git — его пока нет на этом компьютере.</p>
      <p>${mac ? `Откройте Терминал и выполните <code>xcode-select --install</code>.`
        : `Установите Git для Windows: <a href="#" data-url="https://git-scm.com/download/win">git-scm.com</a> (все пункты по умолчанию) или в терминале <code>winget install Git.Git</code>.`}</p>
      <div class="buttons"><button data-x>Отмена</button><button class="primary" data-recheck>Проверить снова</button></div>`;
  }
  if (w.step === "provider") {
    return `<h3>Синхронизация памяти</h3>${steps}${intro}
      <p><b>Где хранить?</b></p>
      <div class="wiz-choices">
        ${Object.entries(PROVIDERS).map(([id, p]) => `<button class="wiz-choice" data-provider="${id}">
          <b>${p.name}</b><span class="muted small">${id === "other" ? "свой сервер, Bitbucket, Gitea — по адресу репозитория"
            : w.tools[p.cli] ? `вход выполнен: ${esc(w.tools[p.cli])}` : "понадобится аккаунт " + p.name}</span></button>`).join("")}
      </div>
      <div class="buttons"><button data-x>Отмена</button></div>`;
  }
  const p = PROVIDERS[w.provider];
  if (w.step === "repo") {
    const login = p.cli && w.tools[p.cli];
    return `<h3>Репозиторий для памяти</h3>${steps}
      ${login ? `<div class="wiz-box">
          <b>Создать новый приватный репозиторий</b>
          <p class="small">В аккаунте <b>${esc(login)}</b> ${p.name} — через установленный <code>${p.cli}</code>. Проверьте, что это нужный аккаунт (не рабочий, если память личная).</p>
          <div class="wiz-row"><input type="text" id="wiz-name" value="${esc(w.name)}" aria-label="Имя репозитория"><button class="primary" data-create ${w.busy ? "disabled" : ""}>${w.busy ? "Создаю…" : "Создать приватный"}</button></div>
        </div>` : p.newUrl ? `<div class="wiz-box">
          <b>Создайте пустой приватный репозиторий</b>
          <p class="small">Откроется страница ${p.name}. Назовите его, например, <code>claude-memory</code>, выберите <b>Private</b>, ничего не добавляйте (без README) и нажмите «Create». Потом скопируйте адрес репозитория и вставьте ниже.</p>
          <button data-url="${esc(p.newUrl)}">Открыть ${p.name} ↗</button>
        </div>` : ""}
      <div class="wiz-box">
        <b>${login || p.newUrl ? "Или у меня уже есть репозиторий" : "Адрес репозитория"}</b>
        <div class="wiz-row"><input type="text" id="wiz-url" placeholder="${p.host ? `https://${p.host}/имя/claude-memory.git` : "https://… или git@…"}" value="${esc(w.url)}" aria-label="Адрес репозитория">
          <button class="${login ? "" : "primary"}" data-checkurl ${w.busy ? "disabled" : ""}>Проверить</button></div>
        <p class="small">Подойдёт адрес из кнопки «Code» / «Clone» на странице репозитория. Если ${p.name || "сервис"} попросит войти — откроется окно входа.</p>
      </div>
      <div class="buttons"><button data-back>Назад</button><button data-x>Отмена</button></div>`;
  }
  if (w.step === "check") {
    const c = w.check || {};
    const priv = c.private === true ? `<li class="ok">✓ Репозиторий приватный</li>`
      : c.private === false ? `<li class="bad">✗ Репозиторий <b>публичный</b> — память туда отправлять нельзя. Сделайте его приватным в настройках репозитория или создайте новый.</li>`
      : `<li class="warn">? Не удалось проверить, приватный ли он. <label class="check"><input type="checkbox" id="wiz-sure"> Я уверен, что репозиторий приватный</label></li>`;
    const ok = c.reachable && c.private === true;
    return `<h3>Проверка репозитория</h3>${steps}
      <p><code>${esc(w.url)}</code></p>
      ${w.busy ? `<p><span class="spin">⟳</span> Проверяю… Если появится окно входа — войдите.</p>` : `<ul class="wiz-checks">
        ${c.reachable ? `<li class="ok">✓ Доступ есть</li>` : `<li class="bad">✗ ${esc(c.error || "Нет доступа")}</li>`}
        ${priv}
        ${c.reachable ? (c.empty ? `<li class="ok">✓ Репозиторий пустой — это первый компьютер: отправим память всех проектов.</li>`
          : `<li class="ok">✓ В репозитории уже есть данные — подключим этот компьютер и заберём память. Проекты сопоставим автоматически по адресу их git-репозитория.</li>`) : ""}
      </ul>`}
      <div class="buttons"><button data-back>Назад</button><button data-x>Отмена</button>
        <button class="primary" data-connect ${!ok || w.busy ? "disabled" : ""}>Подключить</button></div>`;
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
      toast(`Создан приватный репозиторий ${w.name}`);
      w.busy = false;
      await check();
    } catch (e) {
      w.busy = false; rerender();
      toast(String(e), true);
    }
  });
  q("[data-checkurl]")?.addEventListener("click", () => {
    w.url = q("#wiz-url").value.trim();
    if (!w.url) return toast("Вставьте адрес репозитория", true);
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
      toast("Синхронизация памяти подключена — первая синхронизация уже идёт");
      setTimeout(openMemory, 300);
    } catch (e) {
      w.busy = false; rerender();
      toast(String(e), true);
    }
  });
}

/* ---------------------------------------------------------------- запуск */
window.addEventListener("focus", async () => { await loadMemory(); renderMemory(); });
setInterval(async () => { await loadMemory(); renderMemory(); }, 30000);
loadMemory().then(() => { renderMemory(); renderProjectBar(); });
