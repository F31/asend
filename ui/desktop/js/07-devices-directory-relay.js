  function drawThread(options) {
    const opts = options || {};
    const history = ui("timeline"), info = ui("participant");
    if (loadOlderButton) {
      loadOlderButton.hidden = !active || !(active.has_more && active.next);
      loadOlderButton.textContent = "加载更早消息";
    }
    const canMeasure = history && typeof history.getBoundingClientRect === "function";
    const previousScrollTop = history && typeof history.scrollTop === "number" ? history.scrollTop : 0;
    const atBottomBefore = !canMeasure || history.scrollHeight <= history.clientHeight || (history.scrollHeight - previousScrollTop - history.clientHeight <= 2);
    const anchor = opts.anchor !== undefined ? opts.anchor : (opts.preserveAnchor === false ? null : captureTimelineAnchor());
    history.replaceChildren();
    info.replaceChildren();
    const infoTitleNode = document.getElementById("info-title");
    if (!active) {
      if (infoTitleNode) infoTitleNode.textContent = "会话信息";
      history.append(el("div","welcome","选择会话，或从我的设备开始投送"));
      info.append(el("p","meta","选择会话后查看对端信息"));
      renderNoticeStrip();
      return;
    }
    const pres = objectPresentation(active);
    if (infoTitleNode) infoTitleNode.textContent = isGroupConversation(active) ? "群聊信息" : "会话信息";
    applyAvatar(ui("thread-icon"), pres, 43);
    ui("thread-name").textContent = pres.title;
    ui("thread-summary").textContent = pres.status;
    ui("read-local").hidden = !active.unread_count;
    const historyMessages = Array.isArray(active.messages) ? active.messages : [];
    renderInfoPanel(active, pres, info, historyMessages);
    if (!historyMessages.length) history.append(el("div", "welcome", "输入内容，确认目标后发送"));
    let lastDay = "";
    historyMessages.forEach(function (m) {
      const key = dayKey(m.created_ms);
      if (key !== lastDay) {
        lastDay = key;
        history.append(el("div", "timeline-day", dayLabel(m.created_ms)));
      }
      history.append(renderMessageRow(m, pres));
    });
    if (opts.scrollToBottom || opts.initial) {
      history.scrollTop = history.scrollHeight;
    } else if (anchor && restoreTimelineAnchor(history, anchor)) {
      // anchor restored
    } else if (atBottomBefore) {
      history.scrollTop = history.scrollHeight;
    } else {
      history.scrollTop = previousScrollTop;
    }
    renderNoticeStrip();
  }
  function applyQuickFilter() {
    const query = quickFilter.value.trim().toLowerCase();
    inboxEl.replaceChildren();
    threads.forEach(function (c) {
      const pres = objectPresentation(c);
      const list = endpoints(c);
      const haystack = (pres.title + " " + c.conversation_id + " " + list.map(function (d) { return d.endpoint_id; }).join(" ") + " " + ownerDevices(c).map(function (d) { return d.endpoint_id; }).join(" ")).toLowerCase();
      if (!haystack.includes(query)) return;
      const row = el("button", threadKey() === c.conversation_id ? "thread selected" : "thread");
      row.setAttribute("data-conversation-id", c.conversation_id);
      const body = el("span");
      const last = c.last_message || (c.messages && c.messages.length ? c.messages[c.messages.length - 1] : null);
      body.append(el("strong", "", pres.title), el("small", "", listPreviewText(c, pres)));
      const meta = el("small", "", last && last.created_ms ? formatShortTime(last.created_ms) : "");
      if (c.unread_count) meta.append(el("b", "badge", String(c.unread_count)));
      row.append(avatarNode(pres, 45), body, meta);
      row.addEventListener("click", function () { selectThread(c); });
      inboxEl.append(row);
    });
    if (!inboxEl.children.length) inboxEl.append(el("div", "empty", query ? "没有匹配的会话" : "暂无会话"));
  }
  async function chooseDevice(d) {
    showPage("messages");
    const existing = threads.filter(c=>matches(c,d));
    if (existing.length === 1 && endpoints(existing[0]).length === 1) {
      selectThread(existing[0]);
    } else {
      const localDomain = ui("send-local-domain").value.trim();
      const localPeer = ui("send-local-peer").value.trim();
      if (!localDomain || !localPeer) {
        sendStatus.className = "error";
        sendStatus.textContent = "请先补全本机身份（连接设置）后再创建会话";
        target(d);
        openOptions("advanced");
        return;
      }
      try {
        const response = await apiRequest("/api/v1/conversations", {
          method: "POST", cache: "no-store",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            operation_id: newOperationId(),
            local_domain: localDomain, local_peer: localPeer,
            target_domain: d.domain_id, target_peer: d.peer_id, target_endpoint: d.endpoint_id,
          }),
        });
        const data = await response.json().catch(function () { return null; });
        if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
        const created = { conversation_id: data.conversation_id, kind: data.kind || "direct", participants: data.participants || [], messages: [], unread_count:0, message_count:0, last_created_ms: Date.now(), last_message:null };
        if (!threads.some(c => c.conversation_id === created.conversation_id)) threads.push(created);
        selectThread(created);
      } catch (error) {
        sendStatus.className = "error";
        sendStatus.textContent = "创建会话失败：" + (error && error.message ? error.message : "未知错误");
        target(d);
        openOptions("advanced");
        return;
      }
    }
    if (ui("send-target-endpoint").value !== d.endpoint_id) target(d);
    drawThread();
    openOptions("advanced");
  }
  function deviceButton(d) {
    const b = el("button","device-action","投送至 "+deviceName(d));
    b.addEventListener("click",()=>chooseDevice(d));
    return b;
  }
  function syncDevices(next) {
    directoryDevices = Array.isArray(next) ? next : [];
    devices = next.filter(d=>d.state === "Active" && !d.expired);
    ui("device-count").textContent = devices.length+" 个有效绑定 · 快速投送";
    renderDevicesWorkspace();
    ui("targets").replaceChildren();
    devices.forEach(d => ui("targets").append(deviceButton(d)));
    if (!devices.length) ui("targets").append(el("p","meta","暂无有效绑定，请先连接与配对"));
    if (!active) target(null);
    if (active) {
      const list = endpoints(active);
      if (list.length !== 1 || ui("send-target-endpoint").value !== list[0].endpoint_id)
        target(list.length === 1 ? list[0] : null);
    }
    drawThread({ preserveAnchor: true });
    applyQuickFilter();
  }
  function ready() {
    const list = active ? endpoints(active) : [];
    const valid = list.some(d=>d.endpoint_id === ui("send-target-endpoint").value &&
      d.peer_id === ui("send-target-peer").value && d.domain_id === ui("send-target-domain").value);
    if (!valid || !editor.value.trim() || ["send-addr","send-local-domain","send-local-peer"].some(id=>!ui(id).value.trim())) {
      sendStatus.textContent = !valid ? "请先选择有效的设备绑定" : !editor.value.trim() ? "请输入消息" : "请补全连接参数";
      if (editor.value.trim()) openOptions(valid ? "advanced" : "targets");
      return false;
    }
    return true;
  }
  var chooseTargetButton = document.getElementById("choose-target");
  if (chooseTargetButton) chooseTargetButton.addEventListener("click", () => openOptions("targets"));
  click("configure",()=>openOptions("advanced"));
  click("open-relay",()=>openOptions("relay-tools"));
  click("open-files-tool",()=>showPage("files"));
  click("close-options",closeOptions);
  click("back-to-list",()=>ui("app").setAttribute("data-chat","list"));
  click("read-local",()=>markInboxRead(active));
  click("toggle-info", function () { setInfoPanel(!isInfoPanelVisible(), false); });
  click("info-close", function () { setInfoPanel(false, true); });
  var noticeStripButton = document.getElementById("notice-strip");
  if (noticeStripButton) noticeStripButton.addEventListener("click", function () {
    openNoticeDialog(noticeStripButton.getAttribute("data-notice-id"), noticeStripButton);
  });
  click("add-device", showCreateDialog);
  Object.entries({devices:"devices",files:"files",alerts:"notifications",profile:"profile"}).forEach(([key,page]) => {
    var button = document.getElementById("open-" + key);
    if (button) button.addEventListener("click", function () {
      if (key === "devices") showDevices("list");
      else showPage(page);
    });
  });
  var devicesSource = "nav";
  var devicesSourceLabels = { nav: "侧栏", list: "会话列表", directory: "通讯录", nearby: "附近发现", pairing: "手动配对", devices: "我的设备", profile: "个人空间", notifications: "通知中心", settings: "偏好设置" };
  var deviceMainTab = "devices";
  var deviceAdvancedCurrent = "runtime";
  var relayRecordsCache = [];
  var directoryLoadSeq = 0;
  function showDevices(source, tab) {
    showPage("devices");
    devicesSource = source || "nav";
    var app = ui("app");
    if (app) app.setAttribute("data-devices-source", devicesSource);
    var sourceEl = document.getElementById("devices-source");
    if (sourceEl) sourceEl.textContent = "入口：" + (devicesSourceLabels[devicesSource] || devicesSource);
    deviceTab(tab || "devices");
    renderDevicesWorkspace();
  }
  function deviceTab(key) {
    if (key === "connect" || key === "runtime" || key === "flows") { openDevicesAdvanced(key); return; }
    if (["devices", "records", "files", "sync"].indexOf(key) < 0) key = "devices";
    deviceMainTab = key;
    const advanced = document.getElementById("devices-advanced");
    if (advanced) advanced.hidden = true;
    const advancedToggle = document.getElementById("devices-advanced-toggle");
    if (advancedToggle) advancedToggle.setAttribute("aria-expanded", "false");
    deviceAdvancedCurrent = "runtime";
    ["devices", "records", "files", "sync"].forEach(function (k) {
      var panel = document.getElementById("device-tab-" + k);
      if (panel) panel.hidden = k !== key;
      var tab = document.getElementById("tab-" + k);
      if (tab) {
        tab.className = k === key ? "cur" : "";
        tab.setAttribute("aria-selected", String(k === key));
      }
    });
    if (key === "records") renderDevicesRelayViews();
    if (key === "files") renderDevicesFiles();
  }
  function openDevicesAdvanced(key) {
    var panel = document.getElementById("devices-advanced");
    if (panel) panel.hidden = false;
    var toggle = document.getElementById("devices-advanced-toggle");
    if (toggle) toggle.setAttribute("aria-expanded", "true");
    deviceAdvancedTab(key || deviceAdvancedCurrent || "runtime");
  }
  function closeDevicesAdvanced() {
    var panel = document.getElementById("devices-advanced");
    if (panel) panel.hidden = true;
    var toggle = document.getElementById("devices-advanced-toggle");
    if (toggle) {
      toggle.setAttribute("aria-expanded", "false");
      if (typeof toggle.focus === "function") toggle.focus({ preventScroll: true });
    }
  }
  function deviceAdvancedTab(key) {
    if (["runtime", "connect", "flows"].indexOf(key) < 0) key = "runtime";
    deviceAdvancedCurrent = key;
    ["runtime", "connect", "flows"].forEach(function (k) {
      var panel = document.getElementById("device-" + k);
      if (panel) panel.hidden = k !== key;
      var tab = document.getElementById("adv-tab-" + k);
      if (tab) {
        tab.className = k === key ? "chip active" : "chip";
        tab.setAttribute("aria-pressed", String(k === key));
      }
    });
  }
  function bindingStateLabel(device) {
    if (!device) return "设备状态未知";
    if (device.expired || device.state === "Expired" || device.state === "expired") return "绑定已过期";
    if (device.state === "Pending" || device.state === "pending") return "待确认";
    if (device.state === "Active" || device.state === "active") return "已验证 · 在线状态未知";
    return "设备状态未知";
  }
  function deviceRowTitle(device) {
    if (device && device.name) return device.name + "（名称未验证）";
    if (device && device.endpoint_id) return "设备 " + device.endpoint_id.slice(0, 8);
    return "未命名设备";
  }
  function relayStateLabel(state) {
    return ({ pending_confirmation: "待复制", copied: "已复制", ignored: "已忽略", expired: "已过期", delivered: "已投送", delivered_pending: "已发送", failed: "失败", sent: "已发送" })[String(state || "")] || String(state || "状态未知");
  }
  function relayKindLabel(kind) {
    return ({ text: "文本", link: "链接", command: "命令" })[String(kind || "")] || String(kind || "未知");
  }
  function relayClassLabel(text) {
    const value = String(text || "");
    if (/^https?:\/\/\S+$/i.test(value)) return "网址";
    if (/^(git|docker|npm|pip|cargo|python|cd|ls|ssh|curl|node|sudo|echo)\s/.test(value)) return "命令";
    if (value.includes("\n")) return "多行文本";
    return "文本";
  }
  function renderVerifiedDevices() {
    const picker = document.getElementById("device-picker");
    const count = document.getElementById("devices-verified-count");
    const activeCount = directoryDevices.filter(function (d) { return d && d.state === "Active" && !d.expired; }).length;
    if (count) count.textContent = activeCount + " 台已验证";
    if (!picker) return;
    picker.replaceChildren();
    if (!directoryDevices.length) {
      picker.append(el("div", "empty", "暂无已验证设备绑定 · 请通过添加设备完成配对或显式信任"));
      return;
    }
    directoryDevices.forEach(function (d) {
      const active = d.state === "Active" && !d.expired;
      const stateLabel = bindingStateLabel(d);
      const row = el("div", "device-row" + (active ? " verified" : d.expired ? " expired" : " pending"));
      row.setAttribute("data-endpoint-id", d.endpoint_id || "");
      row.setAttribute("data-state", d.state || "");
      const icon = el("span", "device-row-icon");
      icon.append(svgIcon(active ? "MonitorSmartphone" : "Monitor", 20));
      const body = el("span", "a");
      body.append(el("strong", "", deviceRowTitle(d)), el("small", "", stateLabel + " · 端点 " + String(d.endpoint_id || "").slice(0, 8)));
      const send = el("button", "device-row-send", "投送");
      send.type = "button";
      if (!active) {
        send.disabled = true;
        send.title = stateLabel + "，不可投送";
      } else {
        send.addEventListener("click", function () { openQuickSend({ target: d.endpoint_id, returnFocus: send }); });
      }
      row.append(icon, body, send);
      picker.append(row);
    });
  }
  function renderDevicesRecentRelay() {
    const recent = document.getElementById("devices-recent-relay");
    if (!recent) return;
    recent.replaceChildren();
    if (!relayRecordsCache.length) {
      recent.append(el("div", "empty", "暂无接力记录"));
      return;
    }
    const record = relayRecordsCache[0];
    const row = el("div", "recent-relay-row");
    const icon = el("span", "relay-row-icon " + (record.direction === "incoming" ? "incoming" : "outgoing"));
    icon.append(svgIcon(record.direction === "incoming" ? "ArrowDown" : "ArrowUp", 18));
    const body = el("span", "a");
    const directionLabel = record.direction === "incoming" ? "来自对端" : "发往对端";
    body.append(el("strong", "", directionLabel + " · " + relayKindLabel(record.relay_kind)), el("small", "", String(record.text || "").slice(0, 80) + (String(record.text || "").length > 80 ? "…" : "")));
    row.append(icon, body, el("span", "relay-tag " + (record.expired ? "expired" : String(record.state || "") === "copied" ? "copied" : String(record.state || "") === "ignored" ? "ignored" : ""), relayStateLabel(record.state)));
    recent.append(row);
  }
  function renderDevicesRelayViews() {
    renderDevicesRecentRelay();
    const list = document.getElementById("devices-records");
    const status = document.getElementById("devices-records-status");
    if (!list) return;
    list.replaceChildren();
    if (status) status.textContent = relayRecordsCache.length ? ("共 " + relayRecordsCache.length + " 条 · 待核对 " + relayRecordsCache.filter(function (r) { return r.requires_explicit_action; }).length + " 条") : "";
    if (!relayRecordsCache.length) {
      list.append(el("div", "empty", "暂无接力记录"));
      return;
    }
    relayRecordsCache.forEach(function (record) {
      const row = el("button", "relay-record-row" + (record.expired ? " expired" : ""));
      row.type = "button";
      row.setAttribute("data-message-id", record.message_id);
      row.setAttribute("data-direction", record.direction || "");
      const icon = el("span", "relay-row-icon " + (record.direction === "incoming" ? "incoming" : "outgoing"));
      icon.append(svgIcon(record.direction === "incoming" ? "ArrowDown" : "ArrowUp", 18));
      const body = el("span", "a");
      const fromLabel = (record.direction === "incoming" ? "来自对端" : "发往对端") + " · " + relayKindLabel(record.relay_kind);
      const text = String(record.text || "");
      body.append(el("strong", "", fromLabel), el("small", "", relayClassLabel(text) + " · " + text.length + " 字符 · " + text.slice(0, 48) + (text.length > 48 ? "…" : "")));
      row.append(icon, body, el("span", "relay-tag " + (record.expired ? "expired" : String(record.state || "") === "copied" ? "copied" : String(record.state || "") === "ignored" ? "ignored" : ""), relayStateLabel(record.state)));
      row.addEventListener("click", function () { openRelayReceiveDialog(record, row); });
      list.append(row);
    });
  }
  function renderDevicesFiles() {
    const list = document.getElementById("devices-files");
    if (!list) return;
    list.replaceChildren();
    const items = Array.from(fileTasks.values());
    if (!items.length) {
      list.append(el("div", "empty", "暂无文件任务 · 可前往文件中心选择发送文件"));
      return;
    }
    items.forEach(function (item) {
      const row = el("button", "device-file-row");
      row.type = "button";
      row.setAttribute("data-transfer-id", item.transfer_id);
      const icon = el("span", "device-file-icon");
      icon.append(svgIcon("FileText", 20));
      const body = el("span", "a");
      body.append(el("strong", "", "文件名待获取"), el("small", "", formatBytes(item.total_bytes) + " · " + transferStateLabel(item.state) + " · " + (item.file_count || 0) + " 个文件"));
      row.append(icon, body, svgIcon("ChevronRight", 16));
      row.addEventListener("click", function () { openFileTask(item.transfer_id); });
      list.append(row);
    });
  }
  function renderDevicesWorkspace() {
    renderVerifiedDevices();
    renderDevicesRecentRelay();
    renderDevicesRelayViews();
    renderDevicesFiles();
  }

  // —— 通讯录 ——
  function directoryKnownContacts() {
    const map = new Map();
    const localDomain = ui("send-local-domain") ? ui("send-local-domain").value.trim().toLowerCase() : "";
    const localPeer = ui("send-local-peer") ? ui("send-local-peer").value.trim().toLowerCase() : "";
    Array.from(threadCache.values()).forEach(function (c) {
      if (!c || c.kind === "group" || c.kind === "assistant") return;
      const pres = objectPresentation(c);
      if (pres.kind !== "contact") return;
      const participants = c.detail && Array.isArray(c.detail.participants) ? c.detail.participants : (Array.isArray(c.participants) ? c.participants : []);
      const remote = participants.find(function (p) {
        if (!p) return false;
        if (localDomain && localPeer && p.domain_id && p.peer_id && String(p.domain_id).toLowerCase() === localDomain && String(p.peer_id).toLowerCase() === localPeer) return false;
        return typeof p.display_name === "string" && p.display_name.trim().length > 0;
      }) || null;
      if (!remote) return;
      const key = remote.domain_id + ":" + remote.peer_id;
      if (map.has(key)) return;
      map.set(key, { key: key, conversation: c, profile: remote, title: remote.display_name.trim(), avatar: pres });
    });
    return Array.from(map.values());
  }
  function directoryKnownGroups() {
    const out = [];
    const seen = new Set();
    Array.from(threadCache.values()).forEach(function (c) {
      if (!c || c.kind !== "group" || seen.has(c.conversation_id)) return;
      seen.add(c.conversation_id);
      out.push({ conversation: c, title: objectPresentation(c).title });
    });
    return out;
  }
  function directoryKnownAssistants() {
    const out = [];
    const seen = new Set();
    Array.from(threadCache.values()).forEach(function (c) {
      if (!c || c.kind !== "assistant" || seen.has(c.conversation_id)) return;
      seen.add(c.conversation_id);
      out.push({ conversation: c, title: objectPresentation(c).title });
    });
    return out;
  }
  function updateDirectoryDescriptions() {
    const contacts = directoryKnownContacts();
    const groups = directoryKnownGroups();
    const assistants = directoryKnownAssistants();
    const setDesc = function (id, text) {
      const node = document.getElementById(id);
      if (node) node.textContent = text;
    };
    setDesc("dir-devices-desc", directoryDevices.length + " 台已验证绑定 · 设备接力与传输记录");
    setDesc("dir-people-desc", (contacts.length ? "常用 " + contacts.length + " 位" : "暂无常用") + " · 完整联系人目录未接入（已有备注不算完整目录）");
    setDesc("dir-groups-desc", (groups.length ? groups.length + " 个已有会话" : "暂无已有会话") + " · 群组目录未接入");
    setDesc("dir-bots-desc", (assistants.length ? assistants.length + " 个本机助手会话" : "本机助手草稿") + " · 完整目录未接入");
    setDesc("dir-apps-desc", "应用与服务目录未接入");
    setDesc("dir-nearby-desc", "临时发现 · 尚未验证");
  }
  function directoryContactOpen(conversation) {
    closeDialog(false);
    showPage("messages");
    ui("app").setAttribute("data-chat", "open");
    selectThread(conversation);
  }
  function directoryEntryButton(pres, title, subtitle, onClick) {
    const button = el("button", "entry");
    button.type = "button";
    button.append(avatarNode(pres, 36));
    const body = el("div", "a");
    body.append(el("div", "", title));
    if (subtitle) body.append(el("span", "sub", subtitle));
    button.append(body);
    const arrow = svgIcon("ChevronRight", 16);
    arrow.setAttribute("class", "entry-chevron");
    button.append(arrow);
    button.addEventListener("click", onClick);
    return button;
  }
  function openDirectoryCategoryDialog(key) {
    const titles = { people: "联系人", groups: "群组", bots: "智能助手", apps: "应用与服务" };
    openDialog({
      title: titles[key] || "通讯录",
      returnFocus: document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) {
        if (key === "people") {
          body.append(el("p", "meta", "完整联系人目录未接入；以下为已有会话与本地备注对象，已有备注不代表完整目录。"));
          const contacts = directoryKnownContacts();
          if (!contacts.length) body.append(el("div", "empty", "暂无已知联系人"));
          contacts.forEach(function (entry) {
            const pres = profilePresentation(entry.profile, entry.key);
            body.append(directoryEntryButton(pres, entry.title, "本地备注 · 名称未验证", function () { directoryContactOpen(entry.conversation); }));
          });
          return;
        }
        if (key === "groups") {
          body.append(el("p", "meta", "群组目录未接入；以下为已有群会话对象。"));
          const groups = directoryKnownGroups();
          if (!groups.length) body.append(el("div", "empty", "暂无已有群会话"));
          groups.forEach(function (entry) {
            const pres = objectPresentation(entry.conversation);
            body.append(directoryEntryButton(pres, entry.title, pres.status + " · 群组目录未接入", function () { directoryContactOpen(entry.conversation); }));
          });
          return;
        }
        if (key === "bots") {
          body.append(el("p", "meta", "助手目录未接入；当前显示已有本机助手会话与草稿入口。"));
          const assistants = directoryKnownAssistants();
          if (!assistants.length) {
            body.append(directoryEntryButton({ kind: "assistant", title: "本机助手", initials: "助", icon: "Bot" }, "本机助手草稿", "前往“我的”页查看本机草稿", function () { closeDialog(false); showPage("profile"); }));
          } else {
            assistants.forEach(function (entry) {
              const pres = objectPresentation(entry.conversation);
              body.append(directoryEntryButton(pres, entry.title, "本机助手 · 仅本地草稿 · 目录未接入", function () { directoryContactOpen(entry.conversation); }));
            });
          }
          return;
        }
        body.append(el("div", "empty", "应用与服务目录未接入"));
        body.append(el("p", "meta", "不展示未接入的虚构服务或模拟授权。"));
      },
    });
  }
  function selectDirectory(key) {
    if (key === "devices") { showDevices("directory"); return; }
    if (key === "nearby") {
      var panel = document.getElementById("nearby-panel");
      if (panel) panel.hidden = false;
      if (nearbyList) nearbyList.hidden = false;
      scanNearby();
      return;
    }
    openDirectoryCategoryDialog(key);
  }
  var nearbyLastScan = null;
  var nearbyScanSeq = 0;
  var nearbyExpiryTimer = null;
  function renderNearbyItems(items, scanExpiresAt) {
    nearbyList.replaceChildren();
    if (!items.length) {
      nearbyList.append(el("div", "empty", "未发现附近设备"));
      return;
    }
    let soonest = Infinity;
    const now = Date.now();
    items.forEach(function (item) {
      const expires = Number.isFinite(Number(item.expires_at_ms)) ? Number(item.expires_at_ms) : scanExpiresAt;
      const expired = Number.isFinite(expires) && now > expires;
      if (Number.isFinite(expires) && expires > now && expires < soonest) soonest = expires;
      const card = el("div", "nearby-item" + (expired ? " expired" : ""));
      card.setAttribute("data-address", item.address || "");
      card.setAttribute("data-expired", String(expired));
      const head = el("div", "nearby-item-head");
      head.append(el("strong", "", item.alias || "未命名设备"));
      head.append(el("span", "nearby-badge" + (expired ? " expired" : ""), expired ? "已过期" : "临时发现 · 未验证"));
      card.append(head);
      card.append(el("div", "meta", "地址 " + item.address));
      card.append(el("div", "meta", "实例 " + item.instance_id));
      card.append(el("div", "meta", expired ? "发现已过期 · 请重新扫描，未验证设备不会自动信任" : "临时发现 · 尚未验证 · 不会自动信任"));
      const actions = el("div", "nearby-actions");
      const fill = el("button", "nearby-fill", "填入文件发送地址");
      fill.type = "button";
      if (expired) {
        fill.disabled = true;
        fill.title = "发现已过期，请重新扫描";
      } else {
        fill.addEventListener("click", function () {
          ui("file-send-addr").value = item.address;
          var split = item.address.lastIndexOf(":");
          if (split > 0) {
            var nextPort = Number(item.address.slice(split + 1)) + 1;
            if (Number.isFinite(nextPort) && nextPort > 0 && nextPort <= 65535) {
              ui("file-send-data-addr").value = item.address.slice(0, split + 1) + nextPort;
            }
          }
          ui("file-send-status").textContent = "已填入附近设备地址；仍需选择已信任会话";
        });
      }
      const verify = el("button", "nearby-verify", "核验并手动配对");
      verify.type = "button";
      if (expired) {
        verify.disabled = true;
        verify.title = "发现已过期，请重新扫描";
      } else {
        verify.addEventListener("click", function () {
          showDevices("nearby");
          openDevicesAdvanced("connect");
          var code = document.getElementById("connect-code");
          if (code && typeof code.focus === "function") code.focus({ preventScroll: true });
        });
      }
      actions.append(fill, verify);
      card.append(actions);
      nearbyList.append(card);
    });
    if (nearbyExpiryTimer && typeof clearTimeout === "function") clearTimeout(nearbyExpiryTimer);
    if (Number.isFinite(soonest) && typeof window !== "undefined" && window && typeof window.setTimeout === "function" && typeof clearTimeout === "function") {
      const delay = Math.max(250, Math.min(60000, soonest - now + 30));
      nearbyExpiryTimer = window.setTimeout(function () {
        if (nearbyLastScan) renderNearbyItems(nearbyLastScan.items, nearbyLastScan.expiresAt);
      }, delay);
    }
  }
  async function scanNearby() {
    const seq = ++nearbyScanSeq;
    if (nearbyExpiryTimer && typeof clearTimeout === "function") { clearTimeout(nearbyExpiryTimer); nearbyExpiryTimer = null; }
    nearbyStatus.className = "";
    nearbyStatus.textContent = "扫描中…";
    nearbyList.hidden = false;
    nearbyList.replaceChildren();
    if (nearbyScan) nearbyScan.disabled = true;
    try {
      var response = await apiRequest("/api/v1/nearby/scan", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: "{}",
      });
      var data = await response.json().catch(function () { return null; });
      if (seq !== nearbyScanSeq) return;
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      var items = Array.isArray(data.items) ? data.items : [];
      var scanExpiresAt = Date.now() + 60000;
      nearbyLastScan = { items: items, expiresAt: scanExpiresAt };
      renderNearbyItems(items, scanExpiresAt);
      var expiredCount = items.filter(function (item) { return Number.isFinite(Number(item.expires_at_ms)) && Number(item.expires_at_ms) < Date.now(); }).length;
      nearbyStatus.textContent = "发现 " + items.length + " 台附近设备" + (expiredCount ? "（其中 " + expiredCount + " 台已过期）" : "") + " · 尚未验证，不会自动信任";
      if (nearbyScan) { nearbyScan.disabled = false; nearbyScan.textContent = "重新扫描"; }
    } catch (error) {
      if (seq !== nearbyScanSeq) return;
      nearbyLastScan = null;
      nearbyList.replaceChildren();
      nearbyStatus.className = "error";
      nearbyStatus.textContent = "扫描失败：" + (error && error.message ? error.message : "未知错误");
      if (nearbyScan) { nearbyScan.disabled = false; nearbyScan.textContent = "重试扫描"; }
    }
  }
  function initDirectoryCategories() {
    if (nearbyScan) nearbyScan.addEventListener("click", scanNearby);
    const retryButton = document.getElementById("directory-retry");
    if (retryButton) retryButton.addEventListener("click", function () { loadDirectory(); });
    const specs = [
      ["dir-devices", "devices", "MonitorSmartphone"],
      ["dir-people", "people", "UserRound"],
      ["dir-groups", "groups", "Users"],
      ["dir-bots", "bots", "Bot"],
      ["dir-apps", "apps", "Box"],
      ["dir-nearby", "nearby", "Radio"],
    ];
    specs.forEach(function (spec) {
      const button = document.getElementById(spec[0]);
      if (!button) return;
      button.addEventListener("click", function () { selectDirectory(spec[1]); });
      if (typeof button.querySelector === "function") {
        const tile = button.querySelector(".dir-tile");
        if (tile && !tile.firstChild) tile.append(svgIcon(spec[2], 22));
        const chevron = button.querySelector(".dir-chevron");
        if (chevron && !chevron.firstChild) chevron.append(svgIcon("ChevronRight", 16));
      }
    });
  }
  function renderDirectoryOverview() {
    updateDirectoryDescriptions();
    const list = document.getElementById("dir-common-list");
    const empty = document.getElementById("dir-common-empty");
    if (!list) return;
    list.replaceChildren();
    const contacts = directoryKnownContacts();
    if (!contacts.length) {
      if (empty) empty.hidden = false;
      return;
    }
    if (empty) empty.hidden = true;
    contacts.forEach(function (entry) {
      const pres = profilePresentation(entry.profile, entry.key);
      const row = el("button", "dir-contact-row");
      row.type = "button";
      row.setAttribute("data-domain-id", entry.profile.domain_id || "");
      row.setAttribute("data-peer-id", entry.profile.peer_id || "");
      const body = el("span", "a");
      body.append(el("strong", "", entry.title), el("small", "", "已有会话 · 本地备注 / 名称未验证"));
      row.append(avatarNode(pres, 36), body, svgIcon("ChevronRight", 16));
      row.addEventListener("click", function () { directoryContactOpen(entry.conversation); });
      list.append(row);
    });
  }
  function initDevicesWorkspace() {
    ["devices", "records", "files", "sync"].forEach(function (k) { click("tab-" + k, function () { deviceTab(k); }); });
    ["runtime", "connect", "flows"].forEach(function (k) { click("adv-tab-" + k, function () { deviceAdvancedTab(k); }); });
    click("devices-all-records", function () { deviceTab("records"); });
    click("devices-open-files", function () { showPage("files"); });
    click("devices-add-device", function () { showAddDeviceDialog(); });
    click("devices-advanced-toggle", function () { openDevicesAdvanced("runtime"); });
    click("devices-advanced-close", closeDevicesAdvanced);
    click("review-relay", function () { openOptions("relay-tools"); });
  }

  // —— 快速投送（编辑 → 选目标 → 预览 → 确认 → 结果） ——
  var quickSendState = null;
  var quickSendDraftText = "";
  function quickSendClassify(text) {
    const value = String(text || "");
    let kind = "text";
    let label = "文本";
    if (/^https?:\/\/\S+$/i.test(value)) { kind = "link"; label = "网址"; }
    else if (/^(git|docker|npm|pip|cargo|python|cd|ls|ssh|curl|node|sudo|echo)\s/.test(value)) { kind = "command"; label = "命令"; }
    const suspicious = /[\u200b-\u200f\u202a-\u202e\u2066-\u2069]|password=|token=|PRIVATE KEY/i.test(value);
    return { kind: kind, label: label, suspicious: suspicious };
  }
  async function fetchDirectoryData() {
    var response = await apiRequest("/api/v1/directory", { cache: "no-store" });
    var data = await response.json().catch(function () { return null; });
    if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
    return data;
  }
  function quickSendFocus(id) {
    var node = document.getElementById(id);
    if (node && typeof node.focus === "function") node.focus({ preventScroll: true });
  }
  function quickSendTargetValid() {
    if (!quickSendState) return false;
    const target = quickSendState.devices.find(function (d) { return d && d.endpoint_id === quickSendState.target; });
    return !!(target && target.state === "Active" && !target.expired);
  }
  function quickSendNextValid() {
    if (!quickSendState) return false;
    return !!(quickSendState.text.trim() && quickSendTargetValid() && quickSendState.localDomain.trim() && quickSendState.localPeer.trim() && quickSendState.addr.trim());
  }
  function openQuickSend(options) {
    const opts = options || {};
    const opener = opts.returnFocus || document.activeElement;
    if (opts.text !== undefined) quickSendDraftText = opts.text;
    const start = function () {
      const activeTargets = directoryDevices.filter(function (d) { return d && d.state === "Active" && !d.expired; });
      let target = opts.target || "";
      if (!target && activeTargets.length === 1) target = activeTargets[0].endpoint_id;
      quickSendState = {
        step: "edit",
        text: quickSendDraftText,
        target: target,
        devices: directoryDevices.slice(),
        localDomain: ui("send-local-domain") ? ui("send-local-domain").value.trim() : "",
        localPeer: ui("send-local-peer") ? ui("send-local-peer").value.trim() : "",
        addr: ui("send-addr") ? ui("send-addr").value.trim() : "",
        error: "",
        status: "",
        result: null,
        busy: false,
        directoryError: "",
      };
      if (opts.step && ["edit", "target", "preview", "confirm", "result"].indexOf(opts.step) >= 0) quickSendState.step = opts.step;
      openDialog({
        title: "快速投送",
        returnFocus: opener,
        initialFocus: function () { return document.getElementById("quick-send-text") || document.getElementById("app-dialog-close"); },
        build: function (body) { renderQuickSendBody(body); },
      });
    };
    return fetchDirectoryData().then(function (data) {
      syncDevices(data.devices);
      renderDirectoryOverview();
      start();
    }).catch(function (error) {
      quickSendState = { step: "edit", text: quickSendDraftText, target: opts.target || "", devices: directoryDevices.slice(), localDomain: "", localPeer: "", addr: "", error: "读取已验证设备失败：" + (error && error.message ? error.message : "未知错误"), status: "", result: null, busy: false };
      openDialog({ title: "快速投送", returnFocus: opener, initialFocusId: "app-dialog-close", build: function (body) { renderQuickSendBody(body); } });
      renderQuickSend();
    });
  }
  function quickSendSteps(activeKey) {
    const steps = [["edit", "编辑"], ["target", "选择目标"], ["preview", "预览"], ["confirm", "确认"], ["result", "结果"]];
    const wrap = el("div", "quick-send-steps");
    steps.forEach(function (step) {
      wrap.append(el("span", step[0] === activeKey ? "active" : "", (steps.indexOf(step) + 1) + ". " + step[1]));
    });
    return wrap;
  }
  function renderQuickSend() {
    if (!quickSendState) return;
    if (dialogTitleEl) dialogTitleEl.textContent = "快速投送";
    if (!dialogBodyEl) return;
    dialogBodyEl.replaceChildren();
    renderQuickSendBody(dialogBodyEl);
  }
  function renderQuickSendBody(body) {
    const state = quickSendState;
    if (!state) return;
    const wrapper = el("div", "quick-send-dialog-state");
    wrapper.setAttribute("data-step", state.step);
    body.append(wrapper);
    const step = state.step;
    wrapper.append(quickSendSteps(step));
    if (state.error) {
      const err = el("div", "quick-send-error", state.error);
      err.id = "quick-send-error";
      wrapper.append(err);
    }
    if (step === "edit") {
      const field = el("label", "quick-send-field", "投送内容");
      const area = el("textarea");
      area.id = "quick-send-text";
      area.rows = 4;
      area.maxLength = 4096;
      area.placeholder = "粘贴文字、链接或命令（不会读取系统剪贴板）";
      area.value = state.text;
      field.append(area);
      wrapper.append(field);
      const kind = quickSendClassify(state.text);
      const kindNode = el("div", "quick-send-kind");
      kindNode.id = "quick-send-kind";
      kindNode.textContent = "类型：" + kind.label + " · 仅作接力投送，不会自动执行命令或打开链接";
      wrapper.append(kindNode);
      if (kind.suspicious) wrapper.append(el("div", "quick-send-warning", "检测到疑似敏感信息或不可见字符，请核对后再投送。"));
      wrapper.append(el("p", "meta", "请手动粘贴内容；不读取系统剪贴板，对端收到后仍需自行核对复制。"));
      const actions = el("div", "quick-send-actions");
      const clear = el("button", "dialog-ghost", "清空内容");
      clear.type = "button";
      clear.id = "quick-send-clear";
      clear.addEventListener("click", function () {
        state.text = "";
        quickSendDraftText = "";
        renderQuickSend();
        quickSendFocus("quick-send-text");
      });
      const next = el("button", "dialog-primary", "下一步：选择目标");
      next.type = "button";
      next.id = "quick-send-next-target";
      next.disabled = !state.text.trim();
      next.addEventListener("click", function () {
        if (!state.text.trim()) return;
        state.step = "target";
        state.error = "";
        renderQuickSend();
      });
      area.addEventListener("input", function () {
        state.text = area.value;
        quickSendDraftText = area.value;
        const info = quickSendClassify(area.value);
        kindNode.textContent = "类型：" + info.label + " · 仅作接力投送，不会自动执行命令或打开链接";
        next.disabled = !area.value.trim();
      });
      actions.append(clear, next);
      wrapper.append(actions);
      return;
    }
    if (step === "target") {
      if (state.directoryError) wrapper.append(el("div", "quick-send-error", state.directoryError));
      const activeDevices = state.devices.filter(function (d) { return d && d.state === "Active" && !d.expired; });
      if (activeDevices.length === 1 && !quickSendTargetValid()) state.target = activeDevices[0].endpoint_id;
      const list = el("div", "quick-send-targets");
      list.id = "quick-send-targets";
      if (!state.devices.length) {
        list.append(el("div", "empty", "暂无有效绑定设备，请先添加设备或手动配对"));
      } else {
        state.devices.forEach(function (d) {
          const active = d.state === "Active" && !d.expired;
          const stateLabel = bindingStateLabel(d);
          const row = el("button", "quick-target-row" + (state.target === d.endpoint_id ? " selected" : ""));
          row.type = "button";
          row.setAttribute("data-endpoint-id", d.endpoint_id || "");
          row.setAttribute("data-state", d.state || "");
          row.disabled = !active;
          const icon = el("span", "device-row-icon");
          icon.append(svgIcon(active ? "MonitorSmartphone" : "Monitor", 18));
          const bodySpan = el("span", "a");
          bodySpan.append(el("strong", "", deviceRowTitle(d)), el("small", "", stateLabel + " · 端点 " + String(d.endpoint_id || "").slice(0, 8) + (active ? "" : " · 不可投送")));
          row.append(icon, bodySpan);
          if (state.target === d.endpoint_id) row.append(svgIcon("CircleCheck", 18));
          row.addEventListener("click", function () {
            if (!active) return;
            state.target = d.endpoint_id;
            state.error = "";
            renderQuickSend();
          });
          list.append(row);
        });
        if (!activeDevices.length) list.append(el("p", "meta", "暂无有效绑定可投送；请重新配对或显式信任设备"));
      }
      wrapper.append(el("div", "quick-send-summary", "投送内容：" + state.text.length + " 字符 · " + quickSendClassify(state.text).label + " · 请选择已验证目标"));
      wrapper.append(list);
      const conn = el("div", "quick-send-connection");
      const addField = function (labelText, id, value, placeholder, full) {
        const label = el("label", full ? "full" : "", labelText);
        const input = el("input");
        input.type = "text";
        input.id = id;
        input.value = value || "";
        if (placeholder) input.placeholder = placeholder;
        input.addEventListener("input", function () {
          if (id === "quick-send-local-domain") state.localDomain = input.value;
          if (id === "quick-send-local-peer") state.localPeer = input.value;
          if (id === "quick-send-addr") state.addr = input.value;
          const nextButton = document.getElementById("quick-send-next-preview");
          if (nextButton) nextButton.disabled = !quickSendNextValid();
        });
        label.append(input);
        conn.append(label);
      };
      addField("本机域 ID（运行时提供或手动填写）", "quick-send-local-domain", state.localDomain, "32位十六进制");
      addField("本机 Peer ID", "quick-send-local-peer", state.localPeer, "32位十六进制");
      addField("对端接力地址 host:port", "quick-send-addr", state.addr, "127.0.0.1:49311", true);
      wrapper.append(conn);
      wrapper.append(el("p", "meta", "连接参数需与对端运行时一致；不会自动信任目标，确认前会重新核对绑定是否仍有效。"));
      const actions = el("div", "quick-send-actions");
      const back = el("button", "dialog-ghost", "返回编辑");
      back.type = "button";
      back.id = "quick-send-back-edit";
      back.addEventListener("click", function () { state.step = "edit"; state.error = ""; renderQuickSend(); quickSendFocus("quick-send-text"); });
      const next = el("button", "dialog-primary", "下一步：预览投送");
      next.type = "button";
      next.id = "quick-send-next-preview";
      next.disabled = !quickSendNextValid();
      next.addEventListener("click", function () {
        if (!quickSendNextValid()) return;
        state.step = "preview";
        state.error = "";
        renderQuickSend();
      });
      actions.append(back, next);
      wrapper.append(actions);
      return;
    }
    if (step === "preview") {
      const target = state.devices.find(function (d) { return d && d.endpoint_id === state.target; }) || null;
      const kind = quickSendClassify(state.text);
      const previewBox = el("div", "quick-send-preview-box");
      previewBox.id = "quick-send-preview";
      previewBox.append(el("div", "quick-send-summary", "目标：" + (target ? deviceRowTitle(target) + " · " + bindingStateLabel(target) + " · 端点 " + target.endpoint_id.slice(0, 8) : "未选择") + " · " + state.text.length + " 字符"));
      const kindNode = el("div", "quick-send-kind");
      kindNode.id = "quick-send-kind";
      kindNode.textContent = "类型：" + kind.label + " · " + relayClassLabel(state.text) + " · 请检查敏感内容和换行";
      previewBox.append(kindNode);
      if (kind.suspicious) previewBox.append(el("div", "quick-send-warning", "检测到疑似敏感信息或不可见字符，请返回修改或确认无误后再投送。"));
      previewBox.append(el("pre", "quick-send-preview", state.text));
      wrapper.append(previewBox);
      wrapper.append(el("p", "meta", "仅投送文本；不会执行命令、打开链接或自动写入对端剪贴板。"));
      const actions = el("div", "quick-send-actions");
      const back = el("button", "dialog-ghost", "选择目标");
      back.type = "button";
      back.id = "quick-send-back-target";
      back.addEventListener("click", function () { state.step = "target"; state.error = ""; renderQuickSend(); });
      const next = el("button", "dialog-primary", "下一步：确认投送");
      next.type = "button";
      next.id = "quick-send-next-confirm";
      next.addEventListener("click", function () { state.step = "confirm"; state.error = ""; renderQuickSend(); });
      actions.append(back, next);
      wrapper.append(actions);
      return;
    }
    if (step === "confirm") {
      const target = state.devices.find(function (d) { return d && d.endpoint_id === state.target; }) || null;
      const kind = quickSendClassify(state.text);
      wrapper.append(el("div", "quick-send-summary", "目标：" + (target ? deviceRowTitle(target) + " · " + bindingStateLabel(target) + " · 端点 " + target.endpoint_id.slice(0, 8) : "未选择") + " · 类型 " + kind.label + " · " + state.text.length + " 字符"));
      const pre = el("pre", "quick-send-preview", state.text);
      wrapper.append(pre);
      wrapper.append(el("p", "meta", "确认后将向该设备发送接力；对端收到后仍需自行核对并显式复制，不会自动执行命令或打开链接。"));
      const actions = el("div", "quick-send-actions");
      const backPreview = el("button", "dialog-ghost", "返回预览");
      backPreview.type = "button";
      backPreview.id = "quick-send-back-preview";
      backPreview.disabled = !!state.busy;
      backPreview.addEventListener("click", function () { state.step = "preview"; state.error = ""; renderQuickSend(); });
      const backEdit = el("button", "dialog-ghost", "返回编辑");
      backEdit.type = "button";
      backEdit.id = "quick-send-back-edit";
      backEdit.disabled = !!state.busy;
      backEdit.addEventListener("click", function () { state.step = "edit"; state.error = ""; renderQuickSend(); quickSendFocus("quick-send-text"); });
      const confirm = el("button", "dialog-primary", state.busy ? "发送中…" : "确认发送");
      confirm.type = "button";
      confirm.id = "quick-send-confirm";
      confirm.disabled = !!state.busy;
      confirm.addEventListener("click", function () { confirmQuickSend(); });
      actions.append(backPreview, backEdit, confirm);
      wrapper.append(actions);
      const status = el("div", "quick-send-status", state.status || "");
      status.id = "quick-send-status";
      status.setAttribute("role", "status");
      wrapper.append(status);
      return;
    }
    if (step === "result") {
      const target = state.devices.find(function (d) { return d && d.endpoint_id === state.target; }) || null;
      const result = state.result || {};
      const resultBox = el("div", "quick-send-result");
      const icon = el("span", "quick-send-result-icon");
      icon.append(svgIcon("CircleCheck", 22));
      const copy = el("div", "a");
      copy.append(el("strong", "", relayStateLabel(result.state || "delivered")), el("span", "sub", "对端仍需自行核对后复制；不会自动执行命令或打开链接"));
      resultBox.append(icon, copy);
      wrapper.append(resultBox);
      wrapper.append(el("div", "quick-send-summary", "目标：" + (target ? deviceRowTitle(target) + " · 端点 " + target.endpoint_id.slice(0, 8) : "已发送") + " · " + state.text.length + " 字符 · 接力 ID " + String(result.message_id || "待核实").slice(0, 8)));
      const actions = el("div", "quick-send-actions");
      const records = el("button", "dialog-ghost", "查看接力记录");
      records.type = "button";
      records.id = "quick-send-view-records";
      records.addEventListener("click", function () { closeDialog(false); showDevices("devices"); deviceTab("records"); });
      const done = el("button", "dialog-primary", "完成");
      done.type = "button";
      done.id = "quick-send-done";
      done.addEventListener("click", function () { quickSendState = null; closeDialog(true); });
      actions.append(records, done);
      wrapper.append(actions);
      return;
    }
  }
  async function confirmQuickSend() {
    if (!quickSendState || quickSendState.busy) return;
    const state = quickSendState;
    if (!state.text.trim()) { state.step = "edit"; state.error = "请先填写投送内容"; renderQuickSend(); return; }
    state.busy = true;
    state.error = "";
    state.status = "核对目标绑定中…";
    renderQuickSend();
    try {
      const latest = await fetchDirectoryData();
      syncDevices(latest.devices);
      renderDirectoryOverview();
      state.devices = directoryDevices.slice();
      const target = state.devices.find(function (d) { return d && d.endpoint_id === state.target; });
      const active = target && target.state === "Active" && !target.expired;
      if (!active) {
        state.busy = false;
        state.status = "";
        state.error = "目标已失效或已撤销，未发送；请重新选择有效设备";
        renderQuickSend();
        return;
      }
      state.status = "发送中…";
      renderQuickSend();
      const kind = quickSendClassify(state.text);
      const response = await apiRequest("/api/v1/relay/send", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          operation_id: newOperationId(),
          local_domain: state.localDomain.trim(),
          local_peer: state.localPeer.trim(),
          addr: state.addr.trim(),
          target_domain: target.domain_id,
          target_peer: target.peer_id,
          target_endpoint: target.endpoint_id,
          delivery: 3,
          relay_kind: kind.kind,
          text: state.text,
        }),
      });
      const data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      state.busy = false;
      state.status = "";
      state.error = "";
      state.result = data && data.record ? data.record : { state: "delivered" };
      state.step = "result";
      quickSendDraftText = "";
      await loadRelay();
      await fetchDirectoryData().then(function (latestData) { syncDevices(latestData.devices); renderDirectoryOverview(); }).catch(function () {});
      renderQuickSend();
    } catch (error) {
      state.busy = false;
      state.status = "";
      state.error = "发送失败：" + (error && error.message ? error.message : "未知错误") + "；内容已保留，可重试";
      renderQuickSend();
    }
  }
  // —— 接力接收（核对 → 显式复制 / 忽略） ——
  var relayReceiveState = null;
  function openRelayReceiveDialog(record, opener) {
    relayReceiveState = { record: record, error: "", status: "", busy: false };
    openDialog({
      title: "接力详情",
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) { renderRelayReceive(body); },
    });
  }
  function renderRelayReceive(bodyTarget) {
    if (!relayReceiveState) return;
    const body = bodyTarget || dialogBodyEl;
    if (!body) return;
    body.replaceChildren();
    const state = relayReceiveState;
    const record = state.record || {};
    const wrap = el("div", "quick-send-dialog-state relay-receive-dialog");
    wrap.setAttribute("data-message-id", record.message_id || "");
    const meta = el("div", "relay-receive-meta");
    meta.textContent = (record.direction === "incoming" ? "来自对端" : "发往对端") + " · " + relayKindLabel(record.relay_kind) + " · " + relayClassLabel(record.text) + " · " + String(record.text || "").length + " 字符 · " + relayStateLabel(record.state);
    wrap.append(meta);
    const pre = el("pre", "relay-receive-text", String(record.text || ""));
    pre.id = "relay-receive-text";
    wrap.append(pre);
    wrap.append(el("p", "meta", "请核对内容；仅在点击复制后写入本机剪贴板，不会执行命令、不会自动打开链接。"));
    const pending = record.state === "pending_confirmation" && record.requires_explicit_action !== false && !record.expired;
    const status = el("div", state.error ? "relay-receive-error" : "relay-receive-status", state.error || state.status || (pending ? "待核对：请选择复制或忽略" : ""));
    status.id = "relay-receive-status";
    status.setAttribute("role", "status");
    wrap.append(status);
    const actions = el("div", "relay-receive-actions");
    if (pending) {
      const copy = el("button", "dialog-primary", state.busy ? "处理中…" : "复制到本机剪贴板");
      copy.type = "button";
      copy.id = "relay-receive-copy";
      copy.disabled = !!state.busy;
      copy.addEventListener("click", function () { relayReceiveCopy(); });
      const ignore = el("button", "dialog-ghost", "忽略");
      ignore.type = "button";
      ignore.id = "relay-receive-ignore";
      ignore.disabled = !!state.busy;
      ignore.addEventListener("click", function () { relayReceiveIgnore(); });
      actions.append(copy, ignore);
    } else {
      const close = el("button", "dialog-ghost", "关闭");
      close.type = "button";
      close.addEventListener("click", function () { closeDialog(true); });
      actions.append(close);
    }
    wrap.append(actions);
    body.append(wrap);
  }
  async function relayReceiveCopy() {
    if (!relayReceiveState || relayReceiveState.busy) return;
    const state = relayReceiveState;
    state.busy = true;
    state.error = "";
    state.status = "核对最新记录并复制中…";
    renderRelayReceive();
    try {
      const current = await fetchCurrentRelayRecord(state.record.message_id);
      if (!current || current.expired || current.state !== "pending_confirmation" || !current.requires_explicit_action) {
        state.busy = false;
        state.status = "";
        state.error = current && current.expired ? "接力已过期：未写入剪贴板，也未标记为已复制" : "接力当前不可确认复制：未写入剪贴板";
        await loadRelay();
        if (relayReceiveState === state) renderRelayReceive();
        return;
      }
      await writeClipboardText(current.text || state.record.text);
      const response = await apiRequest("/api/v1/relay/" + encodeURIComponent(state.record.message_id) + "/copy", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: "{}",
      });
      const data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      state.busy = false;
      state.error = "";
      state.record = Object.assign({}, state.record, { state: data && data.state ? data.state : "copied", requires_explicit_action: false });
      state.status = "已确认复制：" + (data && data.state ? data.state : "copied");
      await loadRelay();
      if (relayReceiveState === state) renderRelayReceive();
    } catch (error) {
      state.busy = false;
      state.status = "";
      if (error && error.message === "CLIPBOARD_UNAVAILABLE") state.error = "剪贴板不可用：未写入，也未标记为已复制";
      else if (error && error.message === "CLIPBOARD_WRITE_FAILED") state.error = "剪贴板写入失败：未标记为已复制";
      else state.error = "接力操作失败：" + (error && error.message ? error.message : "未知错误");
      renderRelayReceive();
    }
  }
  async function relayReceiveIgnore() {
    if (!relayReceiveState || relayReceiveState.busy) return;
    const state = relayReceiveState;
    state.busy = true;
    state.error = "";
    state.status = "忽略中…";
    renderRelayReceive();
    try {
      const response = await apiRequest("/api/v1/relay/" + encodeURIComponent(state.record.message_id) + "/ignore", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: "{}",
      });
      const data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      state.busy = false;
      state.error = "";
      state.record = Object.assign({}, state.record, { state: data && data.state ? data.state : "ignored", requires_explicit_action: false });
      state.status = "已忽略：" + (data && data.state ? data.state : "ignored");
      await loadRelay();
      if (relayReceiveState === state) renderRelayReceive();
    } catch (error) {
      state.busy = false;
      state.status = "";
      state.error = "忽略失败：" + (error && error.message ? error.message : "未知错误");
      renderRelayReceive();
    }
  }
  initDirectoryCategories();
  initDevicesWorkspace();
  deviceTab("devices");
  renderDirectoryOverview();
  drawThread();

