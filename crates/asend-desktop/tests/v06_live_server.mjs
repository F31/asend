import { mkdtempSync, rmSync } from "node:fs";
import { resolve } from "node:path";
import { spawn } from "node:child_process";
import { launchChrome } from "./v01_lib.mjs";

const sleep = ms => new Promise(r => setTimeout(r, ms));
const dataDir = mkdtempSync(resolve("target/v06-live-"));
const server = spawn(resolve("target/debug/asend-desktop"), ["serve", "--data-dir", dataDir, "--bind", "127.0.0.1:0"], { stdio: ["ignore", "pipe", "pipe"] });
let browser;
try {
  const base = await new Promise((resolveBase, rejectBase) => {
    let out = "";
    const timer = setTimeout(() => rejectBase(new Error("desktop serve timeout")), 8000);
    server.stdout.on("data", chunk => {
      out += chunk.toString();
      const m = out.match(/asend-desktop listening addr=(http:\/\/127\.0\.0\.1:\d+)/);
      if (m) { clearTimeout(timer); resolveBase(m[1]); }
    });
    server.on("exit", code => { clearTimeout(timer); rejectBase(new Error("desktop serve exited " + code)); });
  });
  const indexHtml = await (await fetch(base + "/")).text();
  const token = indexHtml.match(/name="asend-token" content="([^"]+)"/)?.[1];
  if (!token) throw new Error("token missing");
  const api = async (method, path, body) => {
    const response = await fetch(base + path, {
      method,
      headers: { "X-Asend-Token": token, "Origin": base, "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const data = await response.json().catch(() => null);
    if (!response.ok) throw new Error(`${method} ${path} ${response.status} ${JSON.stringify(data)}`);
    return data;
  };
  const localDomain = "11".repeat(16), localPeer = "12".repeat(16);
  const targetDomain = "21".repeat(16), targetPeer = "22".repeat(16), endpoint = "aa".repeat(32);
  await api("POST", "/api/v1/runtime/trust", { domain: targetDomain, peer: targetPeer, endpoint });
  await api("PUT", `/api/v1/contacts/${targetDomain}/${targetPeer}`, { display_name: "真实联系人" });
  const created = await api("POST", "/api/v1/conversations", {
    operation_id: "v06-live-conversation-1",
    local_domain: localDomain, local_peer: localPeer,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: endpoint,
  });
  await api("POST", "/api/v1/notices", {
    operation_id: "v06-live-notice-1", notice_id: "group-main", base_version: 0,
    conversation_id: created.conversation_id, body: "真实程序群公告：请核对本周安排。",
  });
  if (!indexHtml.includes('class="files-inner"') || !indexHtml.includes('id="notification-events"') || !indexHtml.includes('class="profile-inner"')) throw new Error("embedded V06 markup missing");
  browser = await launchChrome(base, 1440, 900);
  const { cdp } = browser;
  const ready = await cdp.waitFor("document.readyState === 'complete' && document.querySelectorAll('#inbox .thread').length >= 1 && document.getElementById('files') !== null", 15000);
  if (!ready) throw new Error("app did not load in time");
  // Files: honest empty state + share dialog opens over real active conversation.
  await cdp.evaluate("document.getElementById('nav-files').click();");
  await cdp.waitFor("document.getElementById('page-files').hidden === false && document.getElementById('files-summary').textContent.includes('暂无文件任务')", 5000);
  const filesEmpty = await cdp.evaluate("({text:document.getElementById('files').innerText, summary:document.getElementById('files-summary').textContent, secondaryOpen:document.getElementById('files-secondary').open, shareVisible:!!document.getElementById('share-file-button')})");
  const filesCapabilities = await api("GET", "/api/v1/files");
  if (!filesEmpty.text.includes("暂无文件任务") || filesEmpty.secondaryOpen || !filesEmpty.shareVisible) throw new Error("files empty mismatch " + JSON.stringify(filesEmpty));
  if (filesCapabilities.capabilities.pause !== true || filesCapabilities.capabilities.resume !== true || filesCapabilities.capabilities.resume_send !== true) throw new Error("files capabilities mismatch " + JSON.stringify(filesCapabilities));
  await cdp.evaluate("document.getElementById('share-file-button').click();");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '共享文件'", 4000);
  const shareDialog = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, hasPath:!!document.getElementById('file-share-path'), confirmDisabled:document.getElementById('file-share-confirm').disabled})");
  if (!shareDialog.hasPath || !shareDialog.text.includes("发送到当前会话") || !shareDialog.text.includes("已验证端点")) throw new Error("share dialog mismatch " + JSON.stringify(shareDialog));
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(100);
  // Notifications: real pending notice event + shortcuts; legacy edit form hidden.
  await cdp.evaluate("document.getElementById('nav-notifications').click();");
  await cdp.waitFor("document.getElementById('page-notifications').hidden === false && document.getElementById('notification-events').innerText.includes('待我确认')", 6000);
  const notifications = await cdp.evaluate(`(() => ({
    rows: Array.from(document.querySelectorAll('#notification-events .notification-event-row')).map(r => ({ category: r.getAttribute('data-category') || '', shortcut: r.getAttribute('data-shortcut') || '', text: r.innerText })),
    legacyHidden: document.getElementById('notification-legacy').hidden,
    publishVisible: document.getElementById('publish-notice').offsetParent !== null,
    title: document.getElementById('page-title').textContent,
  }))()`);
  if (!notifications.rows.some(r => r.category === "公告" && r.text.includes("真实程序群公告") && r.text.includes("待我确认")) || !notifications.rows.some(r => r.shortcut === "preferences") || !notifications.legacyHidden || notifications.publishVisible) throw new Error("notifications mismatch " + JSON.stringify(notifications));
  await cdp.evaluate(`Array.from(document.querySelectorAll('#notification-events .notification-event-row')).find(r => r.getAttribute('data-category') === '公告').click()`);
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群公告' && document.querySelector('dialog[open]').innerText.includes('真实程序群公告')", 6000);
  const noticeEvent = await cdp.evaluate("({view:document.getElementById('app').getAttribute('data-view'), thread:document.getElementById('thread-name').textContent, dialog:document.querySelector('dialog[open]').innerText})");
  if (noticeEvent.view !== "messages" || noticeEvent.thread !== "真实联系人" || !noticeEvent.dialog.includes("第 1 版")) throw new Error("notice event mismatch " + JSON.stringify(noticeEvent));
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(100);
  // Settings: dialog over messages, layered controls, real save, cancel/close restore.
  await cdp.evaluate("document.getElementById('nav-messages').click();");
  await cdp.waitFor("document.getElementById('page-messages').hidden === false", 3000);
  const messagesTitle = await cdp.evaluate("document.getElementById('page-title').textContent");
  await cdp.evaluate("document.getElementById('nav-settings').click();");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '偏好设置'", 4000);
  const settingsRoot = await cdp.evaluate("({title:document.getElementById('app-dialog-title').textContent, view:document.getElementById('app').getAttribute('data-view'), legacyHidden:document.getElementById('page-settings').hidden})");
  if (settingsRoot.title !== "偏好设置" || settingsRoot.view !== "messages" || !settingsRoot.legacyHidden) throw new Error("settings root mismatch " + JSON.stringify(settingsRoot));
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(e => e.innerText.includes('通知与声音')).click();");
  await cdp.waitFor("!!document.getElementById('settings-pref-notifications')", 3000);
  const prefsInitial = await cdp.evaluate("({checked:document.getElementById('settings-pref-notifications').checked, volume:document.getElementById('settings-pref-volume').value})");
  await cdp.evaluate("(() => { document.getElementById('settings-pref-notifications').click(); const v=document.getElementById('settings-pref-volume'); v.value='41'; v.dispatchEvent(new Event('input',{bubbles:true})); document.getElementById('settings-prefs-cancel').click(); })()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '偏好设置'", 3000);
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(e => e.innerText.includes('通知与声音')).click();");
  await cdp.waitFor("!!document.getElementById('settings-pref-notifications')", 3000);
  const afterCancel = await cdp.evaluate("({checked:document.getElementById('settings-pref-notifications').checked, volume:document.getElementById('settings-pref-volume').value})");
  if (afterCancel.checked !== prefsInitial.checked || afterCancel.volume !== prefsInitial.volume) throw new Error("settings cancel mismatch " + JSON.stringify({ prefsInitial, afterCancel }));
  await cdp.evaluate("(() => { document.getElementById('settings-pref-notifications').click(); const v=document.getElementById('settings-pref-volume'); v.value='41'; v.dispatchEvent(new Event('input',{bubbles:true})); document.getElementById('settings-prefs-save').click(); })()");
  await cdp.waitFor("document.getElementById('settings-prefs-status').textContent.includes('已保存修订 1')", 5000);
  const prefsAfter = await api("GET", "/api/v1/preferences");
  if (prefsAfter.preferences.alerts.notifications_enabled !== false || prefsAfter.preferences.audio.volume !== 41) throw new Error("preferences not persisted " + JSON.stringify(prefsAfter));
  await cdp.evaluate("document.getElementById('settings-back').click();");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '偏好设置'", 3000);
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(e => e.innerText.includes('设备与接力')).click();");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '设备与接力'", 3000);
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(e => e.innerText.includes('打开我的设备')).click();");
  await cdp.waitFor("document.getElementById('page-devices').hidden === false && document.getElementById('device-tab-sync').hidden === false", 4000);
  const deviceFromSettings = await cdp.evaluate("({dialog:!!document.querySelector('dialog[open]'), source:document.getElementById('app').getAttribute('data-devices-source'), sync:!document.getElementById('device-tab-sync').hidden})");
  if (deviceFromSettings.dialog || deviceFromSettings.source !== "settings" || !deviceFromSettings.sync) throw new Error("settings device layer mismatch " + JSON.stringify(deviceFromSettings));
  // Profile entries and hidden legacy admin surfaces.
  await cdp.evaluate("document.getElementById('nav-profile').click();");
  await cdp.waitFor("document.getElementById('page-profile').hidden === false && !!document.querySelector('.profile-inner')", 4000);
  const profile = await cdp.evaluate("({entries:Array.from(document.querySelectorAll('.profile-entry')).map(e => e.id), memberVisible:document.getElementById('member-save').offsetParent !== null, projectionsVisible:document.getElementById('projections').offsetParent !== null, legacyHidden:document.getElementById('profile-legacy').hidden})");
  if (profile.entries.join("|") !== "profile-devices|profile-notifications|profile-settings" || profile.memberVisible || profile.projectionsVisible || !profile.legacyHidden) throw new Error("profile mismatch " + JSON.stringify(profile));
  await cdp.evaluate("document.getElementById('profile-settings').click();");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '偏好设置'", 3000);
  console.log("V06_LIVE_SERVER_RESULT " + JSON.stringify({ ok: true, base, filesEmpty, shareDialog, notifications: { rows: notifications.rows.length, title: notifications.title }, noticeEvent, settingsRoot, prefsInitial, afterCancel, prefsAfter: prefsAfter.preferences, deviceFromSettings, profile }));
} catch (error) {
  console.log("V06_LIVE_SERVER_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error) }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
  try { server.kill("SIGINT"); } catch {}
  await new Promise(r => setTimeout(r, 200));
  try { server.kill("SIGKILL"); } catch {}
  try { rmSync(dataDir, { recursive: true, force: true }); } catch {}
}
