import { t, language, chooseLanguage } from "./locale.js";
// Каркас приложения: вход в роутер, боковая панель со списком функций, справка, выход.
// Каждая функция — модуль из features/: { id, title, subtitle, icon, help, mount(container, ctx) → cleanup }.
import { icons, note, esc } from "./icons.js";
import overview from "./features/overview.js";
import serverSwitch from "./features/server-switch.js";
import routing from "./features/routing.js";
import my from "./features/my.js";

const FEATURES = [overview, routing, my, serverSwitch];

const $ = id => document.getElementById(id);
const STORE = { host: "akeenetic.host", user: "akeenetic.user" };

/** Вызов команды Rust; ошибка приходит строкой — превращаем её в Error. */
async function api(cmd, body) {
  try { return await window.__TAURI__.core.invoke(cmd, { body: { ...body, lang: language() } }); }
  catch (e) { throw new Error(typeof e === "string" ? e : (e && e.message) || String(e)); }
}

// Данные текущей сессии.
let session = null;   // { host, user }
let router = null;    // { version, interfaces, backupDir }
let active = null;    // { feature, cleanup }
let busy = false;
let selected = "";

function remember(key) { try { return localStorage.getItem(key) || ""; } catch { return ""; } }
function store(key, value) { try { localStorage.setItem(key, value); } catch { /* приватный режим */ } }

// ---------- вход ----------

function showLogin() {
  $("app").classList.add("hidden");
  $("login").classList.remove("hidden");
  $("pass").value = "";
  if ($("pass").type === "text") $("eye").click();
  $("pass").focus();
  note($("loginMsg"));
  updateTouch();
}

async function connect(creds) {
  router = creds ? await api("connect", creds) : await api("reload");
  if (creds) session = { host: creds.host, user: creds.user };
  const list = router.interfaces;
  const saved = selected || remember("akeenetic.routing.iface");
  selected = (list.find(i => i.name === saved) || list.find(i => i.description === "Amnezia_for_awg") || list[0]).name;
  renderRouterCard();
}

$("eye").onclick = () => {
  const show = $("pass").type === "password";
  $("pass").type = show ? "text" : "password";
  $("eye").textContent = show ? t("hide") : t("show");
  $("eye").setAttribute("aria-pressed", String(show));
  $("pass").focus();
};

function lockLogin(on) {
  for (const el of $("login").querySelectorAll("button, input")) el.disabled = on;
}

const account = () => ({ host: $("host").value.trim(), user: $("user").value.trim() });
let touchRequest = 0;
async function updateTouch() {
  $("httpWarning").classList.toggle("hidden", /^https:\/\//i.test(account().host));
  const request = ++touchRequest;
  $("saveTouch").checked = false;
  for (const id of ["touchLogin", "touchOption", "forgetTouch", "forgetPrompt"]) $(id).classList.add("hidden");
  $("loginBtn").classList.remove("secondary");
  $("loginBtn").textContent = t("signIn");
  $("loginHint").textContent = t("enterTheRouterAdministratorPassword");
  if (!account().host || !account().user) return;
  try {
    const { saved, available } = await api("touch_info", account());
    if (request !== touchRequest) return;
    $("touchLogin").classList.toggle("hidden", !saved || !available);
    $("touchOption").classList.toggle("hidden", !available);
    $("touchOption").lastChild.textContent = saved ? t("updateSavedPassword") : t("savePasswordForTouchId");
    $("forgetTouch").classList.toggle("hidden", !saved);
    if (available) $("loginHint").textContent = t("passwordsAreSavedInKeychain");
    else if (saved) $("loginHint").textContent = t("touchIdIsUnavailableSign");
    if (saved && available) {
      $("loginBtn").textContent = t("signInWithPassword");
      $("loginBtn").classList.add("secondary");
    }
  } catch (e) {
    if (request === touchRequest) $("loginHint").textContent = e.message;
  }
}

$("host").oninput = $("user").oninput = () => { note($("loginMsg")); updateTouch(); };
$("forgetTouch").onclick = () => $("forgetPrompt").classList.remove("hidden");
$("cancelForget").onclick = () => $("forgetPrompt").classList.add("hidden");
$("confirmForget").onclick = async () => {
  lockLogin(true);
  try {
    await api("touch_forget", account());
    await updateTouch();
    note($("loginMsg"), t("passwordRemovedFromKeychain"), "ok");
  } catch (e) { note($("loginMsg"), e.message, "err"); }
  finally { lockLogin(false); }
};

async function login(touch) {
  const btn = $(touch ? "touchLogin" : "loginBtn");
  if (btn.disabled) return;
  const creds = account();
  if (touch) creds.touch = true;
  else {
    creds.password = $("pass").value;
    creds.save = $("saveTouch").checked;
  }
  const html = btn.innerHTML;
  note($("loginMsg"));
  lockLogin(true);
  btn.innerHTML = `<span class="spinner"></span>${t("connecting")}`;
  try {
    await connect(creds);
    $("pass").value = "";
    store(STORE.host, creds.host); store(STORE.user, creds.user);
    $("login").classList.add("hidden");
    $("app").classList.remove("hidden");
    note($("cardMsg"), router.warning ? t("passwordWasNotSaved") + router.warning : "", "warn");
    open(FEATURES[0]);
  } catch (err) {
    note($("loginMsg"), err.message, "err");
    $("loginMsg").scrollIntoView({ block: "nearest" });
  } finally {
    lockLogin(false);
    btn.innerHTML = html;
  }
  if (!$("login").classList.contains("hidden")) $("pass").focus();
}

$("touchLogin").onclick = () => login(true);
$("loginForm").onsubmit = e => { e.preventDefault(); login(false); };

// ---------- боковая панель ----------

function renderRouterCard() {
  const v = router.version;
  $("routerCard").innerHTML = `
    <div class="glyph">${icons.router}</div>
    <div>
      <b title="${esc(v.model)}">${esc(v.model || "Keenetic")}</b>
      <div class="meta"><span class="dot"></span>KeeneticOS ${esc(v.title || v.release)}</div>
      <div class="meta">${esc(session.host || "192.168.1.1")}</div>
    </div>
    <button type="button" class="card-refresh" id="refresh" title="${t('refreshRouterData')} (⌘R)" aria-label="${t('refreshRouterData')}" aria-keyshortcuts="Meta+R">${icons.refresh}</button>`;
  $("refresh").disabled = busy;
  $("refresh").onclick = refresh;
}

/** Перечитывает роутер и заново открывает текущую функцию — без повторного входа. */
async function refresh() {
  if (busy) return;
  note($("cardMsg"));
  $("refresh").classList.add("spin");
  try {
    await task(null, null, async () => {
      await connect(); // карточка перерисуется — крутилка пропадёт вместе со старой кнопкой
      if (active) open(active.feature, active.cleanup?.draft?.());
    });
  } catch (e) {
    note($("cardMsg"), e.message, "err");
  } finally {
    $("refresh")?.classList.remove("spin");
  }
}

function renderNav() {
  $("nav").innerHTML = FEATURES.map(f =>
    `<button type="button" class="nav${active?.feature === f ? " active" : ""}" data-id="${esc(f.id)}"><span class="ic">${f.icon}</span>${esc(f.title)}</button>`
  ).join("");
  for (const b of $("nav").querySelectorAll(".nav[data-id]")) {
    b.onclick = () => { if (!busy && b.dataset.id !== active.feature.id) open(FEATURES.find(f => f.id === b.dataset.id)); };
  }
}

function open(feature, action) {
  if (active?.cleanup) active.cleanup();
  const el = $("feature");
  el.innerHTML = `<div class="feature-head"><h1>${esc(feature.title)}</h1><p>${esc(feature.subtitle)}</p></div><div></div>`;
  active = { feature, cleanup: null };
  active.cleanup = feature.mount(el.lastChild, ctx, action) || null;
  renderNav();
  el.parentElement.scrollTop = 0;
}

/**
 * Действие с загрузкой: на кнопке крутилка и надпись, всё остальное в окне недоступно, пока действие идёт
 * (как при входе). После — всё возвращается как было. `btn` может быть null.
 */
let taskDepth = 0;
async function task(btn, label, fn) {
  const controls = [...document.querySelectorAll("#app button, #app input, #app select, #app textarea")];
  const was = controls.map(c => c.disabled);
  const html = btn ? btn.innerHTML : null;
  taskDepth++;
  controls.forEach(c => { c.disabled = true; });
  document.body.classList.add("working");
  if (btn && label) btn.innerHTML = `<span class="spinner"></span>${esc(label)}`;
  try {
    return await fn();
  } finally {
    taskDepth--;
    controls.forEach((c, i) => { if (c.isConnected) c.disabled = was[i]; });
    if (btn && btn.isConnected && label) btn.innerHTML = html;
    if (!taskDepth) document.body.classList.remove("working");
  }
}

/** Что каркас даёт функциям. */
const ctx = {
  api,
  task,
  get selected() { return selected; },
  select(name) {
    selected = name;
    store("akeenetic.routing.iface", name);
  },
  navigate(id, action) {
    if (!busy && !taskDepth) open(FEATURES.find(f => f.id === id), action);
  },
  get router() { return router; },
  /** Заново читает роутер (после импорта подключения или применения). */
  async reloadRouter() { await connect(); return router; },
  /** Пока идёт применение, нельзя уйти в другую функцию или выйти. */
  setBusy(value) {
    busy = value;
    $("sidebar").classList.toggle("busy", value);
    for (const b of $("nav").querySelectorAll(".nav[data-id]:not(.active)")) b.disabled = value;
    $("logout").disabled = value;
    $("refreshInterface").disabled = value;
    for (const button of $("sidebar").querySelectorAll("[data-lang]")) button.disabled = value;
    if ($("refresh")) $("refresh").disabled = value;
  },
};

// ---------- нижние ссылки ----------

function renderLanguage() {
  document.documentElement.lang = language();
  for (const el of document.querySelectorAll("[data-copy]")) el.textContent = t(el.dataset.copy);
  for (const el of document.querySelectorAll("[data-title]")) el.title = t(el.dataset.title);
  for (const el of document.querySelectorAll("[data-lang]")) {
    el.setAttribute("aria-pressed", String(el.dataset.lang === language()));
  }
  $("refreshInterface").innerHTML = `${icons.refresh}${t("refreshInterface")}`;
  $("openBackups").innerHTML = `${icons.folder}${t("backups")}`;
  $("openHelp").innerHTML = `${icons.help}${t("help")}`;
  $("logout").innerHTML = `${icons.logout}${t("signOut")}`;
  $("eye").textContent = $("pass").type === "text" ? t("hide") : t("show");
}

for (const button of document.querySelectorAll("[data-lang]")) {
  button.onclick = () => {
    if (busy || taskDepth || button.dataset.lang === language()) return;
    chooseLanguage(button.dataset.lang);
    renderLanguage();
    if (active) {
      const draft = active.cleanup?.draft?.();
      renderRouterCard();
      open(active.feature, draft);
    } else {
      const save = $("saveTouch").checked;
      note($("loginMsg"));
      updateTouch();
      $("saveTouch").checked = save;
    }
  };
}

$("refreshInterface").onclick = refresh;

$("openBackups").onclick = async () => {
  note($("cardMsg"));
  try { await task($("openBackups"), t("opening"), () => api("open_backups")); }
  catch (e) { note($("cardMsg"), e.message, "err"); }
};

$("logout").onclick = async () => {
  if (busy) return;
  try { await task($("logout"), t("signingOut"), () => api("logout")); } catch { /* состояние на стороне Rust и так сбросится при следующем входе */ }
  if (active?.cleanup) active.cleanup();
  active = null;
  $("feature").innerHTML = "";
  session = null; router = null; selected = "";
  showLogin();
};

// ---------- справка ----------

function showHelp(show) {
  $("help").classList.toggle("hidden", !show);
  if (show) {
    // Все функции; открытая сейчас — первой.
    const order = [...FEATURES].sort((a, b) => (b === active?.feature) - (a === active?.feature));
    $("helpFeature").innerHTML = order.filter(f => f.help).map(f => `<h3>${esc(f.title)}</h3>${f.help}`).join("");
    $("help").scrollTop = 0;
    $("app").inert = true;
    $("helpClose").focus({ preventScroll: true });
  } else {
    $("app").inert = false;
    $("openHelp").focus();
  }
}
$("openHelp").onclick = () => showHelp(true);
$("helpClose").onclick = () => showHelp(false);
$("help").onclick = e => { if (e.target === $("help")) showHelp(false); };
document.addEventListener("keydown", e => {
  if (e.key === "Escape" && !$("help").classList.contains("hidden")) showHelp(false);
  if (e.metaKey && e.code === "KeyR" && !e.altKey && !e.ctrlKey && !e.shiftKey) {
    e.preventDefault();
    if (!e.repeat && active && !$("app").inert && !taskDepth) $("refresh").click();
  }
});

// ---------- старт ----------

renderLanguage();
const savedHost = remember(STORE.host), savedUser = remember(STORE.user);
if (savedHost) $("host").value = savedHost;
if (savedUser) $("user").value = savedUser;
(savedHost ? $("pass") : $("host")).focus();
updateTouch();
