import { t, count, locale } from "../locale.js";
// Функция «Мои правила»: свои адреса, подсети, домены и сети компаний через VPN.
import { icons, note, esc } from "../icons.js";

const BIG_COMPANY = 50;
const kinds = () => ({ ip: t("addressKind"), subnet: t("subnet"), domain: t("domain"), company: t("companyNetwork"), service: t("preset") });
const domainsN = n => count(n, "domain", "domainsFew", "domainsMany");
const serviceCounts = (nets, domains) => [nets.length && subnets(nets.length), domainsN(domains.length)].filter(Boolean).join(" · ");
const subnets = n => count(n, "subnet", "subnetsFew", "subnets");

const HELP = () => `
<ol class="guide">
  <li><b>${t("addAnAddress")}</b>
    <p>${t("enterAnIpAddressSubnet")}</p></li>
  <li><b>${t("servicePresets")}</b>
    <p>${t("addAllTheDomainsAnd")}</p></li>
  <li><b>${t("findACompany")}</b>
    <p>${t("searchThePublicRipeRegistry")}</p></li>
  <li><b>${t("checkAndRestore")}</b>
    <p>${t("checkComparesRoutesAndDomain")}</p></li>
  <li><b>${t("keepingRulesDuringUpdates")}</b>
    <p>${t("yourRulesAreStoredOn")}</p></li>
</ol>`;

const TEMPLATE = () => `
<div class="vpn-line">
  <select data-r="iface" aria-label="${t("vpnConnection")}"></select>
  <button data-r="addRule">${icons.plus}${t("addRule")}</button>
</div>
<section class="panel" data-r="saved">
  <h3>${t("viaVpn")} <span class="hint" data-r="count"></span></h3>
  <div class="note" data-r="listMsg"></div>
  <div class="my-list" data-r="list"></div>
</section>
<div class="hidden" data-r="editor">
  <div class="segments">
    <button data-tab="address">${t("address")}</button>
    <button data-tab="service">${t("service")}</button>
    <button data-tab="company">${t("company")}</button>
  </div>
<section class="panel" data-pane="address">
  <h3>${t("addAnAddress")}</h3>
  <form class="inline-form" data-r="addForm">
    <input data-r="addText" aria-label="${t("address")}" placeholder="1.2.3.4  ·  1.2.3.0/24  ·  site.com" autocapitalize="off" autocorrect="off" spellcheck="false">
    <button type="submit" data-r="addBtn">${t("add")}</button>
  </form>
  <p class="hint" style="margin:8px 0 0">${t("forWebsitesUseADomain")}</p>
  <div class="note" data-r="addMsg"></div>
</section>

<section class="panel" data-pane="service">
  <div data-r="catalog">
    <div class="catalog-line">
      <h3>${t("sharedServices")}</h3>
      <button class="secondary" data-r="sync">${icons.refresh}${t("refreshServices")}</button>
    </div>
    <div class="hint" data-r="source"></div>
    <div class="note" data-r="presetMsg" role="status"></div>
    <div class="org-list" data-r="presets"></div>
    <div class="catalog-line local-services">
      <h3>${t("localServices")}</h3>
      <button class="secondary" data-r="createService">${icons.plus}${t("createService")}</button>
    </div>
    <div class="org-list" data-r="localPresets"></div>
    <div class="row">
      <button class="secondary" data-r="openYaml">${t("openYaml")}</button>
      <button class="secondary" data-r="reloadYaml">${t("reloadYaml")}</button>
      <button class="link" data-r="tokenSettings" aria-expanded="false">${t("tokenSettings")}</button>
    </div>
    <div data-r="tokenPanel" class="hidden">
      <p class="hint">${t("tokenHelp")}</p>
      <form class="inline-form" data-r="tokenForm" autocomplete="off">
        <input data-r="token" type="password" autocomplete="off" aria-label="GitHub token" placeholder="github_pat_…" required>
        <button data-r="saveToken">${t("saveToken")}</button>
      </form>
      <button class="link hidden" data-r="removeToken">${t("removeToken")}</button>
      <div class="note" data-r="tokenMsg" role="status"></div>
    </div>
  </div>
  <div class="hidden" data-r="yamlEditor">
    <h3>${t("localFile")} · services.local.yaml</h3>
    <p class="hint">${t("yamlHint")}</p>
    <textarea data-r="yaml" aria-label="services.local.yaml" spellcheck="false" autocorrect="off" autocapitalize="off"></textarea>
    <div class="note" data-r="yamlMsg" role="status"></div>
    <div class="row">
      <button class="secondary" data-r="cancelYaml">${t("cancel")}</button>
      <button data-r="saveYaml">${t("saveYaml")}</button>
    </div>
  </div>
</section>

<section class="panel" data-pane="company">
  <h3>${t("findACompany")} <span class="hint">${t("searchRipe")}</span></h3>
  <form class="inline-form" data-r="findForm">
    <input data-r="findText" aria-label="${t("company")}" placeholder="${t("companyExample")}" autocapitalize="off" autocorrect="off" spellcheck="false">
    <button type="submit" class="secondary" data-r="findBtn">${t("find")}</button>
  </form>
  <div class="org-list" data-r="orgs"></div>
  <div class="note" data-r="findMsg"></div>
</section>

<p class="hint">${t("addingARuleSavesIt")}</p>
</div>`;

function mount(root, ctx, action) {
  root.innerHTML = TEMPLATE();
  const r = name => root.querySelector(`[data-r="${name}"]`);
  let disposed = false, store = { items: [] }, orgs = [], pending = null, presets = null;
  let confirmId = null, deletingId = null; // удаление: какая строка ждёт подтверждения и какая удаляется
  let checked = null;

  // ---------- подключение ----------
  const ifaces = ctx.router.interfaces;
  r("iface").innerHTML = ifaces.map(i => `<option value="${esc(i.name)}">${esc(i.description || i.name)} · ${esc(i.name)}</option>`).join("");
  r("iface").value = ctx.selected;
  r("iface").onchange = () => {
    ctx.select(r("iface").value);
    confirmId = pending = null;
    checked = null;
    for (const key of ["addMsg", "findMsg", "presetMsg", "listMsg"]) note(r(key));
    renderList(); renderOrgs(); renderPresets();
  };

  function showPane(name) {
    r("token").value = "";
    for (const pane of root.querySelectorAll("[data-pane]")) pane.hidden = pane.dataset.pane !== name;
    for (const btn of root.querySelectorAll("[data-tab]")) btn.setAttribute("aria-pressed", String(btn.dataset.tab === name));
    if (name === "address") r("addText").focus();
    if (name === "company") r("findText").focus();
  }
  function editor(open) {
    r("token").value = "";
    if (open) { checked = null; confirmId = null; renderList(); }
    r("editor").classList.toggle("hidden", !open);
    r("saved").classList.toggle("hidden", open);
    r("addRule").textContent = open ? t("backToRules") : t("addRule");
    if (open) showPane("address");
  }
  for (const btn of root.querySelectorAll("[data-tab]")) btn.onclick = () => showPane(btn.dataset.tab);
  r("addRule").onclick = () => editor(r("editor").classList.contains("hidden"));
  if (action === "add" || action?.tab) {
    editor(true);
    if (action.tab) showPane(action.tab);
  }
  r("addText").value = action?.address || "";
  r("findText").value = action?.company || "";

  function addedRule(message) {
    editor(false);
    note(r("listMsg"), message, "ok");
  }

  // ---------- список ----------
  async function verify(id, button, expected) {
    const body = { id, interface: r("iface").value };
    note(r("listMsg"));
    checked = null;
    try {
      const result = await ctx.task(button, expected ? t("restoring") : t("checking"), () =>
        expected ? ctx.api("my_restore", { ...body, expected }) : ctx.api("my_check", body));
      checked = { id, result, restored: !!expected };
    } catch (e) {
      checked = { id, error: e.message };
    }
    if (!disposed) {
      renderList();
      r("report").scrollIntoView({ block: "nearest" });
    }
  }

  function report(item) {
    const { error, result, restored } = checked;
    const el = r("report");
    if (error) return note(el, error, "err");
    if (!result.commands.length) {
      const dns = item.kind === "domain" || item.domains?.length;
      return note(el, t("ruleVerifiedOnTheRouter") +
        (dns ? t("ifTheSiteWonT") : ""), "ok");
    }
    const issues = [restored ? t("someSettingsAreStillMissing") : t("thisRuleIsIncomplete")];
    if (result.missing_routes.length) issues.push(t("missingRoutes") + result.missing_routes.length + ".");
    if (result.missing_domains.length) issues.push(t("missingDomains") + result.missing_domains.join(", ") + ".");
    if (result.bind_domains) issues.push(t("theEntireAkeeneticMyList", domainsN(result.bind_domains), item.interface));
    note(el, issues.join(" "), "warn");
    const details = document.createElement("details");
    details.innerHTML = `<summary>${t("restoreDetails")}</summary><div class="cmds"></div>`;
    const existing = result.existing_domains.length ? t("alreadyInTheList") + "\n" + result.existing_domains.join("\n") + "\n\n" : "";
    details.lastChild.textContent = existing + t("commandsHeading") + "\n" + result.commands.join("\n");
    el.lastChild.append(details);
    const actions = document.createElement("div");
    actions.className = "row";
    actions.innerHTML = `<button type="button">${t("restore")}</button><span class="hint">${t("restoreBackup")}</span>`;
    actions.firstChild.onclick = () => verify(item.id, actions.firstChild, result);
    el.lastChild.append(actions);
  }

  function renderList() {
    const KIND = kinds();
    const items = store.items.filter(i => i.interface === r("iface").value);
    r("count").textContent = items.length ? `· ${items.length}` : "";
    r("list").innerHTML = items.length ? items.map(i => {
      const meta = i.kind === "service"
        ? `${KIND.service} · ${serviceCounts(i.values, i.domains || [])}`
        : i.kind === "company"
        ? `${KIND.company} · ${subnets(i.values.length)}: ${esc(i.values.slice(0, 3).join(", "))}${i.values.length > 3 ? "…" : ""}`
        : KIND[i.kind] || i.kind;
      const id = esc(i.id), off = deletingId ? " disabled" : "";
      const actions = deletingId === i.id
        ? `<button type="button" class="danger" disabled><span class="spinner"></span>${t("removing")}</button>`
        : confirmId === i.id
        ? `<span class="confirm-text">${t("removeFromRouter")}</span>
           <button type="button" class="danger" data-yes="${id}"${off}>${t("yesRemove")}</button>
           <button type="button" class="secondary" data-no="${id}"${off}>${t("cancel")}</button>`
        : `<button type="button" class="secondary" data-check="${id}"${off}>${t("check")}</button>
           <button type="button" class="secondary danger-text" data-del="${id}"${off} aria-label="${t('remove')} ${esc(i.label)}">${t("remove")}</button>`;
      return `<div class="my-row${confirmId === i.id || deletingId === i.id ? " asking" : ""}"><div><b>${esc(i.label)}</b><span class="hint">${meta}</span></div>
        <div class="row-actions">${actions}</div></div>${checked?.id === i.id ? '<div data-r="report" role="status"></div>' : ""}`;
    }).join("") : `<p class="hint" style="margin:0">${t("noRulesYetAddAn")}</p>`;
    if (r("report")) report(items.find(i => i.id === checked.id));
    for (const b of r("list").querySelectorAll("[data-check]")) b.onclick = () => verify(b.dataset.check, b);
    for (const b of r("list").querySelectorAll("[data-del]")) b.onclick = () => { checked = null; confirmId = b.dataset.del; note(r("listMsg")); renderList(); };
    for (const b of r("list").querySelectorAll("[data-no]")) b.onclick = () => { confirmId = null; renderList(); };
    for (const b of r("list").querySelectorAll("[data-yes]")) b.onclick = () => remove(b.dataset.yes);
  }

  async function load() {
    try { store = await ctx.api("my_list"); if (!disposed) { renderList(); renderPresets(); } }
    catch (e) { if (!disposed) note(r("listMsg"), e.message, "err"); }
  }

  // ---------- готовые сервисы ----------
  function renderPresets() {
    const have = new Set(store.items.filter(i => i.interface === r("iface").value && i.preset).map(i => i.preset));
    const list = (name, items, empty) => {
      const el = r(name);
      el.innerHTML = items.map((p, idx) => `
        <div class="org-row"><div><b>${esc(p.title)}</b>
          <span class="hint">${esc(p.description)}</span>
          <details><summary>${serviceCounts(p.subnets, p.domains)}</summary>
            <span class="hint selectable">${esc([...p.domains, ...p.subnets].join(", "))}</span>
          </details></div>
          ${have.has(p.id) ? `<span class="hint">${t("alreadyAdded")}</span>` : `<button type="button" data-preset="${idx}">${t("add")}</button>`}</div>`).join("");
      if (!items.length && presets) el.innerHTML = `<span class="hint">${t(empty)}</span>`;
      for (const b of el.querySelectorAll("[data-preset]")) b.onclick = () => addPreset(items[Number(b.dataset.preset)], b);
    };
    list("presets", presets?.shared || [], "allOverridden");
    list("localPresets", presets?.local || [], "noLocalServices");
    r("source").textContent = !presets ? "" : presets.source === "cache"
      ? t("cacheSource") + (presets.updated ? " · " + new Date(presets.updated).toLocaleString(locale()) : "")
      : t("builtInSource");
  }

  let revision = 0;
  async function loadPresets(button, sync = false, message = "") {
    const version = ++revision;
    try {
      const fetchList = () => ctx.api(sync ? "services_refresh" : "my_presets");
      const result = await (button ? ctx.task(button, t("loading"), fetchList) : fetchList());
      if (disposed || revision !== version) return;
      presets = result;
      note(r("presetMsg"), result.warning || message, result.warning ? "warn" : "ok");
    } catch (e) {
      if (disposed || revision !== version) return;
      if (!sync) presets = null;
      note(r("presetMsg"), e.message, "err");
    }
    renderPresets();
  }
  r("sync").onclick = () => loadPresets(r("sync"), true, t("catalogUpdated"));
  r("reloadYaml").onclick = () => loadPresets(r("reloadYaml"), false, t("reloadSuccess"));

  const example = `  - id: my-service
    name: { en: My service, ru: Мой сервис }
    domains:
      - example.org
    subnets:
      - 192.0.2.0/24`;
  let previous = null;
  function yamlEditor(open) {
    r("yamlEditor").classList.toggle("hidden", !open);
    r("catalog").classList.toggle("hidden", open);
    note(r("yamlMsg"));
    root.closest(".main").scrollTop = 0;
    if (open) r("yaml").focus({ preventScroll: true });
  }
  async function openYaml(create) {
    try {
      const btn = r(create ? "createService" : "openYaml");
      const file = await ctx.task(btn, t("loading"), () => ctx.api("services_edit"));
      if (disposed) return;
      previous = file.yaml;
      let value = previous ?? "services: []\n";
      if (create) {
        if (/^\s*services:\s*\[\s*\]\s*$/.test(value)) value = "services:\n";
        value = value.trimEnd() + "\n" + example + "\n";
      }
      r("yaml").value = value;
      yamlEditor(true);
      if (create) {
        const start = value.lastIndexOf("my-service");
        r("yaml").setSelectionRange(start, start + "my-service".length);
        r("yaml").scrollTop = r("yaml").scrollHeight;
      }
    } catch (e) { note(r("presetMsg"), e.message, "err"); }
  }
  r("openYaml").onclick = () => openYaml(false);
  r("createService").onclick = () => openYaml(true);
  r("cancelYaml").onclick = () => yamlEditor(false);
  r("saveYaml").onclick = async () => {
    try {
      await ctx.task(r("saveYaml"), t("saving"), () => ctx.api("services_edit", { yaml: r("yaml").value, previous }));
      yamlEditor(false);
      await loadPresets(null, false, t("localSaved"));
    } catch (e) { note(r("yamlMsg"), e.message, "err"); }
  };

  async function tokenAction(action, button) {
    const body = { action };
    if (action === "save") body.token = r("token").value.trim();
    r("token").value = "";
    note(r("tokenMsg"));
    try {
      const { saved } = await ctx.task(button, t("loading"), () => ctx.api("services_token", body));
      r("removeToken").classList.toggle("hidden", !saved);
      if (action !== "status") note(r("tokenMsg"), t(saved ? "tokenSaved" : "tokenRemoved"), "ok");
    } catch (e) { note(r("tokenMsg"), e.message, "err"); }
  }
  r("tokenSettings").onclick = () => {
    const closed = r("tokenPanel").classList.toggle("hidden");
    r("tokenSettings").setAttribute("aria-expanded", String(!closed));
    r("token").value = "";
    if (!closed) {
      r("tokenPanel").scrollIntoView({ block: "nearest" });
      tokenAction("status", r("tokenSettings"));
    }
  };
  r("tokenForm").onsubmit = e => { e.preventDefault(); tokenAction("save", r("saveToken")); };
  r("removeToken").onclick = () => tokenAction("remove", r("removeToken"));

  async function addPreset(p, btn) {
    note(r("presetMsg"));
    try {
      store = await ctx.task(btn, t("adding"), () => ctx.api("preset_add", { interface: r("iface").value, id: p.id, expected: p }));
      if (!disposed) addedRule(t("added01", p.title, serviceCounts(p.subnets, p.domains)));
    } catch (e) { if (!disposed) note(r("presetMsg"), e.message, "err"); }
    finally { if (!disposed) { renderList(); renderPresets(); } }
  }

  async function remove(id) {
    if (deletingId) return;
    const item = store.items.find(i => i.id === id);
    note(r("listMsg"));
    confirmId = null; deletingId = id;
    renderList(); // в строке — «Удаляю…» с крутилкой
    try {
      store = await ctx.task(null, null, () => ctx.api("my_remove", { id }));
      if (!disposed) note(r("listMsg"), t("removed0FromTheRouter", item?.label), "ok");
    } catch (e) { if (!disposed) note(r("listMsg"), e.message, "err"); }
    finally { deletingId = null; if (!disposed) { renderList(); renderOrgs(); renderPresets(); } }
  }

  // ---------- добавить адрес ----------
  r("addForm").onsubmit = async e => {
    e.preventDefault();
    const text = r("addText").value.trim();
    note(r("addMsg"));
    if (!text) return note(r("addMsg"), t("addressRequired"), "warn");
    try {
      store = await ctx.task(r("addBtn"), t("adding"), () => ctx.api("my_add", { interface: r("iface").value, text }));
      if (disposed) return;
      const added = store.items[store.items.length - 1];
      addedRule(t("ruleAdded", added.label));
      r("addText").value = "";
    } catch (e2) { if (!disposed) note(r("addMsg"), e2.message, "err"); }
    finally { if (!disposed) { renderList(); } }
  };

  // ---------- компании ----------
  function renderOrgs() {
    const have = new Set(store.items.filter(i => i.interface === r("iface").value && i.asn).map(i => i.asn));
    r("orgs").innerHTML = orgs.map((o, idx) => {
      const n = o.prefixes.length;
      const action = have.has(o.asn) ? `<span class="hint">${t("alreadyAdded")}</span>`
        : n ? `<button type="button" class="secondary" data-org="${idx}">${t("add")}</button>` : `<span class="hint">${t("noSubnets")}</span>`;
      return `<div class="org-row"><div><b>${esc(o.holder || "AS" + o.asn)}</b><span class="hint">AS${o.asn} · ${subnets(n)}</span></div>${action}</div>`;
    }).join("");
    for (const b of r("orgs").querySelectorAll("[data-org]")) b.onclick = () => addCompany(orgs[Number(b.dataset.org)], false, b);
  }

  r("findForm").onsubmit = async e => {
    e.preventDefault();
    note(r("findMsg")); orgs = []; pending = null; renderOrgs();
    try {
      orgs = await ctx.task(r("findBtn"), t("searching"), () => ctx.api("company_search", { name: r("findText").value }));
      if (disposed) return;
      if (!orgs.length) note(r("findMsg"), t("noResultsTryAName"), "warn");
      renderOrgs();
    } catch (e2) { if (!disposed) note(r("findMsg"), e2.message, "err"); }
  };

  async function addCompany(o, confirmed = false, btn = null) {
    note(r("findMsg"));
    if (o.prefixes.length > BIG_COMPANY && !confirmed) {
      pending = o;
      r("findMsg").className = "note show warn";
      r("findMsg").innerHTML = `${icons.warn}<div>${t("companyWarning", esc(o.holder), o.prefixes.length)}
        <div class="row"><button type="button" data-r="confirmBig">${t("addAnyway")}</button><button type="button" class="secondary" data-r="cancelBig">${t("cancel")}</button></div></div>`;
      r("confirmBig").onclick = () => { const p = pending; pending = null; addCompany(p, true, r("confirmBig")); };
      r("cancelBig").onclick = () => { pending = null; note(r("findMsg")); };
      return;
    }
    try {
      store = await ctx.task(btn, t("adding"), () => ctx.api("company_add", { interface: r("iface").value, asn: o.asn, holder: o.holder, prefixes: o.prefixes }));
      if (!disposed) addedRule(t("companyAdded", o.holder, subnets(o.prefixes.length)));
    } catch (e) { if (!disposed) note(r("findMsg"), e.message, "err"); }
    finally { if (!disposed) { renderList(); renderOrgs(); renderPresets(); } }
  }

  load();
  loadPresets();
  if (action?.yaml !== undefined) {
    previous = action.previous;
    r("yaml").value = action.yaml;
    yamlEditor(true);
  }
  const cleanup = () => { disposed = true; };
  cleanup.draft = () => ({
    tab: !r("editor").classList.contains("hidden") && root.querySelector('[data-tab][aria-pressed=true]')?.dataset.tab,
    yaml: r("yamlEditor").classList.contains("hidden") ? undefined : r("yaml").value, previous,
    address: r("addText").value, company: r("findText").value,
  });
  return cleanup;
}

export default {
  id: "my",
  get title() { return t("myRules"); },
  get subtitle() { return t("customAddressesServicesAndCompany"); },
  icon: icons.plus,
  get help() { return HELP(); },
  mount,
};
