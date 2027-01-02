// Run with Playwright and a compiled dashboard executable as the first argument.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const { once } = require("node:events");
async function test() {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
  const server = spawn(process.argv[2], [], {env:{...process.env, HYDROGEN_SWIFT_PORT:"0"}});
  const exited = once(server, "exit");
  try {
    const lines = require("node:readline").createInterface({ input:server.stderr });
    const [banner] = await Promise.race([once(lines, "line"), exited]);
    const origin = String(banner).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
    assert.ok(origin, String(banner));
    if (process.argv[3] === "shared") {
      const page=await browser.newPage(), peer=await browser.newPage();
      await page.addInitScript(()=>{
        window.WebSocket=class extends WebSocket {
          constructor(...args) { super(...args); window.liveSocket=this; }
        };
      });
      for (const tab of [page,peer]) {
        tab.setDefaultTimeout(5000);
        await tab.goto(origin);
        await tab.waitForFunction(()=>document.querySelector("output[data-read='stock.count']")?.value==="5");
      }
      const current = (tab,n) => tab.waitForFunction(n=>document.querySelector("output[data-read='stock.count']").value===String(n),n);
      const draft = tab=>tab.getByLabel("New count");
      const save = tab=>tab.getByRole("button",{name:"Save"});
      const edit = async (tab,n)=>{
        await draft(tab).fill(String(n));
        await save(tab).click();
      };
      let resume, sent;
      const hold = new Promise(resolve=>{resume=resolve});
      const held = new Promise(resolve=>{sent=resolve});
      await page.route("**/stock",async route=>{
        if(route.request().method()==="PUT") {
          sent();
          await hold;
        }
        await route.continue();
      });
      await edit(page,7);
      await held;
      await edit(peer,9);
      await current(peer,9);
      await current(page,9);
      assert.equal(await draft(page).inputValue(),"7");
      const conflict=page.waitForResponse(r=>r.request().method()==="PUT");
      resume();
      assert.equal((await conflict).status(),412);
      const reset=page.getByRole("button",{name:"Use current value"});
      await reset.waitFor();
      await reset.click();
      assert.equal(await draft(page).inputValue(),"9");
      await edit(page,10);
      await current(peer,10);
      await current(page,10);
      await page.reload();
      await current(page,10);
      await page.waitForFunction(()=>window.liveSocket?.readyState===1);
      await page.evaluate(()=>window.liveSocket.close());
      await edit(peer,11);
      await current(peer,11);
      await current(page,11);
      assert.equal(await draft(page).inputValue(),"11");
      const missing=await page.request.put(origin+"/stock",{data:{label:"Books",count:6}});
      assert.equal(missing.status(),428);
      const wrong=await page.request.put(origin+"/stock",{data:{label:"Books",count:101},headers:{"If-Match":'"4"'}});
      assert.equal(wrong.status(),422);
      await page.close();
      await peer.close();
      return;
    }
    if (process.argv[3] === "roster") {
      const page=await browser.newPage();
      page.setDefaultTimeout(5000);
      await page.goto(origin);
      const names=page.getByLabel("Member",{exact:true});
      const message=page.getByLabel("Message",{exact:true});
      assert.ok(await message.isHidden());
      await page.getByLabel("Notify").check();
      await message.fill("Hello");
      await names.first().fill("Ada");
      await page.getByRole("button",{name:"Add"}).click();
      await names.last().fill("blocked");
      await page.getByLabel("Active",{exact:true}).last().check();
      await page.getByRole("button",{name:"Save"}).click();
      await page.getByText("Choose another name.",{exact:true}).first().waitFor();
      assert.ok(await names.last().evaluate(el=>el===document.activeElement));
      assert.equal(await names.first().inputValue(),"Ada");
      assert.ok(await page.getByLabel("Active",{exact:true}).last().isChecked());
      await names.last().fill("Lin");
      const sent=page.waitForRequest(r=>r.url().endsWith("/roster"));
      await page.getByRole("button",{name:"Save"}).click();
      assert.deepEqual((await sent).postDataJSON(),{people:[{name:"Ada",active:false},{name:"Lin",active:true}],notify:true,note:"Hello"});
      await page.getByText("Saved.").waitFor();
      assert.equal(await names.count(),1);
      assert.ok(await message.isHidden());
      await names.first().fill("Ada");
      const hidden=page.waitForRequest(r=>r.url().endsWith("/roster"));
      await page.getByRole("button",{name:"Save"}).click();
      assert.deepEqual((await hidden).postDataJSON(),{people:[{name:"Ada",active:false}],notify:false});
      await page.close();
      return;
    }
    if (process.argv[3] === "nested") {
      const page = await browser.newPage();
      page.setDefaultTimeout(5000);
      await page.goto(origin);
      const name = page.getByLabel("Name",{exact:true});
      await name.fill("blocked");
      await page.getByLabel("Tag",{exact:true}).fill("first");
      await page.getByRole("button",{name:"Add"}).click();
      await page.getByLabel("Tag",{exact:true}).last().fill("second");
      await page.getByRole("button",{name:"Save"}).click();
      await page.getByText("Choose a different name.",{exact:true}).first().waitFor();
      assert.ok(await name.evaluate(el=>el === document.activeElement));
      assert.equal(await page.getByLabel("Tag",{exact:true}).last().inputValue(),"second");
      assert.ok(await name.evaluate(el=>el.getAttribute('aria-describedby').split(' ').some(id=>document.getElementById(id)?.textContent.includes("different name"))));
      await name.fill("Ada");
      const sent = page.waitForRequest(r=>r.url().endsWith("/register"));
      await page.getByRole("button",{name:"Save"}).click();
      assert.deepEqual((await sent).postDataJSON(),{profile:{name:"Ada",active:false},tags:["first","second"]});
      await page.getByText("Saved.").waitFor();
      assert.equal(await page.getByLabel("Tag",{exact:true}).count(),1);
      const selected = page.locator('[data-read="choice.name"]');
      assert.equal(await selected.textContent(),"Default");
      await page.getByLabel("Profile name").fill("Local");
      assert.equal(await selected.textContent(),"Default");
      await page.getByLabel("Second alias").fill("Updated");
      assert.equal(await page.locator('[data-read="aliases.1"]').textContent(),"Updated");
      await page.getByLabel("Enabled").check();
      assert.equal(await selected.textContent(),"Local");
      await page.getByLabel("Profile name").fill("New local");
      assert.equal(await selected.textContent(),"New local");
      await page.getByLabel("Enabled").uncheck();
      assert.equal(await selected.textContent(),"Default");
      await page.getByLabel("Enabled").check();
      assert.equal(await selected.textContent(),"New local");
      assert.equal(await page.locator("[data-read=enabled]").textContent(),"true");
      await page.getByLabel("Display name").fill("<b>Ada</b>");
      await page.getByRole("button",{name:"Preview name"}).click();
      await page.locator("[data-read=profile]").filter({hasText:"<b>Ada</b>"}).waitFor();
      assert.equal(await page.locator("[data-read=profile] b").count(),0);
      const button = page.getByRole("button",{name:"Preview name"});
      const display = page.getByLabel("Display name");
      let release;
      const wait = new Promise(resolve=>{release=resolve;});
      let held;
      const received = new Promise(resolve=>{held=resolve;});
      await page.route("**/preview",async route=>{
        const result = await route.fetch();
        held();
        await wait;
        await route.fulfill({response:result}).catch(()=>{});
      },{times:1});
      await display.fill("Old");
      await button.click();
      await received;
      await display.fill("New");
      release();
      await button.click();
      await page.locator("[data-read=profile]").filter({hasText:"New"}).waitFor();
      assert.ok(!await page.locator("[data-read=profile]").textContent().then(t=>t.includes("Old")));
      await page.close();
      return;
    }
    if (process.argv[3] === "estimate") {
      const page = await browser.newPage();
      page.setDefaultTimeout(5000);
      await page.goto(origin);
      const amounts = () => page.locator('[data-read]').allTextContents();
      assert.deepEqual(await amounts(),["30","30","30","30"]);
      if (process.env.HYDROGEN_SWIFT_BENCH) {
        const timings = await page.evaluate(() => {
          const field = document.querySelector('[data-edit=units]');
          const output = document.querySelector('[data-read=total]');
          const samples = [];
          for (let batch=0; batch<110; batch++) {
            const begin=performance.now();
            for(let n=1; n<=100; n++) {
              field.value=String(n);
              field.dispatchEvent(new Event('input',{bubbles:true}));
              if(output.value!==String(n*15)) throw Error('incorrect graph result');
            }
            if(batch>=10) samples.push((performance.now()-begin)*10);
          }
          return samples.sort((a,b)=>a-b);
        });
        console.log('Chromium',browser.version(),'100 batches of 100 synchronous input-to-DOM updates, batch means in microseconds, excludes paint',
          JSON.stringify({median:timings[49],p95:timings[94],p99:timings[98]}));
        await page.reload();
      }
      const qty = page.getByLabel("Quantity").first();
      await qty.fill("4");
      assert.deepEqual(await amounts(),["60","60","30","30"]);
      await qty.press("Enter");
      await page.locator('[data-read=total]').filter({hasText:"72"}).waitFor();
      await page.getByLabel("Unit price").first().fill("10");
      assert.deepEqual(await amounts(),["40","52","30","30"]);
      await page.getByRole("button",{name:"Calculate delivery"}).last().click();
      await page.locator('[data-read=total]').filter({hasText:"36"}).waitFor();
      assert.deepEqual(await amounts(),["40","52","30","36"]);
      await qty.fill("101");
      await qty.press("Enter");
      await page.locator('[data-feedback]').filter({hasText:"422"}).waitFor();
      await qty.fill("2");
      await qty.press("Enter");
      await page.locator('[data-read=total]').filter({hasText:"26"}).waitFor();
      if (process.env.HYDROGEN_EVIDENCE) await page.screenshot({path:process.env.HYDROGEN_EVIDENCE+"/estimate.png",fullPage:true});
      await page.close();
      return;
    }
    if (process.argv[3] === "contact") {
      const page = await browser.newPage({viewport:{width:375,height:800}});
      page.setDefaultTimeout(4000);
      await page.goto(origin);
      assert.equal(await page.locator(".z0").evaluate(el => getComputedStyle(el).padding),"16px");
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      await page.getByLabel("Email").fill("demo@example.org");
      await page.getByLabel("Feedback").check();
      const msg = page.getByLabel("Message", {exact:true});
      await msg.fill("test");
      const confirm = page.getByRole("button",{name:"Validate message"});
      await confirm.click();
      await page.getByRole("status").filter({hasText:"Please include more detail."}).waitFor();
      assert.equal(await msg.getAttribute("aria-invalid"), "true");
      assert.ok(await msg.evaluate(el => el === document.activeElement));
      await msg.fill("Please include a delivery estimate.");
      await confirm.click();
      await page.getByRole("status").filter({hasText:"Message validated."}).waitFor();
      assert.equal(await msg.inputValue(),"");
      await page.setViewportSize({width:1280,height:800});
      assert.equal(await page.locator(".z0").evaluate(el => getComputedStyle(el).padding),"0px");
      if (process.env.HYDROGEN_EVIDENCE) await page.screenshot({path:process.env.HYDROGEN_EVIDENCE+"/contact.png",fullPage:true});
      await page.close();
      return;
    }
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
      await page.locator("li input").evaluate(el=>{window.originalToggle=el;});
      await page.locator("li input").check();
      await peer.waitForFunction(() => document.querySelector("li input")?.checked);
      await page.waitForFunction(() => document.querySelector("section").inert === false);
      assert.ok(await page.locator("li input").evaluate(el=>el===window.originalToggle));
      // Let a second browser commit first, then release an older PUT.
      let resume, sent;
      const held = new Promise(resolve=>{sent=resolve;});
      const resumeRequest = new Promise(resolve=>{resume=resolve;});
      await page.route("**/tasks/*", async route=>{
        sent();
        await resumeRequest;
        await route.continue();
      },{times:1});
      await page.locator("li input").uncheck();
      await held;
      await peer.locator("li input").uncheck();
      await peer.waitForFunction(()=>!document.querySelector("section").inert);
      await peer.locator("li input").check();
      await peer.waitForFunction(()=>!document.querySelector("section").inert);
      const conflict=page.waitForResponse(r=>r.request().method()==='PUT');
      resume();
      assert.equal((await conflict).status(),412);
      await page.waitForFunction(()=>document.querySelector("li input")?.checked && !document.querySelector("section").inert);
      await page.reload();
      await ready("1 records");
      assert.ok(await page.locator("li input").isChecked());
      assert.ok((await page.locator("li").textContent()).includes("Check <layout>"));
      await page.getByRole("button", {name:"Delete"}).click();
      await ready("0 records");
      await peer.getByRole('status').filter({hasText:"0 records"}).waitFor();
      // Reverse a real server snapshot at the browser boundary to verify
      // reordering without replacing controls or losing keyboard focus.
      await page.getByLabel("title").fill("First");
      await page.getByRole("button",{name:"Add"}).click();
      await ready("1 records");
      await page.getByLabel("title").fill("Second");
      await page.getByRole("button",{name:"Add"}).click();
      await ready("2 records");
      const second = page.locator("li input").last();
      await second.focus();
      await second.evaluate(el=>{window.savedFocus=el;});
      await page.route("**/tasks",async route=>{
        const result = await route.fetch();
        const rows = await result.json();
        await route.fulfill({response:result,json:rows.reverse()});
      });
      await peer.getByLabel("title").fill("Third");
      await peer.getByRole("button",{name:"Add"}).click();
      await ready("3 records");
      assert.match(await page.locator("li").first().textContent(),/Third/);
      assert.ok(await page.evaluate(()=>document.activeElement === window.savedFocus));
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
      if(process.env.HYDROGEN_EVIDENCE) await page.screenshot({path:process.env.HYDROGEN_EVIDENCE+"/dashboard-"+width+".png",fullPage:true});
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
