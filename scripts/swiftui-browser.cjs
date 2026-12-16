// Run with Playwright and a compiled dashboard executable as the first argument.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const { once } = require("node:events");
async function test() {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
  const server = spawn(process.argv[2]);
  const exited = once(server, "exit");
  try {
    const [banner] = await Promise.race([once(server.stderr, "data"), exited]);
    const origin = String(banner).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
    assert.ok(origin, String(banner));
    if (process.argv[3] === "tasks") {
      const page = await browser.newPage();
      page.setDefaultTimeout(5000);
      await page.goto(origin);
      const ready = async text => page.getByRole("status").filter({hasText:text}).waitFor();
      await ready("0 records");
      await page.getByLabel("title").fill("Check <layout>");
      await page.getByRole("button", {name:"Add"}).click();
      await ready("1 records");
      await page.locator("li input").check();
      await page.waitForFunction(() => document.querySelector("section").inert === false);
      await page.reload();
      await ready("1 records");
      assert.ok(await page.locator("li input").isChecked());
      assert.ok((await page.locator("li").textContent()).includes("Check <layout>"));
      await page.getByRole("button", {name:"Delete"}).click();
      await ready("0 records");
      await page.close();
      return;
    }
    for (const width of [375, 1280]) {
      const page = await browser.newPage({ viewport: { width, height: 800 } });
      await page.goto(origin);
      assert.equal(await page.title(), "Session tracker");
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      const cards = await page.locator(".card").evaluateAll(els => els.map(e => e.offsetTop));
      assert.equal(cards.length, 2);
      assert.equal(cards[0] === cards[1], width > 800);
      await page.keyboard.press("Tab");
      await page.keyboard.press("Enter");
      assert.deepEqual(await page.locator("output").allTextContents(), ["1", "0"]);
      await page.getByRole("button", { name: "Finish a task" }).click();
      assert.deepEqual(await page.locator("output").allTextContents(), ["1", "1"]);
      await page.getByRole("link").click();
      await page.getByRole("button", { name: "Send request" }).click();
      await page.waitForFunction(() => document.querySelector("pre")?.textContent.startsWith("200 "));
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
