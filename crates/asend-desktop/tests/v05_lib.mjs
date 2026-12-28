import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { readUiAsset } from "../../../ui/loader.mjs";

export function buildV05Page(options = {}) {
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
  const contactLin = { domain_id: "21".repeat(16), peer_id: "22".repeat(16), display_name: "林知夏", name_trusted: false, avatar: { kind: "generated", initials: "林知夏", seed: "lin" } };
  const contactZhou = { domain_id: "23".repeat(16), peer_id: "24".repeat(16), display_name: "周予安", name_trusted: false, avatar: { kind: "generated", initials: "周予安", seed: "zhou" } };
  const devA = { domain_id: "31".repeat(16), peer_id: "32".repeat(16), endpoint_id: "a1".repeat(16), state: "Active", expired: false, name: null, name_trusted: false, expires_at_secs: null };
  const devB = { domain_id: "33".repeat(16), peer_id: "34".repeat(16), endpoint_id: "b2".repeat(16), state: "Active", expired: false, name: null, name_trusted: false, expires_at_secs: null };
  const devExpired = { domain_id: "35".repeat(16), peer_id: "36".repeat(16), endpoint_id: "e3".repeat(16), state: "Expired", expired: true, name: null, name_trusted: false, expires_at_secs: 1 };
  const devPending = { domain_id: "37".repeat(16), peer_id: "38".repeat(16), endpoint_id: "p4".repeat(16), state: "Pending", expired: false, name: null, name_trusted: false, expires_at_secs: null };
  const cidLin = "c1".repeat(16);
  const cidZhou = "c2".repeat(16);
  const cidGroup = "c3".repeat(16);
  const cidAssistant = "c4".repeat(16);
  const transfer = "f1".repeat(16);
  const now = Date.now();
  const lastMessage = (idByte, preview) => ({ message_id: (idByte + "f").slice(0, 2).repeat(16).slice(0, 32), content_type: "text/plain", direction: "incoming", preview, delivery: 2, created_ms: now - 120000 });
  const conversations = [
    { conversation_id: cidLin, kind: "direct", title: null, name_trusted: false, participants: [local, contactLin], message_count: 1, unread_count: 0, last_created_ms: now - 120000, last_message: lastMessage("c1", "路线图已经整理好啦") },
    { conversation_id: cidZhou, kind: "direct", title: null, name_trusted: false, participants: [local, contactZhou], message_count: 1, unread_count: 0, last_created_ms: now - 180000, last_message: lastMessage("c2", "摄影手册放在共享里了") },
    { conversation_id: cidGroup, kind: "group", title: "山野计划 · 创作组", name_trusted: false, participants: [local, contactLin, contactZhou], message_count: 1, unread_count: 0, last_created_ms: now - 240000, last_message: lastMessage("c3", "群消息预览") },
    { conversation_id: cidAssistant, kind: "assistant", title: "小岚助手", name_trusted: false, participants: [local, { domain_id: "41".repeat(16), peer_id: "42".repeat(16), display_name: "小岚助手", name_trusted: false, avatar: { kind: "generated", initials: "小岚", seed: "lan" } }], message_count: 1, unread_count: 0, last_created_ms: now - 300000, last_message: lastMessage("c4", "本周讨论摘要已生成") },
  ];
  const histories = {
    [`/api/v1/conversations/${cidLin}/messages?limit=100`]: { api_version: 1, conversation_id: cidLin, has_more: false, next: null, messages: [{ message_id: "11".repeat(16), direction: "incoming", counterparty: { domain_id: contactLin.domain_id, peer_id: contactLin.peer_id }, kind: 1, content_type: "text/plain", text: "路线图已经整理好啦", resource_transfer_id: null, created_ms: now - 120000, ttl_seconds: 3600, delivery: 2, unread: false, deliveries: [] }] },
    [`/api/v1/conversations/${cidZhou}/messages?limit=100`]: { api_version: 1, conversation_id: cidZhou, has_more: false, next: null, messages: [] },
    [`/api/v1/conversations/${cidGroup}/messages?limit=100`]: { api_version: 1, conversation_id: cidGroup, has_more: false, next: null, messages: [] },
    [`/api/v1/conversations/${cidAssistant}/messages?limit=100`]: { api_version: 1, conversation_id: cidAssistant, has_more: false, next: null, messages: [] },
  };
  const details = {
    [cidLin]: { api_version: 1, conversation_id: cidLin, kind: "direct", participants: [local, contactLin], members: [], notices: [], files: { state: "available", items: [] }, capabilities: { conversation_history: true, conversation_files: true, contact_profiles: true } },
    [cidZhou]: { api_version: 1, conversation_id: cidZhou, kind: "direct", participants: [local, contactZhou], members: [], notices: [], files: { state: "available", items: [] }, capabilities: { conversation_history: true, conversation_files: true, contact_profiles: true } },
    [cidGroup]: { api_version: 1, conversation_id: cidGroup, kind: "group", participants: [local, contactLin, contactZhou], members: [], notices: [], files: { state: "available", items: [] }, capabilities: { conversation_history: true, group_members: true, conversation_notices: true, conversation_files: true, contact_profiles: true } },
    [cidAssistant]: { api_version: 1, conversation_id: cidAssistant, kind: "assistant", participants: [local, { domain_id: "41".repeat(16), peer_id: "42".repeat(16), display_name: "小岚助手", name_trusted: false, avatar: { kind: "generated", initials: "小岚", seed: "lan" } }], members: [], notices: [], files: { state: "available", items: [] }, capabilities: { conversation_history: true } },
  };
  const files = [
    { transfer_id: transfer, local_domain: local.domain_id, local_peer: local.peer_id, origin_domain: contactLin.domain_id, origin_peer: contactLin.peer_id, endpoint_id: "a1".repeat(16), direction: "incoming", state: "ARMED", epoch: 2, file_count: 1, total_bytes: 204800, final_digest_present: false, saved_evidence: false, checkpoint_present: true, conversation_id: cidLin },
  ];
  const data = { local, contactLin, contactZhou, cids: { cidLin, cidZhou, cidGroup, cidAssistant }, devices: { a: devA, b: devB, expired: devExpired, pending: devPending }, transfer, conversations, histories, details, files, relayId: "77".repeat(16), relaySettings: { mode: "manual", authorized_endpoints: [], expires_at_ms: null } };
  const setup = fixture + `
const v05 = ${JSON.stringify(data)};
const v05DevicesInitial = [v05.devices.a, v05.devices.b, v05.devices.expired];
window.__devices = v05DevicesInitial.slice();
window.__directoryFail = false;
window.__failNearby = false;
window.__nearbyItems = null;
window.__failRelaySend = false;
window.__relaySendState = "delivered";
window.__relaySendBodies = [];
window.__relayRecords = [{
  message_id: v05.relayId, direction: "incoming", relay_kind: "command", text: "git status --short",
  state: "pending_confirmation", confirmation: "none", executable: false, failed_reason: null,
  created_ms: Date.now() - 60000, updated_ms: Date.now() - 60000, expires_at_ms: Date.now() + 300000,
  peer_domain: v05.devices.b.domain_id, peer_peer: v05.devices.b.peer_id, forceExpired: false,
}];
let v05RelaySettings = Object.assign({}, v05.relaySettings);
let v05RelayRevision = 0;
let v05RelaySettingsEffective = "manual";
window.__calls = [];
window.__v05 = { cids: v05.cids, devices: v05.devices, transfer: v05.transfer, relayId: v05.relayId };
function v05RelayView(record) {
  const expired = !!record.forceExpired || (typeof record.expires_at_ms === "number" && record.expires_at_ms <= Date.now());
  const state = expired && record.state === "pending_confirmation" ? "expired" : record.state;
  return Object.assign({}, record, {
    state,
    expired,
    requires_explicit_action: record.direction === "incoming" && record.state === "pending_confirmation" && !expired,
  });
}
function v05RelayList() {
  const records = window.__relayRecords.map(v05RelayView);
  return {
    api_version: 1,
    records,
    counts: { incoming_pending: records.filter(r => r.requires_explicit_action).length, total: records.length },
    rules: { auto_copy: false, auto_execute: false, auto_open_link: false },
  };
}
function v05RelaySettingsView() {
  return { api_version: 1, revision: v05RelayRevision, settings: v05RelaySettings, effective_mode: v05RelaySettingsEffective, auto_clipboard_listen: false };
}
responses["/api/v1/inbox?filter=all"].conversations = v05.conversations;
responses["/api/v1/inbox?filter=all"].counts = { conversations: v05.conversations.length, total_messages: 4, unread_messages: 0 };
responses["/api/v1/inbox?filter=all"].drafts = [];
responses["/api/v1/files"].items = v05.files;
responses["/api/v1/files"].capabilities = { pause: true, resume: true };
const origResponses = responses;
window.fetch = async function (url, options = {}) {
  const method = (options.method || "GET").toUpperCase();
  const key = typeof url === "string" ? url : (url && url.url) || String(url);
  window.__calls.push({ method, url: key, body: options.body || null });
  if (method === "GET" && key.startsWith("/api/v1/inbox?filter=")) {
    const filter = new URLSearchParams(key.split("?")[1] || "").get("filter") || "all";
    return { ok: true, status: 200, json: async () => ({ api_version: 1, filters: { available: ["all", "unread", "devices"], unavailable: ["contacts", "groups", "assistant"] }, counts: { conversations: v05.conversations.length, total_messages: 4, unread_messages: 0 }, conversations: v05.conversations, has_more: false, next_cursor: null, drafts: [], draft_source: "messages.db" }) };
  }
  let m = key.match(/^\\/api\\/v1\\/conversations\\/([0-9a-f]{32})$/);
  if (method === "GET" && m) {
    const detail = v05.details[m[1]];
    if (!detail) return { ok: false, status: 404, json: async () => ({ error: { code: "CONVERSATION_NOT_FOUND", message: "not found" } }) };
    return { ok: true, status: 200, json: async () => detail };
  }
  m = key.match(/^\\/api\\/v1\\/conversations\\/([0-9a-f]{32})\\/messages\\?/);
  if (method === "GET" && m) {
    const path = "/api/v1/conversations/" + m[1] + "/messages?limit=100";
    return { ok: true, status: 200, json: async () => v05.histories[path] || { api_version: 1, conversation_id: m[1], has_more: false, next: null, messages: [] } };
  }
  if (method === "PUT" && /^\\/api\\/v1\\/conversations\\/[0-9a-f]{32}\\/draft$/.test(key)) {
    const body = JSON.parse(options.body || "{}");
    const cid = key.split("/")[4];
    return { ok: true, status: 200, json: async () => ({ api_version: 1, conversation_id: cid, status: "saved", draft: body.text ? { draft_id: "draft-" + cid, conversation_id: cid, text: body.text, updated_ms: Date.now() } : null }) };
  }
  if (method === "GET" && key === "/api/v1/directory") {
    if (window.__directoryFail) return { ok: false, status: 500, json: async () => ({ error: { code: "IO_ERROR", message: "directory failed" } }) };
    return { ok: true, status: 200, json: async () => ({
      api_version: 1, generated_ms: Date.now(),
      devices: window.__devices.slice(),
      revoked_endpoints: [],
      sections: { contacts: { state: "unavailable", reason_code: "NOT_IMPLEMENTED", items: [] }, groups: { state: "unavailable", reason_code: "NOT_IMPLEMENTED", items: [] }, assistants: { state: "unavailable", reason_code: "NOT_IMPLEMENTED", items: [] }, apps: { state: "unavailable", reason_code: "NOT_IMPLEMENTED", items: [] }, nearby: { state: "unavailable", reason_code: "NOT_IMPLEMENTED", items: [] } },
      capabilities: { bindings: true, contacts: false, groups: false, assistants: false, apps: false, nearby: false, presence: false },
    }) };
  }
  if (method === "POST" && key === "/api/v1/nearby/scan") {
    if (window.__failNearby) return { ok: false, status: 500, json: async () => ({ error: { code: "DISCOVERY_ERROR", message: "scan failed" } }) };
    const items = window.__nearbyItems || [
      { address: "192.168.124.18:49210", alias: "工作电脑", instance_id: "55".repeat(16) },
      { address: "192.168.124.19:49210", alias: "旧设备", instance_id: "56".repeat(16), expires_at_ms: Date.now() - 1000 },
    ];
    return { ok: true, status: 200, json: async () => ({ api_version: 1, state: "ok", items, auto_trusted: false, requires_explicit_trust: true }) };
  }
  if (method === "GET" && key === "/api/v1/relay") {
    return { ok: true, status: 200, json: async () => v05RelayList() };
  }
  if (method === "POST" && key === "/api/v1/relay/send") {
    const body = JSON.parse(options.body || "{}");
    window.__relaySendBodies.push(body);
    if (window.__failRelaySend) return { ok: false, status: 500, json: async () => ({ error: { code: "IO_ERROR", message: "relay send failed" } }) };
    const id = "88".repeat(16);
    const record = {
      message_id: id, direction: "outgoing", relay_kind: body.relay_kind, text: body.text,
      state: window.__relaySendState, confirmation: "none", executable: false, failed_reason: null,
      created_ms: Date.now(), updated_ms: Date.now(), expires_at_ms: Date.now() + 300000,
      peer_domain: body.target_domain, peer_peer: body.target_peer, forceExpired: false,
    };
    window.__relayRecords.unshift(record);
    return { ok: true, status: 200, json: async () => ({ api_version: 1, operation_id: body.operation_id, status: "applied", record: v05RelayView(record) }) };
  }
  m = key.match(/^\\/api\\/v1\\/relay\\/([0-9a-f]{32})\\/(copy|ignore)$/);
  if (method === "POST" && m) {
    const record = window.__relayRecords.find(r => r.message_id === m[1]);
    if (!record) return { ok: false, status: 404, json: async () => ({ error: { code: "RELAY_NOT_FOUND", message: "missing" } }) };
    const view = v05RelayView(record);
    if (m[2] === "copy" && (!view.requires_explicit_action || view.expired)) return { ok: false, status: 409, json: async () => ({ error: { code: "RELAY_STATE_CONFLICT", message: "not pending" } }) };
    record.state = m[2] === "copy" ? "copied" : "ignored";
    record.confirmation = m[2] === "copy" ? "copied" : "ignored";
    record.updated_ms = Date.now();
    return { ok: true, status: 200, json: async () => ({ api_version: 1, message_id: record.message_id, state: record.state }) };
  }
  if (method === "GET" && key === "/api/v1/relay/settings") {
    return { ok: true, status: 200, json: async () => v05RelaySettingsView() };
  }
  if (method === "POST" && key === "/api/v1/relay/settings") {
    const body = JSON.parse(options.body || "{}");
    v05RelaySettings = { mode: body.mode, authorized_endpoints: body.authorized_endpoints || [], expires_at_ms: body.expires_at_ms === undefined ? null : body.expires_at_ms };
    v05RelaySettingsEffective = v05RelaySettings.mode === "auto" && v05RelaySettings.authorized_endpoints.length ? "auto" : v05RelaySettings.mode;
    v05RelayRevision += 1;
    return { ok: true, status: 200, json: async () => ({ api_version: 1, revision: v05RelayRevision, settings: v05RelaySettings, effective_mode: v05RelaySettingsEffective }) };
  }
  if (method === "POST" && key === "/api/v1/relay/clear") {
    const cleared = window.__relayRecords.length;
    window.__relayRecords = [];
    return { ok: true, status: 200, json: async () => ({ api_version: 1, cleared }) };
  }
  if (method === "GET" && key === "/api/v1/files") {
    return { ok: true, status: 200, json: async () => ({ api_version: 1, items: v05.files, capabilities: { pause: true, resume: true } }) };
  }
  if (method === "GET" && key === "/api/v1/files/events") {
    return { ok: true, status: 200, json: async () => ({ api_version: 1, source: "files.sqlite", events: [] }) };
  }
  if (Object.prototype.hasOwnProperty.call(origResponses, key)) return { ok: true, status: 200, json: async () => origResponses[key] };
  throw new Error("unexpected fetch " + method + " " + key);
};
`;
  const page = readAsset("index")
    .replace('<link rel="stylesheet" href="/style.css">', () => "<style>" + readAsset("style") + "</style>")
    .replace('<script src="/app.js"></script>', () => "<script>" + setup + "\n" + readAsset("app") + "</script>");
  const dir = mkdtempSync(resolve("target/v05-"));
  const path = dir + "/fixture.html";
  writeFileSync(path, page);
  return { path, dir };
}
