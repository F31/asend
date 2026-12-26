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
  const dir = dataDir || mkdtempSync(resolve("target/v04-live-" + label + "-"));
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
const thirdDomain = "31".repeat(16), thirdPeer = "32".repeat(16);
const dataDirB = mkdtempSync(resolve("target/v04-live-b-"));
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
  console.log("V04_LIVE_GROUP_RESULT " + JSON.stringify({ ok: false, error: "group-save failed", stdout: groupSave.stdout, stderr: groupSave.stderr }));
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
  await apiB("PUT", `/api/v1/contacts/${localDomain}/${localPeer}`, { display_name: "真实群友甲" });
  await apiB("PUT", `/api/v1/contacts/${thirdDomain}/${thirdPeer}`, { display_name: "真实群友丙" });
  const runtimeB = await apiB("POST", "/api/v1/runtime/start", { listen: "127.0.0.1:0", domain: targetDomain, peer: targetPeer });

  // Real group send creates the group conversation and delivers a real group envelope to B.
  const groupSent = await apiA("POST", "/api/v1/group/send", {
    operation_id: "v04-live-group-msg-1",
    local_domain: localDomain, local_peer: localPeer,
    conversation_id: groupId,
    members: [{ domain: targetDomain, peer: targetPeer, endpoint: inviteB.endpoint_id, addr: runtimeB.listen_addr, key: "dd".repeat(16) }],
    text: "真实群聊消息 1",
  });
  check("real_group_send_delivered", groupSent.delivered === 1 && groupSent.failed === 0 && groupSent.offline === 0, groupSent);
  let groupSummary = null;
  for (let attempt = 0; attempt < 60; attempt += 1) {
    const inbox = await apiB("GET", "/api/v1/inbox?filter=all");
    groupSummary = inbox.conversations.find(item => item.conversation_id === groupId) || null;
    if (groupSummary) break;
    await sleep(50);
  }
  check("real_group_conversation_created_on_receiver", !!groupSummary && groupSummary.kind === "group" && groupSummary.message_count === 1, groupSummary);

  // Real direct conversation + message + saved file for group shared-file row.
  const direct = await apiA("POST", "/api/v1/conversations", {
    operation_id: "v04-live-direct-conversation-1",
    local_domain: localDomain, local_peer: localPeer,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
  });
  await apiA("POST", "/api/v1/messages/send", {
    operation_id: "v04-live-direct-message-1",
    local_domain: localDomain, local_peer: localPeer, conversation_id: direct.conversation_id,
    addr: runtimeB.listen_addr, target_domain: targetDomain, target_peer: targetPeer,
    target_endpoint: inviteB.endpoint_id, delivery: 2, text: "真实单聊消息",
  });
  const sourceFile = resolve(serverA.dataDir, "group-shared-real.bin");
  writeFileSync(sourceFile, "real-group-shared-file");
  const sentFile = await apiA("POST", "/api/v1/files/send", {
    operation_id: "v04-live-file-send-1",
    local_domain: localDomain, local_peer: localPeer, conversation_id: direct.conversation_id,
    addr: runtimeB.listen_addr, data_addr: runtimeB.data_listen_addr,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
    path: sourceFile,
  });
  await apiB("POST", "/api/v1/files/conversation", { transfer_id: sentFile.transfer_id, conversation_id: groupId });
  const filesB = await apiB("GET", "/api/v1/files");
  const shared = filesB.items.find(item => item.transfer_id === sentFile.transfer_id);
  check("real_saved_file_bound_to_group", !!shared && shared.state === "SAVED" && shared.conversation_id === groupId && shared.saved_evidence === true, shared);

  // Real pending notice scoped to the group.
  const notice = await apiB("POST", "/api/v1/notices", {
    operation_id: "v04-live-notice-1",
    notice_id: "group-real-notice",
    base_version: 0,
    conversation_id: groupId,
    body: "真实群公告：本周六 07:30 集合，请确认。",
  });
  check("real_notice_published_version_1", notice.version === 1 && notice.notice_id === "group-real-notice", notice);
  const detailBefore = await apiB("GET", `/api/v1/conversations/${groupId}`);
  check("real_group_detail_projects_member_contact_profiles", detailBefore.kind === "group" && Array.isArray(detailBefore.participants) && detailBefore.participants.length === 3 && detailBefore.participants.every(p => p.name_trusted === false && p.avatar && p.avatar.kind === "generated") && detailBefore.participants.some(p => p.domain_id === localDomain && p.peer_id === localPeer && p.display_name === "真实群友甲") && detailBefore.participants.some(p => p.domain_id === thirdDomain && p.peer_id === thirdPeer && p.display_name === "真实群友丙"), detailBefore);
  const membersBefore = await apiB("GET", "/api/v1/members");
  const groupRules = membersBefore.groups.find(item => item.conversation_id === groupId);
  check("real_members_projection_from_group_store", !!groupRules && groupRules.members.length === 3 && groupRules.version === 0 && groupRules.members.every(m => m.effective.effective === "inherit"), groupRules);

  const outDir = resolve(process.env.V04_OUT_DIR || "evidence/V04-LIVE-001");
  mkdirSync(outDir, { recursive: true });
  browser = await launchChrome(baseB, 1440, 900);
  const { cdp } = browser;
  const ready = await cdp.waitFor(`document.readyState === 'complete' && !!document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]')`, 15000);
  check("ui_ready_with_real_group_thread", ready);
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').click()`);
  const groupReady = await cdp.waitFor("document.getElementById('timeline').innerText.includes('真实群聊消息 1') && document.getElementById('info-title').textContent === '群聊信息' && document.querySelectorAll('#info-members .member-chip').length === 3", 8000);
  await sleep(150);
  const groupInfo = await cdp.evaluate(`(() => {
    const info = document.getElementById('thread-info');
    const strip = document.getElementById('notice-strip');
    const chips = Array.from(info.querySelectorAll('#info-members .member-chip')).map(c => ({ text: c.innerText, avatar: !!c.querySelector('.object-avatar'), name: (c.querySelector('.member-chip-name') || {}).textContent || '' }));
    const rows = Array.from(info.querySelectorAll('#info-files .info-file-row')).map(r => ({ id: r.getAttribute('data-transfer-id'), text: r.innerText }));
    return {
      title: document.getElementById('info-title').textContent,
      text: info.innerText,
      chips,
      rows,
      membersAll: (info.querySelector('#info-members-all') || {}).textContent || '',
      announcement: (info.querySelector('#info-announcement') || {}).innerText || '',
      manage: (info.querySelector('#info-manage') || {}).innerText || '',
      stripHidden: strip.hidden,
      stripText: strip.innerText,
      stripFollowsHead: !!(strip.previousElementSibling && strip.previousElementSibling.classList.contains('thread-head')),
      dialogOpen: !!document.querySelector('dialog[open]'),
    };
  })()`);
  check("ui_real_group_info_modules", groupReady && groupInfo.title === "群聊信息" && groupInfo.chips.length === 3 && groupInfo.chips.every(c => c.avatar) && groupInfo.chips.some(c => c.name === "真实群友甲") && groupInfo.chips.some(c => c.name === "真实群友丙") && groupInfo.membersAll.includes("查看全部") && groupInfo.announcement.includes("群公告") && groupInfo.announcement.includes("第 1 版") && groupInfo.announcement.includes("待我确认") && groupInfo.manage.includes("群管理"), groupInfo);
  check("ui_real_group_shared_file_row", groupInfo.rows.length === 1 && groupInfo.rows[0].id === sentFile.transfer_id && groupInfo.rows[0].text.includes("文件名待获取") && groupInfo.rows[0].text.includes("已保存"), groupInfo.rows);
  check("ui_real_group_pending_notice_strip", groupInfo.stripHidden === false && groupInfo.stripFollowsHead && groupInfo.stripText.includes("群公告") && groupInfo.stripText.includes("本周六 07:30") && groupInfo.stripText.includes("待确认") && groupInfo.dialogOpen === false, groupInfo.stripText);
  await screenshot(cdp, resolve(outDir, "group-real-info-1440.png"));

  // Real notice explicit acknowledgement: opening does not ack; clicking ack posts version 1.
  const noticesBeforeOpen = await apiB("GET", "/api/v1/notices");
  check("real_notice_pending_before_open", noticesBeforeOpen.pending_acknowledgement === 1, noticesBeforeOpen.pending_acknowledgement);
  await cdp.evaluate("document.getElementById('notice-strip').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群公告'", 3000);
  const dialog = await cdp.evaluate("({ text: document.querySelector('dialog[open]').innerText, ack: !!document.querySelector('dialog[open] .notice-ack'), ackText: (document.querySelector('dialog[open] .notice-ack') || {}).textContent || '' })");
  const noticesAfterOpen = await apiB("GET", "/api/v1/notices");
  check("real_notice_opening_does_not_ack", dialog.text.includes("本周六 07:30") && dialog.text.includes("第 1 版") && dialog.ack && dialog.ackText.includes("确认已知悉第 1 版") && noticesAfterOpen.pending_acknowledgement === 1, { dialog, pending: noticesAfterOpen.pending_acknowledgement });
  await screenshot(cdp, resolve(outDir, "group-real-notice-dialog-1440.png"));
  await cdp.evaluate("document.querySelector('dialog[open] .notice-ack').click()");
  const ackedUi = await cdp.waitFor("document.getElementById('notice-strip').hidden === true", 5000);
  const noticesAfterAck = await apiB("GET", "/api/v1/notices");
  const noticeAfterAck = noticesAfterAck.notices.find(n => n.notice_id === "group-real-notice");
  check("real_notice_explicit_ack_persisted", ackedUi && noticesAfterAck.pending_acknowledgement === 0 && noticeAfterAck.version === 1 && noticeAfterAck.acknowledged_version === 1 && noticeAfterAck.needs_acknowledgement === false, noticeAfterAck);
  if (await cdp.evaluate("!!document.querySelector('dialog[open]')")) await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);

  // Real notice correction -> version 2 requires re-acknowledgement and reappears.
  const correction = await apiB("POST", "/api/v1/notices", {
    operation_id: "v04-live-notice-2",
    notice_id: "group-real-notice",
    base_version: 1,
    conversation_id: groupId,
    body: "真实群公告（更正）：本周日 08:00 集合，请重新确认。",
  });
  check("real_notice_correction_version_2", correction.version === 2, correction);
  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(300);
  check("ui_ready_after_notice_reload", await cdp.waitFor(`document.readyState === 'complete' && !!document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]')`, 15000));
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').click()`);
  const correctedUi = await cdp.waitFor("document.getElementById('notice-strip').hidden === false && document.getElementById('notice-strip').innerText.includes('本周日 08:00') && document.getElementById('info-announcement').innerText.includes('第 2 版')", 8000);
  const correctedState = await cdp.evaluate("({ strip:document.getElementById('notice-strip').innerText, announcement:document.getElementById('info-announcement').innerText })");
  check("ui_real_notice_correction_shows_version_2_pending", correctedUi && correctedState.strip.includes("重新确认") && correctedState.announcement.includes("第 2 版") && correctedState.announcement.includes("待我确认"), correctedState);
  await cdp.evaluate("document.getElementById('notice-strip').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群公告'", 3000);
  await cdp.evaluate("document.querySelector('dialog[open] .notice-ack').click()");
  const ackedV2Ui = await cdp.waitFor("document.getElementById('notice-strip').hidden === true", 5000);
  const noticesV2 = await apiB("GET", "/api/v1/notices");
  const noticeV2 = noticesV2.notices.find(n => n.notice_id === "group-real-notice");
  check("ui_real_notice_version_2_ack_persisted", ackedV2Ui && noticesV2.pending_acknowledgement === 0 && noticeV2.version === 2 && noticeV2.acknowledged_version === 2, noticeV2);
  if (await cdp.evaluate("!!document.querySelector('dialog[open]')")) await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);

  // Real member list + permission save via UI against seeded group members.
  await cdp.evaluate("document.getElementById('info-members-all').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent.includes('群成员')", 3000);
  const memberRows = await cdp.evaluate(`Array.from(document.querySelectorAll('dialog[open] .member-row')).map(r => ({ text:r.innerText, disabled:r.disabled, domain:r.getAttribute('data-domain-id'), peer:r.getAttribute('data-peer-id'), effective:r.getAttribute('data-effective') || '' }))`);
  check("ui_real_members_dialog_lists_all_with_server_permissions", memberRows.length === 3 && memberRows.every(r => r.effective === "inherit") && memberRows.some(r => r.domain === thirdDomain && r.peer === thirdPeer && r.text.includes("继承")), memberRows);
  await cdp.evaluate(`document.querySelector('dialog[open] .member-row[data-domain-id="${thirdDomain}"][data-peer-id="${thirdPeer}"]').click()`);
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '成员权限' && !!document.getElementById('member-dialog-save')", 4000);
  const permReady = await cdp.waitFor("!document.getElementById('member-dialog-save').disabled", 3000);
  const permState = await cdp.evaluate("({ disabled:document.getElementById('member-dialog-save').disabled, status:document.getElementById('member-dialog-status').textContent, text:document.querySelector('dialog[open]').innerText })");
  check("ui_real_permission_dialog_shows_server_state", permReady && permState.text.includes("服务端生效") && permState.status.includes("版本"), permState);
  await cdp.evaluate("(() => { const p=document.getElementById('member-dialog-permission'); p.value='deny'; p.dispatchEvent(new Event('change',{bubbles:true})); const s=document.getElementById('member-dialog-scope'); s.value='all'; s.dispatchEvent(new Event('change',{bubbles:true})); document.getElementById('member-dialog-save').click(); })()");
  const permSaved = await cdp.waitFor("document.getElementById('member-dialog-status').textContent.includes('已保存权限')", 5000);
  const membersAfter = await apiB("GET", "/api/v1/members");
  const groupAfter = membersAfter.groups.find(item => item.conversation_id === groupId);
  const thirdMember = groupAfter.members.find(m => m.domain_id === thirdDomain && m.peer_id === thirdPeer);
  check("ui_real_member_permission_saved_real_api", permSaved && groupAfter.version === 1 && thirdMember.effective.effective === "deny" && thirdMember.effective.reason === "explicit", { groupAfter, thirdMember });
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(120);
  await cdp.evaluate("document.getElementById('info-members-all').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent.includes('群成员')", 3000);
  const updatedRows = await cdp.evaluate(`Array.from(document.querySelectorAll('dialog[open] .member-row')).map(r => ({ domain:r.getAttribute('data-domain-id'), peer:r.getAttribute('data-peer-id'), effective:r.getAttribute('data-effective') || '', text:r.innerText }))`);
  check("ui_real_member_permission_refreshed_after_save", updatedRows.some(r => r.domain === thirdDomain && r.peer === thirdPeer && r.effective === "deny" && r.text.includes("拒绝")), updatedRows);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);

  // Group management entries real vs hosting disabled.
  await cdp.evaluate("document.getElementById('info-manage').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群管理'", 3000);
  const manage = await cdp.evaluate(`Array.from(document.querySelectorAll('dialog[open] .entry')).map(e => ({ id:e.id, text:e.innerText, disabled:e.disabled }))`);
  const hosting = manage.find(e => e.id === "manage-hosting");
  check("ui_real_group_manage_entries", manage.some(e => e.id === "manage-members" && !e.disabled) && manage.some(e => e.id === "manage-notices" && !e.disabled) && manage.some(e => e.id === "manage-publish" && !e.disabled) && hosting && !hosting.disabled && hosting.text.includes("群组托管"), manage);
  await cdp.evaluate("document.getElementById('manage-hosting').click()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '群组托管' && !!document.getElementById('hosting-wizard')", 5000);
  await cdp.waitFor("!!document.getElementById('hosting-status') && document.getElementById('hosting-status').textContent.includes('真实托管状态')", 5000);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);

  // Real shared file row opens exact file task.
  await cdp.evaluate(`document.querySelector('#info-files .info-file-row[data-transfer-id="${sentFile.transfer_id}"]').click()`);
  await cdp.waitFor("document.getElementById('page-files').hidden === false", 4000);
  const fileTarget = await cdp.evaluate(`(() => { const card=document.querySelector('#files .file-task[data-transfer-id="${sentFile.transfer_id}"]'); return { visible:document.getElementById('page-files').hidden === false, found:!!card, selected:!!(card && card.classList.contains('selected')), focused:!!(card && document.activeElement === card) }; })()`);
  check("ui_real_group_shared_file_opens_matching_task", fileTarget.visible && fileTarget.found && fileTarget.selected && fileTarget.focused, fileTarget);
  await cdp.evaluate("document.getElementById('nav-messages').click()");
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').click()`);
  await cdp.waitFor("document.getElementById('info-title').textContent === '群聊信息'", 4000);
  await screenshot(cdp, resolve(outDir, "group-real-after-manage-1440.png"));

  console.log("V04_LIVE_GROUP_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })), groupSent, shared, notice, groupAfter }));
} catch (error) {
  console.log("V04_LIVE_GROUP_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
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
