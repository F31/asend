import { mkdirSync } from "node:fs";
import { resolve } from "node:path";
import { buildV05Page } from "./v05_lib.mjs";
import { launchChrome, screenshot } from "./v01_lib.mjs";

const outDir = resolve(process.argv[2] || "evidence/V05-001");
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
    for (const state of ["directory", "devices"]) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:1440, height:900, deviceScaleFactor:1, mobile:false });
      await sleep(100);
      await cdp.evaluate(state === "directory" ? "tab=1; render();" : "tab=2; subpage=0; render();");
      await sleep(160);
      for (const [w,h] of viewports) {
        await cdp.send("Emulation.setDeviceMetricsOverride", { width:w, height:h, deviceScaleFactor:1, mobile:false });
        await sleep(160);
        await screenshot(cdp, resolve(outDir, `prototype-${state}-${w}.png`));
      }
    }
  } else {
    const beforeAssets = resolve("target/v05-before-assets") + "/";
    const pagePath = prefix === "before"
      ? buildV05Page({ assetRoot: beforeAssets }).path
      : buildV05Page().path;
    browser = await launchChrome(pagePath, 1440, 900);
    const { cdp } = browser;
    await cdp.waitFor("document.querySelectorAll('#inbox .thread').length >= 4", 8000);
    await sleep(220);
    await cdp.evaluate("document.getElementById('nav-directory').click();");
    await cdp.waitFor(prefix === "before" ? "document.getElementById('page-directory').hidden === false" : "document.querySelectorAll('.dir-category').length === 6", 6000);
    await sleep(220);
    for (const [w,h] of viewports) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:w, height:h, deviceScaleFactor:1, mobile:false });
      await sleep(180);
      await screenshot(cdp, resolve(outDir, `${prefix}-directory-${w}.png`));
    }
    await cdp.send("Emulation.setDeviceMetricsOverride", { width:1440, height:900, deviceScaleFactor:1, mobile:false });
    await sleep(160);
    await cdp.evaluate("document.getElementById('nav-devices').click();");
    await cdp.waitFor("document.getElementById('page-devices').hidden === false", 5000);
    await sleep(220);
    for (const [w,h] of viewports) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:w, height:h, deviceScaleFactor:1, mobile:false });
      await sleep(180);
      await screenshot(cdp, resolve(outDir, `${prefix}-devices-${w}.png`));
    }
    if (prefix === "after") {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:1440, height:900, deviceScaleFactor:1, mobile:false });
      await sleep(160);
      // nearby discovery
      await cdp.evaluate("document.getElementById('nav-directory').click(); document.getElementById('dir-nearby').click();");
      await cdp.waitFor("document.getElementById('nearby-status').textContent.includes('发现 2 台附近设备')", 5000);
      await sleep(160);
      await screenshot(cdp, resolve(outDir, "after-nearby-1440.png"));
      // contacts dialog
      await cdp.evaluate("document.getElementById('dir-people').click();");
      await cdp.waitFor("!!document.querySelector('dialog[open]')", 3000);
      await sleep(140);
      await screenshot(cdp, resolve(outDir, "after-contacts-dialog-1440.png"));
      await cdp.evaluate("document.getElementById('app-dialog-close').click();");
      await sleep(100);
      // quick send edit/target/preview/confirm/result
      await cdp.evaluate("document.getElementById('nav-devices').click();");
      await sleep(150);
      await cdp.evaluate("document.getElementById('devices-quick-send').click();");
      await cdp.waitFor("!!document.getElementById('quick-send-text')", 4000);
      await cdp.evaluate("(() => { const t=document.getElementById('quick-send-text'); t.value='docker compose up -d --build'; t.dispatchEvent(new Event('input',{bubbles:true})); })()");
      await sleep(120);
      await screenshot(cdp, resolve(outDir, "after-quick-send-edit-1440.png"));
      await cdp.evaluate("document.getElementById('quick-send-next-target').click();");
      await cdp.waitFor("!!document.querySelector('#quick-send-targets .quick-target-row')", 3000);
      await cdp.evaluate(`(() => {
        document.querySelector('#quick-send-targets .quick-target-row').click();
        const set=(id,v)=>{ const el=document.getElementById(id); el.value=v; el.dispatchEvent(new Event('input',{bubbles:true})); };
        set('quick-send-local-domain', ${JSON.stringify("11".repeat(16))});
        set('quick-send-local-peer', ${JSON.stringify("12".repeat(16))});
        set('quick-send-addr', '127.0.0.1:49311');
      })()`);
      await sleep(140);
      await screenshot(cdp, resolve(outDir, "after-quick-send-target-1440.png"));
      await cdp.evaluate("document.getElementById('quick-send-next-preview').click();");
      await cdp.waitFor("!!document.getElementById('quick-send-preview')", 3000);
      await sleep(140);
      await screenshot(cdp, resolve(outDir, "after-quick-send-preview-1440.png"));
      await cdp.evaluate("document.getElementById('quick-send-next-confirm').click();");
      await cdp.waitFor("!!document.getElementById('quick-send-confirm')", 3000);
      await sleep(140);
      await screenshot(cdp, resolve(outDir, "after-quick-send-confirm-1440.png"));
      await cdp.evaluate("document.getElementById('quick-send-confirm').click();");
      await cdp.waitFor("!!document.getElementById('quick-send-done')", 5000);
      await sleep(140);
      await screenshot(cdp, resolve(outDir, "after-quick-send-result-1440.png"));
      await cdp.evaluate("document.getElementById('quick-send-done').click();");
      await sleep(140);
      // receive dialog
      await cdp.evaluate("document.getElementById('tab-records').click();");
      await sleep(150);
      const relayId = await cdp.evaluate("window.__v05.relayId");
      await cdp.evaluate(`document.querySelector('#devices-records .relay-record-row[data-message-id="${relayId}"]').click()`);
      await cdp.waitFor("!!document.querySelector('dialog[open]')", 3000);
      await sleep(140);
      await screenshot(cdp, resolve(outDir, "after-relay-receive-1440.png"));
      await cdp.evaluate("document.getElementById('app-dialog-close').click();");
      await sleep(120);
      // advanced settings
      await cdp.evaluate("document.getElementById('tab-devices').click(); document.getElementById('devices-advanced-toggle').click();");
      await sleep(180);
      await cdp.evaluate("document.getElementById('devices-advanced').scrollIntoView({block:'start'});");
      await sleep(140);
      await screenshot(cdp, resolve(outDir, "after-devices-advanced-1440.png"));
    }
  }
  console.log("V05_SCREENSHOTS " + JSON.stringify({ ok: true, prefix, outDir }));
} catch (error) {
  console.log("V05_SCREENSHOTS " + JSON.stringify({ ok: false, prefix, error: String(error.message || error) }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
}
