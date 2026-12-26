import { mkdirSync } from "node:fs";
import { resolve } from "node:path";
import { buildV06Page } from "./v06_lib.mjs";
import { launchChrome, screenshot } from "./v01_lib.mjs";

const outDir = resolve(process.argv[2] || "evidence/V06-001");
const prefix = process.argv[3] || "after";
mkdirSync(outDir, { recursive: true });
const sleep = ms => new Promise(r => setTimeout(r, ms));
const viewports = [[1440,900],[1180,800],[1024,768],[760,700]];
let browser;

try {
  if (prefix === "prototype") {
    browser = await launchChrome(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"), 1440, 900);
    const { cdp } = browser;
    await cdp.waitFor("!!document.querySelector('main header')", 8000);
    for (const state of ["files", "notifications", "settings"]) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:1440, height:900, deviceScaleFactor:1, mobile:false });
      await sleep(100);
      if (state === "files") await cdp.evaluate("if (document.querySelector('.overlay')) document.querySelector('.overlay').remove(); tab=3; render();");
      if (state === "notifications") await cdp.evaluate("if (document.querySelector('.overlay')) document.querySelector('.overlay').remove(); tab=4; render();");
      if (state === "settings") await cdp.evaluate("if (document.querySelector('.overlay')) document.querySelector('.overlay').remove(); tab=0; render(); settings();");
      await sleep(160);
      for (const [w,h] of viewports) {
        await cdp.send("Emulation.setDeviceMetricsOverride", { width:w, height:h, deviceScaleFactor:1, mobile:false });
        await sleep(160);
        await screenshot(cdp, resolve(outDir, `prototype-${state}-${w}.png`));
      }
    }
  } else {
    const beforeAssets = resolve("target/v06-before-assets") + "/";
    const pagePath = prefix === "before"
      ? buildV06Page({ assetRoot: beforeAssets }).path
      : buildV06Page().path;
    browser = await launchChrome(pagePath, 1440, 900);
    const { cdp } = browser;
    await cdp.waitFor("document.querySelectorAll('#inbox .thread').length >= 2 && document.querySelectorAll('#files .file-task').length >= 4", 8000);
    await sleep(220);
    await cdp.evaluate("document.getElementById('nav-files').click();");
    await cdp.waitFor("document.getElementById('page-files').hidden === false", 5000);
    await sleep(220);
    for (const [w,h] of viewports) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:w, height:h, deviceScaleFactor:1, mobile:false });
      await sleep(180);
      await screenshot(cdp, resolve(outDir, `${prefix}-files-${w}.png`));
    }
    await cdp.send("Emulation.setDeviceMetricsOverride", { width:1440, height:900, deviceScaleFactor:1, mobile:false });
    await sleep(160);
    await cdp.evaluate("document.getElementById('nav-notifications').click();");
    await cdp.waitFor("document.getElementById('page-notifications').hidden === false", 5000);
    await sleep(220);
    for (const [w,h] of viewports) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:w, height:h, deviceScaleFactor:1, mobile:false });
      await sleep(180);
      await screenshot(cdp, resolve(outDir, `${prefix}-notifications-${w}.png`));
    }
    await cdp.send("Emulation.setDeviceMetricsOverride", { width:1440, height:900, deviceScaleFactor:1, mobile:false });
    await sleep(160);
    await cdp.evaluate("document.getElementById('nav-messages').click();");
    await sleep(120);
    await cdp.evaluate("document.getElementById('nav-settings').click();");
    await cdp.waitFor(prefix === "before" ? "document.getElementById('page-settings').hidden === false" : "!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '偏好设置'", 4000);
    await sleep(200);
    for (const [w,h] of viewports) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:w, height:h, deviceScaleFactor:1, mobile:false });
      await sleep(180);
      await screenshot(cdp, resolve(outDir, `${prefix}-settings-${w}.png`));
    }
    if (prefix === "after") {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:1440, height:900, deviceScaleFactor:1, mobile:false });
      await sleep(140);
      await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(e => e.innerText.includes('通知与声音')).click();");
      await cdp.waitFor("!!document.getElementById('settings-pref-notifications')", 3000);
      await sleep(150);
      await screenshot(cdp, resolve(outDir, "after-settings-notifications-1440.png"));
      await cdp.evaluate("document.getElementById('app-dialog-close').click();");
      await sleep(120);
      // file task dialog
      await cdp.evaluate("document.getElementById('nav-files').click();");
      await sleep(150);
      await cdp.evaluate("document.querySelector('#files .file-task').click();");
      await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '文件任务'", 3000);
      await sleep(140);
      await screenshot(cdp, resolve(outDir, "after-file-task-dialog-1440.png"));
      await cdp.evaluate("document.getElementById('app-dialog-close').click();");
      await sleep(120);
      await cdp.evaluate("document.getElementById('share-file-button').click();");
      await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '共享文件'", 3000);
      await sleep(140);
      await screenshot(cdp, resolve(outDir, "after-share-file-dialog-1440.png"));
      await cdp.evaluate("document.getElementById('app-dialog-close').click();");
      await sleep(120);
      // group notice editor dialog
      await cdp.evaluate("document.getElementById('nav-messages').click();");
      await sleep(140);
      const gid = await cdp.evaluate("window.__v06.cids.G");
      await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${gid}"]').click();`);
      await cdp.waitFor("!!document.querySelector('#info-manage')", 5000);
      await cdp.evaluate("document.getElementById('info-manage').click();");
      await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '群管理'", 3000);
      await cdp.evaluate("document.getElementById('manage-publish').click();");
      await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '发布或更正公告'", 3000);
      await sleep(150);
      await screenshot(cdp, resolve(outDir, "after-notice-editor-dialog-1440.png"));
      await cdp.evaluate("document.getElementById('app-dialog-close').click();");
      await sleep(100);
      // profile
      await cdp.evaluate("document.getElementById('nav-profile').click();");
      await cdp.waitFor("document.getElementById('page-profile').hidden === false", 3000);
      await sleep(160);
      await screenshot(cdp, resolve(outDir, "after-profile-1440.png"));
    }
  }
  console.log("V06_SCREENSHOTS " + JSON.stringify({ ok: true, prefix, outDir }));
} catch (error) {
  console.log("V06_SCREENSHOTS " + JSON.stringify({ ok: false, prefix, error: String(error.message || error) }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
}
