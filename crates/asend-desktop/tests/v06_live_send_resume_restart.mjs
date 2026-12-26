import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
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
function startServer(label, existingDataDir) {
  const dataDir = existingDataDir || mkdtempSync(resolve("target/v06-send-resume-restart-" + label + "-"));
  const child = spawn(resolve("target/debug/asend-desktop"), ["serve", "--data-dir", dataDir, "--bind", "127.0.0.1:0"], { stdio: ["ignore", "pipe", "pipe"] });
  let stderr = "";
  child.stderr.on("data", chunk => { stderr += chunk.toString(); });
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
  return { child, dataDir, ready, stderr: () => stderr };
}
async function stopServer(server) {
  if (!server) return { code: null, signal: null };
  if (server.child.exitCode !== null || server.child.signalCode !== null) {
    return { code: server.child.exitCode, signal: server.child.signalCode };
  }
  const exited = new Promise(resolve => server.child.once("exit", (code, signal) => resolve({ code, signal })));
  try { server.child.kill("SIGINT"); } catch {}
  let result = await Promise.race([exited, sleep(4000).then(() => null)]);
  if (!result) {
    try { server.child.kill("SIGKILL"); } catch {}
    result = await Promise.race([exited, sleep(1000).then(() => ({ code: null, signal: "SIGKILL" }))]);
  }
  return result;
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
function createReusableProxy(targetPort, stallThreshold) {
  const state = { mode: "stall", forwarded: 0, stalled: false, counting: false };
  const sockets = new Set();
  const server = net.createServer(client => {
    const upstream = net.connect(targetPort, "127.0.0.1");
    sockets.add(client); sockets.add(upstream);
    const cleanup = () => {
      sockets.delete(client); sockets.delete(upstream);
    };
    client.on("error", () => {});
    upstream.on("error", () => {});
    client.on("close", cleanup);
    upstream.on("close", cleanup);
    if (state.mode === "forward") {
      client.on("data", chunk => {
        if (state.counting) state.forwarded += chunk.length;
      });
      client.pipe(upstream);
      upstream.pipe(client);
      return;
    }
    client.on("close", () => { try { upstream.destroy(); } catch {} });
    upstream.on("close", () => { try { client.destroy(); } catch {} });
    client.on("data", chunk => {
      if (state.stalled) return;
      if (state.forwarded + chunk.length <= stallThreshold) {
        state.forwarded += chunk.length;
        upstream.write(chunk);
        return;
      }
      const room = Math.max(0, stallThreshold - state.forwarded);
      if (room > 0) upstream.write(chunk.subarray(0, room));
      state.forwarded += room;
      state.stalled = true;
      client.pause();
      upstream.pause();
    });
    upstream.on("data", chunk => {
      if (!state.stalled) { try { client.write(chunk); } catch {} }
    });
  });
  return {
    server,
    stats: () => ({ ...state }),
    release() {
      state.mode = "forward";
      state.forwarded = 0;
      state.counting = true;
      for (const socket of sockets) { try { socket.destroy(); } catch {} }
      sockets.clear();
    },
    close() {
      for (const socket of sockets) { try { socket.destroy(); } catch {} }
      sockets.clear();
      try { server.close(); } catch {}
    },
  };
}

const serverA = startServer("a1");
let serverA2 = null;
const serverB = startServer("b");
let browser, proxy, sendPromise;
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
  await apiB("PUT", `/api/v1/contacts/${localDomain}/${localPeer}`, { display_name: "真实重启续传联系人" });
  const runtimeB = (await apiB("POST", "/api/v1/runtime/start", { listen: "127.0.0.1:0", domain: targetDomain, peer: targetPeer })).data;
  const created = (await apiA("POST", "/api/v1/conversations", {
    operation_id: "v06-restart-conversation-1",
    local_domain: localDomain, local_peer: localPeer,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
  })).data;
  const conversationId = created.conversation_id;
  const dataPort = Number(runtimeB.data_listen_addr.split(":").pop());

  const fileSize = 4 * 1024 * 1024;
  const fileName = "send-resume-restart.bin";
  const sourceFile = resolve(serverA.dataDir, fileName);
  const payload = Buffer.alloc(fileSize);
  for (let index = 0; index < payload.length; index += 1) payload[index] = (index * 17) % 251;
  writeFileSync(sourceFile, payload);

  const stallThreshold = 256 * 1024;
  proxy = createReusableProxy(dataPort, stallThreshold);
  await new Promise((resolveListen, rejectListen) => proxy.server.listen(0, "127.0.0.1", resolveListen).once("error", rejectListen));
  const proxyAddr = "127.0.0.1:" + proxy.server.address().port;
  sendPromise = apiA("POST", "/api/v1/files/send", {
    operation_id: "v06-restart-send-initial",
    local_domain: localDomain, local_peer: localPeer, conversation_id: conversationId,
    addr: runtimeB.listen_addr, data_addr: proxyAddr,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
    path: sourceFile,
  }, false);
  let writingTask = null;
  for (let attempt = 0; attempt < 200; attempt += 1) {
    const files = (await apiB("GET", "/api/v1/files")).data.items;
    if (files.length && files[0].state === "WRITING") { writingTask = files[0]; break; }
    await sleep(20);
  }
  let stalledReady = false;
  for (let attempt = 0; attempt < 200; attempt += 1) {
    if (proxy.stats().stalled) { stalledReady = true; break; }
    await sleep(10);
  }
  check("real_transfer_reaches_writing_before_sender_failure", !!writingTask && stalledReady && writingTask.total_bytes === fileSize && proxy.stats().forwarded >= stallThreshold, { writingTask, stats: proxy.stats() });
  const pauseRes = await apiB("POST", "/api/v1/files/pause", { operation_id: "v06-restart-pause-1", transfer_id: writingTask.transfer_id });
  check("real_receiver_pause_sets_paused_epoch_one", pauseRes.data.state === "PAUSED" && pauseRes.data.epoch === 1, pauseRes.data);

  proxy.release();
  const initialSend = await sendPromise;
  sendPromise = null;
  check("initial_sender_failure_not_claimed_saved", initialSend.ok === false && !JSON.stringify(initialSend.data).includes('"state":"SAVED"'), { status: initialSend.status, data: initialSend.data });
  await sleep(250);

  const receiverResume = await apiB("POST", "/api/v1/files/resume", { operation_id: "v06-restart-receiver-resume-1", transfer_id: writingTask.transfer_id });
  check("receiver_local_continue_sets_armed_epoch_two", receiverResume.data.state === "ARMED" && receiverResume.data.epoch === 2, receiverResume.data);

  const preRestartTask = (await apiA("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  check("pre_restart_sender_files_persist_recoverable_outgoing_failure", preRestartTask && preRestartTask.direction === "outgoing" && preRestartTask.state === "FAILED" && preRestartTask.saved_evidence === false && preRestartTask.retry && preRestartTask.retry.path === sourceFile && preRestartTask.retry.data_addr === proxyAddr && preRestartTask.name === fileName, preRestartTask);

  // Real process restart of the sender on the same data directory. The new
  // process gets a new PID/token and must rediscover the persisted failure.
  const preRestartPid = serverA.child.pid;
  const restartExit = await stopServer(serverA);
  check("sender_process_stopped_cleanly_before_restart", serverA.child.exitCode !== null || serverA.child.signalCode !== null, { restartExit, pid: preRestartPid });
  const receiverDuringRestart = (await apiB("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  check("receiver_state_preserved_across_sender_process_stop", receiverDuringRestart && receiverDuringRestart.state === "ARMED" && receiverDuringRestart.epoch === 2 && receiverDuringRestart.saved_evidence === false, receiverDuringRestart);

  check("sender_restart_persists_real_state_files", existsSync(sourceFile) && existsSync(resolve(serverA.dataDir, "files.sqlite")) && existsSync(resolve(serverA.dataDir, "desktop-operations.json")), { dataDir: serverA.dataDir });
  serverA2 = startServer("a2", serverA.dataDir);
  const baseA2 = await serverA2.ready;
  const tokenA2 = (await (await fetch(baseA2 + "/")).text()).match(/name="asend-token" content="([^"]+)"/)?.[1];
  const postRestartPid = serverA2.child.pid;
  check("sender_process_restarted_as_new_process", !!tokenA2 && tokenA2 !== tokenA && postRestartPid !== preRestartPid, { preRestartPid, postRestartPid, tokenChanged: tokenA2 !== tokenA, baseA, baseA2 });
  const apiA2 = apiFor(baseA2, tokenA2);

  const senderFilesAfterRestart = await apiA2("GET", "/api/v1/files");
  const failedSenderTask = senderFilesAfterRestart.data.items.find(item => item.transfer_id === writingTask.transfer_id);
  check("sender_files_after_restart_keep_recoverable_outgoing_failure", senderFilesAfterRestart.data.capabilities.resume_send === true && failedSenderTask && failedSenderTask.direction === "outgoing" && failedSenderTask.state === "FAILED" && failedSenderTask.saved_evidence === false && failedSenderTask.conversation_id === conversationId && failedSenderTask.retry && failedSenderTask.retry.path === sourceFile && failedSenderTask.retry.addr === runtimeB.listen_addr && failedSenderTask.retry.data_addr === proxyAddr && failedSenderTask.retry.last_epoch === 1 && failedSenderTask.name === fileName, { senderFiles: senderFilesAfterRestart.data, failedSenderTask });

  const outDir = resolve(process.env.V06_OUT_DIR || "evidence/V06-LIVE-007");
  mkdirSync(outDir, { recursive: true });
  browser = await launchChrome(baseA2, 1440, 900);
  const { cdp } = browser;
  check("sender_ui_ready_after_restart", await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('nav-files')", 15000));
  await cdp.evaluate("document.getElementById('nav-files').click()");
  check("sender_ui_shows_failed_outgoing_row_after_restart", await cdp.waitFor(`document.getElementById('page-files').hidden === false && !!document.querySelector('#files .file-task[data-transfer-id="${writingTask.transfer_id}"][data-state="FAILED"]')`, 8000));
  const row = await cdp.evaluate(`(() => { const r=document.querySelector('#files .file-task[data-transfer-id="${writingTask.transfer_id}"]'); return { state:r.getAttribute('data-state'), text:r.innerText }; })()`);
  check("sender_ui_row_shows_real_name_and_retry_hint_after_restart", row.state === "FAILED" && row.text.includes(fileName) && row.text.includes("发出") && row.text.includes("失败") && row.text.includes("可继续发送"), row);
  await screenshot(cdp, resolve(outDir, "restart-failed-retry-1440.png"));
  await cdp.evaluate(`document.querySelector('#files .file-task[data-transfer-id="${writingTask.transfer_id}"]').click()`);
  check("sender_task_dialog_offers_resume_after_restart", await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '文件任务' && !!document.getElementById('file-task-send-resume')", 4000));
  const dialog = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, button:document.getElementById('file-task-send-resume').textContent, disabled:document.getElementById('file-task-send-resume').disabled})");
  check("sender_task_dialog_resume_button_is_real_after_restart", dialog.button.includes("继续发送") && dialog.disabled === false && dialog.text.includes("可继续发送") && dialog.text.includes("上次代次 1"), dialog);
  await screenshot(cdp, resolve(outDir, "restart-task-dialog-1440.png"));
  await cdp.evaluate("document.getElementById('file-task-send-resume').click()");
  const savedUi = await cdp.waitFor(`!!document.querySelector('#files .file-task[data-transfer-id="${writingTask.transfer_id}"][data-state="SAVED"]') && document.querySelector('dialog[open]') && document.querySelector('dialog[open]').innerText.includes('保存证据') && document.querySelector('dialog[open]').innerText.includes('有')`, 15000);
  check("sender_ui_resume_completes_saved_with_evidence_after_restart", savedUi, await cdp.evaluate("document.querySelector('dialog[open]') ? document.querySelector('dialog[open]').innerText : document.body.innerText"));
  const dataBytes = proxy.stats().forwarded;
  check("sender_ui_resume_skips_confirmed_prefix_after_restart", dataBytes > 0 && dataBytes < fileSize - 4096, { dataBytes, fileSize, skippedAtLeast: fileSize - dataBytes });

  const senderTask = (await apiA2("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  const receiverTask = (await apiB("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  check("sender_and_receiver_saved_after_restart_ui_resume", senderTask && senderTask.direction === "outgoing" && senderTask.state === "SAVED" && senderTask.saved_evidence === true && senderTask.final_digest_present === true && !senderTask.retry && receiverTask && receiverTask.direction === "incoming" && receiverTask.state === "SAVED" && receiverTask.epoch === 3 && receiverTask.saved_evidence === true && receiverTask.final_digest_present === true, { senderTask, receiverTask });
  const received = readFileSync(resolve(serverB.dataDir, "files", "output", fileName));
  check("receiver_output_bytes_match_after_restart_ui_resume", received.length === payload.length && received.equals(payload), { receivedLength: received.length });
  const finalRow = await cdp.evaluate(`(() => { const r=document.querySelector('#files .file-task[data-transfer-id="${writingTask.transfer_id}"]'); return { state:r.getAttribute('data-state'), text:r.innerText }; })()`);
  check("sender_ui_final_row_saved_with_evidence_after_restart", finalRow.state === "SAVED" && finalRow.text.includes("已保存") && finalRow.text.includes("保存证据 有") && finalRow.text.includes("4.0 MB"), finalRow);
  await screenshot(cdp, resolve(outDir, "restart-saved-1440.png"));

  console.log("V06_LIVE_SEND_RESUME_RESTART_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })), preRestartPid, postRestartPid, restartExit, baseA, baseA2, tokenChanged: tokenA2 !== tokenA, writingTask, pauseRes: pauseRes.data, receiverResume: receiverResume.data, preRestartTask, failedSenderTask, dialog, dataBytes, senderTask, receiverTask }));
} catch (error) {
  console.log("V06_LIVE_SEND_RESUME_RESTART_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks, stderrA1: serverA.stderr(), stderrA2: serverA2 ? serverA2.stderr() : "", stderrB: serverB.stderr() }));
  process.exitCode = 1;
} finally {
  try { proxy?.close(); } catch {}
  if (sendPromise) { try { await Promise.race([sendPromise.catch(() => {}), sleep(800)]); } catch {} }
  try { await browser?.close(); } catch {}
  for (const server of [serverA, serverA2, serverB]) {
    if (!server) continue;
    try { server.child.kill("SIGINT"); } catch {}
  }
  await sleep(250);
  for (const server of [serverA, serverA2, serverB]) {
    if (!server) continue;
    try { server.child.kill("SIGKILL"); } catch {}
  }
  const dirs = new Set([serverA.dataDir, serverB.dataDir]);
  for (const dir of dirs) {
    try { rmSync(dir, { recursive: true, force: true }); } catch {}
  }
}
