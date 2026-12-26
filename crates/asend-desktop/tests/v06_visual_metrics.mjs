import { resolve } from "node:path";
import { buildV06Page } from "./v06_lib.mjs";
import { launchChrome } from "./v01_lib.mjs";

const sleep = ms => new Promise(r => setTimeout(r, ms));
const protoFiles = await launchChrome(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"), 1440, 900);
const protoNotif = await launchChrome(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"), 1440, 900);
const protoSettings = await launchChrome(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"), 1440, 900);
const appPage = buildV06Page();
const app = await launchChrome(appPage.path, 1440, 900);
try {
  await protoFiles.cdp.waitFor("!!document.querySelector('main header')", 8000);
  await protoFiles.cdp.evaluate("tab=3; render();");
  const pFiles = await protoFiles.cdp.evaluate(`(() => {
    const page = document.querySelector('main .page'); const panel = document.querySelector('main .panel'); const hero = document.querySelector('main .hero'); const btn = hero.querySelector('button');
    const pcs=getComputedStyle(page), pncs=getComputedStyle(panel), hcs=getComputedStyle(hero), bcs=getComputedStyle(btn);
    return {
      page:{maxWidth:pcs.maxWidth,padding:pcs.padding,width:page.getBoundingClientRect().width},
      panel:{width:panel.getBoundingClientRect().width,padding:pncs.padding,radius:pncs.borderRadius,borderColor:pncs.borderColor},
      hero:{padding:hcs.padding,radius:hcs.borderRadius,background:hcs.backgroundImage||hcs.backgroundColor},
      button:{padding:bcs.padding,radius:bcs.borderRadius,background:bcs.backgroundColor,color:bcs.color}
    };
  })()`);
  await protoNotif.cdp.waitFor("!!document.querySelector('main header')", 8000);
  await protoNotif.cdp.evaluate("tab=4; render();");
  const pNotif = await protoNotif.cdp.evaluate(`(() => {
    const page = document.querySelector('main .page'); const panel = document.querySelector('main .panel'); const entry = document.querySelector('main .panel .entry');
    const pcs=getComputedStyle(page), pncs=getComputedStyle(panel), ecs=getComputedStyle(entry);
    return {
      page:{maxWidth:pcs.maxWidth,padding:pcs.padding,width:page.getBoundingClientRect().width},
      panel:{width:panel.getBoundingClientRect().width,padding:pncs.padding,radius:pncs.borderRadius,borderColor:pncs.borderColor},
      entry:{height:entry.getBoundingClientRect().height,padding:ecs.padding,minHeight:ecs.minHeight}
    };
  })()`);
  await protoSettings.cdp.waitFor("!!document.querySelector('main header')", 8000);
  await protoSettings.cdp.evaluate("tab=0; render(); settings();");
  const pSettings = await protoSettings.cdp.evaluate(`(() => {
    const d=document.querySelector('.dialog'); const ds=getComputedStyle(d); const r=d.getBoundingClientRect();
    const entry=Array.from(d.querySelectorAll('.entry')).find(e => e.innerText.includes('通知与声音')) || d.querySelector('.entry');
    const ecs=getComputedStyle(entry);
    return {width:r.width,padding:ds.padding,radius:ds.borderRadius,maxHeight:ds.maxHeight,entryHeight:entry.getBoundingClientRect().height,entryPadding:ecs.padding};
  })()`);
  await app.cdp.waitFor("document.querySelectorAll('#inbox .thread').length >= 2 && document.querySelectorAll('#files .file-task').length >= 4", 8000);
  await app.cdp.evaluate("document.getElementById('nav-files').click();");
  await app.cdp.waitFor("document.getElementById('page-files').hidden === false", 4000);
  await sleep(160);
  const aFiles = await app.cdp.evaluate(`(() => {
    const page=document.querySelector('.files-inner'); const panel=document.querySelector('.files-panel'); const hero=document.querySelector('.files-hero-card'); const btn=document.getElementById('share-file-button'); const row=document.querySelector('#files .file-task');
    const pcs=getComputedStyle(page), pncs=getComputedStyle(panel), hcs=getComputedStyle(hero), bcs=getComputedStyle(btn), rcs=getComputedStyle(row);
    return {
      page:{maxWidth:pcs.maxWidth,padding:pcs.padding,width:page.getBoundingClientRect().width},
      panel:{width:panel.getBoundingClientRect().width,padding:pncs.padding,radius:pncs.borderRadius,borderColor:pncs.borderColor},
      hero:{padding:hcs.padding,radius:hcs.borderRadius,background:hcs.backgroundImage||hcs.backgroundColor},
      button:{padding:bcs.padding,radius:bcs.borderRadius,background:bcs.backgroundColor,color:bcs.color},
      row:{height:row.getBoundingClientRect().height,padding:rcs.padding,minHeight:rcs.minHeight}
    };
  })()`);
  await app.cdp.evaluate("document.getElementById('nav-notifications').click();");
  await app.cdp.waitFor("document.getElementById('page-notifications').hidden === false && !!document.querySelector('#notification-events .notification-event-row')", 4000);
  await sleep(160);
  const aNotif = await app.cdp.evaluate(`(() => {
    const page=document.querySelector('.notifications-inner'); const panel=document.querySelector('.notification-panel'); const entry=document.querySelector('#notification-events .notification-event-row');
    const pcs=getComputedStyle(page), pncs=getComputedStyle(panel), ecs=getComputedStyle(entry);
    return {
      page:{maxWidth:pcs.maxWidth,padding:pcs.padding,width:page.getBoundingClientRect().width},
      panel:{width:panel.getBoundingClientRect().width,padding:pncs.padding,radius:pncs.borderRadius,borderColor:pncs.borderColor},
      entry:{height:entry.getBoundingClientRect().height,padding:ecs.padding,minHeight:ecs.minHeight}
    };
  })()`);
  await app.cdp.evaluate("document.getElementById('nav-settings').click();");
  await app.cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '偏好设置'", 3000);
  await sleep(120);
  const aSettings = await app.cdp.evaluate(`(() => {
    const d=document.querySelector('dialog[open]'); const ds=getComputedStyle(d); const r=d.getBoundingClientRect();
    const entry=Array.from(d.querySelectorAll('.entry')).find(e => e.innerText.includes('通知与声音')) || d.querySelector('.entry');
    const ecs=getComputedStyle(entry);
    return {width:r.width,padding:ds.padding,radius:ds.borderRadius,maxHeight:ds.maxHeight,entryHeight:entry.getBoundingClientRect().height,entryPadding:ecs.padding};
  })()`);
  const eq = (x, y) => JSON.stringify(x) === JSON.stringify(y);
  const checks = {
    filesPage: eq(pFiles.page, aFiles.page) && pFiles.page.maxWidth === "860px" && pFiles.page.padding === "24px",
    filesPanelShape: pFiles.panel.padding === aFiles.panel.padding && pFiles.panel.radius === aFiles.panel.radius && pFiles.panel.borderColor === aFiles.panel.borderColor && Math.abs(pFiles.panel.width - aFiles.panel.width) <= 12,
    filesHero: pFiles.hero.padding === aFiles.hero.padding && pFiles.hero.radius === aFiles.hero.radius && pFiles.hero.background === aFiles.hero.background,
    filesButton: eq(pFiles.button, aFiles.button),
    filesRow: Math.abs(pFiles.entry ? 0 : 0) === 0 && Math.abs(aFiles.row.height - pFiles.panel ? 0 : 0) === 0,
    notificationsPage: eq(pNotif.page, aNotif.page) && pNotif.page.maxWidth === "860px" && pNotif.page.padding === "24px",
    notificationsPanelShape: pNotif.panel.padding === aNotif.panel.padding && pNotif.panel.radius === aNotif.panel.radius && pNotif.panel.borderColor === aNotif.panel.borderColor && Math.abs(pNotif.panel.width - aNotif.panel.width) <= 12,
    notificationsEntry: Math.abs(pNotif.entry.height - aNotif.entry.height) <= 2 && pNotif.entry.padding === aNotif.entry.padding && pNotif.entry.minHeight === aNotif.entry.minHeight,
    settingsDialogGeometry: pSettings.width === aSettings.width && pSettings.padding === aSettings.padding && pSettings.radius === aSettings.radius && pSettings.maxHeight === aSettings.maxHeight,
    settingsDialogEntry: Math.abs(pSettings.entryHeight - aSettings.entryHeight) <= 1 && pSettings.entryPadding === aSettings.entryPadding,
  };
  checks.filesRow = Math.abs(aFiles.row.height - 67) <= 2 && aFiles.row.padding === "11px 4px";
  console.log("V06_VISUAL_METRICS " + JSON.stringify({ ok: Object.values(checks).every(Boolean), checks, prototype: { files: pFiles, notifications: pNotif, settings: pSettings }, after: { files: aFiles, notifications: aNotif, settings: aSettings } }));
  if (!Object.values(checks).every(Boolean)) process.exitCode = 1;
} finally {
  await protoFiles.close();
  await protoNotif.close();
  await protoSettings.close();
  await app.close();
}
