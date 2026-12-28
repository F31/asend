  function hostingPost(path, body) {
    return apiRequest(path, {
      method: "POST",
      cache: "no-store",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    }).then(async function (response) {
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        var code = data && data.error && data.error.code ? data.error.code : "HTTP " + response.status;
        var message = data && data.error && data.error.message ? data.error.message : "";
        throw new Error(code + (message ? "：" + message : ""));
      }
      return data;
    });
  }
  function hostingInputValue(id) {
    var node = document.getElementById(id);
    return node ? String(node.value || "").trim() : "";
  }
  function hostingField(id, labelText, placeholder, value, maxLength) {
    var label = el("label", "", labelText + " ");
    var input = el("input");
    input.type = "text";
    input.id = id;
    input.placeholder = placeholder || "";
    input.maxLength = maxLength || 64;
    input.autocomplete = "off";
    if (value) input.value = value;
    label.append(input);
    return label;
  }
  function hostingNumberField(id, labelText, value, min) {
    var label = el("label", "", labelText + " ");
    var input = el("input");
    input.type = "number";
    input.id = id;
    input.min = String(min || 1);
    input.value = String(value);
    label.append(input);
    return label;
  }
  function hostingOptionCheckbox(id, labelText, checked) {
    var label = el("label", "hosting-check");
    var input = el("input");
    input.type = "checkbox";
    input.id = id;
    input.checked = !!checked;
    label.append(input, el("span", "", labelText));
    return label;
  }
  function hostingInitialLocal(field) {
    var candidates = field === "domain"
      ? ["send-local-domain", "runtime-domain", "connect-local-domain"]
      : ["send-local-peer", "runtime-peer", "connect-local-peer"];
    for (var i = 0; i < candidates.length; i++) {
      var node = document.getElementById(candidates[i]);
      if (node && String(node.value || "").trim()) return String(node.value).trim();
    }
    return "";
  }
  function readHostingWizardInputs(wizard) {
    var value = {
      endpoint: hostingInputValue("hosting-endpoint").toLowerCase(),
      serviceDomain: hostingInputValue("hosting-service-domain").toLowerCase(),
      servicePeer: hostingInputValue("hosting-service-peer").toLowerCase(),
      localDomain: hostingInputValue("hosting-local-domain").toLowerCase(),
      localPeer: hostingInputValue("hosting-local-peer").toLowerCase(),
      storageBytes: hostingInputValue("hosting-storage-bytes"),
      retentionMs: hostingInputValue("hosting-retention-ms"),
      filePath: hostingInputValue("hosting-file-path"),
      storage: !!(document.getElementById("hosting-action-storage") && document.getElementById("hosting-action-storage").checked),
      retrieve: !!(document.getElementById("hosting-action-retrieve") && document.getElementById("hosting-action-retrieve").checked),
    };
    if (!HOSTING_HEX32.test(value.endpoint)) throw new Error("设备端点 ID 必须是 64 位十六进制");
    if (!HOSTING_HEX16.test(value.serviceDomain) || !HOSTING_HEX16.test(value.servicePeer)) throw new Error("服务域 ID 与 Peer ID 必须是 32 位十六进制");
    if (!HOSTING_HEX16.test(value.localDomain) || !HOSTING_HEX16.test(value.localPeer)) throw new Error("操作者域 ID 与 Peer ID 必须是 32 位十六进制");
    var storageBytes = Number(value.storageBytes);
    var retentionMs = Number(value.retentionMs);
    if (!Number.isFinite(storageBytes) || storageBytes < 1 || Math.floor(storageBytes) !== storageBytes) throw new Error("存储配额必须是正整数");
    if (!Number.isFinite(retentionMs) || retentionMs < 1 || Math.floor(retentionMs) !== retentionMs) throw new Error("保留期必须是正整数毫秒");
    if (!value.storage) throw new Error("至少选择“存储”服务；取件路径可单独关闭");
    value.storageBytes = storageBytes;
    value.retentionMs = retentionMs;
    value.actions = [];
    if (value.storage) value.actions.push("storage");
    if (value.retrieve) value.actions.push("retrieve");
    return value;
  }
  function hostingSetupKey(conversationId, inputs) {
    return JSON.stringify([conversationId, inputs.endpoint, inputs.serviceDomain, inputs.servicePeer, inputs.localDomain, inputs.localPeer, inputs.storageBytes, inputs.retentionMs, inputs.actions]);
  }
  function hostingProjectionGroupData(wizard) {
    var projection = wizard.health || {};
    var items = Array.isArray(projection.items) ? projection.items : [];
    var grants = Array.isArray(projection.grants) ? projection.grants : [];
    var groupItems = items.filter(function (item) { return item && item.group_id === wizard.conversationId; });
    var activeItem = groupItems.find(function (item) { return item.assignment_state === "ACTIVE" || item.assignment_state === "PREPARING" || item.assignment_state === "DEGRADED"; }) || null;
    var groupGrant = grants.find(function (grant) {
      return grant && grant.kind === "group_delegation" && grant.group_id === wizard.conversationId && (grant.state === "granted" || grant.state === "active");
    }) || null;
    return { items: groupItems, activeItem: activeItem, groupGrant: groupGrant };
  }
  function setHostingFiles101Status(wizard, kind, message) {
    wizard.files101StatusKind = kind || "";
    wizard.files101StatusMessage = message || "";
    var status = document.getElementById("hosting-files101-status");
    if (status) {
      status.className = kind === "error" ? "hosting-status error" : (kind === "ok" ? "hosting-status ok" : "hosting-status");
      status.textContent = message || "";
    }
  }
  function hostingMemberIdentityFromUi() {
    var domain = hostingInputValue("hosting-member-domain").toLowerCase();
    var peer = hostingInputValue("hosting-member-peer").toLowerCase();
    if (!HOSTING_HEX16.test(domain) || !HOSTING_HEX16.test(peer)) throw new Error("成员域 ID 与 Peer ID 必须是 32 位十六进制");
    if (/^0+$/.test(domain) || /^0+$/.test(peer)) throw new Error("成员域 ID 与 Peer ID 不能为全零");
    return { domain: domain, peer: peer };
  }
  function hostingPositiveInteger(raw, label) {
    var value = Number(raw);
    if (!Number.isFinite(value) || value < 1 || Math.floor(value) !== value) throw new Error(label + "必须是正整数");
    return value;
  }
  function renderHostingFiles101(wizard) {
    var objectsBox = document.getElementById("hosting-files101-objects");
    var contributionsBox = document.getElementById("hosting-files101-contributions");
    if (!objectsBox || !contributionsBox) return;
    objectsBox.replaceChildren();
    contributionsBox.replaceChildren();
    if (!wizard.health) return;
    var assignmentStates = {};
    (Array.isArray(wizard.health.items) ? wizard.health.items : []).forEach(function (item) {
      if (item && item.assignment_id) assignmentStates[item.assignment_id] = item.assignment_state || "UNKNOWN";
    });
    var publishedObjects = (Array.isArray(wizard.health.objects) ? wizard.health.objects : []).filter(function (object) {
      return object && object.group_id === wizard.conversationId && object.state === "PUBLISHED";
    });
    var objects = publishedObjects.filter(function (object) {
      return assignmentStates[object.assignment_id] === "ACTIVE";
    });
    var unavailableObjects = publishedObjects.filter(function (object) {
      return assignmentStates[object.assignment_id] !== "ACTIVE";
    });
    var contributions = (Array.isArray(wizard.health.contributions) ? wizard.health.contributions : []).filter(function (contribution) {
      return contribution && contribution.group_id === wizard.conversationId;
    });
    objectsBox.append(el("p", "meta", "可取件对象：" + objects.length + "（仅 ACTIVE 分配下的已发布对象显示保存/协传入口；未发布、撤销、过期或未激活分配不提供入口）"));
    if (!publishedObjects.length) {
      objectsBox.append(el("p", "meta", "本群暂无可取件的已发布对象"));
    }
    objects.forEach(function (object) {
      var card = el("div", "hosting-status-card hosting-object-card");
      card.setAttribute("data-object-id", object.object_id || "");
      var head = el("div", "top");
      head.append(el("strong", "", "对象 " + String(object.object_id || "").slice(0, 12) + " · " + object.state));
      head.append(el("span", "state", "副本 " + object.replica_count));
      card.append(head);
      card.append(el("p", "meta", "大小 " + object.size_bytes + " 字节 · 保留至 " + object.retention_until_ms + " 毫秒时间戳 · 修订 " + object.revision));
      card.append(el("p", "meta", "对象 ID：" + object.object_id));
      var actions = el("div", "hosting-actions");
      var save = el("button", "dialog-primary", "保存到本机");
      save.type = "button";
      save.id = "hosting-save-" + object.object_id;
      save.addEventListener("click", function () { saveHostingObjectFromUi(wizard, object); });
      var contribute = el("button", "dialog-ghost", "允许协传此对象");
      contribute.type = "button";
      contribute.id = "hosting-contribute-enable-" + object.object_id;
      contribute.addEventListener("click", function () { enableHostingContributionFromUi(wizard, object); });
      actions.append(save, contribute);
      card.append(actions);
      objectsBox.append(card);
    });
    unavailableObjects.forEach(function (object) {
      var assignmentState = assignmentStates[object.assignment_id] || "UNKNOWN";
      var card = el("div", "hosting-status-card hosting-object-card hosting-object-unavailable");
      card.setAttribute("data-object-id", object.object_id || "");
      var head = el("div", "top");
      head.append(el("strong", "", "对象 " + String(object.object_id || "").slice(0, 12) + " · " + object.state));
      head.append(el("span", "state", assignmentState));
      card.append(head);
      card.append(el("p", "meta", "大小 " + object.size_bytes + " 字节 · 保留至 " + object.retention_until_ms + " 毫秒时间戳 · 修订 " + object.revision));
      card.append(el("p", "meta", "对象 ID：" + object.object_id));
      card.append(el("p", "hosting-warning", "所属托管分配为 " + assignmentState + "：保存/协传入口已关闭；清理前不会显示为可取件。"));
      objectsBox.append(card);
    });
    contributionsBox.append(el("p", "meta", "成员协传记录：" + contributions.length));
    if (!contributions.length) {
      contributionsBox.append(el("p", "meta", "暂无成员协传记录（下载或保存不会自动开启协传）"));
    }
    contributions.forEach(function (contribution) {
      var card = el("div", "hosting-status-card hosting-contribution-card");
      card.setAttribute("data-contribution-id", contribution.contribution_id || "");
      var head = el("div", "top");
      head.append(el("strong", "", "协传 " + String(contribution.contribution_id || "").slice(0, 12) + " · " + contribution.state));
      head.append(el("span", "state", "修订 " + contribution.revision));
      card.append(head);
      card.append(el("p", "meta", "群组：" + contribution.group_id));
      card.append(el("p", "meta", "对象：" + contribution.object_id));
      card.append(el("p", "meta", "成员：" + contribution.member_domain + " : " + contribution.member_peer));
      card.append(el("p", "meta", "最大带宽：" + contribution.max_bandwidth_bps + " bps · 有效期至：" + contribution.expires_at_ms + " 毫秒时间戳"));
      card.append(el("p", "meta", "已上传：" + contribution.uploaded_bytes + " 字节"));
      if (contribution.state === "EXPIRED") {
        card.append(el("p", "hosting-warning", "协传已过期或随托管撤销/清理失效：保留已上传字节记录，不再接受新上传；不会删除本机原件或已保存副本。"));
      }
      if (contribution.state === "ACTIVE") {
        var actions = el("div", "hosting-actions");
        var stop = el("button", "hosting-danger", "停用协传");
        stop.type = "button";
        stop.id = "hosting-stop-" + contribution.contribution_id;
        stop.addEventListener("click", function () { stopHostingContributionFromUi(wizard, contribution); });
        actions.append(stop);
        card.append(actions);
      }
      contributionsBox.append(card);
    });
  }
  async function saveHostingObjectFromUi(wizard, object) {
    if (wizard.files101Busy) return;
    var identity;
    var fileName;
    try {
      identity = hostingMemberIdentityFromUi();
      fileName = hostingInputValue("hosting-save-filename");
      if (!fileName || fileName === "." || fileName === ".." || fileName.indexOf("/") >= 0 || fileName.indexOf("\\") >= 0 || fileName.length > 255) {
        throw new Error("请填写安全的单文件名（不含路径分隔符）");
      }
    } catch (error) {
      setHostingFiles101Status(wizard, "error", "保存失败：" + (error && error.message ? error.message : "输入无效"));
      return;
    }
    wizard.files101Busy = true;
    setHostingFiles101Status(wizard, "", "保存中：正在经托管取件与真实本地文件提交屏障写入…");
    try {
      var saved = await hostingPost("/api/v1/hosting/objects/save", {
        operation_id: newOperationId(),
        local_domain: identity.domain,
        local_peer: identity.peer,
        object_id: object.object_id,
        file_name: fileName,
      });
      if (saved.state === "SAVED" && saved.member_saved === true && saved.saved_evidence === true && saved.saved_barrier === "FILE_COMMIT_BARRIER_COMPLETED") {
        setHostingFiles101Status(wizard, "ok", "已保存到本机（真实文件提交屏障）：state=SAVED · saved_evidence=是 · delivered_bytes=" + saved.delivered_bytes + " · transfer=" + saved.transfer_id + " · 文件：" + fileName);
      } else {
        setHostingFiles101Status(wizard, "error", "保存未完成：服务未返回真实 SAVED 证据（state=" + String(saved.state || "") + "）");
      }
      wizard.files101Busy = false;
      await loadHostingWizardProjection(wizard);
    } catch (error) {
      wizard.files101Busy = false;
      setHostingFiles101Status(wizard, "error", "保存失败：" + (error && error.message ? error.message : "未知错误"));
    }
  }
  function hostingDefaultContributionExpiry(wizard, object) {
    var defaultExpiry = Number(object.retention_until_ms);
    var data = wizard && wizard.health;
    if (!data || !Array.isArray(data.items) || !Array.isArray(data.grants)) return defaultExpiry;
    var item = data.items.find(function (entry) { return entry.assignment_id === object.assignment_id; });
    if (!item) return defaultExpiry;
    var now = Date.now();
    var active = data.grants.filter(function (grant) {
      var grantNode = grant.node_id || grant.subject_node;
      if (grantNode !== item.node_id) return false;
      if (grant.kind !== "device_allow" && grant.kind !== "group_delegation" && grant.kind !== "runtime_permit") return false;
      if (grant.state !== "granted" && grant.state !== "active") return false;
      if (Number(grant.expires_at_ms) <= now) return false;
      if (grant.kind === "device_allow") return grant.group_id === null || grant.group_id === undefined;
      return grant.group_id === object.group_id;
    });
    if (!active.length) return defaultExpiry;
    var effective = active.reduce(function (earliest, grant) {
      return Math.min(earliest, Number(grant.expires_at_ms));
    }, Number.POSITIVE_INFINITY);
    return Math.min(defaultExpiry, effective);
  }
  async function enableHostingContributionFromUi(wizard, object) {
    if (wizard.files101Busy) return;
    var identity;
    var bandwidth;
    var expiresAtMs;
    try {
      identity = hostingMemberIdentityFromUi();
      var consent = !!(document.getElementById("hosting-contribute-consent") && document.getElementById("hosting-contribute-consent").checked);
      if (!consent) throw new Error("需先勾选设备所有者明确同意；成员协传默认关闭，不勾选不会发起");
      bandwidth = hostingPositiveInteger(hostingInputValue("hosting-contribute-bandwidth"), "协传最大带宽");
      var expiryRaw = hostingInputValue("hosting-contribute-expiry-ms");
      expiresAtMs = expiryRaw ? hostingPositiveInteger(expiryRaw, "协传到期时间戳") : hostingDefaultContributionExpiry(wizard, object);
    } catch (error) {
      setHostingFiles101Status(wizard, "error", "启用协传失败：" + (error && error.message ? error.message : "输入无效"));
      return;
    }
    wizard.files101Busy = true;
    setHostingFiles101Status(wizard, "", "协传启用中：登记成员、对象、最大带宽与有效期…");
    try {
      var contribution = await hostingPost("/api/v1/hosting/contributions", {
        operation_id: newOperationId(),
        local_domain: identity.domain,
        local_peer: identity.peer,
        object_id: object.object_id,
        device_owner_consent: true,
        max_bandwidth_bps: bandwidth,
        expires_at_ms: expiresAtMs,
      });
      setHostingFiles101Status(wizard, "ok", "成员协传已启用：state=" + contribution.state + " · revision=" + contribution.revision + " · 最大带宽=" + contribution.max_bandwidth_bps + " bps · 到期=" + contribution.expires_at_ms + " · 已上传=" + contribution.uploaded_bytes + " 字节");
      wizard.files101Busy = false;
      await loadHostingWizardProjection(wizard);
    } catch (error) {
      wizard.files101Busy = false;
      setHostingFiles101Status(wizard, "error", "启用协传失败：" + (error && error.message ? error.message : "未知错误"));
    }
  }
  async function stopHostingContributionFromUi(wizard, contribution) {
    if (wizard.files101Busy) return;
    var identity;
    try {
      identity = hostingMemberIdentityFromUi();
    } catch (error) {
      setHostingFiles101Status(wizard, "error", "停用失败：" + (error && error.message ? error.message : "输入无效"));
      return;
    }
    wizard.files101Busy = true;
    setHostingFiles101Status(wizard, "", "停用中：停止新许可与新增提交…");
    try {
      var stopped = await hostingPost("/api/v1/hosting/contributions/stop", {
        operation_id: newOperationId(),
        local_domain: identity.domain,
        local_peer: identity.peer,
        contribution_id: contribution.contribution_id,
        expected_revision: contribution.revision,
      });
      setHostingFiles101Status(wizard, "ok", "成员协传已停用：state=" + stopped.state + " · uploaded_bytes=" + stopped.uploaded_bytes + " 字节；上传记录保留，不会删除本机原件或已保存副本。");
      wizard.files101Busy = false;
      await loadHostingWizardProjection(wizard);
    } catch (error) {
      wizard.files101Busy = false;
      setHostingFiles101Status(wizard, "error", "停用失败：" + (error && error.message ? error.message : "未知错误"));
    }
  }
  function renderHostingExisting(wizard) {
    var container = document.getElementById("hosting-existing");
    if (!container) return;
    container.replaceChildren();
    var projection = wizard.health;
    if (!projection) {
      container.append(el("p", "meta", "托管状态尚未读取"));
      return;
    }
    var data = hostingProjectionGroupData(wizard);
    container.append(el("p", "meta", "当前状态：" + projection.state + " · " + projection.reason_code + " · 全局可用=" + (projection.available ? "是" : "否")));
    if (!data.items.length) {
      container.append(el("p", "meta", "本群当前没有托管分配"));
    } else {
      data.items.forEach(function (item) {
        var box = el("div", "hosting-status-card");
        box.setAttribute("data-assignment-id", item.assignment_id || "");
        var head = el("div", "top");
        head.append(el("strong", "", "分配 " + String(item.assignment_id || "").slice(0, 12) + " · " + item.assignment_state + " · 修订 " + item.revision));
        head.append(el("span", "state", item.available ? "检查通过" : "未完全通过"));
        box.append(head);
        box.append(el("p", "meta", "健康：" + item.health + " · 写代次 " + item.writer_generation + " · 配额 " + item.quota_bytes + " 字节"));
        var checks = el("div", "hosting-checks");
        var grid = item.checks || {};
        Object.keys(HOSTING_CHECK_LABELS).forEach(function (key) {
          var check = grid[key] || { state: "unknown", reason_code: "UNKNOWN" };
          var row = el("span", "hosting-check-result hosting-state-" + check.state);
          row.setAttribute("data-check", key);
          row.textContent = HOSTING_CHECK_LABELS[key] + "：" + check.state + "（" + check.reason_code + "）";
          checks.append(row);
        });
        box.append(checks);
        if (Array.isArray(item.reason_codes) && item.reason_codes.length) {
          box.append(el("p", "meta", "原因码：" + item.reason_codes.join("、")));
        }
        container.append(box);
      });
    }
    if (data.groupGrant) {
      container.append(el("p", "meta", "群委派：" + String(data.groupGrant.grant_id).slice(0, 12) + " · " + data.groupGrant.state + " · 修订 " + data.groupGrant.revision));
    }
    var buttons = el("div", "hosting-actions");
    var refresh = el("button", "dialog-ghost", "刷新状态");
    refresh.type = "button";
    refresh.id = "hosting-refresh";
    refresh.addEventListener("click", function () { loadHostingWizardProjection(wizard); });
    buttons.append(refresh);
    if (data.groupGrant || data.items.some(function (item) { return item.assignment_state === "REVOKED" || item.assignment_state === "EXPIRED"; })) {
      var revoke = el("button", "hosting-danger", "撤销群托管");
      revoke.type = "button";
      revoke.id = "hosting-revoke";
      revoke.disabled = !!wizard.revoking;
      revoke.addEventListener("click", function () { revokeHostingWizard(wizard); });
      buttons.append(revoke);
    }
    container.append(buttons);
  }
  function updateHostingPreviewState(wizard) {
    var options = document.getElementById("hosting-options-form");
    var preview = document.getElementById("hosting-preview-box");
    if (options) options.hidden = wizard.stage === "preview" || wizard.stage === "running" || wizard.stage === "done" || wizard.stage === "error";
    if (preview) preview.hidden = wizard.stage === "options";
  }
  function showHostingPreview(wizard) {
    var inputs;
    try {
      inputs = readHostingWizardInputs(wizard);
    } catch (error) {
      setHostingStatus(wizard, "error", error && error.message ? error.message : "选项无效");
      return;
    }
    wizard.inputs = inputs;
    wizard.stage = "preview";
    var setupKey = hostingSetupKey(wizard.conversationId, inputs);
    if (!wizard.pending || wizard.pending.setupKey !== setupKey) {
      var now = Date.now();
      wizard.pending = {
        setupKey: setupKey,
        baseOp: newOperationId(),
        expiresAtMs: now + inputs.retentionMs,
        leaseUntilMs: now + inputs.retentionMs,
        filePath: inputs.filePath,
        importAttempt: 0,
      };
    } else {
      wizard.pending.filePath = inputs.filePath;
    }
    var box = document.getElementById("hosting-preview-box");
    if (!box) return;
    box.replaceChildren();
    var title = "确认托管预览";
    box.append(el("h4", "", title));
    var summary = el("div", "hosting-preview-list");
    summary.append(el("p", "meta", "群：" + wizard.conversationTitle + "（显示名未验证）· " + wizard.conversationId));
    summary.append(el("p", "meta", "设备端点：" + inputs.endpoint));
    summary.append(el("p", "meta", "服务主体：" + inputs.serviceDomain + " : " + inputs.servicePeer));
    summary.append(el("p", "meta", "本机操作者：" + inputs.localDomain + " : " + inputs.localPeer));
    summary.append(el("p", "meta", "允许服务：" + (inputs.storage ? "存储" : "") + (inputs.storage && inputs.retrieve ? "、" : "") + (inputs.retrieve ? "取件路径" : "") + "（默认不开放第三方上传、中继或公网入口）"));
    summary.append(el("p", "meta", "存储配额：" + inputs.storageBytes + " 字节 · 保留期：" + inputs.retentionMs + " 毫秒"));
    summary.append(el("p", "meta", "资料范围：" + (inputs.filePath ? ("仅导入所选单文件：" + inputs.filePath) : "不迁移任何文件；仅建立节点、设备许可、群委派、运行许可、分配与租约")));
    summary.append(el("p", "hosting-warning", "不会自动迁走私聊、旧附件或整个群；不会自动改用其他来源；完成检查以真实服务返回为准，未验证项不会显示为可用。"));
    box.append(summary);
    var actions = el("div", "hosting-actions");
    var back = el("button", "dialog-ghost", "返回修改");
    back.type = "button";
    back.id = "hosting-back";
    back.addEventListener("click", function () {
      if (wizard.stage === "running") return;
      wizard.stage = "options";
      wizard.error = "";
      updateHostingPreviewState(wizard);
      setHostingStatus(wizard, "", "已返回修改；预览没有写入任何托管记录");
    });
    var confirm = el("button", "dialog-primary", "确认开通托管");
    confirm.type = "button";
    confirm.id = "hosting-confirm";
    confirm.addEventListener("click", function () { runHostingConfirm(wizard); });
    actions.append(back, confirm);
    box.append(actions);
    updateHostingPreviewState(wizard);
    setHostingStatus(wizard, "", "预览已生成，尚未写入；请核对后点击“确认开通托管”");
  }
  function setHostingStatus(wizard, kind, message) {
    wizard.statusKind = kind || "";
    wizard.statusMessage = message || "";
    var status = document.getElementById("hosting-status");
    if (status) {
      status.className = kind === "error" ? "hosting-status error" : (kind === "ok" ? "hosting-status ok" : "hosting-status");
      status.textContent = message || "";
    }
  }
  function setHostingActionButtons(wizard) {
    var back = document.getElementById("hosting-back");
    var confirm = document.getElementById("hosting-confirm");
    var retry = document.getElementById("hosting-retry");
    if (back) back.disabled = wizard.stage === "running";
    if (confirm) confirm.disabled = wizard.stage === "running";
    if (retry) retry.disabled = wizard.stage === "running";
  }
  async function runHostingConfirm(wizard) {
    if (!wizard.pending || !wizard.inputs) return;
    wizard.stage = "running";
    wizard.error = "";
    updateHostingPreviewState(wizard);
    setHostingActionButtons(wizard);
    var oldRetry = document.getElementById("hosting-retry");
    if (oldRetry) oldRetry.remove();
    var inputs = wizard.inputs;
    var pending = wizard.pending;
    var base = pending.baseOp;
    var result = wizard.result || {};
    try {
      setHostingStatus(wizard, "", "确认中：登记设备节点…");
      var node = await hostingPost("/api/v1/hosting/nodes", {
        operation_id: base + "-node",
        local_domain: inputs.localDomain,
        local_peer: inputs.localPeer,
        endpoint_id: inputs.endpoint,
        service_domain: inputs.serviceDomain,
        service_peer: inputs.servicePeer,
        provider_kind: "self_hosted",
        tenant_id: null,
        instance_generation: 1,
        capabilities: inputs.actions,
      });
      result.nodeId = node.node_id;
      setHostingStatus(wizard, "", "确认中：登记设备许可与群委派…");
      var device = await hostingPost("/api/v1/hosting/grants/device", {
        operation_id: base + "-device",
        local_domain: inputs.localDomain,
        local_peer: inputs.localPeer,
        node_id: node.node_id,
        actions: inputs.actions,
        storage_limit_bytes: inputs.storageBytes,
        bandwidth_limit_bps: 1000000,
        retention_ms: inputs.retentionMs,
        expires_at_ms: pending.expiresAtMs,
        device_generation: 1,
      });
      var group = await hostingPost("/api/v1/hosting/grants/group", {
        operation_id: base + "-group",
        local_domain: inputs.localDomain,
        local_peer: inputs.localPeer,
        group_id: wizard.conversationId,
        node_id: node.node_id,
        actions: inputs.actions,
        storage_limit_bytes: inputs.storageBytes,
        bandwidth_limit_bps: 1000000,
        retention_ms: inputs.retentionMs,
        expires_at_ms: pending.expiresAtMs,
        device_generation: 1,
      });
      result.deviceGrantId = device.grant_id;
      result.groupGrantId = group.grant_id;
      result.groupGrantRevision = group.revision;
      setHostingStatus(wizard, "", "确认中：签发运行许可与创建分配…");
      var permit = await hostingPost("/api/v1/hosting/permits", {
        operation_id: base + "-permit",
        local_domain: inputs.localDomain,
        local_peer: inputs.localPeer,
        node_id: node.node_id,
        group_id: wizard.conversationId,
        device_grant_id: device.grant_id,
        group_grant_id: group.grant_id,
        expected_device_revision: device.revision,
        expected_group_revision: group.revision,
        expected_device_generation: 1,
        expected_instance_generation: node.instance_generation,
        expires_at_ms: pending.expiresAtMs,
      });
      var assignment = await hostingPost("/api/v1/hosting/assignments", {
        operation_id: base + "-assignment",
        local_domain: inputs.localDomain,
        local_peer: inputs.localPeer,
        permit_id: permit.grant_id,
      });
      result.assignmentId = assignment.assignment_id;
      setHostingStatus(wizard, "", "确认中：获取单写租约…");
      var lease = await hostingPost("/api/v1/hosting/leases", {
        operation_id: base + "-lease",
        local_domain: inputs.localDomain,
        local_peer: inputs.localPeer,
        assignment_id: assignment.assignment_id,
        lease_until_ms: pending.leaseUntilMs,
      });
      result.leaseId = lease.lease.lease_id;
      result.assignmentRevision = lease.assignment.revision;
      result.writerGeneration = lease.assignment.writer_generation;
      result.objectId = null;
      if (inputs.filePath) {
        if (!pending.filePath) pending.filePath = inputs.filePath;
        pending.importAttempt += 1;
        setHostingStatus(wizard, "", "确认中：复制并校验所选文件…");
        var imported = await hostingPost("/api/v1/hosting/objects/import", {
          operation_id: base + "-import-" + pending.importAttempt,
          local_domain: inputs.localDomain,
          local_peer: inputs.localPeer,
          assignment_id: assignment.assignment_id,
          lease_id: lease.lease.lease_id,
          writer_generation: lease.assignment.writer_generation,
          source_path: inputs.filePath,
          retention_ms: inputs.retentionMs,
        });
        result.objectId = imported.object_id;
      }
      wizard.result = result;
      wizard.stage = "done";
      wizard.pending = null;
      updateHostingPreviewState(wizard);
      setHostingActionButtons(wizard);
      var doneText = "托管配置已生效" + (result.objectId ? "，所选文件已发布为 PUBLISHED（副本已校验）" : "；未选择文件，未迁移任何旧附件或私聊内容") + "。请查看下方真实完成检查；未授权/未验证项不会显示为健康。";
      setHostingStatus(wizard, "ok", doneText);
      var doneBox = document.getElementById("hosting-preview-box");
      if (doneBox) {
        doneBox.replaceChildren();
        doneBox.append(el("h4", "", "开通结果"));
        doneBox.append(el("p", "meta", doneText));
        doneBox.append(el("p", "meta", "分配 " + String(result.assignmentId) + " · 租约 " + String(result.leaseId) + (result.objectId ? " · 对象 " + result.objectId : "")));
        var doneActions = el("div", "hosting-actions");
        var close = el("button", "dialog-primary", "完成并查看状态");
        close.type = "button";
        close.id = "hosting-done";
        close.addEventListener("click", function () { loadHostingWizardProjection(wizard); });
        doneActions.append(close);
        doneBox.append(doneActions);
      }
      await loadHostingWizardProjection(wizard);
    } catch (error) {
      wizard.stage = "error";
      wizard.error = error && error.message ? error.message : "未知错误";
      updateHostingPreviewState(wizard);
      setHostingActionButtons(wizard);
      setHostingStatus(wizard, "error", "开通失败：" + wizard.error + "（未完成的步骤不会显示为已生效；可重试）");
      var box = document.getElementById("hosting-preview-box");
      if (box) {
        box.replaceChildren();
        box.append(el("h4", "", "开通未完成"));
        box.append(el("p", "hosting-warning", "已完成的步骤保留真实记录；失败步骤未声称成功。修正原因后可重试，同一操作 ID 会幂等重放。"));
        var actions = el("div", "hosting-actions");
        var back = el("button", "dialog-ghost", "返回修改");
        back.type = "button";
        back.id = "hosting-back";
        back.addEventListener("click", function () {
          wizard.stage = "options";
          updateHostingPreviewState(wizard);
          setHostingStatus(wizard, "", "已返回修改");
        });
        var retry = el("button", "dialog-primary", "重试确认");
        retry.type = "button";
        retry.id = "hosting-retry";
        retry.addEventListener("click", function () { runHostingConfirm(wizard); });
        actions.append(back, retry);
        box.append(actions);
      }
      await loadHostingWizardProjection(wizard);
    }
  }
  async function revokeHostingWizard(wizard) {
    if (wizard.revoking) return;
    var inputs;
    try {
      inputs = wizard.inputs || readHostingWizardInputs(wizard);
    } catch (error) {
      setHostingStatus(wizard, "error", "撤销前请填写有效本机操作者域/Peer：" + (error && error.message ? error.message : "选项无效"));
      return;
    }
    var data = hostingProjectionGroupData(wizard);
    var localDomain = inputs.localDomain;
    var localPeer = inputs.localPeer;
    var targetGrant = data.groupGrant;
    var targetItems = data.items.filter(function (item) { return item.assignment_state === "REVOKED" || item.assignment_state === "ACTIVE" || item.assignment_state === "PREPARING" || item.assignment_state === "DEGRADED"; });
    if (!targetGrant && !targetItems.length) {
      setHostingStatus(wizard, "", "当前没有可撤销的群托管配置");
      return;
    }
    wizard.revoking = true;
    renderHostingExisting(wizard);
    try {
      setHostingStatus(wizard, "", "撤销中：停止新许可与新增提交…");
      if (targetGrant) {
        await hostingPost("/api/v1/hosting/grants/revoke", {
          operation_id: newOperationId(),
          local_domain: localDomain,
          local_peer: localPeer,
          grant_id: targetGrant.grant_id,
          expected_revision: targetGrant.revision,
        });
      } else {
        for (var i = 0; i < targetItems.length; i++) {
          await hostingPost("/api/v1/hosting/assignments/revoke", {
            operation_id: newOperationId(),
            local_domain: localDomain,
            local_peer: localPeer,
            assignment_id: targetItems[i].assignment_id,
            expected_revision: targetItems[i].revision,
          });
        }
      }
      await loadHostingWizardProjection(wizard);
      var after = hostingProjectionGroupData(wizard);
      var revokedItems = after.items.filter(function (item) { return item.assignment_state === "REVOKED" || item.assignment_state === "EXPIRED"; });
      var stopped = 0;
      var removed = 0;
      var erased = 0;
      for (var j = 0; j < revokedItems.length; j++) {
        var cleanup = await hostingPost("/api/v1/hosting/cleanup", {
          operation_id: newOperationId(),
          local_domain: localDomain,
          local_peer: localPeer,
          assignment_id: revokedItems[j].assignment_id,
        });
        stopped += Number(cleanup.objects_stopped || 0);
        removed += Number(cleanup.replicas_marked_removed || 0);
        erased += Number(cleanup.controlled_replicas_erased || 0);
      }
      wizard.revoking = false;
      setHostingStatus(wizard, "ok", "已撤销群委派与相关分配，停止签发新许可与新增提交；清理登记了 " + stopped + " 个对象、移除 " + removed + " 条受控副本记录、确认清除 " + erased + " 个受控内容副本，但 complete=false、user_local_copies_removed=false：未验证或声称删除用户本地/其他设备副本。");
      await loadHostingWizardProjection(wizard);
    } catch (error) {
      wizard.revoking = false;
      setHostingStatus(wizard, "error", "撤销失败：" + (error && error.message ? error.message : "未知错误"));
      await loadHostingWizardProjection(wizard);
    }
  }
  async function loadHostingWizardProjection(wizard) {
    try {
      var response = await apiRequest("/api/v1/hosting", { cache: "no-store" });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      wizard.health = data;
      renderHostingExisting(wizard);
      renderHostingFiles101(wizard);
      if (!wizard.files101StatusMessage) {
        setHostingFiles101Status(wizard, "", "已读取真实对象与协传记录；下载或保存不会自动开启协传");
      }
      if (!wizard.statusMessage) {
        setHostingStatus(wizard, "", "已读取真实托管状态；无证据项保持未知/不可用");
      } else if (wizard.stage === "options" && wizard.statusKind === "error" && wizard.statusMessage.indexOf("读取") >= 0) {
        setHostingStatus(wizard, "", "已读取真实托管状态");
      }
    } catch (error) {
      setHostingStatus(wizard, "error", "托管状态读取失败：" + (error && error.message ? error.message : "未知错误"));
    }
  }
  function openHostingWizard(conversation, opener) {
    if (!conversation) return;
    var wizard = {
      conversationId: conversation.conversation_id,
      conversationTitle: conversation.title || "未命名群组",
      stage: "options",
      health: null,
      inputs: null,
      pending: null,
      result: null,
      revoking: false,
      files101Busy: false,
      files101StatusKind: "",
      files101StatusMessage: "",
      statusKind: "",
      statusMessage: "",
    };
    hostingWizardState = wizard;
    openDialog({
      title: "群组托管",
      returnFocus: opener || document.activeElement,
      initialFocusId: "hosting-endpoint",
      build: function (body) {
        var wrap = el("div", "hosting-wizard");
        wrap.id = "hosting-wizard";
        wrap.setAttribute("data-conversation-id", wizard.conversationId);
        var status = el("p", "hosting-status", "读取托管状态中…");
        status.id = "hosting-status";
        status.setAttribute("role", "status");
        wrap.append(status);

        var form = el("div", "hosting-form");
        form.id = "hosting-options-form";
        form.append(
          hostingField("hosting-endpoint", "设备端点 ID（64 位十六进制）", "64 位十六进制端点 ID", "", 64),
          hostingField("hosting-service-domain", "服务域 ID（32 位十六进制）", "服务主体域 ID", "", 32),
          hostingField("hosting-service-peer", "服务 Peer ID（32 位十六进制）", "服务主体 Peer ID", "", 32),
          hostingField("hosting-local-domain", "操作者域 ID（32 位十六进制）", "当前本机成员域 ID", hostingInitialLocal("domain"), 32),
          hostingField("hosting-local-peer", "操作者 Peer ID（32 位十六进制）", "当前本机成员 Peer ID", hostingInitialLocal("peer"), 32),
          hostingNumberField("hosting-storage-bytes", "存储配额（字节）", 4096, 1),
          hostingNumberField("hosting-retention-ms", "保留期（毫秒）", 600000, 1),
          hostingField("hosting-file-path", "本机文件路径（可选，仅导入此单文件）", "留空则只配置托管服务，不迁移文件", "", 4096)
        );
        var checks = el("div", "hosting-option-checks");
        checks.append(
          hostingOptionCheckbox("hosting-action-storage", "允许提供存储服务", true),
          hostingOptionCheckbox("hosting-action-retrieve", "允许取件路径", true)
        );
        form.append(checks);
        form.append(el("p", "hosting-warning", "默认仅本机/受控托管：不自动迁移私聊、旧附件或整群；不默认开放第三方上传、中继或公网入口；不会自动接管。"));
        var optionActions = el("div", "hosting-actions");
        var preview = el("button", "dialog-primary", "预览影响");
        preview.type = "button";
        preview.id = "hosting-preview-button";
        preview.addEventListener("click", function () { showHostingPreview(wizard); });
        var cancel = el("button", "dialog-ghost", "取消");
        cancel.type = "button";
        cancel.id = "hosting-cancel-button";
        cancel.addEventListener("click", function () { closeDialog(true); });
        optionActions.append(cancel, preview);
        form.append(optionActions);
        wrap.append(form);

        var previewBox = el("div", "hosting-preview-box");
        previewBox.id = "hosting-preview-box";
        previewBox.hidden = true;
        wrap.append(previewBox);

        var existing = el("div", "hosting-existing");
        existing.id = "hosting-existing";
        wrap.append(existing);

        var files101 = el("div", "hosting-files101");
        files101.id = "hosting-files101";
        files101.append(el("h4", "", "成员取件与本地保存 / 成员协传"));
        var files101Form = el("div", "hosting-form hosting-files101-form");
        files101Form.append(
          hostingField("hosting-member-domain", "成员域 ID（32 位十六进制）", "取件/协传成员域 ID", hostingInitialLocal("domain"), 32),
          hostingField("hosting-member-peer", "成员 Peer ID（32 位十六进制）", "取件/协传成员 Peer ID", hostingInitialLocal("peer"), 32),
          hostingField("hosting-save-filename", "保存到本机的文件名（单文件名）", "例如 hosted-download.bin", "hosted-download.bin", 255),
          hostingNumberField("hosting-contribute-bandwidth", "协传最大带宽（bps）", 100000, 1),
          hostingField("hosting-contribute-expiry-ms", "协传到期时间戳（毫秒，留空使用对象保留期与有效授权最早到期的较小值）", "留空=对象保留期/有效授权最早到期", "", 20),
          hostingOptionCheckbox("hosting-contribute-consent", "我作为设备所有者明确同意为所选对象提供成员协传（默认关闭，不勾选不会发起）", false)
        );
        files101.append(files101Form);
        var files101Status = el("p", "hosting-status", "读取对象与协传记录中…");
        files101Status.id = "hosting-files101-status";
        files101Status.setAttribute("role", "status");
        files101.append(files101Status);
        files101.append(el("p", "hosting-warning", "下载或保存不会自动开启成员供源/协传；启用协传必须显式勾选设备所有者同意并展示群组、对象、最大带宽、有效期与已上传字节；停用只停止新许可与新增提交，不删除个人原件或已保存副本。"));
        var files101Objects = el("div", "hosting-files101-list");
        files101Objects.id = "hosting-files101-objects";
        var files101Contributions = el("div", "hosting-files101-list");
        files101Contributions.id = "hosting-files101-contributions";
        files101.append(files101Objects, files101Contributions);
        wrap.append(files101);

        body.append(wrap);
        loadHostingWizardProjection(wizard);
      },
    });
  }
  function openGroupManageDialog(opener) {
    if (!active) return;
    const c = active;
    const detail = c.detail || {};
    const caps = detail.capabilities || {};
    const members = Array.isArray(detail.members) ? detail.members : [];
    const revokedCount = members.filter(function (member) { return member && member.revoked; }).length;
    const notices = Array.isArray(detail.notices) ? detail.notices : [];
    const latest = pickLatestNotice(notices);
    const titleAllowed = caps.group_title !== false;
    const membersAllowed = caps.group_members !== false;
    const noticesAllowed = caps.conversation_notices !== false;
    openDialog({
      title: "群管理",
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) {
        body.append(
          dialogAction({
            id: "manage-title",
            icon: "SquarePen",
            title: "群名称",
            subtitle: titleAllowed ? (c.title ? ("本机名称 · 未验证 · " + c.title) : "未设置 · 当前使用短标识") : "当前会话未开放群名称",
            disabled: !titleAllowed,
            unavailable: !titleAllowed,
            unavailableLabel: "未开放",
            onClick: function () { openGroupTitleDialog(c, opener || document.activeElement); },
          }),
          dialogAction({
            id: "manage-members",
            icon: "Users",
            title: "成员与权限",
            subtitle: membersAllowed ? (members.length + " 位成员" + (revokedCount ? " · " + revokedCount + " 位已撤销" : "")) : "当前会话未开放成员信息",
            disabled: !membersAllowed,
            unavailable: !membersAllowed,
            unavailableLabel: "未开放",
            onClick: function () { openMembersDialog(); },
          }),
          dialogAction({
            id: "manage-notices",
            icon: "Megaphone",
            title: "群公告",
            subtitle: noticesAllowed ? (latest ? ("第 " + latest.version + " 版 · " + (latest.needs_acknowledgement ? "待我确认" : "已确认")) : "暂无群公告") : "当前会话未开放群公告",
            disabled: !noticesAllowed,
            unavailable: !noticesAllowed,
            unavailableLabel: "未开放",
            onClick: function () { openNoticeDialog(latest ? latest.notice_id : null); },
          }),
          dialogAction({
            id: "manage-publish",
            icon: "SquarePen",
            title: "发布或更正公告",
            subtitle: noticesAllowed ? "前往通知中心填写公告 ID 与正文" : "当前会话未开放群公告",
            disabled: !noticesAllowed,
            unavailable: !noticesAllowed,
            unavailableLabel: "未开放",
            onClick: function () { openNoticeEditorDialog(latest, c, opener || document.activeElement); },
          }),
          dialogAction({
            id: "manage-hosting",
            icon: "MonitorCheck",
            title: "群组托管",
            subtitle: "自托管选项、预览、确认、完成检查与撤销",
            onClick: function () { openHostingWizard(c, opener || document.activeElement); },
          })
        );
      },
    });
  }
