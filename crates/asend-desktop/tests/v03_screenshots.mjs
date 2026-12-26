import { mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { resolve, join } from "node:path";
import { buildV03Page } from "./v03_lib.mjs";
import { launchChrome, screenshot } from "./v01_lib.mjs";

const outDir = resolve(process.argv[2] || "evidence/V03-001");
const prefix = process.argv[3] || "after";
mkdirSync(outDir, { recursive: true });
const sleep = ms => new Promise(r => setTimeout(r, ms));
const viewports = [[1440,900],[1180,800],[1024,768],[760,700]];
let browser;

function latestV02Fixture() {
  const candidates = readdirSync(resolve("target")).filter(name => name.startsWith("v02-")).map(name => resolve("target", name, "fixture.html")).filter(p => { try { return statSync(p).isFile(); } catch { return false; } });
  candidates.sort((a,b) => statSync(b).mtimeMs - statSync(a).mtimeMs);
  for (const file of candidates) {
    const raw = readFileSync(file, "utf8");
    if (raw.includes("const v02 =") && raw.includes("(function () {\n  \"use strict\";")) return raw;
  }
  throw new Error("V02 fixture asset snapshot not found for before capture");
}

function makeBeforePage() {
  const current = buildV03Page();
  const rawCurrent = readFileSync(current.path, "utf8");
  const rawV02 = latestV02Fixture();
  const extract = raw => {
    const style = raw.slice(raw.indexOf("<style>") + 7, raw.indexOf("</style>"));
    const scriptStart = raw.indexOf("<script>") + 8;
    const scriptEnd = raw.lastIndexOf("</script>");
    const script = raw.slice(scriptStart, scriptEnd);
    const appIdx = script.indexOf("(function () {\n  \"use strict\";");
    if (appIdx < 0) throw new Error("app start not found");
    return { style, setup: script.slice(0, appIdx), app: script.slice(appIdx) };
  };
  const cur = extract(rawCurrent);
  const old = extract(rawV02);
  let html = rawCurrent
    .replace(cur.style, () => old.style);
  const scriptStart = html.indexOf("<script>") + 8;
  const scriptEnd = html.lastIndexOf("</script>");
  html = html.slice(0, scriptStart) + cur.setup + old.app + html.slice(scriptEnd);
  const out = resolve(current.dir, "before.html");
  writeFileSync(out, html);
  return out;
}

try {
  if (prefix === "prototype") {
    browser = await launchChrome(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"), 1440, 900);
    const { cdp } = browser;
    await cdp.waitFor("!!document.querySelector('#app .list .item')", 8000);
    await sleep(180);
    for (const [w,h] of viewports) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:w, height:h, deviceScaleFactor:1, mobile:false });
      await sleep(180);
      await screenshot(cdp, resolve(outDir, `prototype-${w}.png`));
    }
  } else {
    const pagePath = prefix === "before" ? makeBeforePage() : buildV03Page().path;
    browser = await launchChrome(pagePath, 1440, 900);
    const { cdp } = browser;
    await cdp.waitFor("document.querySelectorAll('#inbox .thread').length === 3", 8000);
    await sleep(180);
    for (const [w,h] of viewports) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width:w, height:h, deviceScaleFactor:1, mobile:false });
      await sleep(180);
      await screenshot(cdp, resolve(outDir, `${prefix}-${w}.png`));
    }
  }
  console.log("V03_SCREENSHOTS " + JSON.stringify({ ok: true, prefix, outDir }));
} catch (error) {
  console.log("V03_SCREENSHOTS " + JSON.stringify({ ok: false, prefix, error: String(error.message || error) }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
}
