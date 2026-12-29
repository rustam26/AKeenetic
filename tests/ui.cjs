// Run npm test with Chrome installed.
const { chromium } = require("playwright-core");
const assert = require("node:assert/strict");

async function scenario(browser, width, height, colorScheme, lang) {
  const en = lang === "en";
  const other = en ? "ru" : "en";
  const page = await browser.newPage({ viewport: { width, height }, colorScheme, locale: en ? "en-US" : "ru-RU" });
  const errors = [];
  page.on("pageerror", e => errors.push(e));
  page.setDefaultTimeout(2000);
  await page.route("**/*", route => {
    const file = new URL(route.request().url()).pathname.slice(1);
    return /^(features\/)?[a-z.-]+$/.test(file) ? route.fulfill({ path: "src/" + file }) : route.abort();
  });
  await page.addInitScript(() => {
    const interfaces = ["Home", "Work"].map((description, i) => ({
      name: "Wireguard" + i, description, routes: i ? 4 : 910, domains: 609,
      lists: 3, peers: 1, endpoint: "vpn.example:1234", policyOk: true, isp: "ISP"
    }));
    let saved = false, cancel = true, localYaml = null, tokenSaved = false;
    window.__TAURI__ = { core: { invoke: async (cmd, { body }) => {
      if (body.lang !== document.documentElement.lang) throw Error("Language mismatch");
      const en = body.lang === "en";
      if (cmd === "touch_info") return { available: body.user === "admin", saved };
      if (cmd === "touch_forget") { saved = false; return {}; }
      if (cmd === "connect" || cmd === "reload") {
        if (body.save && body.password === "fixture") saved = true;
        if (body.touch && ("password" in body || !saved)) throw Error("Invalid biometric request");
        if (body.touch && cancel) { cancel = false; throw Error(en ? "Cancelled" : "Отменено"); }
        return { interfaces, version: { model: "Keenetic Giga", title: "5.2", awg2: true, tested: innerWidth === 960 } };
      }
      if (cmd === "routing_state") return { interfaces };
      if (cmd === "my_list") return { items: [] };
      if (cmd === "status") return { status: { handshake: body.interface === "Wireguard1" ? null : 12, rx: 4096, tx: 1024 } };
      if (cmd === "my_presets") return {
        source: "builtin", shared: [{ id: "openai", title: en ? "ChatGPT and Codex" : "ChatGPT и Codex", description: "", domains: ["chatgpt.com"], subnets: [] }],
        local: localYaml ? [{ id: "custom", title: "Custom", description: "", domains: ["custom.example"], subnets: [] }] : [],
      };
      if (cmd === "services_refresh") {
        if (!tokenSaved) throw Error("GitHub offline");
        return { source: "cache", updated: 1700000000000, shared: [
          { id: "test", title: "Example Service", domains: ["example.org"], subnets: [] }
        ], local: [] };
      }
      if (cmd === "services_edit") {
        if (body.yaml === "invalid") throw Error("YAML error");
        if (body.yaml) localYaml = body.yaml;
        return { yaml: localYaml };
      }
      if (cmd === "services_token") {
        if (body.action === "save") tokenSaved = !!body.token;
        if (body.action === "remove") tokenSaved = false;
        return { saved: tokenSaved };
      }
      if (cmd === "preset_add") {
        if (body.expected?.id !== "custom" || !localYaml) throw Error("Wrong service");
        return { items: [{ ...body.expected, kind: "service", preset: "custom", interface: body.interface, label: "Custom", values: [] }] };
      }
      if (cmd === "my_check") {
        if (body.interface !== "Wireguard1" || body.id !== "1") throw Error("Неверное правило");
        if (window.offline) throw Error(en ? "Router unavailable" : "Роутер недоступен");
        return { commands: ["bind"], bind_domains: 7, existing_domains: ["example.org"], missing_domains: [], missing_routes: [] };
      }
      if (cmd === "my_restore" && body.expected.bind_domains === 7) {
        return { commands: [], bind_domains: 0, missing_domains: [], missing_routes: [] };
      }
      if (cmd === "my_add") return { items: [{ interface: body.interface, kind: "domain", label: body.text, id: "1" }] };
      if (cmd === "routing_catalog") return Array.from({ length: 24 }, (_, i) => ({
        name: i ? "group" + i : "ai", domains: [i ? "test.example" : "chatgpt.com"], subnets: 1
      }));
      if (cmd === "routing_plan") {
        if (window.mode === "partialCurrent") return { steps:0, skippedDomains:["snapchat-com"], summary:{} };
        if (window.mode === "current") return { steps: 0, summary: {} };
        const counts = { now: 1, add: 2, del: 0, total: 3 };
        return { planId: 77, skippedDomains: window.partial ? ["snapchat-com"] : [], policyOk: true, summary: { routes: { ...counts, now: 910, total: window.mass ? 12 : 912, del: window.mass ? 900 : 0 }, domains: counts, dns: counts, lists: 1 },
          stages: [{ stage: en ? "Subnets" : "Подсети", count: 1 }, { stage: en ? "Saving" : "Сохранение", count: 1 }], steps: 2, commands: ["test"] };
      }
      if (["routing_step", "routing_save", "routing_cancel", "step"].includes(cmd) && body.planId !== 77) throw Error("Wrong plan");
      if (cmd === "routing_step") {
        if (window.partial && !body.acceptSkipped) throw Error("missing confirmation");
        if (window.mode === "error") throw Error(en ? "Offline" : "Нет связи");
        return { ok: true, stage: body.index ? (en ? "Saving" : "Сохранение") : (en ? "Subnets" : "Подсети"), checkpoint: !body.index };
      }
      if (cmd === "routing_ping") return { ms: window.mode === "pause" ? 4100 : 50 };
      if (cmd === "routing_cancel" || cmd === "routing_save") return {};
      if (cmd === "detect") return { ok: true, newAwg: true, fromApp: true };
      if (cmd === "plan") return { planId: 77,
        rows: (en ? ["Server", "Key", "Obfuscation", "MTU", "Address", "Peer", "Connection", "Preshared key"] : ["Сервер", "Ключ", "Маскировка", "MTU", "Адрес", "Пир", "Подключение", "Общий ключ"])
          .map(label => ({ label, old: en ? "old" : "старый", new: en ? "new" : "новый", changed: true })),
        commands: ["test", "system configuration save"], dns: "1.1.1.1"
      };
      if (cmd === "step") return { ok: true };
      if (cmd === "logout") return {};
      throw Error(cmd);
    } } };
  });
  await page.goto("http://localhost/index.html");
  const click = s => page.click(s);
  const field = name => page.locator('[data-r="' + name + '"]');
  assert.ok(await page.isVisible("#httpWarning"));
  assert.equal(await page.locator("html").getAttribute("lang"), lang);
  await click(`#login [data-lang=${other}]`);
  await page.reload();
  await page.getByText(en ? "Адрес роутера" : "Router address", { exact: true }).waitFor();
  await click(`#login [data-lang=${lang}]`);
  await page.fill("#host","https://router.example");
  assert.equal(await page.isVisible("#httpWarning"),false);
  await page.fill("#host","192.168.1.1");
  await click("#loginBtn");
  assert.equal(await page.locator("h1:visible").innerText(), en ? "Overview" : "Обзор");
  const card = await page.locator("#routerCard").innerText();
  assert.match(card, /Keenetic Giga\s+KeeneticOS 5\.2\s+192\.168\.1\.1/);
  assert.doesNotMatch(card, /Проверено|Не проверялась/i);
  await page.getByText(en ? "VPN connected" : "VPN работает", { exact: true }).waitFor();
  await click(`#app [data-lang=${other}]`);
  await page.getByText(en ? "VPN работает" : "VPN connected", { exact: true }).waitFor();
  await click("#openHelp");
  if (!en) assert.doesNotMatch(await page.locator("#help").innerText(), /[а-яё]/i);
  await page.keyboard.press("Escape");
  await click(`#app [data-lang=${lang}]`);
  await field("iface").selectOption("Wireguard1");
  await page.getByText(en ? "No connection data" : "Нет данных о связи", { exact: true }).waitFor();
  await page.getByText(en ? "Add Website" : "Добавить сайт", { exact: true }).click();
  assert.equal(await field("iface").inputValue(), "Wireguard1");
  await click('[data-tab="service"]');
  await page.getByText(en ? "ChatGPT and Codex" : "ChatGPT и Codex", {exact:true}).waitFor();
  assert.doesNotMatch(await page.locator("#feature").innerText(), /Alif|Алиф/i);
  await field("sync").click();
  await page.getByText("GitHub offline").waitFor();
  assert.ok(await field("presets").isVisible());
  await field("tokenSettings").click();
  await field("token").fill("fixture");
  await field("saveToken").click();
  await field("removeToken").waitFor();
  assert.equal(await field("token").inputValue(),"");
  await field("sync").click();
  await page.getByText("Example Service").waitFor();
  assert.match(await field("source").innerText(),/GitHub/);
  await field("removeToken").click();
  await field("removeToken").waitFor({state:"hidden"});
  await field("createService").click();
  assert.equal(await page.locator(".main").evaluate(el => el.scrollTop),0);
  assert.ok((await field("saveYaml").boundingBox()).y + 35 <= height);
  await click(`#app [data-lang=${other}]`);
  await click(`#app [data-lang=${lang}]`);
  assert.match(await field("yaml").inputValue(), /services:\s+- id: my-service/);
  await field("cancelYaml").click();
  await field("openYaml").click();
  await field("yaml").fill("invalid");
  await field("saveYaml").click();
  await page.getByText("YAML error").waitFor();
  await field("yaml").fill("services:\n  - id: custom\n    name: Custom\n    domains: [custom.example]");
  await field("saveYaml").click();
  await field("localPresets").getByRole("button").click();
  await page.locator(".my-row").getByText("Custom").waitFor();
  await field("addRule").click();
  await field("addText").fill("example.org");
  await click(`#app [data-lang=${other}]`);
  await click(`#app [data-lang=${lang}]`);
  await click('[data-id="my"]');
  assert.equal(await field("addText").inputValue(), "example.org");
  await click('[data-r="addBtn"]');
  await page.locator(".my-row").getByText("example.org").waitFor();
  await page.getByRole("button", { name: en ? "Check" : "Проверить", exact: true }).click();
  await page.getByText(en ? /entire akeenetic-my list.*7/ : /Весь список.*7/).waitFor();
  await page.getByRole("button", { name: en ? "Restore" : "Восстановить", exact: true }).click();
  await page.getByText(en ? /Rule verified/ : /Правило подтверждено/).waitFor();
  assert.equal(await page.getByRole("button", { name: en ? "Restore" : "Восстановить" }).count(), 0);
  await page.evaluate(() => window.offline = true);
  await page.getByRole("button", { name: en ? "Check" : "Проверить", exact: true }).click();
  await page.getByText(en ? "Router unavailable" : "Роутер недоступен").waitFor();
  assert.equal(await page.getByText(en ? /Rule verified/ : /Правило подтверждено/).count(), 0);
  await click("#openHelp");
  assert.equal(await page.locator("#help").evaluate(n => n.scrollTop), 0);
  await page.keyboard.press("Escape");
  await click('[data-id="routing"]');
  assert.equal(await field("search").isVisible(), false);
  await page.evaluate(() => { window.partial = true; window.mass = true; });
  await field("check").click();
  await page.getByText(/snapchat-com/).waitFor();
  await field("acceptRemoval").check();
  assert.ok(await field("apply").isDisabled());
  await field("acceptSkipped").check();
  assert.ok(await field("apply").isEnabled());
  await field("back").click();
  await page.evaluate(() => window.mass = false);
  await field("check").click();
  assert.ok(await field("apply").isDisabled());
  await field("acceptSkipped").check();
  await field("apply").click();
  await page.getByText(en ? /Domains skipped: 1/ : /Пропущено доменов: 1/).waitFor();
  await field("done").click();
  await page.evaluate(() => {window.mode = "partialCurrent"; window.partial = false;});
  await field("check").click();
  await field("checkMsg").getByText(/snapchat-com/).waitFor();
  assert.equal(await page.getByText(en ? /Up to date/ : /Всё актуально/).count(),0);
  await page.evaluate(() => window.mode = "");
  await page.evaluate(() => window.mass = true);
  await page.getByRole("button", { name: en ? "Check for Updates" : "Проверить обновления" }).click();
  await field("apply").waitFor();
  assert.ok(await field("apply").isDisabled());
  await field("acceptRemoval").check();
  assert.ok(await field("apply").isEnabled());
  await page.evaluate(() => window.mass = false);
  await field("back").click();
  await page.getByRole("button", { name: en ? "Configure Groups" : "Настроить группы" }).click();
  await page.getByText(en ? "Selected" : "Выбранные", { exact: true }).click();
  assert.equal(await page.locator(".grow:visible").count(), 1);
  await page.getByText(en ? "All" : "Все", { exact: true }).click();
  await field("search").fill("chatgpt.com");
  assert.equal(await page.locator(".grow:visible").count(), 1);
  await field("search").fill("");
  const visible = async name => {
    const rect = await field(name).boundingBox();
    assert.ok(rect && rect.y >= 0 && rect.y + rect.height <= height, name);
    assert.ok(await field(name).evaluate(el => {
      const r = el.getBoundingClientRect();
      return el.contains(document.elementFromPoint(r.left + r.width / 2, r.bottom - 3));
    }), name + " is covered");
  };
  await visible("check");
  await page.locator(".grow").last().scrollIntoViewIfNeeded();
  assert.equal(await page.locator(".main").evaluate(el => el.scrollHeight - el.clientHeight), 0);
  await visible("check");
  await page.locator(".grow").last().click();
  await click('[data-r="check"]');
  await visible("apply");
  assert.ok(await field("diff").evaluate(el => el.scrollHeight <= el.clientHeight));
  await click('[data-r="apply"]');
  await page.getByText(en ? /Router updated/ : /Роутер обновлён/).waitFor();
  await visible("done");
  await field("done").click();
  await field("iface").waitFor();
  await page.evaluate(() => window.mode = "current");
  await field("check").click();
  await page.getByText(en ? /Up to date/ : /Всё актуально/).waitFor();
  assert.equal(await field("apply").isVisible(), false);
  for (const action of ["go", "keep", "drop", "error"]) {
    await page.evaluate(mode => window.mode = mode, action === "error" ? "error" : "pause");
    await field("check").click();
    await field("apply").click();
    if (action !== "error") {
      await field("go").waitFor();
      assert.equal(await field("bar").evaluate(el => el.style.width), "50%");
      for (const name of ["go", "keep", "drop", "pauseHint"]) await visible(name);
      await field(action).click();
    }
    await field("done").waitFor();
    await visible("done");
    await visible("runMsg");
    if (action === "error") assert.match(await field("runMsg").innerText(), en ? /Offline/ : /Нет связи/);
    await field("done").click();
  }
  await click('[data-id="server-switch"]');
  assert.equal(await field("iface").inputValue(), "Wireguard1");
  await click('[data-r="next1"]');
  await field("conf").fill("vpn://test");
  await click(`#app [data-lang=${other}]`);
  await click(`#app [data-lang=${lang}]`);
  assert.equal(await field("conf").inputValue(), "vpn://test");
  await field("srcBox").waitFor();
  await visible("source");
  await visible("planBtn");
  await click('[data-r="planBtn"]');
  await visible("apply");
  await click('[data-r="apply"]');
  await page.getByText(en ? "Connection active" : "Подключение работает", { exact: true }).waitFor();
  assert.equal(await page.locator(".main").evaluate(n => n.scrollWidth <= n.clientWidth), true);
  await click("#logout");
  await page.locator("#loginBtn").waitFor();
  await page.fill("#pass", "fixture");
  await click("#eye");
  assert.equal(await page.locator("#eye").innerText(), en ? "Hide" : "Скрыть");
  await click("#eye");
  assert.equal(await page.locator("#pass").getAttribute("type"), "password");
  await page.check("#saveTouch");
  await click("#loginBtn");
  await click("#logout");
  assert.equal(await page.inputValue("#pass"), "");
  await click("#touchLogin");
  await page.getByText(en ? "Cancelled" : "Отменено").waitFor();
  assert.ok(await page.isVisible("#loginBtn"));
  await click("#touchLogin");
  await click("#refresh");
  await click("#logout");
  await click("#forgetTouch");
  await click("#confirmForget");
  await page.locator("#touchLogin").waitFor({ state: "hidden" });
  assert.ok(await page.isVisible("#saveTouch"));
  await page.fill("#user", "guest");
  await page.locator("#saveTouch").waitFor({ state: "hidden" });
  assert.ok(await page.isVisible("#loginBtn"));
  assert.deepEqual(errors, []);
  await page.close();
  console.log(lang, width, colorScheme, "OK");
}

(async () => {
  const browser = await chromium.launch({ channel: "chrome", args: ["--disable-background-networking"] });
  try {
    for (const lang of ["ru", "en"]) {
      await scenario(browser, 960, 720, "light", lang);
      await scenario(browser, 760, 560, "dark", lang);
    }
  } finally { await browser.close(); }
})();
