import { resolve } from "node:path";
import { buildV04Page } from "./v04_lib.mjs";
import { launchChrome } from "./v01_lib.mjs";

const sleep = ms => new Promise(r => setTimeout(r, ms));
const measureGroup = `(() => {
  const q = s => document.querySelector(s);
  const info = q('#thread-info') || q('#app').lastElementChild;
  const infoRect = info.getBoundingClientRect();
  const head = q('#thread-info .info-head') || q('article header');
  const strip = q('#notice-strip') || q('main .notice');
  const ncs = getComputedStyle(strip);
  const nr = strip.getBoundingClientRect();
  const entry = q('#info-announcement') || q('article .entry');
  const ecs = getComputedStyle(entry);
  const er = entry.getBoundingClientRect();
  const grid = q('#info-members .member-grid') || q('article .people');
  const gr = grid.getBoundingClientRect();
  return {
    panelWidth: infoRect.width,
    headHeight: head.getBoundingClientRect().height,
    strip: {
      width: nr.width, height: nr.height, padding: ncs.padding, margin: ncs.margin,
      borderRadius: ncs.borderRadius, background: ncs.backgroundColor, color: ncs.color,
      fontSize: ncs.fontSize, display: ncs.display,
    },
    entry: {
      height: er.height, padding: ecs.padding, gap: ecs.gap,
      borderRadius: ecs.borderRadius, minHeight: ecs.minHeight,
    },
    grid: { height: gr.height, top: gr.top },
  };
})()`;

const proto = await launchChrome(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"), 1440, 900);
const appPage = buildV04Page();
const app = await launchChrome(appPage.path, 1440, 900);
try {
  await proto.cdp.waitFor("!!document.querySelector('article .entry') && !!document.querySelector('main .notice')", 8000);
  await app.cdp.waitFor("!!document.querySelector('#info-members .member-chip') && document.getElementById('notice-strip').hidden === false", 8000);
  await sleep(200);
  const p1440 = await proto.cdp.evaluate(measureGroup);
  const a1440 = await app.cdp.evaluate(measureGroup);
  for (const browser of [proto, app]) {
    await browser.cdp.send("Emulation.setDeviceMetricsOverride", { width: 1180, height: 800, deviceScaleFactor: 1, mobile: false });
  }
  await sleep(220);
  const pWidths = await proto.cdp.evaluate("({panel:document.getElementById('app').lastElementChild.getBoundingClientRect().width, rail:document.getElementById('app').firstElementChild.getBoundingClientRect().width})");
  const aWidths = await app.cdp.evaluate("({panel:document.getElementById('thread-info').getBoundingClientRect().width, rail:document.querySelector('.rail').getBoundingClientRect().width})");
  const eq = (x, y) => JSON.stringify(x) === JSON.stringify(y);
  const checks = {
    panelWidth1440: Math.abs(p1440.panelWidth - a1440.panelWidth) <= 2 && a1440.panelWidth === 278,
    panelWidth1180: Math.abs(pWidths.panel - aWidths.panel) <= 2 && aWidths.panel === 248,
    headHeight: Math.abs(p1440.headHeight - a1440.headHeight) <= 1,
    noticeStripStyle: eq(p1440.strip, a1440.strip),
    noticeStripHeight: Math.abs(p1440.strip.height - a1440.strip.height) <= 1,
    entryStyle: eq(p1440.entry, a1440.entry),
    entryHeight: Math.abs(p1440.entry.height - a1440.entry.height) <= 1,
    memberGridHeight: Math.abs(p1440.grid.height - a1440.grid.height) <= 2,
    memberGridAnchor: Math.abs(p1440.grid.top - a1440.grid.top) <= 4,
  };
  console.log("V04_VISUAL_METRICS " + JSON.stringify({ ok: Object.values(checks).every(Boolean), checks, prototype: p1440, after: a1440, widths: { prototype: pWidths, after: aWidths } }));
  if (!Object.values(checks).every(Boolean)) process.exitCode = 1;
} finally {
  await proto.close();
  await app.close();
}
