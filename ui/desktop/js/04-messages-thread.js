  function ui(id) { return document.getElementById(id); }
  function click(id, fn) { ui(id).addEventListener("click", fn); }
  const drafts = new Map();
  const draftDirty = new Set();
  const draftTimers = new Map();
  let active = null, devices = [], directoryDevices = [], threads = [], inboxRequest = 0, directoryRequest = 0;
  let inboxStates = {};
  ["all", "unread", "devices"].forEach(function (key) {
    inboxStates[key] = { filter: key, threads: [], nextCursor: null, hasMore: false, loaded: false, loadingFirst: false, loadingMore: false, request: 0, totals: null, loadMoreError: "" };
  });
  const threadCache = new Map();
  var inboxLoadMoreButton = document.getElementById("inbox-load-more");
  var inboxLoadMoreStatus = document.getElementById("inbox-load-more-status");
  var inboxSearchScope = document.getElementById("inbox-search-scope");
  let fileTasks = new Map(), fileCapabilities = {};
  const editor = ui("send-text");
  function threadKey() { return active ? active.conversation_id : "new"; }
  async function flushDraft(conversationId) {
    const timer = draftTimers.get(conversationId);
    if (timer) clearTimeout(timer);
    draftTimers.delete(conversationId);
    const text = drafts.get(conversationId) || "";
    try {
      var response = await apiRequest("/api/v1/conversations/" + encodeURIComponent(conversationId) + "/draft", {
        method: "PUT",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ text: text }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      if ((drafts.get(conversationId) || "") === text) draftDirty.delete(conversationId);
    } catch (error) {
      if (active && active.conversation_id === conversationId) {
        sendStatus.className = "error";
        sendStatus.textContent = "草稿保存失败：" + (error && error.message ? error.message : "未知错误");
      }
    }
  }
  function rememberDraft(conversationId, text) {
    if (text) drafts.set(conversationId, text);
    else drafts.delete(conversationId);
    draftDirty.add(conversationId);
    const previous = draftTimers.get(conversationId);
    if (previous) clearTimeout(previous);
    draftTimers.set(conversationId, setTimeout(function () {
      draftTimers.delete(conversationId);
      flushDraft(conversationId);
    }, 400));
  }
  function deviceName(d) { return "设备 " + d.endpoint_id.slice(0, 8); }
  function shortId(value, length) { return String(value || "").replace(/[^0-9a-f]/gi, "").slice(0, length || 8); }
  function matches(c, d) {
    if (!d) return false;
    if (c.device && c.device.endpoint_id === d.endpoint_id && c.device.peer_id === d.peer_id && c.device.domain_id === d.domain_id) return true;
    if (Array.isArray(c.participants) && c.participants.length) {
      return c.participants.some(p => p.domain_id === d.domain_id && p.peer_id === d.peer_id);
    }
    return Array.isArray(c.messages) && c.messages.length && c.messages.every(m => m.counterparty &&
      m.counterparty.domain_id === d.domain_id && m.counterparty.peer_id === d.peer_id);
  }
  function endpoints(c) { return devices.filter(d => matches(c, d)); }
  function ownerDevices(c) { return directoryDevices.filter(d => matches(c, d)); }
  function remoteParticipant(c) {
    const participants = Array.isArray(c.participants) ? c.participants : [];
    if (!participants.length) return null;
    const localDomain = ui("send-local-domain").value.trim();
    const localPeer = ui("send-local-peer").value.trim();
    if (localDomain && localPeer) {
      const remote = participants.find(p => !(p.domain_id === localDomain && p.peer_id === localPeer));
      if (remote) return remote;
    }
    const named = participants.find(p => p.display_name);
    return named || participants[participants.length - 1];
  }
  function deviceStateInfo(c) {
    const entries = [];
    if (c.detail && Array.isArray(c.detail.participants)) {
      c.detail.participants.forEach(p => (p.endpoints || []).forEach(e => entries.push({state:e.state, expired:e.expired})));
    }
    ownerDevices(c).forEach(d => entries.push({state:d.state, expired:d.expired}));
    if (c.device) entries.push({state:c.device.state || "Unknown", expired:c.device.expired});
    if (!entries.length) return "unknown";
    if (entries.some(e => e.expired || e.state === "Expired" || e.state === "expired")) return "expired";
    if (entries.some(e => (e.state === "Active" || e.state === "active") && !e.expired)) return "active";
    if (entries.some(e => e.state === "Pending" || e.state === "pending")) return "pending";
    return "unknown";
  }
  function deviceStatusLabel(state) {
    if (state === "active") return "已验证 · 在线状态未知";
    if (state === "expired") return "绑定已过期";
    if (state === "pending") return "待确认";
    return "设备状态未知";
  }
  function objectPresentation(c) {
    const remote = remoteParticipant(c);
    const namedContact = remote && typeof remote.display_name === "string" && remote.display_name.trim().length > 0;
    const kind = c.kind === "group" ? "group" : (c.kind === "assistant" || c.kind === "bot") ? "assistant"
      : namedContact ? "contact"
      : (ownerDevices(c).length || c.device || (c.detail && Array.isArray(c.detail.participants) && c.detail.participants.some(p => Array.isArray(p.endpoints) && p.endpoints.length))) ? "device" : "contact";
    const cid = c.conversation_id || "";
    if (kind === "group") {
      const count = c.detail && Array.isArray(c.detail.members) ? c.detail.members.length : 0;
      return { kind, title: c.title || ("群组 " + cid.slice(0, 8)), status: count ? ("群组 · " + count + " 位成员") : "群组", icon: "Mountain" };
    }
    if (kind === "assistant") {
      return { kind, title: (remote && remote.display_name) || c.title || "本机助手", status: "本机助手 · 仅本地草稿", icon: "Bot" };
    }
    if (kind === "device") {
      const endpointId = (c.device && c.device.endpoint_id) || (ownerDevices(c)[0] && ownerDevices(c)[0].endpoint_id) ||
        (c.detail && Array.isArray(c.detail.participants) && c.detail.participants.map(p => (p.endpoints || [])[0]).find(e => e && e.endpoint_id) || {}).endpoint_id ||
        (remote && remote.endpoints && remote.endpoints[0] && remote.endpoints[0].endpoint_id) || "";
      const title = endpointId ? ("设备 " + endpointId.slice(0, 8)) : (remote && remote.peer_id ? ("设备 " + remote.peer_id.slice(0, 8)) : ("设备 " + cid.slice(0, 8)));
      return { kind, title, status: deviceStatusLabel(deviceStateInfo(c)), icon: "MonitorSmartphone" };
    }
    const name = remote && typeof remote.display_name === "string" ? remote.display_name.trim() : "";
    const title = name || ("联系人 " + ((remote && (remote.peer_id || remote.domain_id)) || cid).slice(0, 8));
    const avatar = (remote && remote.avatar) || {};
    let initials = avatar.initials || name || (remote && (remote.peer_id || remote.domain_id)) || cid;
    initials = Array.from(String(initials)).slice(0, 2).join("");
    const seed = String(avatar.seed || (remote && remote.peer_id) || cid);
    let sum = 0;
    for (let i = 0; i < seed.length; i += 1) sum += seed.charCodeAt(i);
    const palette = ["#c6d9fd", "#ffddb9", "#e8ddff", "#bdded2", "#fdd4be", "#daebbd", "#efdcbd", "#e0d9ff", "#f3d2d4"];
    return { kind, title, status: name ? "联系人 · 名称未验证" : "联系人 · 未命名", icon: "UserRound", initials, color: palette[sum % palette.length] };
  }
  function applyAvatar(node, pres, size) {
    const px = size || 40;
    node.className = "object-avatar avatar-" + pres.kind;
    node.style.width = px + "px";
    node.style.height = px + "px";
    node.replaceChildren();
    if (pres.kind === "contact") {
      node.textContent = pres.initials || "?";
      node.style.background = pres.color || "#d9d6ff";
      node.style.color = "#333";
    } else {
      node.append(svgIcon(pres.icon, Math.round(px * 0.52)));
      node.style.background = pres.kind === "group" ? "#d2eee3" : pres.kind === "device" ? "#e3e5ff" : "#eee4ff";
      node.style.color = pres.kind === "group" ? "#38766c" : pres.kind === "device" ? "#5255df" : "#7953cc";
    }
    return node;
  }
  function avatarNode(pres, size) { return applyAvatar(el("span", "object-avatar avatar-" + pres.kind), pres, size || 40); }
  function title(c) { return objectPresentation(c).title; }
  function target(d) {
    ui("send-target-domain").value = d ? d.domain_id : "";
    ui("send-target-peer").value = d ? d.peer_id : "";
    ui("send-target-endpoint").value = d ? d.endpoint_id : "";
    ui("send-addr").value = "";
    ui("target-help").textContent = d ? "当前目标 · "+deviceName(d)+"，请核对连接地址" : "请选择有效绑定";
    ui("send-button").disabled = !d;
    ui("relay-send").disabled = !d;
  }
  function openOptions(id) {
    showPage("messages");
    ui("app").setAttribute("data-chat", "open");
    ui("app").setAttribute("data-info","auto");
    ui("options").hidden = false;
    ui("advanced").open = id === "advanced";
    ui("relay-preview").textContent = editor.value ? "待接力 · "+editor.value.slice(0,100)+(editor.value.length>100?"…":"") : "请在消息输入框填写接力内容";
    ui("options").scrollTop = 0;
    if (id && ui(id).scrollIntoView) ui(id).scrollIntoView({block:"nearest"});
    ui("close-options").focus({preventScroll:true});
  }
  function closeOptions() { ui("options").hidden = true; ui("relay-preview").textContent = ""; editor.focus(); }
  function revealThread() {
    ui("app").setAttribute("data-chat","open");
    ui("app").setAttribute("data-info","auto");
    ui("options").hidden = true;
  }
  let historyRequest = 0;
  let detailRequest = 0;
  var loadOlderButton = document.getElementById("load-older");
  var loadingOlder = false;
  async function loadConversationDetail(c) {
    if (!c) return;
    const seq = ++detailRequest;
    c.detailLoading = true;
    c.detailError = "";
    try {
      var response = await apiRequest("/api/v1/conversations/" + encodeURIComponent(c.conversation_id), {
        cache: "no-store",
      });
      var data = await response.json().catch(function () { return null; });
      if (seq !== detailRequest) return;
      if (!response.ok || !data) {
        const code = data && data.error ? data.error.code : ("HTTP " + response.status);
        throw new Error(code || "DETAIL_FAILED");
      }
      const previousTitle = c.title === undefined ? null : c.title;
      if (data && data.conversation) {
        c.title = data.conversation.title === undefined ? c.title : data.conversation.title;
        c.name_trusted = data.conversation.name_trusted === true;
      }
      const targetThread = threads.find(t => t.conversation_id === c.conversation_id) || threadCache.get(c.conversation_id);
      if (targetThread) {
        targetThread.title = c.title === undefined ? targetThread.title : c.title;
        targetThread.name_trusted = c.name_trusted === true;
        targetThread.detail = data;
        targetThread.detailLoading = false;
        targetThread.detailError = "";
      }
      c.detail = data;
      c.detailLoading = false;
      c.detailError = "";
      const cached = threadCache.get(c.conversation_id);
      if (cached) {
        cached.title = c.title === undefined ? cached.title : c.title;
        cached.name_trusted = c.name_trusted === true;
        cached.detail = data;
        cached.detailLoading = false;
        cached.detailError = "";
      }
      if (previousTitle !== (c.title === undefined ? null : c.title)) refreshInboxView();
      if (active && active.conversation_id === c.conversation_id) {
        active.detail = data;
        active.detailLoading = false;
        active.detailError = "";
        drawThread({ preserveAnchor: true });
      }
    } catch (error) {
      if (seq !== detailRequest) return;
      const message = error && error.message ? error.message : "未知错误";
      c.detailLoading = false;
      c.detailError = message;
      const targetThread = threads.find(t => t.conversation_id === c.conversation_id) || threadCache.get(c.conversation_id);
      if (targetThread) {
        targetThread.detailLoading = false;
        targetThread.detailError = message;
      }
      if (active && active.conversation_id === c.conversation_id) {
        active.detailLoading = false;
        active.detailError = message;
        drawThread({ preserveAnchor: true });
      }
    }
  }
  async function loadHistory(c) {
    const seq = ++historyRequest;
    try {
      var response = await apiRequest("/api/v1/conversations/" + encodeURIComponent(c.conversation_id) + "/messages?limit=100", {
        cache: "no-store",
      });
      var data = await response.json().catch(function () { return null; });
      if (seq !== historyRequest) return;
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      const targetThread = threads.find(t => t.conversation_id === c.conversation_id);
      if (targetThread) {
        targetThread.messages = data.messages || [];
        targetThread.has_more = data.has_more === true;
        targetThread.next = data.next || null;
      }
      if (active && active.conversation_id === c.conversation_id) {
        active.messages = data.messages || [];
        active.has_more = data.has_more === true;
        active.next = data.next || null;
        drawThread({ initial: true });
      }
    } catch (error) {
      if (seq !== historyRequest) return;
      if (active && active.conversation_id === c.conversation_id) {
        active.messages = [];
        drawThread();
        sendStatus.className = "error";
        sendStatus.textContent = "历史读取失败：" + (error && error.message ? error.message : "未知错误");
      }
    }
  }
  async function loadOlderMessages() {
    if (!active || loadingOlder || !active.has_more || !active.next) return;
    const c = active;
    const anchor = captureTimelineAnchor();
    loadingOlder = true;
    if (loadOlderButton) loadOlderButton.disabled = true;
    try {
      const url = "/api/v1/conversations/" + encodeURIComponent(c.conversation_id) +
        "/messages?limit=100&before_ms=" + encodeURIComponent(c.next.before_ms) +
        "&before_id=" + encodeURIComponent(c.next.before_id);
      var response = await apiRequest(url, { cache: "no-store" });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      const targetThread = threads.find(t => t.conversation_id === c.conversation_id);
      const older = Array.isArray(data.messages) ? data.messages : [];
      const merged = older.concat(Array.isArray(c.messages) ? c.messages : []);
      c.messages = merged;
      c.has_more = data.has_more === true;
      c.next = data.next || null;
      if (targetThread) {
        targetThread.messages = merged;
        targetThread.has_more = c.has_more;
        targetThread.next = c.next;
      }
      if (active && active.conversation_id === c.conversation_id) {
        drawThread({ anchor: anchor });
      }
    } catch (error) {
      sendStatus.className = "error";
      sendStatus.textContent = "更早消息读取失败：" + (error && error.message ? error.message : "未知错误");
    } finally {
      loadingOlder = false;
      if (loadOlderButton) loadOlderButton.disabled = false;
    }
  }
  function selectThread(c) {
    if (threadKey() !== c.conversation_id) {
      const previousKey = active ? active.conversation_id : null;
      if (previousKey) {
        if (editor.value) drafts.set(previousKey, editor.value);
        else drafts.delete(previousKey);
        if (draftDirty.has(previousKey)) flushDraft(previousKey);
      }
      active = c;
      editor.value = drafts.get(c.conversation_id) || "";
      sendStatus.textContent = "Enter 发送 · Shift + Enter 换行";
      sendStatus.className = "";
      const list = endpoints(c);
      target(list.length === 1 ? list[0] : null);
    }
    active = c;
    if (!Array.isArray(active.messages)) active.messages = [];
    if (loadOlderButton) loadOlderButton.hidden = !(active.has_more && active.next);
    revealThread();
    drawThread({ initial: true });
    applyQuickFilter();
    loadHistory(active);
    loadConversationDetail(active);
  }
  function messageLabel(m) {
    const type = (m && m.content_type) || "";
    if (type === "application/vnd.asend.resource" || (m && m.resource_transfer_id)) return "文件引用";
    if (type === "text/plain") return "文本消息";
    if (type.startsWith("image/")) return "图片消息";
    if (type.startsWith("audio/")) return "音频消息";
    if (type.startsWith("video/")) return "视频消息";
    return type || "消息";
  }
  function isResourceMessage(m) { return !!(m && (m.resource_transfer_id || m.content_type === "application/vnd.asend.resource")); }
  function isMediaMessage(m) { return !!(m && /^(image|audio|video)\//.test(m.content_type || "")); }
  function messagePlainText(m) {
    if (!m || isResourceMessage(m) || isMediaMessage(m)) return null;
    return typeof m.text === "string" ? m.text : null;
  }
  function pad2(value) { return String(value).padStart(2, "0"); }
  function formatShortTime(ms) {
    if (!Number.isFinite(Number(ms))) return "";
    const d = new Date(Number(ms));
    return pad2(d.getHours()) + ":" + pad2(d.getMinutes());
  }
  function dayKey(ms) {
    if (!Number.isFinite(Number(ms))) return "unknown";
    const d = new Date(Number(ms));
    return d.getFullYear() + "-" + d.getMonth() + "-" + d.getDate();
  }
  function dayLabel(ms) {
    if (!Number.isFinite(Number(ms))) return "";
    const d = new Date(Number(ms));
    const now = new Date();
    const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    const dayStart = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
    const diff = Math.round((todayStart - dayStart) / 86400000);
    if (diff === 0) return "今天";
    if (diff === 1) return "昨天";
    if (d.getFullYear() === now.getFullYear()) return (d.getMonth() + 1) + "月" + d.getDate() + "日";
    return d.getFullYear() + "年" + (d.getMonth() + 1) + "月" + d.getDate() + "日";
  }
  function deliveryRequirementLabel(level) {
    const label = ({1:"尽力发送",2:"要求接受回执",3:"要求投递回执"})[Number(level)] || "未设置";
    return "投递要求：" + label;
  }
  function deliveryStateLabel(state) {
    const key = String(state || "").toUpperCase();
    const labels = {
      DELIVERED:"已送达", ACCEPTED:"已接受", ACK_WAIT:"等待回执", QUEUED:"排队中", SENDING:"发送中",
      UNKNOWN:"结果未知", REJECTED:"已拒绝", EXPIRED:"已过期", FAILED:"失败", CANCELLED:"已取消", LOCAL_WRITE:"已写入本机",
    };
    return labels[key] || key || "状态未知";
  }
  function deliveryResultSummary(deliveries) {
    const list = Array.isArray(deliveries) ? deliveries : [];
    if (!list.length) return "结果：尚无投递结果";
    if (list.length === 1) return "结果：" + deliveryStateLabel(list[0].state);
    const success = list.filter(function (item) {
      const state = String(item && item.state || "").toUpperCase();
      return state === "DELIVERED" || state === "ACCEPTED" || state === "LOCAL_WRITE";
    }).length;
    if (success === list.length) return "结果：全部完成（" + success + "/" + list.length + "）";
    if (success > 0) return "结果：部分完成（" + success + "/" + list.length + "）";
    return "结果：未完成（0/" + list.length + "）";
  }
  function transferStateLabel(state) {
    const key = String(state || "").toUpperCase();
    const labels = {
      LIST:"待领取", ARMED:"已就绪", WRITING:"接收中", CHECK:"校验中", READY:"待提交", COMMITTING:"提交中",
      SAVED:"已保存", PAUSED:"已暂停", RECOVER:"恢复中", CANCELLED:"已取消", REJECTED:"已拒绝", FAILED:"失败", UNKNOWN:"状态未知",
    };
    return labels[key] || key || "状态未知";
  }
  function formatBytes(bytes) {
    const value = Number(bytes);
    if (!Number.isFinite(value) || value < 0) return "大小待获取";
    if (value < 1024) return value + " 字节";
    if (value < 1024 * 1024) return (value / 1024).toFixed(1) + " KB";
    if (value < 1024 * 1024 * 1024) return (value / (1024 * 1024)).toFixed(1) + " MB";
    return (value / (1024 * 1024 * 1024)).toFixed(1) + " GB";
  }
  function findFileTask(transferId) {
    const base = fileTasks.get(transferId) || null;
    let detailItem = null;
    if (active && active.detail && active.detail.files && Array.isArray(active.detail.files.items)) {
      detailItem = active.detail.files.items.find(function (item) { return item && item.transfer_id === transferId; }) || null;
    }
    if (!base && !detailItem) return null;
    return Object.assign({}, detailItem || {}, base || {});
  }
  function renderFileCard(m) {
    const transferId = m.resource_transfer_id || "";
    const task = findFileTask(transferId);
    const card = el("div", "file-card");
    const body = el("div", "file-card-body");
    const icon = el("span", "file-card-icon");
    icon.append(svgIcon("FileText", 22));
    const info = el("div", "file-card-info");
    if (!task) {
      info.append(el("strong", "", "文件信息待获取"), el("small", "", "仅收到文件引用，尚未关联文件任务"));
      body.append(icon, info);
      card.append(body);
    } else {
      const name = task.name || task.file_name || task.filename || "文件名待获取";
      const size = formatBytes(task.total_bytes);
      const state = transferStateLabel(task.state);
      const progress = typeof task.progress_percent === "number" ? task.progress_percent + "%" : (typeof task.progress === "string" && task.progress ? task.progress : "进度待获取");
      info.append(el("strong", "", name), el("small", "", size + " · " + state + " · " + progress));
      body.append(icon, info);
      const open = el("button", "file-open", "查看文件任务");
      open.type = "button";
      open.addEventListener("click", function () { openFileTask(transferId); });
      card.append(body, open);
    }
    const diagnostics = el("details", "file-diagnostics");
    diagnostics.append(el("summary", "", "诊断详情"));
    diagnostics.append(el("span", "meta", "transfer_id " + transferId));
    if (task) diagnostics.append(el("span", "meta", "state " + String(task.state || "") + " · epoch " + String(task.epoch === undefined ? "未知" : task.epoch) + " · file_count " + String(task.file_count === undefined ? "未知" : task.file_count) + " · saved_evidence " + (task.saved_evidence ? "有" : "无")));
    card.append(diagnostics);
    return card;
  }
  function renderMediaPlaceholder(m) {
    const wrap = el("div", "message-media");
    const placeholder = el("div", "media-placeholder");
    const icon = el("span", "media-icon");
    icon.append(svgIcon("Image", 24));
    const text = el("div", "media-copy");
    text.append(el("strong", "", messageLabel(m)), el("small", "", "本地预览未授权"));
    placeholder.append(icon, text);
    wrap.append(placeholder);
    return wrap;
  }
  function senderName(m) {
    if (m.direction === "outgoing") return "我";
    const cp = m.counterparty;
    if (cp) {
      const profiles = (active && active.detail && Array.isArray(active.detail.participants) ? active.detail.participants : (active && active.participants) || []);
      const profile = profiles.find(function (p) { return p && p.domain_id === cp.domain_id && p.peer_id === cp.peer_id; });
      if (profile && profile.display_name) return profile.display_name;
      return "对方 " + String(cp.peer_id || cp.domain_id || "").slice(0, 8);
    }
    return "对方";
  }
  function openMessageActions(message, returnFocusNode) {
    const text = messagePlainText(message);
    openDialog({
      title: "消息操作",
      initialFocusId: text !== null ? "message-action-copy" : "app-dialog-close",
      returnFocus: returnFocusNode || document.activeElement,
      build: function (body) {
        body.append(
          dialogAction({
            id: "message-action-copy",
            icon: "Copy",
            title: "复制文本",
            subtitle: text !== null ? "仅复制正文，不含状态行" : "当前消息没有可复制的纯文本",
            disabled: text === null,
            unavailable: text === null,
            onClick: async function () {
              try {
                await writeClipboardText(text);
                closeDialog(true);
                sendStatus.className = "";
                sendStatus.textContent = "已复制消息文本";
              } catch (error) {
                sendStatus.className = "error";
                sendStatus.textContent = "复制失败：" + (error && error.message ? error.message : "未知错误");
              }
            },
          }),
          dialogAction({ icon: "MessageCircle", title: "引用回复", subtitle: "当前接口未提供引用消息能力", disabled: true, unavailable: true }),
          dialogAction({ icon: "Trash2", title: "撤回消息", subtitle: "已披露内容无法保证收回，当前接口未提供撤回", disabled: true, unavailable: true }),
          dialogAction({ icon: "Sparkles", title: "加入摘要", subtitle: "当前接口未提供消息摘要能力", disabled: true, unavailable: true })
        );
      },
    });
  }
  function renderMessageRow(m, pres) {
    const out = m.direction === "outgoing";
    const row = el("div", out ? "event message-row outgoing" : "event message-row");
    if (m.message_id) row.setAttribute("data-message-id", m.message_id);
    row.setAttribute("data-direction", m.direction || "unknown");
    const avatar = el("span");
    applyAvatar(avatar, out ? {kind:"contact", init:true, initials:"我", color:"#d9d6ff"} : pres, 38);
    row.append(avatar);
    const cloud = el("div", "message-cloud");
    const meta = el("div", "message-meta");
    meta.append(el("span", "message-sender", senderName(m)), el("span", "message-time", formatShortTime(m.created_ms)));
    cloud.append(meta);
    if (isResourceMessage(m)) {
      cloud.append(renderFileCard(m));
    } else if (isMediaMessage(m)) {
      cloud.append(renderMediaPlaceholder(m));
    } else {
      cloud.append(el("div", "message-body", messagePlainText(m) !== null ? messagePlainText(m) : messageLabel(m)));
    }
    const status = el("div", "message-status");
    status.append(el("span", "delivery-requirement", deliveryRequirementLabel(m.delivery)));
    status.append(el("span", "status-sep", " · "));
    status.append(el("span", "delivery-result", deliveryResultSummary(m.deliveries)));
    if (m.unread) {
      status.append(el("span", "status-sep", " · "));
      status.append(el("span", "message-unread", "未读"));
    }
    cloud.append(status);
    if (messagePlainText(m) !== null) {
      const actions = el("button", "message-actions");
      actions.type = "button";
      actions.setAttribute("aria-label", "消息操作");
      actions.setAttribute("title", "消息操作");
      actions.append(svgIcon("Ellipsis", 16));
      actions.addEventListener("click", function () {
        actions.focus({ preventScroll: true });
        openMessageActions(m, actions);
      });
      cloud.append(actions);
    }
    row.append(cloud);
    return row;
  }
  function timelineEventRows(t) {
    if (t && typeof t.querySelectorAll === "function") return Array.prototype.slice.call(t.querySelectorAll(".event"));
    if (t && Array.isArray(t.children)) return t.children.filter(function (child) { return child && typeof child.className === "string" && child.className.indexOf("event") >= 0; });
    return [];
  }
  function captureTimelineAnchor() {
    const t = ui("timeline");
    if (!t || typeof t.getBoundingClientRect !== "function") return null;
    const tr = t.getBoundingClientRect();
    const rows = timelineEventRows(t);
    for (let i = 0; i < rows.length; i += 1) {
      const rr = rows[i].getBoundingClientRect();
      if (rr.bottom > tr.top + 0.5) return { id: rows[i].getAttribute("data-message-id"), offset: rr.top - tr.top };
    }
    return null;
  }
  function restoreTimelineAnchor(t, anchor) {
    if (!t || !anchor || !anchor.id || typeof t.getBoundingClientRect !== "function") return false;
    const row = timelineEventRows(t).find(function (item) { return item.getAttribute("data-message-id") === anchor.id; });
    if (!row) return false;
    const offset = row.getBoundingClientRect().top - t.getBoundingClientRect().top;
    t.scrollTop += offset - anchor.offset;
    return true;
  }
  function listPreviewText(c, pres) {
    const last = c.last_message || (c.messages && c.messages.length ? c.messages[c.messages.length - 1] : null);
    if (!last) return pres.kind === "device" ? pres.status + " · 暂无消息" : "暂无消息";
    const dirLabel = last.direction === "outgoing" ? "发出" : last.direction === "incoming" ? "收到" : "";
    const body = typeof last.preview === "string" && last.preview ? last.preview : messageLabel(last);
    const text = (dirLabel ? dirLabel + " · " : "") + body;
    return pres.kind === "device" ? (pres.status + " · " + text) : text;
  }
