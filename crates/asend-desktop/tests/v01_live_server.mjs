import { mkdtempSync, rmSync } from "node:fs";
import { resolve } from "node:path";
import { spawn } from "node:child_process";
import { launchChrome, pressKey, clickAt } from "./v01_lib.mjs";

const sleep = ms => new Promise(r => setTimeout(r, ms));
const dataDir = mkdtempSync(resolve("target/v01-live-"));
const server = spawn(resolve("target/debug/asend-desktop"), ["serve", "--data-dir", dataDir, "--bind", "127.0.0.1:0"], { stdio: ["ignore", "pipe", "pipe"] });
let browser;
try {
  const base = await new Promise((resolveBase, rejectBase) => {
    let out = "";
    const timer = setTimeout(() => rejectBase(new Error("desktop serve timeout")), 8000);
    server.stdout.on("data", chunk => {
      out += chunk.toString();
      const m = out.match(/asend-desktop listening addr=(http:\/\/127\.0\.0\.1:\d+)/);
      if (m) { clearTimeout(timer); resolveBase(m[1]); }
    });
    server.on("exit", code => { clearTimeout(timer); rejectBase(new Error("desktop serve exited " + code)); });
  });
  browser = await launchChrome(base, 1440, 900);
  const { cdp } = browser;
  const ready = await cdp.waitFor("!!document.getElementById('inbox-status') && document.getElementById('inbox-status').textContent !== '读取中…'", 8000);
  if (!ready) throw new Error("app initial load did not settle");
  const plus = await cdp.evaluate("(() => { const r = document.getElementById('add-device').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()");
  await clickAt(cdp, plus.x, plus.y);
  await cdp.waitFor("!!document.querySelector('dialog[open]')", 3000);
  const opened = await cdp.evaluate(`(() => {
    const d = document.querySelector('dialog[open]');
    return d ? {title: document.getElementById('app-dialog-title').textContent, rows: Array.from(d.querySelectorAll('.entry')).map(b => ({title:b.querySelector('.a > div').textContent, disabled:b.disabled, status:b.querySelector('.entry-status')?.textContent || ''}))} : null;
  })()`);
  if (!opened || opened.title !== "新建与连接" || opened.rows.length !== 9 || opened.rows.filter(r => !r.disabled).length !== 2 || opened.rows.filter(r => r.disabled).every(r => r.status !== "未实现")) {
    throw new Error("real server dialog mismatch " + JSON.stringify(opened));
  }
  await pressKey(cdp, "Escape", "Escape", 27);
  await sleep(180);
  const canceled = await cdp.evaluate("({open:!!document.querySelector('dialog[open]'), active:document.activeElement && document.activeElement.id, view:document.querySelector('#app').getAttribute('data-view')})");
  if (canceled.open || canceled.active !== "add-device" || canceled.view !== "messages") throw new Error("real server cancel mismatch " + JSON.stringify(canceled));
  await cdp.evaluate("document.getElementById('add-device').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]')");
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(b => b.querySelector('.a > div').textContent === '添加设备').click()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '添加设备'");
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(b => b.querySelector('.a > div').textContent === '手动连接与配对').click()");
  await sleep(220);
  const manual = await cdp.evaluate("({view:document.querySelector('#app').getAttribute('data-view'), connectHidden:document.getElementById('device-connect').hidden, active:document.activeElement && document.activeElement.id})");
  if (manual.view !== "devices" || manual.connectHidden !== false || manual.active !== "connect-code") throw new Error("real server manual pairing mismatch " + JSON.stringify(manual));
  console.log("V01_LIVE_SERVER_RESULT " + JSON.stringify({ ok: true, base, opened, canceled, manual }));
} catch (error) {
  console.log("V01_LIVE_SERVER_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error) }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
  try { server.kill("SIGINT"); } catch {}
  await new Promise(r => setTimeout(r, 200));
  try { server.kill("SIGKILL"); } catch {}
  try { rmSync(dataDir, { recursive: true, force: true }); } catch {}
}
