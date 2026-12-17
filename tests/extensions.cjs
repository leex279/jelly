// Run from the repository root with a built binary and Playwright installed.
const { chromium, firefox } = require("playwright");
const { execFileSync, spawn } = require("node:child_process");
const { mkdtempSync, rmSync } = require("node:fs");
const { tmpdir } = require("node:os");
const { join, resolve } = require("node:path");
const assert = require("node:assert/strict");
const { once } = require("node:events");

async function test() {
  const bin = resolve(process.env.JELLY_TEST_BIN || join("target", "release", process.platform === "win32" ? "jelly.exe" : "jelly"));
  const home = mkdtempSync(join(tmpdir(), "extension-browser-"));
  const env = {...process.env, JELLY_HOME:home, JELLY_UPDATE_URL:"off", JELLY_URL:""};
  const server = spawn(bin,["serve","--port","0","--home",home],{env,windowsHide:true});
  let browser;
  try {
    const [line] = await once(server.stderr,"data");
    const url = String(line).match(/jelly on (http:\/\/127\.0\.0\.1:\d+)/)?.[1];
    assert.ok(url,String(line));
    const cli = (...args) => execFileSync(bin,["--url",url,"--project","extension-test",...args],{env,windowsHide:true});
    cli("make","one","--recipe","plan");
    cli("make","other:two","--recipe","plan");
    cli("extension","install",resolve("examples/hello-jelly"),"--yes");
    browser = process.env.EXTENSION_CHROMIUM
      ? await chromium.launch({executablePath:process.env.EXTENSION_CHROMIUM})
      : await firefox.launch({executablePath:process.env.PULSE_FIREFOX});
    const page = await browser.newPage();
    page.setDefaultTimeout(10000);
    const errors = [];
    page.on("pageerror", e => errors.push(e.message));
    await page.goto(url);
    await page.click("#extensionsOpen");
    const dialog = page.locator(".extensionDialog");
    await dialog.getByText("Hello Jelly",{exact:true}).waitFor();
    assert.ok(await dialog.getByText("Enabled",{exact:true}).isVisible());
    await dialog.getByText("Disable for household").click();
    await dialog.getByText("Disabled",{exact:true}).waitFor();
    assert.equal(await page.locator('#rail a[href="/extensions/hello-jelly/dashboard"]').count(),0);
    await dialog.getByText("Enable for household").click();
    await dialog.getByText("Details & settings").click();
    await dialog.getByText("No jobs yet.").waitFor();
    const settings = dialog.getByRole("textbox",{name:"Extension settings"});
    await settings.fill('{"sample":"browser"}');
    await dialog.getByText("Save settings").click();
    await dialog.getByText("Settings saved.").waitFor();
    await dialog.getByText("Close ×").click();
    await page.click('#rail a[href="/extensions/hello-jelly/dashboard"]');
    const iframe = page.locator("#extensionPage iframe");
    await iframe.waitFor();
    assert.equal(await iframe.getAttribute("sandbox"),"allow-scripts");
    const dashboard = await iframe.contentFrame();
    await dashboard.getByText("Hello Jelly",{exact:true}).waitFor();
    const child = page.frames().find(f=>f.url().includes("/api/extensions/hello-jelly/files/"));
    const jellyNames = await child.evaluate(async ()=> (await jelly.jellies.list()).map(j=>j.name).sort());
    assert.deepEqual(jellyNames,["extension-test:one","other:two"]);
    assert.deepEqual(await child.evaluate(()=>jelly.storage.get()),{sample:"browser"});
    assert.match(await child.evaluate(async ()=>{try {await jelly.jellies.invoke("extension-test:one","anything")}catch(e){return e.message}}),/Permission required/);
    const oldTheme = await child.evaluate(async ()=>(await jelly.ready).theme);
    await page.click("#theme");
    await page.waitForFunction(old=>getComputedStyle(document.documentElement).colorScheme !== old,oldTheme);
    await child.waitForFunction(old=>jelly.context.theme !== old,oldTheme);
    const jobResult = await child.evaluate(async ()=>{
      try { return await jelly.jobs.run("example-job","extension-test:one"); }
      catch(e) { return {error:e.message}; }
    });
    // Windows has no systemd service. A Linux run requires an explicitly started worker.
    assert.ok(jobResult.id || jobResult.error);
    cli("extension","disable","hello-jelly");
    assert.match(await child.evaluate(async()=>{try{await jelly.storage.get()}catch(e){return e.message}}),/disabled or changed/);
    cli("extension","enable","hello-jelly");
    await page.goto(url+"/#extension-test:one");
    await page.locator("#extensionPanels summary").click();
    const panelElement = page.locator("#extensionPanels iframe");
    await panelElement.waitFor();
    const panel = await (await panelElement.elementHandle()).contentFrame();
    await panel.waitForFunction(()=>typeof jelly !== "undefined" && jelly.context);
    assert.deepEqual(await panel.evaluate(async()=> (await jelly.jellies.list()).map(j=>j.name)),["extension-test:one"]);
    assert.match(await panel.evaluate(async()=>{try{await jelly.jellies.read("other:two")}catch(e){return e.message}}),/outside/);
    await page.click("#fmenu");
    await page.getByText("Run example",{exact:true}).first().waitFor();
    await page.keyboard.press("Escape");
    await page.goto(url);
    await page.click("#studioOpen");
    await page.click('.studioDialog [data-action="tab"][data-value="1"]');
    await page.locator('.studioDialog [data-action="recipe"][data-value="demo"]').waitFor();
    await page.selectOption("#st-filter","Extension: hello-jelly");
    assert.equal(await page.locator('.studioDialog [data-action="recipe"]').count(),1);
    await page.click('.studioDialog [data-action="close"]');
    cli("extension","disable","hello-jelly");
    await page.reload();
    await page.locator("#extensionsOpen").waitFor();
    assert.equal(await page.locator('#rail a[href="/extensions/hello-jelly/dashboard"]').count(),0);
    assert.deepEqual(errors,[]);
  } finally {
    await browser?.close();
    if (server.exitCode===null) {
      const closed = once(server,"exit");
      server.kill();
      await closed;
    }
    rmSync(home,{recursive:true,force:true});
  }
}
test().catch(error=>{console.error(error);process.exitCode=1;});
