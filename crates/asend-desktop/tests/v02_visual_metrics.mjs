import { resolve } from "node:path";
import { buildV02Page } from "./v02_lib.mjs";
import { launchChrome } from "./v01_lib.mjs";

const sleep = ms => new Promise(r => setTimeout(r, ms));
const proto = await launchChrome(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"), 1440, 900);
const appPage = buildV02Page();
const app = await launchChrome(appPage.path, 1440, 900);
try {
  await proto.cdp.waitFor("!!document.querySelector('.msg .bubble')", 8000);
  const p = await proto.cdp.evaluate(`(() => {
    const bubble = document.querySelector('.msg:not(.self) .bubble');
    const self = document.querySelector('.msg.self .bubble') || bubble;
    const cs = getComputedStyle(bubble), ss = getComputedStyle(self);
    const cloud = document.querySelector('.msg .cloud');
    return {
      bubble: {padding:cs.padding,borderRadius:cs.borderRadius,fontSize:cs.fontSize,lineHeight:cs.lineHeight,background:cs.backgroundColor,whiteSpace:cs.whiteSpace},
      selfBackground: ss.backgroundColor,
      cloudMaxWidth: cloud ? getComputedStyle(cloud).maxWidth : '',
      avatar: (() => { const a=document.querySelector('.list .item .avatar'); const r=a.getBoundingClientRect(); return {width:r.width,height:r.height}; })(),
    };
  })()`);
  await app.cdp.waitFor("document.querySelectorAll('#inbox .thread').length >= 9", 8000);
  await app.cdp.evaluate("Array.from(document.querySelectorAll('#inbox .thread')).find(r => r.innerText.includes('路线图已经整理好啦')).click()");
  await app.cdp.waitFor("document.getElementById('timeline').innerText.includes('复制我')", 5000);
  await sleep(200);
  const a = await app.cdp.evaluate(`(() => {
    const bubble = document.querySelector('#timeline .message-row:not(.outgoing) .message-body');
    const self = document.querySelector('#timeline .message-row.outgoing .message-body') || bubble;
    const cs = getComputedStyle(bubble), ss = getComputedStyle(self);
    const cloud = document.querySelector('#timeline .message-row .message-cloud');
    const avatarEl = document.querySelector('#inbox .thread .object-avatar');
    const ar = avatarEl.getBoundingClientRect();
    const file = document.querySelector('#timeline .file-card');
    const media = document.querySelector('#timeline .message-media');
    return {
      bubble: {padding:cs.padding,borderRadius:cs.borderRadius,fontSize:cs.fontSize,lineHeight:cs.lineHeight,background:cs.backgroundColor,whiteSpace:cs.whiteSpace},
      selfBackground: ss.backgroundColor,
      cloudMaxWidth: cloud ? getComputedStyle(cloud).maxWidth : '',
      avatar: {width:ar.width,height:ar.height},
      file: {width:file ? file.getBoundingClientRect().width : 0, maxWidth:file ? getComputedStyle(file).maxWidth : ''},
      media: {width:media ? media.getBoundingClientRect().width : 0, maxWidth:media ? getComputedStyle(media).maxWidth : ''},
    };
  })()`);
  const eq = (x,y) => JSON.stringify(x) === JSON.stringify(y);
  const checks = {
    bubble: eq(p.bubble, a.bubble),
    selfBackground: p.selfBackground === a.selfBackground,
    cloudMaxWidth: p.cloudMaxWidth === a.cloudMaxWidth,
    avatar: Math.abs(p.avatar.width - a.avatar.width) <= 1 && Math.abs(p.avatar.height - a.avatar.height) <= 1,
    fileMax: a.file.maxWidth === "347px" && a.file.width <= 347 + 1,
    mediaMax: a.media.maxWidth === "345px" && a.media.width <= 345 + 1,
  };
  console.log("V02_VISUAL_METRICS " + JSON.stringify({ ok: Object.values(checks).every(Boolean), checks, prototype: p, after: a }));
  if (!Object.values(checks).every(Boolean)) process.exitCode = 1;
} finally {
  await proto.close();
  await app.close();
}
