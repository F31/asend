import fs from "node:fs";
import vm from "node:vm";
import assert from "node:assert/strict";
import { readUiAsset } from "../../../ui/loader.mjs";

class Element {
  constructor(id = "") {
    this.id = id;
    this.tagName = id.toUpperCase();
    this.className = "";
    this.textContent = "";
    this.value = "";
    this.checked = false;
    this.disabled = false;
    this.type = "";
    this.children = [];
    this.listeners = {};
    this.hidden = false;
    this.parentNode = null;
    this.style = {};
    this.attrs = {};
    this.open = false;
    this.classList = { add() {}, remove() {} };
  }
  append(...nodes) { this.children.push(...nodes); }
  appendChild(node) { node.parentNode = this; this.children.push(node); return node; }
  removeChild(node) { this.children = this.children.filter((item) => item !== node); node.parentNode = null; }
  remove() { if (this.parentNode) this.parentNode.removeChild(this); }
  setAttribute(name, value) { this.attrs[name] = String(value); if (name === "class") this.className = String(value); }
  getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; }
  removeAttribute(name) { delete this.attrs[name]; }
  showModal() { this.open = true; }
  close() { this.open = false; }
  focus() { document.activeElement = this; }
  blur() { if (document.activeElement === this) document.activeElement = null; }
  select() {}
  replaceChildren() { this.children = []; }
  addEventListener(type, fn) {
    this.listeners[type] = this.listeners[type] || [];
    this.listeners[type].push(fn);
  }
  async click() {
    for (const fn of this.listeners.click || []) {
      await fn({ target: this });
    }
  }
}

const ids = [
  "assistant", "assistant-audience", "assistant-base-version", "assistant-draft-id",
  "assistant-generate", "assistant-kind", "assistant-notice-id", "assistant-sources",
  "assistant-status", "counts", "deliveries", "devices", "directory", "files",
  "files-message", "inbox", "inbox-all", "inbox-drafts", "inbox-status",
  "inbox-unread", "inbox-load-more", "inbox-load-more-status", "inbox-search-scope", "member-status", "members", "notice-body", "notice-id", "notice-conversation",
  "file-send-path", "file-send-addr", "file-send-data-addr", "file-send-button", "file-send-status", "files-events",
  "notice-status", "notice-use-conversation", "notices", "pref-badge", "pref-dnd", "pref-notifications",
  "pref-preview", "pref-sound", "pref-suppress", "pref-taskbar", "pref-volume",
  "pref-volume-value", "prefs-status", "projections", "publish-notice", "refresh",
  "runtime-info", "runtime-message", "save-prefs", "status", "updated",
  "member-conversation", "member-domain", "member-peer", "member-permission",
  "member-scope", "member-expires", "member-base-version", "member-save",
  "runtime-listen", "runtime-discover", "runtime-domain", "runtime-peer", "runtime-start",
  "runtime-stop", "runtime-trust-domain", "runtime-trust-peer",
  "runtime-trust-endpoint", "runtime-trust", "runtime-revoke-endpoint",
  "runtime-revoke", "connect-code", "connect-domain", "connect-peer",
  "connect-preview", "connect-invite", "connect-status", "connect-result",
  "connect-mode", "connect-addr", "connect-local-domain", "connect-local-peer",
  "connect-start", "connect-session-status", "connect-remote-code",
  "connect-confirm", "connect-cancel", "nearby-scan", "nearby-status", "nearby-list",
  "list-column", "page-title", "page-subtitle", "nav-messages", "nav-directory",
  "nav-devices", "nav-files", "nav-notifications", "nav-settings", "nav-profile",
  "page-messages", "page-directory", "page-devices", "page-files",
  "page-notifications", "page-settings", "page-profile",
  "devices-quick-send", "devices-quick-connect", "send-title", "connect-title",
  "load-older", "send-local-domain", "send-local-peer", "send-addr", "send-target-domain",
  "send-target-peer", "send-target-endpoint", "send-delivery", "send-text",
  "send-button", "send-status", "group-conversation-id", "group-member-key",
  "send-group-button", "group-status", "group-members", "relay-kind", "relay-send", "relay-status",
  "relay-list", "relay-mode", "relay-authorized", "relay-expires", "flows",
  "relay-settings-save", "relay-clear", "relay-settings-status",
];
const elements = new Map(ids.map((id) => [id, new Element(id)]));
elements.get("pref-volume").value = "32";
elements.get("assistant-kind").value = "summary";
elements.get("member-permission").value = "inherit";
elements.get("member-scope").value = "all";
elements.get("runtime-listen").value = "127.0.0.1:0";

const calls = [];
const prefs = {
  alerts: {
    notifications_enabled: true, sound_enabled: true, show_preview: true,
    suppress_multi_device: true, do_not_disturb: false, taskbar_flash: false,
    badge_enabled: true,
  },
  audio: { volume: 32, tones: {} },
};
const responses = {
  "/api/v1/snapshot?limit=100": {
    api_version: 1, read_only: true,
    counts: { messages: 1, deliveries: 2, receipt_evidence: 0 },
    deliveries: [{ message: "aa".repeat(16), state: "Queued", result: null, endpoint: "ee".repeat(32), target_domain: "dd".repeat(16), target_peer: "pp".repeat(16) }],
  },
  "/api/v1/preferences": { api_version: 1, revision: 0, preferences: prefs },
  "/api/v1/notices": { api_version: 1, notices: [], pending_acknowledgement: 0 },
  "/api/v1/inbox?filter=all": { api_version: 1, counts: { conversations: 0, total_messages: 0, unread_messages: 0 }, conversations: [], drafts: [] },
  "/api/v1/inbox?filter=unread": { api_version: 1, counts: { conversations: 0, total_messages: 0, unread_messages: 0 }, conversations: [], drafts: [] },
  "/api/v1/assistant": { api_version: 1, provider_state: "local", drafts: [], hidden_drafts: 0 },
  "/api/v1/members": { api_version: 1, groups: [] },
  "/api/v1/files": { api_version: 1, items: [], capabilities: { pause: true, resume: true, resume_send: true } },
  "/api/v1/devices": {
    relay: { state: "unavailable", reason_code: "NOT_IMPLEMENTED", missing: ["relay_store"] },
    sync: { state: "unavailable", reason_code: "NOT_IMPLEMENTED", missing: ["sync_preferences"] },
  },
  "/api/v1/directory": { devices: [], revoked_endpoints: [], sections: {} },
  "/api/v1/hosting": { api_version: 1, available: false, state: "unavailable", reason_code: "HOSTING_NOT_CONFIGURED", missing: ["HOSTING_NOT_CONFIGURED"], promised_auto_takeover: false, checked_at_ms: 1, checks: {}, items: [] },
  "/api/v1/recovery": { state: "unavailable", reason_code: "NOT_IMPLEMENTED", missing: ["governance_replica"] },
  "/api/v1/messages/send": {
    api_version: 1, status: "applied", message_id: "ab".repeat(16),
    conversation_id: "ce".repeat(16), state: "Delivered", result: 2,
    endpoint_id: "ef".repeat(32),
  },
  "/api/v1/group/send": {
    api_version: 1, operation_id: "op-uuid", status: "applied",
    message_id: "66".repeat(16), conversation_id: "55".repeat(16),
    delivered: 2, offline: 0, failed: 0,
  },
  "/api/v1/relay": {
    api_version: 1,
    records: [{
      message_id: "77".repeat(16), direction: "incoming", relay_kind: "text",
      text: "pending relay", state: "pending_confirmation", confirmation: "none",
      requires_explicit_action: true, executable: false, failed_reason: null, expired: false,
    }],
    counts: { incoming_pending: 1, total: 1 },
    rules: { auto_copy: false, auto_execute: false, auto_open_link: false },
  },
  "/api/v1/relay/settings": { api_version: 1, revision: 0, settings: { mode: "manual", authorized_endpoints: [], expires_at_ms: null }, effective_mode: "manual", auto_clipboard_listen: false },
  "/api/v1/flows": {
    api_version: 1,
    flows: {
      send: { local_verified: true, loopback_verified: true, dual_machine_verified: false, missing: ["dual_machine_platform"] },
      files: { local_verified: true, loopback_verified: false, dual_machine_verified: false, missing: ["file_data_transfer_runtime"] },
    },
    rules: { does_not_claim_dual_machine: true },
  },
  "/api/v1/runtime": {
    state: "stopped", running: false, listen_addr: null, endpoint_id: null,
    identity_present: false, bindings: { trusted: 0, revoked: 0 },
  },
  "/api/v1/nearby/scan": {
    api_version: 1, state: "ok", auto_trusted: false, requires_explicit_trust: true,
    items: [{ address: "192.168.124.18:49210", alias: "laptop", instance_id: "55".repeat(16) }],
  },
};

async function fetchMock(url, options = {}) {
  const method = options.method || "GET";
  calls.push({ url, method, headers: options.headers || {}, body: options.body || null });
  if (method === "POST" && url === "/api/v1/group/send") {
    return { ok: true, status: 200, json: async () => responses["/api/v1/group/send"] };
  }
  if (method === "POST" && url === "/api/v1/relay/77777777777777777777777777777777/copy") {
    return { ok: true, status: 200, json: async () => ({ api_version: 1, message_id: "77".repeat(16), state: "copied" }) };
  }
  if (method === "GET" && /^\/api\/v1\/conversations\/[0-9a-f]{32}$/.test(url)) {
    const cid = url.slice("/api/v1/conversations/".length);
    return { ok: true, status: 200, json: async () => responses[url] || { api_version: 1, conversation_id: cid, participants: [], members: [], notices: [], files: { state: "unavailable", items: [] }, capabilities: { conversation_files: false } } };
  }
  if (method === "POST" && url === "/api/v1/conversations") {
    const body = JSON.parse(options.body);
    return { ok: true, status: 200, json: async () => ({ api_version: 1, status: "created", conversation_id: "ce".repeat(16), kind: "direct", participants: [{ domain_id: body.local_domain, peer_id: body.local_peer }, { domain_id: body.target_domain, peer_id: body.target_peer }] }) };
  }
  if (method === "GET" && /^\/api\/v1\/conversations\/[0-9a-f]{32}\/messages\?limit=100$/.test(url)) {
    return { ok: true, status: 200, json: async () => responses[url] || { api_version: 1, messages: [], has_more: false, next: null } };
  }
  if (method === "POST" && url === "/api/v1/nearby/scan") {
    return { ok: true, status: 200, json: async () => responses["/api/v1/nearby/scan"] };
  }
  if (method === "POST" && url === "/api/v1/messages/send") {
    return { ok: true, status: 200, json: async () => responses["/api/v1/messages/send"] };
  }
  if (method === "POST" && url === "/api/v1/assistant/drafts/ad1/confirm") {
    return { ok: false, status: 409, json: async () => ({ error: { code: "SOURCE_CHANGED", message: "source version changed" } }) };
  }
  if (method === "POST" && url === "/api/v1/files/send") {
    const body = JSON.parse(options.body);
    return { ok: true, status: 200, json: async () => ({ api_version: 1, operation_id: body.operation_id, status: "applied", kind: "send", transfer_id: "dd".repeat(16), conversation_id: body.conversation_id, state: "SAVED", final_digest: "ee".repeat(32), epoch: 1 }) };
  }
  if (method === "POST" && url === "/api/v1/files/conversation") {
    const body = JSON.parse(options.body);
    const item = responses["/api/v1/files"].items.find(entry => entry.transfer_id === body.transfer_id);
    if (item) item.conversation_id = body.conversation_id;
    return { ok: true, status: 200, json: async () => ({ api_version: 1, status: "applied", transfer_id: body.transfer_id, conversation_id: body.conversation_id }) };
  }
  if (method === "POST" && url === "/api/v1/notices") {
    const body = JSON.parse(options.body);
    if (body.conversation_id) responses["/api/v1/notices"].notices = [{ notice_id: body.notice_id, version: 1, body: body.body, conversation_id: body.conversation_id, needs_acknowledgement: true, acknowledged_version: null }];
    return { ok: true, status: 200, json: async () => ({ api_version: 1, status: "applied", notice_id: body.notice_id, version: 1 }) };
  }
  if (method === "PUT" && /^\/api\/v1\/contacts\/[0-9a-f]{32}\/[0-9a-f]{32}$/.test(url)) {
    const body = JSON.parse(options.body);
    return { ok: true, status: 200, json: async () => ({ api_version: 1, status: "saved", contact: { domain_id: url.split("/")[4], peer_id: url.split("/")[5], display_name: body.display_name, name_trusted: false, avatar: { kind: "generated", initials: "张三", seed: url.split("/")[5] } } }) };
  }
  if (method === "PUT" && /^\/api\/v1\/conversations\/[0-9a-f]{32}\/draft$/.test(url)) {
    const body = JSON.parse(options.body);
    const cid = url.split("/")[4];
    return { ok: true, status: 200, json: async () => ({ api_version: 1, conversation_id: cid, status: "saved", draft: body.text ? { draft_id: "draft-" + cid, conversation_id: cid, text: body.text, updated_ms: 1700000000000 } : null }) };
  }
  if (method === "PUT" && url === "/api/v1/preferences") {
    const body = JSON.parse(options.body);
    return { ok: true, status: 200, json: async () => ({ api_version: 1, revision: body.base_revision + 1, preferences: body.preferences }) };
  }
  if (!(url in responses)) {
    throw new Error("unexpected fetch " + method + " " + url);
  }
  return { ok: true, status: 200, json: async () => responses[url] };
}

const document = {
  activeElement: null,
  listeners: {},
  addEventListener(type, fn) {
    this.listeners[type] = this.listeners[type] || [];
    this.listeners[type].push(fn);
  },
  getElementById(id) {
    if (!elements.has(id)) {
      elements.set(id, new Element(id));
    }
    return elements.get(id);
  },
  querySelector(selector) {
    assert.equal(selector, 'meta[name="asend-token"]');
    return { content: "a".repeat(64) };
  },
  createElement(tag) { return new Element(tag); },
  createElementNS(namespace, tag) { return new Element(tag); },
};
document.body = new Element("body");
const context = {
  document,
  window: {
    crypto: { randomUUID: () => "op-uuid" },
    focus() { globalThis.windowFocused = true; },
    AudioContext: class {
      constructor() { this.currentTime = 0; this.destination = {}; globalThis.audioCreated = true; }
      createOscillator() { return { type: "", frequency: { value: 0 }, connect() {}, start() { globalThis.audioStarted = true; }, stop() {} }; }
      createGain() { return { gain: { value: 0 }, connect() {} }; }
      close() {}
    },
  },
  fetch: fetchMock,
  navigator: {
    clipboard: { writeText: async (text) => { globalThis.clipboardText = text; } },
    setAppBadge: async (count) => { globalThis.badgeCount = count; },
  },
  Notification: class {
    static permission = "granted";
    static async requestPermission() { return "granted"; }
    constructor(title, options) {
      globalThis.notification = { title, options };
      globalThis.notificationInstance = this;
    }
  },
  console,
  Date,
  JSON,
  Number,
  Object,
  Array,
  Math,
  encodeURIComponent,
  setTimeout,
  setInterval,
  clearInterval,
};
vm.runInNewContext(readUiAsset("app"), context);
await new Promise((resolve) => setTimeout(resolve, 80));

const seen = (url) => calls.some((call) => call.url === url);
for (const expected of [
  "/api/v1/snapshot?limit=100", "/api/v1/preferences", "/api/v1/notices",
  "/api/v1/inbox?filter=all", "/api/v1/assistant", "/api/v1/members",
  "/api/v1/files", "/api/v1/devices", "/api/v1/directory",
  "/api/v1/hosting", "/api/v1/recovery", "/api/v1/runtime", "/api/v1/relay", "/api/v1/relay/settings", "/api/v1/flows",
]) {
  assert.ok(seen(expected), "missing initial fetch " + expected);
}
for (const call of calls) {
  if (call.url.startsWith("/api/")) {
    assert.equal(call.headers["X-Asend-Token"], "a".repeat(64));
  }
}
assert.ok(elements.get("status").textContent.includes("API v1"));
assert.ok(elements.get("counts").children.some((node) => node.textContent.includes("消息 1")));
assert.ok(elements.get("deliveries").children.length >= 1);
assert.ok(elements.get("inbox-status").textContent.includes("未读消息 0"));
assert.ok(elements.get("files").children.length >= 1);
assert.ok(elements.get("runtime-message").textContent.includes("stopped"));

for (const fn of document.listeners.keydown || []) {
  await fn({ key: "k", ctrlKey: true, preventDefault() {} });
}
assert.equal(document.activeElement, elements.get("quick-filter"));
elements.get("quick-filter").value = "zz-no-match";
await elements.get("quick-filter").listeners.input[0]();
assert.equal(elements.get("deliveries").hidden, false);
assert.ok(Array.isArray(elements.get("files").children));

await elements.get("inbox-unread").click();
await new Promise((resolve) => setTimeout(resolve, 20));
assert.ok(seen("/api/v1/inbox?filter=unread"));

await elements.get("save-prefs").click();
await new Promise((resolve) => setTimeout(resolve, 40));
const putPrefs = calls.find((call) => call.method === "PUT" && call.url === "/api/v1/preferences");
assert.ok(putPrefs, "preferences PUT not issued");
assert.equal(JSON.parse(putPrefs.body).base_revision, 0);
assert.ok(elements.get("prefs-status").textContent.includes("修订 1"));

await elements.get("test-tone").click();
assert.equal(globalThis.audioCreated, true);
assert.equal(globalThis.audioStarted, true);
assert.ok(elements.get("platform-status").textContent.includes("已试听提示音"));
await elements.get("set-badge").click();
await new Promise((resolve) => setTimeout(resolve, 10));
assert.equal(globalThis.badgeCount, 1);
assert.ok(elements.get("platform-status").textContent.includes("已同步待办角标：1"));
assert.ok(document.title.includes("(1)"));
document.hidden = true;
for (const fn of document.listeners.visibilitychange || []) fn();
await new Promise((resolve) => setTimeout(resolve, 1050));
assert.ok(document.title.startsWith("● "), "hidden tab with todos should alternate title");
document.hidden = false;
for (const fn of document.listeners.visibilitychange || []) fn();
assert.equal(document.title, "(1) asend 桌面端");
await elements.get("test-notification").click();
await new Promise((resolve) => setTimeout(resolve, 10));
assert.equal(globalThis.notification.title, "asend");
assert.ok(globalThis.notification.options.body.includes("不含消息正文"));
assert.ok(elements.get("platform-status").textContent.includes("已发送测试通知"));
globalThis.notificationInstance.onclick();
await new Promise((resolve) => setTimeout(resolve, 40));
assert.equal(globalThis.windowFocused, true);
assert.ok(elements.get("platform-status").textContent.includes("定位到最新待确认接力"));
assert.ok(document.activeElement, "notification click should focus latest pending relay or inbox");
await elements.get("platform-file").listeners.change[0]({
  target: { files: [{ name: "demo.bin", size: 12, type: "application/octet-stream" }] },
});
assert.ok(elements.get("file-pick-status").textContent.includes("demo.bin"));
assert.ok(elements.get("file-pick-status").textContent.includes("不上传"));

await elements.get("publish-notice").click();
await new Promise((resolve) => setTimeout(resolve, 20));
assert.equal(elements.get("notice-status").textContent, "请填写公告 ID 与正文");
elements.get("notice-id").value = "scoped-notice";
elements.get("notice-conversation").value = "ab".repeat(16);
elements.get("notice-body").value = "scoped notice body";
await elements.get("publish-notice").click();
await new Promise((resolve) => setTimeout(resolve, 30));
const noticeCall = calls.find((call) => call.method === "POST" && call.url === "/api/v1/notices");
assert.ok(noticeCall, "scoped notice not published");
assert.equal(JSON.parse(noticeCall.body).conversation_id, "ab".repeat(16));

for (const fn of document.listeners.keydown || []) {
  await fn({ key: "s", ctrlKey: true, altKey: true, preventDefault() {} });
}
assert.equal(document.activeElement, elements.get("send-text"));
const bound = {state:"Active",endpoint_id:"ef".repeat(32),domain_id:"12".repeat(16),peer_id:"34".repeat(16)};
responses["/api/v1/directory"].devices = [bound];
elements.get("send-local-domain").value = "aa".repeat(16);
elements.get("send-local-peer").value = "bb".repeat(16);
await elements.get("refresh").click();
await new Promise(resolve=>setTimeout(resolve,30));
await document.getElementById("targets").children[0].click();
await new Promise(resolve=>setTimeout(resolve,30));
elements.get("send-addr").value = "127.0.0.1:1234";
elements.get("send-text").value = "hello send shortcut";
for (const fn of elements.get("send-text").listeners.keydown || []) {
  await fn({ key: "Enter", shiftKey: false, ctrlKey: false, metaKey: false, altKey: false, preventDefault() {} });
}
await new Promise((resolve) => setTimeout(resolve, 40));
assert.ok(seen("/api/v1/messages/send"), "send shortcut did not issue POST");
const sentCall = calls.find((call) => call.method === "POST" && call.url === "/api/v1/messages/send");
assert.equal(JSON.parse(sentCall.body).conversation_id, "ce".repeat(16));
assert.ok(elements.get("send-status").textContent.includes("Delivered"));
assert.equal(elements.get("send-text").value, "");

for (const fn of elements.get("send-text").listeners.keydown || []) {
  await fn({ key: "Enter", shiftKey: true, ctrlKey: false, metaKey: false, altKey: false, preventDefault() {} });
}
await new Promise((resolve) => setTimeout(resolve, 10));
assert.ok(elements.get("send-status").textContent.includes("Delivered"));

elements.get("send-local-domain").value = "aa".repeat(16);
elements.get("send-local-peer").value = "bb".repeat(16);
elements.get("group-conversation-id").value = "cc".repeat(16);
elements.get("send-text").value = "group hello";
elements.get("group-members").value = "11".repeat(16) + " " + "22".repeat(16) + " " + "33".repeat(32) + " 127.0.0.1:1001 " + "44".repeat(16) + "\n" + "51".repeat(16) + " " + "52".repeat(16) + " " + "53".repeat(32) + " 127.0.0.1:1002 " + "54".repeat(16);
await elements.get("send-group-button").click();
await new Promise((resolve) => setTimeout(resolve, 40));
const groupCall = calls.find((call) => call.method === "POST" && call.url === "/api/v1/group/send");
assert.ok(groupCall, "group send not issued");
assert.equal(JSON.parse(groupCall.body).members.length, 2);
assert.ok(elements.get("group-status").textContent.includes("已投递 2"));

for (const fn of document.listeners.keydown || []) {
  await fn({ key: "v", ctrlKey: true, altKey: true, preventDefault() {} });
}
await new Promise((resolve) => setTimeout(resolve, 40));
assert.ok(document.activeElement, "Ctrl+Alt+V should focus pending relay copy button");
assert.ok(elements.get("relay-status").textContent.includes("请核对后点击复制"));
assert.ok(!calls.some((call) => call.method === "POST" && call.url.includes("/copy")), "shortcut must not auto-copy");
await document.activeElement.click();
await new Promise((resolve) => setTimeout(resolve, 40));
assert.equal(globalThis.clipboardText, "pending relay");
assert.ok(calls.some((call) => call.method === "POST" && call.url.includes("/copy")), "explicit copy click must confirm");

const copyCallsBeforeFallback = calls.filter((call) => call.method === "POST" && call.url.includes("/copy")).length;
context.navigator.clipboard = undefined;
globalThis.clipboardText = "";
document.execCommand = (command) => {
  if (command === "copy" && document.body.children.length === 1) {
    globalThis.clipboardText = document.body.children[0].value;
    return true;
  }
  return false;
};
for (const fn of document.listeners.keydown || []) {
  await fn({ key: "v", ctrlKey: true, altKey: true, preventDefault() {} });
}
await new Promise((resolve) => setTimeout(resolve, 40));
await document.activeElement.click();
await new Promise((resolve) => setTimeout(resolve, 40));
assert.equal(globalThis.clipboardText, "pending relay");
assert.equal(document.body.children.length, 0, "temporary textarea should be removed");
assert.ok(
  calls.filter((call) => call.method === "POST" && call.url.includes("/copy")).length > copyCallsBeforeFallback,
  "successful execCommand copy fallback must confirm copy"
);

// stale UI: render a pending copy button, then server marks record expired before click.
context.navigator.clipboard = { writeText: async (text) => { globalThis.clipboardText = text; } };
globalThis.clipboardText = "unchanged";
for (const fn of document.listeners.keydown || []) {
  await fn({ key: "v", ctrlKey: true, altKey: true, preventDefault() {} });
}
await new Promise((resolve) => setTimeout(resolve, 40));
const staleCopyButton = document.activeElement;
assert.ok(staleCopyButton, "stale copy button should be focused");
const relayMockRecord = responses["/api/v1/relay"].records[0];
relayMockRecord.expired = true;
relayMockRecord.state = "expired";
relayMockRecord.requires_explicit_action = false;
const copyCallsBeforeStale = calls.filter((call) => call.method === "POST" && call.url.includes("/copy")).length;
await staleCopyButton.click();
await new Promise((resolve) => setTimeout(resolve, 40));
assert.equal(globalThis.clipboardText, "unchanged", "expired stale record must not write clipboard");
assert.equal(
  calls.filter((call) => call.method === "POST" && call.url.includes("/copy")).length,
  copyCallsBeforeStale,
  "expired stale record must not confirm backend copy"
);
assert.ok(elements.get("relay-status").textContent.includes("已过期"));
relayMockRecord.expired = false;
relayMockRecord.state = "pending_confirmation";
relayMockRecord.requires_explicit_action = true;

const copyCallsBeforeFailure = calls.filter((call) => call.method === "POST" && call.url.includes("/copy")).length;
context.navigator.clipboard = undefined;
document.execCommand = () => false;
for (const fn of document.listeners.keydown || []) {
  await fn({ key: "v", ctrlKey: true, altKey: true, preventDefault() {} });
}
await new Promise((resolve) => setTimeout(resolve, 40));
await document.activeElement.click();
await new Promise((resolve) => setTimeout(resolve, 40));
assert.equal(
  calls.filter((call) => call.method === "POST" && call.url.includes("/copy")).length,
  copyCallsBeforeFailure,
  "failed execCommand copy must not confirm backend copy"
);
assert.ok(elements.get("relay-status").textContent.includes("未标记为已复制"));
document.execCommand = undefined;
for (const fn of document.listeners.keydown || []) {
  await fn({ key: "v", ctrlKey: true, altKey: true, preventDefault() {} });
}
await new Promise((resolve) => setTimeout(resolve, 40));
await document.activeElement.click();
await new Promise((resolve) => setTimeout(resolve, 40));
assert.equal(
  calls.filter((call) => call.method === "POST" && call.url.includes("/copy")).length,
  copyCallsBeforeFailure,
  "unavailable clipboard copy must not confirm backend copy"
);
assert.ok(elements.get("relay-status").textContent.includes("剪贴板不可用"));

// P0/P1 page switching contract
assert.equal(elements.get("page-messages").hidden, false);
assert.equal(elements.get("page-devices").hidden, true);
assert.equal(elements.get("list-column").hidden, false);
assert.equal(elements.get("page-title").textContent, "消息");
await elements.get("nav-devices").click();
assert.equal(elements.get("page-messages").hidden, true);
assert.equal(elements.get("page-devices").hidden, false);
assert.equal(elements.get("list-column").hidden, true);
assert.equal(elements.get("page-title").textContent, "我的设备");
await elements.get("nav-profile").click();
assert.equal(elements.get("page-profile").hidden, false);
assert.equal(elements.get("page-title").textContent, "我的");
await elements.get("nav-notifications").click();
assert.equal(elements.get("page-notifications").hidden, false);
assert.equal(elements.get("page-title").textContent, "通知中心");
await elements.get("nav-settings").click();
await new Promise(resolve => setTimeout(resolve, 20));
assert.equal(elements.get("app-dialog").open, true, "settings opens reusable dialog over original page");
assert.equal(elements.get("app-dialog-title").textContent, "偏好设置");
assert.equal(elements.get("page-settings").hidden, true, "legacy settings page stays hidden");
assert.equal(elements.get("app").getAttribute("data-view"), "notifications");
assert.equal(elements.get("page-notifications").hidden, false);
await elements.get("app-dialog-close").click();
await elements.get("nav-devices").click();
assert.equal(elements.get("app").getAttribute("data-devices-source"), "nav");
const mutationsBeforeQuickSend = calls.filter(call => call.method !== "GET").length;
await elements.get("devices-quick-send").click();
await new Promise(resolve => setTimeout(resolve, 40));
assert.equal(elements.get("page-devices").hidden, false);
assert.equal(elements.get("page-messages").hidden, true);
assert.equal(elements.get("app-dialog").open, true, "quick send opens reusable dialog");
assert.equal(elements.get("app-dialog-title").textContent, "快速投送");
assert.ok(elements.get("quick-send-text"), "quick send editor renders");
assert.equal(calls.filter(call => call.method !== "GET").length, mutationsBeforeQuickSend, "opening quick send must not write");
assert.ok(calls.some(call => call.method === "GET" && call.url === "/api/v1/directory"), "quick send refreshes verified directory");
await elements.get("app-dialog-close").click();
await new Promise(resolve => setTimeout(resolve, 20));
assert.equal(elements.get("app-dialog").open, false);
assert.equal(elements.get("page-devices").hidden, false);
await elements.get("nav-messages").click();
assert.equal(elements.get("list-column").hidden, false);

console.log("frontend contract ok: initial loads, auth header, filters, preferences save, validation");

const ui = id => document.getElementById(id);
const settle = () => new Promise(resolve => setTimeout(resolve, 25));
const textOf = node => {
  if (!node) return "";
  let out = typeof node.textContent === "string" ? node.textContent : "";
  for (const child of node.children || []) out += textOf(child);
  return out;
};
const findByClass = (node, cls) => {
  if (!node) return null;
  if ((node.className || "").split(/\s+/).includes(cls)) return node;
  for (const child of node.children || []) {
    const found = findByClass(child, cls);
    if (found) return found;
  }
  return null;
};
const eventRows = () => (ui("timeline").children || []).filter(node => (node.className || "").split(/\s+/).includes("event"));
ui("quick-filter").value = "";
const sampleThreads = ["ab", "cd"].map((id,i) => ({
  conversation_id:id.repeat(16), kind:"direct", unread_count:0, message_count:1,
  participants:[{domain_id:"11".repeat(16),peer_id:id.repeat(16)}],
  last_created_ms:1700000000000,
  last_message:{message_id:"aa".repeat(16),content_type:"text/plain",preview:null,delivery:2,created_ms:1700000000000}
}));
for (const t of sampleThreads) {
  responses["/api/v1/conversations/" + t.conversation_id + "/messages?limit=100"] = {
    api_version: 1, conversation_id: t.conversation_id, has_more: false, next: null,
    messages: [{message_id:"aa".repeat(16), direction:"incoming", content_type:"text/plain",
      text:"synthetic body for " + t.conversation_id.slice(0,4), created_ms:1700000000000,
      delivery:2, unread:true, counterparty:{domain_id:"11".repeat(16),peer_id:t.conversation_id.slice(0,32)},
      deliveries:[{endpoint_id:"ee".repeat(32),state:"DELIVERED",result:2}]}]
  };
}
responses["/api/v1/conversations/" + sampleThreads[1].conversation_id + "/messages?limit=100"].messages = [{
  message_id:"bb".repeat(16), direction:"incoming", content_type:"application/vnd.asend.resource",
  text:null, resource_transfer_id:"cc".repeat(16), created_ms:1700000000000,
  delivery:3, unread:false, counterparty:{domain_id:"11".repeat(16),peer_id:sampleThreads[1].conversation_id.slice(0,32)},
  deliveries:[{endpoint_id:"ee".repeat(32),state:"DELIVERED",result:2}]
}];
sampleThreads[0].participants[0].endpoints = [{endpoint_id:"ef".repeat(32),state:"Active",expired:false}];
sampleThreads[0].participants[0].display_name = "初始联系人";
sampleThreads[0].participants[0].avatar = {kind:"generated",initials:"初始",seed:"init"};
responses["/api/v1/conversations/" + sampleThreads[0].conversation_id] = {
  api_version: 1, conversation_id: sampleThreads[0].conversation_id,
  participants: sampleThreads[0].participants,
  members: [{domain_id:"11".repeat(16),peer_id:"ab".repeat(16),revoked:false,effective:"allow"}],
  notices: [{notice_id:"group-main",version:1,needs_acknowledgement:true}],
  files: {state:"available",items:[{transfer_id:"aa".repeat(16),state:"LIST",file_count:1,total_bytes:12,saved_evidence:false}]}, capabilities: {conversation_files:true, contact_profiles:true}
};
const groupThread = {
  conversation_id: "aa".repeat(16), kind: "group", title: "山野计划 · 创作组", name_trusted: false, unread_count: 0, message_count: 1,
  participants: [{domain_id:"21".repeat(16),peer_id:"22".repeat(16),display_name:"顾言",avatar:{kind:"generated",initials:"顾言",seed:"gu"}}],
  last_created_ms: 1700000000000,
  last_message: {message_id:"ac".repeat(16),content_type:"text/plain",direction:"incoming",preview:"群消息",delivery:2,created_ms:1700000000000},
};
responses["/api/v1/conversations/" + groupThread.conversation_id + "/messages?limit=100"] = {
  api_version: 1, conversation_id: groupThread.conversation_id, has_more: false, next: null,
  messages: [{message_id:"ad".repeat(16),direction:"incoming",content_type:"text/plain",text:"群消息",created_ms:1700000000000,delivery:2,unread:false,counterparty:{domain_id:"21".repeat(16),peer_id:"22".repeat(16)},deliveries:[]}]
};
responses["/api/v1/conversations/" + groupThread.conversation_id] = {
  api_version: 1, conversation_id: groupThread.conversation_id, kind: "group",
  participants: groupThread.participants,
  members: [
    {domain_id:"21".repeat(16),peer_id:"22".repeat(16),revoked:false,effective:"allow",reason:"explicit"},
    {domain_id:"23".repeat(16),peer_id:"24".repeat(16),revoked:true,effective:"deny",reason:"member_revoked"}
  ],
  notices: [{notice_id:"group-main",version:1,body:"群公告正文",updated_ms:1700000000000,acknowledged_version:null,conversation_id:groupThread.conversation_id,needs_acknowledgement:true}],
  files: {state:"available",items:[{transfer_id:"aa".repeat(16),state:"ARMED",epoch:1,file_count:1,total_bytes:2048,saved_evidence:false,checkpoint_present:true}]},
  capabilities: {conversation_history:true,group_members:true,conversation_notices:true,conversation_files:true,contact_profiles:true}
};
sampleThreads.push(groupThread);
responses["/api/v1/inbox?filter=all"].conversations = sampleThreads;
await ui("inbox-all").click();
await settle();
await ui("inbox").children[0].click();
await settle();
assert.equal(eventRows().length,1,"selected conversation renders history");
assert.ok(textOf(findByClass(eventRows()[0], "message-body")).includes("synthetic body"), "history renders real text");
assert.ok(!textOf(ui("participant")).includes("群成员") && !textOf(ui("participant")).includes("群管理"), "single chat does not render group modules from detail data");
await ui("notice-use-conversation").click();
assert.equal(ui("notice-conversation").value, sampleThreads[0].conversation_id, "notice form should fill current conversation");
const findDeep = (node, predicate) => {
  if (!node) return null;
  if (predicate(node)) return node;
  for (const child of node.children || []) {
    const found = findDeep(child, predicate);
    if (found) return found;
  }
  return null;
};
const directInfoText = textOf(ui("participant"));
assert.ok(directInfoText.includes("共享文件") && directInfoText.includes("文件名待获取"), "conversation detail shows files");
assert.ok(!directInfoText.includes("群成员") && !directInfoText.includes("群管理"), "single chat must not show group modules");
const contactInput = findDeep(ui("participant"), node => node.tagName === "INPUT" && node.type === "text");
assert.ok(contactInput, "contact alias form should render");
contactInput.value = "张三";
const saveContactButton = findDeep(ui("participant"), node => node.tagName === "BUTTON" && node.textContent === "保存备注");
assert.ok(saveContactButton, "contact alias save button should render");
await saveContactButton.click();
await settle();
const contactCall = calls.find(call => call.method === "PUT" && call.url === "/api/v1/contacts/" + "11".repeat(16) + "/" + sampleThreads[0].conversation_id);
assert.ok(contactCall, "contact alias save not issued");
assert.equal(JSON.parse(contactCall.body).display_name, "张三");
assert.equal(ui("thread-name").textContent, "张三", "contact alias should update conversation title");

// Group context: members, pending notice strip/detail without ack, group management and files.
const groupRow = ui("inbox").children.find(row => row.getAttribute("data-conversation-id") === groupThread.conversation_id);
assert.ok(groupRow, "group conversation row should exist");
await groupRow.click();
await settle();
const groupInfoText = textOf(ui("participant"));
const revokedMemberChip = findDeep(ui("participant"), node => node.getAttribute && node.getAttribute("data-revoked") === "true");
assert.ok(groupInfoText.includes("群成员") && !!revokedMemberChip, "group conversation detail shows server members and revoked state");
assert.ok(groupInfoText.includes("群公告") && groupInfoText.includes("第 1 版") && groupInfoText.includes("待我确认"), "group conversation detail shows notices");
assert.ok(groupInfoText.includes("群管理") && groupInfoText.includes("个人偏好"), "group conversation detail shows management and preferences");
assert.ok(groupInfoText.includes("共享文件") && groupInfoText.includes("文件名待获取"), "group conversation detail shows files");
const groupStrip = ui("notice-strip");
assert.equal(groupStrip.hidden, false, "pending group notice strip visible");
assert.ok(textOf(groupStrip).includes("群公告") && textOf(groupStrip).includes("群公告正文"), "pending group notice strip shows body");
const callsBeforeNoticeDetail = calls.length;
await groupStrip.click();
await settle();
assert.equal(ui("app-dialog").open, true, "notice detail dialog opens from strip");
const noticeDetailText = textOf(ui("app-dialog-body"));
assert.ok(noticeDetailText.includes("第 1 版") && noticeDetailText.includes("群公告正文") && noticeDetailText.includes("确认已知悉第 1 版"), "notice detail shows version/body/explicit confirm");
assert.equal(calls.length, callsBeforeNoticeDetail, "opening notice detail must not confirm or write");
await ui("app-dialog-close").click();
await settle();
assert.equal(groupStrip.hidden, false, "closing notice detail keeps pending strip");
await ui("inbox").children[0].click();
await settle();
assert.equal(ui("thread-name").textContent, "张三", "returning to direct conversation keeps saved remark");
responses["/api/v1/files"].items = [{transfer_id:"aa".repeat(16),direction:"incoming",state:"LIST",epoch:0,file_count:1,total_bytes:12,final_digest_present:false,saved_evidence:false,checkpoint_present:false,conversation_id:null}];
responses["/api/v1/files/events"] = {api_version:1, source:"files.sqlite", events:[{event_id:1,transfer_id:"aa".repeat(16),conversation_id:null,direction:"incoming",state:"LIST",at_ms:1700000000000}]};
await ui("refresh").click();
await settle();
await ui("nav-files").click();
const fileRow = ui("files").children[0];
assert.ok(fileRow && fileRow.className.split(/\s+/).includes("file-task"), "file task row should render");
assert.ok(textOf(fileRow).includes("文件名待获取") && textOf(fileRow).includes("待领取"), "file row should show honest filename pending and state label");
assert.ok(!textOf(fileRow).includes("aa".repeat(16)), "file row main should not expose raw transfer id");
await settle();
assert.ok(ui("files-events").children.some(child => child.textContent && child.textContent.includes("LIST") && child.textContent.includes("接收")), "file event projection should render");
await fileRow.click();
await settle();
assert.equal(ui("app-dialog").open, true, "file task opens dialog");
assert.equal(ui("app-dialog-title").textContent, "文件任务");
const bindFileButton = findDeep(ui("app-dialog-body"), child => child.tagName === "BUTTON" && child.textContent === "绑定当前会话");
assert.ok(bindFileButton, "unbound file task should offer bind current conversation");
await bindFileButton.click();
await new Promise(resolve => setTimeout(resolve, 60));
const fileBindCall = calls.find(call => call.method === "POST" && call.url === "/api/v1/files/conversation");
assert.ok(fileBindCall, "file conversation bind not issued");
assert.equal(JSON.parse(fileBindCall.body).conversation_id, sampleThreads[0].conversation_id);
assert.ok(textOf(ui("app-dialog-body")).includes(sampleThreads[0].conversation_id.slice(0, 10)), "bound conversation id should display in file task dialog");
await ui("app-dialog-close").click();
await settle();
ui("send-local-domain").value = "11".repeat(16);
ui("send-local-peer").value = "12".repeat(16);
ui("file-send-path").value = "/tmp/demo.bin";
ui("file-send-addr").value = "127.0.0.1:49311";
ui("file-send-data-addr").value = "127.0.0.1:49312";
await ui("file-send-button").click();
await settle();
const fileSendCall = calls.find(call => call.method === "POST" && call.url === "/api/v1/files/send");
assert.ok(fileSendCall, "file send not issued");
assert.equal(JSON.parse(fileSendCall.body).path, "/tmp/demo.bin");
assert.equal(JSON.parse(fileSendCall.body).target_endpoint, "ef".repeat(32));
assert.ok(ui("file-send-status").textContent.includes("已保存"), "file send status should show saved");
await ui("nav-messages").click();
await settle();
const restoredDirectInfo = textOf(ui("participant"));
assert.ok(restoredDirectInfo.includes("共享文件") && restoredDirectInfo.includes("文件名待获取"), "conversation detail shows files after refresh");
assert.ok(!restoredDirectInfo.includes("群成员") && !restoredDirectInfo.includes("群管理"), "single chat keeps group modules hidden after refresh");
ui("send-text").value = "draft A";
await ui("inbox").children[1].click();
await settle();
{
  const refRow = eventRows()[0];
  const refMain = textOf(findByClass(refRow, "file-card-body"));
  assert.ok(refMain.includes("文件信息待获取"), "unresolved file reference should render pending info");
  assert.ok(!refMain.includes("cc".repeat(16)), "file card main should not expose raw transfer id");
  assert.ok(textOf(findByClass(refRow, "file-diagnostics")).includes("cc".repeat(16)), "file card should keep accessible diagnostics");
}
assert.equal(ui("send-text").value,"");
await ui("inbox").children[0].click();
await settle();
assert.equal(ui("send-text").value,"draft A");
await ui("inbox-unread").click();
await settle();
assert.equal(eventRows().length,1);
assert.equal(ui("send-text").value,"draft A");
assert.equal(ui("send-button").disabled,true,"no verified endpoint");
await ui("back-to-list").click();
assert.equal(ui("list-column").hidden,false);
await ui("dir-people").click();
await settle();
assert.equal(ui("app-dialog").open, true, "contacts category opens dialog");
assert.equal(ui("app-dialog-title").textContent, "联系人");
assert.ok(textOf(ui("app-dialog-body")).includes("完整联系人目录未接入"), "contacts dialog explains incomplete directory");
await ui("app-dialog-close").click();
await settle();
await ui("dir-devices").click();
await settle();
assert.equal(ui("page-devices").hidden, false, "directory devices category enters devices workspace");
assert.equal(ui("app").getAttribute("data-devices-source"), "directory");
await ui("nav-directory").click();
await settle();
const trustCallsBeforeNearby = calls.filter(call => call.url.includes("/runtime/trust")).length;
await ui("dir-nearby").click();
await settle();
assert.equal(ui("nearby-list").hidden, false);
assert.equal(ui("nearby-list").children.length, 1);
assert.match(ui("nearby-status").textContent, /发现 1 台附近设备/);
const nearbyCard = ui("nearby-list").children[0];
const fillButton = findDeep(nearbyCard, child => typeof child.className === "string" && child.className.split(/\s+/).includes("nearby-fill"));
assert.ok(fillButton, "nearby fill button missing");
await fillButton.click();
assert.equal(ui("file-send-addr").value, "192.168.124.18:49210");
assert.equal(ui("file-send-data-addr").value, "192.168.124.18:49211");
assert.match(ui("file-send-status").textContent, /已填入附近设备地址/);
assert.equal(calls.filter(call => call.url.includes("/runtime/trust")).length, trustCallsBeforeNearby, "nearby discovery must not auto trust");
await ui("dir-devices").click();
await settle();
assert.equal(ui("page-devices").hidden, false);
assert.equal(ui("app").getAttribute("data-devices-source"), "directory");
await ui("devices-quick-connect").click();
await settle();
assert.equal(ui("device-connect").hidden, false);
assert.equal(ui("device-runtime").hidden, true);
assert.equal(document.activeElement, ui("connect-code"), "manual pairing focuses verification code");
await ui("adv-tab-runtime").click();
await settle();
assert.equal(ui("device-runtime").hidden, false);
assert.equal(ui("device-connect").hidden, true);
await ui("targets").children[0].click();
ui("send-addr").value = "127.0.0.1:1234";
ui("send-text").value = "retained";
responses["/api/v1/directory"].devices = [{...bound,state:"Expired",expired:true}];
await ui("refresh").click();
await settle();
assert.equal(ui("send-button").disabled,true);
assert.equal(ui("send-target-endpoint").value,"");
assert.equal(ui("send-text").value,"retained");
responses["/api/v1/directory"].devices = [bound];
await ui("refresh").click();
await settle();
assert.equal(ui("send-button").disabled,false);
assert.equal(ui("send-addr").value,"");
assert.equal(ui("send-text").value,"retained");

// History pagination contract
const olderId = "ab".repeat(16);
responses["/api/v1/conversations/" + olderId + "/messages?limit=100"] = {
  api_version: 1, conversation_id: olderId, has_more: true,
  next: { before_ms: 1700000000000, before_id: "aa".repeat(16) },
  messages: [{ message_id: "bb".repeat(16), direction: "incoming", content_type: "text/plain",
    text: "newer page", created_ms: 1700000000000, delivery: 2, unread: true }]
};
responses["/api/v1/conversations/" + olderId + "/messages?limit=100&before_ms=1700000000000&before_id=" + "aa".repeat(16)] = {
  api_version: 1, conversation_id: olderId, has_more: false, next: null,
  messages: [{ message_id: "cc".repeat(16), direction: "incoming", content_type: "text/plain",
    text: "older page", created_ms: 1699999990000, delivery: 2, unread: true }]
};
responses["/api/v1/inbox?filter=all"].conversations = sampleThreads;
await ui("inbox-all").click();
await settle();
await ui("inbox").children[0].click();
await settle();
assert.equal(ui("load-older").hidden, false, "older button visible when has_more");
assert.equal(eventRows().length, 1);
await ui("load-older").click();
await settle();
assert.equal(eventRows().length, 2, "older page prepended");
assert.ok(textOf(findByClass(eventRows()[0], "message-body")).includes("older page"));
assert.ok(textOf(findByClass(eventRows()[1], "message-body")).includes("newer page"));
assert.equal(ui("load-older").hidden, true, "older button hidden when no more");

console.log("conversation, device tabs and binding recovery ok");
const currentFetch = context.fetch;
for (const [reason, expected] of [["db not found","尚未找到消息库"],["corrupt","DB_ERROR"]]) {
  context.fetch = async (url,options) =>
    url.startsWith("/api/v1/inbox?") || url.startsWith("/api/v1/snapshot?") ?
    {ok:false,status:500,json:async()=>({error:{code:"DB_ERROR",message:reason}})} :
    currentFetch(url,options);
  await ui("refresh").click();
  await settle();
  assert.ok(ui("inbox-status").textContent.includes(expected));
  assert.ok(ui("status").textContent.includes(expected));
}
context.fetch = currentFetch;
await ui("refresh").click();
await settle();
assert.ok(ui("inbox-status").textContent.includes("未读消息"));

const persistedEditor = ui("send-text");
persistedEditor.value = "persisted draft";
for (const fn of persistedEditor.listeners.input || []) await fn({ target: persistedEditor });
await new Promise(resolve => setTimeout(resolve, 450));
const draftCall = calls.find(call => call.method === "PUT" && call.url === "/api/v1/conversations/" + sampleThreads[0].conversation_id + "/draft");
assert.ok(draftCall, "autosave draft not issued");
assert.equal(JSON.parse(draftCall.body).text, "persisted draft");

responses["/api/v1/assistant"] = { api_version: 1, provider_state: "local_deterministic_core_assist", hidden_drafts: 1,
  drafts: [{ draft_id: "ad1", kind: "summary", audience: "group-main", status: "draft",
    claims: [{ text: "辅助声明", citations: [{ source_notice_id: "group-main", version: 1, locator: "chars:0-2" }] }] }] };
await ui("refresh").click();
await settle();
assert.ok(ui("assistant").children.some(card => card.children.some(child => child.textContent === "辅助声明")), "assistant draft should render");
assert.ok(ui("assistant-status").textContent.includes("隐藏 1"), "hidden assistant drafts should be counted");
const assistantConfirm = ui("assistant").children.find(card => card.children.some(child => child.textContent === "确认草稿"));
assert.ok(assistantConfirm, "assistant confirm button should render");
await assistantConfirm.children.find(child => child.textContent === "确认草稿").click();
await settle();
assert.ok(ui("assistant-status").textContent.includes("确认草稿失败：SOURCE_CHANGED"), "assistant UI should surface SOURCE_CHANGED");

// V01 modal contract: keyboard/mouse entry, capability matrix, no writes, focus restore.
await ui("nav-messages").click();
await settle();
const callsBeforeModal = calls.length;
await ui("add-device").click();
const dialog = ui("app-dialog");
assert.equal(dialog.open, true, "plus should open the native reusable dialog");
assert.equal(ui("app-dialog-title").textContent, "新建与连接");
const rowTitle = (entry) => entry.children[1].children[0].textContent;
const createEntries = ui("app-dialog-body").children;
assert.deepEqual(createEntries.map(rowTitle), ["扫一扫","设备接力","添加联系人","添加设备","发起群聊","快速组队","加入群组","面对面传输","添加智能助手"]);
assert.deepEqual(createEntries.filter(e => !e.disabled).map(rowTitle), ["设备接力","添加设备"]);
assert.ok(createEntries.filter(e => e.disabled).every(e => e.children.some(c => c.textContent === "未实现")));
assert.equal(calls.length, callsBeforeModal, "opening create dialog must not fetch or write");
assert.equal(document.activeElement, ui("create-relay"));
await createEntries[0].click();
assert.equal(calls.length, callsBeforeModal, "disabled row must not issue requests");
assert.equal(dialog.open, true);
await ui("app-dialog-close").click();
assert.equal(dialog.open, false);
assert.equal(document.activeElement, ui("add-device"), "cancel returns focus to plus button");
await ui("add-device").click();
await ui("add-device").click();
assert.equal(dialog.open, true);
await ui("app-dialog-body").children[3].click();
assert.equal(ui("app-dialog-title").textContent, "添加设备");
assert.deepEqual(ui("app-dialog-body").children.map(rowTitle), ["查找附近设备","手动连接与配对"]);
assert.equal(calls.length, callsBeforeModal, "subdialog open must not fetch");
await ui("app-dialog-close").click();
assert.equal(dialog.open, false);
assert.equal(document.activeElement, ui("add-device"));
console.log("create dialog capability matrix and focus restoration ok");
