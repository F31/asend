  function normalizeInboxCounts(counts) {
    return {
      conversations: Number.isFinite(Number(counts && counts.conversations)) ? Number(counts.conversations) : 0,
      total_messages: Number.isFinite(Number(counts && counts.total_messages)) ? Number(counts.total_messages) : 0,
      unread_messages: Number.isFinite(Number(counts && counts.unread_messages)) ? Number(counts.unread_messages) : 0,
    };
  }
  function validInboxCursor(cursor) {
    if (!cursor || typeof cursor !== "object") return false;
    const beforeMs = Number(cursor.before_ms);
    if (!Number.isFinite(beforeMs) || beforeMs < 0 || !Number.isInteger(beforeMs)) return false;
    return typeof cursor.before_id === "string" && /^[0-9a-f]{32}$/i.test(cursor.before_id);
  }
  function threadFromIncoming(incoming) {
    const id = incoming && incoming.conversation_id;
    let existing = threadCache.get(id) || (active && active.conversation_id === id ? active : null);
    if (existing) {
      const preserved = { messages: existing.messages, detail: existing.detail, has_more: existing.has_more, next: existing.next };
      Object.keys(incoming).forEach(function (key) { existing[key] = incoming[key]; });
      if (preserved.messages !== undefined) existing.messages = preserved.messages;
      if (preserved.detail !== undefined) existing.detail = preserved.detail;
      if (preserved.has_more !== undefined) existing.has_more = preserved.has_more;
      if (preserved.next !== undefined) existing.next = preserved.next;
      threadCache.set(id, existing);
      return existing;
    }
    const created = Object.assign({}, incoming);
    threadCache.set(id, created);
    return created;
  }
  function applyInboxFirstPage(state, data) {
    const list = [];
    const seen = new Set();
    (Array.isArray(data.conversations) ? data.conversations : []).forEach(function (item) {
      if (!item || !item.conversation_id || seen.has(item.conversation_id)) return;
      seen.add(item.conversation_id);
      list.push(threadFromIncoming(item));
    });
    state.threads = list;
    state.loaded = true;
    state.pages = 1;
    state.totals = normalizeInboxCounts(data.counts);
    const cursor = validInboxCursor(data.next_cursor) ? { before_ms: Number(data.next_cursor.before_ms), before_id: data.next_cursor.before_id } : null;
    state.nextCursor = cursor;
    state.hasMore = data.has_more === true && !!cursor;
    state.loadMoreError = "";
  }
  function appendInboxPage(state, data) {
    const seen = new Set(state.threads.map(function (item) { return item.conversation_id; }));
    (Array.isArray(data.conversations) ? data.conversations : []).forEach(function (item) {
      if (!item || !item.conversation_id || seen.has(item.conversation_id)) return;
      seen.add(item.conversation_id);
      state.threads.push(threadFromIncoming(item));
    });
    state.pages = (state.pages || 1) + 1;
    const cursor = validInboxCursor(data.next_cursor) ? { before_ms: Number(data.next_cursor.before_ms), before_id: data.next_cursor.before_id } : null;
    state.nextCursor = cursor;
    state.hasMore = data.has_more === true && !!cursor;
    if (data.counts) state.totals = normalizeInboxCounts(data.counts);
    state.loaded = true;
  }
  function updateInboxListControls() {
    const state = inboxStates[inboxFilter];
    if (!state) return;
    const totals = state.totals || { conversations: 0, total_messages: 0, unread_messages: 0 };
    const unreadTab = ui("inbox-unread");
    if (unreadTab) unreadTab.textContent = "未读 " + (totals.unread_messages || 0);
    if (inboxLoadMoreButton) {
      const show = !!(state.hasMore && state.nextCursor) || !!state.loadMoreError;
      inboxLoadMoreButton.hidden = !show;
      inboxLoadMoreButton.disabled = !!state.loadingMore || !!state.loadingFirst;
      inboxLoadMoreButton.textContent = state.loadingMore ? "加载更多中…" : (state.loadMoreError ? "重试加载更多" : "加载更多");
    }
    if (inboxLoadMoreStatus) {
      if (state.loadingMore) {
        inboxLoadMoreStatus.className = "";
        inboxLoadMoreStatus.textContent = "加载更多中…";
      } else if (state.loadMoreError) {
        inboxLoadMoreStatus.className = "error";
        inboxLoadMoreStatus.textContent = "加载更多失败：" + state.loadMoreError + "；已保留当前列表，可重试";
      } else {
        inboxLoadMoreStatus.className = "";
        inboxLoadMoreStatus.textContent = "";
      }
    }
    if (inboxSearchScope) {
      const query = quickFilter.value.trim();
      if (!query) {
        inboxSearchScope.hidden = true;
        inboxSearchScope.textContent = "";
      } else {
        const loaded = threads.length;
        const total = Number.isFinite(Number(totals.conversations)) ? Number(totals.conversations) : loaded;
        const hasMore = state.hasMore || loaded < total;
        inboxSearchScope.hidden = false;
        inboxSearchScope.textContent = "搜索范围：" + (hasMore ? "仅覆盖已加载的 " + loaded + " / " + total + " 个会话" : "覆盖全部 " + loaded + " 个会话");
      }
    }
  }
  function refreshInboxView() {
    applyQuickFilter();
    updateInboxListControls();
  }
  function applyInboxDrafts(data) {
    inboxDraftsEl.replaceChildren();
    const serverDrafts = Array.isArray(data.drafts) ? data.drafts : [];
    const serverDraftKeys = new Set(serverDrafts.map(draft => draft.conversation_id));
    serverDrafts.forEach(function (draft) {
      if (!draftDirty.has(draft.conversation_id)) drafts.set(draft.conversation_id, draft.text);
    });
    Array.from(drafts.keys()).forEach(function (key) {
      if (!serverDraftKeys.has(key) && !draftDirty.has(key) && key !== (active && active.conversation_id)) drafts.delete(key);
    });
    if (active && !draftDirty.has(active.conversation_id) && !editor.value) editor.value = drafts.get(active.conversation_id) || "";
    if (!serverDrafts.length) {
      inboxDraftsEl.append(el("div", "empty", "暂无草稿"));
    }
    serverDrafts.forEach(function (draft) {
      var card = el("div", "notice-card");
      card.append(el("strong", "", "草稿 " + draft.draft_id));
      card.append(el("p", "", draft.text));
      card.append(el("div", "meta", "会话 " + draft.conversation_id.slice(0, 10)));
      inboxDraftsEl.append(card);
    });
  }
  function renderInboxUi(state, data, includeDrafts) {
    threads = state.threads;
    inboxUnreadCount = state.totals ? state.totals.unread_messages : 0;
    inboxStatus.className = "";
    inboxStatus.textContent = "会话 " + state.totals.conversations + " · 未读消息 " + state.totals.unread_messages;
    if (includeDrafts) applyInboxDrafts(data);
    const current = threads.find(function (c) { return c.conversation_id === threadKey(); });
    if (current) {
      active = current;
      syncDevices(devices);
    } else if (!active && threads.length && !editor.value && inboxFilter === "all" && includeDrafts) {
      selectThread(threads[0]);
      ui("app").setAttribute("data-chat", "list");
    }
    refreshInboxView();
    renderDirectoryOverview();
    renderNotificationEvents();
  }
  async function selectInboxFilter(key) {
    if (!inboxStates[key]) return;
    const same = inboxFilter === key;
    inboxFilter = key;
    ["all", "unread", "devices"].forEach(function (k) {
      const button = ui("inbox-" + k);
      if (!button) return;
      button.className = k === key ? "active" : "";
      if (typeof button.setAttribute === "function") button.setAttribute("aria-pressed", String(k === key));
    });
    const state = inboxStates[key];
    threads = state.threads;
    if (state.totals) {
      inboxUnreadCount = state.totals.unread_messages || 0;
      inboxStatus.className = "";
      inboxStatus.textContent = "会话 " + state.totals.conversations + " · 未读消息 " + state.totals.unread_messages;
    } else {
      inboxUnreadCount = 0;
      inboxStatus.className = "";
      inboxStatus.textContent = "读取中…";
    }
    refreshInboxView();
    if (same || !state.loaded || !state.threads.length) await loadInbox();
  }

  async function assistantPost(path, body, label) {
    assistantStatus.className = "";
    assistantStatus.textContent = label + "中…";
    try {
      var response = await apiRequest(path, {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      await loadAssistant();
      return data;
    } catch (error) {
      assistantStatus.className = "error";
      assistantStatus.textContent = label + "失败：" + (error && error.message ? error.message : "未知错误");
      if (error && error.message === "SOURCE_CHANGED") {
        await loadAssistant();
        assistantStatus.className = "error";
        assistantStatus.textContent = label + "失败：SOURCE_CHANGED";
      }
      return null;
    }
  }

  async function generateAssistant() {
    var sources = document.getElementById("assistant-sources").value.split(",").map(function (item) {
      return item.trim();
    }).filter(function (item) { return item; });
    await assistantPost("/api/v1/assistant/drafts", {
      operation_id: newOperationId(),
      draft_id: document.getElementById("assistant-draft-id").value.trim(),
      kind: document.getElementById("assistant-kind").value,
      audience: document.getElementById("assistant-audience").value.trim(),
      source_notice_ids: sources,
    }, "生成草稿");
  }
  async function confirmAssistant(draftId) {
    await assistantPost("/api/v1/assistant/drafts/" + encodeURIComponent(draftId) + "/confirm", {
      operation_id: newOperationId(),
      confirmed: true,
    }, "确认草稿");
  }
  async function publishAssistant(draftId) {
    await assistantPost("/api/v1/assistant/drafts/" + encodeURIComponent(draftId) + "/publish-notice", {
      operation_id: newOperationId(),
      notice_id: document.getElementById("assistant-notice-id").value.trim(),
      base_version: Number(document.getElementById("assistant-base-version").value),
    }, "转公告");
  }
  async function discardAssistant(draftId) {
    await assistantPost("/api/v1/assistant/drafts/" + encodeURIComponent(draftId) + "/discard", {
      operation_id: newOperationId(),
    }, "清理草稿");
  }
  document.getElementById("assistant-generate").addEventListener("click", generateAssistant);


  function memberField(id) {
    return document.getElementById(id);
  }

  function fillMember(conversation, member, version) {
    memberField("member-conversation").value = conversation;
    memberField("member-domain").value = member.domain_id;
    memberField("member-peer").value = member.peer_id;
    memberField("member-base-version").value = version;
    memberField("member-permission").value = member.rule.permission || "inherit";
    memberField("member-scope").value = member.rule.scope || "all";
    memberField("member-expires").value = member.rule.expires_at_ms || "";
  }


  function runtimeField(id) {
    return document.getElementById(id);
  }



  function connectField(id) { return document.getElementById(id); }

  async function connectStart() {
    var mode = connectField("connect-mode").value;
    var address = connectField("connect-addr").value.trim();
    var body = {
      mode: mode,
      domain: connectField("connect-local-domain").value.trim(),
      peer: connectField("connect-local-peer").value.trim(),
    };
    if (mode === "listen") body.listen = address; else body.addr = address;
    connectSessionStatus.className = "";
    connectSessionStatus.textContent = "建立配对会话中…";
    try {
      var response = await apiRequest("/api/v1/connect/session/start", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      connectSessionId = data.session_id;
      connectSessionData = data;
      connectResult.replaceChildren();
      var card = el("div", "notice-card");
      card.append(el("strong", "", "配对会话 " + data.session_id.slice(0, 10)));
      card.append(el("div", "meta", "核对码（两边应一致）：" + data.verification_code));
      card.append(el("div", "meta", "本机码：" + data.local_code));
      card.append(el("div", "meta", "对端码：" + data.remote_code_preview));
      card.append(el("div", "meta", "状态：请核对两边 6 位核对码一致后点击确认 · 未自动绑定"));
      connectResult.append(card);
      connectSessionStatus.textContent = "等待核对 6 位核对码";
    } catch (error) {
      connectSessionStatus.className = "error";
      connectSessionStatus.textContent = "建立配对失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  async function connectSessionAction(action, body, label) {
    if (!connectSessionId) {
      connectSessionStatus.className = "error";
      connectSessionStatus.textContent = "没有活动配对会话";
      return;
    }
    connectSessionStatus.className = "";
    connectSessionStatus.textContent = label + "中…";
    try {
      var response = await apiRequest("/api/v1/connect/session/" + encodeURIComponent(connectSessionId) + "/" + action, {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      connectSessionStatus.textContent = label + "完成：" + data.state;
      connectSessionId = "";
      connectSessionData = null;
      connectResult.replaceChildren();
    } catch (error) {
      connectSessionStatus.className = "error";
      connectSessionStatus.textContent = label + "失败：" + (error && error.message ? error.message : "未知错误");
    }
  }
  document.getElementById("connect-start").addEventListener("click", connectStart);
  document.getElementById("connect-confirm").addEventListener("click", function () {
    var typed = connectField("connect-remote-code").value.trim();
    var remoteCode = typed || (connectSessionData && connectSessionData.remote_code_preview) || "";
    connectSessionAction("confirm", { remote_code: remoteCode }, "确认配对");
  });
  document.getElementById("connect-cancel").addEventListener("click", function () {
    connectSessionAction("cancel", {}, "取消配对");
  });




  async function loadRelaySettings() {
    try {
      var response = await apiRequest("/api/v1/relay/settings", {
        cache: "no-store",
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      relaySettingsRevision = data.revision;
      document.getElementById("relay-mode").value = data.settings.mode;
      document.getElementById("relay-authorized").value = data.settings.authorized_endpoints.join(",");
      document.getElementById("relay-expires").value = data.settings.expires_at_ms === null ? "" : data.settings.expires_at_ms;
      relaySettingsStatus.className = "";
      relaySettingsStatus.textContent = "修订 " + data.revision + " · 生效模式 " + data.effective_mode + " · 不监听剪贴板";
    } catch (error) {
      relaySettingsStatus.className = "error";
      relaySettingsStatus.textContent = "同步设置读取失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  async function saveRelaySettings() {
    var expiresRaw = document.getElementById("relay-expires").value.trim();
    var endpoints = document.getElementById("relay-authorized").value.split(",").map(function (item) { return item.trim(); }).filter(function (item) { return item; });
    relaySettingsStatus.className = "";
    relaySettingsStatus.textContent = "保存中…";
    try {
      var response = await apiRequest("/api/v1/relay/settings", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          base_revision: relaySettingsRevision,
          mode: document.getElementById("relay-mode").value,
          authorized_endpoints: endpoints,
          expires_at_ms: expiresRaw === "" ? null : Number(expiresRaw),
        }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      relaySettingsRevision = data.revision;
      await loadRelaySettings();
      relaySettingsStatus.textContent = "已保存修订 " + data.revision + " · 生效模式 " + data.effective_mode;
    } catch (error) {
      relaySettingsStatus.className = "error";
      relaySettingsStatus.textContent = "保存失败：" + (error && error.message ? error.message : "未知错误");
      if (error && error.message === "VERSION_CONFLICT") await loadRelaySettings();
    }
  }

  async function clearRelay() {
    relaySettingsStatus.className = "";
    relaySettingsStatus.textContent = "清空中…";
    try {
      var response = await apiRequest("/api/v1/relay/clear", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: "{}",
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      await loadRelay();
      relaySettingsStatus.textContent = "已清空本地记录 " + data.cleared + " 条；不撤销对端";
    } catch (error) {
      relaySettingsStatus.className = "error";
      relaySettingsStatus.textContent = "清空失败：" + (error && error.message ? error.message : "未知错误");
    }
  }
  document.getElementById("relay-settings-save").addEventListener("click", saveRelaySettings);
  document.getElementById("relay-clear").addEventListener("click", clearRelay);

  async function loadRelay() {
    relayList.replaceChildren();
    latestRelayCopy = null;
    try {
      var response = await apiRequest("/api/v1/relay", {
        cache: "no-store",
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      relayPendingCount = data.counts.incoming_pending || 0;
      relayRecordsCache = Array.isArray(data.records) ? data.records.slice() : [];
      renderDevicesRelayViews();
      renderNotificationEvents();
      if (!data.records.length) relayList.append(el("div", "empty", "暂无接力记录"));
      data.records.forEach(function (record) {
        var card = el("div", "notice-card");
        var top = el("div", "top");
        top.append(el("strong", "", (record.direction === "incoming" ? "来自对端" : "发往对端") + " · " + record.relay_kind));
        top.append(el("span", "state", record.state));
        card.append(top);
        card.append(el("p", "", record.text));
        card.append(el("div", "meta", "需显式处理：" + (record.requires_explicit_action ? "是" : "否") + " · 不自动执行/打开" + (record.failed_reason ? " · 失败原因 " + record.failed_reason : "") + (record.expired ? " · 已过期" : "")));
        if (record.requires_explicit_action) {
          var copyButton = el("button", "", "复制到剪贴板");
          copyButton.type = "button";
          copyButton.addEventListener("click", function () { relayAction(record, "copy"); });
          card.append(copyButton);
          if (latestRelayCopy === null) latestRelayCopy = copyButton;
          var ignoreButton = el("button", "", "忽略");
          ignoreButton.type = "button";
          ignoreButton.addEventListener("click", function () { relayAction(record, "ignore"); });
          card.append(ignoreButton);
        }
        relayList.append(card);
      });
    } catch (error) {
      relayStatus.className = "error";
      relayStatus.textContent = "接力读取失败：" + (error && error.message ? error.message : "未知错误");
    }
  }


  function focusLatestRelay() {
    openOptions("relay-tools");
    relayStatus.className = "";
    relayStatus.textContent = "定位最新待确认接力…";
    return loadRelay().then(function () {
      if (latestRelayCopy) {
        latestRelayCopy.focus();
        relayStatus.textContent = "已定位最新待确认接力：请核对后点击复制，不自动写入剪贴板/执行/打开";
        return true;
      }
      relayStatus.textContent = "暂无待确认接力";
      return false;
    });
  }

  function copyTextFallback(text) {
    return new Promise(function (resolve, reject) {
      if (typeof document.execCommand !== "function" || typeof document.createElement !== "function" || !document.body || typeof document.body.appendChild !== "function") {
        reject(new Error("CLIPBOARD_UNAVAILABLE"));
        return;
      }
      var area = document.createElement("textarea");
      var previous = document.activeElement;
      area.value = text;
      if (typeof area.setAttribute === "function") area.setAttribute("readonly", "");
      if (area.style) {
        area.style.position = "fixed";
        area.style.opacity = "0";
      }
      document.body.appendChild(area);
      if (typeof area.select === "function") area.select();
      var copied = false;
      try {
        copied = document.execCommand("copy") === true;
      } catch (_) {
        copied = false;
      }
      if (typeof area.remove === "function") area.remove();
      else if (typeof document.body.removeChild === "function") document.body.removeChild(area);
      if (previous && typeof previous.focus === "function") previous.focus();
      if (copied) resolve();
      else reject(new Error("CLIPBOARD_WRITE_FAILED"));
    });
  }

  async function writeClipboardText(text) {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      try {
        await navigator.clipboard.writeText(text);
        return;
      } catch (_) {
        throw new Error("CLIPBOARD_WRITE_FAILED");
      }
    }
    return copyTextFallback(text);
  }

  async function fetchCurrentRelayRecord(messageId) {
    var response = await apiRequest("/api/v1/relay", { cache: "no-store" });
    if (!response.ok) throw new Error("RELAY_REFRESH_FAILED");
    var data = await response.json().catch(function () { return null; });
    if (!data || !Array.isArray(data.records)) throw new Error("RELAY_REFRESH_FAILED");
    return data.records.find(function (item) { return item && item.message_id === messageId; }) || null;
  }

  async function relayAction(record, action) {
    relayStatus.className = "";
    relayStatus.textContent = (action === "copy" ? "确认复制" : "忽略") + "中…";
    try {
      if (action === "copy") {
        var current = await fetchCurrentRelayRecord(record.message_id);
        if (!current || current.expired || current.state !== "pending_confirmation" || !current.requires_explicit_action) {
          relayStatus.className = "error";
          relayStatus.textContent = current && current.expired
            ? "接力已过期：未写入剪贴板，也未标记为已复制"
            : "接力当前不可确认复制：未写入剪贴板";
          await loadRelay();
          return;
        }
        await writeClipboardText(current.text || record.text);
      }
      var response = await apiRequest("/api/v1/relay/" + encodeURIComponent(record.message_id) + "/" + action, {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: "{}",
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      relayStatus.textContent = "已" + (action === "copy" ? "确认复制" : "忽略") + "：" + data.state;
      await loadRelay();
    } catch (error) {
      relayStatus.className = "error";
      if (error && error.message === "CLIPBOARD_UNAVAILABLE") {
        relayStatus.textContent = "剪贴板不可用：未写入，也未标记为已复制";
      } else if (error && error.message === "CLIPBOARD_WRITE_FAILED") {
        relayStatus.textContent = "剪贴板写入失败：未标记为已复制";
      } else {
        relayStatus.textContent = "接力操作失败：" + (error && error.message ? error.message : "未知错误");
      }
    }
  }

  async function sendRelay() {
    if (!ready()) { relayStatus.textContent = sendStatus.textContent; return; }
    if (!window.confirm("确认接力至端点 " + ui("send-target-endpoint").value + "？共 " + editor.value.length + " 个字符")) return;
    relayStatus.className = "";
    relayStatus.textContent = "发送设备接力中…";
    try {
      var response = await apiRequest("/api/v1/relay/send", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          operation_id: newOperationId(),
          local_domain: document.getElementById("send-local-domain").value.trim(),
          local_peer: document.getElementById("send-local-peer").value.trim(),
          conversation_id: active ? active.conversation_id : "",
          addr: document.getElementById("send-addr").value.trim(),
          target_domain: document.getElementById("send-target-domain").value.trim(),
          target_peer: document.getElementById("send-target-peer").value.trim(),
          target_endpoint: document.getElementById("send-target-endpoint").value.trim(),
          delivery: Number(document.getElementById("send-delivery").value),
          relay_kind: document.getElementById("relay-kind").value,
          text: document.getElementById("send-text").value,
        }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      relayStatus.textContent = "已发送：" + data.record.state + " · 不自动执行/打开";
      await loadRelay();
    } catch (error) {
      relayStatus.className = "error";
      relayStatus.textContent = "发送接力失败：" + (error && error.message ? error.message : "未知错误");
    }
  }
  document.getElementById("relay-send").addEventListener("click", sendRelay);


  function parseGroupMembers() {
    var raw = document.getElementById("group-members").value.trim();
    if (!raw) {
      return [{
        domain: document.getElementById("send-target-domain").value.trim(),
        peer: document.getElementById("send-target-peer").value.trim(),
        endpoint: document.getElementById("send-target-endpoint").value.trim(),
        addr: document.getElementById("send-addr").value.trim(),
        key: document.getElementById("group-member-key").value.trim(),
      }];
    }
    return raw.split(/\n/).map(function (line) { return line.trim(); }).filter(function (line) { return line; }).map(function (line) {
      var parts = line.split(/[\s,]+/).filter(function (part) { return part; });
      if (parts.length !== 5) throw new Error("INVALID_GROUP_MEMBER_LINE");
      return { domain: parts[0], peer: parts[1], endpoint: parts[2], addr: parts[3], key: parts[4] };
    });
  }

  async function sendGroup() {
    groupStatus.className = "";
    groupStatus.textContent = "群发中…";
    try {
      var members = parseGroupMembers();
      var response = await apiRequest("/api/v1/group/send", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          operation_id: newOperationId(),
          local_domain: document.getElementById("send-local-domain").value.trim(),
          local_peer: document.getElementById("send-local-peer").value.trim(),
          conversation_id: document.getElementById("group-conversation-id").value.trim(),
          members: members,
          text: document.getElementById("send-text").value,
        }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      groupStatus.textContent = "群发结果：已投递 " + data.delivered + " · 离线 " + data.offline + " · 失败 " + data.failed;
    } catch (error) {
      groupStatus.className = "error";
      groupStatus.textContent = "群发失败：" + (error && error.message ? error.message : "未知错误");
    }
  }
  document.getElementById("send-group-button").addEventListener("click", sendGroup);

  let sending = false;
  async function sendMessage() {
    if (sending || !ready()) return;
    const key = threadKey(), text = editor.value;
    sending = true;
    sendStatus.className = "";
    sendStatus.textContent = "发送中…";
    try {
      var response = await apiRequest("/api/v1/messages/send", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          operation_id: newOperationId(),
          local_domain: document.getElementById("send-local-domain").value.trim(),
          local_peer: document.getElementById("send-local-peer").value.trim(),
          conversation_id: active ? active.conversation_id : "",
          addr: document.getElementById("send-addr").value.trim(),
          target_domain: document.getElementById("send-target-domain").value.trim(),
          target_peer: document.getElementById("send-target-peer").value.trim(),
          target_endpoint: document.getElementById("send-target-endpoint").value.trim(),
          delivery: Number(document.getElementById("send-delivery").value),
          text: document.getElementById("send-text").value,
        }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      if (drafts.get(key) === text) {
        drafts.delete(key);
        draftDirty.delete(key);
      }
      await flushDraft(key);
      if (key !== threadKey()) return;
      sendStatus.textContent = "状态 " + data.state + " · 结果 " + (data.result === null ? "无回执" : data.result) + " · 消息 " + data.message_id.slice(0, 12);
      if (editor.value === text) editor.value = "";
      await loadInbox();
      const sent = threads.find(c=>c.conversation_id === data.conversation_id);
      if (key === threadKey() && !editor.value && sent && endpoints(sent).length === 1 &&
          endpoints(sent)[0].endpoint_id === data.endpoint_id) {
        active = sent;
        drawThread({ scrollToBottom: true });
        applyQuickFilter();
      }
    } catch (error) {
      if (key !== threadKey()) return;
      sendStatus.className = "error";
      sendStatus.textContent = "发送失败：" + (error && error.message ? error.message : "未知错误");
    } finally { sending = false; }
  }
  if (loadOlderButton) loadOlderButton.addEventListener("click", loadOlderMessages);
  document.getElementById("send-button").addEventListener("click", sendMessage);
  document.getElementById("send-text").addEventListener("input", function () {
    if (active) rememberDraft(active.conversation_id, document.getElementById("send-text").value);
  });
  document.getElementById("send-text").addEventListener("keydown", function (event) {
    if (!event.isComposing && event.key === "Enter" && !event.shiftKey && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      sendMessage();
    }
  });

  async function connectPost(path, body, label) {
    connectStatus.className = "";
    connectStatus.textContent = label + "中…";
    connectResult.replaceChildren();
    try {
      var response = await apiRequest(path, {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      var card = el("div", "notice-card");
      card.append(el("strong", "", label + "通过"));
      card.append(el("div", "meta", "配对码 " + data.code));
      card.append(el("div", "meta", "域 " + data.domain_id + " · Peer " + data.peer_id));
      card.append(el("div", "meta", "端点 " + data.endpoint_id));
      card.append(el("div", "meta", "仅预览 · 未建立网络会话/未自动确认"));
      connectResult.append(card);
      connectStatus.textContent = label + "完成";
    } catch (error) {
      connectStatus.className = "error";
      connectStatus.textContent = label + "失败：" + (error && error.message ? error.message : "未知错误");
    }
  }
  document.getElementById("connect-preview").addEventListener("click", function () {
    connectPost("/api/v1/connect/preview", { code: document.getElementById("connect-code").value.trim() }, "配对码预览");
  });
  document.getElementById("connect-invite").addEventListener("click", function () {
    connectPost("/api/v1/connect/invite", {
      domain: document.getElementById("connect-domain").value.trim(),
      peer: document.getElementById("connect-peer").value.trim(),
    }, "邀请码生成");
  });

  async function loadRuntime() {
    runtimeInfoEl.replaceChildren();
    try {
      var response = await apiRequest("/api/v1/runtime", {
        cache: "no-store",
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      var card = el("div", "notice-card");
      var top = el("div", "top");
      top.append(el("strong", "", "运行状态"));
      top.append(el("span", "state", data.state));
      card.append(top);
      card.append(el("div", "meta", "监听 " + (data.listen_addr || "未启动") + " · 端点 " + (data.endpoint_id || "未知")));
      card.append(el("div", "meta", "身份文件 " + (data.identity_present ? "存在" : "未生成") + " · 信任 " + data.bindings.trusted + " · 撤销 " + data.bindings.revoked));
      if (data.last_error) card.append(el("div", "meta", "最近错误：" + data.last_error));
      if (data.running && data.domain_id && data.peer_id) {
        ui("send-local-domain").value = data.domain_id;
        ui("send-local-peer").value = data.peer_id;
      }
      runtimeInfoEl.append(card);
      runtimeMessage.className = "";
      runtimeMessage.textContent = "运行时" + data.state;
    } catch (error) {
      runtimeMessage.className = "error";
      runtimeMessage.textContent = "运行时读取失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  async function runtimePost(action, body, label) {
    runtimeMessage.className = "";
    runtimeMessage.textContent = label + "中…";
    try {
      var response = await apiRequest("/api/v1/runtime/" + action, {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      await loadRuntime();
      return data;
    } catch (error) {
      runtimeMessage.className = "error";
      runtimeMessage.textContent = label + "失败：" + (error && error.message ? error.message : "未知错误");
      return null;
    }
  }

  runtimeField("runtime-start").addEventListener("click", async function () {
    var startBody = {
      listen: runtimeField("runtime-listen").value.trim(),
      domain: runtimeField("runtime-domain").value.trim(),
      peer: runtimeField("runtime-peer").value.trim(),
    };
    var discoverListen = runtimeField("runtime-discover").value.trim();
    if (discoverListen) startBody.discover_listen = discoverListen;
    await runtimePost("start", startBody, "启动运行时");
  });
  runtimeField("runtime-stop").addEventListener("click", async function () {
    await runtimePost("stop", {}, "停止运行时");
  });
  runtimeField("runtime-trust").addEventListener("click", async function () {
    await runtimePost("trust", {
      domain: runtimeField("runtime-trust-domain").value.trim(),
      peer: runtimeField("runtime-trust-peer").value.trim(),
      endpoint: runtimeField("runtime-trust-endpoint").value.trim(),
    }, "信任设备");
  });
  runtimeField("runtime-revoke").addEventListener("click", async function () {
    await runtimePost("revoke", {
      endpoint: runtimeField("runtime-revoke-endpoint").value.trim(),
    }, "撤销设备");
  });

  async function loadMembers() {
    membersEl.replaceChildren();
    try {
      var response = await apiRequest("/api/v1/members", {
        cache: "no-store",
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      if (!data.groups.length) {
        membersEl.append(el("div", "empty", "暂无群组"));
      }
      data.groups.forEach(function (group) {
        var card = el("div", "notice-card");
        var top = el("div", "top");
        top.append(el("strong", "", "群 " + group.conversation_id.slice(0, 10)));
        top.append(el("span", "state", "版本 " + group.version));
        card.append(top);
        group.members.forEach(function (member) {
          var meta = el("div", "meta", "成员 " + member.domain_id.slice(0, 8) + " / " + member.peer_id.slice(0, 8) + " · 生效 " + member.effective.effective + " (" + member.effective.reason + ") · 规则 " + member.rule.permission + "/" + member.rule.scope);
          card.append(meta);
          var choose = el("button", "", "选择设置");
          choose.type = "button";
          choose.addEventListener("click", function () {
            fillMember(group.conversation_id, member, group.version);
          });
          card.append(choose);
        });
        membersEl.append(card);
      });
      memberStatus.className = "";
      memberStatus.textContent = "群组 " + data.groups.length;
    } catch (error) {
      memberStatus.className = "error";
      memberStatus.textContent = "成员权限读取失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  async function saveMember() {
    var expiresRaw = memberField("member-expires").value.trim();
    var body = {
      operation_id: newOperationId(),
      conversation_id: memberField("member-conversation").value.trim(),
      member_domain: memberField("member-domain").value.trim(),
      member_peer: memberField("member-peer").value.trim(),
      base_version: Number(memberField("member-base-version").value),
      permission: memberField("member-permission").value,
      scope: memberField("member-scope").value,
      expires_at_ms: expiresRaw === "" ? null : Number(expiresRaw),
    };
    memberStatus.className = "";
    memberStatus.textContent = "保存中…";
    try {
      var response = await apiRequest("/api/v1/members", {
        method: "PUT",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      memberField("member-base-version").value = data.version;
      await loadMembers();
      memberStatus.textContent = "已保存权限，版本 " + data.version;
    } catch (error) {
      memberStatus.className = "error";
      memberStatus.textContent = "保存失败：" + (error && error.message ? error.message : "未知错误");
      if (error && error.message === "VERSION_CONFLICT") await loadMembers();
    }
  }
  memberField("member-save").addEventListener("click", saveMember);

  async function loadAssistant() {
    assistantEl.replaceChildren();
    try {
      var response = await apiRequest("/api/v1/assistant", {
        cache: "no-store",
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      if (!data.drafts.length) {
        assistantEl.append(el("div", "empty", "暂无助手草稿"));
      }
      data.drafts.forEach(function (draft) {
        var card = el("div", "notice-card");
        var top = el("div", "top");
        top.append(el("strong", "", "草稿 " + draft.draft_id + " · " + draft.kind));
        top.append(el("span", "state", draft.status));
        card.append(top);
        card.append(el("div", "meta", "受众 " + draft.audience));
        draft.claims.forEach(function (claim) {
          card.append(el("p", "", claim.text));
          claim.citations.forEach(function (citation) {
            card.append(el("div", "meta", "引用 " + citation.source_notice_id + " 第 " + citation.version + " 版 · " + citation.locator));
          });
        });
        if (draft.status === "draft") {
          var confirm = el("button", "", "确认草稿");
          confirm.type = "button";
          confirm.addEventListener("click", function () { confirmAssistant(draft.draft_id); });
          card.append(confirm);
        } else {
          var publish = el("button", "", "转为公告");
          publish.type = "button";
          publish.addEventListener("click", function () { publishAssistant(draft.draft_id); });
          card.append(publish);
        }
        var discard = el("button", "", "清理草稿");
        discard.type = "button";
        discard.addEventListener("click", function () { discardAssistant(draft.draft_id); });
        card.append(discard);
        assistantEl.append(card);
      });
      if (data.hidden_drafts > 0) {
        assistantEl.append(el("div", "meta", "有 " + data.hidden_drafts + " 条草稿因引用来源失效已隐藏"));
      }
      assistantEl.append(el("div", "meta", "提供方：" + data.provider_state));
      assistantStatus.className = "";
      assistantStatus.textContent = "可见草稿 " + data.drafts.length + " · 隐藏 " + data.hidden_drafts;
    } catch (error) {
      assistantEl.append(el("div", "meta", "助手草稿读取失败：" + (error && error.message ? error.message : "未知错误")));
    }
  }

  async function loadInbox() {
    const filter = inboxFilter;
    const state = inboxStates[filter];
    if (!state) return;
    const seq = ++state.request;
    state.loadingFirst = true;
    state.loadingMore = false;
    state.loadMoreError = "";
    if (inboxFilter === filter) updateInboxListControls();
    try {
      var response = await apiRequest("/api/v1/inbox?filter=" + encodeURIComponent(filter), {
        cache: "no-store",
      });
      var data = await response.json().catch(function () { return null; });
      if (seq !== state.request) return;
      if (!response.ok && missingStore(data)) {
        state.loaded = true;
        state.threads = [];
        state.totals = normalizeInboxCounts({ conversations: 0, total_messages: 0, unread_messages: 0 });
        state.nextCursor = null;
        state.hasMore = false;
        if (inboxFilter === filter) {
          threads = [];
          inboxUnreadCount = 0;
          applyInboxDrafts({ drafts: [] });
          inboxStatus.className = "";
          inboxStatus.textContent = "尚未找到消息库 · 请确认数据目录";
          refreshInboxView();
        }
        return;
      }
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      applyInboxFirstPage(state, data);
      if (inboxFilter !== filter) return;
      renderInboxUi(state, data, true);
    } catch (error) {
      if (seq !== state.request) return;
      if (inboxFilter !== filter) return;
      inboxStatus.className = "error";
      inboxStatus.textContent = "收件箱读取失败：" + (error && error.message ? error.message : "未知错误");
    } finally {
      if (seq === state.request) {
        state.loadingFirst = false;
        if (inboxFilter === filter) updateInboxListControls();
      }
    }
  }

  async function loadMoreInbox() {
    const filter = inboxFilter;
    const state = inboxStates[filter];
    if (!state || state.loadingMore || state.loadingFirst || !state.hasMore || !state.nextCursor) return;
    const cursor = state.nextCursor;
    if (!validInboxCursor(cursor)) {
      state.hasMore = false;
      state.nextCursor = null;
      updateInboxListControls();
      return;
    }
    const seq = ++state.request;
    state.loadingMore = true;
    state.loadMoreError = "";
    updateInboxListControls();
    try {
      const url = "/api/v1/inbox?filter=" + encodeURIComponent(filter) +
        "&before_ms=" + encodeURIComponent(String(cursor.before_ms)) +
        "&before_id=" + encodeURIComponent(cursor.before_id);
      var response = await apiRequest(url, { cache: "no-store" });
      var data = await response.json().catch(function () { return null; });
      if (seq !== state.request) return;
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      appendInboxPage(state, data);
      if (inboxFilter !== filter) return;
      threads = state.threads;
      inboxUnreadCount = state.totals ? state.totals.unread_messages : inboxUnreadCount;
      inboxStatus.className = "";
      inboxStatus.textContent = "会话 " + state.totals.conversations + " · 未读消息 " + state.totals.unread_messages;
      refreshInboxView();
    } catch (error) {
      if (seq !== state.request) return;
      if (inboxFilter !== filter) return;
      state.loadMoreError = error && error.message ? error.message : "未知错误";
    } finally {
      if (seq === state.request) {
        state.loadingMore = false;
        if (inboxFilter === filter) updateInboxListControls();
      }
    }
  }

  async function markInboxRead(conversation) {
    var ids = conversation.messages.filter(function (message) {
      return message.unread;
    }).map(function (message) {
      return message.message_id;
    });
    if (!ids.length) return;
    inboxStatus.className = "";
    inboxStatus.textContent = "标记中…";
    try {
      var response = await apiRequest("/api/v1/inbox/read", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          operation_id: newOperationId(),
          conversation_id: conversation.conversation_id,
          message_ids: ids,
        }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      await loadInbox();
    } catch (error) {
      inboxStatus.className = "error";
      inboxStatus.textContent = "标记失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  ["all", "unread", "devices"].forEach(function (key) {
    click("inbox-" + key, function () { selectInboxFilter(key); });
  });
  if (inboxLoadMoreButton) inboxLoadMoreButton.addEventListener("click", loadMoreInbox);

  function fileSendTarget() {
    if (!active) return null;
    const profiles = active.detail && Array.isArray(active.detail.participants) ? active.detail.participants : [];
    for (const profile of profiles) {
      const endpoints = Array.isArray(profile.endpoints) ? profile.endpoints : [];
      const endpoint = endpoints.find(item => item.state === "Active" && !item.expired);
      if (!endpoint) continue;
      const local = profiles.find(item => item.domain_id !== profile.domain_id || item.peer_id !== profile.peer_id) || {
        domain_id: ui("send-local-domain").value.trim(),
        peer_id: ui("send-local-peer").value.trim(),
      };
      if (!local.domain_id || !local.peer_id) continue;
      return {
        localDomain: local.domain_id,
        localPeer: local.peer_id,
        targetDomain: profile.domain_id,
        targetPeer: profile.peer_id,
        targetEndpoint: endpoint.endpoint_id,
      };
    }
    return null;
  }

  async function sendFile() {
    const status = ui("file-send-status");
    const target = fileSendTarget();
    const path = ui("file-send-path").value.trim();
    const addr = ui("file-send-addr").value.trim();
    const dataAddr = ui("file-send-data-addr").value.trim();
    if (!active || !target || !path || !addr || !dataAddr) {
      status.className = "error";
      status.textContent = "请选择会话并填写本机路径、控制地址、数据地址";
      return;
    }
    status.className = "";
    status.textContent = "发送中…";
    try {
      var response = await apiRequest("/api/v1/files/send", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          operation_id: newOperationId(),
          local_domain: target.localDomain,
          local_peer: target.localPeer,
          conversation_id: active.conversation_id,
          addr: addr,
          data_addr: dataAddr,
          target_domain: target.targetDomain,
          target_peer: target.targetPeer,
          target_endpoint: target.targetEndpoint,
          path: path,
        }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      status.textContent = "已保存 " + data.transfer_id.slice(0, 12) + " · 摘要 " + data.final_digest.slice(0, 12);
      await loadFiles();
    } catch (error) {
      status.className = "error";
      status.textContent = "发送失败：" + (error && error.message ? error.message : "未知错误");
    }
  }
  click("file-send-button", sendFile);
  async function loadFileEvents() {
    if (!filesEventsEl) return;
    filesEventsEl.replaceChildren();
    try {
      var response = await apiRequest("/api/v1/files/events", { cache: "no-store" });
      if (!response.ok) return;
      var data = await response.json();
      var events = Array.isArray(data.events) ? data.events : [];
      if (!events.length) {
        filesEventsEl.append(el("div", "empty", "暂无文件事件"));
        return;
      }
      events.forEach(function (event) {
        var directionLabel = event.direction === "outgoing" ? "发出" : event.direction === "incoming" ? "接收" : "方向未知";
        filesEventsEl.append(el("div", "meta", new Date(event.at_ms).toLocaleString() + " · " + directionLabel + " · " + event.state + " · " + event.transfer_id.slice(0, 10)));
      });
    } catch (error) {
      filesEventsEl.append(el("div", "meta", "文件事件读取失败"));
    }
  }

  async function fileAction(action, transferId, label) {
    filesMessage.className = "";
    filesMessage.textContent = label + "中…";
    try {
      var response = await apiRequest("/api/v1/files/" + action, {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ operation_id: newOperationId(), transfer_id: transferId }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      await loadFiles();
      filesMessage.className = "";
      filesMessage.textContent = label + "成功：" + data.state + "（epoch " + data.epoch + "）";
      refreshFileTaskDialog();
    } catch (error) {
      filesMessage.className = "error";
      filesMessage.textContent = label + "失败：" + (error && error.message ? error.message : "未知错误");
      refreshFileTaskDialog();
    }
  }

  async function bindFileConversation(transferId, conversationId) {
    filesMessage.className = "";
    filesMessage.textContent = conversationId ? "绑定会话中…" : "解绑会话中…";
    try {
      var response = await apiRequest("/api/v1/files/conversation", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ transfer_id: transferId, conversation_id: conversationId }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      await loadFiles();
      filesMessage.className = "";
      filesMessage.textContent = conversationId ? "已绑定当前会话" : "已解绑会话";
      refreshFileTaskDialog();
    } catch (error) {
      filesMessage.className = "error";
      filesMessage.textContent = "会话绑定失败：" + (error && error.message ? error.message : "未知错误");
      refreshFileTaskDialog();
    }
  }

  async function loadFiles() {
    try {
      var response = await apiRequest("/api/v1/files", {
        cache: "no-store",
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      fileTasks = new Map((Array.isArray(data.items) ? data.items : []).map(function (item) { return [item.transfer_id, item]; }));
      fileCapabilities = data.capabilities || {};
      renderFileTasks();
      renderDevicesFiles();
      await loadFileEvents();
      renderNotificationEvents();
      if (active) drawThread({ preserveAnchor: true });
      refreshFileTaskDialog();
    } catch (error) {
      renderFileTasksError(error);
      renderNotificationEvents();
    }
  }

