import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { resolve } from "node:path";
import { spawn } from "node:child_process";
import { launchChrome, screenshot } from "./v01_lib.mjs";

const sleep = ms => new Promise(r => setTimeout(r, ms));
const checks = [];
function check(name, condition, detail) {
  checks.push({ name, ok: !!condition, detail });
  if (!condition) throw new Error(name + (detail === undefined ? "" : ": " + (typeof detail === "string" ? detail : JSON.stringify(detail))));
}
function startServer(label) {
  const dataDir = mkdtempSync(resolve("target/v05-nearby-" + label + "-"));
  const child = spawn(resolve("target/debug/asend-desktop"), ["serve", "--data-dir", dataDir, "--bind", "127.0.0.1:0"], { stdio: ["ignore", "pipe", "pipe"] });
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
  return { child, dataDir, ready };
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
const scanner = startServer("scanner");
const responder = startServer("responder");
let browser;
try {
  const [baseA, baseB] = await Promise.all([scanner.ready, responder.ready]);
  const tokenA = (await (await fetch(baseA + "/")).text()).match(/name="asend-token" content="([^"]+)"/)?.[1];
  const tokenB = (await (await fetch(baseB + "/")).text()).match(/name="asend-token" content="([^"]+)"/)?.[1];
  if (!tokenA || !tokenB) throw new Error("session token missing");
  const apiA = apiFor(baseA, tokenA);
  const apiB = apiFor(baseB, tokenB);

  // B is a real desktop runtime with its real UDP discovery responder on the default discovery port.
  let runtimeB;
  try {
    runtimeB = await apiB("POST", "/api/v1/runtime/start", {
      listen: "127.0.0.1:0",
      discover_listen: "0.0.0.0:49214",
      domain: "21".repeat(16),
      peer: "22".repeat(16),
    });
  } catch (error) {
    throw new Error("responder runtime start failed (verify UDP 49214 free): " + error.message);
  }
  check("responder_runtime_running_with_discover_listener", runtimeB.running === true && /^127\.0\.0\.1:\d+$/.test(runtimeB.listen_addr) && runtimeB.data_listen_addr === runtimeB.listen_addr.replace(/:(\d+)$/, (_, p) => ":" + (Number(p) + 1)), { running: runtimeB.running, listen: runtimeB.listen_addr, data: runtimeB.data_listen_addr, endpoint: runtimeB.endpoint_id });
  const responderPort = Number(runtimeB.listen_addr.split(":").pop());
  const beforeA = await apiA("GET", "/api/v1/directory");
  check("scanner_has_no_trusted_devices_before_scan", Array.isArray(beforeA.devices) && beforeA.devices.length === 0, beforeA);

  const outDir = resolve("evidence/V05-LIVE-001");
  mkdirSync(outDir, { recursive: true });
  browser = await launchChrome(baseA, 1440, 900);
  const { cdp } = browser;
  const ready = await cdp.waitFor("document.readyState === 'complete' && !!document.getElementById('directory') && !!document.getElementById('dir-nearby')", 15000);
  check("scanner_ui_ready", ready);
  await cdp.evaluate("document.getElementById('nav-directory').click()");
  await cdp.waitFor("document.querySelectorAll('.dir-category').length === 6", 6000);
  await cdp.evaluate("document.getElementById('dir-nearby').click()");
  const scanned = await cdp.waitFor("document.querySelectorAll('#nearby-list .nearby-item').length === 1 && document.getElementById('nearby-status').textContent.includes('发现 1 台附近设备')", 10000);
  const scanState = await cdp.evaluate(`(() => ({
    status: document.getElementById('nearby-status').textContent,
    scanText: document.getElementById('nearby-scan').textContent,
    scanDisabled: document.getElementById('nearby-scan').disabled,
    items: Array.from(document.querySelectorAll('#nearby-list .nearby-item')).map(card => ({
      address: card.getAttribute('data-address') || '',
      expired: card.getAttribute('data-expired') || '',
      text: card.innerText,
      buttons: Array.from(card.querySelectorAll('button')).map(b => ({ text: b.textContent.trim(), disabled: b.disabled })),
    })),
  }))()`);
  check("ui_real_scan_finds_responder_and_shows_untrusted", scanned && scanState.items.length === 1 && scanState.items[0].text.includes("asend-desktop") && scanState.items[0].text.includes("临时发现 · 未验证") && scanState.items[0].text.includes("不会自动信任") && scanState.status === "发现 1 台附近设备 · 尚未验证，不会自动信任" && scanState.scanText === "重新扫描" && scanState.scanDisabled === false, scanState);
  const item = scanState.items[0];
  const address = item.address;
  const split = address.lastIndexOf(":");
  const host = address.slice(0, split);
  const port = Number(address.slice(split + 1));
  check("ui_nearby_address_uses_real_runtime_control_port", port === responderPort && host.length > 0 && !address.endsWith(":0"), { address, responderPort });
  const instanceMatch = item.text.match(/实例 ([0-9a-f]{32})/);
  check("ui_nearby_instance_matches_real_endpoint_prefix", !!instanceMatch && runtimeB.endpoint_id.startsWith(instanceMatch[1]), { instance: instanceMatch && instanceMatch[1], endpoint: runtimeB.endpoint_id });
  check("ui_nearby_has_fill_and_verify_actions", item.buttons.length === 2 && item.buttons.some(b => b.text === "填入文件发送地址" && !b.disabled) && item.buttons.some(b => b.text === "核验并手动配对" && !b.disabled), item.buttons);
  const afterScanA = await apiA("GET", "/api/v1/directory");
  const runtimeA = await apiA("GET", "/api/v1/runtime");
  check("scan_never_auto_trusts_target", afterScanA.devices.length === 0 && runtimeA.bindings.trusted === 0 && runtimeA.bindings.revoked === 0, { devices: afterScanA.devices, bindings: runtimeA.bindings });
  await screenshot(cdp, resolve(outDir, "nearby-real-scan-1440.png"));

  // Fill file destinations from real candidate, still requiring explicit trust.
  await cdp.evaluate("document.querySelector('#nearby-list .nearby-fill').click()");
  const filled = await cdp.evaluate(`(() => ({
    addr: document.getElementById('file-send-addr').value,
    dataAddr: document.getElementById('file-send-data-addr').value,
    status: document.getElementById('file-send-status').textContent,
  }))()`);
  check("fill_file_addresses_from_real_candidate", filled.addr === address && filled.dataAddr === host + ":" + (port + 1) && filled.status.includes("仍需选择已信任会话"), filled);

  // Verify action enters existing manual pairing UI with source nearby.
  await cdp.evaluate("document.querySelector('#nearby-list .nearby-verify').click()");
  const verifyReady = await cdp.waitFor("document.getElementById('page-devices').hidden === false && document.getElementById('app').getAttribute('data-devices-source') === 'nearby' && document.getElementById('devices-advanced').hidden === false && document.getElementById('connect-code').offsetParent !== null", 5000);
  const verifyState = await cdp.evaluate("({ source:document.getElementById('app').getAttribute('data-devices-source'), advancedHidden:document.getElementById('devices-advanced').hidden, connectVisible:document.getElementById('connect-code').offsetParent !== null, focus:document.activeElement ? document.activeElement.id : '' })");
  check("verify_enters_existing_manual_pairing_workspace", verifyReady && verifyState.source === "nearby" && verifyState.advancedHidden === false && verifyState.connectVisible, verifyState);
  await screenshot(cdp, resolve(outDir, "nearby-verify-pairing-1440.png"));

  // Stop the real responder; broadcast scan now honestly reports zero devices and still no trust.
  const stoppedB = await apiB("POST", "/api/v1/runtime/stop", {});
  check("responder_runtime_stopped", stoppedB.running === false, stoppedB);
  await cdp.evaluate("document.getElementById('nav-directory').click()");
  await cdp.waitFor("document.querySelectorAll('.dir-category').length === 6", 5000);
  await cdp.evaluate("document.getElementById('dir-nearby').click()");
  const emptyScanned = await cdp.waitFor("document.getElementById('nearby-list').innerText.includes('未发现附近设备') && document.getElementById('nearby-status').textContent.includes('发现 0 台附近设备')", 10000);
  const emptyState = await cdp.evaluate("({ status:document.getElementById('nearby-status').textContent, list:document.getElementById('nearby-list').innerText, scanText:document.getElementById('nearby-scan').textContent, scanDisabled:document.getElementById('nearby-scan').disabled })");
  check("ui_empty_real_scan_reports_zero_without_fabrication", emptyScanned && emptyState.list.includes("未发现附近设备") && emptyState.status === "发现 0 台附近设备 · 尚未验证，不会自动信任" && emptyState.scanText === "重新扫描" && emptyState.scanDisabled === false, emptyState);
  const afterEmptyA = await apiA("GET", "/api/v1/directory");
  check("empty_scan_still_never_auto_trusts", afterEmptyA.devices.length === 0, afterEmptyA.devices);
  await screenshot(cdp, resolve(outDir, "nearby-empty-scan-1440.png"));

  console.log("V05_LIVE_NEARBY_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })), baseA, runtimeB, scanState, filled, verifyState, emptyState }));
} catch (error) {
  console.log("V05_LIVE_NEARBY_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
  for (const server of [scanner, responder]) {
    try { server.child.kill("SIGINT"); } catch {}
  }
  await sleep(200);
  for (const server of [scanner, responder]) {
    try { server.child.kill("SIGKILL"); } catch {}
    try { rmSync(server.dataDir, { recursive: true, force: true }); } catch {}
  }
}
