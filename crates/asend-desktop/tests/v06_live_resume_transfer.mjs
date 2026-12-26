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
  const dataDir = mkdtempSync(resolve("target/v06-resume-" + label + "-"));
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
    operation_id: "v06-resume-conversation-1",
    local_domain: localDomain, local_peer: localPeer,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
  })).data;
  const conversationId = created.conversation_id;
  const dataPort = Number(runtimeB.data_listen_addr.split(":").pop());

  const fileSize = 4 * 1024 * 1024;
  const sourceFile = resolve(serverA.dataDir, "resume-real.bin");
  const payload = Buffer.alloc(fileSize);
  for (let index = 0; index < payload.length; index += 1) payload[index] = index % 251;
  writeFileSync(sourceFile, payload);

  // First send is intentionally stalled mid-WRITING so the receiver keeps a
  // real persisted checkpoint before the sender connection is broken.
  const stallThreshold = 256 * 1024;
  stalledProxy = createProxy(dataPort, stallThreshold);
  await new Promise((resolveListen, rejectListen) => stalledProxy.server.listen(0, "127.0.0.1", resolveListen).once("error", rejectListen));
  const stalledAddr = "127.0.0.1:" + stalledProxy.server.address().port;
  sendPromise = apiA("POST", "/api/v1/files/send", {
    operation_id: "v06-resume-send-initial",
    local_domain: localDomain, local_peer: localPeer, conversation_id: conversationId,
    addr: runtimeB.listen_addr, data_addr: stalledAddr,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
    path: sourceFile,
  }, false);
  let writingTask = null;
  const observedStates = [];
  for (let attempt = 0; attempt < 200; attempt += 1) {
    const files = (await apiB("GET", "/api/v1/files")).data.items;
    if (files.length) {
      if (observedStates[observedStates.length - 1] !== files[0].state) observedStates.push(files[0].state);
      if (files[0].state === "WRITING") { writingTask = files[0]; break; }
    }
    await sleep(20);
  }
  let stalledReady = false;
  for (let attempt = 0; attempt < 200; attempt += 1) {
    if (stalledProxy.stats().stalled) { stalledReady = true; break; }
    await sleep(10);
  }
  check("real_transfer_reaches_writing_and_stalls_before_resume", !!writingTask && stalledReady && observedStates.includes("WRITING") && writingTask.total_bytes === fileSize && writingTask.saved_evidence === false && stalledProxy.stats().forwarded >= stallThreshold, { writingTask, observedStates, stats: stalledProxy.stats() });
  await sleep(300);
  const pauseRes = await apiB("POST", "/api/v1/files/pause", { operation_id: "v06-resume-pause-1", transfer_id: writingTask.transfer_id });
  check("real_receiver_pause_keeps_checkpoint_at_epoch_one", pauseRes.data.state === "PAUSED" && pauseRes.data.epoch === 1, pauseRes.data);
  stalledProxy.close();
  stalledProxy = null;
  const initialSend = await sendPromise;
  sendPromise = null;
  check("initial_sender_failure_not_claimed_saved", initialSend.ok === false && !JSON.stringify(initialSend.data).includes('"state":"SAVED"'), { status: initialSend.status, data: initialSend.data });
  await sleep(250);
  const pausedTask = (await apiB("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  check("real_paused_transfer_persists_without_fake_saved_evidence", pausedTask && pausedTask.state === "PAUSED" && pausedTask.saved_evidence === false && pausedTask.checkpoint_present === false, pausedTask);

  // Real sender reconnect: the new API sends protocol RESUME with the original
  // transfer_id and last_epoch; receiver validates manifest/ranges and finishes.
  countingProxy = createProxy(dataPort, 0);
  await new Promise((resolveListen, rejectListen) => countingProxy.server.listen(0, "127.0.0.1", resolveListen).once("error", rejectListen));
  const countingAddr = "127.0.0.1:" + countingProxy.server.address().port;
  const resumed = await apiA("POST", "/api/v1/files/send/resume", {
    operation_id: "v06-resume-send-retry-1",
    local_domain: localDomain, local_peer: localPeer, conversation_id: conversationId,
    addr: runtimeB.listen_addr, data_addr: countingAddr,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
    path: sourceFile,
    transfer_id: writingTask.transfer_id,
    last_epoch: 1,
  }, false);
  check("real_sender_resume_api_completes_saved", resumed.ok && resumed.data.state === "SAVED" && resumed.data.transfer_id === writingTask.transfer_id && resumed.data.kind === "resume_send" && /^[0-9a-f]{64}$/.test(resumed.data.final_digest || "") && resumed.data.epoch >= 2, { status: resumed.status, data: resumed.data });
  const dataBytes = countingProxy.stats().forwarded;
  check("real_resume_skips_confirmed_prefix", dataBytes > 0 && dataBytes < fileSize - 4096, { dataBytes, fileSize, skippedAtLeast: fileSize - dataBytes });

  const senderTask = (await apiA("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  const receiverTask = (await apiB("GET", "/api/v1/files")).data.items.find(item => item.transfer_id === writingTask.transfer_id);
  check("sender_outgoing_saved_after_resume", senderTask && senderTask.direction === "outgoing" && senderTask.state === "SAVED" && senderTask.saved_evidence === true && senderTask.final_digest_present === true, senderTask);
  check("receiver_incoming_saved_after_resume", receiverTask && receiverTask.direction === "incoming" && receiverTask.state === "SAVED" && receiverTask.saved_evidence === true && receiverTask.final_digest_present === true && receiverTask.epoch === resumed.data.epoch, receiverTask);
  const receiverOutput = resolve(serverB.dataDir, "files", "output", "resume-real.bin");
  const received = readFileSync(receiverOutput);
  check("receiver_output_bytes_match_real_source_after_resume", received.length === payload.length && received.equals(payload), { receivedLength: received.length, expectedLength: payload.length });
  const receiverEvents = (await apiB("GET", "/api/v1/files/events")).data.events.filter(event => event.transfer_id === writingTask.transfer_id).map(event => event.state);
  check("receiver_events_show_pause_then_saved", receiverEvents[0] === "SAVED" && receiverEvents.includes("PAUSED") && receiverEvents.includes("ARMED") && receiverEvents.includes("LIST"), receiverEvents);

  const outDir = resolve(process.env.V06_OUT_DIR || "evidence/V06-LIVE-003");
  mkdirSync(outDir, { recursive: true });
  browser = await launchChrome(baseB, 1440, 900);
  const { cdp } = browser;
  check("receiver_ui_ready_after_resume", await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('nav-files')", 15000));
  await cdp.evaluate("document.getElementById('nav-files').click()");
  check("ui_shows_single_saved_task_after_resume", await cdp.waitFor("document.getElementById('page-files').hidden === false && document.querySelectorAll('#files .file-task').length === 1", 8000));
  const row = await cdp.evaluate("(() => { const r=document.querySelector('#files .file-task'); return { state:r.getAttribute('data-state'), transfer:r.getAttribute('data-transfer-id'), text:r.innerText, summary:document.getElementById('files-summary').textContent }; })()");
  check("ui_real_resumed_row_saved_with_evidence", row.state === "SAVED" && row.transfer === writingTask.transfer_id && row.text.includes("已保存") && row.text.includes("保存证据 有") && row.text.includes("4.0 MB"), row);
  await screenshot(cdp, resolve(outDir, "resumed-saved-1440.png"));

  console.log("V06_LIVE_RESUME_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })), observedStates, writingTask, pausedTask, resumed: resumed.data, dataBytes, senderTask, receiverTask, receiverEvents }));
} catch (error) {
  console.log("V06_LIVE_RESUME_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks, stderrA: serverA.stderr(), stderrB: serverB.stderr() }));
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
