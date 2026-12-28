import { spawn, spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import net from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const chrome = process.env.CHROME_PATH || "/mnt/c/Program Files/Google/Chrome/Application/chrome.exe";
const winPath = p => {
  const m = resolve(p).match(/^\/mnt\/([a-z])\/(.*)$/i);
  return chrome.toLowerCase().endsWith(".exe") && m
    ? `${m[1].toUpperCase()}:\\${m[2].split("/").join("\\")}`
    : resolve(p);
};
function startServer(label) {
  const dataDir = mkdtempSync(join(tmpdir(), `asend-live-${label}-`));
  const child = spawn(resolve("target/debug/asend-desktop"), ["serve", "--data-dir", dataDir, "--bind", "127.0.0.1:0"], { stdio: ["ignore", "pipe", "pipe"] });
  let stdout = "";
  return new Promise((resolveServer, reject) => {
    const timer = setTimeout(() => reject(new Error(`${label} server start timeout`)), 8000);
    child.stdout.on("data", chunk => {
      stdout += chunk.toString();
      const match = stdout.match(/asend-desktop listening addr=(http:\/\/127\.0\.0\.1:\d+)/);
      if (match) { clearTimeout(timer); resolveServer({ child, dataDir, base: match[1] }); }
    });
    child.on("exit", code => { clearTimeout(timer); reject(new Error(`${label} server exited ${code}`)); });
  });
}
// Reap Chrome instances left behind by a harness that died without cleanup (e.g. WSL panic).
// Entries younger than maxAgeMs are left alone so concurrent live-browser runs are not disturbed.
function sweepStaleLiveBrowserChrome(maxAgeMs = 30 * 60 * 1000) {
  try {
    const root = "/mnt/c/tmp";
    const now = Date.now();
    // Age comes from the immutable `.asend-created-at` marker written at launch: a still-running
    // orphan rewrites `Local State`, refreshing the profile directory mtime and hiding itself.
    const stale = readdirSync(root).filter(name => {
      if (!name.startsWith("asend-live-browser-")) return false;
      const dir = join(root, name);
      try { return now - statSync(join(dir, ".asend-created-at")).mtimeMs > maxAgeMs; }
      catch { try { return now - statSync(dir).mtimeMs > maxAgeMs; } catch { return false; } }
    });
    if (!stale.length) return;
    const ps = `Get-CimInstance Win32_Process -Filter "Name='chrome.exe'" | Where-Object { $_.CommandLine -match '(${stale.join("|")})' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`;
    try { spawnSync("powershell.exe", ["-NoProfile", "-Command", ps], { stdio: "ignore", timeout: 30000 }); } catch {}
    for (const name of stale) {
      try { rmSync(join(root, name), { recursive: true, force: true }); } catch {}
    }
  } catch {}
}
const tokenFor = async base => (await (await fetch(base + "/")).text()).match(/name="asend-token" content="([^"]+)"/)?.[1];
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

const sleep = ms => new Promise(resolveSleep => setTimeout(resolveSleep, ms));
async function openCdp(port) {
  let target;
  for (let attempt = 0; attempt < 80; attempt += 1) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = targets.find(item => item.type === "page" && item.webSocketDebuggerUrl);
      if (target) break;
    } catch {}
    await sleep(100);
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
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.text || "evaluate failed");
    return result.result?.value;
  };
  const waitFor = async (expression, timeoutMs = 10000) => {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      if (await evaluate(expression)) return true;
      await sleep(100);
    }
    return false;
  };
  return { socket, send, evaluate, waitFor };
}

const serverA = await startServer("a");
const serverB = await startServer("b");
sweepStaleLiveBrowserChrome();
const profileDir = mkdtempSync("/mnt/c/tmp/asend-live-browser-");
try { writeFileSync(join(profileDir, ".asend-created-at"), new Date().toISOString()); } catch {}
let filePath;
try {
  const tokenA = await tokenFor(serverA.base);
  const tokenB = await tokenFor(serverB.base);
  if (!tokenA || !tokenB) throw new Error("session token missing");
  const apiA = apiFor(serverA.base, tokenA);
  const apiB = apiFor(serverB.base, tokenB);
  const localDomain = "11".repeat(16), localPeer = "12".repeat(16);
  const targetDomain = "21".repeat(16), targetPeer = "22".repeat(16);
  const inviteA = await apiA("POST", "/api/v1/connect/invite", { domain: localDomain, peer: localPeer });
  const inviteB = await apiB("POST", "/api/v1/connect/invite", { domain: targetDomain, peer: targetPeer });
  await apiA("POST", "/api/v1/runtime/trust", { domain: targetDomain, peer: targetPeer, endpoint: inviteB.endpoint_id });
  await apiB("POST", "/api/v1/runtime/trust", { domain: localDomain, peer: localPeer, endpoint: inviteA.endpoint_id });
  const runtimeB = await apiB("POST", "/api/v1/runtime/start", { listen: "127.0.0.1:0", domain: targetDomain, peer: targetPeer });
  const created = await apiA("POST", "/api/v1/conversations", {
    operation_id: "live-browser-conversation-1",
    local_domain: localDomain, local_peer: localPeer,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
  });
  const conversationId = created.conversation_id;
  for (let index = 1; index <= 101; index += 1) {
    await apiA("POST", "/api/v1/messages/send", {
      operation_id: `live-history-${String(index).padStart(3, "0")}`,
      local_domain: localDomain, local_peer: localPeer, conversation_id: conversationId,
      addr: runtimeB.listen_addr, target_domain: targetDomain, target_peer: targetPeer,
      target_endpoint: inviteB.endpoint_id, delivery: 2,
      text: `history-message-${String(index).padStart(3, "0")}`,
    });
  }
  filePath = join(serverA.dataDir, "live-file.txt");
  writeFileSync(filePath, "live-file-content");
  const sentFile = await apiA("POST", "/api/v1/files/send", {
    operation_id: "live-file-send-1",
    local_domain: localDomain, local_peer: localPeer, conversation_id: conversationId,
    addr: runtimeB.listen_addr, data_addr: runtimeB.data_listen_addr,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
    path: filePath,
  });
  await apiB("POST", "/api/v1/files/conversation", { transfer_id: sentFile.transfer_id, conversation_id: conversationId });
  await apiB("PUT", `/api/v1/contacts/${localDomain}/${localPeer}`, { display_name: "真实浏览器联系人" });
  await apiB("PUT", `/api/v1/conversations/${conversationId}/draft`, { text: "真实浏览器草稿" });

  const outDir = resolve(process.env.ASEND_LIVE_OUT || "evidence/UI-GUIDE-FINAL-001");
  mkdirSync(outDir, { recursive: true });
  const shotPath = process.env.ASEND_LIVE_SCREENSHOT || resolve(outDir, "live-browser.png");
  const result = spawnSync(chrome, [
    "--headless=new", "--disable-gpu", "--no-sandbox", "--no-first-run", "--disable-extensions",
    `--user-data-dir=${winPath(join(profileDir, "profile"))}`,
    "--window-size=1280,800", "--virtual-time-budget=10000",
    `--screenshot=${winPath(shotPath)}`, "--dump-dom", serverB.base + "/",
  ], { encoding: "utf8", timeout: 45000, maxBuffer: 20 * 1024 * 1024 });
  if (result.error) throw result.error;
  const dom = result.stdout || "";
  const olderButton = dom.match(/<button[^>]*id="load-older"[^>]*>/)?.[0] || "";
  const assertions = {
    contactTitle: dom.includes("真实浏览器联系人"),
    draftVisible: dom.includes("真实浏览器草稿"),
    inboxCount: dom.includes("会话 1 · 未读消息 101"),
    detailMember: dom.includes("成员 真实浏览器联系人"),
    historyLatest: dom.includes("history-message-101"),
    historyFirstPageBoundary: !dom.includes("history-message-001"),
    olderButtonVisible: olderButton.length > 0 && !/\bhidden\b/.test(olderButton),
    fileDirection: /<button[^>]*class="file-task file-row state-SAVED"[^>]*>[\s\S]*?接收[\s\S]*?保存证据 有[\s\S]*?<\/button>/.test(dom),
    fileSaved: dom.includes("SAVED") && dom.includes("保存证据 有"),
    fileEvent: dom.includes("文件事件") && dom.includes("· 接收 · SAVED ·"),
    sharedFileDetail: dom.includes('id="info-files"') && dom.includes('data-transfer-id="' + sentFile.transfer_id + '"'),
    noRawError: !dom.includes("读取失败"),
  };
  console.log(JSON.stringify({ assertions, exit: result.status, screenshot: shotPath }));
  if (!Object.values(assertions).every(Boolean)) {
    console.error(dom.slice(0, 6000));
    process.exitCode = 1;
  }

  let chromeStderr = "";
  const interactive = spawn(chrome, [
    "--headless=new", "--disable-gpu", "--no-sandbox", "--no-first-run", "--disable-extensions",
    "--remote-debugging-port=0",
    `--user-data-dir=${winPath(join(profileDir, "cdp-profile"))}`,
    "--window-size=1280,800", serverB.base + "/",
  ], { stdio: ["ignore", "ignore", "pipe"] });
  const debugPort = await new Promise((resolvePort, rejectPort) => {
    const timer = setTimeout(() => rejectPort(new Error("chrome CDP port timeout: " + chromeStderr.slice(0, 500))), 8000);
    interactive.stderr.on("data", chunk => {
      chromeStderr += chunk.toString();
      const match = chromeStderr.match(/DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)\//);
      if (match) { clearTimeout(timer); resolvePort(Number(match[1])); }
    });
    interactive.on("exit", code => { clearTimeout(timer); rejectPort(new Error(`chrome exited ${code}: ${chromeStderr.slice(0, 500)}`)); });
  });
  let cdp;
  try {
    cdp = await openCdp(debugPort);
    await cdp.send("Runtime.enable");
    await cdp.send("Page.enable");
    await cdp.send("Accessibility.enable");
    await cdp.waitFor("document.getElementById('inbox') && document.getElementById('inbox').innerText.includes('真实浏览器联系人')", 12000);
    await cdp.waitFor("document.getElementById('load-older') && !document.getElementById('load-older').hidden && document.getElementById('timeline').innerText.includes('history-message-101')", 12000);
    const axTree = await cdp.send("Accessibility.getFullAXTree");
    const axNames = axTree.nodes.map(node => node.name?.value).filter(Boolean);
    const axBefore = {
      loadOlderButton: axNames.includes("加载更早消息"),
      filesNav: axNames.includes("文件"),
      settingsNav: axNames.includes("设置"),
    };
    await cdp.send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 800, deviceScaleFactor: 2, mobile: false });
    const highDpi = await cdp.evaluate("({ ratio: window.devicePixelRatio, overflow: document.documentElement.scrollWidth > window.innerWidth })");
    const highDpiShot = await cdp.send("Page.captureScreenshot", { format: "png" });
    writeFileSync(resolve(outDir, "live-browser-highdpi.png"), Buffer.from(highDpiShot.data, "base64"));
    await cdp.send("Emulation.clearDeviceMetricsOverride");
    await cdp.evaluate("document.getElementById('load-older').click()");
    const olderLoaded = await cdp.waitFor("document.getElementById('timeline').innerText.includes('history-message-001')", 10000);
    const afterOlder = await cdp.evaluate("({ count: document.querySelectorAll('#timeline .event').length, hidden: document.getElementById('load-older').hidden, latest: document.getElementById('timeline').innerText.includes('history-message-101') })");
    await cdp.evaluate("document.getElementById('nav-files').click()");
    const filesVisible = await cdp.waitFor("document.getElementById('page-files').hidden === false && document.querySelectorAll('#files .file-task').length >= 1", 5000);
    await cdp.evaluate("document.getElementById('files-secondary').open = true;");
    const fileEventsVisible = await cdp.waitFor("document.getElementById('files-events').innerText.includes('SAVED')", 5000);
    await cdp.evaluate("document.querySelector('#files .file-task').click()");
    const fileDialogVisible = await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '文件任务' && document.querySelector('dialog[open]').innerText.includes('文件任务')", 3000);
    const fileDialog = await cdp.evaluate("document.querySelector('dialog[open]') ? document.querySelector('dialog[open]').innerText : ''");
    await cdp.evaluate("document.getElementById('app-dialog-close').click()");
    await cdp.evaluate("document.getElementById('nav-messages').click()");
    const messagesVisible = await cdp.waitFor("document.getElementById('page-messages').hidden === false", 5000);
    const interactions = {
      axLoadOlder: axBefore.loadOlderButton,
      axFilesNav: axBefore.filesNav,
      axSettingsNav: axBefore.settingsNav,
      highDpiRatio2: highDpi.ratio === 2,
      highDpiNoHorizontalOverflow: highDpi.overflow === false,
      olderClickLoadedFirst: olderLoaded && afterOlder.count === 101 && afterOlder.latest,
      olderButtonHiddenAfter: afterOlder.hidden === true,
      filesNavVisible: filesVisible,
      fileEventsVisible,
      fileDialogVisible: fileDialogVisible && fileDialog.includes("保存证据 有") && fileDialog.includes("方向：接收"),
      messagesNavVisible: messagesVisible,
    };
    console.log(JSON.stringify({ interactions, highDpiScreenshot: resolve(outDir, "live-browser-highdpi.png") }));
    if (!Object.values(interactions).every(Boolean)) process.exitCode = 1;
  } finally {
    try { cdp?.socket.close(); } catch {}
    interactive.kill("SIGKILL");
  }
} finally {
  for (const server of [serverA, serverB]) server.child.kill("SIGINT");
  setTimeout(() => {
    try {
      rmSync(serverA.dataDir, { recursive: true, force: true });
      rmSync(serverB.dataDir, { recursive: true, force: true });
      rmSync(profileDir, { recursive: true, force: true });
    } catch {}
  }, 300);
}
