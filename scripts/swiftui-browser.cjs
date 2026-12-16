// Run with Playwright and a compiled dashboard executable as the first argument.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const { once } = require("node:events");
async function test() {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
  const server = spawn(process.argv[2], [], {env:{...process.env, ZPP_SWIFT_PORT:"0"}});
  const exited = once(server, "exit");
  try {
    const lines = require("node:readline").createInterface({ input:server.stderr });
    const [banner] = await Promise.race([once(lines, "line"), exited]);
    const origin = String(banner).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
    assert.ok(origin, String(banner));
    if (process.argv[3] === "tasks") {
      const page = await browser.newPage();
      page.setDefaultTimeout(5000);
      await page.goto(origin);
      const ready = async text => page.getByRole("status").filter({hasText:text}).waitFor();
      await ready("0 records");
      const peer = await browser.newPage();
      peer.setDefaultTimeout(5000);
      await peer.goto(origin);
      await peer.getByRole('status').filter({hasText:"0 records"}).waitFor();
      assert.equal(await page.getByLabel("title").getAttribute("maxlength"),"512");
      await page.getByLabel("title").fill("Check <layout>");
      await page.getByRole("button", {name:"Add"}).click();
      await ready("1 records");
      await peer.getByText("Check <layout>").waitFor();
      await page.locator("li input").check();
      await peer.waitForFunction(() => document.querySelector("li input")?.checked);
      await page.waitForFunction(() => document.querySelector("section").inert === false);
      await page.reload();
      await ready("1 records");
      assert.ok(await page.locator("li input").isChecked());
      assert.ok((await page.locator("li").textContent()).includes("Check <layout>"));
      await page.getByRole("button", {name:"Delete"}).click();
      await ready("0 records");
      await peer.getByRole('status').filter({hasText:"0 records"}).waitFor();
      await peer.close();
      await page.close();
      return;
    }
    for (const width of [375, 1280]) {
      const page = await browser.newPage({ viewport: { width, height: 800 } });
      await page.goto(origin);
      assert.equal(await page.title(), "Session tracker");
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      const cards = await page.locator(".grid > .card").evaluateAll(els => els.map(e => e.offsetTop));
      assert.equal(cards.length, 2);
      assert.equal(cards[0] === cards[1], width > 800);
      await page.keyboard.press("Tab");
      await page.keyboard.press("Enter");
      assert.deepEqual(await page.locator(".counter output").allTextContents(), ["1", "0"]);
      await page.getByRole("button", { name: "Finish a task" }).click();
      assert.deepEqual(await page.locator(".counter output").allTextContents(), ["1", "1"]);
      await page.getByRole("button",{name:/Theme/}).click();
      assert.equal(await page.locator("html").getAttribute("data-theme"),"dark");
      if(process.env.ZPP_EVIDENCE) await page.screenshot({path:process.env.ZPP_EVIDENCE+"/dashboard-"+width+".png",fullPage:true});
      await page.getByLabel("Category").selectOption("Engineering");
      assert.equal(await page.locator("tbody tr:visible").count(),2);
      await page.getByRole("searchbox").fill("coding");
      await page.getByText("1 of 3").waitFor();
      await page.getByRole("button",{name:"View Coding"}).click();
      assert.match(await page.getByRole("dialog").innerText(),/Twenty-four/);
      await page.keyboard.press("Escape");
      assert.ok(await page.getByRole("dialog").isHidden());
      await page.getByRole("button",{name:"Increase goal"}).click();
      await page.reload();
      assert.equal(await page.locator("[data-display]").innerText(),"6");
      assert.deepEqual(await page.locator(".counter output").allTextContents(),["0","0"]);
      await page.getByRole("link").click();
      await page.getByRole("button", { name: "Send request" }).click();
      await page.waitForFunction(() => document.querySelector("section > pre")?.textContent.startsWith("200 "));
      await page.close();
    }
  } finally {
    server.kill("SIGINT");
    await browser.close();
    const [code] = await exited;
    if (process.platform !== "win32") assert.equal(code, 0);
  }
}
test().catch(e => { console.error(e); process.exitCode = 1; });
