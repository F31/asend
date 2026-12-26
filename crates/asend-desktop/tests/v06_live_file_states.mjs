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
  const dataDir = mkdtempSync(resolve("target/v06-states-" + label + "-"));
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
async function closedPort() {
  const server = net.createServer();
  await new Promise((resolveListen, rejectListen) => server.listen(0, "127.0.0.1", resolveListen).once("error", rejectListen));
  const port = server.address().port;
  await new Promise(resolveClose => server.close(resolveClose));
  return port;
}
const serverA = startServer("a");
const serverB = startServer("b");
let browser;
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
  await apiB("PUT", `/api/v1/contacts/${localDomain}/${localPeer}`, { display_name: "真实文件联系人" });
  const runtimeB = (await apiB("POST", "/api/v1/runtime/start", { listen: "127.0.0.1:0", domain: targetDomain, peer: targetPeer })).data;
  const created = (await apiA("POST", "/api/v1/conversations", {
    operation_id: "v06-states-conversation-1",
    local_domain: localDomain, local_peer: localPeer,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
  })).data;
  const conversationId = created.conversation_id;
  await apiA("POST", "/api/v1/messages/send", {
    operation_id: "v06-states-message-1",
    local_domain: localDomain, local_peer: localPeer, conversation_id: conversationId,
    addr: runtimeB.listen_addr, target_domain: targetDomain, target_peer: targetPeer,
    target_endpoint: inviteB.endpoint_id, delivery: 2, text: "真实文件状态夹具会话",
  });

  const sourceArmed = resolve(serverA.dataDir, "armed-pending.bin");
  const sourceSaved = resolve(serverA.dataDir, "saved-real.bin");
  writeFileSync(sourceArmed, "pending-transfer-content");
  writeFileSync(sourceSaved, "saved-transfer-content");

  // Real failed data connect leaves the receiver's real transfer in ARMED state.
  const blockedPort = await closedPort();
  const armedSend = apiA("POST", "/api/v1/files/send", {
    operation_id: "v06-states-send-armed",
    local_domain: localDomain, local_peer: localPeer, conversation_id: conversationId,
    addr: runtimeB.listen_addr, data_addr: "127.0.0.1:" + blockedPort,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
    path: sourceArmed,
  }, false);
  let armedTask = null;
  for (let attempt = 0; attempt < 80; attempt += 1) {
    const files = (await apiB("GET", "/api/v1/files")).data;
    armedTask = files.items.find(item => item.state === "ARMED") || null;
    if (armedTask) break;
    await sleep(50);
  }
  const armedSendResult = await armedSend;
  check("real_send_connect_failure_leaves_receiver_armed_record", !!armedTask && armedTask.direction === "incoming" && armedTask.state === "ARMED" && armedTask.total_bytes === 24 && armedTask.saved_evidence === false, { armedTask, send: { status: armedSendResult.status, data: armedSendResult.data } });
  check("sender_failed_send_is_not_claimed_saved", armedSendResult.ok === false && !(JSON.stringify(armedSendResult.data).includes('"state":"SAVED"')), armedSendResult.data);
  await apiB("POST", "/api/v1/files/conversation", { transfer_id: armedTask.transfer_id, conversation_id: conversationId });

  // A second real complete send creates a real SAVED incoming task for contrast.
  const savedSend = (await apiA("POST", "/api/v1/files/send", {
    operation_id: "v06-states-send-saved",
    local_domain: localDomain, local_peer: localPeer, conversation_id: conversationId,
    addr: runtimeB.listen_addr, data_addr: runtimeB.data_listen_addr,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
    path: sourceSaved,
  })).data;
  const filesNow = (await apiB("GET", "/api/v1/files")).data;
  const savedTask = filesNow.items.find(item => item.transfer_id === savedSend.transfer_id);
  check("real_saved_task_present_with_evidence", !!savedTask && savedTask.state === "SAVED" && savedTask.saved_evidence === true && savedTask.direction === "incoming", savedTask);
  check("real_files_capabilities_report_pause_and_resume", filesNow.capabilities.pause === true && filesNow.capabilities.resume === true, filesNow.capabilities);

  const outDir = resolve(process.env.V06_OUT_DIR || "evidence/V06-LIVE-001");
  mkdirSync(outDir, { recursive: true });
  browser = await launchChrome(baseB, 1440, 900);
  const { cdp } = browser;
  const openFiles = async () => {
    await cdp.evaluate("document.getElementById('nav-files').click()");
    return cdp.waitFor("document.getElementById('page-files').hidden === false && document.querySelectorAll('#files .file-task').length === 2", 8000);
  };
  check("ui_ready_on_receiver", await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('files') && document.getElementById('inbox').innerText.includes('真实文件联系人')", 15000));
  check("ui_files_page_shows_real_armed_and_saved_rows", await openFiles());
  const rowState = async () => cdp.evaluate(`(() => ({
    summary: document.getElementById('files-summary').textContent,
    rows: Array.from(document.querySelectorAll('#files .file-task')).map(r => ({ id:r.getAttribute('data-transfer-id'), state:r.getAttribute('data-state'), text:r.innerText })),
  }))()`);
  let rows = await rowState();
  check("ui_rows_reflect_real_states_without_fake_names", rows.rows.length === 2 && rows.rows.find(r => r.id === armedTask.transfer_id).state === "ARMED" && rows.rows.find(r => r.id === armedTask.transfer_id).text.includes("已就绪") && rows.rows.find(r => r.id === savedTask.transfer_id).state === "SAVED" && rows.rows.every(r => r.text.includes("文件名待获取")), rows);

  // Real browser pause: ARMED -> PAUSED through POST /api/v1/files/pause.
  await cdp.evaluate(`document.querySelector('#files .file-task[data-transfer-id="${armedTask.transfer_id}"]').click()`);
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '文件任务'", 3000);
  const armedDialog = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, pause:!!document.getElementById('file-task-pause'), resume:!!document.getElementById('file-task-resume'), pauseDisabled:document.getElementById('file-task-pause') ? document.getElementById('file-task-pause').disabled : null})");
  check("ui_real_armed_dialog_offers_pause_only", armedDialog.text.includes("已就绪") && armedDialog.text.includes("方向：接收") && armedDialog.text.includes("保存证据 无") && armedDialog.pause && !armedDialog.resume && armedDialog.pauseDisabled === false, armedDialog);
  await screenshot(cdp, resolve(outDir, "file-state-armed-1440.png"));
  await cdp.evaluate("document.getElementById('file-task-pause').click()");
  const pausedUi = await cdp.waitFor(`document.getElementById('file-task-resume') && document.querySelector('dialog[open]').innerText.includes('已暂停')`, 6000);
  const pausedApi = (await apiB("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === armedTask.transfer_id);
  check("ui_real_pause_updates_state_and_api", pausedUi && pausedApi.state === "PAUSED" && pausedApi.saved_evidence === false, { pausedApi, dialog: await cdp.evaluate("document.querySelector('dialog[open]').innerText") });
  await screenshot(cdp, resolve(outDir, "file-state-paused-1440.png"));
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(120);

  // Reload real page: persisted PAUSED state must survive and allow real resume.
  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(300);
  check("ui_reload_ready", await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('files')", 15000));
  check("ui_paused_persisted_after_reload", await openFiles());
  rows = await rowState();
  const pausedRow = rows.rows.find(r => r.id === armedTask.transfer_id);
  check("ui_reloaded_row_is_paused", !!pausedRow && pausedRow.state === "PAUSED" && pausedRow.text.includes("已暂停"), rows);
  await cdp.evaluate(`document.querySelector('#files .file-task[data-transfer-id="${armedTask.transfer_id}"]').click()`);
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '文件任务'", 3000);
  const pausedDialog = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, pause:!!document.getElementById('file-task-pause'), resume:!!document.getElementById('file-task-resume'), resumeDisabled:document.getElementById('file-task-resume') ? document.getElementById('file-task-resume').disabled : null})");
  check("ui_reloaded_paused_dialog_offers_resume_only", pausedDialog.text.includes("已暂停") && pausedDialog.resume && !pausedDialog.pause && pausedDialog.resumeDisabled === false, pausedDialog);
  await cdp.evaluate("document.getElementById('file-task-resume').click()");
  const resumedUi = await cdp.waitFor("!!document.getElementById('file-task-pause') && document.querySelector('dialog[open]').innerText.includes('已就绪')", 6000);
  const resumedApi = (await apiB("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === armedTask.transfer_id);
  check("ui_real_resume_updates_state_epoch_and_api", resumedUi && resumedApi.state === "ARMED" && resumedApi.epoch > pausedApi.epoch && resumedApi.saved_evidence === false, { before: pausedApi, after: resumedApi, dialog: await cdp.evaluate("document.querySelector('dialog[open]').innerText") });
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(120);

  // Reload again: resumed ARMED persists; SAVED task remains saved with evidence.
  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(300);
  check("ui_reload2_ready", await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('files')", 15000));
  check("ui_resumed_state_persisted_after_reload", await openFiles());
  rows = await rowState();
  check("ui_reloaded_rows_show_resumed_and_saved", rows.rows.find(r => r.id === armedTask.transfer_id).state === "ARMED" && rows.rows.find(r => r.id === savedTask.transfer_id).state === "SAVED" && rows.rows.find(r => r.id === savedTask.transfer_id).text.includes("保存证据 有"), rows);
  await screenshot(cdp, resolve(outDir, "file-state-resumed-1440.png"));

  console.log("V06_LIVE_FILE_STATES_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })), armedTask, savedTask, pausedApi, resumedApi }));
} catch (error) {
  console.log("V06_LIVE_FILE_STATES_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
  process.exitCode = 1;
} finally {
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
