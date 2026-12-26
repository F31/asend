import { resolve } from "node:path";
import { buildV05Page } from "./v05_lib.mjs";
import { launchChrome } from "./v01_lib.mjs";

const sleep = ms => new Promise(r => setTimeout(r, ms));
const protoDir = await launchChrome(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"), 1440, 900);
const protoDev = await launchChrome(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"), 1440, 900);
const appPage = buildV05Page();
const app = await launchChrome(appPage.path, 1440, 900);
try {
  await protoDir.cdp.waitFor("!!document.querySelector('main header')", 8000);
  await protoDir.cdp.evaluate("tab=1; render();");
  const pDir = await protoDir.cdp.evaluate(`(() => {
    const page = document.querySelector('main .page');
    const panel = document.querySelector('main .panel');
    const entry = document.querySelector('main .panel .entry');
    const tile = entry.querySelector('.tile');
    const pcs = getComputedStyle(page), pncs = getComputedStyle(panel), ecs = getComputedStyle(entry), tcs = getComputedStyle(tile);
    return {
      page: { width: page.getBoundingClientRect().width, maxWidth: pcs.maxWidth, padding: pcs.padding, left: page.getBoundingClientRect().left },
      panel: { width: panel.getBoundingClientRect().width, radius: pncs.borderRadius, borderColor: pncs.borderColor },
      entry: { height: entry.getBoundingClientRect().height, padding: ecs.padding, minHeight: ecs.minHeight },
      tile: { width: tile.getBoundingClientRect().width, height: tile.getBoundingClientRect().height, radius: tcs.borderRadius },
    };
  })()`);
  await protoDev.cdp.waitFor("!!document.querySelector('main header')", 8000);
  await protoDev.cdp.evaluate("tab=2; subpage=0; render();");
  const pDev = await protoDev.cdp.evaluate(`(() => {
    const page = document.querySelector('main .hub');
    const launch = document.querySelector('main .launch');
    const switcher = document.querySelector('.switcher');
    const pcs = getComputedStyle(page), lcs = getComputedStyle(launch), scs = getComputedStyle(switcher);
    return {
      page: { width: page.getBoundingClientRect().width, maxWidth: pcs.maxWidth, padding: pcs.padding },
      launch: { width: launch.getBoundingClientRect().width, padding: lcs.padding, radius: lcs.borderRadius, background: lcs.backgroundImage || lcs.backgroundColor },
      switcher: { height: switcher.getBoundingClientRect().height, borderBottomColor: scs.borderBottomColor },
    };
  })()`);
  await app.cdp.waitFor("document.querySelectorAll('#inbox .thread').length >= 4", 8000);
  await app.cdp.evaluate("document.getElementById('nav-directory').click();");
  await app.cdp.waitFor("document.querySelectorAll('.dir-category').length === 6", 5000);
  await sleep(180);
  const aDir = await app.cdp.evaluate(`(() => {
    const page = document.querySelector('.directory-inner');
    const panel = document.getElementById('directory');
    const entry = document.querySelector('.dir-category');
    const tile = entry.querySelector('.dir-tile');
    const pcs = getComputedStyle(page), pncs = getComputedStyle(panel), ecs = getComputedStyle(entry), tcs = getComputedStyle(tile);
    return {
      page: { width: page.getBoundingClientRect().width, maxWidth: pcs.maxWidth, padding: pcs.padding, left: page.getBoundingClientRect().left },
      panel: { width: panel.getBoundingClientRect().width, radius: pncs.borderRadius, borderColor: pncs.borderColor },
      entry: { height: entry.getBoundingClientRect().height, padding: ecs.padding, minHeight: ecs.minHeight },
      tile: { width: tile.getBoundingClientRect().width, height: tile.getBoundingClientRect().height, radius: tcs.borderRadius },
    };
  })()`);
  await app.cdp.evaluate("document.getElementById('nav-devices').click();");
  await app.cdp.waitFor("document.getElementById('page-devices').hidden === false", 3000);
  await sleep(150);
  const aDev = await app.cdp.evaluate(`(() => {
    const page = document.querySelector('.devices-inner');
    const launch = document.querySelector('.device-launch');
    const switcher = document.querySelector('.devices-switcher');
    const pcs = getComputedStyle(page), lcs = getComputedStyle(launch), scs = getComputedStyle(switcher);
    return {
      page: { width: page.getBoundingClientRect().width, maxWidth: pcs.maxWidth, padding: pcs.padding },
      launch: { width: launch.getBoundingClientRect().width, padding: lcs.padding, radius: lcs.borderRadius, background: lcs.backgroundImage || lcs.backgroundColor },
      switcher: { height: switcher.getBoundingClientRect().height, borderBottomColor: scs.borderBottomColor },
    };
  })()`);
  const eq = (x, y) => JSON.stringify(x) === JSON.stringify(y);
  const checks = {
    directoryWidthAndPadding: pDir.page.maxWidth === aDir.page.maxWidth && pDir.page.maxWidth === "860px" && pDir.page.padding === aDir.page.padding && pDir.page.padding === "24px" && Math.abs(aDir.page.width - 860) <= 1,
    directoryPanelWidth: Math.abs(pDir.panel.width - aDir.panel.width) <= 12,
    directoryPanelShape: pDir.panel.radius === aDir.panel.radius && pDir.panel.borderColor === aDir.panel.borderColor,
    directoryTile: pDir.tile.width === aDir.tile.width && pDir.tile.height === aDir.tile.height && pDir.tile.radius === aDir.tile.radius,
    directoryEntry: Math.abs(pDir.entry.height - aDir.entry.height) <= 2 && pDir.entry.padding === aDir.entry.padding && pDir.entry.minHeight === aDir.entry.minHeight,
    devicesWidthAndPadding: pDev.page.maxWidth === aDev.page.maxWidth && pDev.page.maxWidth === "960px" && pDev.page.padding === aDev.page.padding && pDev.page.padding === "24px" && Math.abs(aDev.page.width - 960) <= 1,
    devicesLaunchWidth: Math.abs(pDev.launch.width - aDev.launch.width) <= 12,
    devicesLaunchShape: pDev.launch.padding === aDev.launch.padding && pDev.launch.radius === aDev.launch.radius && pDev.launch.background === aDev.launch.background,
    devicesSwitcher: Math.abs(pDev.switcher.height - aDev.switcher.height) <= 2 && pDev.switcher.borderBottomColor === aDev.switcher.borderBottomColor,
  };
  console.log("V05_VISUAL_METRICS " + JSON.stringify({ ok: Object.values(checks).every(Boolean), checks, prototype: { directory: pDir, devices: pDev }, after: { directory: aDir, devices: aDev } }));
  if (!Object.values(checks).every(Boolean)) process.exitCode = 1;
} finally {
  await protoDir.close();
  await protoDev.close();
  await app.close();
}
