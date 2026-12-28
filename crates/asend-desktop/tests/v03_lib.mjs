import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { readUiAsset } from "../../../ui/loader.mjs";

export function buildV03Page() {
  const root = "crates/asend-desktop/";
  const read = file => readFileSync(root + file, "utf8");
  const contract = read("tests/frontend_contract.mjs");
  const fixture = contract.slice(contract.indexOf("const prefs ="), contract.indexOf("\n};", contract.indexOf("const responses =")) + 3);
  const local = {domain_id:"11".repeat(16),peer_id:"12".repeat(16)};
  const contact = {domain_id:"21".repeat(16),peer_id:"22".repeat(16),display_name:"林知夏",name_trusted:false,avatar:{kind:"generated",initials:"林知夏",seed:"lin"}};
  const other = {domain_id:"23".repeat(16),peer_id:"24".repeat(16),display_name:"周予安",name_trusted:false,avatar:{kind:"generated",initials:"周予安",seed:"zhou"}};
  const devA = {domain_id:"31".repeat(16),peer_id:"32".repeat(16),display_name:null,name_trusted:false,avatar:{kind:"generated",initials:"32",seed:"32"},endpoints:[{endpoint_id:"a1".repeat(16),state:"Active",expired:false}]};
  const devB = {domain_id:"33".repeat(16),peer_id:"34".repeat(16),display_name:null,name_trusted:false,avatar:{kind:"generated",initials:"34",seed:"34"},endpoints:[{endpoint_id:"b1".repeat(16),state:"Active",expired:false}]};
  const cid = tag => tag.repeat(16);
  const conv = (id, kind, participants, titlePreview, extra={}) => ({
    conversation_id: cid(id), kind, title: null, name_trusted: false, participants,
    message_count: 1, unread_count: 0, last_created_ms: 5000,
    last_message: {message_id: ("a"+id.slice(1)).repeat(16).slice(0,32), content_type:"text/plain", direction:"incoming", preview:titlePreview, delivery:2, created_ms:5000},
    ...extra,
  });
  const A = conv("a1","direct",[local,contact],"筛选保持会话",{unread_count:1});
  const B = conv("b2","direct",[local,other],"第二会话");
  const C = conv("c3","group",[local,contact,other],"第三会话",{unread_count:1});
  const D = conv("d4","direct",[local,devA],"第四会话");
  const E = conv("e5","direct",[local,devB],"第五会话");
  const U1 = conv("f6","direct",[local,contact],"未读一",{unread_count:2});
  const U2 = conv("f7","direct",[local,other],"未读二",{unread_count:1});
  const D1 = conv("d8","direct",[local,devA],"设备一");
  const D2 = conv("d9","direct",[local,devB],"设备二");
  const data = {local, contact, other, devA, devB, cids:{A:A.conversation_id,B:B.conversation_id,C:C.conversation_id,D:D.conversation_id,E:E.conversation_id,U1:U1.conversation_id,U2:U2.conversation_id,D1:D1.conversation_id,D2:D2.conversation_id},
    pages:{
      all:[
        {filter:"all", before:null, conversations:[A,B,C], has_more:true, next_cursor:{before_ms:5000,before_id:C.conversation_id}, counts:{conversations:5,total_messages:5,unread_messages:2}},
        {filter:"all", before:{before_ms:5000,before_id:C.conversation_id}, conversations:[C,D,E], has_more:false, next_cursor:null, counts:{conversations:5,total_messages:5,unread_messages:2}},
      ],
      unread:[{filter:"unread", before:null, conversations:[U1,U2], has_more:false, next_cursor:null, counts:{conversations:2,total_messages:2,unread_messages:3}}],
      devices:[{filter:"devices", before:null, conversations:[D1,D2], has_more:false, next_cursor:null, counts:{conversations:2,total_messages:2,unread_messages:0}}],
    },
    historyA:{api_version:1,conversation_id:A.conversation_id,has_more:false,next:null,messages:[{message_id:"aa".repeat(16),direction:"incoming",counterparty:{domain_id:contact.domain_id,peer_id:contact.peer_id},kind:1,content_type:"text/plain",text:"筛选保持会话",resource_transfer_id:null,created_ms:1720000000000,ttl_seconds:3600,delivery:2,unread:true,deliveries:[{endpoint_id:"e1".repeat(16),state:"DELIVERED",result:2}]}]},
    detailA:{api_version:1,conversation_id:A.conversation_id,kind:"direct",participants:[local,contact],members:[],notices:[],files:{state:"available",items:[]},capabilities:{conversation_history:true,conversation_files:true}},
  };
  const setup = fixture + `
const v03 = ${JSON.stringify(data)};
responses["/api/v1/inbox?filter=all"].conversations = [];
responses["/api/v1/files"].capabilities = {pause:false,resume:false};
const extra = {
  ["/api/v1/conversations/" + v03.cids.A + "/messages?limit=100"]: v03.historyA,
  ["/api/v1/conversations/" + v03.cids.A]: v03.detailA,
};
const origResponses = responses;
window.__calls = [];
window.__holdFilters = {};
window.__resolvers = [];
window.__failNextPage = false;
function pageFor(filter, beforeMs, beforeId) {
  const list = v03.pages[filter] || [];
  if (beforeMs === null) return list.find(p => p.before === null);
  return list.find(p => p.before && p.before.before_ms === beforeMs && p.before.before_id === beforeId);
}
window.fetch = async function (url, options = {}) {
  const method = (options.method || "GET").toUpperCase();
  const key = typeof url === "string" ? url : (url && url.url) || String(url);
  window.__calls.push({method, url:key, body:options.body || null});
  if (method === "GET" && key.startsWith("/api/v1/inbox?filter=")) {
    const raw = key.split("?")[1] || "";
    const params = new URLSearchParams(raw);
    const filter = params.get("filter") || "all";
    const beforeMs = params.has("before_ms") ? Number(params.get("before_ms")) : null;
    const beforeId = params.has("before_id") ? params.get("before_id") : null;
    if (window.__holdFilters[filter]) {
      await new Promise(resolve => window.__resolvers.push(() => resolve()));
    }
    if (beforeMs !== null && window.__failNextPage) {
      return {ok:false, status:500, json:async()=>({error:{code:"IO_ERROR",message:"page failed"}})};
    }
    const page = pageFor(filter, beforeMs, beforeId);
    if (!page) return {ok:false, status:400, json:async()=>({error:{code:"INVALID_CURSOR",message:"cursor missing"}})};
    return {ok:true, status:200, json:async()=>({api_version:1, filters:{available:["all","unread","devices"],unavailable:["contacts","groups","assistant"]}, counts:page.counts, conversations:page.conversations, has_more:page.has_more, next_cursor:page.next_cursor, drafts:[], draft_source:"messages.db"})};
  }
  if (method === "PUT" && /^\\/api\\/v1\\/conversations\\/[0-9a-f]{32}\\/draft$/.test(key)) {
    const body = JSON.parse(options.body || "{}");
    const cid = key.split("/")[4];
    return {ok:true, status:200, json:async()=>({api_version:1,conversation_id:cid,status:"saved",draft:body.text ? {draft_id:"draft-"+cid,conversation_id:cid,text:body.text,updated_ms:1720000000000} : null})};
  }
  if (Object.prototype.hasOwnProperty.call(extra, key)) return {ok:true, status:200, json:async()=>extra[key]};
  if (Object.prototype.hasOwnProperty.call(origResponses, key)) return {ok:true, status:200, json:async()=>origResponses[key]};
  throw new Error("unexpected fetch " + method + " " + key);
};
`;
  const page = readUiAsset("index")
    .replace('<link rel="stylesheet" href="/style.css">', () => "<style>" + readUiAsset("style") + "</style>")
    .replace('<script src="/app.js"></script>', () => "<script>" + setup + "\n" + readUiAsset("app") + "</script>");
  const dir = mkdtempSync(resolve("target/v03-"));
  const path = dir + "/fixture.html";
  writeFileSync(path, page);
  return { path, dir };
}
