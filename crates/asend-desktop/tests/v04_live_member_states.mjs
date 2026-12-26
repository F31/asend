import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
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
  const dir = dataDir || mkdtempSync(resolve("target/v04-live2-" + label + "-"));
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

const groupId = "cc".repeat(16);
const localDomain = "11".repeat(16), localPeer = "12".repeat(16);
const targetDomain = "21".repeat(16), targetPeer = "22".repeat(16);
const thirdDomain = "31".repeat(16), thirdPeer = "32".repeat(16);
const dataDirB = mkdtempSync(resolve("target/v04-live2-b-"));
const groupSave = spawnSync(resolve("target/debug/asend-cli"), [
  "group-save",
  "--data-dir", dataDirB,
  "--conversation-id", groupId,
  "--epoch", "1",
  "--member", `${targetDomain}:${targetPeer}:${"b1".repeat(32)}`,
  "--member", `${localDomain}:${localPeer}:${"a1".repeat(32)}`,
  "--member", `${thirdDomain}:${thirdPeer}:${"c1".repeat(32)}`,
], { encoding: "utf8" });
if (groupSave.status !== 0) {
  console.log("V04_LIVE_MEMBER_STATES_RESULT " + JSON.stringify({ ok: false, error: "group-save failed", stdout: groupSave.stdout, stderr: groupSave.stderr }));
  process.exit(1);
}
const groupRevoke = spawnSync(resolve("target/debug/asend-cli"), [
  "group-revoke",
  "--data-dir", dataDirB,
  "--conversation-id", groupId,
  "--domain", thirdDomain,
  "--peer", thirdPeer,
], { encoding: "utf8" });
if (groupRevoke.status !== 0 || !groupRevoke.stdout.includes("group revoked=true")) {
  console.log("V04_LIVE_MEMBER_STATES_RESULT " + JSON.stringify({ ok: false, error: "group-revoke failed", stdout: groupRevoke.stdout, stderr: groupRevoke.stderr }));
  process.exit(1);
}
const groupShow = spawnSync(resolve("target/debug/asend-cli"), [
  "group-show",
  "--data-dir", dataDirB,
  "--conversation-id", groupId,
], { encoding: "utf8" });
if (groupShow.status !== 0) {
  console.log("V04_LIVE_MEMBER_STATES_RESULT " + JSON.stringify({ ok: false, error: "group-show failed", stdout: groupShow.stdout, stderr: groupShow.stderr }));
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
  const inviteA = (await apiA("POST", "/api/v1/connect/invite", { domain: localDomain, peer: localPeer })).data;
  const inviteB = (await apiB("POST", "/api/v1/connect/invite", { domain: targetDomain, peer: targetPeer })).data;
  await apiA("POST", "/api/v1/runtime/trust", { domain: targetDomain, peer: targetPeer, endpoint: inviteB.endpoint_id });
  await apiB("POST", "/api/v1/runtime/trust", { domain: localDomain, peer: localPeer, endpoint: inviteA.endpoint_id });
  await apiB("PUT", `/api/v1/contacts/${localDomain}/${localPeer}`, { display_name: "真实群友甲" });
  await apiB("PUT", `/api/v1/contacts/${thirdDomain}/${thirdPeer}`, { display_name: "真实群友丙" });
  const runtimeB = (await apiB("POST", "/api/v1/runtime/start", { listen: "127.0.0.1:0", domain: targetDomain, peer: targetPeer })).data;

  // Real group send creates the kind=group conversation on B while the
  // pre-seeded group store keeps the real CLI revocation for member C.
  const groupSent = (await apiA("POST", "/api/v1/group/send", {
    operation_id: "v04-live2-group-msg-1",
    local_domain: localDomain, local_peer: localPeer,
    conversation_id: groupId,
    members: [{ domain: targetDomain, peer: targetPeer, endpoint: inviteB.endpoint_id, addr: runtimeB.listen_addr, key: "dd".repeat(16) }],
    text: "真实群聊成员状态消息",
  })).data;
  check("real_group_send_delivered", groupSent.delivered === 1 && groupSent.failed === 0 && groupSent.offline === 0, groupSent);
  let groupSummary = null;
  for (let attempt = 0; attempt < 60; attempt += 1) {
    const inbox = (await apiB("GET", "/api/v1/inbox?filter=all")).data;
    groupSummary = inbox.conversations.find(item => item.conversation_id === groupId) || null;
    if (groupSummary) break;
    await sleep(50);
  }
  check("real_group_conversation_created_with_seeded_revocation", !!groupSummary && groupSummary.kind === "group" && groupSummary.message_count === 1, groupSummary);

  const detail0 = (await apiB("GET", `/api/v1/conversations/${groupId}`)).data;
  const revoked0 = detail0.members.find(m => m.domain_id === thirdDomain && m.peer_id === thirdPeer);
  check("real_group_detail_projects_seeded_revoked_member", detail0.kind === "group" && detail0.participants.length === 3 && detail0.members.length === 3 && revoked0 && revoked0.revoked === true && revoked0.effective === "deny" && revoked0.reason === "member_revoked" && detail0.participants.some(p => p.display_name === "真实群友丙"), detail0);
  const members0 = (await apiB("GET", "/api/v1/members")).data;
  const group0 = members0.groups.find(item => item.conversation_id === groupId);
  const revokedMember0 = group0.members.find(m => m.domain_id === thirdDomain && m.peer_id === thirdPeer);
  check("real_members_projection_reports_seeded_revocation", group0.version === 0 && revokedMember0.revoked === true && revokedMember0.effective.effective === "deny" && revokedMember0.effective.reason === "member_revoked" && group0.members.filter(m => m.revoked).length === 1, group0);

  // Real CLI group-revoke state reaches the browser untouched by group send.
  const outDir = resolve(process.env.V04_OUT_DIR || "evidence/V04-LIVE-002");
  mkdirSync(outDir, { recursive: true });
  browser = await launchChrome(baseB, 1440, 900);
  const { cdp } = browser;
  const ready = await cdp.waitFor(`document.readyState === 'complete' && !!document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]')`, 15000);
  check("ui_ready_with_real_group_thread", ready);
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').click()`);
  const groupReady = await cdp.waitFor("document.getElementById('timeline').innerText.includes('真实群聊成员状态消息') && document.getElementById('info-title').textContent === '群聊信息' && document.querySelectorAll('#info-members .member-chip').length === 3", 8000);
  await sleep(150);
  const groupInfo = await cdp.evaluate(`(() => {
    const info = document.getElementById('thread-info');
    const chips = Array.from(info.querySelectorAll('#info-members .member-chip')).map(c => ({
      text: c.innerText,
      name: (c.querySelector('.member-chip-name') || {}).textContent || '',
      avatar: !!c.querySelector('.object-avatar'),
      revoked: c.getAttribute('data-revoked') === 'true' || c.classList.contains('revoked'),
      domain: c.getAttribute('data-domain-id'),
      peer: c.getAttribute('data-peer-id'),
      aria: c.getAttribute('aria-label') || '',
    }));
    return {
      title: document.getElementById('info-title').textContent,
      threadName: document.getElementById('thread-name').textContent,
      chips,
      manage: (info.querySelector('#info-manage') || {}).innerText || '',
      stripHidden: document.getElementById('notice-strip').hidden,
      dialogOpen: !!document.querySelector('dialog[open]'),
    };
  })()`);
  check("ui_real_group_info_marks_seeded_revoked_member", groupReady && groupInfo.title === "群聊信息" && groupInfo.chips.length === 3 && groupInfo.chips.every(c => c.avatar) && groupInfo.chips.some(c => c.name === "真实群友甲") && groupInfo.chips.some(c => c.name === "真实群友丙" && c.revoked && c.aria.includes("已撤销")) && groupInfo.chips.filter(c => c.revoked).length === 1 && groupInfo.stripHidden === true && groupInfo.dialogOpen === false, groupInfo);
  check("ui_group_title_still_uses_short_id_fallback", groupInfo.threadName.includes("群组 " + groupId.slice(0, 8)), { threadName: groupInfo.threadName });
  await screenshot(cdp, resolve(outDir, "members-revoked-info-1440.png"));

  // Group management entry reports the real revoked count, then opens members.
  await cdp.evaluate("document.getElementById('info-manage').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群管理'", 3000);
  const manage = await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).map(e => ({ id:e.id, text:e.innerText, disabled:e.disabled }))");
  const manageMembers = manage.find(e => e.id === "manage-members");
  check("ui_group_manage_reports_real_revoked_count", manageMembers && !manageMembers.disabled && manageMembers.text.includes("3 位成员") && manageMembers.text.includes("1 位已撤销"), manage);
  await cdp.evaluate("document.getElementById('manage-members').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent.includes('群成员')", 3000);

  const rows0 = await cdp.evaluate(`Array.from(document.querySelectorAll('dialog[open] .member-row')).map(r => ({
    text: r.innerText,
    disabled: r.disabled,
    revoked: r.getAttribute('data-revoked') === 'true',
    domain: r.getAttribute('data-domain-id'),
    peer: r.getAttribute('data-peer-id'),
    effective: r.getAttribute('data-effective') || '',
  }))`);
  const revokedRow0 = rows0.find(r => r.domain === thirdDomain && r.peer === thirdPeer);
  check("ui_real_members_dialog_shows_disabled_revoked_row", rows0.length === 3 && revokedRow0 && revokedRow0.revoked && revokedRow0.disabled && revokedRow0.effective === "deny" && revokedRow0.text.includes("真实群友丙") && revokedRow0.text.includes("已撤销") && revokedRow0.text.includes("member_revoked") && rows0.filter(r => r.revoked).length === 1, rows0);

  // Revoked member row cannot open the permission dialog or change server state.
  await cdp.evaluate(`document.querySelector('dialog[open] .member-row[data-domain-id="${thirdDomain}"][data-peer-id="${thirdPeer}"]').click()`);
  await sleep(180);
  const afterRevokedClick = await cdp.evaluate("({ title: document.getElementById('app-dialog-title').textContent, open: !!document.querySelector('dialog[open]'), hasPermissionForm: !!document.getElementById('member-dialog-save') })");
  const membersAfterClick = (await apiB("GET", "/api/v1/members")).data;
  const groupAfterClick = membersAfterClick.groups.find(item => item.conversation_id === groupId);
  check("ui_revoked_row_click_does_not_open_permission_or_write", afterRevokedClick.open && afterRevokedClick.title.includes("群成员") && afterRevokedClick.hasPermissionForm === false && groupAfterClick.version === 0 && groupAfterClick.members.find(m => m.domain_id === thirdDomain && m.peer_id === thirdPeer).effective.reason === "member_revoked", { afterRevokedClick, groupAfterClick });

  // Direct real backend call also rejects a revoked member permission update.
  const revokedPut = await apiB("PUT", "/api/v1/members", {
    operation_id: "v04-live2-revoked-put-1",
    conversation_id: groupId,
    member_domain: thirdDomain,
    member_peer: thirdPeer,
    base_version: 0,
    permission: "allow",
    scope: "all",
    expires_at_ms: null,
  }, false);
  const membersAfterRevokedPut = (await apiB("GET", "/api/v1/members")).data;
  const groupAfterRevokedPut = membersAfterRevokedPut.groups.find(item => item.conversation_id === groupId);
  check("real_backend_rejects_revoked_member_permission_update", revokedPut.status === 409 && revokedPut.data && revokedPut.data.error && revokedPut.data.error.code === "MEMBER_REVOKED" && groupAfterRevokedPut.version === 0 && groupAfterRevokedPut.members.find(m => m.domain_id === thirdDomain && m.peer_id === thirdPeer).effective.effective === "deny", { status: revokedPut.status, data: revokedPut.data, group: groupAfterRevokedPut });

  // Open permission dialog for member A, then advance the real server version
  // externally with an already-expired rule on member B.
  if (await cdp.evaluate("!!document.querySelector('dialog[open]')")) await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);
  await cdp.evaluate("document.getElementById('info-members-all').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent.includes('群成员')", 3000);
  await cdp.evaluate(`document.querySelector('dialog[open] .member-row[data-domain-id="${localDomain}"][data-peer-id="${localPeer}"]').click()`);
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '成员权限' && !!document.getElementById('member-dialog-save')", 4000);
  await cdp.waitFor("document.getElementById('member-dialog-status').textContent.includes('当前版本 0')", 3000);
  const expiredAt = Date.now() - 60_000;
  const externalExpired = await apiB("PUT", "/api/v1/members", {
    operation_id: "v04-live2-external-expired-1",
    conversation_id: groupId,
    member_domain: targetDomain,
    member_peer: targetPeer,
    base_version: 0,
    permission: "allow",
    scope: "all",
    expires_at_ms: expiredAt,
  });
  check("real_external_expired_rule_advances_version", externalExpired.data.version === 1, externalExpired.data);
  const detailExpired = (await apiB("GET", `/api/v1/conversations/${groupId}`)).data;
  const expiredMember = detailExpired.members.find(m => m.domain_id === targetDomain && m.peer_id === targetPeer);
  check("real_detail_reports_expired_rule_effective_inherit", expiredMember && expiredMember.revoked === false && expiredMember.effective === "inherit" && expiredMember.reason === "expired" && expiredMember.expired === true, expiredMember);

  // Stale UI permission save receives a real VERSION_CONFLICT and refreshes.
  await cdp.evaluate("(() => { const p=document.getElementById('member-dialog-permission'); p.value='allow'; p.dispatchEvent(new Event('change',{bubbles:true})); const s=document.getElementById('member-dialog-scope'); s.value='messages'; s.dispatchEvent(new Event('change',{bubbles:true})); document.getElementById('member-dialog-save').click(); })()");
  const conflictReady = await cdp.waitFor("document.getElementById('member-dialog-status').textContent.includes('版本冲突') && document.getElementById('member-dialog-status').textContent.includes('当前版本 1') && !document.getElementById('member-dialog-save').disabled", 6000);
  const conflictState = await cdp.evaluate("({ text:document.getElementById('member-dialog-status').textContent, saveDisabled:document.getElementById('member-dialog-save').disabled, dialog:document.querySelector('dialog[open]').innerText })");
  const membersAfterConflict = (await apiB("GET", "/api/v1/members")).data;
  const groupAfterConflict = membersAfterConflict.groups.find(item => item.conversation_id === groupId);
  const memberAAfterConflict = groupAfterConflict.members.find(m => m.domain_id === localDomain && m.peer_id === localPeer);
  const memberBAfterConflict = groupAfterConflict.members.find(m => m.domain_id === targetDomain && m.peer_id === targetPeer);
  check("ui_real_version_conflict_refreshes_without_partial_write", conflictReady && conflictState.text.includes("请重试") && conflictState.saveDisabled === false && groupAfterConflict.version === 1 && memberAAfterConflict.effective.effective === "inherit" && memberAAfterConflict.effective.reason === "no_rule" && memberBAfterConflict.effective.reason === "expired" && memberBAfterConflict.effective.expired === true, { conflictState, groupAfterConflict });
  await screenshot(cdp, resolve(outDir, "members-version-conflict-1440.png"));

  // Retry with refreshed version succeeds against the real backend.
  await cdp.evaluate("(() => { const p=document.getElementById('member-dialog-permission'); p.value='allow'; p.dispatchEvent(new Event('change',{bubbles:true})); const s=document.getElementById('member-dialog-scope'); s.value='messages'; s.dispatchEvent(new Event('change',{bubbles:true})); const e=document.getElementById('member-dialog-expires'); e.value=''; document.getElementById('member-dialog-save').click(); })()");
  const savedReady = await cdp.waitFor("document.getElementById('member-dialog-status').textContent.includes('已保存权限') && document.getElementById('member-dialog-status').textContent.includes('版本 2')", 6000);
  const membersAfterSave = (await apiB("GET", "/api/v1/members")).data;
  const groupAfterSave = membersAfterSave.groups.find(item => item.conversation_id === groupId);
  const memberAAfterSave = groupAfterSave.members.find(m => m.domain_id === localDomain && m.peer_id === localPeer);
  check("ui_real_version_conflict_retry_saves_real_rule", savedReady && groupAfterSave.version === 2 && memberAAfterSave.effective.effective === "allow" && memberAAfterSave.effective.reason === "explicit" && memberAAfterSave.rule.permission === "allow" && memberAAfterSave.rule.scope === "messages" && memberAAfterSave.rule.expires_at_ms === null, { groupAfterSave, memberAAfterSave });
  await screenshot(cdp, resolve(outDir, "members-version-conflict-retried-1440.png"));
  if (await cdp.evaluate("!!document.querySelector('dialog[open]')")) await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);

  // Reload and verify real revoked + expired + allowed states persist in UI.
  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(300);
  check("ui_ready_after_member_state_reload", await cdp.waitFor(`document.readyState === 'complete' && !!document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]')`, 15000));
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').click()`);
  await cdp.waitFor("document.getElementById('info-title').textContent === '群聊信息' && document.querySelectorAll('#info-members .member-chip').length === 3", 8000);
  await cdp.evaluate("document.getElementById('info-members-all').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent.includes('群成员')", 3000);
  const rowsReload = await cdp.evaluate(`Array.from(document.querySelectorAll('dialog[open] .member-row')).map(r => ({
    text: r.innerText,
    disabled: r.disabled,
    revoked: r.getAttribute('data-revoked') === 'true',
    domain: r.getAttribute('data-domain-id'),
    peer: r.getAttribute('data-peer-id'),
    effective: r.getAttribute('data-effective') || '',
  }))`);
  const rowA = rowsReload.find(r => r.domain === localDomain && r.peer === localPeer);
  const rowB = rowsReload.find(r => r.domain === targetDomain && r.peer === targetPeer);
  const rowC = rowsReload.find(r => r.domain === thirdDomain && r.peer === thirdPeer);
  check("ui_reloaded_members_show_revoked_expired_allowed", rowsReload.length === 3 && rowA && rowA.effective === "allow" && rowA.text.includes("允许") && !rowA.revoked && rowB && rowB.effective === "inherit" && rowB.text.includes("过期") && rowB.text.includes("expired") && !rowB.revoked && rowC && rowC.revoked && rowC.disabled && rowC.effective === "deny" && rowC.text.includes("已撤销"), rowsReload);
  await screenshot(cdp, resolve(outDir, "members-revoked-expired-reload-1440.png"));

  // Expired rule opens with server state and can be recovered by saving a
  // non-expiring explicit deny rule through the real UI/API.
  await cdp.evaluate(`document.querySelector('dialog[open] .member-row[data-domain-id="${targetDomain}"][data-peer-id="${targetPeer}"]').click()`);
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '成员权限' && !!document.getElementById('member-dialog-save')", 4000);
  const expiredReady = await cdp.waitFor("document.getElementById('member-dialog-status').textContent.includes('当前版本 2')", 3000);
  const expiredDialog = await cdp.evaluate("({ text:document.querySelector('dialog[open]').innerText, permission:document.getElementById('member-dialog-permission').value, scope:document.getElementById('member-dialog-scope').value, expires:document.getElementById('member-dialog-expires').value, saveDisabled:document.getElementById('member-dialog-save').disabled, status:document.getElementById('member-dialog-status').textContent })");
  check("ui_expired_member_permission_dialog_shows_real_rule_and_expiry", expiredReady && expiredDialog.text.includes("规则已过期") && expiredDialog.permission === "allow" && expiredDialog.scope === "all" && expiredDialog.expires === String(expiredAt) && expiredDialog.saveDisabled === false, expiredDialog);
  await cdp.evaluate("(() => { const p=document.getElementById('member-dialog-permission'); p.value='deny'; p.dispatchEvent(new Event('change',{bubbles:true})); const s=document.getElementById('member-dialog-scope'); s.value='all'; s.dispatchEvent(new Event('change',{bubbles:true})); const e=document.getElementById('member-dialog-expires'); e.value=''; document.getElementById('member-dialog-save').click(); })()");
  const recoveredReady = await cdp.waitFor("document.getElementById('member-dialog-status').textContent.includes('已保存权限') && document.getElementById('member-dialog-status').textContent.includes('版本 3')", 6000);
  const membersRecovered = (await apiB("GET", "/api/v1/members")).data;
  const groupRecovered = membersRecovered.groups.find(item => item.conversation_id === groupId);
  const memberBRecovered = groupRecovered.members.find(m => m.domain_id === targetDomain && m.peer_id === targetPeer);
  check("ui_real_expired_rule_recovered_with_explicit_deny", recoveredReady && groupRecovered.version === 3 && memberBRecovered.effective.effective === "deny" && memberBRecovered.effective.reason === "explicit" && memberBRecovered.effective.expired === false && memberBRecovered.rule.permission === "deny" && memberBRecovered.rule.scope === "all" && memberBRecovered.rule.expires_at_ms === null, { groupRecovered, memberBRecovered });
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);
  await cdp.evaluate("document.getElementById('info-members-all').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent.includes('群成员')", 3000);
  const rowsRecovered = await cdp.evaluate(`Array.from(document.querySelectorAll('dialog[open] .member-row')).map(r => ({ text:r.innerText, domain:r.getAttribute('data-domain-id'), peer:r.getAttribute('data-peer-id'), effective:r.getAttribute('data-effective')||'', revoked:r.getAttribute('data-revoked')==='true' }))`);
  const recoveredBRow = rowsRecovered.find(r => r.domain === targetDomain && r.peer === targetPeer);
  check("ui_recovered_member_row_shows_explicit_deny_without_expiry", recoveredBRow && recoveredBRow.effective === "deny" && recoveredBRow.text.includes("拒绝") && !recoveredBRow.text.includes("过期") && !recoveredBRow.revoked, rowsRecovered);
  await screenshot(cdp, resolve(outDir, "members-expiry-recovered-1440.png"));

  // Final reload confirms the recovered state and revoked state persist.
  if (await cdp.evaluate("!!document.querySelector('dialog[open]')")) await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(300);
  check("ui_ready_after_final_reload", await cdp.waitFor(`document.readyState === 'complete' && !!document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]')`, 15000));
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').click()`);
  await cdp.waitFor("document.getElementById('info-title').textContent === '群聊信息' && document.querySelectorAll('#info-members .member-chip').length === 3", 8000);
  await cdp.evaluate("document.getElementById('info-members-all').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent.includes('群成员')", 3000);
  const rowsFinal = await cdp.evaluate(`Array.from(document.querySelectorAll('dialog[open] .member-row')).map(r => ({ text:r.innerText, domain:r.getAttribute('data-domain-id'), peer:r.getAttribute('data-peer-id'), effective:r.getAttribute('data-effective')||'', revoked:r.getAttribute('data-revoked')==='true', disabled:r.disabled }))`);
  const finalA = rowsFinal.find(r => r.domain === localDomain && r.peer === localPeer);
  const finalB = rowsFinal.find(r => r.domain === targetDomain && r.peer === targetPeer);
  const finalC = rowsFinal.find(r => r.domain === thirdDomain && r.peer === thirdPeer);
  check("ui_final_reload_persists_allow_deny_revoked", finalA && finalA.effective === "allow" && finalB && finalB.effective === "deny" && finalB.text.includes("拒绝") && !finalB.text.includes("过期") && finalC && finalC.revoked && finalC.disabled && finalC.effective === "deny", rowsFinal);
  const membersFinal = (await apiB("GET", "/api/v1/members")).data;
  const groupFinal = membersFinal.groups.find(item => item.conversation_id === groupId);
  check("real_members_api_final_version_and_states", groupFinal.version === 3 && groupFinal.members.find(m => m.domain_id === localDomain && m.peer_id === localPeer).effective.effective === "allow" && groupFinal.members.find(m => m.domain_id === targetDomain && m.peer_id === targetPeer).effective.effective === "deny" && groupFinal.members.find(m => m.domain_id === thirdDomain && m.peer_id === thirdPeer).revoked === true, groupFinal);

  console.log("V04_LIVE_MEMBER_STATES_RESULT " + JSON.stringify({
    ok: true,
    checks: checks.map(c => ({ name: c.name, ok: c.ok })),
    groupShow: groupShow.stdout.trim().split("\n"),
    groupInfo,
    groupFinal,
  }));
} catch (error) {
  console.log("V04_LIVE_MEMBER_STATES_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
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
