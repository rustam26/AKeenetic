import { t, locale, plural } from "../locale.js";
// Функция «Маршрутизация»: через VPN — только выбранные группы iplist, остальное напрямую.
import { icons, note, esc } from "../icons.js";

const titles = () => ({
  ai: t("aiServices"), anime: t("animeAndManga"), art: t("artAndFanFiction"), casino: t("casinos"), discord: "Discord",
  education: t("education"), finance: t("financeAndCrypto"), games: t("games"), hosting: t("hostingAndDomains"),
  jetbrains: "JetBrains", messengers: t("messaging"), music: t("music"), news: t("newsAndMedia"), porn: "18+",
  shop: t("shopping"), socials: t("socialMedia"), tools: t("toolsAndUtilities"), torrent: t("torrents"), video: t("moviesAndTv"),
  youtube: "YouTube",
});
const DEFAULT_GROUPS = ["ai", "anime", "discord", "education", "hosting", "jetbrains", "messengers", "music",
  "news", "porn", "socials", "tools", "torrent", "video", "youtube"];
const STORE = { groups: "akeenetic.routing.groups", updated: "akeenetic.routing.updated" };
const ROUTE_LIMIT = 500, SLOW_MS = 3000;

let catalogCache = null; // группы iplist за сеанс — чтобы не качать заново при переключении функций

const HELP = () => `
<ol class="guide">
  <li><b>${t("howRoutingWorks")}</b>
    <p>${t("selectedGroupsUseTheVpn")}</p></li>
  <li><b>${t("useTheRouterSDns")}</b>
    <p>${t("privateDnsOnAndroidSecure")}</p></li>
  <li><b>${t("updating")}</b>
    <p>${t("configureGroupsSavesYourChoices")}</p></li>
  <li><b>${t("routerLoad")}</b>
    <p>${t("mt7621RoutersMaySlowDown")}</p></li>
</ol>`;

const TEMPLATE = () => `
<section data-r="home">
  <select data-r="iface" aria-label="${t("vpnConnection")}"></select>
  <div class="panel route-stats">
    <div><b data-r="routes">—</b>${t("routes")}</div>
    <div><b data-r="domains">—</b>${t("domains")}</div>
    <div><b data-r="count">—</b>${t("groupsSelected")}</div>
  </div>
  <div class="hint" data-r="updated"></div>
  <div class="note" data-r="policy"></div>
  <div class="hint" data-r="catLoading">${t("loadingGroupsFromIplistOpencck")}</div>
  <div class="note" data-r="catErr"></div>
</section>
<section class="hidden catalog" data-r="choose">
  <h3>${t("configureGroups")} <span class="hint" data-r="picked"></span></h3>
  <div class="segments">
    <button data-r="all" aria-pressed="true">${t("all")}</button>
    <button data-r="pickedOnly" aria-pressed="false">${t("selected")}</button>
  </div>
  <input type="search" data-r="search" aria-label="${t("searchByGroupOrDomain")}" placeholder="${t("groupOrDomainEG")}">
  <div class="groups" data-r="groups"></div>
  <p class="hint hidden" data-r="empty">${t("noMatchesTryADifferent")}</p>
</section>
<section class="hidden" data-r="diff">
    <h3>${t("updateAvailable")} <span class="hint" data-r="target"></span></h3>
    <div class="note" data-r="skipped" role="status"></div>
    <table>
      <thead><tr><th></th><th>${t("current")}</th><th>${t("added")}</th><th>${t("removed")}</th><th>${t("after")}</th></tr></thead>
      <tbody data-r="rows"></tbody>
    </table>
    <div class="note" data-r="load"></div>
    <div class="note" data-r="policy2"></div>
    <p class="hint">${t("aBackupWillBeSaved")}</p>
    <details><summary>${t("viewChanges")}</summary><div class="cmds" data-r="cmds"></div></details>
</section>
<section class="hidden" data-r="run">
  <h3>${t("updatingRouter")}</h3>
  <div class="progress-head" role="status"><b data-r="stage"></b><span class="hint" data-r="counter"></span></div>
  <div class="progress"><i data-r="bar"></i></div>
  <p class="hint" data-r="ping" style="margin:6px 0 0"></p>
  <div class="note" data-r="runMsg"></div>
  <p class="hint hidden" data-r="pauseHint">${t("unsavedChangesStayActiveUntil")}</p>
  <ul class="stage-list" data-r="stages"></ul>
  <details><summary>${t("technicalLog")}</summary><div class="cmds" data-r="journal"></div></details>
</section>
<div class="note" role="status" data-r="checkMsg"></div>
<div class="route-actions">
  <button class="secondary" data-r="settings" disabled>${t("configureGroupsButton")}</button>
  <button class="secondary hidden" data-r="back">${t("back")}</button>
  <button data-r="check" disabled>${t("checkForUpdates")}</button>
  <label class="hidden" data-r="partial"><input type="checkbox" data-r="acceptSkipped"> ${t("continueWithoutInvalidDomains")}</label>
  <label class="hidden" data-r="removal"><input type="checkbox" data-r="acceptRemoval"> ${t("iConfirmRemovalOfAt")}</label>
  <button class="hidden" data-r="apply">${t("update")}</button>
  <button class="hidden" data-r="done">${t("done")}</button>
  <div class="pause hidden" data-r="pause">
    <div class="row" style="margin:0">
      <button type="button" data-r="go">${t("continue")}</button>
      <button type="button" class="secondary" data-r="keep">${t("saveProgress")}</button>
      <button type="button" class="secondary" data-r="drop">${t("stopWithoutSaving")}</button>
    </div>
  </div>
</div>`;

const num = n => Number(n).toLocaleString(locale());

function mount(root, ctx, draft) {
  root.className = "routing panel";
  root.innerHTML = TEMPLATE();
  const r = name => root.querySelector(`[data-r="${name}"]`);
  let disposed = false, state = null, plan = null, running = false;

  let selected;
  try { selected = new Set(JSON.parse(localStorage.getItem(STORE.groups)) || DEFAULT_GROUPS); }
  catch { selected = new Set(DEFAULT_GROUPS); }
  const saveSelection = () => { try { localStorage.setItem(STORE.groups, JSON.stringify([...selected])); } catch { /* ок */ } };

  function showUpdated() {
    let d = null;
    try { d = localStorage.getItem(STORE.updated); } catch { /* ок */ }
    r("updated").textContent = d ? t("lastSuccessfulCheckOnThis") + new Date(d).toLocaleString(locale(), { dateStyle: "long", timeStyle: "short" })
      : t("noChecksOnThisMac");
  }

  let screen = "home", origin = "home";
  function updateConfirmation() {
    r("apply").disabled = (r("acceptSkipped").required && !r("acceptSkipped").checked)
      || (r("acceptRemoval").required && !r("acceptRemoval").checked);
  }
  function show(next) {
    screen = next;
    for (const name of ["home", "choose", "diff", "run"]) {
      r(name).classList.toggle("hidden", name !== next);
      if (name === next) r(name).scrollTop = 0;
    }
    r("settings").classList.toggle("hidden", next !== "home");
    r("back").classList.toggle("hidden", next !== "choose" && next !== "diff");
    r("check").classList.toggle("hidden", next !== "home" && next !== "choose");
    r("check").textContent = next === "home" ? t("checkForUpdates") : t("checkChanges");
    r("apply").classList.toggle("hidden", next !== "diff");
    const mass = next === "diff" && [plan.summary.routes, plan.summary.domains].some(c => c.del > 0 && 2 * c.del >= c.now);
    const partial = next === "diff" && plan.skippedDomains?.length > 0;
    r("partial").classList.toggle("hidden", !partial);
    r("acceptSkipped").required = partial;
    r("acceptSkipped").checked = false;
    r("removal").classList.toggle("hidden", !mass);
    r("acceptRemoval").required = mass;
    r("acceptRemoval").checked = false;
    updateConfirmation();
    r("done").classList.add("hidden");
    note(r("checkMsg"));
  }
  r("settings").onclick = () => show("choose");
  r("back").onclick = () => {
    plan = null;
    show(screen === "diff" ? origin : "home");
  };
  r("done").onclick = () => {
    show("home");
    loadState();
  };

  function ready() {
    r("settings").disabled = r("check").disabled = running || !catalogCache?.length || !r("iface").value;
  }

  // ---------- подключение ----------
  function renderState() {
    const prev = r("iface").value;
    const list = state.interfaces;
    r("iface").innerHTML = list.map(i =>
      `<option value="${esc(i.name)}">${esc(i.description || i.name)} · ${esc(i.name)}</option>`).join("");
    r("iface").value = prev || ctx.selected;
    ready();
    renderIface();
  }
  function renderIface() {
    const i = state.interfaces.find(x => x.name === r("iface").value);
    if (!i) return note(r("policy"), t("selectAnAvailableConnectionOr"), "warn");
    r("routes").textContent = num(i.routes);
    r("domains").textContent = num(i.domains);
    note(r("policy"), i.policyOk
      ? t("isp0HasHigherPriority", i.isp ? " (" + i.isp + ")" : "")
      : t("vpnHasHigherPriorityThan"),
      i.policyOk ? "ok" : "warn");
  }
  r("iface").onchange = () => {
    ctx.select(r("iface").value);
    ready();
    renderIface(); note(r("checkMsg"));
  };

  async function loadState() {
    r("iface").innerHTML = `<option value="">${t("readingRouterSettings")}</option>`;
    r("routes").textContent = r("domains").textContent = "—";
    note(r("policy"));
    ready();
    try { state = await ctx.api("routing_state"); if (!disposed) renderState(); }
    catch (e) { if (!disposed) { r("iface").innerHTML = ""; note(r("policy"), e.message, "err"); } }
  }

  // ---------- группы ----------
  function renderGroups() {
    r("count").textContent = num(selected.size);
    const doms = new Set();
    for (const g of catalogCache) if (selected.has(g.name)) g.domains.forEach(d => doms.add(d));
    const lists = Math.ceil(doms.size / 300);
    r("picked").textContent = t("selectionCount", selected.size, catalogCache.length, num(doms.size), plural(doms.size, t("domain"), t("domainsFew"), t("domainsMany")), lists, plural(lists, t("list"), t("listsFew"), t("lists")));
  }
  function filterGroups() {
    const query = r("search").value.trim().toLowerCase();
    const onlySelected = r("pickedOnly").getAttribute("aria-pressed") === "true";
    let matches = 0;
    for (const [i, el] of [...r("groups").children].entries()) {
      const g = catalogCache[i];
      const match = (!onlySelected || selected.has(g.name)) && (g.name.includes(query) || el.querySelector(".gname").textContent.toLowerCase().includes(query)
        || g.domains.some(d => d.includes(query)));
      el.classList.toggle("hidden", !match);
      if (match) matches++;
    }
    r("empty").classList.toggle("hidden", !catalogCache || matches > 0);
  }
  r("search").oninput = filterGroups;
  for (const name of ["all", "pickedOnly"]) {
    r(name).onclick = () => {
      r("all").setAttribute("aria-pressed", String(name === "all"));
      r("pickedOnly").setAttribute("aria-pressed", String(name === "pickedOnly"));
      filterGroups();
    };
  }
  function buildGroups() {
    const TITLES = titles();
    r("catLoading").classList.add("hidden");
    const names = catalogCache.map(g => g.name);
    for (const s of [...selected]) if (!names.includes(s)) selected.delete(s);
    r("groups").innerHTML = catalogCache.map(g => `
      <label class="grow${g.name === "torrent" ? " warn" : ""}"${g.name === "torrent" ? ` title="${t("torrentWarning")}"` : ""}>
        <input type="checkbox" value="${esc(g.name)}"${selected.has(g.name) ? " checked" : ""}>
        <span class="gtext"><span class="gname">${esc(TITLES[g.name] || g.name)}${g.name === "torrent" ? " ⚠" : ""}</span>
        <span class="gmeta">${num(g.domains.length)} ${plural(g.domains.length, t("domain"), t("domainsFew"), t("domainsMany"))} · ${num(g.subnets)} ${plural(g.subnets, t("subnet"), t("subnetsFew"), t("subnets"))}</span></span>
      </label>`).join("");
    r("groups").onchange = e => {
      if (e.target.checked) selected.add(e.target.value); else selected.delete(e.target.value);
      saveSelection(); renderGroups(); filterGroups(); note(r("checkMsg"));
    };
    renderGroups(); filterGroups(); ready();
  }
  async function loadCatalog() {
    if (catalogCache) return buildGroups();
    try { catalogCache = await ctx.api("routing_catalog"); if (!disposed) buildGroups(); }
    catch (e) {
      if (disposed) return;
      r("catLoading").classList.add("hidden");
      note(r("catErr"), e.message, "err");
    }
  }

  // ---------- проверка ----------
  function lock(on) {
    running = on;
    ctx.setBusy(on);
    for (const el of root.querySelectorAll("select, .groups input, [data-r=check], [data-r=apply]")) el.disabled = on;
  }

  r("check").onclick = async () => {
    origin = screen;
    note(r("checkMsg"));
    if (!selected.size) return note(r("checkMsg"), t("selectAtLeastOneGroup"), "warn");
    try {
      plan = await ctx.task(r("check"), t("downloadingAndComparing"), () =>
        ctx.api("routing_plan", { interface: r("iface").value, groups: [...selected] }));
      if (disposed) return;
      const s = plan.summary;
      const warning = plan.skippedDomains?.length
        ? t("iplistSkipped0InvalidDomain", plan.skippedDomains.length, plan.skippedDomains.join(", "))
        : "";
      if (!plan.steps) {
        show("home");
        if (warning) return note(r("checkMsg"), warning + t("noChanges"), "warn");
        note(r("checkMsg"), t("upToDateNoChanges"), "ok");
        try { localStorage.setItem(STORE.updated, new Date().toISOString()); } catch { /* ок */ }
        showUpdated();
        return;
      }
      note(r("skipped"), warning && warning + t("ipRoutesWillBeUpdated"), "warn");
      const cell = (n, cls) => `<td class="${n ? cls : "mute"}">${n ? (cls === "add" ? "+" : "−") + num(n) : "0"}</td>`;
      r("rows").innerHTML = `
        <tr><td>${t("domains")}</td><td class="mute">${num(s.domains.now)}</td>${cell(s.domains.add, "add")}${cell(s.domains.del, "del")}<td><b>${num(s.domains.total)}</b> · ${s.lists} ${plural(s.lists, t("list"), t("listsFew"), t("lists"))}</td></tr>
        <tr><td>${t("routes")}</td><td class="mute">${num(s.routes.now)}</td>${cell(s.routes.add, "add")}${cell(s.routes.del, "del")}<td><b class="${s.routes.total > ROUTE_LIMIT ? "over" : ""}">${num(s.routes.total)}</b></td></tr>
        <tr><td>${t("ofWhichDns")}</td><td class="mute">${num(s.dns.now)}</td>${cell(s.dns.add, "add")}<td class="mute">0</td><td><b>${num(s.dns.total)}</b></td></tr>`;
      note(r("load"), s.routes.total > ROUTE_LIMIT
        ? t("routeLimit", num(s.routes.total))
        : "", "warn");
      note(r("policy2"), plan.policyOk ? "" : t("priorityWarning"), "warn");
      r("cmds").textContent = plan.commands.join("\n");
      r("target").textContent = r("iface").selectedOptions[0].textContent;
      r("diff").querySelector("details").open = false;
      show("diff");
    } catch (e) { if (!disposed) note(r("checkMsg"), e.message, "err"); }
  };

  // ---------- применение ----------
  let resume = null; // продолжение после паузы
  function renderStages(current, paused = false) {
    r("stages").innerHTML = [t("backUpSettings"), ...plan.stages.map(s => s.stage)].map((name, i) => {
      const cls = i < current ? "ok" : i === current && !paused ? "run" : "";
      const ic = i < current ? "✓" : i === current && !paused ? "◐" : "○";
      const count = i === 0 ? "" : ` <span class="hint">${num(plan.stages[i - 1].count)}</span>`;
      return `<li class="${cls}"><span class="ic">${ic}</span>${esc(name)}${count}</li>`;
    }).join("");
  }

  r("acceptRemoval").onchange = r("acceptSkipped").onchange = updateConfirmation;
  r("apply").onclick = () => {
    if (!plan || running) return;
    const acceptSkipped = r("acceptSkipped").checked;
    lock(true);
    show("run");
    r("journal").textContent = "";
    r("run").querySelector("details").open = false;
    note(r("runMsg")); r("pause").classList.add("hidden"); r("ping").textContent = "";

    const total = plan.steps;
    let index = 0, backup = "";
    const stageIndex = name => 1 + plan.stages.findIndex(s => s.stage === name);

    async function loop() {
      while (index < total) {
        if (disposed) return;
        if (index > 0) r("stage").textContent = t("refreshing");
        r("counter").textContent = t("step0Of1", index + 1, total);

        let res;
        try {
          res = await ctx.api("routing_step", { planId: plan.planId, index, acceptSkipped });
          if (res.backup) backup = res.backup;
          r("stage").textContent = res.stage;
          renderStages(stageIndex(res.stage));
          if (!res.ok) throw new Error(res.errors.join("; "));
          r("journal").append(`${index + 1}. ${res.stage} ✓`, document.createElement("br"));
        } catch (e) {
          if (disposed) return;
          r("stage").textContent = t("updateInterrupted");
          note(r("runMsg"), t("updateInterrupted0SomeChanges", e.message, backup ? t("backup") + backup + "." : ""), "err");
          finish();
          return;
        }
        index += 1;
        r("bar").style.width = `${Math.round(index / total * 100)}%`;
        if (res.checkpoint) renderStages(stageIndex(res.stage) + 1);
        if (res.checkpoint && index < total) {
          let ms = null;
          try { ms = (await ctx.api("routing_ping")).ms; } catch { /* нет ответа */ }
          if (disposed) return;
          r("ping").textContent = ms == null ? t("theRouterDidNotRespond") : t("routerResponseTime0Ms", num(ms));
          if (ms == null || ms > SLOW_MS) {
            note(r("runMsg"), ms == null
              ? t("noResponseAfterTheLast")
              : t("slowRouterResponse0Ms", num(ms)), "warn");
            renderStages(stageIndex(res.stage) + 1, true);
            r("stage").textContent = t("paused");
            r("pause").classList.remove("hidden");
            r("pauseHint").classList.remove("hidden");
            r("run").scrollTop = 0;
            resume = loop;
            return;
          }
        }
      }
      // готово

      renderStages(plan.stages.length + 1);
      r("stage").textContent = t("done");
      r("counter").textContent = t("progressCount", total, total);
      try { localStorage.setItem(STORE.updated, new Date().toISOString()); } catch { /* ок */ }
      showUpdated();
      note(r("runMsg"), t("routerUpdatedAndSettingsSaved", acceptSkipped ? t("domainsSkipped") + plan.skippedDomains.length + t("existingDomainsWereKept") : "", backup ? (" " + t("previousSettingsSavedTo") + ": ") + backup + "." : ""), "ok");
      finish();
    }

    r("bar").style.width = "0%";
    r("stage").textContent = t("backUpSettings");
    renderStages(0);
    loop();
  };

  function finish() {
    lock(false);
    resume = plan = null;
    r("pause").classList.add("hidden");
    r("pauseHint").classList.add("hidden");
    r("run").scrollTop = 0;
    r("done").classList.remove("hidden");
    r("run").querySelector("details").open = false;
  }

  r("go").onclick = () => { r("pauseHint").classList.add("hidden"); r("pause").classList.add("hidden"); note(r("runMsg")); const f = resume; resume = null; if (f) f(); };
  r("keep").onclick = async () => {
    try {
      await ctx.task(r("keep"), t("saving"), () => ctx.api("routing_save", { planId: plan.planId }));
      r("pause").classList.add("hidden");
      note(r("runMsg"), t("progressSavedChooseCheckFor"), "ok");
    } catch (e) { note(r("runMsg"), e.message, "err"); }
    r("stage").textContent = t("stopped");
    finish();
  };
  r("drop").onclick = async () => {
    try { await ctx.task(r("drop"), t("stopping"), () => ctx.api("routing_cancel", { planId: plan.planId })); } catch { /* план и так сброшен */ }
    r("pause").classList.add("hidden");
    note(r("runMsg"), t("stoppedWithoutSavingPartialChanges"), "warn");
    r("stage").textContent = t("stopped");
    finish();
  };

  show(draft?.choose ? "choose" : "home");
  r("search").value = draft?.query || "";
  if (draft?.selectedOnly) r("pickedOnly").click();
  showUpdated();
  loadState();
  loadCatalog();
  const cleanup = () => { disposed = true; };
  cleanup.draft = () => ({ choose: screen === "choose", query: r("search").value,
    selectedOnly: r("pickedOnly").getAttribute("aria-pressed") === "true" });
  return cleanup;
}

export default {
  id: "routing",
  get title() { return t("routing"); },
  get subtitle() { return t("previewChangesBeforeReplacingRoutes"); },
  icon: icons.route,
  get help() { return HELP(); },
  mount,
};
