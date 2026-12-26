import { buildV01Page, launchChrome, prepareSelectedThread } from "./v01_lib.mjs";
import { resolve } from "node:path";

const sleep = ms => new Promise(r => setTimeout(r, ms));
const measure = `(() => {
  const d = document.querySelector('.dialog, dialog.app-dialog');
  const r = d.getBoundingClientRect();
  const cs = getComputedStyle(d);
  const h2 = d.querySelector('h2');
  const h2cs = getComputedStyle(h2);
  const close = d.querySelector('button[aria-label="关闭"]');
  const ccs = getComputedStyle(close);
  const cr = close.getBoundingClientRect();
  const entries = Array.from(d.querySelectorAll('.entry'));
  const entry = entries.find(e => e.querySelector('.a > div')?.textContent === '设备接力') || entries[0];
  const ecs = getComputedStyle(entry);
  const tile = entry.querySelector('.tile');
  const tcs = tile ? getComputedStyle(tile) : null;
  const tr = tile ? tile.getBoundingClientRect() : null;
  const icons = Array.from(entry.querySelectorAll('svg')).map(s => ({w:s.getBoundingClientRect().width,h:s.getBoundingClientRect().height}));
  return {
    rows: entries.length,
    dialog: {width:r.width,height:r.height,padding:cs.padding,borderRadius:cs.borderRadius,background:cs.backgroundColor,boxShadow:cs.boxShadow,maxHeight:cs.maxHeight,overflowY:cs.overflowY},
    title: {fontSize:h2cs.fontSize,fontWeight:h2cs.fontWeight,lineHeight:h2cs.lineHeight},
    close: {width:cr.width,height:cr.height,color:ccs.color,borderRadius:ccs.borderRadius,background:ccs.backgroundColor},
    entry: {height:entry.getBoundingClientRect().height,padding:ecs.padding,gap:ecs.gap,borderRadius:ecs.borderRadius,minHeight:ecs.minHeight,fontSize:getComputedStyle(entry.querySelector('.a > div')).fontSize,subFontSize:getComputedStyle(entry.querySelector('.sub')).fontSize,subColor:getComputedStyle(entry.querySelector('.sub')).color},
    tile: tile ? {width:tr.width,height:tr.height,borderRadius:tcs.borderRadius,background:tcs.backgroundColor,color:tcs.color} : null,
    icons,
  };
})()`;

const proto = await launchChrome(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"), 1440, 900);
const appPage = buildV01Page();
const app = await launchChrome(appPage.path, 1440, 900);
try {
  await proto.cdp.waitFor("!!document.querySelector('button[aria-label=\"新建\"]')");
  await proto.cdp.evaluate("document.querySelector('button[aria-label=\"新建\"]').click()");
  await proto.cdp.waitFor("!!document.querySelector('.dialog')");
  const p = await proto.cdp.evaluate(measure);
  await prepareSelectedThread(app.cdp);
  await app.cdp.evaluate("document.getElementById('add-device').click()");
  await app.cdp.waitFor("!!document.querySelector('dialog[open]')");
  const a = await app.cdp.evaluate(measure);
  const checks = {
    rows: p.rows === a.rows && a.rows === 9,
    width: Math.abs(p.dialog.width - a.dialog.width) <= 1,
    height: Math.abs(p.dialog.height - a.dialog.height) <= 2,
    padding: p.dialog.padding === a.dialog.padding,
    radius: p.dialog.borderRadius === a.dialog.borderRadius,
    background: p.dialog.background === a.dialog.background,
    boxShadow: p.dialog.boxShadow === a.dialog.boxShadow,
    maxHeightSemantics: a.dialog.maxHeight.includes("91"),
    title: p.title.fontSize === a.title.fontSize && p.title.fontWeight === a.title.fontWeight,
    close: Math.abs(p.close.width - a.close.width) <= 1 && Math.abs(p.close.height - a.close.height) <= 1 && p.close.color === a.close.color && p.close.borderRadius === a.close.borderRadius,
    entry: Math.abs(p.entry.height - a.entry.height) <= 1 && p.entry.padding === a.entry.padding && p.entry.gap === a.entry.gap && p.entry.borderRadius === a.entry.borderRadius && p.entry.fontSize === a.entry.fontSize && p.entry.subFontSize === a.entry.subFontSize && p.entry.subColor === a.entry.subColor,
    tile: !!p.tile && !!a.tile && p.tile.width === a.tile.width && p.tile.height === a.tile.height && p.tile.borderRadius === a.tile.borderRadius && p.tile.background === a.tile.background && p.tile.color === a.tile.color,
    icons: JSON.stringify(p.icons) === JSON.stringify(a.icons),
  };
  console.log("V01_VISUAL_METRICS " + JSON.stringify({ ok: Object.values(checks).every(Boolean), checks, prototype: p, after: a }));
  if (!Object.values(checks).every(Boolean)) process.exitCode = 1;
} finally {
  await proto.close();
  await app.close();
}
