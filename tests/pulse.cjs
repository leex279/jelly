// Run after cargo build --release with Playwright and its Firefox browser installed.
const { firefox } = require("playwright");
const { execFileSync, spawn } = require("node:child_process");
const { mkdtempSync, rmSync } = require("node:fs");
const { tmpdir } = require("node:os");
const { join, resolve } = require("node:path");
const assert = require("node:assert/strict");
const { once } = require("node:events");

async function test() {
  const bin = resolve(process.env.CARGO_TARGET_DIR || "target", "release", process.platform === "win32" ? "jelly.exe" : "jelly");
  const home = mkdtempSync(join(tmpdir(), "pulse-test-"));
  const env = { ...process.env, JELLY_HOME: home, JELLY_UPDATE_URL: "off", JELLY_URL: "" };
  const server = spawn(bin, ["serve", "--port", "0", "--home", home], { env, windowsHide: true });
  let browser;
  try {
    const [line] = await once(server.stderr, "data");
    const url = String(line).match(/jelly on (http:\/\/127\.0\.0\.1:\d+)/)?.[1];
    assert.ok(url, String(line));
    const cli = (...args) => execFileSync(bin, ["--url", url, "--project", "studio", ...args], {env, windowsHide: true});
    cli("make", "legacy", "--recipe", "plan");
    cli("identity", "Alex");
    cli("make", "script", "--recipe", "plan", "--about", "Review the opening");
    cli("ask", "script", "Which opening?", "--option", "a=Demo", "--option", "b=Story");
    cli("identity", "Sam");
    cli("make", "home:heating", "--recipe", "plan", "--about", "Check heating");
    browser = await firefox.launch({ executablePath: process.env.PULSE_FIREFOX });
    const page = await browser.newPage();
    page.setDefaultTimeout(5000);
    const errors = [];
    page.on("pageerror", e => errors.push(e.message));
    await page.goto(url);
    const version = await (await page.request.get(url + "/api/version")).json();
    const build = page.locator("#buildInfo");
    await build.waitFor();
    if (version.commit) {
      assert.match(version.commit, /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/i);
      assert.ok((await build.getAttribute("title")).includes(version.commit));
    }
    assert.equal(await build.textContent(), "v" + version.version + (version.commit ? " · " + version.commit.slice(0, 7) : ""));
    // The gallery shows compact illustrations. Only opening a card loads its live view.
    await page.click("#studioOpen");
    await page.click('.studioDialog [data-action="tab"][data-value="1"]');
    const recipes = await (await page.request.get(url + "/api/recipes")).json();
    const recipeCards = page.locator('.studioDialog [data-action="recipe"]');
    await recipeCards.first().waitFor();
    assert.equal(await recipeCards.locator("iframe").count(), 0);
    const art = await recipeCards.locator("svg.recipeArt[aria-hidden=true]").evaluateAll(
      nodes => nodes.map(node => node.innerHTML)
    );
    assert.equal(new Set(art).size, recipes.length);
    await page.click('.studioDialog [data-value="network"] svg');
    assert.match(await page.getAttribute("#st-preview", "src"), /preview\/recipe\/network\?/);
    await page.click('.studioDialog [data-action="close"]');
    async function checkFooter() {
      const bounds = await build.boundingBox();
      assert.ok(bounds && Math.abs(bounds.y + bounds.height - page.viewportSize().height) < 20);
    }
    await checkFooter();
    const rows = page.locator("#list .row");
    await rows.nth(2).waitFor();
    assert.equal(await rows.count(), 3);
    await page.click('[data-group="asks"]');
    assert.equal(await rows.count(), 1);
    await page.locator(".row .status.decision .jy-mark").waitFor();
    await page.click(".row .favorite");
    await page.click(".row .dots");
    const actions = page.locator("#menu [data-m]");
    const listActions = await actions.allTextContents();
    await page.keyboard.press("Escape");
    // Sample the motion during the click and popstate events, before a slow
    // browser can finish the transition while the test runner is waiting.
    await page.emulateMedia({ reducedMotion: "no-preference" });
    await page.evaluate(() => {
      window.slides = [];
      function record() {
        const panel = document.getElementById("full");
        const frames = panel.getAnimations()[0]?.effect.getKeyframes();
        if (frames) window.slides.push(frames.map(f => f.transform));
      }
      addEventListener("click", e => { if (e.target.closest(".row")) record(); });
      addEventListener("popstate", record);
    });
    await page.click(".row .open");
    await page.waitForSelector("#full.docked iframe");
    const frame = page.frameLocator("#full iframe");
    await frame.locator("body").waitFor();
    const tab = frame.locator("jelly-asks .tab");
    assert.match(await tab.innerText(), /Jelly .*1 decision needed/);
    await tab.click();
    assert.equal(await tab.getAttribute("aria-expanded"), "false");
    await page.click("#fmeta .decision");
    await frame.locator('jelly-asks .tab[aria-expanded=true]').waitFor();
    await page.click("#fmenu");
    assert.deepEqual(await actions.allTextContents(), listActions);
    await page.keyboard.press("ArrowDown");
    assert.equal(await page.evaluate(() => document.activeElement.dataset.m), "duplicate");
    await page.keyboard.press("Escape");
    assert.ok(await page.locator("#fmenu").evaluate(el => el === document.activeElement));
    await page.click("#fmenu");
    await page.click('[data-m="remove"]');
    await page.waitForSelector('[data-m="confirm"]');
    await page.click('[data-m="back"]');
    await page.click('[data-m="owner"]');
    await page.waitForSelector("#house[open]");
    await page.click("#dismiss");
    assert.equal(await page.getAttribute("#ffav", "aria-pressed"), "true");
    await page.click("#ffav");
    assert.equal(await page.getAttribute("#ffav", "aria-pressed"), "false");
    await page.click("#ffav");
    await frame.locator("body").evaluate(el => el.dataset.test = "preserved");
    const divider = page.getByRole("separator", {name: "Jelly preview width"});
    const width = () => page.locator("#full").evaluate(el => el.offsetWidth);
    async function dragBy(dx) {
      const box = await divider.boundingBox();
      const x = box.x + box.width / 2, y = box.y + box.height / 2;
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + dx, y, {steps: 6});
      await page.mouse.up();
    }
    await page.setViewportSize({width: 1280, height: 800});
    await divider.focus();
    await page.locator("#full").evaluate(el => Promise.all(el.getAnimations().map(a => a.finished)));
    assert.equal(await width(), 538);
    await dragBy(-120);
    assert.equal(await width(), 658);
    await dragBy(60);
    assert.equal(await width(), 598);
    await divider.press("ArrowLeft");
    assert.equal(await width(), 622);
    const logo = () => page.locator(".identity").evaluate(el => ({
      background: getComputedStyle(el).backgroundColor,
      text: getComputedStyle(el.querySelector(".word")).color
    }));
    await page.emulateMedia({colorScheme:"light"});
    const splitLogo = await logo();
    assert.equal(splitLogo.background, await page.locator("#rail").evaluate(el => getComputedStyle(el).backgroundColor));
    await page.click("#expand");
    assert.ok(await divider.isHidden());
    assert.deepEqual(await logo(), {
      background: "rgba(0, 0, 0, 0)",
      text: await page.locator(".top").evaluate(el => getComputedStyle(el).color)
    });
    await page.click("#theme");
    assert.deepEqual(await logo(), splitLogo);
    await page.click("#theme");
    assert.equal(await frame.locator("body").getAttribute("data-test"), "preserved");
    await page.click("#expand");
    assert.deepEqual(await logo(), splitLogo);
    assert.equal(await width(), 622);
    await page.click("#back");
    await page.waitForSelector("#full", {state:"hidden"});
    const slides = await page.evaluate(() => window.slides);
    assert.equal(slides.length, 2);
    assert.deepEqual(slides[0], ["translateX(538px)", "translateX(0px)"]);
    assert.deepEqual(slides[1], ["translateX(0px)", "translateX(622px)"]);
    // Reopen while closing. The old exit callback must leave the new frame alone.
    await page.click(".row .open");
    await page.evaluate(() => new Promise(resolve => {
      addEventListener("popstate", () => {
        document.querySelector(".row .open").click();
        resolve();
      }, {once:true});
      history.back();
    }));
    await page.waitForSelector("#full.docked:not([inert]) iframe");
    await page.locator("#full").evaluate(el => Promise.all(el.getAnimations().map(a => a.finished)));
    assert.equal(await page.locator("#full iframe").count(), 1);
    await page.click("#back");
    await page.waitForSelector("#full", {state:"hidden"});
    await page.reload();
    await page.click('[data-name="studio:script"] .open');
    await divider.waitFor();
    assert.equal(await width(), 622);
    await page.setViewportSize({width: 1071, height: 800});
    await divider.press("End");
    assert.equal(await width(), 519);
    await divider.press("Home");
    assert.equal(await width(), 390);
    await divider.dblclick();
    assert.equal(await width(), 468);
    await page.setViewportSize({width: 1920, height: 800});
    assert.equal(await width(), 768);
    await page.setViewportSize({width: 390, height: 800});
    assert.ok(await divider.isHidden());
    assert.equal(await width(), 390);
    await page.click("#fmenu");
    const sheet = await page.locator("#menu").boundingBox();
    assert.equal(sheet.width, 390);
    assert.equal(sheet.y + sheet.height, 800);
    assert.ok(await page.locator(".fbar").evaluate(el => el.offsetHeight < 120 && el.scrollWidth <= el.clientWidth));
    await page.click('[data-m="close"]');
    await page.setViewportSize({width: 1280, height: 800});
    assert.equal(await width(), 538);
    await page.click("#back");
    await page.waitForSelector("#full", {state:"hidden"});
    await page.click('[data-group="star"]');
    assert.equal(await rows.count(), 1);
    await page.reload();
    await rows.nth(2).waitFor();
    assert.equal(await page.locator('.favorite[aria-pressed=true]').count(), 1);
    await page.selectOption("#owners", "Alex");
    assert.equal(await rows.count(), 1);
    await page.click("#clear");
    await page.click('.columns [data-sort="Jelly"]');
    assert.equal(await rows.first().getAttribute("data-name"), "home:heating");
    await page.click(".row .open");
    await page.keyboard.press("ArrowDown");
    await page.waitForURL(/#studio:legacy$/);
    await page.click("#theme");
    await page.click("#back");
    await page.waitForSelector("#full", {state:"hidden"});
    for (const width of [320, 390, 768, 1024, 1280]) {
      await page.setViewportSize({width, height:800});
      if (width === 390) {
        await page.click("#navigation");
        await checkFooter();
        await page.click("#fold");
        await page.click("#shade", {position: {x: 350, y: 80}});
        await page.locator("#rail").waitFor({state:"hidden"});
        await page.emulateMedia({ reducedMotion: "reduce" });
        await page.click("#navigation");
        assert.equal(await page.locator("#rail").evaluate(el => el.getAnimations().length), 0);
        await page.click("#navigation");
        assert.ok(await page.locator("#rail").isHidden());
      }
      assert.ok(await page.evaluate(() => ["list","app"].every(id => {
        const el = document.getElementById(id);
        return el.scrollWidth <= el.clientWidth + 1;
      })), "horizontal overflow at " + width);
    }
    await page.click(".row .open");
    assert.equal(await page.locator("#full").evaluate(el => el.getAnimations().length), 0);
    await page.click("#back");
    await page.waitForSelector("#full", {state:"hidden"});
    await page.click('[data-name="studio:legacy"] .dots');
    await page.click('[data-m="archive"]');
    await page.waitForSelector('[data-name="studio:legacy"]', {state:"detached"});
    await page.click('[data-group="archive"]');
    await page.click('[data-name="studio:legacy"] .dots');
    await page.click('[data-m="keep"]');
    await page.waitForSelector('[data-name="studio:legacy"]', {state:"detached"});
    await page.goto(url + "/p/studio#studio:script");
    await page.waitForSelector("#full:not(.docked) iframe");
    await page.click("#back");
    await page.waitForSelector("#full", {state:"hidden"});
    assert.equal(await rows.count(), 2);
    cli("make", "live", "--recipe", "plan");
    await rows.nth(2).waitFor();
    await page.setViewportSize({width: 1280, height: 360});
    const scrollAreas = () => page.evaluate(() => ["railItems", "list"].map(id => {
      const el = document.getElementById(id);
      el.scrollTop = el.scrollHeight;
      const style = getComputedStyle(el);
      return { top: el.scrollTop, overflow: el.scrollWidth - el.clientWidth, color: style.scrollbarColor };
    }));
    const [rail, list] = await scrollAreas();
    assert.ok(rail.top > 0 && list.top > 0);
    for (const area of [rail, list]) {
      // Headless Firefox forces scrollbar-width:none even on a scrollable element.
      assert.ok(area.overflow <= 1);
      assert.match(area.color, /transparent|rgba\(0, 0, 0, 0\)$/);
    }
    await page.click("#theme");
    const [otherRail, otherList] = await scrollAreas();
    assert.equal(otherRail.color, rail.color);
    assert.notEqual(otherList.color, list.color);
    await checkFooter();
    const development = "1234567890".repeat(4);
    await page.route("**/api/version", route => route.fulfill({ json: {
      ...version, install:"source", commit:"a".repeat(40), latest:null, newer:true, development
    } }));
    await page.reload();
    const update = page.locator("#update");
    await update.waitFor();
    assert.match(await update.innerText(), /aaaaaaa → 1234567/);
    assert.equal(await update.locator("[data-update]").count(), 0);
    await update.locator("[data-later]").click();
    assert.equal(await page.evaluate(() => localStorage.getItem("jelly.later")), development);
    await page.unroute("**/api/version");
    await page.route("**/api/version", route => route.fulfill({ json: {...version, commit: null} }));
    await page.reload();
    await build.waitFor();
    assert.equal(await build.textContent(), "v" + version.version);
    // A view that draws its own decision gets a jump control, never a duplicate card.
    await page.goto(url + "/j/studio:script/");
    await page.locator("jelly-asks .tab").waitFor();
    await page.evaluate(() => {
      const section = document.createElement("section");
      section.dataset.ask = jelly.person.asks[0].id;
      section.innerHTML = '<button id="choice">Choose</button>';
      document.body.append(section);
    });
    await page.click("jelly-asks .jump");
    assert.equal(await page.locator("jelly-asks .c").count(), 0);
    assert.equal(await page.evaluate(() => document.activeElement.id), "choice");
    await page.evaluate(() => jelly.person.answer(jelly.person.asks[0].id, { option: "a" }));
    await page.waitForSelector("jelly-asks .jump", {state:"hidden"});
    assert.deepEqual(errors, []);
  } finally {
    await browser?.close();
    if (server.exitCode === null) {
      const closed = once(server, "exit");
      server.kill();
      await closed;
    }
    rmSync(home, {recursive:true, force:true});
  }
}
test().catch(error => { console.error(error); process.exitCode = 1; });
