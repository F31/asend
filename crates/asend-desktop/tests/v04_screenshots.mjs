import { mkdirSync } from "node:fs";
import { resolve } from "node:path";
import { buildV04Page } from "./v04_lib.mjs";
import { launchChrome, screenshot } from "./v01_lib.mjs";

const outDir = resolve(process.argv[2] || "evidence/V04-001");
const prefix = process.argv[3] || "after";
mkdirSync(outDir, { recursive: true });
const sleep = ms => new Promise(r => setTimeout(r, ms));
const viewports = [[1440,900],[1180,800],[1024,768],[760,700]];
let browser;

try {
  if (prefix === "prototype") {
    browser = await launchChrome(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"), 1440, 900);
    const { cdp } = browser;
    await cdp.waitFor("!!document.querySelector('main header') && !!document.querySelector('.side .entry')", 8000);
    await sleep(220);
    for (const [w,h] of viewports) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:w, height:h, deviceScaleFactor:1, mobile:false });
      await sleep(180);
      await screenshot(cdp, resolve(outDir, `prototype-${w}.png`));
    }
  } else {
    const beforeAssets = resolve("target/v04-before-assets") + "/";
    const pagePath = prefix === "before"
      ? buildV04Page({ assetRoot: beforeAssets }).path
      : buildV04Page().path;
    browser = await launchChrome(pagePath, 1440, 900);
    const { cdp } = browser;
    await cdp.waitFor("document.querySelectorAll('#inbox .thread').length >= 8", 8000);
    await cdp.waitFor(prefix === "before"
      ? "document.getElementById('participant').innerText.includes('群成员')"
      : "!!document.querySelector('#info-members .member-chip') && document.getElementById('notice-strip').hidden === false", 8000);
    await sleep(220);
    for (const [w,h] of viewports) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:w, height:h, deviceScaleFactor:1, mobile:false });
      await sleep(200);
      await screenshot(cdp, resolve(outDir, `${prefix}-${w}.png`));
    }
    if (prefix === "after") {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:1440, height:900, deviceScaleFactor:1, mobile:false });
      await sleep(200);
      await cdp.evaluate("document.getElementById('notice-strip').click()");
      await cdp.waitFor("!!document.querySelector('dialog[open]')", 3000);
      await sleep(160);
      await screenshot(cdp, resolve(outDir, "after-notice-detail-1440.png"));
      await cdp.evaluate("document.getElementById('app-dialog-close').click()");
      await sleep(120);
      await cdp.evaluate("document.getElementById('info-members-all').click()");
      await cdp.waitFor("!!document.querySelector('dialog[open]')", 3000);
      await sleep(160);
      await screenshot(cdp, resolve(outDir, "after-members-1440.png"));
      await cdp.evaluate("document.getElementById('app-dialog-close').click()");
      await sleep(120);
      await cdp.evaluate("document.getElementById('info-manage').click()");
      await cdp.waitFor("!!document.querySelector('dialog[open]')", 3000);
      await sleep(160);
      await screenshot(cdp, resolve(outDir, "after-manage-1440.png"));
      await cdp.evaluate("document.getElementById('app-dialog-close').click()");
      await sleep(120);
      const directCid = await cdp.evaluate("window.__v04.cids.D");
      await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${directCid}"]').click()`);
      await cdp.waitFor("!!document.querySelector('#info-note input')", 4000);
      await sleep(160);
      await screenshot(cdp, resolve(outDir, "after-contact-1440.png"));
    }
  }
  console.log("V04_SCREENSHOTS " + JSON.stringify({ ok: true, prefix, outDir }));
} catch (error) {
  console.log("V04_SCREENSHOTS " + JSON.stringify({ ok: false, prefix, error: String(error.message || error) }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
}
