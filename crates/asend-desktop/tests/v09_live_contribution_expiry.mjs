import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { spawn, spawnSync } from "node:child_process";
import { launchChrome, screenshot } from "./v01_lib.mjs";

const sleep = ms => new Promise(r => setTimeout(r, ms));
const checks = [];
function check(name, condition, detail) {
  checks.push({ name, ok: !!condition, detail });
  if (!condition) throw new Error(name + (detail === undefined ? "" : ": " + (typeof detail === "string" ? detail : JSON.stringify(detail))));
}
function startServer(label, dataDir) {
  const dir = dataDir || mkdtempSync(resolve("target/v09-live-" + label + "-"));
  const child = spawn(resolve("target/debug/asend-desktop"), ["serve", "--data-dir", dir, "--bind", "127.0.0.1:0"], { stdio: ["ignore", "pipe", "pipe"] });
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
  return { child, dataDir: dir, ready };
}
function apiFor(base, token) {
  return async (method, path, body) => {
    const response = await fetch(base + path, {
      method,
      headers: { "X-Asend-Token": token, "Origin": base, "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const data = await response.json().catch(() => null);
    if (!response.ok) throw new Error(`${method} ${path} ${response.status} ${JSON.stringify(data)}`);
    return data;
  };
}
const groupId = "cc".repeat(16);
const localDomain = "11".repeat(16), localPeer = "12".repeat(16);
const targetDomain = "21".repeat(16), targetPeer = "22".repeat(16);
const dataDirB = mkdtempSync(resolve("target/v09-live-b-"));
const groupSave = spawnSync(resolve("target/debug/asend-cli"), [
  "group-save",
  "--data-dir", dataDirB,
  "--conversation-id", groupId,
  "--epoch", "1",
  "--member", `${targetDomain}:${targetPeer}:${"91".repeat(32)}`,
  "--member", `${localDomain}:${localPeer}:${"92".repeat(32)}`,
], { encoding: "utf8" });
if (groupSave.status !== 0) {
  console.log("V09_LIVE_CONTRIBUTION_EXPIRY_RESULT " + JSON.stringify({ ok: false, error: "group-save failed", stdout: groupSave.stdout, stderr: groupSave.stderr }));
  process.exit(1);
}
const serverA = startServer("a");
const serverB = startServer("b", dataDirB);
let browser;
try {
  const [baseA, baseB] = await Promise.all([serverA.ready, serverB.ready]);
  const tokenA = (await (await fetch(baseA + "/")).text()).match(/name="asend-token" content="([^"]+)"/)?.[1];
  const tokenB = (await (await fetch(baseB + "/")).text()).match(/name="asend-token" content="([^"]+)"/)?.[1];
  if (!tokenA || !tokenB) throw new Error("session token missing");
  const apiA = apiFor(baseA, tokenA);
  const apiB = apiFor(baseB, tokenB);
  const inviteA = await apiA("POST", "/api/v1/connect/invite", { domain: localDomain, peer: localPeer });
  const inviteB = await apiB("POST", "/api/v1/connect/invite", { domain: targetDomain, peer: targetPeer });
  await apiA("POST", "/api/v1/runtime/trust", { domain: targetDomain, peer: targetPeer, endpoint: inviteB.endpoint_id });
  await apiB("POST", "/api/v1/runtime/trust", { domain: localDomain, peer: localPeer, endpoint: inviteA.endpoint_id });
  const runtimeB = await apiB("POST", "/api/v1/runtime/start", { listen: "127.0.0.1:0", domain: targetDomain, peer: targetPeer });
  const groupSent = await apiA("POST", "/api/v1/group/send", {
    operation_id: "v09-live-group-msg-1",
    local_domain: localDomain, local_peer: localPeer,
    conversation_id: groupId,
    members: [{ domain: targetDomain, peer: targetPeer, endpoint: inviteB.endpoint_id, addr: runtimeB.listen_addr, key: "dd".repeat(16) }],
    text: "真实协传失效界面测试群聊消息",
  });
  check("real_group_message_delivered", groupSent.delivered === 1 && groupSent.failed === 0, groupSent);

  const nowMs = Date.now();
  const expires = nowMs + 600000;
  const actions = ["storage", "retrieve", "contribute"];
  const node = await apiB("POST", "/api/v1/hosting/nodes", {
    operation_id: "v09-node-1", local_domain: targetDomain, local_peer: targetPeer,
    endpoint_id: "91".repeat(32), service_domain: "a1".repeat(16), service_peer: "a2".repeat(16),
    provider_kind: "self_hosted", tenant_id: null, instance_generation: 1, capabilities: ["storage", "retrieve"],
  });
  const device = await apiB("POST", "/api/v1/hosting/grants/device", {
    operation_id: "v09-device-1", local_domain: targetDomain, local_peer: targetPeer,
    node_id: node.node_id, actions, storage_limit_bytes: 4096, bandwidth_limit_bps: 1000000,
    retention_ms: 600000, expires_at_ms: expires, device_generation: 1,
  });
  const groupGrant = await apiB("POST", "/api/v1/hosting/grants/group", {
    operation_id: "v09-group-1", local_domain: targetDomain, local_peer: targetPeer,
    group_id: groupId, node_id: node.node_id, actions, storage_limit_bytes: 4096,
    bandwidth_limit_bps: 1000000, retention_ms: 600000, expires_at_ms: expires, device_generation: 1,
  });
  const permit = await apiB("POST", "/api/v1/hosting/permits", {
    operation_id: "v09-permit-1", local_domain: targetDomain, local_peer: targetPeer,
    node_id: node.node_id, group_id: groupId, device_grant_id: device.grant_id,
    group_grant_id: groupGrant.grant_id, expected_device_revision: 1, expected_group_revision: 1,
    expected_device_generation: 1, expected_instance_generation: 1, expires_at_ms: expires,
  });
  const assignment = await apiB("POST", "/api/v1/hosting/assignments", {
    operation_id: "v09-assignment-1", local_domain: targetDomain, local_peer: targetPeer, permit_id: permit.grant_id,
  });
  const lease = await apiB("POST", "/api/v1/hosting/leases", {
    operation_id: "v09-lease-1", local_domain: targetDomain, local_peer: targetPeer,
    assignment_id: assignment.assignment_id, lease_until_ms: expires,
  });
  const sourcePath = resolve(serverB.dataDir, "v09-hosted-source.bin");
  const hostedBytes = "real live contribution expiry hosted bytes";
  writeFileSync(sourcePath, hostedBytes);
  const imported = await apiB("POST", "/api/v1/hosting/objects/import", {
    operation_id: "v09-import-1", local_domain: targetDomain, local_peer: targetPeer,
    assignment_id: assignment.assignment_id, lease_id: lease.lease.lease_id, writer_generation: 1,
    source_path: sourcePath, retention_ms: 600000,
  });
  const objectId = imported.object_id;
  check("real_hosting_object_published", imported.state === "PUBLISHED", imported);
  rmSync(sourcePath);
  const personalOriginal = resolve(serverB.dataDir, "v09-member-personal-original.bin");
  writeFileSync(personalOriginal, "member personal original survives expiry");

  const outDir = resolve(process.env.V09_OUT_DIR || "evidence/HOST-18/live");
  mkdirSync(outDir, { recursive: true });
  browser = await launchChrome(baseB, 1440, 900);
  const { cdp } = browser;
  check("ui_ready_with_real_group", await cdp.waitFor(`document.readyState === 'complete' && !!document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]')`, 15000));
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').click()`);
  check("ui_group_thread_ready", await cdp.waitFor("document.getElementById('thread-name').textContent === '群组 cccccccc' && !!document.getElementById('info-manage')", 8000));
  await cdp.evaluate("document.getElementById('info-manage').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群管理'", 4000);
  await cdp.evaluate("document.getElementById('manage-hosting').click()");
  check("files101_object_rendered_from_real_projection", await cdp.waitFor(`!!document.getElementById('hosting-save-${objectId}') && !!document.getElementById('hosting-contribute-enable-${objectId}')`, 8000));
  await cdp.evaluate(`(() => {
    const set=(id,v)=>{const n=document.getElementById(id); n.value=v; n.dispatchEvent(new Event('input',{bubbles:true}));};
    set('hosting-member-domain', ${JSON.stringify(localDomain)});
    set('hosting-member-peer', ${JSON.stringify(localPeer)});
    set('hosting-save-filename', 'v09-saved-by-member.bin');
    set('hosting-contribute-bandwidth', '100000');
    document.getElementById('hosting-contribute-consent').checked = true;
  })()`);
  await cdp.evaluate(`document.getElementById('hosting-save-${objectId}').click()`);
  check("local_save_real_saved_before_expiry", await cdp.waitFor("document.getElementById('hosting-files101-status').textContent.includes('state=SAVED')", 8000));
  await cdp.evaluate(`document.getElementById('hosting-contribute-enable-${objectId}').click()`);
  check("contribution_enabled_from_ui", await cdp.waitFor("document.getElementById('hosting-files101-status').textContent.includes('成员协传已启用') && !!document.querySelector('.hosting-contribution-card')", 8000));
  const active = (await apiB("GET", "/api/v1/hosting")).contributions[0];
  const contributionId = active.contribution_id;
  await apiB("POST", "/api/v1/hosting/contributions/upload", {
    operation_id: "v09-contribution-upload-1", local_domain: localDomain, local_peer: localPeer,
    contribution_id: contributionId, bytes: 32,
  });
  await cdp.evaluate("document.getElementById('hosting-refresh').click()");
  check("contribution_ui_shows_real_uploaded_bytes", await cdp.waitFor(`document.querySelector('.hosting-contribution-card[data-contribution-id="${contributionId}"]').innerText.includes('已上传：32 字节')`, 6000));
  await screenshot(cdp, resolve(outDir, "contribution-active-1440.png"));

  const beforeRevoke = await apiB("GET", "/api/v1/hosting");
  const assignmentRevision = beforeRevoke.items[0].revision;
  await apiB("POST", "/api/v1/hosting/assignments/revoke", {
    operation_id: "v09-revoke-assignment", local_domain: targetDomain, local_peer: targetPeer,
    assignment_id: assignment.assignment_id, expected_revision: assignmentRevision,
  });
  await cdp.evaluate("document.getElementById('hosting-refresh').click()");
  check("revoked_assignment_ui_renders_contribution_expired", await cdp.waitFor(`(() => { const c = document.querySelector('.hosting-contribution-card[data-contribution-id="${contributionId}"]'); return !!c && c.innerText.includes('EXPIRED') && c.innerText.includes('协传已过期或随托管撤销/清理失效') && c.innerText.includes('已上传：32 字节'); })()`, 8000));
  const noStop = await cdp.evaluate(`!document.getElementById('hosting-stop-${contributionId}')`);
  check("expired_contribution_has_no_stop_button", noStop === true, noStop);
  const revokedObject = await cdp.evaluate(`(() => { const card = document.querySelector('.hosting-object-card[data-object-id="${objectId}"]'); return { save: !!document.getElementById('hosting-save-${objectId}'), contribute: !!document.getElementById('hosting-contribute-enable-${objectId}'), text: card ? card.innerText : '' }; })()`);
  check("revoked_assignment_hides_object_save_and_contribute_entry", !revokedObject.save && !revokedObject.contribute && revokedObject.text.includes("所属托管分配为 REVOKED") && revokedObject.text.includes("入口已关闭"), revokedObject);

  const afterRevoke = await apiB("GET", "/api/v1/hosting");
  const expired = afterRevoke.contributions.find(c => c.contribution_id === contributionId);
  check("contribution_real_api_expired_keeps_uploaded_bytes", expired && expired.state === "EXPIRED" && expired.uploaded_bytes === 32, expired);
  const uploadAfter = await fetch(baseB + "/api/v1/hosting/contributions/upload", {
    method: "POST",
    headers: { "X-Asend-Token": tokenB, "Origin": baseB, "Content-Type": "application/json" },
    body: JSON.stringify({ operation_id: "v09-upload-after-expiry", local_domain: localDomain, local_peer: localPeer, contribution_id: contributionId, bytes: 1 }),
  });
  check("expired_contribution_new_upload_rejected", uploadAfter.status === 409 && (await uploadAfter.text()).includes("HOSTING_CONTRIBUTION_EXPIRED"), uploadAfter.status);
  const savedPath = resolve(serverB.dataDir, "files", "output", "v09-saved-by-member.bin");
  check("saved_and_personal_original_survive_expiry", readFileSync(savedPath, "utf8") === hostedBytes && readFileSync(personalOriginal, "utf8") === "member personal original survives expiry");
  await screenshot(cdp, resolve(outDir, "contribution-expired-1440.png"));

  console.log("V09_LIVE_CONTRIBUTION_EXPIRY_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })), contributionId }));
} catch (error) {
  console.log("V09_LIVE_CONTRIBUTION_EXPIRY_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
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
