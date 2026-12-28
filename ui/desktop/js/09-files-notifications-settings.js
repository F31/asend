  async function loadFlows() {
    flowsEl.replaceChildren();
    try {
      var response = await apiRequest("/api/v1/flows", {
        cache: "no-store",
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      Object.keys(data.flows).forEach(function (name) {
        var flow = data.flows[name];
        var card = el("div", "notice-card");
        var top = el("div", "top");
        top.append(el("strong", "", name));
        top.append(el("span", "state", flow.dual_machine_verified ? "双机已验证" : "未双机验证"));
        card.append(top);
        card.append(el("div", "meta", "本地 " + (flow.local_verified ? "已验证" : "未验证") + " · 回环 " + (flow.loopback_verified ? "已验证" : "未验证")));
        card.append(el("div", "meta", "缺条件：" + flow.missing.join("、")));
        flowsEl.append(card);
      });
    } catch (error) {
      flowsEl.append(el("div", "meta", "流程状态读取失败：" + (error && error.message ? error.message : "未知错误")));
    }
  }

  async function loadDevices() {
    devicesEl.replaceChildren();
    try {
      var response = await apiRequest("/api/v1/devices", {
        cache: "no-store",
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      [
        ["设备接力", data.relay],
        ["同步设置", data.sync],
      ].forEach(function (entry) {
        var card = el("div", "notice-card");
        card.append(el("strong", "", entry[0]));
        card.append(el("div", "meta", "状态：" + entry[1].state + " · " + entry[1].reason_code));
        card.append(el("div", "meta", "缺条件：" + entry[1].missing.join("、")));
        card.append(el("div", "meta", "不会自动复制剪贴板或执行命令"));
        devicesEl.append(card);
      });
    } catch (error) {
      devicesEl.append(el("div", "meta", "设备接力读取失败：" + (error && error.message ? error.message : "未知错误")));
    }
  }

  async function loadDirectory() {
    const seq = ++directoryLoadSeq;
    const status = document.getElementById("directory-status");
    const retry = document.getElementById("directory-retry");
    if (status) { status.className = ""; status.textContent = "读取通讯录中…"; }
    if (retry) retry.hidden = true;
    try {
      var response = await apiRequest("/api/v1/directory", {
        cache: "no-store",
      });
      var data = await response.json().catch(function () { return null; });
      if (seq !== directoryLoadSeq) return;
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      syncDevices(data.devices);
      renderDirectoryOverview();
      renderDevicesWorkspace();
      if (status) {
        status.className = "";
        status.textContent = (Array.isArray(data.devices) && data.devices.length)
          ? "已验证绑定 " + data.devices.length + " 台 · 设备名称未验证"
          : "暂无已验证设备绑定";
      }
      if (retry) retry.hidden = true;
    } catch (error) {
      if (seq !== directoryLoadSeq) return;
      if (status) {
        status.className = "error";
        status.textContent = "通讯录读取失败：" + (error && error.message ? error.message : "未知错误");
      }
      if (retry) retry.hidden = false;
    }
  }

  async function loadProjections() {
    projectionsEl.replaceChildren();
    var panels = [
      ["群组托管", "/api/v1/hosting", "不会自动接管，需先具备设备许可与群委派。"],
      ["治理恢复", "/api/v1/recovery", "普通成员不显示运维拓扑；当前无副本与文件源健康证据。"],
    ];
    for (var index = 0; index < panels.length; index++) {
      var title = panels[index][0];
      var endpoint = panels[index][1];
      var hint = panels[index][2];
      var card = el("div", "notice-card");
      card.append(el("strong", "", title));
      try {
        var response = await apiRequest(endpoint, {
          cache: "no-store",
        });
        var data = await response.json().catch(function () { return null; });
        if (!response.ok) {
          throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
        }
        card.append(el("div", "meta", "状态：" + data.state + " · " + data.reason_code));
        var missing = el("div", "meta", "缺条件：" + data.missing.join("、"));
        card.append(missing);
        card.append(el("p", "", hint));
      } catch (error) {
        card.append(el("div", "meta", "读取失败：" + (error && error.message ? error.message : "未知错误")));
      }
      projectionsEl.append(card);
    }
  }

  // —— V06 文件中心扩展、通知事件、偏好设置与个人页 ——
  var fileTaskDialogId = null;
  var shareFileDraft = { path: "", addr: "", dataAddr: "" };
  function renderFileSummary(items) {
    const summary = document.getElementById("files-summary");
    if (!summary) return;
    if (!items.length) { summary.textContent = "暂无文件任务"; return; }
    const counts = {};
    items.forEach(function (item) { const label = transferStateLabel(item.state); counts[label] = (counts[label] || 0) + 1; });
    const parts = Object.keys(counts).map(function (key) { return key + " " + counts[key]; });
    summary.textContent = "共 " + items.length + " 个任务 · " + parts.join(" · ");
  }
  function renderFileTasksError(error) {
    const message = error && error.message ? error.message : "未知错误";
    const summary = document.getElementById("files-summary");
    if (summary) summary.textContent = "文件任务读取失败";
    filesEl.replaceChildren(el("div", "empty", "文件任务读取失败：" + message + " · 可刷新重试"));
  }
  function renderFileTasks() {
    const items = Array.from(fileTasks.values());
    renderFileSummary(items);
    filesEl.replaceChildren();
    if (!items.length) {
      const empty = el("div", "empty");
      empty.append(el("span", "", "暂无文件任务 · 可从“共享文件”发送本机文件或等待对端任务"));
      const button = el("button", "dialog-primary", "共享文件");
      button.type = "button";
      button.id = "files-empty-share";
      button.addEventListener("click", function () { openShareFileDialog(button); });
      empty.append(button);
      filesEl.append(empty);
      return;
    }
    items.forEach(function (item) {
      const row = el("button", "file-task file-row state-" + String(item.state || ""));
      row.type = "button";
      row.setAttribute("data-transfer-id", item.transfer_id);
      row.setAttribute("data-state", item.state || "");
      row.setAttribute("tabindex", "-1");
      const tile = el("span", "file-doc-tile state-" + String(item.state || ""));
      tile.append(svgIcon("FileText", 20));
      const body = el("span", "a");
      const name = item.name || item.file_name || item.filename || "文件名待获取";
      const directionLabel = item.direction === "outgoing" ? "发出" : item.direction === "incoming" ? "接收" : "方向未知";
      const progress = typeof item.progress_percent === "number" ? item.progress_percent + "%" : "进度待获取";
      let detail = directionLabel + " · " + formatBytes(item.total_bytes) + " · " + transferStateLabel(item.state) + " · " + progress;
      if (item.retry) detail += " · 可继续发送";
      if (item.saved_evidence) detail += " · 保存证据 有";
      body.append(el("strong", "", name), el("small", "", detail));
      row.append(tile, body, svgIcon("ChevronRight", 16));
      row.addEventListener("click", function () { openFileTaskDetail(item.transfer_id, row); });
      filesEl.append(row);
    });
  }
  function openFileTaskDetail(transferId, opener) {
    fileTaskDialogId = transferId;
    openDialog({
      title: "文件任务",
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) { renderFileTaskDialog(body); },
    });
  }
  function renderFileTaskDialog(body) {
    const target = body || dialogBodyEl;
    if (!target) return;
    target.replaceChildren();
    const item = fileTaskDialogId ? fileTasks.get(fileTaskDialogId) : null;
    if (!item) {
      target.append(el("div", "empty", "文件任务不存在或尚未读取"));
      return;
    }
    const wrap = el("div", "file-task-detail");
    const meta = el("div", "file-task-detail-meta");
    const directionLabel = item.direction === "outgoing" ? "发出" : item.direction === "incoming" ? "接收" : "方向未知";
    const progress = typeof item.progress_percent === "number" ? item.progress_percent + "%" : "进度待获取";
    meta.append(el("p", "meta", "状态：" + transferStateLabel(item.state) + "（" + String(item.state || "未知") + "） · 进度 " + progress));
    meta.append(el("p", "meta", "方向：" + directionLabel + " · 文件 " + String(item.file_count === undefined ? "未知" : item.file_count) + " 个 · " + formatBytes(item.total_bytes)));
    meta.append(el("p", "meta", "会话：" + (item.conversation_id ? "已绑定 " + item.conversation_id.slice(0, 10) : "未绑定会话") + " · epoch " + String(item.epoch === undefined ? "未知" : item.epoch)));
    meta.append(el("p", "meta", "检查点 " + (item.checkpoint_present ? "有" : "无") + " · 最终摘要 " + (item.final_digest_present ? "有" : "无") + " · 保存证据 " + (item.saved_evidence ? "有" : "无")));
    if (item.name) meta.append(el("p", "meta", "名称：" + item.name));
    else meta.append(el("p", "meta", "文件名待获取：当前接口未提供文件名与字节进度字段"));
    if (item.retry && item.direction === "outgoing") {
      meta.append(el("p", "meta", "可继续发送：保留原传输 ID，上次代次 " + String(item.retry.last_epoch)));
    }
    wrap.append(meta);
    const diagnostics = el("details", "file-diagnostics");
    diagnostics.append(el("summary", "", "诊断详情"));
    diagnostics.append(el("span", "meta", "transfer_id " + item.transfer_id));
    diagnostics.append(el("span", "meta", "state " + String(item.state || "") + " · epoch " + String(item.epoch === undefined ? "未知" : item.epoch) + " · file_count " + String(item.file_count === undefined ? "未知" : item.file_count) + " · saved_evidence " + (item.saved_evidence ? "有" : "无")));
    wrap.append(diagnostics);
    if (filesMessage && filesMessage.textContent) {
      wrap.append(el("p", filesMessage.className === "error" ? "meta error" : "meta", filesMessage.textContent));
    }
    const actions = el("div", "file-task-actions");
    if (["ARMED", "WRITING", "CHECK", "RECOVER", "READY"].indexOf(String(item.state || "")) >= 0 && fileCapabilities.pause !== false) {
      const pause = el("button", "dialog-ghost", "暂停");
      pause.type = "button";
      pause.id = "file-task-pause";
      pause.addEventListener("click", function () { fileAction("pause", item.transfer_id, "暂停"); });
      actions.append(pause);
    }
    if (String(item.state || "") === "PAUSED" && fileCapabilities.resume !== false) {
      const resume = el("button", "dialog-primary", "继续");
      resume.type = "button";
      resume.id = "file-task-resume";
      resume.addEventListener("click", function () { fileAction("resume", item.transfer_id, "继续"); });
      actions.append(resume);
    }
    if (item.direction === "outgoing" && String(item.state || "").toUpperCase() === "FAILED" && item.retry && item.conversation_id && fileCapabilities.resume_send !== false) {
      const resumeSend = el("button", "dialog-primary", "继续发送");
      resumeSend.type = "button";
      resumeSend.id = "file-task-send-resume";
      resumeSend.addEventListener("click", function () { fileSendResume(item); });
      actions.append(resumeSend);
    }
    if (active && item.conversation_id !== active.conversation_id) {
      const bind = el("button", "dialog-ghost", "绑定当前会话");
      bind.type = "button";
      bind.id = "file-task-bind";
      bind.addEventListener("click", function () { bindFileConversation(item.transfer_id, active.conversation_id); });
      actions.append(bind);
    }
    if (item.conversation_id) {
      const unbind = el("button", "dialog-ghost", "解绑会话");
      unbind.type = "button";
      unbind.id = "file-task-unbind";
      unbind.addEventListener("click", function () { bindFileConversation(item.transfer_id, null); });
      actions.append(unbind);
    }
    const close = el("button", "dialog-ghost", "关闭");
    close.type = "button";
    close.addEventListener("click", function () { closeDialog(true); });
    actions.append(close);
    wrap.append(actions);
    target.append(wrap);
  }
  function refreshFileTaskDialog() {
    if (dialogEl && dialogEl.open && dialogTitleEl && dialogTitleEl.textContent === "文件任务" && fileTaskDialogId) {
      renderFileTaskDialog(dialogBodyEl);
    }
  }
  async function fileSendResume(item) {
    if (!item || !item.retry || !item.conversation_id) return;
    filesMessage.className = "";
    filesMessage.textContent = "继续发送中…";
    refreshFileTaskDialog();
    const button = document.getElementById("file-task-send-resume");
    if (button) button.disabled = true;
    try {
      const response = await apiRequest("/api/v1/files/send/resume", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          operation_id: newOperationId(),
          local_domain: item.local_domain,
          local_peer: item.local_peer,
          conversation_id: item.conversation_id,
          addr: item.retry.addr,
          data_addr: item.retry.data_addr,
          target_domain: item.origin_domain,
          target_peer: item.origin_peer,
          target_endpoint: item.endpoint_id,
          path: item.retry.path,
          transfer_id: item.transfer_id,
          last_epoch: item.retry.last_epoch,
        }),
      });
      const data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        const code = data && data.error && data.error.code ? data.error.code : "HTTP " + response.status;
        const message = data && data.error && data.error.message ? data.error.message : "";
        throw new Error(code + (message ? "：" + message : ""));
      }
      filesMessage.className = "";
      filesMessage.textContent = "继续发送成功：" + String(data && data.state ? data.state : "SAVED") + "（epoch " + String(data && data.epoch !== undefined ? data.epoch : "未知") + "）";
      await loadFiles();
      refreshFileTaskDialog();
    } catch (error) {
      filesMessage.className = "error";
      filesMessage.textContent = "继续发送失败：" + (error && error.message ? error.message : "未知错误");
      refreshFileTaskDialog();
    }
  }
  async function openShareFileDialog(opener) {
    if (active && !active.detail) {
      try { await loadConversationDetail(active); } catch (_) {}
    }
    const pathInput = document.getElementById("file-send-path");
    const addrInput = document.getElementById("file-send-addr");
    const dataInput = document.getElementById("file-send-data-addr");
    if (!shareFileDraft.path && pathInput && pathInput.value.trim()) shareFileDraft.path = pathInput.value.trim();
    if (!shareFileDraft.addr && addrInput && addrInput.value.trim()) shareFileDraft.addr = addrInput.value.trim();
    if (!shareFileDraft.dataAddr && dataInput && dataInput.value.trim()) shareFileDraft.dataAddr = dataInput.value.trim();
    const target = fileSendTarget();
    const targetLabel = active
      ? (objectPresentation(active).title + (target ? " · 已验证端点 " + target.targetEndpoint.slice(0, 8) : " · 未找到已验证端点或缺少连接参数"))
      : "未选择会话";
    openDialog({
      title: "共享文件",
      returnFocus: opener || document.activeElement,
      initialFocusId: "file-share-path",
      build: function (body) {
        const wrap = el("div", "share-dialog-body");
        wrap.append(el("div", "share-target", "发送到当前会话：" + targetLabel));
        if (!target) wrap.append(el("p", "meta error", "请先在消息页选择有已验证端点的会话并确认对端控制/数据地址，再共享文件。"));
        const makeField = function (labelText, id, value, placeholder) {
          const label = el("label", "", labelText);
          const input = el("input");
          input.type = "text";
          input.id = id;
          input.value = value || "";
          if (placeholder) input.placeholder = placeholder;
          label.append(input);
          return { label: label, input: input };
        };
        const pathField = makeField("本机文件路径", "file-share-path", shareFileDraft.path, "请输入本机文件绝对路径");
        const addrField = makeField("对端控制地址", "file-share-addr", shareFileDraft.addr, "127.0.0.1:49311");
        const dataField = makeField("对端数据地址", "file-share-data-addr", shareFileDraft.dataAddr, "127.0.0.1:49312");
        wrap.append(pathField.label, addrField.label, dataField.label);
        wrap.append(el("p", "meta", "仅向当前会话的已验证端点发送本机文件路径；不读取浏览器文件内容，也不上传文件内容。"));
        const status = el("div", "share-status", "");
        status.id = "file-share-status";
        status.setAttribute("role", "status");
        wrap.append(status);
        const actions = el("div", "share-dialog-actions");
        const cancel = el("button", "share-cancel", "取消");
        cancel.type = "button";
        cancel.id = "file-share-cancel";
        cancel.addEventListener("click", function () { closeDialog(true); });
        const confirm = el("button", "share-confirm", "确认发送");
        confirm.type = "button";
        confirm.id = "file-share-confirm";
        const sync = function () {
          shareFileDraft.path = pathField.input.value.trim();
          shareFileDraft.addr = addrField.input.value.trim();
          shareFileDraft.dataAddr = dataField.input.value.trim();
          if (pathInput) pathInput.value = shareFileDraft.path;
          if (addrInput) addrInput.value = shareFileDraft.addr;
          if (dataInput) dataInput.value = shareFileDraft.dataAddr;
          confirm.disabled = !target || !shareFileDraft.path || !shareFileDraft.addr || !shareFileDraft.dataAddr;
        };
        [pathField.input, addrField.input, dataField.input].forEach(function (input) {
          input.addEventListener("input", sync);
        });
        sync();
        confirm.addEventListener("click", async function () {
          if (!active || !target) {
            status.className = "share-status error";
            status.textContent = "请先在消息页选择有已验证端点的会话";
            return;
          }
          sync();
          if (!shareFileDraft.path || !shareFileDraft.addr || !shareFileDraft.dataAddr) {
            status.className = "share-status error";
            status.textContent = "请填写本机文件路径、对端控制地址与数据地址";
            return;
          }
          confirm.disabled = true;
          status.className = "share-status";
          status.textContent = "发送中…";
          try {
            const response = await apiRequest("/api/v1/files/send", {
              method: "POST",
              cache: "no-store",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({
                operation_id: newOperationId(),
                local_domain: target.localDomain,
                local_peer: target.localPeer,
                conversation_id: active.conversation_id,
                addr: shareFileDraft.addr,
                data_addr: shareFileDraft.dataAddr,
                target_domain: target.targetDomain,
                target_peer: target.targetPeer,
                target_endpoint: target.targetEndpoint,
                path: shareFileDraft.path,
              }),
            });
            const data = await response.json().catch(function () { return null; });
            if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
            status.className = "share-status";
            status.textContent = "已保存 " + String(data.transfer_id || "").slice(0, 12) + " · 摘要 " + String(data.final_digest || "").slice(0, 12);
            if (document.getElementById("file-send-status")) {
              document.getElementById("file-send-status").className = "";
              document.getElementById("file-send-status").textContent = status.textContent;
            }
            await loadFiles();
          } catch (error) {
            status.className = "share-status error";
            status.textContent = "共享失败：" + (error && error.message ? error.message : "未知错误") + "；输入已保留，可重试";
          } finally {
            confirm.disabled = false;
          }
        });
        actions.append(cancel, confirm);
        wrap.append(actions);
        body.append(wrap);
      },
    });
  }
  function noticeEventTitle(notice) {
    const line = String(notice && notice.body || "").split(/\n/)[0].trim();
    return line.length > 24 ? line.slice(0, 24) + "…" : (line || notice.notice_id);
  }
  function notificationEventRow(options) {
    const row = el("button", "notification-event-row" + (options.shortcut ? " notification-shortcut" : ""));
    row.type = "button";
    row.setAttribute("data-key", options.key || "");
    if (options.category) row.setAttribute("data-category", options.category);
    if (options.shortcut) row.setAttribute("data-shortcut", options.shortcut);
    const icon = el("span", "notification-event-icon" + (options.category ? " cat-" + options.categoryKey : ""));
    icon.append(svgIcon(options.icon || "Bell", 20));
    const body = el("span", "a");
    body.append(el("strong", "", options.title || ""), el("small", "", options.subtitle || ""));
    row.append(icon, body, svgIcon("ChevronRight", 16));
    if (typeof options.onClick === "function") row.addEventListener("click", options.onClick);
    return row;
  }
  async function openNoticeFromEvent(notice, opener) {
    const conversation = notice.conversation_id ? (threadCache.get(notice.conversation_id) || Array.from(threadCache.values()).find(function (c) { return c && c.conversation_id === notice.conversation_id; })) : null;
    if (conversation) {
      showPage("messages");
      ui("app").setAttribute("data-chat", "open");
      selectThread(conversation);
      await loadConversationDetail(conversation);
      openNoticeDialog(notice.notice_id, opener || document.activeElement);
      return;
    }
    openStandaloneNoticeDialog(notice, opener);
  }
  function openStandaloneNoticeDialog(notice, opener) {
    openDialog({
      title: "群公告",
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) {
        const card = el("div", "notice-detail");
        card.setAttribute("data-notice-id", notice.notice_id);
        const top = el("div", "notice-detail-top");
        top.append(el("strong", "", "群公告"), el("span", "notice-tag", "第 " + notice.version + " 版"), el("span", notice.needs_acknowledgement ? "notice-state" : "notice-state confirmed", notice.needs_acknowledgement ? "待我确认" : "已确认"));
        card.append(top);
        card.append(el("p", "notice-detail-body", String(notice.body || "")));
        if (notice.needs_acknowledgement) {
          const ack = el("button", "notice-ack", "确认已知悉第 " + notice.version + " 版");
          ack.type = "button";
          ack.addEventListener("click", async function () {
            ack.disabled = true;
            await acknowledgeNotice(notice.notice_id, notice.version);
            renderNotificationEvents();
            closeDialog(true);
          });
          card.append(ack);
        }
        body.append(card);
        body.append(el("p", "meta", "仅打开公告不会登记确认；公告更正后需重新确认。"));
      },
    });
  }
  function renderNotificationEvents() {
    const container = document.getElementById("notification-events");
    if (!container) return;
    container.replaceChildren();
    const rows = [];
    const seen = new Set();
    const add = function (options) {
      if (options.key && seen.has(options.key)) return;
      if (options.key) seen.add(options.key);
      rows.push(notificationEventRow(options));
    };
    add({
      key: "shortcut:preferences",
      shortcut: "preferences",
      icon: "Bell",
      title: "通知与声音",
      subtitle: "分类提示音 · 多端协调",
      onClick: function (event) { openPreferencesDialog("notifications", event.currentTarget); },
    });
    noticesCache.forEach(function (notice) {
      if (!notice || !notice.needs_acknowledgement) return;
      const key = "notice:" + notice.notice_id + ":" + notice.version;
      add({
        key: key,
        category: "公告",
        categoryKey: "notice",
        icon: "Megaphone",
        title: noticeEventTitle(notice),
        subtitle: "第 " + notice.version + " 版 · 待我确认" + (notice.conversation_id ? " · 群公告" : " · 全局公告"),
        onClick: function (event) { openNoticeFromEvent(notice, event.currentTarget); },
      });
    });
    Array.from(threadCache.values()).forEach(function (conversation) {
      if (!conversation || !conversation.unread_count) return;
      const cid = conversation.conversation_id;
      add({
        key: "conversation:" + cid,
        category: "消息",
        categoryKey: "message",
        icon: "MessageCircle",
        title: objectPresentation(conversation).title,
        subtitle: "未读 " + conversation.unread_count + " 条 · 回到会话",
        onClick: function () {
          showPage("messages");
          ui("app").setAttribute("data-chat", "open");
          selectThread(conversation);
        },
      });
    });
    fileTasks.forEach(function (item) {
      const stateLabel = transferStateLabel(item.state);
      const directionLabel = item.direction === "outgoing" ? "发出" : item.direction === "incoming" ? "接收" : "方向未知";
      add({
        key: "file:" + item.transfer_id,
        category: "文件",
        categoryKey: "file",
        icon: "FileText",
        title: item.name || item.file_name || item.filename || "文件名待获取",
        subtitle: directionLabel + " · " + stateLabel + " · " + formatBytes(item.total_bytes),
        onClick: function () { openFileTask(item.transfer_id); },
      });
    });
    relayRecordsCache.forEach(function (record) {
      if (!record || !record.requires_explicit_action) return;
      add({
        key: "relay:" + record.message_id,
        category: "接力",
        categoryKey: "relay",
        icon: "Send",
        title: "来自对端 · " + relayKindLabel(record.relay_kind),
        subtitle: relayClassLabel(record.text) + " · " + String(record.text || "").length + " 字符 · " + String(record.text || "").slice(0, 32) + " · 待复制",
        onClick: function (event) {
          showDevices("notifications", "records");
          openRelayReceiveDialog(record, event.currentTarget);
        },
      });
    });
    add({
      key: "shortcut:device-verify",
      shortcut: "device-verify",
      icon: "ShieldCheck",
      title: "设备验证",
      subtitle: "仅限局域网 · 核对码双向核验",
      onClick: function () {
        showDevices("notifications");
        openDevicesAdvanced("connect");
        var code = document.getElementById("connect-code");
        if (code && typeof code.focus === "function") code.focus({ preventScroll: true });
      },
    });
    const dynamicCount = rows.filter(function (row) { return !row.className.includes("notification-shortcut"); }).length;
    if (!dynamicCount) {
      const empty = el("div", "empty", "暂无待处理事项 · 无待确认公告、未读消息、文件任务或接力记录");
      empty.id = "notification-empty";
      container.append(empty);
    }
    rows.forEach(function (row) { container.append(row); });
  }
  function openNoticeEditorDialog(latest, conversation, opener) {
    openDialog({
      title: "发布或更正公告",
      returnFocus: opener || document.activeElement,
      initialFocusId: "group-notice-body",
      build: function (body) {
        body.append(el("p", "meta", "仅从群管理进入；发布新版会清空已有确认，所有成员需重新确认。"));
        const form = el("div", "notice-editor-form");
        const idLabel = el("label", "", "公告 ID");
        const idInput = el("input");
        idInput.type = "text";
        idInput.id = "group-notice-id";
        idInput.maxLength = 64;
        idInput.value = latest ? latest.notice_id : "group-main";
        idLabel.append(idInput);
        const baseLabel = el("label", "", "当前版本");
        const baseInput = el("input");
        baseInput.type = "text";
        baseInput.id = "group-notice-base";
        baseInput.readOnly = true;
        baseInput.value = String(latest ? latest.version : 0);
        baseLabel.append(baseInput);
        const bodyLabel = el("label", "", "新版正文");
        const bodyInput = el("textarea");
        bodyInput.id = "group-notice-body";
        bodyInput.rows = 5;
        bodyInput.maxLength = 4096;
        bodyInput.value = latest ? (latest.body || "") : "";
        bodyLabel.append(bodyInput);
        form.append(idLabel, baseLabel, bodyLabel);
        body.append(form);
        const status = el("p", "meta", "");
        status.id = "group-notice-status";
        status.setAttribute("role", "status");
        body.append(status);
        const actions = el("div", "settings-dialog-actions");
        const cancel = el("button", "dialog-ghost", "取消");
        cancel.type = "button";
        cancel.addEventListener("click", function () { closeDialog(true); });
        const publish = el("button", "dialog-primary", "发布更正");
        publish.type = "button";
        publish.id = "group-notice-publish";
        publish.addEventListener("click", async function () {
          const noticeId = idInput.value.trim();
          const text = bodyInput.value.trim();
          if (!noticeId || !text) {
            status.className = "meta error";
            status.textContent = "请填写公告 ID 与正文";
            return;
          }
          publish.disabled = true;
          status.className = "meta";
          status.textContent = "发布中…";
          try {
            const baseVersion = Number(baseInput.value || 0);
            const response = await apiRequest("/api/v1/notices", {
              method: "POST",
              cache: "no-store",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({
                operation_id: newOperationId(),
                notice_id: noticeId,
                base_version: baseVersion,
                body: text,
                conversation_id: conversation.conversation_id,
              }),
            });
            const data = await response.json().catch(function () { return null; });
            if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
            baseInput.value = String(data.version);
            status.className = "meta";
            status.textContent = "已发布 " + noticeId + " 第 " + data.version + " 版";
            await loadNotices();
            await loadConversationDetailForId(conversation.conversation_id);
            renderNotificationEvents();
          } catch (error) {
            status.className = "meta error";
            status.textContent = "发布失败：" + (error && error.message ? error.message : "未知错误");
            if (error && error.message === "VERSION_CONFLICT") {
              await loadNotices();
              await loadConversationDetailForId(conversation.conversation_id);
              renderNotificationEvents();
            }
          } finally {
            publish.disabled = false;
          }
        });
        actions.append(cancel, publish);
        body.append(actions);
      },
    });
  }
  // —— 偏好设置弹层 ——
  var prefsDialogSection = "root";
  function openPreferencesDialog(section, opener) {
    prefsDialogSection = section || "root";
    openDialog({
      title: prefsDialogSection === "root" ? "偏好设置" : (prefsDialogSection === "notifications" ? "通知与声音" : "设备与接力"),
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) { renderPreferencesSection(prefsDialogSection, body); },
    });
  }
  function showPreferencesSection(section) {
    prefsDialogSection = section || "root";
    if (dialogTitleEl) dialogTitleEl.textContent = prefsDialogSection === "root" ? "偏好设置" : (prefsDialogSection === "notifications" ? "通知与声音" : "设备与接力");
    if (!dialogBodyEl) return;
    dialogBodyEl.replaceChildren();
    renderPreferencesSection(prefsDialogSection, dialogBodyEl);
    if (prefsDialogSection === "notifications") quickSendFocus("settings-pref-notifications");
  }
  function renderPreferencesSection(section, body) {
    if (!body) return;
    if (section === "root") {
      body.append(
        dialogAction({ id: "pref-entry-notifications", icon: "Bell", title: "通知与声音", subtitle: "试听、免打扰与多端协调", onClick: function () { showPreferencesSection("notifications"); } }),
        dialogAction({ id: "pref-entry-devices", icon: "MonitorSmartphone", title: "设备与接力", subtitle: "快速投送、同步设置与配对", onClick: function () { showPreferencesSection("devices"); } })
      );
      body.append(el("p", "meta", "偏好仅保存到本机数据目录；不会把通知标记为已读，也不会发送消息。"));
      return;
    }
    if (section === "notifications") {
      if (!prefsDoc) {
        body.append(el("p", "meta error", "偏好尚未载入，无法编辑。"));
        const retry = el("button", "dialog-primary", "重试读取偏好");
        retry.type = "button";
        retry.id = "settings-prefs-retry";
        retry.addEventListener("click", async function () { await loadPreferences(); showPreferencesSection("notifications"); });
        body.append(retry);
        return;
      }
      const draft = JSON.parse(JSON.stringify(prefsDoc.preferences));
      const grid = el("div", "settings-prefs-grid");
      const alertFields = [
        ["notifications_enabled", "settings-pref-notifications", "新消息通知"],
        ["sound_enabled", "settings-pref-sound", "声音提醒"],
        ["show_preview", "settings-pref-preview", "显示预览"],
        ["suppress_multi_device", "settings-pref-suppress", "多端重复提醒抑制"],
        ["do_not_disturb", "settings-pref-dnd", "请勿打扰"],
        ["taskbar_flash", "settings-pref-taskbar", "任务栏闪烁"],
        ["badge_enabled", "settings-pref-badge", "应用角标"],
      ];
      alertFields.forEach(function (field) {
        const label = el("label", "");
        const input = el("input");
        input.type = "checkbox";
        input.id = field[1];
        input.checked = !!draft.alerts[field[0]];
        input.addEventListener("change", function () { draft.alerts[field[0]] = !!input.checked; });
        label.append(input, el("span", "", field[2]));
        grid.append(label);
      });
      const rangeLabel = el("label", "range-label");
      rangeLabel.append(el("span", "", "试听音量"));
      const rangeRow = el("div", "row");
      const range = el("input");
      range.type = "range";
      range.id = "settings-pref-volume";
      range.min = "0";
      range.max = "100";
      range.step = "1";
      range.value = String(draft.audio.volume);
      const rangeValue = el("span", "", draft.audio.volume + "%");
      rangeValue.id = "settings-pref-volume-value";
      range.addEventListener("input", function () {
        draft.audio.volume = Number(range.value);
        rangeValue.textContent = range.value + "%";
      });
      rangeRow.append(range, rangeValue);
      rangeLabel.append(rangeRow);
      grid.append(rangeLabel);
      body.append(grid);
      const status = el("div", "settings-dialog-status", "已载入修订 " + prefsDoc.revision);
      status.id = "settings-prefs-status";
      status.setAttribute("role", "status");
      body.append(status);
      const actions = el("div", "settings-dialog-actions");
      const back = el("button", "dialog-ghost", "返回");
      back.type = "button";
      back.id = "settings-back";
      back.addEventListener("click", function () { showPreferencesSection("root"); });
      const cancel = el("button", "dialog-ghost", "取消");
      cancel.type = "button";
      cancel.id = "settings-prefs-cancel";
      cancel.addEventListener("click", function () { showPreferencesSection("root"); });
      const save = el("button", "dialog-primary", "保存偏好");
      save.type = "button";
      save.id = "settings-prefs-save";
      save.addEventListener("click", async function () {
        save.disabled = true;
        status.className = "settings-dialog-status";
        status.textContent = "保存中…";
        try {
          const response = await apiRequest("/api/v1/preferences", {
            method: "PUT",
            cache: "no-store",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ base_revision: prefsDoc.revision, preferences: draft }),
          });
          const data = await response.json().catch(function () { return null; });
          if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
          applyPreferences(data);
          status.className = "settings-dialog-status";
          status.textContent = "已保存修订 " + data.revision;
        } catch (error) {
          status.className = "settings-dialog-status error";
          status.textContent = "保存失败：" + (error && error.message ? error.message : "未知错误");
        } finally {
          save.disabled = false;
        }
      });
      actions.append(back, cancel, save);
      body.append(actions);
      return;
    }
    if (section === "devices") {
      body.append(
        dialogAction({ id: "pref-entry-open-devices", icon: "MonitorSmartphone", title: "打开我的设备", subtitle: "设备列表、文件传输与同步设置", onClick: function () { closeDialog(false); showDevices("settings", "sync"); } }),
        dialogAction({ id: "pref-entry-manual-pair", icon: "ShieldCheck", title: "手动连接与配对", subtitle: "配对码预览、核对 6 位核对码双向核验", onClick: function () { closeDialog(false); openManualPairing(); } }),
        dialogAction({ id: "pref-entry-quick-send", icon: "Send", title: "快速投送", subtitle: "编辑、选择目标、预览与确认", onClick: function () { closeDialog(false); showDevices("settings", "devices"); openQuickSend(); } })
      );
      body.append(el("p", "meta", "设备名称不可信；投送或配对照常要求当前目录中存在已验证绑定。"));
      const actions = el("div", "settings-dialog-actions");
      const back = el("button", "dialog-ghost", "返回");
      back.type = "button";
      back.id = "settings-back";
      back.addEventListener("click", function () { showPreferencesSection("root"); });
      actions.append(back);
      body.append(actions);
      return;
    }
  }
  function initV06Entries() {
    const share = document.getElementById("share-file-button");
    if (share) share.addEventListener("click", function () { openShareFileDialog(share); });
    const profileDevices = document.getElementById("profile-devices");
    if (profileDevices) profileDevices.addEventListener("click", function () { showDevices("profile", "devices"); });
    const profileNotifications = document.getElementById("profile-notifications");
    if (profileNotifications) profileNotifications.addEventListener("click", function () { showPage("notifications"); });
    const profileSettings = document.getElementById("profile-settings");
    if (profileSettings) profileSettings.addEventListener("click", function () { openPreferencesDialog("root", profileSettings); });
  }
  initV06Entries();
  renderNotificationEvents();

  document.getElementById("publish-notice").addEventListener("click", publishNotice);
  click("notice-use-conversation", useCurrentNoticeConversation);


  quickFilter.addEventListener("input", refreshInboxView);
  document.addEventListener("keydown", function (event) {
    if (dialogEl && dialogEl.open) return;
    var key = event.key ? event.key.toLowerCase() : "";
    if ((event.ctrlKey || event.metaKey) && key === "k") {
      event.preventDefault();
      showPage("messages");
      ui("app").setAttribute("data-chat","list");
      quickFilter.focus();
      quickFilter.select();
    } else if (event.altKey && (event.ctrlKey || event.metaKey) && key === "s") {
      event.preventDefault();
      showPage("messages");
      revealThread();
      var sendText = document.getElementById("send-text");
      sendText.focus();
      sendText.select();
      sendStatus.className = "";
      sendStatus.textContent = "已聚焦发送正文，确认目标与投递等级后按 Enter 发送";
    } else if (event.altKey && (event.ctrlKey || event.metaKey) && key === "v") {
      event.preventDefault();
      focusLatestRelay();
    } else if (key === "escape" && !ui("options").hidden) {
      closeOptions();
    } else if (key === "escape" && document.activeElement === quickFilter) {
      quickFilter.value = "";
      refreshInboxView();
      quickFilter.blur();
    }
  });

  refresh.addEventListener("click", function () {
    load();
    loadPreferences();
    refreshActiveConversationDetail();
    loadNotices();
    loadRelay();
    loadRelaySettings();
    loadRuntime();
    loadMembers();
    loadAssistant();
    loadInbox();
    loadFiles();
    loadDevices();
    loadFlows();
    loadDirectory();
    loadProjections();
  });
  load();
  loadPreferences();
  loadNotices();
  loadRelay();
  loadRelaySettings();
  loadRuntime();
  loadMembers();
  loadAssistant();
  loadInbox();
  loadFiles();
  loadDevices();
  loadFlows();
  loadDirectory();
  loadProjections();
})();
