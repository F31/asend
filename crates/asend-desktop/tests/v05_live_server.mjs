import { mkdtempSync, rmSync } from "node:fs";
import { resolve } from "node:path";
import { spawn } from "node:child_process";
import { launchChrome } from "./v01_lib.mjs";

const sleep = ms => new Promise(r => setTimeout(r, ms));
const dataDir = mkdtempSync(resolve("target/v05-live-"));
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
  const indexHtml = await (await fetch(base + "/")).text();
  const token = indexHtml.match(/name="asend-token" content="([^"]+)"/)?.[1];
  if (!token) throw new Error("token missing");
  const api = async (method, path, body) => {
    const response = await fetch(base + path, {
      method,
      headers: { "X-Asend-Token": token, "Origin": base, "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const data = await response.json().catch(() => null);
    if (!response.ok) throw new Error(`${method} ${path} ${response.status} ${JSON.stringify(data)}`);
    return data;
  };
  const localDomain = "11".repeat(16), localPeer = "12".repeat(16);
  const targetDomain = "21".repeat(16), targetPeer = "22".repeat(16), endpoint = "aa".repeat(32);
  await api("POST", "/api/v1/runtime/trust", { domain: targetDomain, peer: targetPeer, endpoint });
  await api("PUT", `/api/v1/contacts/${targetDomain}/${targetPeer}`, { display_name: "真实联系人" });
  await api("POST", "/api/v1/conversations", {
    operation_id: "v05-live-conversation-1",
    local_domain: localDomain, local_peer: localPeer,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: endpoint,
  });
  if (!indexHtml.includes('id="devices-inner"') && !indexHtml.includes('class="devices-inner"')) throw new Error("embedded V05 devices markup missing");
  if (!indexHtml.includes('id="dir-common"')) throw new Error("embedded V05 directory markup missing");
  browser = await launchChrome(base, 1440, 900);
  const { cdp } = browser;
  const ready = await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('directory') && document.querySelectorAll('#inbox .thread').length >= 1", 15000);
  if (!ready) throw new Error("app did not load in time");
  await cdp.evaluate("document.getElementById('nav-directory').click();");
  await cdp.waitFor("document.querySelectorAll('.dir-category').length === 6 && document.getElementById('dir-common-list').innerText.includes('真实联系人')", 6000);
  const directory = await cdp.evaluate(`(() => ({
    cats: document.querySelectorAll('.dir-category').length,
    descDevices: document.getElementById('dir-devices-desc').textContent,
    descPeople: document.getElementById('dir-people-desc').textContent,
    common: document.getElementById('dir-common-list').innerText,
    status: document.getElementById('directory-status').textContent,
    trustCalls: 0,
  }))()`);
  if (directory.cats !== 6 || !directory.descPeople.includes("完整联系人目录未接入") || !directory.common.includes("真实联系人")) throw new Error("directory mismatch " + JSON.stringify(directory));
  await cdp.evaluate("document.getElementById('dir-devices').click();");
  await cdp.waitFor("document.getElementById('page-devices').hidden === false && document.querySelectorAll('#device-picker .device-row').length >= 1", 5000);
  const workspace = await cdp.evaluate(`(() => ({
    source: document.getElementById('app').getAttribute('data-devices-source'),
    tabs: ['tab-devices','tab-records','tab-files','tab-sync'].map(id => document.getElementById(id).textContent.trim()),
    rows: Array.from(document.querySelectorAll('#device-picker .device-row')).map(r => r.innerText),
    launch: document.querySelector('.device-launch').innerText,
    advancedHidden: document.getElementById('devices-advanced').hidden,
  }))()`);
  if (workspace.source !== "directory" || JSON.stringify(workspace.tabs) !== JSON.stringify(["设备列表","接力记录","文件传输","同步设置"]) || !workspace.rows.some(t => t.includes("已验证") && t.includes("在线状态未知")) || !workspace.advancedHidden) throw new Error("devices workspace mismatch " + JSON.stringify(workspace));
  await cdp.evaluate("document.getElementById('devices-quick-send').click();");
  await cdp.waitFor("!!document.getElementById('quick-send-text')", 5000);
  await cdp.evaluate("(() => { const t=document.getElementById('quick-send-text'); t.value='真实程序草稿'; t.dispatchEvent(new Event('input',{bubbles:true})); document.getElementById('quick-send-next-target').click(); })()");
  await cdp.waitFor("!!document.querySelector('#quick-send-targets .quick-target-row')", 4000);
  const targetStep = await cdp.evaluate("({rows:document.querySelectorAll('#quick-send-targets .quick-target-row').length, selected:document.querySelector('#quick-send-targets .quick-target-row.selected') ? document.querySelector('#quick-send-targets .quick-target-row.selected').getAttribute('data-endpoint-id') : '', text:document.querySelector('dialog[open]').innerText})");
  if (targetStep.rows < 1 || !targetStep.text.includes("6 字符") || !targetStep.text.includes("已验证")) throw new Error("quick send target mismatch " + JSON.stringify(targetStep));
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(120);
  await cdp.evaluate("document.getElementById('devices-quick-send').click();");
  await cdp.waitFor("!!document.getElementById('quick-send-text')", 5000);
  const draftPreserved = await cdp.evaluate("document.getElementById('quick-send-text').value");
  if (draftPreserved !== "真实程序草稿") throw new Error("quick send draft not preserved: " + draftPreserved);
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(100);
  await cdp.evaluate("document.getElementById('devices-add-device').click();");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '添加设备'", 3000);
  const addChoices = await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).map(e => e.innerText)");
  if (addChoices.length !== 2 || !addChoices.some(t => t.includes("查找附近设备")) || !addChoices.some(t => t.includes("手动连接与配对"))) throw new Error("add device choices mismatch " + JSON.stringify(addChoices));
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(100);
  await cdp.evaluate("document.getElementById('devices-advanced-toggle').click();");
  await sleep(150);
  const advanced = await cdp.evaluate("({hidden:document.getElementById('devices-advanced').hidden, runtimeHidden:document.getElementById('device-runtime').hidden, items:Array.from(document.querySelectorAll('#runtime-info .notice-card')).length})");
  if (advanced.hidden || advanced.runtimeHidden || advanced.items < 1) throw new Error("advanced mismatch " + JSON.stringify(advanced));
  console.log("V05_LIVE_SERVER_RESULT " + JSON.stringify({ ok: true, base, directory, workspace, targetStep, draftPreserved, addChoices, advanced }));
} catch (error) {
  console.log("V05_LIVE_SERVER_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error) }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
  try { server.kill("SIGINT"); } catch {}
  await new Promise(r => setTimeout(r, 200));
  try { server.kill("SIGKILL"); } catch {}
  try { rmSync(dataDir, { recursive: true, force: true }); } catch {}
}
