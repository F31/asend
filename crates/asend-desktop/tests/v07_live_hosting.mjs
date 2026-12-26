import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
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
  const dir = dataDir || mkdtempSync(resolve("target/v07-live-" + label + "-"));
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
const dataDirB = mkdtempSync(resolve("target/v07-live-b-"));
const groupSave = spawnSync(resolve("target/debug/asend-cli"), [
  "group-save",
  "--data-dir", dataDirB,
  "--conversation-id", groupId,
  "--epoch", "1",
  "--member", `${targetDomain}:${targetPeer}:${"91".repeat(32)}`,
  "--member", `${localDomain}:${localPeer}:${"92".repeat(32)}`,
], { encoding: "utf8" });
if (groupSave.status !== 0) {
  console.log("V07_LIVE_HOSTING_RESULT " + JSON.stringify({ ok: false, error: "group-save failed", stdout: groupSave.stdout, stderr: groupSave.stderr }));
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
    operation_id: "v07-live-group-msg-1",
    local_domain: localDomain, local_peer: localPeer,
    conversation_id: groupId,
    members: [{ domain: targetDomain, peer: targetPeer, endpoint: inviteB.endpoint_id, addr: runtimeB.listen_addr, key: "dd".repeat(16) }],
    text: "真实托管向导群聊消息",
  });
  check("real_group_message_delivered", groupSent.delivered === 1 && groupSent.failed === 0, groupSent);
  let groupSummary = null;
  for (let attempt = 0; attempt < 60; attempt += 1) {
    const inbox = await apiB("GET", "/api/v1/inbox?filter=all");
    groupSummary = inbox.conversations.find(item => item.conversation_id === groupId) || null;
    if (groupSummary) break;
    await sleep(50);
  }
  check("real_group_conversation_visible_for_wizard", !!groupSummary && groupSummary.kind === "group", groupSummary);

  const emptyHosting = await apiB("GET", "/api/v1/hosting");
  check("hosting_initially_empty_before_preview", emptyHosting.available === false && emptyHosting.items.length === 0 && emptyHosting.grants.length === 0, emptyHosting);

  const outDir = resolve(process.env.V07_OUT_DIR || "evidence/HOST-07");
  mkdirSync(outDir, { recursive: true });
  browser = await launchChrome(baseB, 1440, 900);
  const { cdp } = browser;
  check("ui_ready_with_real_group", await cdp.waitFor(`document.readyState === 'complete' && !!document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]')`, 15000));
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').click()`);
  check("ui_group_thread_ready", await cdp.waitFor("document.getElementById('thread-name').textContent === '群组 cccccccc' && !!document.getElementById('info-manage')", 8000));
  await cdp.evaluate("document.getElementById('info-manage').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群管理'", 4000);
  const hostingEntry = await cdp.evaluate("(() => { const e=document.getElementById('manage-hosting'); return e ? {disabled:e.disabled, text:e.innerText} : null; })()");
  check("real_group_manage_hosting_entry_enabled", hostingEntry && !hostingEntry.disabled && hostingEntry.text.includes("群组托管") && hostingEntry.text.includes("预览"), hostingEntry);
  await cdp.evaluate("document.getElementById('manage-hosting').click()");
  check("hosting_wizard_opens_from_real_group", await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '群组托管' && !!document.getElementById('hosting-wizard')", 5000));
  check("hosting_wizard_reads_real_projection", await cdp.waitFor("document.getElementById('hosting-status').textContent.includes('真实托管状态') && document.getElementById('hosting-existing').innerText.includes('当前状态：unavailable')", 6000));
  const sourceFile = resolve(serverB.dataDir, "wizard-live-source.bin");
  await cdp.evaluate(`(() => {
    const set=(id,v)=>{const n=document.getElementById(id); n.value=v; n.dispatchEvent(new Event('input',{bubbles:true}));};
    set('hosting-endpoint', ${JSON.stringify(inviteB.endpoint_id)});
    set('hosting-service-domain', 'a1'.repeat(16));
    set('hosting-service-peer', 'a2'.repeat(16));
    set('hosting-local-domain', ${JSON.stringify(targetDomain)});
    set('hosting-local-peer', ${JSON.stringify(targetPeer)});
    set('hosting-storage-bytes', '4096');
    set('hosting-retention-ms', '600000');
    set('hosting-file-path', ${JSON.stringify(sourceFile)});
  })()`);
  await screenshot(cdp, resolve(outDir, "hosting-options-1440.png"));
  await cdp.evaluate("document.getElementById('hosting-preview-button').click()");
  check("hosting_preview_shows_options_without_writing", await cdp.waitFor("!!document.getElementById('hosting-confirm') && document.getElementById('hosting-preview-box').innerText.includes('确认托管预览')", 4000));
  const preview = await cdp.evaluate("({text:document.getElementById('hosting-preview-box').innerText, status:document.getElementById('hosting-status').textContent})");
  check("hosting_preview_states_scope_limits_and_warnings", preview.text.includes(groupId) && preview.text.includes("允许服务：存储、取件路径") && preview.text.includes("存储配额：4096 字节") && preview.text.includes("保留期：600000 毫秒") && preview.text.includes("仅导入所选单文件") && preview.text.includes("不会自动迁走私聊") && preview.text.includes("不会自动改用其他来源") && preview.text.includes("不会显示为可用") && preview.status.includes("尚未写入"), preview);
  const afterPreview = await apiB("GET", "/api/v1/hosting");
  check("hosting_preview_performs_no_writes", afterPreview.items.length === 0 && afterPreview.grants.length === 0, afterPreview);
  await screenshot(cdp, resolve(outDir, "hosting-preview-1440.png"));

  // First confirm fails on the intentionally missing source file; setup records persist and retry is real.
  await cdp.evaluate("document.getElementById('hosting-confirm').click()");
  check("hosting_confirm_missing_source_shows_real_error", await cdp.waitFor("document.getElementById('hosting-status').textContent.includes('开通失败') && document.getElementById('hosting-status').textContent.includes('HOSTING_SOURCE_UNAVAILABLE') && !!document.getElementById('hosting-retry')", 10000));
  check("hosting_confirm_failure_keeps_step_status_not_success", await cdp.waitFor("document.getElementById('hosting-status').textContent.includes('未完成的步骤不会显示为已生效')", 3000));
  const afterError = await apiB("GET", "/api/v1/hosting");
  check("hosting_confirm_failure_persisted_real_setup_but_no_object", afterError.items.length === 1 && afterError.items[0].assignment_state === "ACTIVE" && afterError.items[0].revision === 2 && afterError.grants.some(g => g.kind === "group_delegation" && g.state === "granted") && afterError.grants.some(g => g.kind === "runtime_permit" && g.state === "active"), afterError);
  const failedStatus = await cdp.evaluate("document.getElementById('hosting-status').textContent");
  check("hosting_failure_message_names_source_unavailable", failedStatus.includes("开通失败：HOSTING_SOURCE_UNAVAILABLE"), failedStatus);
  await screenshot(cdp, resolve(outDir, "hosting-error-retry-1440.png"));

  writeFileSync(sourceFile, "real live hosting wizard file bytes");
  await cdp.evaluate("document.getElementById('hosting-retry').click()");
  check("hosting_retry_completes_real_import", await cdp.waitFor("document.getElementById('hosting-status').textContent.includes('托管配置已生效') && !!document.getElementById('hosting-done')", 12000));
  const doneStatus = await cdp.evaluate("document.getElementById('hosting-status').textContent");
  check("hosting_done_does_not_claim_all_checks_healthy", doneStatus.includes("已发布为 PUBLISHED") && doneStatus.includes("未授权/未验证项不会显示为健康"), doneStatus);
  const afterDone = await apiB("GET", "/api/v1/hosting");
  check("hosting_real_api_assignment_active_and_file_replica_healthy", afterDone.items.length === 1 && afterDone.items[0].assignment_state === "ACTIVE" && afterDone.items[0].checks.replica_verification.state === "healthy" && afterDone.items[0].checks.replica_verification.reason_code === "HOSTING_REPLICAS_VERIFIED" && afterDone.grants.some(g => g.kind === "group_delegation" && g.state === "granted"), afterDone);
  check("hosting_real_api_does_not_overclaim_reachability_or_availability", afterDone.available === false && afterDone.state === "degraded" && afterDone.items[0].checks.reachability.state === "unknown" && afterDone.items[0].checks.trust.state === "unknown", afterDone);
  await cdp.evaluate("document.getElementById('hosting-done').click()");
  check("hosting_completion_checks_rendered_from_real_dataset", await cdp.waitFor("document.getElementById('hosting-existing').innerText.includes('未完全通过') && document.getElementById('hosting-existing').innerText.includes('副本校验：healthy') && document.getElementById('hosting-existing').innerText.includes('可达：unknown')", 6000));
  const existingText = await cdp.evaluate("document.getElementById('hosting-existing').innerText");
  check("hosting_completion_checks_are_honest_about_unknown_health", existingText.includes("当前状态：degraded") && existingText.includes("全局可用=否") && existingText.includes("未完全通过") && existingText.includes("HOSTING_NODE_REACHABILITY_UNKNOWN"), existingText);
  await screenshot(cdp, resolve(outDir, "hosting-complete-checks-1440.png"));

  // Real revoke and partial cleanup through UI.
  await cdp.evaluate("document.getElementById('hosting-revoke').click()");
  check("hosting_revoke_completes_real_partial_cleanup", await cdp.waitFor("document.getElementById('hosting-status').textContent.includes('已撤销群委派与相关分配') && document.getElementById('hosting-status').textContent.includes('complete=false') && document.getElementById('hosting-status').textContent.includes('user_local_copies_removed=false')", 12000));
  const revokedStatus = await cdp.evaluate("document.getElementById('hosting-status').textContent");
  check("hosting_revoke_states_honest_copy_obligation", revokedStatus.includes("未验证或声称删除用户本地/其他设备副本"), revokedStatus);
  const afterRevoke = await apiB("GET", "/api/v1/hosting");
  const revokedItem = afterRevoke.items[0];
  const revokedGroupGrant = afterRevoke.grants.find(g => g.kind === "group_delegation");
  check("hosting_real_revoke_stops_grant_assignment_and_marks_unavailable", revokedItem.assignment_state === "REVOKED" && revokedItem.available === false && revokedGroupGrant && revokedGroupGrant.state === "revoked" && afterRevoke.grants.some(g => g.kind === "runtime_permit" && g.state === "revoked"), afterRevoke);
  check("hosting_real_revoke_renders_revoked_state", await cdp.waitFor("document.getElementById('hosting-existing').innerText.includes('REVOKED') && document.getElementById('hosting-existing').innerText.includes('当前状态：degraded')", 6000));
  await screenshot(cdp, resolve(outDir, "hosting-revoked-1440.png"));

  console.log("V07_LIVE_HOSTING_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })), afterRevoke: { state: afterRevoke.state, items: afterRevoke.items.length, grants: afterRevoke.grants.map(g => ({ kind: g.kind, state: g.state })) } }));
} catch (error) {
  console.log("V07_LIVE_HOSTING_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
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
