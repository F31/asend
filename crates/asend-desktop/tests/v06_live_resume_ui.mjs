import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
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
  const dataDir = mkdtempSync(resolve("target/v06-resume-ui-" + label + "-"));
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
function createProxy(targetPort, stallThreshold) {
  const sockets = new Set();
  let forwarded = 0;
  let stalled = false;
  const server = net.createServer(client => {
    const upstream = net.connect(targetPort, "127.0.0.1");
    sockets.add(client); sockets.add(upstream);
    if (stallThreshold === 0) {
      client.on("data", chunk => { forwarded += chunk.length; });
      client.on("error", () => {});
      upstream.on("error", () => {});
      client.on("close", () => { sockets.delete(client); });
      upstream.on("close", () => { sockets.delete(upstream); });
      client.pipe(upstream);
      upstream.pipe(client);
      return;
    }
    client.on("close", () => { sockets.delete(client); upstream.destroy(); });
    upstream.on("close", () => { sockets.delete(upstream); client.destroy(); });
    client.on("error", () => {});
    upstream.on("error", () => {});
    client.on("data", chunk => {
      if (stalled) return;
      if (forwarded + chunk.length <= stallThreshold) {
        forwarded += chunk.length;
        upstream.write(chunk);
        return;
      }
      const room = Math.max(0, stallThreshold - forwarded);
      if (room > 0) upstream.write(chunk.subarray(0, room));
      forwarded += room;
      stalled = true;
      client.pause();
      upstream.pause();
    });
    upstream.on("data", chunk => {
      if (!stalled) { try { client.write(chunk); } catch {} }
    });
  });
  return {
    server, sockets,
    stats: () => ({ forwarded, stalled }),
    close: () => {
      for (const socket of sockets) { try { socket.destroy(); } catch {} }
      sockets.clear();
      try { server.close(); } catch {}
    },
  };
}

const serverA = startServer("a");
const serverB = startServer("b");
let browser, stalledProxy, countingProxy, sendPromise;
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
  await apiB("PUT", `/api/v1/contacts/${localDomain}/${localPeer}`, { display_name: "真实续传联系人" });
  const runtimeB = (await apiB("POST", "/api/v1/runtime/start", { listen: "127.0.0.1:0", domain: targetDomain, peer: targetPeer })).data;
  const created = (await apiA("POST", "/api/v1/conversations", {
    operation_id: "v06-resume-ui-conversation-1",
    local_domain: localDomain, local_peer: localPeer,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
  })).data;
  const conversationId = created.conversation_id;
  const dataPort = Number(runtimeB.data_listen_addr.split(":").pop());

  const fileSize = 4 * 1024 * 1024;
  const sourceFile = resolve(serverA.dataDir, "resume-ui-real.bin");
  const payload = Buffer.alloc(fileSize);
  for (let index = 0; index < payload.length; index += 1) payload[index] = (index * 7) % 251;
  writeFileSync(sourceFile, payload);

  const stallThreshold = 256 * 1024;
  stalledProxy = createProxy(dataPort, stallThreshold);
  await new Promise((resolveListen, rejectListen) => stalledProxy.server.listen(0, "127.0.0.1", resolveListen).once("error", rejectListen));
  const stalledAddr = "127.0.0.1:" + stalledProxy.server.address().port;
  sendPromise = apiA("POST", "/api/v1/files/send", {
    operation_id: "v06-resume-ui-send-initial",
    local_domain: localDomain, local_peer: localPeer, conversation_id: conversationId,
    addr: runtimeB.listen_addr, data_addr: stalledAddr,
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
    if (stalledProxy.stats().stalled) { stalledReady = true; break; }
    await sleep(10);
  }
  check("real_transfer_reaches_writing_for_ui_resume", !!writingTask && stalledReady && writingTask.total_bytes === fileSize && stalledProxy.stats().forwarded >= stallThreshold, { writingTask, stats: stalledProxy.stats() });

  const outDir = resolve(process.env.V06_OUT_DIR || "evidence/V06-LIVE-004");
  mkdirSync(outDir, { recursive: true });
  browser = await launchChrome(baseB, 1440, 900);
  const { cdp } = browser;
  const openFiles = async () => {
    await cdp.evaluate("document.getElementById('nav-files').click()");
    return cdp.waitFor("document.getElementById('page-files').hidden === false && document.querySelectorAll('#files .file-task').length === 1", 8000);
  };
  check("ui_ready_during_writing", await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('nav-files')", 15000));
  check("ui_shows_writing_task", await openFiles());
  await cdp.evaluate("document.querySelector('#files .file-task').click()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '文件任务' && !!document.getElementById('file-task-pause')", 4000);
  await cdp.evaluate("document.getElementById('file-task-pause').click()");
  const pausedUi = await cdp.waitFor("!!document.getElementById('file-task-resume') && document.querySelector('dialog[open]').innerText.includes('已暂停')", 6000);
  const pausedApi = (await apiB("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  check("ui_pause_during_writing_sets_real_paused_epoch_one", pausedUi && pausedApi.state === "PAUSED" && pausedApi.epoch === 1 && pausedApi.saved_evidence === false, { pausedApi });
  await screenshot(cdp, resolve(outDir, "ui-paused-1440.png"));

  stalledProxy.close();
  stalledProxy = null;
  const initialSend = await sendPromise;
  sendPromise = null;
  check("initial_sender_failure_not_claimed_saved", initialSend.ok === false && !JSON.stringify(initialSend.data).includes('"state":"SAVED"'), { status: initialSend.status, data: initialSend.data });
  await sleep(250);
  const pausedAfterDisconnect = (await apiB("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  check("disconnect_does_not_overwrite_paused", pausedAfterDisconnect && pausedAfterDisconnect.state === "PAUSED" && pausedAfterDisconnect.epoch === 1 && pausedAfterDisconnect.saved_evidence === false, pausedAfterDisconnect);

  // Real browser user clicks the receiver "继续" button first (local ARMED
  // checkpoint epoch 2), then the sender performs protocol RESUME last_epoch=2.
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);
  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(250);
  check("ui_ready_after_pause_reload", await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('nav-files')", 15000));
  check("ui_reloaded_paused_task", await openFiles());
  await cdp.evaluate("document.querySelector('#files .file-task').click()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '文件任务' && !!document.getElementById('file-task-resume')", 4000);
  await cdp.evaluate("document.getElementById('file-task-resume').click()");
  const armedUi = await cdp.waitFor("!!document.getElementById('file-task-pause') && document.querySelector('dialog[open]').innerText.includes('已就绪')", 6000);
  const armedApi = (await apiB("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  check("ui_continue_advances_real_armed_checkpoint_epoch_two", armedUi && armedApi.state === "ARMED" && armedApi.epoch === 2 && armedApi.checkpoint_present === true && armedApi.saved_evidence === false, { armedApi });
  await screenshot(cdp, resolve(outDir, "ui-continued-armed-1440.png"));

  countingProxy = createProxy(dataPort, 0);
  await new Promise((resolveListen, rejectListen) => countingProxy.server.listen(0, "127.0.0.1", resolveListen).once("error", rejectListen));
  const countingAddr = "127.0.0.1:" + countingProxy.server.address().port;
  const resumed = await apiA("POST", "/api/v1/files/send/resume", {
    operation_id: "v06-resume-ui-send-resume-1",
    local_domain: localDomain, local_peer: localPeer, conversation_id: conversationId,
    addr: runtimeB.listen_addr, data_addr: countingAddr,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
    path: sourceFile,
    transfer_id: writingTask.transfer_id,
    last_epoch: 2,
  }, false);
  check("sender_resume_after_ui_continue_completes_saved_epoch_three", resumed.ok && resumed.data.state === "SAVED" && resumed.data.kind === "resume_send" && resumed.data.transfer_id === writingTask.transfer_id && resumed.data.epoch === 3 && /^[0-9a-f]{64}$/.test(resumed.data.final_digest || ""), { status: resumed.status, data: resumed.data });
  const dataBytes = countingProxy.stats().forwarded;
  check("sender_resume_after_ui_continue_skips_checkpoint_prefix", dataBytes > 0 && dataBytes < fileSize - 4096, { dataBytes, fileSize, skippedAtLeast: fileSize - dataBytes });
  const senderTask = (await apiA("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  const receiverTask = (await apiB("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  check("sender_and_receiver_saved_after_ui_continue_resume", senderTask && senderTask.direction === "outgoing" && senderTask.state === "SAVED" && senderTask.saved_evidence === true && receiverTask && receiverTask.direction === "incoming" && receiverTask.state === "SAVED" && receiverTask.epoch === 3 && receiverTask.saved_evidence === true && receiverTask.final_digest_present === true, { senderTask, receiverTask });
  const received = readFileSync(resolve(serverB.dataDir, "files", "output", "resume-ui-real.bin"));
  check("receiver_output_bytes_match_after_ui_continue_resume", received.length === payload.length && received.equals(payload), { receivedLength: received.length });

  // Real browser reload reflects final SAVED state after sender protocol resume.
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);
  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(250);
  check("ui_ready_after_final_resume_reload", await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('nav-files')", 15000));
  check("ui_final_saved_task_visible", await openFiles());
  const finalRow = await cdp.evaluate("(() => { const r=document.querySelector('#files .file-task'); return { state:r.getAttribute('data-state'), transfer:r.getAttribute('data-transfer-id'), text:r.innerText }; })()");
  check("ui_final_row_saved_with_evidence_after_real_resume", finalRow.state === "SAVED" && finalRow.transfer === writingTask.transfer_id && finalRow.text.includes("已保存") && finalRow.text.includes("保存证据 有") && finalRow.text.includes("4.0 MB"), finalRow);
  await screenshot(cdp, resolve(outDir, "ui-final-saved-1440.png"));

  console.log("V06_LIVE_RESUME_UI_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })), writingTask, pausedApi, armedApi, resumed: resumed.data, dataBytes, senderTask, receiverTask }));
} catch (error) {
  console.log("V06_LIVE_RESUME_UI_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
  process.exitCode = 1;
} finally {
  try { stalledProxy?.close(); } catch {}
  try { countingProxy?.close(); } catch {}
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
