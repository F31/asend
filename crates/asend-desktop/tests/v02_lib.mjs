import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { execFileSync } from "node:child_process";
import { readUiAsset } from "../../../ui/loader.mjs";

export const V02_BASELINE_REF = "ffc26a9";

function sourceAsset(file, ref) {
  const kind = file.replace(/\.(html|css|js)$/, "");
  if (ref) {
    const path = "crates/asend-desktop/assets/" + file;
    return execFileSync("git", ["show", `${ref}:${path}`], { encoding: "utf8" });
  }
  return readUiAsset(kind === "index" ? "index" : kind);
}

export function buildV02Page(options = {}) {
  const root = "crates/asend-desktop/";
  const read = file => readFileSync(root + file, "utf8");
  const ref = options.ref || null;
  const contract = read("tests/frontend_contract.mjs");
  const fixture = contract.slice(contract.indexOf("const prefs ="), contract.indexOf("\n};", contract.indexOf("const responses =")) + 3);
  const local = {domain_id:"11".repeat(16),peer_id:"12".repeat(16)};
  const contact = {domain_id:"21".repeat(16),peer_id:"22".repeat(16),display_name:"林知夏",name_trusted:false,avatar:{kind:"generated",initials:"林知夏",seed:"lin"}};
  const contact2 = {domain_id:"21".repeat(16),peer_id:"44".repeat(16),display_name:null,name_trusted:false,avatar:{kind:"generated",initials:"44",seed:"44"}};
  const deviceActive = {domain_id:"31".repeat(16),peer_id:"32".repeat(16),display_name:null,name_trusted:false,avatar:{kind:"generated",initials:"32",seed:"32"},endpoints:[{endpoint_id:"a1".repeat(16),state:"Active",expired:false}]};
  const deviceExpired = {domain_id:"33".repeat(16),peer_id:"34".repeat(16),display_name:null,name_trusted:false,avatar:{kind:"generated",initials:"34",seed:"34"},endpoints:[{endpoint_id:"e1".repeat(16),state:"Expired",expired:true}]};
  const devicePending = {domain_id:"35".repeat(16),peer_id:"36".repeat(16),display_name:null,name_trusted:false,avatar:{kind:"generated",initials:"36",seed:"36"},endpoints:[{endpoint_id:"p1".repeat(16),state:"Pending",expired:false}]};
  const groupSubjectA = {domain_id:"41".repeat(16),peer_id:"42".repeat(16),display_name:"顾言",name_trusted:false,avatar:{kind:"generated",initials:"顾言",seed:"gu"}};
  const groupSubjectB = {domain_id:"43".repeat(16),peer_id:"44".repeat(16),display_name:"陈默",name_trusted:false,avatar:{kind:"generated",initials:"陈默",seed:"chen"}};
  const assistant = {domain_id:"51".repeat(16),peer_id:"52".repeat(16),display_name:"小岚助手",name_trusted:false,avatar:{kind:"generated",initials:"小岚",seed:"lan"}};
  const cidContact = "c1".repeat(16);
  const cidDeviceA = "d1".repeat(16);
  const cidDeviceE = "d2".repeat(16);
  const cidDeviceP = "d3".repeat(16);
  const cidDeviceU = "d4".repeat(16);
  const cidGroup = "e1".repeat(16);
  const cidAssistant = "f1".repeat(16);
  const cidContact2 = "c2".repeat(16);
  const cidPaged = "a5".repeat(16);
  const day1 = Date.parse("2024-07-03T10:18:00Z");
  const day1b = Date.parse("2024-07-03T10:20:00Z");
  const day2 = Date.parse("2024-07-05T09:05:00Z");
  const day2b = Date.parse("2024-07-05T09:07:00Z");
  const day2c = Date.parse("2024-07-05T09:09:00Z");
  const day2d = Date.parse("2024-07-05T09:11:00Z");
  const knownTransfer = "ab".repeat(16);
  const unknownTransfer = "cd".repeat(16);
  const histContact = [
    {message_id:"01".repeat(16),direction:"incoming",counterparty:{domain_id:contact.domain_id,peer_id:contact.peer_id},kind:1,content_type:"text/plain",text:"第一行\n第二行 " + "x".repeat(140),resource_transfer_id:null,created_ms:day1,ttl_seconds:3600,delivery:2,unread:true,deliveries:[{endpoint_id:"e1".repeat(16),state:"DELIVERED",result:2}]},
    {message_id:"02".repeat(16),direction:"outgoing",counterparty:{domain_id:contact.domain_id,peer_id:contact.peer_id},kind:1,content_type:"text/plain",text:"收到，已处理",resource_transfer_id:null,created_ms:day1b,ttl_seconds:3600,delivery:3,unread:false,deliveries:[{endpoint_id:"e1".repeat(16),state:"DELIVERED",result:2},{endpoint_id:"e2".repeat(16),state:"ACK_WAIT",result:null}]},
    {message_id:"03".repeat(16),direction:"incoming",counterparty:{domain_id:contact.domain_id,peer_id:contact.peer_id},kind:1,content_type:"image/png",text:null,resource_transfer_id:null,created_ms:day2,ttl_seconds:3600,delivery:2,unread:false,deliveries:[{endpoint_id:"e1".repeat(16),state:"DELIVERED",result:2}]},
    {message_id:"04".repeat(16),direction:"incoming",counterparty:{domain_id:contact.domain_id,peer_id:contact.peer_id},kind:1,content_type:"application/vnd.asend.resource",text:null,resource_transfer_id:knownTransfer,created_ms:day2b,ttl_seconds:3600,delivery:3,unread:false,deliveries:[{endpoint_id:"e1".repeat(16),state:"DELIVERED",result:2}]},
    {message_id:"05".repeat(16),direction:"incoming",counterparty:{domain_id:contact.domain_id,peer_id:contact.peer_id},kind:1,content_type:"application/vnd.asend.resource",text:null,resource_transfer_id:unknownTransfer,created_ms:day2c,ttl_seconds:3600,delivery:3,unread:false,deliveries:[]},
    {message_id:"06".repeat(16),direction:"incoming",counterparty:{domain_id:contact.domain_id,peer_id:contact.peer_id},kind:1,content_type:"text/plain",text:"复制我",resource_transfer_id:null,created_ms:day2d,ttl_seconds:3600,delivery:2,unread:false,deliveries:[{endpoint_id:"e1".repeat(16),state:"DELIVERED",result:2}]},
  ];
  const convSummary = (cid, kind, participants, last_message, unread=0, message_count=1) => ({
    conversation_id: cid, kind, title: null, name_trusted: false,
    participants, message_count, unread_count: unread,
    last_created_ms: last_message ? last_message.created_ms : 0, last_message,
  });
  const last = (content_type, direction, preview, rest={}) => ({message_id: (rest.id || "aa".repeat(16)), content_type, direction, preview, delivery: 2, created_ms: day1, ...rest});
  const pagedMessages = [];
  for (let i = 24; i >= 13; i--) {
    pagedMessages.push({
      message_id: i.toString(16).padStart(2,"0").repeat(16), direction: i % 2 ? "incoming" : "outgoing",
      counterparty:{domain_id:contact.domain_id,peer_id:contact.peer_id}, kind:1,
      content_type: i === 16 ? "application/vnd.asend.resource" : "text/plain",
      text: i === 16 ? null : `分页消息 ${i} ` + "多行内容 ".repeat(i % 4 ? 1 : 4),
      resource_transfer_id: i === 16 ? knownTransfer : null,
      created_ms: day1 + i * 60000, ttl_seconds:3600, delivery:2, unread:false,
      deliveries:[{endpoint_id:"e1".repeat(16),state:"DELIVERED",result:2}],
    });
  }
  const olderMessages = [];
  for (let i = 12; i >= 1; i--) {
    olderMessages.push({
      message_id: i.toString(16).padStart(2,"0").repeat(16), direction: i % 2 ? "incoming" : "outgoing",
      counterparty:{domain_id:contact.domain_id,peer_id:contact.peer_id}, kind:1,
      content_type: i === 4 ? "application/vnd.asend.resource" : "text/plain",
      text: i === 4 ? null : `历史消息 ${i} ` + "长文本内容 ".repeat(i % 3 ? 1 : 3),
      resource_transfer_id: i === 4 ? knownTransfer : null,
      created_ms: day1 + i * 60000, ttl_seconds:3600, delivery:2, unread:false,
      deliveries:[{endpoint_id:"e1".repeat(16),state:"DELIVERED",result:2}],
    });
  }
  const data = {
    local, contact, contact2, deviceActive, deviceExpired, devicePending, groupSubjectA, groupSubjectB, assistant,
    cids:{cidContact,cidDeviceA,cidDeviceE,cidDeviceP,cidDeviceU,cidGroup,cidAssistant,cidContact2,cidPaged},
    knownTransfer, unknownTransfer,
    conversations:[
      convSummary(cidContact,"direct",[local,contact],last("text/plain","incoming","路线图已经整理好啦，看看？"),2,6),
      convSummary(cidDeviceA,"direct",[local,{...deviceActive}],last("text/plain","outgoing",null,{id:"b1".repeat(16)}),0,1),
      convSummary(cidDeviceE,"direct",[local,{...deviceExpired}],last("text/plain",undefined,null,{id:"b2".repeat(16)}),0,1),
      convSummary(cidDeviceP,"direct",[local,{...devicePending}],last("text/plain","incoming",null,{id:"b3".repeat(16)}),0,1),
      convSummary(cidDeviceU,"direct",[local,{domain_id:"37".repeat(16),peer_id:"38".repeat(16),display_name:null,avatar:{kind:"generated",initials:"38",seed:"38"}}],last("text/plain","incoming",null,{id:"b4".repeat(16)}),0,1),
      convSummary(cidGroup,"group",[local,groupSubjectA,groupSubjectB],last("text/plain","incoming","源文件也放在这里了",{id:"b5".repeat(16)}),1,1),
      convSummary(cidAssistant,"assistant",[local,assistant],last("text/plain","outgoing","本周讨论摘要已生成",{id:"b6".repeat(16)}),0,1),
      convSummary(cidContact2,"direct",[local,contact2],null,0,0),
      convSummary(cidPaged,"direct",[local,contact],last("text/plain","incoming","分页历史",{id:"b7".repeat(16),created_ms:day1+24*60000}),0,24),
    ],
    histories:{
      [`/api/v1/conversations/${cidContact}/messages?limit=100`]: {api_version:1,conversation_id:cidContact,messages:histContact,has_more:false,next:null},
      [`/api/v1/conversations/${cidDeviceA}/messages?limit=100`]: {api_version:1,conversation_id:cidDeviceA,messages:[],has_more:false,next:null},
      [`/api/v1/conversations/${cidDeviceE}/messages?limit=100`]: {api_version:1,conversation_id:cidDeviceE,messages:[],has_more:false,next:null},
      [`/api/v1/conversations/${cidDeviceP}/messages?limit=100`]: {api_version:1,conversation_id:cidDeviceP,messages:[],has_more:false,next:null},
      [`/api/v1/conversations/${cidDeviceU}/messages?limit=100`]: {api_version:1,conversation_id:cidDeviceU,messages:[],has_more:false,next:null},
      [`/api/v1/conversations/${cidGroup}/messages?limit=100`]: {api_version:1,conversation_id:cidGroup,messages:[],has_more:false,next:null},
      [`/api/v1/conversations/${cidAssistant}/messages?limit=100`]: {api_version:1,conversation_id:cidAssistant,messages:[],has_more:false,next:null},
      [`/api/v1/conversations/${cidContact2}/messages?limit=100`]: {api_version:1,conversation_id:cidContact2,messages:[{message_id:"c2".repeat(16),direction:"incoming",content_type:"text/plain",text:"会话二消息",created_ms:day1,delivery:2,unread:false,deliveries:[]}],has_more:false,next:null},
      [`/api/v1/conversations/${cidPaged}/messages?limit=100`]: {api_version:1,conversation_id:cidPaged,messages:pagedMessages,has_more:true,next:{before_ms:pagedMessages[0].created_ms,before_id:pagedMessages[0].message_id}},
      [`/api/v1/conversations/${cidPaged}/messages?limit=100&before_ms=${pagedMessages[0].created_ms}&before_id=${pagedMessages[0].message_id}`]: {api_version:1,conversation_id:cidPaged,messages:olderMessages,has_more:false,next:null},
    },
    details:{
      [cidContact]: {api_version:1,conversation_id:cidContact,kind:"direct",participants:[local,contact],members:[],notices:[],files:{state:"available",items:[{transfer_id:knownTransfer,state:"ARMED",epoch:2,file_count:1,total_bytes:12345,saved_evidence:false,checkpoint_present:true}]},capabilities:{conversation_history:true,group_members:false,conversation_notices:false,conversation_files:true,contact_profiles:true}},
      [cidDeviceA]: {api_version:1,conversation_id:cidDeviceA,kind:"direct",participants:[local,deviceActive],members:[],notices:[],files:{state:"available",items:[]},capabilities:{}},
      [cidDeviceE]: {api_version:1,conversation_id:cidDeviceE,kind:"direct",participants:[local,deviceExpired],members:[],notices:[],files:{state:"available",items:[]},capabilities:{}},
      [cidDeviceP]: {api_version:1,conversation_id:cidDeviceP,kind:"direct",participants:[local,devicePending],members:[],notices:[],files:{state:"available",items:[]},capabilities:{}},
      [cidDeviceU]: {api_version:1,conversation_id:cidDeviceU,kind:"direct",participants:[local,{domain_id:"37".repeat(16),peer_id:"38".repeat(16),display_name:null,avatar:{kind:"generated",initials:"38",seed:"38"},endpoints:[]}],members:[],notices:[],files:{state:"available",items:[]},capabilities:{}},
      [cidGroup]: {api_version:1,conversation_id:cidGroup,kind:"group",participants:[local,groupSubjectA,groupSubjectB],members:[{domain_id:groupSubjectA.domain_id,peer_id:groupSubjectA.peer_id,revoked:false,effective:"allow"},{domain_id:groupSubjectB.domain_id,peer_id:groupSubjectB.peer_id,revoked:false,effective:"allow"}],notices:[],files:{state:"available",items:[]},capabilities:{}},
      [cidAssistant]: {api_version:1,conversation_id:cidAssistant,kind:"assistant",participants:[local,assistant],members:[],notices:[],files:{state:"available",items:[]},capabilities:{}},
      [cidContact2]: {api_version:1,conversation_id:cidContact2,kind:"direct",participants:[local,contact2],members:[],notices:[],files:{state:"available",items:[]},capabilities:{}},
      [cidPaged]: {api_version:1,conversation_id:cidPaged,kind:"direct",participants:[local,contact],members:[],notices:[],files:{state:"available",items:[{transfer_id:knownTransfer,state:"ARMED",epoch:2,file_count:1,total_bytes:12345,saved_evidence:false,checkpoint_present:true}]},capabilities:{}},
    },
    directoryDevices:[
      {domain_id:deviceActive.domain_id,peer_id:deviceActive.peer_id,endpoint_id:"a1".repeat(16),state:"Active",expired:false,name:null,name_trusted:false},
      {domain_id:deviceExpired.domain_id,peer_id:deviceExpired.peer_id,endpoint_id:"e1".repeat(16),state:"Expired",expired:true,name:null,name_trusted:false},
      {domain_id:devicePending.domain_id,peer_id:devicePending.peer_id,endpoint_id:"p1".repeat(16),state:"Pending",expired:false,name:null,name_trusted:false},
      {domain_id:"37".repeat(16),peer_id:"38".repeat(16),endpoint_id:"u1".repeat(16),state:"Unknown",expired:false,name:null,name_trusted:false},
    ],
    files:[
      {transfer_id:knownTransfer,local_domain:local.domain_id,local_peer:local.peer_id,origin_domain:contact.domain_id,origin_peer:contact.peer_id,endpoint_id:"e1".repeat(16),direction:"incoming",state:"ARMED",epoch:2,file_count:1,total_bytes:12345,final_digest_present:false,saved_evidence:false,checkpoint_present:true,conversation_id:cidContact},
    ],
  };
  const setup = fixture + `
const v02 = ${JSON.stringify(data)};
const box = responses["/api/v1/inbox?filter=all"];
box.conversations = v02.conversations;
box.counts = {conversations: v02.conversations.length, total_messages: 30, unread_messages: 3};
box.drafts = [];
responses["/api/v1/inbox?filter=unread"].conversations = v02.conversations.filter(c => c.unread_count > 0);
responses["/api/v1/directory"].devices = v02.directoryDevices;
responses["/api/v1/files"].items = v02.files;
responses["/api/v1/files"].capabilities = {pause:false, resume:false};
const extra = Object.assign({}, v02.histories, v02.details);
const origResponses = responses;
window.__calls = [];
window.__sendCalls = [];
window.__failSend = false;
window.__holdSend = false;
window.__sendResolvers = [];
window.__v02 = v02;
window.fetch = async function (url, options = {}) {
  const method = (options.method || "GET").toUpperCase();
  const key = typeof url === "string" ? url : (url && url.url) || String(url);
  window.__calls.push({method, url:key, body:options.body || null});
  if (method === "POST" && key === "/api/v1/messages/send") {
    const body = JSON.parse(options.body || "{}");
    window.__sendCalls.push(body);
    if (window.__failSend) return {ok:false, status:500, json:async()=>({error:{code:"IO_ERROR",message:"send failed"}})};
    if (window.__holdSend) await new Promise(resolve => window.__sendResolvers.push(resolve));
    return {ok:true, status:200, json:async()=>({api_version:1,status:"applied",message_id:"99".repeat(16),conversation_id:body.conversation_id,state:"Delivered",result:2,endpoint_id:"a1".repeat(16)})};
  }
  if (method === "PUT" && /^\\/api\\/v1\\/conversations\\/[0-9a-f]{32}\\/draft$/.test(key)) {
    const body = JSON.parse(options.body || "{}");
    const cid = key.split("/")[4];
    return {ok:true, status:200, json:async()=>({api_version:1,conversation_id:cid,status:"saved",draft:body.text ? {draft_id:"draft-"+cid,conversation_id:cid,text:body.text,updated_ms:day1} : null})};
  }
  if (method === "POST" && key === "/api/v1/contacts/" + v02.contact.domain_id + "/" + v02.contact.peer_id) {
    const body = JSON.parse(options.body || "{}");
    return {ok:true, status:200, json:async()=>({api_version:1,status:"saved",contact:{domain_id:v02.contact.domain_id,peer_id:v02.contact.peer_id,display_name:body.display_name,name_trusted:false,avatar:v02.contact.avatar}})};
  }
  if (key.startsWith("/api/v1/inbox?filter=")) {
    const filter = key.split("filter=")[1];
    if (filter === "devices") return {ok:true,status:200,json:async()=>({...box,conversations:box.conversations.filter(c=>c.kind==="direct"),counts:{...box.counts,conversations:box.conversations.filter(c=>c.kind==="direct").length}})};
    return {ok:true,status:200,json:async()=>box};
  }
  if (Object.prototype.hasOwnProperty.call(extra, key)) return {ok:true, status:200, json:async()=>extra[key]};
  if (Object.prototype.hasOwnProperty.call(origResponses, key)) return {ok:true, status:200, json:async()=>origResponses[key]};
  throw new Error("unexpected fetch " + method + " " + key);
};
`;
  const page = sourceAsset("index.html", ref)
    .replace('<link rel="stylesheet" href="/style.css">', () => "<style>" + sourceAsset("style.css", ref) + "</style>")
    .replace('<script src="/app.js"></script>', () => "<script>" + setup + "\n" + sourceAsset("app.js", ref) + "</script>");
  const dir = mkdtempSync(resolve("target/v02-"));
  const path = dir + "/fixture.html";
  writeFileSync(path, page);
  return { path, dir };
}
