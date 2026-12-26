import { mkdtempSync, rmSync } from "node:fs";
import { resolve } from "node:path";
import { spawn } from "node:child_process";
import { launchChrome } from "./v01_lib.mjs";

const sleep = ms => new Promise(r => setTimeout(r, ms));
const dataDir = mkdtempSync(resolve("target/v04-live-"));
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
  if (!token) throw new Error("session token missing from embedded index");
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
  const targetDomain = "21".repeat(16), targetPeer = "22".repeat(16);
  await api("POST", "/api/v1/runtime/trust", { domain: targetDomain, peer: targetPeer, endpoint: "aa".repeat(32) });
  await api("PUT", `/api/v1/contacts/${targetDomain}/${targetPeer}`, { display_name: "真实联系人" });
  const created = await api("POST", "/api/v1/conversations", {
    operation_id: "v04-live-conversation-1",
    local_domain: localDomain, local_peer: localPeer,
    target_domain: targetDomain, target_peer: targetPeer,
    target_endpoint: "aa".repeat(32),
  });
  const cid = created.conversation_id;
  browser = await launchChrome(base, 1440, 900);
  const { cdp } = browser;
  const ready = await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('thread-info') && document.querySelectorAll('#inbox .thread').length >= 1", 15000);
  if (!ready) throw new Error("real server app did not load in time");
  const assets = await cdp.evaluate(`(() => ({
    noticeStrip: !!document.getElementById('notice-strip'),
    infoTitle: (document.getElementById('info-title') || {}).textContent || '',
    infoClose: !!document.getElementById('info-close'),
    staleFlatTransferText: document.getElementById('thread-info').innerText.includes('文件任务 '),
  }))()`);
  if (!assets.noticeStrip || assets.infoTitle !== '会话信息' || !assets.infoClose) throw new Error("embedded V04 assets mismatch " + JSON.stringify(assets));
  await cdp.evaluate(`(() => {
    document.getElementById('send-local-domain').value = ${JSON.stringify(localDomain)};
    document.getElementById('send-local-peer').value = ${JSON.stringify(localPeer)};
    document.querySelector('#inbox .thread').click();
  })()`);
  await cdp.waitFor("!!document.querySelector('#info-note input')", 6000);
  const direct = await cdp.evaluate(`(() => {
    const info = document.getElementById('thread-info');
    return {
      text: info.innerText,
      note: !!info.querySelector('#info-note input'),
      files: (info.querySelector('#info-files') || {}).innerText || '',
      hasGroupModules: !!info.querySelector('#info-members') || !!info.querySelector('#info-manage'),
      stripHidden: document.getElementById('notice-strip').hidden,
    };
  })()`);
  if (!direct.note || !direct.files.includes("该会话暂无共享文件") || direct.hasGroupModules || !direct.stripHidden) throw new Error("real server direct info mismatch " + JSON.stringify(direct));
  await cdp.evaluate(`(() => { const input = document.querySelector('#info-note input'); input.value = '真实备注'; const button = Array.from(document.querySelectorAll('#info-note button')).find(b => b.textContent === '保存备注'); button.click(); })()`);
  await cdp.waitFor("document.getElementById('thread-name').textContent === '真实备注'", 5000);
  const detailAfter = await api("GET", "/api/v1/conversations/" + cid);
  const targetAfter = (detailAfter.participants || []).find(p => p.domain_id === targetDomain && p.peer_id === targetPeer);
  const remark = { title: await cdp.evaluate("document.getElementById('thread-name').textContent"), persisted: !!(targetAfter && targetAfter.display_name === "真实备注") };
  if (remark.title !== "真实备注" || !remark.persisted) throw new Error("real server remark mismatch " + JSON.stringify(remark));
  const widthBefore = await cdp.evaluate("document.querySelector('.message-main').getBoundingClientRect().width");
  await cdp.evaluate("document.getElementById('info-close').click()");
  await sleep(150);
  const collapsed = await cdp.evaluate("({visible:document.getElementById('thread-info').getBoundingClientRect().width > 0, main:document.querySelector('.message-main').getBoundingClientRect().width, expanded:document.getElementById('toggle-info').getAttribute('aria-expanded')})");
  if (collapsed.visible || collapsed.main - widthBefore < 240 || collapsed.expanded !== "false") throw new Error("real server collapse mismatch " + JSON.stringify({ widthBefore, collapsed }));
  await cdp.evaluate("document.getElementById('toggle-info').click()");
  await sleep(120);
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 900, height: 700, deviceScaleFactor: 1, mobile: false });
  await sleep(150);
  await cdp.evaluate("document.getElementById('info-close').click()");
  await sleep(120);
  await cdp.evaluate("document.getElementById('toggle-info').click()");
  await sleep(150);
  const drawer = await cdp.evaluate("(() => { const i=document.getElementById('thread-info'); const r=i.getBoundingClientRect(); return {visible:r.width>0 && r.height>0, position:getComputedStyle(i).position, right:r.right, vw:window.innerWidth}; })()");
  await cdp.evaluate("document.getElementById('info-close').click()");
  await sleep(150);
  const returned = await cdp.evaluate("({visible:document.getElementById('thread-info').getBoundingClientRect().width > 0, focused:document.activeElement === document.getElementById('toggle-info')})");
  if (!drawer.visible || drawer.position !== "absolute" || drawer.right > drawer.vw + 1 || !returned.focused || returned.visible) throw new Error("real server drawer mismatch " + JSON.stringify({ drawer, returned }));
  console.log("V04_LIVE_SERVER_RESULT " + JSON.stringify({ ok: true, base, assets, direct, remark, collapse: { widthBefore, collapsed }, drawer, returned }));
} catch (error) {
  console.log("V04_LIVE_SERVER_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error) }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
  try { server.kill("SIGINT"); } catch {}
  await new Promise(r => setTimeout(r, 200));
  try { server.kill("SIGKILL"); } catch {}
  try { rmSync(dataDir, { recursive: true, force: true }); } catch {}
}
