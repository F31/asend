import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { readUiAsset } from "../../../ui/loader.mjs";

export function buildV04Page(options = {}) {
  const root = "crates/asend-desktop/";
  const assetRoot = options.assetRoot || null;
  const read = file => readFileSync(root + file, "utf8");
  const assetNames = { index: "index.html", style: "style.css", app: "app.js" };
  const readAsset = kind => assetRoot
    ? readFileSync(assetRoot + assetNames[kind], "utf8")
    : readUiAsset(kind);
  const contract = read("tests/frontend_contract.mjs");
  const fixture = contract.slice(contract.indexOf("const prefs ="), contract.indexOf("\n};", contract.indexOf("const responses =")) + 3);
  const hex = (byte) => byte.repeat(16);
  const subject = (d, p, name, seed) => ({
    domain_id: (d + "0".repeat(1)).slice(0, 2).repeat(16).slice(0, 32),
    peer_id: (p + "0".repeat(1)).slice(0, 2).repeat(16).slice(0, 32),
    display_name: name,
    name_trusted: false,
    avatar: { kind: "generated", initials: name || p, seed: seed || p },
  });
  const local = { domain_id: "11".repeat(16), peer_id: "12".repeat(16) };
  const contactLin = subject("21", "22", "林知夏", "lin");
  const contactZhou = subject("23", "24", "周予安", "zhou");
  const contactChen = subject("25", "26", "陈默", "chen");
  const contactGu = subject("27", "28", "顾言", "gu");
  const contactXu = subject("29", "2a", "许一帆", "xu");
  const contactHe = subject("2b", "2c", "何青", "he");
  const contactYue = subject("2d", "2e", "乐阳", "yue");
  const contactZhang = subject("2f", "30", "张可", "zhang");
  const contactUnnamed = subject("33", "34", null, "nn");
  const device = {
    domain_id: "31".repeat(16), peer_id: "32".repeat(16), display_name: null, name_trusted: false,
    avatar: { kind: "generated", initials: "32", seed: "32" },
    endpoints: [{ endpoint_id: "a1".repeat(16), state: "Active", expired: false }],
  };
  const withEndpoint = (person, endpointByte) => ({
    ...person,
    endpoints: [{ endpoint_id: (endpointByte + "0".repeat(1)).slice(0, 2).repeat(16).slice(0, 32), state: "Active", expired: false }],
  });
  const membersG = [
    { domain_id: contactGu.domain_id, peer_id: contactGu.peer_id, endpoint_id: "51".repeat(16), revoked: false, rule: { permission: "allow", scope: "all", expires_at_ms: null }, effective: { effective: "allow", reason: "explicit", expired: false } },
    { domain_id: contactLin.domain_id, peer_id: contactLin.peer_id, endpoint_id: "52".repeat(16), revoked: false, rule: { permission: "inherit", scope: "all", expires_at_ms: null }, effective: { effective: "inherit", reason: "no_rule", expired: false } },
    { domain_id: contactChen.domain_id, peer_id: contactChen.peer_id, endpoint_id: "53".repeat(16), revoked: false, rule: { permission: "deny", scope: "all", expires_at_ms: null }, effective: { effective: "deny", reason: "explicit", expired: false } },
    { domain_id: contactZhou.domain_id, peer_id: contactZhou.peer_id, endpoint_id: "54".repeat(16), revoked: true, rule: { permission: "allow", scope: "all", expires_at_ms: null }, effective: { effective: "deny", reason: "member_revoked", expired: false } },
    { domain_id: contactXu.domain_id, peer_id: contactXu.peer_id, endpoint_id: "55".repeat(16), revoked: false, rule: { permission: "allow", scope: "files", expires_at_ms: 1 }, effective: { effective: "inherit", reason: "expired", expired: true } },
    { domain_id: contactHe.domain_id, peer_id: contactHe.peer_id, endpoint_id: "56".repeat(16), revoked: false, rule: { permission: "allow", scope: "messages", expires_at_ms: null }, effective: { effective: "allow", reason: "explicit", expired: false } },
  ];
  const membersG2 = [
    { domain_id: contactYue.domain_id, peer_id: contactYue.peer_id, endpoint_id: "61".repeat(16), revoked: false, rule: { permission: "inherit", scope: "all", expires_at_ms: null }, effective: { effective: "inherit", reason: "no_rule", expired: false } },
    { domain_id: contactZhang.domain_id, peer_id: contactZhang.peer_id, endpoint_id: "62".repeat(16), revoked: false, rule: { permission: "allow", scope: "all", expires_at_ms: null }, effective: { effective: "allow", reason: "explicit", expired: false } },
  ];
  const membersGno = [
    { domain_id: contactYue.domain_id, peer_id: contactYue.peer_id, endpoint_id: "63".repeat(16), revoked: false, rule: { permission: "inherit", scope: "all", expires_at_ms: null }, effective: { effective: "inherit", reason: "no_rule", expired: false } },
  ];
  const cids = {
    G: "a1".repeat(16), G2: "a2".repeat(16), Gno: "a3".repeat(16), Gnop: "a4".repeat(16), Gfail: "a5".repeat(16),
    D: "b1".repeat(16), Dnop: "b2".repeat(16), DEV: "d1".repeat(16),
  };
  const transfers = { t1: "e1".repeat(16), t2: "e2".repeat(16), td: "e3".repeat(16) };
  const now = Date.now();
  const lastMessage = (cidByte, direction, preview, created) => ({
    message_id: (cidByte + "f").slice(0, 2).repeat(16).slice(0, 32), content_type: "text/plain", direction,
    preview, delivery: 2, created_ms: created || now - 60000,
  });
  const conv = (cid, kind, title, participants, preview, extra = {}) => ({
    conversation_id: cid, kind, title, name_trusted: false, participants,
    message_count: 2, unread_count: 0, last_created_ms: now - 60000,
    last_message: lastMessage(cid.slice(0, 2), "incoming", preview), ...extra,
  });
  const conversations = [
    conv(cids.G, "group", "山野计划 · 创作组", [local, contactGu, contactLin, contactChen, contactZhou, contactXu, contactHe], "源文件也放在这里了", { unread_count: 1 }),
    conv(cids.G2, "group", "第二群组", [local, contactYue, contactZhang], "第二群组消息"),
    conv(cids.Gno, "group", "无文件群组", [local, contactYue], "没有共享文件"),
    conv(cids.Gnop, "group", "无权限群组", [local, contactZhang], "权限未开放"),
    conv(cids.Gfail, "group", "读取失败群组", [local, contactYue], "读取失败测试"),
    conv(cids.D, "direct", null, [local, contactLin], "路线图已经整理好啦，看看？"),
    conv(cids.Dnop, "direct", null, [local, contactUnnamed], "联系人资料未开放"),
    conv(cids.DEV, "direct", null, [local, device], "设备状态与投送"),
  ];
  const details = {
    [cids.G]: {
      api_version: 1, conversation_id: cids.G, kind: "group",
      participants: [local, withEndpoint(contactGu, "51"), withEndpoint(contactLin, "52"), withEndpoint(contactChen, "53"), withEndpoint(contactZhou, "54"), withEndpoint(contactXu, "55"), withEndpoint(contactHe, "56")],
      capabilities: { conversation_history: true, group_members: true, conversation_notices: true, conversation_files: true, contact_profiles: true },
      files: { state: "available", items: [
        { transfer_id: transfers.t1, state: "ARMED", epoch: 2, file_count: 1, total_bytes: 253952, saved_evidence: false, checkpoint_present: true },
        { transfer_id: transfers.t2, state: "SAVED", epoch: 3, file_count: 2, total_bytes: 3686400, saved_evidence: true, checkpoint_present: true },
      ] },
    },
    [cids.G2]: {
      api_version: 1, conversation_id: cids.G2, kind: "group",
      participants: [local, withEndpoint(contactYue, "61"), withEndpoint(contactZhang, "62")],
      capabilities: { conversation_history: true, group_members: true, conversation_notices: true, conversation_files: true, contact_profiles: true },
      files: { state: "available", items: [] },
    },
    [cids.Gno]: {
      api_version: 1, conversation_id: cids.Gno, kind: "group",
      participants: [local, withEndpoint(contactYue, "63")],
      capabilities: { conversation_history: true, group_members: true, conversation_notices: true, conversation_files: true, contact_profiles: true },
      files: { state: "available", items: [] },
    },
    [cids.Gnop]: {
      api_version: 1, conversation_id: cids.Gnop, kind: "group",
      participants: [local, contactZhang],
      capabilities: { conversation_history: true, group_members: false, conversation_notices: false, conversation_files: false, contact_profiles: false },
      files: { state: "unavailable", items: [] },
    },
    [cids.Gfail]: {
      api_version: 1, conversation_id: cids.Gfail, kind: "group",
      participants: [local, withEndpoint(contactYue, "64")],
      capabilities: { conversation_history: true, group_members: true, conversation_notices: true, conversation_files: true, contact_profiles: true },
      files: { state: "available", items: [] },
    },
    [cids.D]: {
      api_version: 1, conversation_id: cids.D, kind: "direct",
      participants: [local, contactLin],
      capabilities: { conversation_history: true, group_members: false, conversation_notices: false, conversation_files: true, contact_profiles: true },
      files: { state: "available", items: [{ transfer_id: transfers.td, state: "ARMED", epoch: 1, file_count: 1, total_bytes: 2048, saved_evidence: false, checkpoint_present: true }] },
    },
    [cids.Dnop]: {
      api_version: 1, conversation_id: cids.Dnop, kind: "direct",
      participants: [local, contactUnnamed],
      capabilities: { conversation_history: true, group_members: false, conversation_notices: false, conversation_files: false, contact_profiles: false },
      files: { state: "unavailable", items: [] },
    },
    [cids.DEV]: {
      api_version: 1, conversation_id: cids.DEV, kind: "direct",
      participants: [local, device],
      capabilities: { conversation_history: true, group_members: false, conversation_notices: false, conversation_files: false, contact_profiles: false },
      files: { state: "available", items: [] },
    },
  };
  const notices = [
    { notice_id: "group-main", version: 2, body: "本周六 07:30，南门集合。请携带相机和保暖衣物，返程前确认素材已备份。", updated_ms: now - 300000, acknowledged_version: null, conversation_id: cids.G },
  ];
  const groups = {
    [cids.G]: { conversation_id: cids.G, epoch: 1, version: 2, members: membersG },
    [cids.G2]: { conversation_id: cids.G2, epoch: 1, version: 0, members: membersG2 },
    [cids.Gno]: { conversation_id: cids.Gno, epoch: 1, version: 0, members: membersGno },
    [cids.Gfail]: { conversation_id: cids.Gfail, epoch: 1, version: 0, members: membersGno.map(m => ({ ...m, endpoint_id: "64".repeat(16) })) },
  };
  const files = [
    { transfer_id: transfers.t1, local_domain: local.domain_id, local_peer: local.peer_id, origin_domain: contactChen.domain_id, origin_peer: contactChen.peer_id, endpoint_id: "53".repeat(16), direction: "incoming", state: "ARMED", epoch: 2, file_count: 1, total_bytes: 253952, final_digest_present: false, saved_evidence: false, checkpoint_present: true, conversation_id: cids.G },
    { transfer_id: transfers.t2, local_domain: local.domain_id, local_peer: local.peer_id, origin_domain: local.domain_id, origin_peer: local.peer_id, endpoint_id: "51".repeat(16), direction: "outgoing", state: "SAVED", epoch: 3, file_count: 2, total_bytes: 3686400, final_digest_present: true, saved_evidence: true, checkpoint_present: true, conversation_id: cids.G },
    { transfer_id: transfers.td, local_domain: local.domain_id, local_peer: local.peer_id, origin_domain: contactLin.domain_id, origin_peer: contactLin.peer_id, endpoint_id: "57".repeat(16), direction: "incoming", state: "ARMED", epoch: 1, file_count: 1, total_bytes: 2048, final_digest_present: false, saved_evidence: false, checkpoint_present: true, conversation_id: cids.D },
  ];
  const histories = {
    [`/api/v1/conversations/${cids.G}/messages?limit=100`]: {
      api_version: 1, conversation_id: cids.G, has_more: false, next: null,
      messages: [
        { message_id: "01".repeat(16), direction: "incoming", counterparty: { domain_id: contactLin.domain_id, peer_id: contactLin.peer_id }, kind: 1, content_type: "text/plain", text: "这次的主视觉定稿了，大家看看～", resource_transfer_id: null, created_ms: now - 3600000, ttl_seconds: 3600, delivery: 2, unread: false, deliveries: [{ endpoint_id: "52".repeat(16), state: "DELIVERED", result: 2 }] },
        { message_id: "02".repeat(16), direction: "outgoing", counterparty: { domain_id: contactLin.domain_id, peer_id: contactLin.peer_id }, kind: 1, content_type: "text/plain", text: "很喜欢这版的色调，封面就用它吧！", resource_transfer_id: null, created_ms: now - 3500000, ttl_seconds: 3600, delivery: 3, unread: false, deliveries: [{ endpoint_id: "52".repeat(16), state: "DELIVERED", result: 2 }] },
        { message_id: "03".repeat(16), direction: "incoming", counterparty: { domain_id: contactChen.domain_id, peer_id: contactChen.peer_id }, kind: 1, content_type: "application/vnd.asend.resource", text: null, resource_transfer_id: transfers.t1, created_ms: now - 3400000, ttl_seconds: 3600, delivery: 3, unread: true, deliveries: [{ endpoint_id: "53".repeat(16), state: "DELIVERED", result: 2 }] },
      ],
    },
    [`/api/v1/conversations/${cids.D}/messages?limit=100`]: {
      api_version: 1, conversation_id: cids.D, has_more: false, next: null,
      messages: [
        { message_id: "11".repeat(16), direction: "incoming", counterparty: { domain_id: contactLin.domain_id, peer_id: contactLin.peer_id }, kind: 1, content_type: "text/plain", text: "路线图已经整理好啦，看看？", resource_transfer_id: null, created_ms: now - 3600000, ttl_seconds: 3600, delivery: 2, unread: false, deliveries: [{ endpoint_id: "57".repeat(16), state: "DELIVERED", result: 2 }] },
      ],
    },
  };
  const data = { local, contacts: { contactLin, contactUnnamed }, device, cids, transfers, conversations, details, notices, groups, files, histories, parties: { contactGu, contactLin, contactChen, contactZhou, contactXu, contactHe, contactYue, contactZhang, contactUnnamed } };
  const setup = fixture + `
const v04 = ${JSON.stringify(data)};
const v04Notices = v04.notices;
const v04Groups = v04.groups;
const v04Contacts = [];
function rememberContact(c) { if (c && c.domain_id && c.peer_id) v04Contacts.push(c); }
Object.values(v04.parties).forEach(rememberContact);
const v04Files = v04.files;
const v04Conversations = v04.conversations;
const v04Cids = v04.cids;
const v04Transfers = v04.transfers;
responses["/api/v1/inbox?filter=all"].conversations = v04Conversations;
responses["/api/v1/inbox?filter=all"].counts = { conversations: v04Conversations.length, total_messages: 10, unread_messages: 1 };
responses["/api/v1/inbox?filter=all"].drafts = [];
responses["/api/v1/directory"].devices = [{ domain_id: v04.device.domain_id, peer_id: v04.device.peer_id, endpoint_id: v04.device.endpoints[0].endpoint_id, state: "Active", expired: false, name: null, name_trusted: false }];
responses["/api/v1/files"].items = v04Files;
responses["/api/v1/files"].capabilities = { pause: true, resume: true };
const origResponses = responses;
const extra = Object.assign({}, v04.histories);
window.__calls = [];
window.__v04 = { cids: v04.cids, transfers: v04.transfers, members: v04.groups[v04.cids.G].members.map(m => ({domain_id:m.domain_id, peer_id:m.peer_id, revoked:m.revoked, effective:m.effective.effective, reason:m.effective.reason})) };
window.__holdDetail = {};
window.__detailResolvers = {};
window.__failDetail = {};
window.__failDetail[v04Cids.Gfail] = true;
window.__failGroupTitle = false;
window.__titleOperations = {};
window.__failAck = false;
window.__ackConflictOnce = false;
window.__membersConflictOnce = false;
function noticeView(n) {
  const version = Number(n.version);
  const ack = n.acknowledged_version === null || n.acknowledged_version === undefined ? null : Number(n.acknowledged_version);
  return Object.assign({}, n, { version, acknowledged_version: ack, needs_acknowledgement: ack !== version });
}
function noticeList() {
  return v04Notices.map(noticeView).sort((a, b) => a.notice_id.localeCompare(b.notice_id));
}
function pendingCount() { return noticeList().filter(n => n.needs_acknowledgement).length; }
function syncContact(domainId, peerId, displayName) {
  v04Contacts.forEach(c => { if (c.domain_id === domainId && c.peer_id === peerId) { c.display_name = displayName; } });
  const visit = list => (list || []).forEach(p => {
    if (p && p.domain_id === domainId && p.peer_id === peerId) { p.display_name = displayName; if (displayName) { p.avatar = Object.assign({}, p.avatar, { initials: displayName }); } }
  });
  v04Conversations.forEach(c => visit(c.participants));
  Object.values(v04.details).forEach(d => visit(d.participants));
}
function detailFor(cid) {
  const base = v04.details[cid];
  if (!base) return null;
  const detail = JSON.parse(JSON.stringify(base));
  const conv = v04Conversations.find(c => c.conversation_id === cid);
  if (conv) {
    detail.conversation = {
      api_version: 1, conversation_id: cid, kind: conv.kind, title: conv.title,
      name_trusted: false, participants: conv.participants || [],
      message_count: conv.message_count, unread_count: conv.unread_count,
      last_created_ms: conv.last_created_ms, last_message: conv.last_message || null,
    };
    if (detail.kind === "group" && detail.capabilities && detail.capabilities.group_members !== false) {
      detail.capabilities.group_title = true;
    }
  }
  if (v04Groups[cid]) {
    detail.members = v04Groups[cid].members.map(m => ({
      domain_id: m.domain_id, peer_id: m.peer_id, endpoint_id: m.endpoint_id, revoked: m.revoked,
      effective: m.effective.effective, reason: m.effective.reason, expired: m.effective.expired,
    }));
  } else {
    detail.members = [];
  }
  detail.notices = noticeList().filter(n => n.conversation_id === cid);
  return detail;
}
function memberUpdate(body) {
  const group = v04Groups[body.conversation_id];
  if (!group) return { ok: false, status: 404, payload: { error: { code: "GROUP_NOT_FOUND", message: "group not found" } } };
  if (window.__membersConflictOnce) {
    window.__membersConflictOnce = false;
    group.version += 1;
    return { ok: false, status: 409, payload: { error: { code: "VERSION_CONFLICT", message: "version changed" } } };
  }
  if (Number(body.base_version) !== Number(group.version)) return { ok: false, status: 409, payload: { error: { code: "VERSION_CONFLICT", message: "version conflict" } } };
  const member = group.members.find(m => m.domain_id === body.member_domain && m.peer_id === body.member_peer);
  if (!member) return { ok: false, status: 404, payload: { error: { code: "MEMBER_NOT_FOUND", message: "member not found" } } };
  if (member.revoked) return { ok: false, status: 409, payload: { error: { code: "MEMBER_REVOKED", message: "member revoked" } } };
  const permission = body.permission;
  const scope = body.scope;
  const expires = body.expires_at_ms === null || body.expires_at_ms === undefined ? null : Number(body.expires_at_ms);
  member.rule = { permission, scope, expires_at_ms: expires };
  if (permission === "inherit") member.effective = { effective: "inherit", reason: "no_rule", expired: false };
  else if (expires !== null && expires < Date.now()) member.effective = { effective: "inherit", reason: "expired", expired: true };
  else member.effective = { effective: permission, reason: "explicit", expired: false };
  group.version += 1;
  return { ok: true, status: 200, payload: { api_version: 1, operation_id: body.operation_id, status: "applied", kind: "permission", conversation_id: body.conversation_id, member: { domain_id: member.domain_id, peer_id: member.peer_id, revoked: member.revoked, rule: member.rule, effective: member.effective }, version: group.version } };
}
window.fetch = async function (url, options = {}) {
  const method = (options.method || "GET").toUpperCase();
  const key = typeof url === "string" ? url : (url && url.url) || String(url);
  window.__calls.push({ method, url: key, body: options.body || null });
  if (method === "GET" && key.startsWith("/api/v1/inbox?filter=")) {
    const filter = new URLSearchParams(key.split("?")[1] || "").get("filter") || "all";
    let list = v04Conversations;
    if (filter === "devices") list = v04Conversations.filter(c => c.kind === "direct");
    if (filter === "unread") list = v04Conversations.filter(c => c.unread_count > 0);
    return { ok: true, status: 200, json: async () => ({ api_version: 1, filters: { available: ["all", "unread", "devices"], unavailable: ["contacts", "groups", "assistant"] }, counts: { conversations: list.length, total_messages: 10, unread_messages: list.filter(c => c.unread_count > 0).length }, conversations: list, has_more: false, next_cursor: null, drafts: [], draft_source: "messages.db" }) };
  }
  let m = key.match(/^\\/api\\/v1\\/conversations\\/([0-9a-f]{32})$/);
  if (method === "GET" && m) {
    const cid = m[1];
    if (window.__failDetail[cid]) return { ok: false, status: 500, json: async () => ({ error: { code: "IO_ERROR", message: "detail failed" } }) };
    if (window.__holdDetail[cid]) {
      await new Promise(resolve => {
        window.__detailResolvers[cid] = window.__detailResolvers[cid] || [];
        window.__detailResolvers[cid].push(resolve);
      });
    }
    const detail = detailFor(cid);
    if (!detail) return { ok: false, status: 404, json: async () => ({ error: { code: "CONVERSATION_NOT_FOUND", message: "not found" } }) };
    return { ok: true, status: 200, json: async () => detail };
  }
  m = key.match(/^\\/api\\/v1\\/conversations\\/([0-9a-f]{32})\\/messages\\?/);
  if (method === "GET" && m) {
    const path = "/api/v1/conversations/" + m[1] + "/messages?limit=100";
    return { ok: true, status: 200, json: async () => v04.histories[path] || { api_version: 1, conversation_id: m[1], has_more: false, next: null, messages: [] } };
  }
  if (method === "PUT" && /^\\/api\\/v1\\/conversations\\/[0-9a-f]{32}\\/draft$/.test(key)) {
    const body = JSON.parse(options.body || "{}");
    const cid = key.split("/")[4];
    return { ok: true, status: 200, json: async () => ({ api_version: 1, conversation_id: cid, status: "saved", draft: body.text ? { draft_id: "draft-" + cid, conversation_id: cid, text: body.text, updated_ms: Date.now() } : null }) };
  }
  if (method === "PUT" && /^\\/api\\/v1\\/conversations\\/[0-9a-f]{32}\\/title$/.test(key)) {
    const body = JSON.parse(options.body || "{}");
    const cid = key.split("/")[4];
    const conv = v04Conversations.find(c => c.conversation_id === cid);
    if (!conv) return { ok: false, status: 404, json: async () => ({ error: { code: "CONVERSATION_NOT_FOUND", message: "conversation not found" } }) };
    if (conv.kind !== "group") return { ok: false, status: 400, json: async () => ({ error: { code: "INVALID_GROUP_TITLE", message: "only group conversations have a local title" } }) };
    const title = String(body.title || "").trim();
    if (!title || Array.from(title).length > 64) return { ok: false, status: 400, json: async () => ({ error: { code: "INVALID_GROUP_TITLE", message: "title must be 1..=64 characters" } }) };
    if (window.__failGroupTitle) return { ok: false, status: 500, json: async () => ({ error: { code: "IO_ERROR", message: "title save failed" } }) };
    const operationId = String(body.operation_id || "");
    const existing = window.__titleOperations[operationId];
    if (existing) {
      if (existing.cid !== cid || existing.title !== title) return { ok: false, status: 409, json: async () => ({ error: { code: "OPERATION_CONFLICT", message: "operation conflict" } }) };
      return { ok: true, status: 200, json: async () => ({ api_version: 1, operation_id: operationId, status: "applied", kind: "title", conversation_id: cid, title: existing.title }) };
    }
    window.__titleOperations[operationId] = { cid, title };
    conv.title = title;
    conv.name_trusted = false;
    return { ok: true, status: 200, json: async () => ({ api_version: 1, operation_id: operationId, status: "applied", kind: "title", conversation_id: cid, title }) };
  }
  if (method === "PUT" && /^\\/api\\/v1\\/contacts\\/[0-9a-f]{32}\\/[0-9a-f]{32}$/.test(key)) {
    const body = JSON.parse(options.body || "{}");
    const parts = key.split("/");
    const domainId = parts[4], peerId = parts[5];
    syncContact(domainId, peerId, body.display_name || null);
    const found = v04Contacts.find(c => c.domain_id === domainId && c.peer_id === peerId) || {};
    return { ok: true, status: 200, json: async () => ({ api_version: 1, status: "saved", contact: { domain_id: domainId, peer_id: peerId, display_name: body.display_name || null, name_trusted: false, avatar: found.avatar || { kind: "generated", initials: body.display_name || peerId.slice(0, 2), seed: peerId } } }) };
  }
  if (method === "GET" && key === "/api/v1/notices") {
    return { ok: true, status: 200, json: async () => ({ api_version: 1, notices: noticeList(), pending_acknowledgement: pendingCount() }) };
  }
  if (method === "POST" && key === "/api/v1/notices") {
    const body = JSON.parse(options.body || "{}");
    let notice = v04Notices.find(n => n.notice_id === body.notice_id);
    if (notice) {
      if (Number(body.base_version) !== Number(notice.version)) return { ok: false, status: 409, json: async () => ({ error: { code: "VERSION_CONFLICT", message: "version conflict" } }) };
      notice.version = Number(notice.version) + 1;
      notice.body = body.body;
      if (body.conversation_id) notice.conversation_id = body.conversation_id;
      notice.acknowledged_version = null;
      notice.updated_ms = Date.now();
    } else {
      notice = { notice_id: body.notice_id, version: 1, body: body.body, conversation_id: body.conversation_id || null, acknowledged_version: null, updated_ms: Date.now() };
      v04Notices.push(notice);
    }
    return { ok: true, status: 200, json: async () => ({ api_version: 1, operation_id: body.operation_id, status: "applied", kind: "publish", notice_id: notice.notice_id, version: notice.version }) };
  }
  m = key.match(/^\\/api\\/v1\\/notices\\/([^/]+)\\/ack$/);
  if (method === "POST" && m) {
    const noticeId = decodeURIComponent(m[1]);
    const body = JSON.parse(options.body || "{}");
    if (window.__failAck) return { ok: false, status: 500, json: async () => ({ error: { code: "IO_ERROR", message: "ack failed" } }) };
    const notice = v04Notices.find(n => n.notice_id === noticeId);
    if (!notice) return { ok: false, status: 404, json: async () => ({ error: { code: "NOTICE_NOT_FOUND", message: "not found" } }) };
    if (window.__ackConflictOnce) {
      window.__ackConflictOnce = false;
      notice.version = Number(notice.version) + 1;
      notice.body = "更正：集合时间改为 08:00，其他安排不变。";
      notice.acknowledged_version = null;
      notice.updated_ms = Date.now();
      return { ok: false, status: 409, json: async () => ({ error: { code: "VERSION_CONFLICT", message: "notice version changed" } }) };
    }
    if (Number(body.version) !== Number(notice.version)) return { ok: false, status: 409, json: async () => ({ error: { code: "VERSION_CONFLICT", message: "notice version mismatch" } }) };
    notice.acknowledged_version = Number(body.version);
    return { ok: true, status: 200, json: async () => ({ api_version: 1, operation_id: body.operation_id, status: "applied", kind: "ack", notice_id: noticeId, version: notice.version, acknowledged_version: notice.acknowledged_version }) };
  }
  if (method === "GET" && key === "/api/v1/members") {
    return { ok: true, status: 200, json: async () => ({ api_version: 1, generated_ms: Date.now(), groups: Object.values(v04Groups).map(g => JSON.parse(JSON.stringify(g))), capabilities: { set_permission: true } }) };
  }
  if (method === "PUT" && key === "/api/v1/members") {
    const body = JSON.parse(options.body || "{}");
    const result = memberUpdate(body);
    return { ok: result.ok, status: result.status, json: async () => result.payload };
  }
  if (method === "GET" && key === "/api/v1/files") {
    return { ok: true, status: 200, json: async () => ({ api_version: 1, items: v04Files, capabilities: { pause: true, resume: true } }) };
  }
  if (method === "GET" && key === "/api/v1/files/events") {
    return { ok: true, status: 200, json: async () => ({ api_version: 1, source: "files.sqlite", events: [] }) };
  }
  if (Object.prototype.hasOwnProperty.call(extra, key)) return { ok: true, status: 200, json: async () => extra[key] };
  if (Object.prototype.hasOwnProperty.call(origResponses, key)) return { ok: true, status: 200, json: async () => origResponses[key] };
  if (method === "GET" && key.startsWith("/api/v1/notices/operations/")) {
    return { ok: true, status: 200, json: async () => ({ api_version: 1, status: "unknown" }) };
  }
  throw new Error("unexpected fetch " + method + " " + key);
};
`;
  const page = readAsset("index")
    .replace('<link rel="stylesheet" href="/style.css">', () => "<style>" + readAsset("style") + "</style>")
    .replace('<script src="/app.js"></script>', () => "<script>" + setup + "\n" + readAsset("app") + "</script>");
  const dir = mkdtempSync(resolve("target/v04-"));
  const path = dir + "/fixture.html";
  writeFileSync(path, page);
  return { path, dir };
}
