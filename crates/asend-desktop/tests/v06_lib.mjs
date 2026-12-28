import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { readUiAsset } from "../../../ui/loader.mjs";

export function buildV06Page(options = {}) {
  const root = "crates/asend-desktop/";
  const assetRoot = options.assetRoot || null;
  const read = file => readFileSync(root + file, "utf8");
  const assetNames = { index: "index.html", style: "style.css", app: "app.js" };
  const readAsset = kind => assetRoot
    ? readFileSync(assetRoot + assetNames[kind], "utf8")
    : readUiAsset(kind);
  const contract = read("tests/frontend_contract.mjs");
  const fixture = contract.slice(contract.indexOf("const prefs ="), contract.indexOf("\n};", contract.indexOf("const responses =")) + 3);
  const local = { domain_id: "11".repeat(16), peer_id: "12".repeat(16) };
  const contactLin = { domain_id: "21".repeat(16), peer_id: "22".repeat(16), display_name: "林知夏", name_trusted: false, avatar: { kind: "generated", initials: "林知夏", seed: "lin" }, endpoints: [{ endpoint_id: "a1".repeat(16), state: "Active", expired: false }] };
  const contactZhou = { domain_id: "23".repeat(16), peer_id: "24".repeat(16), display_name: "周予安", name_trusted: false, avatar: { kind: "generated", initials: "周予安", seed: "zhou" } };
  const cidC = "c1".repeat(16);
  const cidG = "a1".repeat(16);
  const now = Date.now();
  const lastMessage = (byte, preview, created) => ({ message_id: (byte + "f").slice(0, 2).repeat(16).slice(0, 32), content_type: "text/plain", direction: "incoming", preview, delivery: 2, created_ms: created || now - 120000 });
  const conversations = [
    { conversation_id: cidC, kind: "direct", title: null, name_trusted: false, participants: [local, contactLin], message_count: 1, unread_count: 1, last_created_ms: now - 120000, last_message: lastMessage("c1", "路线图已经整理好啦") },
    { conversation_id: cidG, kind: "group", title: "山野计划 · 创作组", name_trusted: false, participants: [local, contactLin, contactZhou], message_count: 1, unread_count: 0, last_created_ms: now - 180000, last_message: lastMessage("a1", "群消息预览") },
  ];
  const histories = {
    [`/api/v1/conversations/${cidC}/messages?limit=100`]: { api_version: 1, conversation_id: cidC, has_more: false, next: null, messages: [{ message_id: "11".repeat(16), direction: "incoming", counterparty: { domain_id: contactLin.domain_id, peer_id: contactLin.peer_id }, kind: 1, content_type: "text/plain", text: "路线图已经整理好啦", resource_transfer_id: null, created_ms: now - 120000, ttl_seconds: 3600, delivery: 2, unread: true, deliveries: [{ endpoint_id: "a1".repeat(16), state: "DELIVERED", result: 2 }] }] },
    [`/api/v1/conversations/${cidG}/messages?limit=100`]: { api_version: 1, conversation_id: cidG, has_more: false, next: null, messages: [] },
  };
  const details = {
    [cidC]: { api_version: 1, conversation_id: cidC, kind: "direct", participants: [local, contactLin], members: [], notices: [], files: { state: "available", items: [] }, capabilities: { conversation_history: true, conversation_files: true, contact_profiles: true } },
    [cidG]: { api_version: 1, conversation_id: cidG, kind: "group", participants: [local, contactLin, contactZhou], members: [], notices: [], files: { state: "available", items: [] }, capabilities: { conversation_history: true, group_members: true, conversation_notices: true, conversation_files: true, contact_profiles: true } },
  };
  const tasks = {
    writing: "d1".repeat(16),
    paused: "d2".repeat(16),
    failed: "d3".repeat(16),
    saved: "d4".repeat(16),
  };
  const files = [
    { transfer_id: tasks.writing, local_domain: local.domain_id, local_peer: local.peer_id, origin_domain: contactLin.domain_id, origin_peer: contactLin.peer_id, endpoint_id: "a1".repeat(16), direction: "incoming", state: "WRITING", epoch: 2, file_count: 2, total_bytes: 5242880, final_digest_present: false, saved_evidence: false, checkpoint_present: true, conversation_id: cidC },
    { transfer_id: tasks.paused, local_domain: local.domain_id, local_peer: local.peer_id, origin_domain: contactLin.domain_id, origin_peer: contactLin.peer_id, endpoint_id: "a1".repeat(16), direction: "incoming", state: "PAUSED", epoch: 2, file_count: 1, total_bytes: 2048000, final_digest_present: false, saved_evidence: false, checkpoint_present: true, conversation_id: cidC },
    { transfer_id: tasks.failed, local_domain: local.domain_id, local_peer: local.peer_id, origin_domain: contactZhou.domain_id, origin_peer: contactZhou.peer_id, endpoint_id: "a1".repeat(16), direction: "incoming", state: "FAILED", epoch: 1, file_count: 1, total_bytes: 1024, final_digest_present: false, saved_evidence: false, checkpoint_present: false, conversation_id: null },
    { transfer_id: tasks.saved, local_domain: local.domain_id, local_peer: local.peer_id, origin_domain: local.domain_id, origin_peer: local.peer_id, endpoint_id: "a1".repeat(16), direction: "outgoing", state: "SAVED", epoch: 3, file_count: 1, total_bytes: 3686400, final_digest_present: true, saved_evidence: true, checkpoint_present: true, conversation_id: cidC },
  ];
  const notices = [{ notice_id: "group-main", version: 2, body: "本周六 07:30，南门集合。请携带相机和保暖衣物，返程前确认素材已备份。", updated_ms: now - 300000, acknowledged_version: null, conversation_id: cidG }];
  const relay = [{ message_id: "77".repeat(16), direction: "incoming", relay_kind: "command", text: "git status --short", state: "pending_confirmation", confirmation: "none", executable: false, failed_reason: null, expired: false, created_ms: now - 60000, updated_ms: now - 60000, expires_at_ms: now + 300000, peer_domain: contactZhou.domain_id, peer_peer: contactZhou.peer_id, forceExpired: false }];
  const data = { local, contactLin, contactZhou, cids: { C: cidC, G: cidG }, tasks, files, notices, relay, prefs: { alerts: { notifications_enabled: true, sound_enabled: true, show_preview: true, suppress_multi_device: true, do_not_disturb: false, taskbar_flash: false, badge_enabled: true }, audio: { volume: 32, tones: {} } }, conversations, histories, details };
  const setup = fixture + `
const v06 = ${JSON.stringify(data)};
window.__files = v06.files.map(x => Object.assign({}, x));
window.__filesCaps = { pause: true, resume: true };
window.__notices = v06.notices.map(x => Object.assign({}, x));
window.__relayRecords = v06.relay.map(x => Object.assign({}, x));
window.__conversations = v06.conversations.map(x => Object.assign({}, x));
window.__prefs = JSON.parse(JSON.stringify(v06.prefs));
window.__prefsRevision = 0;
window.__failPrefsPut = false;
window.__failFilesSend = false;
window.__failFilesSendResume = false;
window.__filesSendBodies = [];
window.__filesSendResumeBodies = [];
window.__prefsPutBodies = [];
window.__noticeWrites = [];
window.__calls = [];
window.__v06 = { cids: v06.cids, tasks: v06.tasks, notice: v06.notices[0], relayId: v06.relay[0].message_id };
const origResponses = responses;
function v06NoticeView(n) {
  const version = Number(n.version);
  const ack = n.acknowledged_version === null || n.acknowledged_version === undefined ? null : Number(n.acknowledged_version);
  return Object.assign({}, n, { version, acknowledged_version: ack, needs_acknowledgement: ack !== version });
}
function v06NoticeList() { return window.__notices.map(v06NoticeView).sort((a, b) => a.notice_id.localeCompare(b.notice_id)); }
function v06RelayView(record) {
  const expired = !!record.forceExpired || (typeof record.expires_at_ms === "number" && record.expires_at_ms <= Date.now());
  return Object.assign({}, record, { expired, state: expired && record.state === "pending_confirmation" ? "expired" : record.state, requires_explicit_action: record.direction === "incoming" && record.state === "pending_confirmation" && !expired });
}
function v06RelayList() {
  const records = window.__relayRecords.map(v06RelayView);
  return { api_version: 1, records, counts: { incoming_pending: records.filter(r => r.requires_explicit_action).length, total: records.length }, rules: { auto_copy: false, auto_execute: false, auto_open_link: false } };
}
function v06Detail(cid) {
  const base = v06.details[cid];
  if (!base) return null;
  const detail = JSON.parse(JSON.stringify(base));
  detail.notices = v06NoticeList().filter(n => n.conversation_id === cid);
  return detail;
}
responses["/api/v1/inbox?filter=all"].conversations = window.__conversations;
responses["/api/v1/inbox?filter=all"].counts = { conversations: 2, total_messages: 2, unread_messages: 1 };
responses["/api/v1/inbox?filter=all"].drafts = [];
responses["/api/v1/files"].items = window.__files;
responses["/api/v1/files"].capabilities = { pause: true, resume: true };
responses["/api/v1/directory"].devices = [{ domain_id: v06.contactLin.domain_id, peer_id: v06.contactLin.peer_id, endpoint_id: "a1".repeat(16), state: "Active", expired: false, name: null, name_trusted: false }];
window.fetch = async function (url, options = {}) {
  const method = (options.method || "GET").toUpperCase();
  const key = typeof url === "string" ? url : (url && url.url) || String(url);
  window.__calls.push({ method, url: key, body: options.body || null });
  if (method === "GET" && key.startsWith("/api/v1/inbox?filter=")) {
    const filter = new URLSearchParams(key.split("?")[1] || "").get("filter") || "all";
    const list = filter === "unread" ? window.__conversations.filter(c => c.unread_count > 0) : filter === "devices" ? window.__conversations.filter(c => c.kind === "direct") : window.__conversations;
    return { ok: true, status: 200, json: async () => ({ api_version: 1, filters: { available: ["all", "unread", "devices"], unavailable: ["contacts", "groups", "assistant"] }, counts: { conversations: list.length, total_messages: 2, unread_messages: list.filter(c => c.unread_count > 0).length }, conversations: list, has_more: false, next_cursor: null, drafts: [], draft_source: "messages.db" }) };
  }
  let m = key.match(/^\\/api\\/v1\\/conversations\\/([0-9a-f]{32})$/);
  if (method === "GET" && m) {
    const detail = v06Detail(m[1]);
    if (!detail) return { ok: false, status: 404, json: async () => ({ error: { code: "CONVERSATION_NOT_FOUND", message: "not found" } }) };
    return { ok: true, status: 200, json: async () => detail };
  }
  m = key.match(/^\\/api\\/v1\\/conversations\\/([0-9a-f]{32})\\/messages\\?/);
  if (method === "GET" && m) {
    const path = "/api/v1/conversations/" + m[1] + "/messages?limit=100";
    return { ok: true, status: 200, json: async () => v06.histories[path] || { api_version: 1, conversation_id: m[1], has_more: false, next: null, messages: [] } };
  }
  if (method === "PUT" && /^\\/api\\/v1\\/conversations\\/[0-9a-f]{32}\\/draft$/.test(key)) {
    const body = JSON.parse(options.body || "{}");
    const cid = key.split("/")[4];
    return { ok: true, status: 200, json: async () => ({ api_version: 1, conversation_id: cid, status: "saved", draft: body.text ? { draft_id: "draft-" + cid, conversation_id: cid, text: body.text, updated_ms: Date.now() } : null }) };
  }
  if (method === "GET" && key === "/api/v1/files") {
    return { ok: true, status: 200, json: async () => ({ api_version: 1, items: window.__files, capabilities: Object.assign({}, window.__filesCaps) }) };
  }
  if (method === "GET" && key === "/api/v1/files/events") {
    const events = window.__files.map((item, index) => ({ event_id: index + 1, transfer_id: item.transfer_id, conversation_id: item.conversation_id, direction: item.direction, state: item.state, at_ms: Date.now() - index * 1000 }));
    return { ok: true, status: 200, json: async () => ({ api_version: 1, source: "files.sqlite", events }) };
  }
  m = key.match(/^\\/api\\/v1\\/files\\/(pause|resume)$/);
  if (method === "POST" && m) {
    const body = JSON.parse(options.body || "{}");
    const task = window.__files.find(item => item.transfer_id === body.transfer_id);
    if (!task) return { ok: false, status: 404, json: async () => ({ error: { code: "TRANSFER_NOT_FOUND", message: "not found" } }) };
    task.state = m[1] === "pause" ? "PAUSED" : "WRITING";
    task.epoch += 1;
    return { ok: true, status: 200, json: async () => ({ api_version: 1, operation_id: body.operation_id, status: "applied", kind: m[1], transfer_id: task.transfer_id, state: task.state, epoch: task.epoch }) };
  }
  if (method === "POST" && key === "/api/v1/files/conversation") {
    const body = JSON.parse(options.body || "{}");
    const task = window.__files.find(item => item.transfer_id === body.transfer_id);
    if (task) task.conversation_id = body.conversation_id;
    return { ok: true, status: 200, json: async () => ({ api_version: 1, status: "applied", transfer_id: body.transfer_id, conversation_id: body.conversation_id }) };
  }
  if (method === "POST" && key === "/api/v1/files/send") {
    const body = JSON.parse(options.body || "{}");
    window.__filesSendBodies.push(body);
    if (window.__failFilesSend) return { ok: false, status: 500, json: async () => ({ error: { code: "IO_ERROR", message: "file send failed" } }) };
    const id = "d9".repeat(16);
    window.__files.unshift({ transfer_id: id, local_domain: body.local_domain, local_peer: body.local_peer, origin_domain: body.local_domain, origin_peer: body.local_peer, endpoint_id: body.target_endpoint, direction: "outgoing", state: "SAVED", epoch: 1, file_count: 1, total_bytes: 512, final_digest_present: true, saved_evidence: true, checkpoint_present: true, conversation_id: body.conversation_id });
    return { ok: true, status: 200, json: async () => ({ api_version: 1, operation_id: body.operation_id, status: "applied", kind: "send", transfer_id: id, conversation_id: body.conversation_id, state: "SAVED", final_digest: "ee".repeat(32), epoch: 1, saved_evidence: true }) };
  }
  if (method === "POST" && key === "/api/v1/files/send/resume") {
    const body = JSON.parse(options.body || "{}");
    window.__filesSendResumeBodies.push(body);
    if (window.__failFilesSendResume) return { ok: false, status: 409, json: async () => ({ error: { code: "FILE_SEND_FAILED", message: "resume failed" } }) };
    const index = window.__files.findIndex(item => item.transfer_id === body.transfer_id);
    if (index < 0) return { ok: false, status: 404, json: async () => ({ error: { code: "TRANSFER_NOT_FOUND", message: "not found" } }) };
    const epoch = Number(body.last_epoch) + 1;
    window.__files[index] = Object.assign({}, window.__files[index], { state: "SAVED", epoch, saved_evidence: true, final_digest_present: true, checkpoint_present: true });
    delete window.__files[index].retry;
    return { ok: true, status: 200, json: async () => ({ api_version: 1, operation_id: body.operation_id, status: "applied", kind: "resume_send", transfer_id: body.transfer_id, conversation_id: body.conversation_id, state: "SAVED", final_digest: "ef".repeat(32), epoch }) };
  }
  if (method === "GET" && key === "/api/v1/notices") {
    return { ok: true, status: 200, json: async () => ({ api_version: 1, notices: v06NoticeList(), pending_acknowledgement: v06NoticeList().filter(n => n.needs_acknowledgement).length }) };
  }
  if (method === "POST" && key === "/api/v1/notices") {
    const body = JSON.parse(options.body || "{}");
    window.__noticeWrites.push(body);
    let notice = window.__notices.find(n => n.notice_id === body.notice_id);
    if (notice) {
      if (Number(body.base_version) !== Number(notice.version)) return { ok: false, status: 409, json: async () => ({ error: { code: "VERSION_CONFLICT", message: "version conflict" } }) };
      notice.version = Number(notice.version) + 1;
      notice.body = body.body;
      if (body.conversation_id) notice.conversation_id = body.conversation_id;
      notice.acknowledged_version = null;
      notice.updated_ms = Date.now();
    } else {
      notice = { notice_id: body.notice_id, version: 1, body: body.body, conversation_id: body.conversation_id || null, acknowledged_version: null, updated_ms: Date.now() };
      window.__notices.push(notice);
    }
    return { ok: true, status: 200, json: async () => ({ api_version: 1, operation_id: body.operation_id, status: "applied", kind: "publish", notice_id: notice.notice_id, version: notice.version }) };
  }
  m = key.match(/^\\/api\\/v1\\/notices\\/([^/]+)\\/ack$/);
  if (method === "POST" && m) {
    const noticeId = decodeURIComponent(m[1]);
    const body = JSON.parse(options.body || "{}");
    const notice = window.__notices.find(n => n.notice_id === noticeId);
    if (!notice) return { ok: false, status: 404, json: async () => ({ error: { code: "NOTICE_NOT_FOUND", message: "not found" } }) };
    if (Number(body.version) !== Number(notice.version)) return { ok: false, status: 409, json: async () => ({ error: { code: "VERSION_CONFLICT", message: "version conflict" } }) };
    notice.acknowledged_version = Number(body.version);
    return { ok: true, status: 200, json: async () => ({ api_version: 1, operation_id: body.operation_id, status: "applied", kind: "ack", notice_id: noticeId, version: notice.version, acknowledged_version: notice.acknowledged_version }) };
  }
  if (method === "GET" && key === "/api/v1/relay") {
    return { ok: true, status: 200, json: async () => v06RelayList() };
  }
  if (method === "POST" && key === "/api/v1/relay/settings") {
    const body = JSON.parse(options.body || "{}");
    return { ok: true, status: 200, json: async () => ({ api_version: 1, revision: 1, settings: { mode: body.mode, authorized_endpoints: body.authorized_endpoints || [], expires_at_ms: body.expires_at_ms === undefined ? null : body.expires_at_ms }, effective_mode: body.mode }) };
  }
  if (method === "GET" && key === "/api/v1/preferences") {
    return { ok: true, status: 200, json: async () => ({ api_version: 1, revision: window.__prefsRevision, preferences: window.__prefs }) };
  }
  if (method === "PUT" && key === "/api/v1/preferences") {
    const body = JSON.parse(options.body || "{}");
    window.__prefsPutBodies.push(body);
    if (window.__failPrefsPut) return { ok: false, status: 500, json: async () => ({ error: { code: "IO_ERROR", message: "prefs write failed" } }) };
    window.__prefs = JSON.parse(JSON.stringify(body.preferences));
    window.__prefsRevision += 1;
    return { ok: true, status: 200, json: async () => ({ api_version: 1, revision: window.__prefsRevision, preferences: window.__prefs }) };
  }
  if (method === "POST" && key === "/api/v1/relay/settings") return { ok: true, status: 200, json: async () => ({ api_version: 1, revision: 1, settings: { mode: "manual", authorized_endpoints: [], expires_at_ms: null }, effective_mode: "manual" }) };
  if (Object.prototype.hasOwnProperty.call(origResponses, key)) return { ok: true, status: 200, json: async () => origResponses[key] };
  throw new Error("unexpected fetch " + method + " " + key);
};
`;
  const page = readAsset("index")
    .replace('<link rel="stylesheet" href="/style.css">', () => "<style>" + readAsset("style") + "</style>")
    .replace('<script src="/app.js"></script>', () => "<script>" + setup + "\n" + readAsset("app") + "</script>");
  const dir = mkdtempSync(resolve("target/v06-"));
  const path = dir + "/fixture.html";
  writeFileSync(path, page);
  return { path, dir };
}
