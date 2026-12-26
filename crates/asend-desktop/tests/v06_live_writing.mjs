import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { spawn } from "node:child_process";
import net from "node:net";
import { launchChrome, screenshot } from "./v01_lib.mjs";

const sleep = ms => new Promise(r => setTimeout(r, ms));
const checks = [];
function check(name, condition, detail) {
  checks.push({ name, ok: !!condition, detail });
  if (!condition) throw new Error(name + (detail === undefined ? "" : ": " + (typeof detail === "string" ? detail : JSON.stringify(detail))));
}
function startServer(label) {
  const dataDir = mkdtempSync(resolve("target/v06-writing-" + label + "-"));
  const child = spawn(resolve("target/debug/asend-desktop"), ["serve", "--data-dir", dataDir, "--bind", "127.0.0.1:0"], { stdio: ["ignore", "pipe", "pipe"] });
  child.stderr.on("data", () => {});
  const ready = new Promise((resolveBase, rejectBase) => {
    let out = "";
    const timer = setTimeout(() => rejectBase(new Error(label + " serve timeout")), 8000);
    child.stdout.on("data", chunk => {
      out += chunk.toString();
      const match = out.match(/asend-desktop listening addr=(http:\/\/127\.0\.0\.1:\d+)/);
      if (match) { clearTimeout(timer); resolveBase(match[1]); }
    });
    child.on("exit", code => { clearTimeout(timer); rejectBase(new Error(label + " serve exited " + code)); });
  });
  return { child, dataDir, ready };
}
function apiFor(base, token) {
  return async (method, path, body, expectOk = true) => {
    const response = await fetch(base + path, {
      method,
      headers: { "X-Asend-Token": token, "Origin": base, "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const data = await response.json().catch(() => null);
    if (expectOk && !response.ok) throw new Error(`${method} ${path} ${response.status} ${JSON.stringify(data)}`);
    return { ok: response.ok, status: response.status, data };
  };
}
const serverA = startServer("a");
const serverB = startServer("b");
let browser, proxy;
let sendPromise = null;
const sockets = new Set();
try {
  const [baseA, baseB] = await Promise.all([serverA.ready, serverB.ready]);
  const tokenA = (await (await fetch(baseA + "/")).text()).match(/name="asend-token" content="([^"]+)"/)?.[1];
  const tokenB = (await (await fetch(baseB + "/")).text()).match(/name="asend-token" content="([^"]+)"/)?.[1];
  if (!tokenA || !tokenB) throw new Error("session token missing");
  const apiA = apiFor(baseA, tokenA);
  const apiB = apiFor(baseB, tokenB);
  const localDomain = "11".repeat(16), localPeer = "12".repeat(16);
  const targetDomain = "21".repeat(16), targetPeer = "22".repeat(16);
  const inviteA = (await apiA("POST", "/api/v1/connect/invite", { domain: localDomain, peer: localPeer })).data;
  const inviteB = (await apiB("POST", "/api/v1/connect/invite", { domain: targetDomain, peer: targetPeer })).data;
  await apiA("POST", "/api/v1/runtime/trust", { domain: targetDomain, peer: targetPeer, endpoint: inviteB.endpoint_id });
  await apiB("POST", "/api/v1/runtime/trust", { domain: localDomain, peer: localPeer, endpoint: inviteA.endpoint_id });
  await apiB("PUT", `/api/v1/contacts/${localDomain}/${localPeer}`, { display_name: "真实传输联系人" });
  const runtimeB = (await apiB("POST", "/api/v1/runtime/start", { listen: "127.0.0.1:0", domain: targetDomain, peer: targetPeer })).data;
  const created = (await apiA("POST", "/api/v1/conversations", {
    operation_id: "v06-writing-conversation-1",
    local_domain: localDomain, local_peer: localPeer,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
  })).data;
  const conversationId = created.conversation_id;
  const dataPort = Number(runtimeB.data_listen_addr.split(":").pop());

  // TCP proxy lets TLS/OPEN begin, forwards a small prefix, then stalls so the
  // real receiver remains in WRITING while the sender is still blocked.
  const threshold = 32768;
  let forwarded = 0;
  let stalled = false;
  proxy = net.createServer(client => {
    const upstream = net.connect(dataPort, "127.0.0.1");
    sockets.add(client); sockets.add(upstream);
    client.on("close", () => { sockets.delete(client); upstream.destroy(); });
    upstream.on("close", () => { sockets.delete(upstream); client.destroy(); });
    client.on("error", () => {});
    upstream.on("error", () => {});
    client.on("data", chunk => {
      if (stalled) return;
      if (forwarded + chunk.length <= threshold) {
        forwarded += chunk.length;
        upstream.write(chunk);
      } else {
        const room = Math.max(0, threshold - forwarded);
        if (room > 0) upstream.write(chunk.subarray(0, room));
        forwarded += room;
        stalled = true;
        client.pause();
        upstream.pause();
      }
    });
    upstream.on("data", chunk => {
      if (!stalled) { try { client.write(chunk); } catch {} }
    });
  });
  await new Promise((resolveListen, rejectListen) => proxy.listen(0, "127.0.0.1", resolveListen).once("error", rejectListen));
  const proxyAddr = "127.0.0.1:" + proxy.address().port;
  const sourceFile = resolve(serverA.dataDir, "writing-real.bin");
  writeFileSync(sourceFile, Buffer.alloc(16 * 1024 * 1024, 7));

  sendPromise = apiA("POST", "/api/v1/files/send", {
    operation_id: "v06-writing-send-1",
    local_domain: localDomain, local_peer: localPeer, conversation_id: conversationId,
    addr: runtimeB.listen_addr, data_addr: proxyAddr,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
    path: sourceFile,
  }, false);
  const observedStates = [];
  let writingTask = null;
  for (let attempt = 0; attempt < 150; attempt += 1) {
    const files = (await apiB("GET", "/api/v1/files")).data.items;
    if (files.length) {
      if (observedStates[observedStates.length - 1] !== files[0].state) observedStates.push(files[0].state);
      if (files[0].state === "WRITING") { writingTask = files[0]; break; }
    }
    await sleep(20);
  }
  check("real_transfer_reaches_writing_through_stalled_proxy", !!writingTask && observedStates.includes("WRITING") && writingTask.direction === "incoming" && writingTask.total_bytes === 16777216 && writingTask.saved_evidence === false, { writingTask, observedStates, forwarded });
  let stalledReady = false;
  for (let attempt = 0; attempt < 100; attempt += 1) { if (stalled) { stalledReady = true; break; } await sleep(10); }
  check("stalled_proxy_holds_sender_backpressure", stalledReady && forwarded >= threshold, { stalled, forwarded, threshold });
  const writingFiles = (await apiB("GET", "/api/v1/files")).data;
  check("real_files_capabilities_report_pause_and_resume", writingFiles.capabilities.pause === true && writingFiles.capabilities.resume === true, writingFiles.capabilities);

  const outDir = resolve(process.env.V06_OUT_DIR || "evidence/V06-LIVE-002");
  mkdirSync(outDir, { recursive: true });
  browser = await launchChrome(baseB, 1440, 900);
  const { cdp } = browser;
  const openFiles = async () => {
    await cdp.evaluate("document.getElementById('nav-files').click()");
    return cdp.waitFor("document.getElementById('page-files').hidden === false && document.querySelectorAll('#files .file-task').length === 1", 8000);
  };
  check("receiver_ui_ready", await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('files') && document.querySelectorAll('#inbox .thread').length === 0", 15000));
  check("ui_shows_real_writing_row", await openFiles());
  const writingRow = await cdp.evaluate("(() => { const r=document.querySelector('#files .file-task'); return { state:r.getAttribute('data-state'), text:r.innerText, summary:document.getElementById('files-summary').textContent }; })()");
  check("ui_real_writing_row_state_and_summary", writingRow.state === "WRITING" && writingRow.text.includes("接收中") && writingRow.text.includes("16.0 MB") && writingRow.summary.includes("接收中 1"), writingRow);

  // User-initiated pause while real WRITING data transfer is active.
  await cdp.evaluate("document.querySelector('#files .file-task').click()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '文件任务'", 3000);
  const writingDialog = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, pause:!!document.getElementById('file-task-pause'), resume:!!document.getElementById('file-task-resume'), pauseDisabled:document.getElementById('file-task-pause') ? document.getElementById('file-task-pause').disabled : null})");
  check("ui_real_writing_dialog_offers_pause_only", writingDialog.text.includes("接收中") && writingDialog.text.includes("方向：接收") && writingDialog.text.includes("保存证据 无") && writingDialog.pause && !writingDialog.resume && writingDialog.pauseDisabled === false, writingDialog);
  await screenshot(cdp, resolve(outDir, "writing-real-1440.png"));
  await cdp.evaluate("document.getElementById('file-task-pause').click()");
  const pausedUi = await cdp.waitFor("document.getElementById('file-task-resume') && document.querySelector('dialog[open]').innerText.includes('已暂停')", 6000);
  const pausedApi = (await apiB("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  check("ui_real_pause_during_writing_updates_state_and_api", pausedUi && pausedApi.state === "PAUSED" && pausedApi.epoch === 1 && pausedApi.saved_evidence === false, { pausedApi, dialog: await cdp.evaluate("document.querySelector('dialog[open]').innerText") });
  await screenshot(cdp, resolve(outDir, "writing-paused-1440.png"));

  // End the stalled data connection; the already paused real transfer must stay PAUSED.
  for (const socket of sockets) { try { socket.destroy(); } catch {} }
  try { proxy.close(); } catch {}
  proxy = null;
  const sendResult = await sendPromise;
  check("sender_failed_and_not_claimed_saved", sendResult.ok === false && !JSON.stringify(sendResult.data).includes('"state":"SAVED"'), { status: sendResult.status, data: sendResult.data });
  await sleep(300);
  const afterDisconnect = (await apiB("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  const senderFiles = (await apiA("GET", "/api/v1/files")).data.items;
  const senderFailed = senderFiles.find(item => item.transfer_id === writingTask.transfer_id);
  check("real_disconnect_does_not_overwrite_paused_or_fake_sender_saved", afterDisconnect.state === "PAUSED" && afterDisconnect.saved_evidence === false && senderFailed && senderFailed.direction === "outgoing" && senderFailed.state === "FAILED" && senderFailed.saved_evidence === false && senderFailed.retry && senderFailed.retry.path === sourceFile, { afterDisconnect, senderFiles });
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(120);

  // Reload real page then resume the paused transfer; epoch advances and checkpoint appears, still not saved.
  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(300);
  check("receiver_ui_reload_ready", await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('files')", 15000));
  check("ui_paused_persisted_after_reload", await openFiles());
  const reloadedRow = await cdp.evaluate("(() => { const r=document.querySelector('#files .file-task'); return { state:r.getAttribute('data-state'), text:r.innerText }; })()");
  check("ui_reloaded_row_is_paused", reloadedRow.state === "PAUSED" && reloadedRow.text.includes("已暂停"), reloadedRow);
  await cdp.evaluate("document.querySelector('#files .file-task').click()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '文件任务'", 3000);
  const pausedDialog = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, pause:!!document.getElementById('file-task-pause'), resume:!!document.getElementById('file-task-resume')})");
  check("ui_reloaded_paused_dialog_offers_resume", pausedDialog.text.includes("已暂停") && pausedDialog.resume && !pausedDialog.pause, pausedDialog);
  await cdp.evaluate("document.getElementById('file-task-resume').click()");
  const resumedUi = await cdp.waitFor("!!document.getElementById('file-task-pause') && document.querySelector('dialog[open]').innerText.includes('已就绪')", 6000);
  const resumedApi = (await apiB("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  check("ui_real_resume_after_writing_pause_updates_epoch_checkpoint_and_api", resumedUi && resumedApi.state === "ARMED" && resumedApi.epoch === 2 && resumedApi.checkpoint_present === true && resumedApi.saved_evidence === false, { pausedApi, resumedApi, dialog: await cdp.evaluate("document.querySelector('dialog[open]').innerText") });
  await screenshot(cdp, resolve(outDir, "writing-resumed-1440.png"));
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);
  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(300);
  check("receiver_ui_reload2_ready", await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('files')", 15000));
  check("ui_resumed_persisted_after_reload", await openFiles());
  const finalRow = await cdp.evaluate("(() => { const r=document.querySelector('#files .file-task'); return { state:r.getAttribute('data-state'), text:r.innerText }; })()");
  check("ui_reloaded_row_is_resumed", finalRow.state === "ARMED" && finalRow.text.includes("已就绪") && finalRow.text.includes("保存证据") === false, finalRow);

  console.log("V06_LIVE_WRITING_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })), observedStates, writingTask, pausedApi, resumedApi }));
} catch (error) {
  console.log("V06_LIVE_WRITING_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
  process.exitCode = 1;
} finally {
  for (const socket of sockets) { try { socket.destroy(); } catch {} }
  try { proxy?.close(); } catch {}
  if (sendPromise) { try { await Promise.race([sendPromise.catch(() => {}), sleep(800)]); } catch {} }
  try { await browser?.close(); } catch {}
  for (const server of [serverA, serverB]) {
    try { server.child.kill("SIGINT"); } catch {}
  }
  await sleep(200);
  for (const server of [serverA, serverB]) {
    try { server.child.kill("SIGKILL"); } catch {}
    try { rmSync(server.dataDir, { recursive: true, force: true }); } catch {}
  }
}
