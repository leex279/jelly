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
    const rows = page.locator("#list .row");
    await rows.nth(2).waitFor();
    assert.equal(await rows.count(), 3);
    await page.click('[data-group="asks"]');
    assert.equal(await rows.count(), 1);
    await page.click(".favorite");
    await page.click(".row .open");
    await page.waitForSelector("#full.docked iframe");
    const frame = page.frameLocator("#full iframe");
    await frame.locator("body").waitFor();
    await frame.locator("body").evaluate(el => el.dataset.test = "preserved");
    await page.click("#expand");
    assert.equal(await frame.locator("body").getAttribute("data-test"), "preserved");
    await page.click("#expand");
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
        await page.click("#fold");
        await page.click("#shade", {position: {x: 350, y: 80}});
        assert.ok(await page.locator("#rail").isHidden());
      }
      assert.ok(await page.evaluate(() => ["list","app"].every(id => {
        const el = document.getElementById(id);
        return el.scrollWidth <= el.clientWidth + 1;
      })), "horizontal overflow at " + width);
    }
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
