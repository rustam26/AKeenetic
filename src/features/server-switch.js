import { t } from "../locale.js";
// Функция «Смена сервера»: переводит подключение AmneziaWG на роутере на новый сервер.
import { size, handshake } from "../traffic.js";
import { icons, note, esc } from "../icons.js";

const HELP = () => `
<ol class="guide">
  <li><b>${t("exportYourProfileFromAmneziavpn")}</b>
    <p><span class="path">${t("shareAmneziawgOriginalAmneziawgFormat")}</span>${t("andSaveTheConfFile")}</p></li>
  <li><b>${t("importNewerProfilesIntoThe")}</b>
    <p>${t("forProfilesContainingS3S4")}
      <span class="path">${t("internetOtherConnectionsWireguardUpload")}</span>${t("inTheRouterInterfaceAkeenetic")}</p></li>
  <li><b>${t("reviewAndApply")}</b>
    <p>${t("reviewTheChangesAndChoose")}</p></li>
  <li><b>${t("ifSomethingGoesWrong")}</b>
    <p>${t("theFinalCommandSavesThe")}</p></li>
</ol>`;

const TEMPLATE = () => `
<section class="step" data-step="1">
  <div class="step-head"><span class="step-num">1</span><div class="step-text"><span class="step-title">${t("connection")}</span><span class="step-sum"></span></div><button type="button" class="link" data-edit="1">${t("edit")}</button></div>
  <div class="step-body">
    <label for="ss-iface">${t("whichConnectionShouldUseThe")}</label>
    <select id="ss-iface" data-r="iface"></select>
    <p class="hint" style="margin:8px 0 0">${t("theExistingConnectionKeepsIts")}</p>
    <div class="row"><button type="button" data-r="next1">${t("next")}</button></div>
  </div>
</section>

<section class="step" data-step="2">
  <div class="step-head"><span class="step-num">2</span><div class="step-text"><span class="step-title">${t("profile")}</span><span class="step-sum"></span></div><button type="button" class="link" data-edit="2">${t("edit")}</button></div>
  <div class="step-body">
    <div class="drop" data-r="drop" tabindex="0" role="button">
      ${icons.file}
      <strong data-r="dropTitle">${t("dropAConfFileHere")}</strong>
      <span class="hint" data-r="dropHint">${t("orClickToBrowseIn")}</span>
      <input type="file" class="hidden" data-r="file" accept=".conf,.vpn,.txt">
    </div>
    <div class="or">${t("orPasteYourConfigurationOr")}</div>
    <textarea data-r="conf" placeholder="[Interface]&#10;PrivateKey = …" autocapitalize="off" autocorrect="off" spellcheck="false"></textarea>

    <div class="note warn" data-r="appFmt">${icons.warn}<div>
      ${t("keyRecognizedSaveItAs")}
      <div class="row"><button type="button" class="secondary" data-r="saveConf">${t("saveConfForKeenetic")}</button></div>
    </div></div>
    <div class="note" data-r="oldFw"></div>

    <div class="hidden" data-r="srcBox" style="margin-top:14px">
      <label for="ss-source">${t("newAmneziawgProfileCopyObfuscation")}</label>
      <select id="ss-source" data-r="source"></select>
      <p class="hint" style="margin:6px 0 0">${t("chooseTheConnectionImportedFrom")}</p>
      <div class="note warn" data-r="srcNone">${icons.warn}<div>
        ${t("noOtherWireguardConnectionFound")}
        <div class="row"><button type="button" class="secondary" data-r="reload">${icons.refresh}${t("refreshList")}</button></div>
      </div></div>
    </div>

    <div class="row dock"><button type="button" data-r="planBtn">${t("previewChanges")}</button></div>
    <div class="note" data-r="m2"></div>
  </div>
</section>

<section class="step" data-step="3">
  <div class="step-head"><span class="step-num">3</span><div class="step-text"><span class="step-title">${t("review")}</span><span class="step-sum"></span></div></div>
  <div class="step-body">
    <h3 data-r="target"></h3>
    <table>
      <thead><tr><th>${t("setting")}</th><th>${t("current")}</th><th>${t("after")}</th></tr></thead>
      <tbody data-r="rows"></tbody>
    </table>
    <div class="note" data-r="dns"></div>
    <details><summary>${t("routerCommands")}</summary><div class="cmds" data-r="cmds"></div></details>
    <div class="row dock">
      <button type="button" class="big" data-r="apply">${t("switchServer")}</button>
      <span class="hint">${t("switchBackup")}</span>
    </div>
  </div>
</section>

<section class="step" data-step="4">
  <div class="step-head"><span class="step-num">4</span><div class="step-text"><span class="step-title">${t("apply")}</span><span class="step-sum"></span></div></div>
  <div class="step-body">
    <h3 data-r="stage" role="status"></h3>
    <progress data-r="progress" aria-label="${t("serverTitle")}"></progress>
    <details data-r="journal"><summary>${t("technicalLog")}</summary><ul class="steps" data-r="steps"></ul></details>
    <div class="note" data-r="m4"></div>
    <div class="status hidden" data-r="status"><div class="dot"></div><div><b data-r="stTitle"></b><span data-r="stText"></span></div></div>
    <div class="row hidden" data-r="after">
      <button type="button" class="hidden" data-r="replan">${icons.refresh}${t("recalculate")}</button>
      <button type="button" class="secondary hidden" data-r="again">${t("switchAgain")}</button>
    </div>
  </div>
</section>`;

function mount(root, ctx, draft) {
  root.className = "wizard";
  root.innerHTML = TEMPLATE();
  const r = name => root.querySelector(`[data-r="${name}"]`);
  const steps = [...root.querySelectorAll(".step")];

  const st = {
    current: 1,
    sum: {},             // итоги свёрнутых шагов
    fileName: "",
    newAwg: false,
    plan: null,
    applying: false,
    failed: false,
    finished: false,
  };
  let disposed = false, runToken = 0, detectTimer = null;

  // ---------- отрисовка шагов ----------
  function render() {
    for (const el of steps) {
      const n = Number(el.dataset.step);
      el.classList.toggle("open", n === st.current);
      el.classList.toggle("done", n < st.current || (n === 4 && st.finished));
      el.classList.toggle("todo", n > st.current);
      el.classList.toggle("err", n === 4 && st.failed);
      el.querySelector(".step-sum").textContent = n === st.current && n !== 4 ? "" : (st.sum[n] || "");
      el.querySelector(".step-num").textContent = (n < st.current || (n === 4 && st.finished)) ? "✓" : (n === 4 && st.failed ? "!" : n);
      const edit = el.querySelector("[data-edit]");
      if (edit) edit.classList.toggle("hidden", !(n < st.current) || st.applying || st.finished);
    }
  }

  function goTo(n) {
    st.current = n;
    if (n <= 2) st.plan = null;
    render();
    root.closest(".main").scrollTop = 0;
  }
  for (const b of root.querySelectorAll("[data-edit]")) b.onclick = () => goTo(Number(b.dataset.edit));

  // ---------- шаг 1: подключение ----------
  function fillIfaces() {
    const list = ctx.router.interfaces, prev = r("iface").value;
    r("iface").innerHTML = list.map(i =>
      `<option value="${esc(i.name)}">${esc(i.description || i.name)} · ${esc(i.name)}${i.endpoint ? " · " + esc(i.endpoint) : ""}</option>`).join("");
    const keep = list.find(i => i.name === (prev || ctx.selected));
    if (keep) r("iface").value = keep.name;
    fillSources();
  }
  function fillSources() {
    const target = r("iface").value, prev = r("source").value;
    const others = ctx.router.interfaces.filter(i => i.name !== target);
    r("source").innerHTML = others.map(i => `<option value="${esc(i.name)}">${esc(i.description || i.name)} · ${esc(i.name)}</option>`).join("");
    const pick = others.find(i => i.name === prev) || others.find(i => (i.asc || "").trim().split(/\s+/).length > 9);
    if (pick) r("source").value = pick.name;
    r("srcNone").classList.toggle("show", others.length === 0);
    r("source").classList.toggle("hidden", others.length === 0);
  }
  const ifaceLabel = () => r("iface").selectedOptions[0]?.textContent.split(" · ").slice(0, 2).join(" · ") || "";

  r("iface").onchange = () => { ctx.select(r("iface").value); fillSources(); };
  r("next1").onclick = () => { st.sum[1] = ifaceLabel(); goTo(2); r("conf").focus(); };

  // ---------- шаг 2: конфиг ----------
  async function detect() {
    const text = r("conf").value;
    let d = { ok: false, newAwg: false, fromApp: false };
    if (text.trim()) { try { d = await ctx.api("detect", { conf: text }); } catch { /* покажется при «Показать изменения» */ } }
    if (disposed || text !== r("conf").value) return;
    const showSource = d.newAwg && !st.newAwg;
    st.newAwg = d.newAwg;
    const v = ctx.router.version;
    r("srcBox").classList.toggle("hidden", !st.newAwg);
    r("appFmt").classList.toggle("show", d.fromApp && d.ok);
    note(r("oldFw"), st.newAwg && v && !v.awg2
      ? t("thisAmneziawgProfileUsesS3", v.title || v.release)
      : (d.fromApp && !d.ok ? d.error : ""), "err");
    if (showSource || r("oldFw").textContent) {
      const target = r("oldFw").textContent ? r("oldFw") : r("srcBox");
      target.scrollIntoView({ block: "center" });
    }
  }

  function setFile(name) {
    st.fileName = name;
    r("drop").classList.toggle("has", !!name);
    r("dropTitle").textContent = name ? "✓ " + name : t("dropAConfFileHere");
    r("dropHint").textContent = name ? t("chooseADifferentFileIf")
      : t("orClickToBrowseIn");
  }
  function readFile(f) {
    f.text().then(t => { if (disposed) return; r("conf").value = t; setFile(f.name); note(r("m2")); detect(); });
  }
  const drop = r("drop");
  drop.onclick = () => r("file").click();
  drop.onkeydown = e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); r("file").click(); } };
  drop.ondragover = e => { e.preventDefault(); drop.classList.add("over"); };
  drop.ondragleave = () => drop.classList.remove("over");
  drop.ondrop = e => { e.preventDefault(); drop.classList.remove("over"); if (e.dataTransfer.files[0]) readFile(e.dataTransfer.files[0]); };
  r("file").onchange = e => { if (e.target.files[0]) readFile(e.target.files[0]); e.target.value = ""; };
  r("conf").oninput = () => { setFile(""); note(r("m2")); clearTimeout(detectTimer); detectTimer = setTimeout(detect, 400); };

  r("saveConf").onclick = async () => {
    try {
      await ctx.task(r("saveConf"), t("saving"), async () => {
        const path = await window.__TAURI__.dialog.save({ defaultPath: "amnezia.conf", filters: [{ name: t("amneziawgProfile"), extensions: ["conf"] }] });
        if (!path) return;
        await ctx.api("save_conf", { conf: r("conf").value, path });
        note(r("m2"), t("savedTo0InKeenetic", path), "ok");
      });
    } catch (e) { note(r("m2"), e.message, "err"); }
  };

  r("reload").onclick = async () => {
    try {
      await ctx.task(r("reload"), t("refreshing"), () => ctx.reloadRouter());
      if (!disposed) { fillIfaces(); note(r("m2")); }
    } catch (e) { note(r("m2"), e.message, "err"); }
  };

  /** Считает изменения; при успехе открывает шаг 3. Ошибка — в msgEl. */
  async function makePlan(btn, msgEl) {
    note(msgEl);
    try {
      const plan = await ctx.task(btn, t("calculating"), () =>
        ctx.api("plan", { conf: r("conf").value, interface: r("iface").value, source: st.newAwg ? r("source").value : "" }));
      if (disposed) return;
      st.plan = plan;
      r("rows").innerHTML = plan.rows.map(x =>
        `<tr class="${x.changed ? "changed" : "same"}"><td>${esc(x.label)}</td><td class="mono old">${esc(x.old)}</td><td class="mono new">${esc(x.new)}</td></tr>`).join("");
      r("cmds").textContent = plan.commands.join("\n");
      note(r("dns"), plan.dns ? t("dnsSettingsWillStayUnchanged", plan.dns) : "", "warn");
      const server = plan.rows[0]?.new;
      st.sum[1] = ifaceLabel();
      r("target").textContent = st.sum[1];
      st.sum[2] = [st.fileName || t("pastedProfile"), server && server !== "—" ? t("server") + server : ""].filter(Boolean).join(" · ");
      st.failed = false;
      r("after").classList.add("hidden");
      goTo(3);
    } catch (e) {
      if (!disposed) {
        note(msgEl, e.message, "err");
        msgEl.scrollIntoView({ block: "nearest" });
      }
    }
  }
  r("planBtn").onclick = () => makePlan(r("planBtn"), r("m2"));

  // ---------- шаг 3–4: применение ----------
  r("apply").onclick = async () => {
    const plan = st.plan;
    if (!plan || st.applying) return;
    const token = ++runToken;
    st.applying = true; st.failed = false; st.finished = false;
    ctx.setBusy(true);
    st.sum[3] = t("commands0", plan.commands.length);
    note(r("m4")); r("status").classList.add("hidden");
    r("after").classList.add("hidden"); r("replan").classList.add("hidden"); r("again").classList.add("hidden");
    r("steps").innerHTML = plan.commands.map(c => `<li><span class="ic">○</span><span>${esc(c)}</span></li>`).join("");
    const items = [...r("steps").children];
    r("journal").open = false;
    r("progress").max = items.length;
    r("progress").value = 0;
    goTo(4);
    let backup = "";
    for (let i = 0; i < items.length; i++) {
      if (disposed) return;
      st.sum[4] = t("command0Of1", i + 1, items.length); render();
      r("stage").textContent = i === items.length - 1 ? t("savingSettings") : t("switchingServers");
      items[i].className = "run"; items[i].firstChild.textContent = "◐";
      try {
        const res = await ctx.api("step", { planId: plan.planId, index: i });
        if (res.backup) { backup = res.backup; note(r("m4"), t("settingsBackedUpTo") + backup, "ok"); }
        if (!res.ok) throw new Error(res.errors.join("; "));
        r("progress").value = i + 1;
        items[i].className = "ok"; items[i].firstChild.textContent = "✓";
      } catch (e) {
        if (disposed) return;
        r("stage").textContent = t("serverSwitchInterrupted");
        items[i].className = "err"; items[i].firstChild.textContent = "✕";
        // Часть команд уже выполнена — старый план повторять нельзя, только пересчитать.
        st.plan = null; st.applying = false; st.failed = true;
        st.sum[3] = t("outOfDateRecalculateChanges");
        st.sum[4] = t("stoppedAtCommand0Of", i + 1, items.length);
        ctx.setBusy(false);
        note(r("m4"), t("operationInterrupted0SomeChanges", e.message, backup ? t("backup") + backup + "." : ""), "err");
        r("after").classList.remove("hidden"); r("replan").classList.remove("hidden");
        render();
        return;
      }
    }
    st.plan = null; st.applying = false; st.finished = true;
    r("stage").textContent = t("settingsSaved");
    st.sum[4] = t("done");
    ctx.setBusy(false);
    render();
    r("after").classList.remove("hidden"); r("again").classList.remove("hidden");
    watch(token);
  };

  r("replan").onclick = () => makePlan(r("replan"), r("m4"));

  r("again").onclick = async () => {
    runToken++;
    try {
      await ctx.task(r("again"), t("readingRouter"), () => ctx.reloadRouter());
      if (disposed) return;
      Object.assign(st, { current: 1, sum: {}, plan: null, failed: false, finished: false, newAwg: false });
      r("conf").value = ""; setFile(""); detect();
      note(r("m2")); note(r("m4")); r("status").classList.add("hidden"); r("after").classList.add("hidden");
      fillIfaces();
      goTo(1);
    } catch (e) { note(r("m4"), e.message, "err"); }
  };

  async function watch(token) {
    const box = r("status");
    box.classList.remove("hidden");
    const started = Date.now();
    const alive = () => !disposed && token === runToken;
    while (alive()) {
      let s = null;
      try { s = (await ctx.api("status")).status; } catch { /* покажем «не смогла прочитать» */ }
      if (!alive()) return;
      const hs = handshake(s);
      if (hs !== null && hs < 180 && s.online !== false) {
        box.className = "status ok"; r("stTitle").textContent = t("connectionActive");
        r("stText").textContent = t("handshake0SAgoReceived", hs, size(s.rx), size(s.tx));
        return;
      }
      const waited = Math.round((Date.now() - started) / 1000);
      if (waited > 60) {
        box.className = "status bad"; r("stTitle").textContent = t("noHandshake");
        r("stText").textContent = s
          ? t("checkTheNewProfileAnd")
          : t("couldNotReadTheStatus");
        return;
      }
      box.className = "status wait"; r("stTitle").textContent = t("waitingForAHandshake");
      r("stText").textContent = t("elapsed0SThisUsually", waited);
      await new Promise(res => setTimeout(res, 3000));
    }
  }

  fillIfaces();
  render();
  if (draft) {
    r("conf").value = draft.conf;
    r("source").value = draft.source;
    setFile(draft.file);
    if (draft.step > 1) r("next1").click();
    detect();
  }
  const cleanup = () => { disposed = true; runToken++; clearTimeout(detectTimer); };
  cleanup.draft = () => st.finished ? null : {
    step: st.current, conf: r("conf").value, source: r("source").value, file: st.fileName,
  };
  return cleanup;
}

export default {
  id: "server-switch",
  get title() { return t("serverTitle"); },
  get subtitle() { return t("yourConnectionWillKeepIts"); },
  icon: icons.swap,
  get help() { return HELP(); },
  mount,
};
