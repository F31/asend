import { mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { spawn, execFileSync } from "node:child_process";
import { readUiAsset } from "../../../ui/loader.mjs";

export const chrome = process.env.CHROME_PATH || "/mnt/c/Program Files/Google/Chrome/Application/chrome.exe";

export function winPath(p) {
  const m = resolve(p).match(/^\/mnt\/([a-z])\/(.*)$/i);
  return chrome.toLowerCase().endsWith(".exe") && m
    ? m[1].toUpperCase() + ":\\" + m[2].split("/").join("\\")
    : resolve(p);
}

export function chromeUrl(path) {
  if (chrome.toLowerCase().endsWith(".exe") && resolve(path).startsWith("/mnt/")) {
    return "file:///" + winPath(path).split("\\").map(encodeURIComponent).join("/");
  }
  return pathToFileURL(resolve(path)).href;
}

export const V01_BASELINE_REF = "ffc26a9";

function sourceAsset(file, ref) {
  const kind = file.replace(/\.(html|css|js)$/, "");
  if (ref) {
    const path = "crates/asend-desktop/assets/" + file;
    return execFileSync("git", ["show", `${ref}:${path}`], { encoding: "utf8" });
  }
  return readUiAsset(kind === "index" ? "index" : kind);
}

export function buildV01Page(options = {}) {
  const root = "crates/asend-desktop/";
  const read = file => readFileSync(root + file, "utf8");
  const ref = options.ref || null;
  const contract = read("tests/frontend_contract.mjs");
  const fixture = contract.slice(contract.indexOf("const prefs ="), contract.indexOf("\n};", contract.indexOf("const responses =")) + 3);
  const setup = fixture + `
const box = responses["/api/v1/inbox?filter=all"];
const devA = {domain_id:"11".repeat(16),peer_id:"aa".repeat(16),endpoint_id:"a1".repeat(16),state:"Active",expired:false,name:null};
const devB = {domain_id:"22".repeat(16),peer_id:"bb".repeat(16),endpoint_id:"b2".repeat(16),state:"Active",expired:false,name:null};
responses["/api/v1/directory"].devices = [devA, devB];
const cidA = "a1".repeat(16);
const cidB = "b2".repeat(16);
const histories = {};
function seedConversation(cid, dev, tag, count) {
  const messages = Array.from({length: count}, (_, j) => ({
    message_id: (j + 1).toString(16).padStart(2, "0").repeat(16),
    direction: j % 2 ? "incoming" : "outgoing",
    counterparty: {domain_id: dev.domain_id, peer_id: dev.peer_id},
    created_ms: 1720000000000 + j * 60000,
    delivery: 2, content_type: "text/plain",
    text: "synthetic-" + tag + "-" + String(j + 1).padStart(3, "0") + " " + "line ".repeat(12),
    unread: j === count - 1,
    deliveries: [{endpoint_id: dev.endpoint_id, state: "DELIVERED", result: 2}],
  }));
  histories["/api/v1/conversations/" + cid + "/messages?limit=100"] = {api_version:1, conversation_id:cid, messages, has_more:false, next:null};
  histories["/api/v1/conversations/" + cid] = {
    api_version:1, conversation_id:cid,
    participants:[{domain_id:dev.domain_id, peer_id:dev.peer_id, endpoints:[{endpoint_id:dev.endpoint_id,state:"Active",expired:false}]}],
    members:[], notices:[], files:{state:"unavailable",items:[]}, capabilities:{conversation_files:false},
  };
  return {
    conversation_id: cid, kind: "direct", unread_count: 1, message_count: count,
    participants: [{domain_id: dev.domain_id, peer_id: dev.peer_id}],
    last_created_ms: 1720000000000 + (count - 1) * 60000,
    last_message: {message_id: (count).toString(16).padStart(2, "0").repeat(16), content_type: "text/plain", preview: null, delivery: 2, created_ms: 1720000000000 + (count - 1) * 60000},
  };
}
box.conversations = [seedConversation(cidA, devA, "A", 48), seedConversation(cidB, devB, "B", 48)];
box.counts.conversations = 2;
box.counts.unread_messages = 2;
box.drafts = [];
const extra = {
  "/api/v1/nearby/scan": responses["/api/v1/nearby/scan"],
};
const origResponses = responses;
window.__calls = [];
window.__v01 = { cidA, cidB };
window.fetch = async function (url, options = {}) {
  const method = (options.method || "GET").toUpperCase();
  const key = typeof url === "string" ? url : (url && url.url) || String(url);
  window.__calls.push({ method, url: key, body: options.body || null });
  if (method === "POST" && key === "/api/v1/nearby/scan") {
    if (window.__failNearby) return {ok:false, status:500, json:async()=>({error:{code:"IO_ERROR", message:"scan failed"}})};
    return {ok:true, status:200, json:async()=>origResponses["/api/v1/nearby/scan"]};
  }
  if (method === "PUT" && /^\\/api\\/v1\\/conversations\\/[0-9a-f]{32}\\/draft$/.test(key)) {
    const body = JSON.parse(options.body || "{}");
    const cid = key.split("/")[4];
    return {ok:true, status:200, json:async()=>({api_version:1, conversation_id:cid, status:"saved", draft: body.text ? {draft_id:"draft-" + cid, conversation_id:cid, text:body.text, updated_ms:1720000000000} : null})};
  }
  if (Object.prototype.hasOwnProperty.call(histories, key)) return {ok:true, status:200, json:async()=>histories[key]};
  if (key.startsWith("/api/v1/inbox?filter=unread")) return {ok:true, status:200, json:async()=>({...box, counts:{conversations:0,total_messages:0,unread_messages:0}, conversations:[], drafts:[]})};
  if (Object.prototype.hasOwnProperty.call(extra, key)) return {ok:true, status:200, json:async()=>extra[key]};
  if (Object.prototype.hasOwnProperty.call(origResponses, key)) return {ok:true, status:200, json:async()=>origResponses[key]};
  throw new Error("unexpected fetch " + method + " " + key);
};
`;
  const page = sourceAsset("index.html", ref)
    .replace('<link rel="stylesheet" href="/style.css">', () => "<style>" + sourceAsset("style.css", ref) + "</style>")
    .replace('<script src="/app.js"></script>', () => "<script>" + setup + "\n" + sourceAsset("app.js", ref) + "</script>");
  const dir = mkdtempSync(resolve("target/v01-"));
  const path = dir + "/fixture.html";
  writeFileSync(path, page);
  return { path, dir };
}

export async function openCdp(port, timeoutMs = 10000) {
  let target;
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = targets.find(item => item.type === "page" && item.webSocketDebuggerUrl);
      if (target) break;
    } catch {}
    await new Promise(r => setTimeout(r, 100));
  }
  if (!target) throw new Error("chrome CDP target timeout");
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolveOpen, rejectOpen) => {
    socket.addEventListener("open", resolveOpen, { once: true });
    socket.addEventListener("error", rejectOpen, { once: true });
  });
  let nextId = 1;
  const pending = new Map();
  socket.addEventListener("message", event => {
    const message = JSON.parse(event.data);
    if (message.id && pending.has(message.id)) {
      const { resolveCall, rejectCall } = pending.get(message.id);
      pending.delete(message.id);
      if (message.error) rejectCall(new Error(JSON.stringify(message.error)));
      else resolveCall(message.result);
    }
  });
  const send = (method, params = {}) => new Promise((resolveCall, rejectCall) => {
    const id = nextId++;
    pending.set(id, { resolveCall, rejectCall });
    socket.send(JSON.stringify({ id, method, params }));
  });
  const evaluate = async expression => {
    const result = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description || result.exceptionDetails.text || "evaluate failed");
    return result.result?.value;
  };
  const waitFor = async (expression, timeout = 10000) => {
    const end = Date.now() + timeout;
    while (Date.now() < end) {
      try {
        if (await evaluate(expression)) return true;
      } catch {}
      await new Promise(r => setTimeout(r, 80));
    }
    return false;
  };
  return { socket, send, evaluate, waitFor };
}

// A harness killed without running close() (e.g. WSL panic) leaves Windows chrome.exe alive with a
// target/v01-chrome-* profile. Reap such stale entries before launching a new browser; entries younger
// than maxAgeMs are kept so concurrently running tests are not affected.
export function sweepStaleChrome(maxAgeMs = 30 * 60 * 1000) {
  try {
    const root = resolve("target");
    const now = Date.now();
    // Age comes from the immutable `.asend-created-at` marker written at launch: a still-running
    // orphan rewrites `Local State`, refreshing the profile directory mtime and hiding itself.
    const stale = readdirSync(root).filter(name => {
      if (!name.startsWith("v01-chrome-")) return false;
      const dir = resolve(root, name);
      try { return now - statSync(resolve(dir, ".asend-created-at")).mtimeMs > maxAgeMs; }
      catch { try { return now - statSync(dir).mtimeMs > maxAgeMs; } catch { return false; } }
    });
    if (!stale.length) return;
    const pattern = stale.join("|");
    try {
      execFileSync("powershell.exe", ["-NoProfile", "-Command",
        `Get-CimInstance Win32_Process -Filter "Name='chrome.exe'" | Where-Object { $_.CommandLine -match '(${pattern})' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`,
      ], { stdio: "ignore", timeout: 30000 });
    } catch {}
    for (const name of stale) {
      try { rmSync(resolve(root, name), { recursive: true, force: true }); } catch {}
    }
  } catch {}
}

export async function launchChrome(pagePath, width, height) {
  const url = /^https?:\/\//.test(pagePath) ? pagePath : chromeUrl(pagePath);
  sweepStaleChrome();
  const profile = mkdtempSync(resolve("target/v01-chrome-"));
  try { writeFileSync(resolve(profile, ".asend-created-at"), new Date().toISOString()); } catch {}
  const args = [
    "--headless=new", "--disable-gpu", "--no-sandbox", "--no-first-run",
    "--disable-extensions", "--disable-background-networking", "--remote-debugging-port=0",
    `--user-data-dir=${winPath(profile)}`, `--window-size=${width},${height}`,
    url,
  ];
  const child = spawn(chrome, args, { stdio: ["ignore", "ignore", "pipe"] });
  let stderr = "";
  const port = await new Promise((resolvePort, rejectPort) => {
    const timer = setTimeout(() => rejectPort(new Error("chrome CDP port timeout: " + stderr.slice(0, 600))), 12000);
    child.stderr.on("data", chunk => {
      stderr += chunk.toString();
      const m = stderr.match(/DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)\//);
      if (m) { clearTimeout(timer); resolvePort(Number(m[1])); }
    });
    child.on("exit", code => { clearTimeout(timer); rejectPort(new Error(`chrome exited ${code}: ${stderr.slice(0, 600)}`)); });
  });
  const cdp = await openCdp(port);
  await cdp.send("Runtime.enable");
  await cdp.send("Page.enable");
  await cdp.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
  const close = async () => {
    try { cdp.socket.close(); } catch {}
    try { child.kill("SIGKILL"); } catch {}
    await new Promise(r => setTimeout(r, 100));
    try { rmSync(profile, { recursive: true, force: true }); } catch {}
  };
  return { child, cdp, profile, close };
}

export async function pressKey(cdp, key, code, vk) {
  const domKey = key === "Space" ? " " : key;
  const text = domKey === "Enter" ? "\r" : domKey === " " ? " " : undefined;
  const base = { key: domKey, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk };
  await cdp.send("Input.dispatchKeyEvent", {
    type: "keyDown", ...base, ...(text ? { text, unmodifiedText: text } : {}),
  });
  await cdp.send("Input.dispatchKeyEvent", { type: "keyUp", ...base });
}

export async function clickAt(cdp, x, y) {
  await cdp.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
  await cdp.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 });
  await cdp.send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 });
}

export async function prepareSelectedThread(cdp, draftText = "合成草稿 V01") {
  await cdp.waitFor("document.querySelectorAll('#inbox .thread').length >= 2 && document.querySelectorAll('#timeline .event').length === 0");
  await cdp.evaluate("document.querySelectorAll('#inbox .thread')[0].click()");
  await cdp.waitFor("document.getElementById('timeline').innerText.includes('synthetic-A-048')");
  if (draftText) {
    await cdp.evaluate(`(() => {
      const editor = document.getElementById('send-text');
      editor.focus();
      editor.value = ${JSON.stringify(draftText)};
      editor.dispatchEvent(new Event('input', {bubbles:true}));
    })()`);
    await cdp.waitFor(`window.__calls.some(c => c.method === 'PUT' && c.url.indexOf('/draft') >= 0)`, 2500);
  }
  await cdp.evaluate(`(() => {
    const t = document.getElementById('timeline');
    t.scrollTop = Math.max(0, t.scrollHeight - t.clientHeight - 140);
  })()`);
  await new Promise(r => setTimeout(r, 80));
}

export async function screenshot(cdp, path, width, height) {
  if (width && height) {
    await cdp.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
    await new Promise(r => setTimeout(r, 120));
  }
  const shot = await cdp.send("Page.captureScreenshot", { format: "png", captureBeyondViewport: false });
  writeFileSync(path, Buffer.from(shot.data, "base64"));
}
