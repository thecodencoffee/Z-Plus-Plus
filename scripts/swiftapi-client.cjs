// Run from the repository root after building the SQLite-enabled runtime.
const assert = require("node:assert/strict");
const { spawn, execFileSync } = require("node:child_process");
const { once } = require("node:events");
const fs = require("node:fs");
const path = require("node:path");
const { pathToFileURL } = require("node:url");
const tmp = fs.mkdtempSync(path.join(require("node:os").tmpdir(),"zpp-client-"));
const driver = path.resolve("target/debug/zpp-driver");
const source = path.join(tmp,"main.z");
const env = {...process.env, ZPP_SWIFT_PORT:"0"};

async function generate(name) {
  const module = path.join(tmp,name+".mjs");
  fs.writeFileSync(module,execFileSync(driver,["client", source],{cwd:tmp,env}));
  return import(pathToFileURL(module));
}
async function withServer(name, test) {
  const client = await generate(name);
  const exe = path.join(tmp,name + "-server");
  execFileSync(driver,["build",source,"-o",exe],{cwd:tmp,env});
  const server = spawn(exe,[],{cwd:tmp,env,stdio:["ignore","ignore","pipe"]});
  const exited = once(server,"exit");
  try {
    const lines = require("node:readline").createInterface({input:server.stderr});
    const [banner] = await Promise.race([once(lines,"line"),exited]);
    const origin = String(banner).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
    assert.ok(origin,banner);
    await test(client.createClient(origin));
  } finally {
    server.kill("SIGINT");
    await exited;
  }
}
async function run() {
  const original = fs.readFileSync("examples/swiftapi/contracts.z","utf8");
  fs.writeFileSync(source,original);
  await withServer("client", async call => {
    const item = {title:"Desk",quantity:2};
    assert.deepEqual(await call("POST","/v1/items",{body:item}),{...item,category:"home"});
    assert.equal((await call("GET","/v1/search",{query:{page:2}})).page,2);
    await assert.rejects(call("GET","/v1/search",{query:{page:51}}),{kind:"validation"});
    await assert.rejects(call("POST","/check",{body:0}),error=>error.status===422 && error.detail.detail.length>0);
    const file = new Uint8Array([0,255,1]);
    assert.equal((await call("POST","/upload",{body:file})).base64,"AP8B");
    const form = await call("POST","/v1/mixed",{contentType:"multipart/form-data",body:{title:"Note",attachment:file}});
    assert.equal(form.attachment.base64,"AP8B");
    const controller = new AbortController();
    controller.abort();
    await assert.rejects(call("GET","/v1/search",{signal:controller.signal}),{kind:"cancelled"});
  });
  fs.writeFileSync(source,original.replace('"/search"','"/find"'));
  await withServer("changed", async call => {
    assert.equal((await call("GET","/v1/find",{query:{page:3}})).page,3);
    await assert.rejects(call("GET","/v1/search"),{kind:"validation"});
  });
  fs.writeFileSync(source,fs.readFileSync("examples/swiftapi/catalog.z","utf8"));
  await withServer("catalog", async call => {
    assert.equal((await call("GET","/items/{id}",{params:{id:42}})).id,42);
    await assert.rejects(call("GET","/items/{id}",{params:{id:"foo"}}),{kind:"validation"});
  });
  console.log("PASS generated client and contract regeneration");
}
run().catch(error=>{console.error(error);process.exitCode=1;}).finally(()=>fs.rmSync(tmp,{recursive:true,force:true}));
