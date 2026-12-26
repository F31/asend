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
  const dir = dataDir || mkdtempSync(resolve("target/v08-live-" + label + "-"));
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
const dataDirB = mkdtempSync(resolve("target/v08-live-b-"));
const groupSave = spawnSync(resolve("target/debug/asend-cli"), [
  "group-save",
  "--data-dir", dataDirB,
  "--conversation-id", groupId,
  "--epoch", "1",
  "--member", `${targetDomain}:${targetPeer}:${"91".repeat(32)}`,
  "--member", `${localDomain}:${localPeer}:${"92".repeat(32)}`,
], { encoding: "utf8" });
if (groupSave.status !== 0) {
  console.log("V08_LIVE_HOSTING_FILES101_RESULT " + JSON.stringify({ ok: false, error: "group-save failed", stdout: groupSave.stdout, stderr: groupSave.stderr }));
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
    operation_id: "v08-live-group-msg-1",
    local_domain: localDomain, local_peer: localPeer,
    conversation_id: groupId,
    members: [{ domain: targetDomain, peer: targetPeer, endpoint: inviteB.endpoint_id, addr: runtimeB.listen_addr, key: "dd".repeat(16) }],
    text: "真实 files101 界面测试群聊消息",
  });
  check("real_group_message_delivered", groupSent.delivered === 1 && groupSent.failed === 0, groupSent);

  const nowMs = Date.now();
  const expires = nowMs + 600000;
  const actions = ["storage", "retrieve", "contribute"];
  const node = await apiB("POST", "/api/v1/hosting/nodes", {
    operation_id: "v08-node-1", local_domain: targetDomain, local_peer: targetPeer,
    endpoint_id: "91".repeat(32), service_domain: "a1".repeat(16), service_peer: "a2".repeat(16),
    provider_kind: "self_hosted", tenant_id: null, instance_generation: 1, capabilities: ["storage", "retrieve"],
  });
  const device = await apiB("POST", "/api/v1/hosting/grants/device", {
    operation_id: "v08-device-1", local_domain: targetDomain, local_peer: targetPeer,
    node_id: node.node_id, actions, storage_limit_bytes: 4096, bandwidth_limit_bps: 1000000,
    retention_ms: 600000, expires_at_ms: expires, device_generation: 1,
  });
  const groupGrant = await apiB("POST", "/api/v1/hosting/grants/group", {
    operation_id: "v08-group-1", local_domain: targetDomain, local_peer: targetPeer,
    group_id: groupId, node_id: node.node_id, actions, storage_limit_bytes: 4096,
    bandwidth_limit_bps: 1000000, retention_ms: 600000, expires_at_ms: expires, device_generation: 1,
  });
  const permit = await apiB("POST", "/api/v1/hosting/permits", {
    operation_id: "v08-permit-1", local_domain: targetDomain, local_peer: targetPeer,
    node_id: node.node_id, group_id: groupId, device_grant_id: device.grant_id,
    group_grant_id: groupGrant.grant_id, expected_device_revision: 1, expected_group_revision: 1,
    expected_device_generation: 1, expected_instance_generation: 1, expires_at_ms: expires,
  });
  const assignment = await apiB("POST", "/api/v1/hosting/assignments", {
    operation_id: "v08-assignment-1", local_domain: targetDomain, local_peer: targetPeer, permit_id: permit.grant_id,
  });
  const lease = await apiB("POST", "/api/v1/hosting/leases", {
    operation_id: "v08-lease-1", local_domain: targetDomain, local_peer: targetPeer,
    assignment_id: assignment.assignment_id, lease_until_ms: expires,
  });
  const sourcePath = resolve(serverB.dataDir, "v08-hosted-source.bin");
  const hostedBytes = "real live files101 hosted bytes for nd45 nd46 nd47";
  writeFileSync(sourcePath, hostedBytes);
  const imported = await apiB("POST", "/api/v1/hosting/objects/import", {
    operation_id: "v08-import-1", local_domain: targetDomain, local_peer: targetPeer,
    assignment_id: assignment.assignment_id, lease_id: lease.lease.lease_id, writer_generation: 1,
    source_path: sourcePath, retention_ms: 600000,
  });
  const objectId = imported.object_id;
  check("real_hosting_object_published", imported.state === "PUBLISHED", imported);
  rmSync(sourcePath);
  const personalOriginal = resolve(serverB.dataDir, "member-personal-original.bin");
  writeFileSync(personalOriginal, "member personal original must stay intact");

  const outDir = resolve(process.env.V08_OUT_DIR || "evidence/HOST-16/live");
  mkdirSync(outDir, { recursive: true });
  browser = await launchChrome(baseB, 1440, 900);
  const { cdp } = browser;
  check("ui_ready_with_real_group", await cdp.waitFor(`document.readyState === 'complete' && !!document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]')`, 15000));
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').click()`);
  check("ui_group_thread_ready", await cdp.waitFor("document.getElementById('thread-name').textContent === '群组 cccccccc' && !!document.getElementById('info-manage')", 8000));
  await cdp.evaluate("document.getElementById('info-manage').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群管理'", 4000);
  await cdp.evaluate("document.getElementById('manage-hosting').click()");
  check("hosting_wizard_opens", await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '群组托管' && !!document.getElementById('hosting-files101')", 5000));
  check("files101_object_rendered_from_real_projection", await cdp.waitFor(`!!document.getElementById('hosting-save-${objectId}') && !!document.getElementById('hosting-contribute-enable-${objectId}')`, 8000));
  const objectText = await cdp.evaluate(`document.querySelector('.hosting-object-card[data-object-id="${objectId}"]').innerText`);
  check("files101_object_shows_size_retention_and_id", objectText.includes(String(hostedBytes.length)) && objectText.includes(objectId) && objectText.includes("PUBLISHED"), objectText);
  const initialUi = await cdp.evaluate("({consent:document.getElementById('hosting-contribute-consent').checked, filename:document.getElementById('hosting-save-filename').value, contributions:document.getElementById('hosting-files101-contributions').innerText})");
  check("files101_ui_defaults_consent_off_and_no_contribution", initialUi.consent === false && initialUi.filename === "hosted-download.bin" && initialUi.contributions.includes("暂无成员协传记录"), initialUi);
  await screenshot(cdp, resolve(outDir, "files101-objects-1440.png"));

  // Member identity for save/contribute in this browser session.
  await cdp.evaluate(`(() => {
    const set=(id,v)=>{const n=document.getElementById(id); n.value=v; n.dispatchEvent(new Event('input',{bubbles:true}));};
    set('hosting-member-domain', ${JSON.stringify(localDomain)});
    set('hosting-member-peer', ${JSON.stringify(localPeer)});
    set('hosting-save-filename', 'ui-saved.bin');
    set('hosting-contribute-bandwidth', '100000');
  })()`);

  // ND46: clicking without explicit consent must not create contribution or upload log.
  await cdp.evaluate(`document.getElementById('hosting-contribute-enable-${objectId}').click()`);
  check("contribution_without_consent_ui_refuses", await cdp.waitFor("document.getElementById('hosting-files101-status').textContent.includes('需先勾选设备所有者明确同意')", 4000));
  const afterNoConsent = await apiB("GET", "/api/v1/hosting");
  check("contribution_without_consent_no_real_record", Array.isArray(afterNoConsent.contributions) && afterNoConsent.contributions.length === 0, afterNoConsent.contributions);
  await screenshot(cdp, resolve(outDir, "files101-consent-required-1440.png"));

  // ND47: explicit consent enables real contribution; UI shows group/object/bandwidth/expiry/uploaded bytes.
  await cdp.evaluate("document.getElementById('hosting-contribute-consent').checked = true");
  await cdp.evaluate(`document.getElementById('hosting-contribute-enable-${objectId}').click()`);
  check("contribution_enabled_from_ui", await cdp.waitFor("document.getElementById('hosting-files101-status').textContent.includes('成员协传已启用') && !!document.querySelector('.hosting-contribution-card')", 8000));
  const afterEnable = await apiB("GET", "/api/v1/hosting");
  const contribution = afterEnable.contributions[0];
  check("contribution_real_api_active", contribution && contribution.object_id === objectId && contribution.group_id === groupId && contribution.state === "ACTIVE" && contribution.uploaded_bytes === 0 && contribution.max_bandwidth_bps === 100000, contribution);
  const contributionId = contribution.contribution_id;
  const contributionText = await cdp.evaluate(`document.querySelector('.hosting-contribution-card[data-contribution-id="${contributionId}"]').innerText`);
  check("contribution_card_shows_required_fields", contributionText.includes(groupId) && contributionText.includes(objectId) && contributionText.includes("100000 bps") && contributionText.includes(String(contribution.expires_at_ms)) && contributionText.includes("已上传：0 字节"), contributionText);

  // Real upload accounting (server-side route) is reflected by UI refresh, not fabricated.
  await apiB("POST", "/api/v1/hosting/contributions/upload", {
    operation_id: "v08-contribution-upload-1", local_domain: localDomain, local_peer: localPeer,
    contribution_id: contributionId, bytes: 48,
  });
  await cdp.evaluate("document.getElementById('hosting-refresh').click()");
  check("contribution_ui_reflects_real_uploaded_bytes", await cdp.waitFor(`document.querySelector('.hosting-contribution-card[data-contribution-id="${contributionId}"]').innerText.includes('已上传：48 字节')`, 6000));

  // ND45: save hosted object to local file commit barrier from UI after source is gone.
  await cdp.evaluate(`document.getElementById('hosting-save-${objectId}').click()`);
  check("local_save_from_ui_reports_real_saved", await cdp.waitFor("document.getElementById('hosting-files101-status').textContent.includes('已保存到本机（真实文件提交屏障）') && document.getElementById('hosting-files101-status').textContent.includes('state=SAVED') && document.getElementById('hosting-files101-status').textContent.includes('saved_evidence=是')", 8000));
  const saveStatus = await cdp.evaluate("document.getElementById('hosting-files101-status').textContent");
  check("local_save_ui_shows_bytes_and_transfer", saveStatus.includes("delivered_bytes=" + hostedBytes.length) && saveStatus.includes("transfer="), saveStatus);
  const savedPath = resolve(serverB.dataDir, "files", "output", "ui-saved.bin");
  check("local_save_real_output_bytes_match", readFileSync(savedPath, "utf8") === hostedBytes, { savedPath });
  await screenshot(cdp, resolve(outDir, "files101-saved-active-contribution-1440.png"));

  // ND47: stop contribution via UI; record stays with uploaded bytes, local files survive.
  await cdp.evaluate(`document.getElementById('hosting-stop-${contributionId}').click()`);
  check("contribution_stopped_from_ui", await cdp.waitFor("document.getElementById('hosting-files101-status').textContent.includes('成员协传已停用')", 8000));
  const stoppedStatus = await cdp.evaluate("document.getElementById('hosting-files101-status').textContent");
  check("contribution_stop_ui_states_retention_and_no_delete", stoppedStatus.includes("state=STOPPED") && stoppedStatus.includes("uploaded_bytes=48") && stoppedStatus.includes("不会删除本机原件或已保存副本"), stoppedStatus);
  check("contribution_stopped_rendered_with_bytes", await cdp.waitFor(`document.querySelector('.hosting-contribution-card[data-contribution-id="${contributionId}"]').innerText.includes('STOPPED') && document.querySelector('.hosting-contribution-card[data-contribution-id="${contributionId}"]').innerText.includes('已上传：48 字节')`, 6000));
  const afterStop = await apiB("GET", "/api/v1/hosting");
  const stopped = afterStop.contributions.find(c => c.contribution_id === contributionId);
  check("contribution_real_api_stopped_keeps_bytes", stopped && stopped.state === "STOPPED" && stopped.uploaded_bytes === 48 && stopped.revision === 3, stopped);
  check("local_saved_and_personal_original_survive_stop", readFileSync(savedPath, "utf8") === hostedBytes && readFileSync(personalOriginal, "utf8") === "member personal original must stay intact");
  const uploadAfterStop = await fetch(baseB + "/api/v1/hosting/contributions/upload", {
    method: "POST",
    headers: { "X-Asend-Token": tokenB, "Origin": baseB, "Content-Type": "application/json" },
    body: JSON.stringify({ operation_id: "v08-contribution-upload-after-stop", local_domain: localDomain, local_peer: localPeer, contribution_id: contributionId, bytes: 1 }),
  });
  check("contribution_new_upload_rejected_after_stop", uploadAfterStop.status === 409 && (await uploadAfterStop.text()).includes("HOSTING_CONTRIBUTION_STOPPED"), uploadAfterStop.status);
  await screenshot(cdp, resolve(outDir, "files101-stopped-1440.png"));

  console.log("V08_LIVE_HOSTING_FILES101_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })), objectId, contributionId }));
} catch (error) {
  console.log("V08_LIVE_HOSTING_FILES101_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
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
