import { mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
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
  const dir = dataDir || mkdtempSync(resolve("target/v04-title-" + label + "-"));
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
const dataDirB = mkdtempSync(resolve("target/v04-title-b-"));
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
  console.log("V04_LIVE_GROUP_TITLE_RESULT " + JSON.stringify({ ok: false, error: "group-save failed", stdout: groupSave.stdout, stderr: groupSave.stderr }));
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
  const runtimeB = (await apiB("POST", "/api/v1/runtime/start", { listen: "127.0.0.1:0", domain: targetDomain, peer: targetPeer })).data;

  const groupSent = (await apiA("POST", "/api/v1/group/send", {
    operation_id: "v04-title-group-msg-1",
    local_domain: localDomain, local_peer: localPeer,
    conversation_id: groupId,
    members: [{ domain: targetDomain, peer: targetPeer, endpoint: inviteB.endpoint_id, addr: runtimeB.listen_addr, key: "dd".repeat(16) }],
    text: "群标题真实消息",
  })).data;
  check("real_group_send_delivered", groupSent.delivered === 1 && groupSent.failed === 0 && groupSent.offline === 0, groupSent);
  let groupSummary = null;
  for (let attempt = 0; attempt < 60; attempt += 1) {
    const inbox = (await apiB("GET", "/api/v1/inbox?filter=all")).data;
    groupSummary = inbox.conversations.find(item => item.conversation_id === groupId) || null;
    if (groupSummary) break;
    await sleep(50);
  }
  check("real_group_conversation_without_title_is_honest", groupSummary && groupSummary.kind === "group" && groupSummary.title === null && groupSummary.name_trusted === false, groupSummary);
  const detailBefore = (await apiB("GET", `/api/v1/conversations/${groupId}`)).data;
  check("real_group_detail_without_title_is_honest", detailBefore.kind === "group" && detailBefore.conversation && detailBefore.conversation.title === null && detailBefore.conversation.name_trusted === false, detailBefore);
  const snapshotBefore = (await apiB("GET", "/api/v1/snapshot")).data;

  const outDir = resolve(process.env.V04_OUT_DIR || "evidence/V04-TITLE-001");
  mkdirSync(outDir, { recursive: true });
  browser = await launchChrome(baseB, 1440, 900);
  const { cdp } = browser;
  check("receiver_ui_ready_with_real_group", await cdp.waitFor(`document.readyState === 'complete' && !!document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]')`, 15000));
  const inboxRowBefore = await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').innerText`);
  check("ui_falls_back_to_short_group_id_when_title_unset", inboxRowBefore.includes("群组 cccccccc"), inboxRowBefore);
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').click()`);
  check("ui_group_thread_ready", await cdp.waitFor("document.getElementById('thread-name').textContent === '群组 cccccccc' && !!document.getElementById('info-manage')", 8000));
  await screenshot(cdp, resolve(outDir, "group-title-unset-1440.png"));
  await cdp.evaluate("document.getElementById('info-manage').click()");
  check("group_manage_opens", await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群管理'", 3000));
  check("group_manage_offers_local_title_entry", await cdp.waitFor("!!document.getElementById('manage-title')", 3000));
  const manage = await cdp.evaluate("({title:document.getElementById('manage-title').innerText, disabled:document.getElementById('manage-title').disabled})");
  check("group_title_entry_is_real_and_explains_local_name", manage.disabled === false && manage.title.includes("群名称") && manage.title.includes("未设置"), manage);
  await cdp.evaluate("document.getElementById('manage-title').click()");
  check("group_title_editor_opens", await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '群名称' && !!document.getElementById('group-title-input') && !!document.getElementById('group-title-save')", 3000));
  const editor = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, value:document.getElementById('group-title-input').value, max:document.getElementById('group-title-input').maxLength})");
  check("group_title_editor_is_local_untrusted_and_starts_empty", editor.value === "" && editor.max === 64 && editor.text.includes("仅保存本机") && editor.text.includes("不会同步"), editor);
  await screenshot(cdp, resolve(outDir, "group-title-editor-1440.png"));
  await cdp.evaluate("(() => { const i=document.getElementById('group-title-input'); i.value='山野真实群组'; i.dispatchEvent(new Event('input',{bubbles:true})); document.getElementById('group-title-save').click(); })()");
  check("group_title_save_updates_dialog_and_thread", await cdp.waitFor("document.getElementById('group-title-status').textContent.includes('已保存') && document.getElementById('thread-name').textContent === '山野真实群组'", 6000));
  const savedUi = await cdp.evaluate("({status:document.getElementById('group-title-status').textContent, thread:document.getElementById('thread-name').textContent, dialog:document.querySelector('dialog[open]').innerText})");
  check("group_title_save_ui_is_explicit_about_local_unverified", savedUi.thread === "山野真实群组" && savedUi.dialog.includes("本机群名称") && savedUi.dialog.includes("未验证"), savedUi);
  await screenshot(cdp, resolve(outDir, "group-title-saved-1440.png"));

  const inboxAfterSave = (await apiB("GET", "/api/v1/inbox?filter=all")).data;
  const groupAfterSave = inboxAfterSave.conversations.find(item => item.conversation_id === groupId);
  check("real_inbox_projects_saved_local_title_untrusted", groupAfterSave && groupAfterSave.title === "山野真实群组" && groupAfterSave.name_trusted === false, groupAfterSave);
  const detailAfterSave = (await apiB("GET", `/api/v1/conversations/${groupId}`)).data;
  check("real_detail_projects_saved_local_title_and_capability", detailAfterSave.conversation.title === "山野真实群组" && detailAfterSave.conversation.name_trusted === false && detailAfterSave.capabilities.group_title === true, detailAfterSave);
  const titleFile = JSON.parse(readFileSync(resolve(dataDirB, "desktop-group-titles.json"), "utf8"));
  check("real_desktop_persists_local_group_title_document", titleFile.format_version === 1 && titleFile.titles[groupId] === "山野真实群组", titleFile);

  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);
  const inboxRowAfter = await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').innerText`);
  check("inbox_row_uses_saved_local_group_title", inboxRowAfter.includes("山野真实群组") && !inboxRowAfter.includes("群组 cccccccc"), inboxRowAfter);
  await cdp.evaluate("document.getElementById('info-manage').click()");
  check("group_manage_reopens_with_saved_title", await cdp.waitFor("!!document.getElementById('manage-title')", 3000));
  const manageSaved = await cdp.evaluate("document.getElementById('manage-title').innerText");
  check("group_manage_entry_reflects_saved_local_title", manageSaved.includes("山野真实群组") && manageSaved.includes("本机") && manageSaved.includes("未验证"), manageSaved);
  await cdp.evaluate("document.getElementById('manage-title').click()");
  await cdp.waitFor("!!document.getElementById('group-title-input')", 3000);
  check("group_title_editor_prefills_saved_title", (await cdp.evaluate("document.getElementById('group-title-input').value")) === "山野真实群组");
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);

  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(300);
  check("ui_ready_after_title_reload", await cdp.waitFor(`document.readyState === 'complete' && !!document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]')`, 15000));
  check("saved_group_title_persists_after_reload", await cdp.waitFor(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').innerText.includes('山野真实群组')`, 5000));
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${groupId}"]').click()`);
  check("reloaded_thread_uses_saved_group_title", await cdp.waitFor("document.getElementById('thread-name').textContent === '山野真实群组'", 5000));

  // API idempotency, conflict, validation, auth and non-group negatives.
  const putTitle = (path, body) => apiB("PUT", path, body, false);
  const update1 = await putTitle(`/api/v1/conversations/${groupId}/title`, { operation_id: "v04-title-api-1", title: "API 群名称" });
  check("real_title_put_applies", update1.ok && update1.data.status === "applied" && update1.data.kind === "title" && update1.data.title === "API 群名称" && update1.data.conversation_id === groupId, update1);
  const replay = await putTitle(`/api/v1/conversations/${groupId}/title`, { operation_id: "v04-title-api-1", title: "API 群名称" });
  check("real_title_put_replay_is_idempotent", replay.ok && replay.data.title === "API 群名称", replay);
  const conflict = await putTitle(`/api/v1/conversations/${groupId}/title`, { operation_id: "v04-title-api-1", title: "另一名称" });
  check("real_title_put_operation_conflict_rejected", !conflict.ok && conflict.status === 409 && conflict.data && conflict.data.error && conflict.data.error.code === "OPERATION_CONFLICT", conflict);
  const emptyTitle = await putTitle(`/api/v1/conversations/${groupId}/title`, { operation_id: "v04-title-empty", title: "   " });
  check("real_title_put_empty_rejected", !emptyTitle.ok && emptyTitle.status === 400 && emptyTitle.data.error.code === "INVALID_GROUP_TITLE", emptyTitle);
  const longTitle = await putTitle(`/api/v1/conversations/${groupId}/title`, { operation_id: "v04-title-long", title: "长".repeat(65) });
  check("real_title_put_too_long_rejected", !longTitle.ok && longTitle.status === 400 && longTitle.data.error.code === "INVALID_GROUP_TITLE", longTitle);
  const unknown = await putTitle(`/api/v1/conversations/${"ee".repeat(16)}/title`, { operation_id: "v04-title-unknown", title: "不存在" });
  check("real_title_put_unknown_conversation_404", !unknown.ok && unknown.status === 404 && unknown.data.error.code === "CONVERSATION_NOT_FOUND", unknown);
  const direct = (await apiB("POST", "/api/v1/conversations", {
    operation_id: "v04-title-direct-conversation-1",
    local_domain: targetDomain, local_peer: targetPeer,
    target_domain: localDomain, target_peer: localPeer, target_endpoint: inviteA.endpoint_id,
  })).data;
  const directTitle = await putTitle(`/api/v1/conversations/${direct.conversation_id}/title`, { operation_id: "v04-title-direct", title: "不应允许" });
  check("real_title_put_direct_conversation_rejected", !directTitle.ok && directTitle.status === 400 && directTitle.data.error.code === "INVALID_GROUP_TITLE", directTitle);
  const unauth = await fetch(baseB + `/api/v1/conversations/${groupId}/title`, { method: "PUT", headers: { "Origin": baseB, "Content-Type": "application/json" }, body: JSON.stringify({ operation_id: "v04-title-unauth", title: "不应允许" }) });
  check("real_title_put_requires_token", unauth.status === 401, unauth.status);
  const noOrigin = await fetch(baseB + `/api/v1/conversations/${groupId}/title`, { method: "PUT", headers: { "X-Asend-Token": tokenB, "Content-Type": "application/json" }, body: JSON.stringify({ operation_id: "v04-title-origin", title: "不应允许" }) });
  check("real_title_put_requires_origin", noOrigin.status === 403, noOrigin.status);
  const finalDetail = (await apiB("GET", `/api/v1/conversations/${groupId}`)).data;
  check("failed_title_writes_preserve_last_saved_title", finalDetail.conversation.title === "API 群名称" && finalDetail.conversation.name_trusted === false, finalDetail.conversation);
  const snapshotAfter = (await apiB("GET", "/api/v1/snapshot")).data;
  check("group_title_persist_does_not_change_message_counts", JSON.stringify(snapshotAfter.counts) === JSON.stringify(snapshotBefore.counts), { before: snapshotBefore.counts, after: snapshotAfter.counts });

  console.log("V04_LIVE_GROUP_TITLE_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })), groupId, savedTitle: finalDetail.conversation.title }));
} catch (error) {
  console.log("V04_LIVE_GROUP_TITLE_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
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
