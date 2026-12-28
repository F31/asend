import {readFileSync,writeFileSync,mkdirSync,mkdtempSync} from "node:fs";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {spawnSync} from "node:child_process";
import assert from "node:assert/strict";
import { readUiAsset } from "../../../ui/loader.mjs";
const chrome=process.env.CHROME_PATH||"C:/Program Files/Google/Chrome/Application/chrome.exe";
const winPath=p=>{
  const m=resolve(p).match(/^\/mnt\/([a-z])\/(.*)$/i);
  return chrome.toLowerCase().endsWith(".exe")&&m
    ? m[1].toUpperCase()+":\\"+m[2].split("/").join("\\")
    : resolve(p);
};
const chromeUrl=p=>
  chrome.toLowerCase().endsWith(".exe")&&resolve(p).startsWith("/mnt/")
    ? "file:///"+winPath(p).split("\\").map(encodeURIComponent).join("/")
    : pathToFileURL(p).href;
const root="crates/asend-desktop/";
const read=file=>readFileSync(root+file,"utf8");
const test=read("tests/frontend_contract.mjs");
const fixture=test.slice(test.indexOf("const prefs ="),test.indexOf("\n};",test.indexOf("const responses ="))+3);
const out=resolve(process.env.ASEND_LAYOUT_OUT || "evidence/UI-GUIDE-FINAL-001");
mkdirSync(out,{recursive:true});
const dir=mkdtempSync(resolve("target/ui-"));
const page=dir+"/fixture.html";
const setup=fixture+`
const box=responses["/api/v1/inbox?filter=all"];
const device={domain_id:"ab".repeat(16),peer_id:"cd".repeat(16),endpoint_id:"a9".repeat(32),state:"Active",name:null};
responses["/api/v1/directory"].devices=[device];
const histories={};
box.conversations=Array.from({length:10},(_,i)=>{
  const cid=(i+20).toString(16).padStart(2,"0").repeat(16);
  const msgs=Array.from({length:32},(_,j)=>({
    message_id:j.toString(16).padStart(2,"0").repeat(16),
    direction:j%3?"incoming":"outgoing",
    counterparty:{domain_id:device.domain_id,peer_id:device.peer_id},
    created_ms:1720000000000+j*60000,delivery:2,content_type:j%4?"text/plain":"image/png",
    text:"synthetic history "+j,unread:j===31&&i%3,
    deliveries:[{endpoint_id:device.endpoint_id,state:"DELIVERED",result:2}]
  }));
  histories["/api/v1/conversations/"+cid+"/messages?limit=100"]={api_version:1,conversation_id:cid,messages:msgs,has_more:false,next:null};
  return {
    conversation_id:cid,kind:"direct",unread_count:i%3,message_count:32,
    participants:[{domain_id:device.domain_id,peer_id:device.peer_id}],
    last_created_ms:1720000000000+31*60000,
    last_message:{message_id:"1f".repeat(16),content_type:"text/plain",preview:null,delivery:2,created_ms:1720000000000+31*60000}
  };
});
box.counts.conversations=10;
box.counts.unread_messages=9;
window.fetch=async url=>{const key=typeof url==="string"?url:(url&&url.url)||String(url);return {ok:true,json:async()=>histories[key]||responses[key]};};
window.onerror=()=>document.title="error";
`;
const verify=`
setTimeout(()=>{
 const q=s=>document.querySelector(s);
 if(innerWidth<=760) q(".thread").click();
 const rect=s=>q(s).getBoundingClientRect();
 const sizes=[".rail","#list-column",".info-panel"].map(s=>rect(s).width);
 const ok=q("#timeline").querySelectorAll(".event").length===32 && rect("#send-button").bottom<=innerHeight-(innerWidth<=760?66:0)
   && rect("#send-button").width>0 && q("#app").scrollWidth<=innerWidth && document.title!=="error";
 document.title=JSON.stringify([innerWidth,innerHeight,...sizes,ok]);
},100);
`;
writeFileSync(page,readUiAsset("index").replace('<link rel="stylesheet" href="/style.css">',()=>"<style>"+readUiAsset("style")+"</style>").replace('<script src="/app.js"></script>',()=>"<script>"+setup+"\n"+readUiAsset("app")+"\n"+verify+"</script>"));
for(const [w,h] of [[1440,900],[1180,800],[1024,768],[760,700]]){
 const args=["--headless","--disable-gpu","--no-first-run","--disable-background-networking","--user-data-dir="+winPath(dir+"/profile"),"--force-device-scale-factor=1","--virtual-time-budget=1200","--window-size="+w+","+h];
 const run=flags=>spawnSync(chrome,[...args,...flags,chromeUrl(page)],{encoding:"utf8",timeout:20000,maxBuffer:2000000});
 const first=run(["--dump-dom"]);
 const initial=first.stdout?.match(/<title>(.*?)<\/title>/)?.[1];
 assert.ok(initial,first.error?.message||"Missing browser output");
 const [vw,vh]=JSON.parse(initial);
 const size=args.pop();
 args.push("--window-size="+(2*w-vw)+","+(2*h-vh));
 const result=vw===w&&vh===h?first:run(["--dump-dom"]);
 const title=result.stdout?.match(/<title>(.*?)<\/title>/)?.[1];
 console.log(title||result.error||result.stderr?.slice(-250));
 assert.deepEqual(JSON.parse(title),[w,h,...(w>1180?[78,320,278]:w>760?[68,283,248]:[760,0,0]),true]);
 args.pop(); args.push(size);
 assert.equal(run(["--screenshot="+winPath(out+"/"+w+".png")]).status,0);
 const png=readFileSync(out+"/"+w+".png");
 assert.deepEqual([png.readUInt32BE(16),png.readUInt32BE(20)],[w,h]);
 if(w===1440){
   const ref=chromeUrl(resolve("docs/asend_V0.10.2_桌面端_交互原型.html"));
   const shot=spawnSync(chrome,
     [...args,"--screenshot="+winPath(out+"/reference.png"),ref],{timeout:20000});
   assert.equal(shot.status,0);
   const source=readFileSync(page,"utf8");
   const input=["reference","1440"].map(name=>readFileSync(out+"/"+name+".png").toString("base64"));
   writeFileSync(page,`<body style="margin:0"><canvas width="1440" height="900"></canvas><script>
    const ctx=document.querySelector("canvas").getContext("2d");
    Promise.all(${JSON.stringify(input)}.map(async src=>{
      const image=new Image();image.src="data:image/png;base64,"+src;await image.decode();return image;
    })).then(([a,b])=>{ctx.drawImage(a,0,0);ctx.globalCompositeOperation="difference";ctx.drawImage(b,0,0);});
   </script>`);
   assert.equal(run(["--screenshot="+winPath(out+"/difference.png")]).status,0);
   writeFileSync(page,source);
 }
}