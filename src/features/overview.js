import { t } from "../locale.js";
import { icons, esc } from "../icons.js";
import { handshake, size } from "../traffic.js";

function mount(root, ctx) {
  root.innerHTML = `
    <div class="vpn-line">
      <select data-r="iface" aria-label="${t('vpnConnection')}">${ctx.router.interfaces.map(i =>
        `<option value="${esc(i.name)}">${esc(i.description || i.name)} · ${esc(i.name)}</option>`).join("")}</select>
      <button class="secondary" data-r="refresh">${icons.refresh} ${t("check")}</button>
    </div>
    <section class="vpn-summary" aria-live="polite">
      <div><span data-r="endpoint"></span><h2 data-r="status"></h2><span data-r="time"></span></div>
      <div class="emblem">${icons.shield}</div>
    </section>
    <div class="stats panel">
      <button data-to="routing"><b data-r="routes"></b>${t("routes")}</button>
      <button data-to="routing"><b data-r="domains"></b>${t("domains")}</button>
      <button data-to="my"><b data-r="rules"></b>${t("myRules")}</button>
    </div>
    <div class="hint" data-r="notice" role="status"></div>
    <h3>${t("quickActions")}</h3>
    <div class="shortcuts panel">
      <button data-to="routing">${icons.refresh} ${t("updateRoutes")}</button>
      <button data-to="my" data-action="add">${icons.plus} ${t("addWebsite")}</button>
      <button data-to="server-switch">${icons.swap} ${t("switchServer")}</button>
    </div>`;
  const r = name => root.querySelector(`[data-r="${name}"]`);
  const iface = r("iface");
  iface.value = ctx.selected;
  for (const b of root.querySelectorAll("[data-to]")) {
    b.onclick = () => ctx.navigate(b.dataset.to, b.dataset.action);
  }
  let request = 0;
  async function refresh() {
    const current = ++request;
    const name = iface.value;
    ctx.select(name);
    const info = ctx.router.interfaces.find(i => i.name === name);
    r("endpoint").textContent = name;
    r("status").textContent = t("checkingConnection");
    for (const key of ["time", "notice"]) r(key).textContent = "";
    for (const key of ["rules", "domains", "routes"]) r(key).textContent = "—";
    const [peer, routing, mine] = await Promise.allSettled([
      ctx.api("status", { interface: name }), ctx.api("routing_state"), ctx.api("my_list")
    ]);
    if (current !== request || !root.isConnected) return;
    const vpn = routing.value?.interfaces.find(i => i.name === name);
    const status = peer.value?.status;
    const seconds = handshake(status);
    const single = (vpn || info).peers === 1;
    r("endpoint").textContent = single ? (vpn || info).endpoint || name : name;
    r("status").textContent = !single || seconds === null ? t("noConnectionData")
      : seconds < 180 && status.online !== false ? t("vpnConnected") : t("connectionNotConfirmed");
    r("time").textContent = single && seconds !== null
      ? t("lastHandshake0SAgo", seconds, size(status.rx), size(status.tx))
      : single ? t("tryCheckingAgain") : t("thisCheckRequiresExactlyOne");
    if (vpn) {
      r("routes").textContent = vpn.routes;
      r("domains").textContent = vpn.domains;
    }
    if (mine.value) r("rules").textContent = mine.value.items.filter(i => i.interface === name).length;
    r("notice").textContent = [peer, routing, mine].find(x => x.reason)?.reason.message ||
      (!vpn ? t("refreshTheRouterData") : !vpn.policyOk ? t("checkConnectionPrioritiesInRouting") : "");
  }
  iface.onchange = refresh;
  r("refresh").onclick = refresh;
  refresh();
}

export default {
  id: "overview", get title() { return t("overview"); }, get subtitle() { return t("statusOfYourSelectedVpn"); },
  icon: icons.home, mount,
  get help() { return `<p>${t("overviewHelp")}</p>`; },
};
