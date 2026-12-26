import { mkdirSync } from "node:fs";
import { resolve } from "node:path";
import { buildV02Page, V02_BASELINE_REF } from "./v02_lib.mjs";
import { launchChrome, screenshot } from "./v01_lib.mjs";

const outDir = resolve(process.argv[2] || "evidence/V02-001");
const prefix = process.argv[3] || "after";
mkdirSync(outDir, { recursive: true });
const sleep = ms => new Promise(r => setTimeout(r, ms));
const viewports = [[1440,900],[1180,800],[1024,768],[760,700]];
let browser;
try {
  if (prefix === "prototype") {
    browser = await launchChrome(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"), 1440, 900);
    const { cdp } = browser;
    await cdp.waitFor("!!document.querySelector('#app .list .item')", 8000);
    await sleep(200);
    for (const [w,h] of viewports) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:w, height:h, deviceScaleFactor:1, mobile:false });
      await sleep(180);
      await screenshot(cdp, resolve(outDir, `prototype-${w}.png`));
    }
  } else {
    const { path, dir } = buildV02Page(prefix === "before" ? { ref: V02_BASELINE_REF } : {});
    browser = await launchChrome(path, 1440, 900);
    const { cdp } = browser;
    await cdp.waitFor("document.querySelectorAll('#inbox .thread').length >= 9", 8000);
    await sleep(150);
    await cdp.evaluate("Array.from(document.querySelectorAll('#inbox .thread')).find(r => r.innerText.includes('路线图已经整理好啦')).click()");
    await cdp.waitFor("document.getElementById('timeline').innerText.includes('复制我')", 5000);
    await sleep(220);
    for (const [w,h] of viewports) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:w, height:h, deviceScaleFactor:1, mobile:false });
      await sleep(200);
      await screenshot(cdp, resolve(outDir, `${prefix}-${w}.png`));
    }
  }
  console.log("V02_SCREENSHOTS " + JSON.stringify({ ok: true, prefix, outDir }));
} catch (error) {
  console.log("V02_SCREENSHOTS " + JSON.stringify({ ok: false, prefix, error: String(error.message || error) }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
}
