import { mkdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { buildV01Page, launchChrome, chromeUrl, clickAt, prepareSelectedThread, screenshot, V01_BASELINE_REF } from "./v01_lib.mjs";

const outDir = resolve(process.argv[2] || "evidence/V01-001");
const prefix = process.argv[3] || "after";
mkdirSync(outDir, { recursive: true });
const sleep = ms => new Promise(r => setTimeout(r, ms));

async function capturePrototype(browser) {
  const { cdp } = browser;
  await cdp.waitFor("!!document.querySelector('button[aria-label=\"新建\"]')");
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await sleep(120);
  await cdp.evaluate("document.querySelector('button[aria-label=\"新建\"]').click()");
  await cdp.waitFor("!!document.querySelector('.dialog')");
  await sleep(120);
  await screenshot(cdp, resolve(outDir, "prototype-1440.png"));
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 760, height: 700, deviceScaleFactor: 1, mobile: false });
  await sleep(180);
  await screenshot(cdp, resolve(outDir, "prototype-760.png"));
}

async function clickPlus(cdp) {
  const plus = await cdp.evaluate("(() => { const r = document.getElementById('add-device').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()");
  await clickAt(cdp, plus.x, plus.y);
}

async function captureApp(browser) {
  const { cdp } = browser;
  await prepareSelectedThread(cdp);
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await sleep(120);
  await cdp.evaluate("document.getElementById('back-to-list').click()");
  await sleep(100);
  await clickPlus(cdp);
  await sleep(300);
  await screenshot(cdp, resolve(outDir, `${prefix}-1440.png`));
  // Reset to the message list at 760 for a clean same-state capture.
  await cdp.evaluate("if (document.querySelector('dialog[open]')) document.getElementById('app-dialog-close').click()");
  await cdp.evaluate("document.getElementById('nav-messages').click()");
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 760, height: 700, deviceScaleFactor: 1, mobile: false });
  await sleep(220);
  await cdp.evaluate("document.getElementById('back-to-list').click()");
  await sleep(120);
  await clickPlus(cdp);
  await sleep(300);
  await screenshot(cdp, resolve(outDir, `${prefix}-760.png`));
}

let browser;
try {
  if (prefix === "prototype") {
    const protoDir = await import("node:fs").then(m => m.mkdtempSync(resolve("target/v01-proto-")));
    browser = await launchChrome(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"), 1440, 900);
    await capturePrototype(browser);
  } else {
    const { path, dir } = buildV01Page(prefix === "before" ? { ref: V01_BASELINE_REF } : {});
    browser = await launchChrome(path, 1440, 900);
    await captureApp(browser);
  }
  console.log("V01_SCREENSHOTS " + JSON.stringify({ ok: true, prefix, outDir }));
} catch (error) {
  console.log("V01_SCREENSHOTS " + JSON.stringify({ ok: false, prefix, error: String(error.message || error) }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
}
