  async function saveContact(profile, displayName) {
    var response = await apiRequest("/api/v1/contacts/" + profile.domain_id + "/" + profile.peer_id, {
      method: "PUT",
      cache: "no-store",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ display_name: displayName }),
    });
    var data = await response.json().catch(function () { return null; });
    if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
    return data && data.contact ? data.contact : null;
  }
  function contactForm(profile) {
    var label = el("label", "", "联系人备注 ");
    var input = el("input", "");
    input.type = "text";
    input.maxLength = 64;
    input.value = profile.display_name || "";
    input.placeholder = "仅本机可见";
    var save = el("button", "", "保存备注");
    save.type = "button";
    var status = el("span", "meta", "");
    save.addEventListener("click", async function () {
      status.className = "meta";
      status.textContent = "保存中…";
      try {
        var saved = await saveContact(profile, input.value.trim() || null);
        var displayName = saved ? saved.display_name : (input.value.trim() || null);
        [active].concat(threads).forEach(function (item) {
          if (!item) return;
          (item.participants || []).forEach(function (p) {
            if (p.domain_id === profile.domain_id && p.peer_id === profile.peer_id) p.display_name = displayName;
          });
          if (item.detail && Array.isArray(item.detail.participants)) {
            item.detail.participants.forEach(function (p) {
              if (p.domain_id === profile.domain_id && p.peer_id === profile.peer_id) p.display_name = displayName;
            });
          }
        });
        status.className = "meta";
        status.textContent = "已保存备注";
        drawThread();
        applyQuickFilter();
      } catch (error) {
        status.className = "error";
        status.textContent = "保存失败：" + (error && error.message ? error.message : "未知错误");
      }
    });
    label.append(input);
    return [label, save, status];
  }
  function addClass(node, cls) {
    if (!node) return node;
    const current = String(node.className || "").split(/\s+/).filter(function (item) { return item; });
    if (current.indexOf(cls) < 0) current.push(cls);
    node.className = current.join(" ");
    return node;
  }
  function isInfoPanelVisible() {
    const panel = document.getElementById("thread-info");
    if (!panel) return false;
    if (typeof panel.getBoundingClientRect === "function") {
      const rect = panel.getBoundingClientRect();
      if (rect && rect.width > 0 && rect.height > 0) {
        if (typeof window.getComputedStyle === "function") return window.getComputedStyle(panel).display !== "none";
        return true;
      }
      if (rect && rect.width > 0) return true;
    }
    return !!panel.offsetWidth;
  }
  function setInfoPanel(open, restoreFocus) {
    const app = ui("app");
    if (app) app.setAttribute("data-info", open ? "open" : "closed");
    const toggle = document.getElementById("toggle-info");
    if (toggle) toggle.setAttribute("aria-expanded", String(!!open));
    if (!open && restoreFocus && toggle && typeof toggle.focus === "function") toggle.focus({ preventScroll: true });
  }
  async function openFileTask(transferId) {
    showPage("files");
    if (filesEl.querySelectorAll) {
      Array.prototype.forEach.call(filesEl.querySelectorAll(".file-task"), function (card) {
        card.className = String(card.className || "").split(/\s+/).filter(function (item) { return item && item !== "selected"; }).join(" ");
      });
    }
    if (!fileTasks.has(transferId) && !(active && active.detail && active.detail.files && Array.isArray(active.detail.files.items) && active.detail.files.items.some(function (item) { return item.transfer_id === transferId; }))) {
      await loadFiles();
    }
    let card = null;
    if (filesEl.querySelector) card = filesEl.querySelector('.file-task[data-transfer-id="' + transferId + '"]');
    if (!card && Array.isArray(filesEl.children)) {
      card = filesEl.children.find(function (child) { return child && typeof child.getAttribute === "function" && child.getAttribute("data-transfer-id") === transferId; }) || null;
    }
    if (!card) {
      if (filesMessage) {
        filesMessage.className = "error";
        filesMessage.textContent = "未找到对应的文件任务：" + String(transferId || "").slice(0, 12);
      }
      return;
    }
    addClass(card, "selected");
    if (typeof card.scrollIntoView === "function") card.scrollIntoView({ block: "center" });
    if (typeof card.focus === "function") card.focus({ preventScroll: true });
    if (filesMessage) {
      filesMessage.className = "";
      filesMessage.textContent = "已定位文件任务：" + String(transferId || "").slice(0, 12);
    }
  }
  function isGroupConversation(c) {
    return !!(c && (c.kind === "group" || (c.detail && c.detail.kind === "group")));
  }
  const AVATAR_PALETTE = ["#c6d9fd", "#ffddb9", "#e8ddff", "#bdded2", "#fdd4be", "#daebbd", "#efdcbd", "#e0d9ff", "#f3d2d4"];
  function profilePresentation(profile, fallbackId) {
    const name = profile && typeof profile.display_name === "string" ? profile.display_name.trim() : "";
    const avatar = (profile && profile.avatar) || {};
    const rawId = (profile && (profile.peer_id || profile.domain_id)) || fallbackId || "?";
    let initials = avatar.initials || name || rawId;
    initials = Array.from(String(initials)).slice(0, 2).join("");
    const seed = String(avatar.seed || rawId);
    let sum = 0;
    for (let i = 0; i < seed.length; i += 1) sum += seed.charCodeAt(i);
    return {
      kind: "contact",
      title: name || ("成员 " + (shortId(rawId, 8) || String(rawId).slice(0, 8))),
      initials: initials || "?",
      color: AVATAR_PALETTE[sum % AVATAR_PALETTE.length],
    };
  }
  const MEMBER_EFFECTIVE_LABELS = { allow: "允许", deny: "拒绝", inherit: "继承" };
  const MEMBER_REASON_LABELS = {
    no_rule: "未配置规则，继承默认",
    explicit: "显式规则",
    expired: "规则已过期，继承默认",
    member_revoked: "成员已撤销",
  };
  function memberEffectiveInfo(member) {
    const eff = member && member.effective;
    const value = eff && typeof eff === "object" ? eff.effective : (typeof eff === "string" ? eff : "inherit");
    const reason = eff && typeof eff === "object" ? eff.reason : ((member && member.reason) || "");
    const expired = !!(member && (member.expired || (eff && eff.expired)));
    const label = member && member.revoked ? "已撤销" : (MEMBER_EFFECTIVE_LABELS[value] || value || "未知");
    return { value: value || "inherit", reason: reason || "", expired: expired, label: label, reasonLabel: MEMBER_REASON_LABELS[reason] || reason || "服务端未说明" };
  }
  function pickLatestNotice(notices) {
    const list = Array.isArray(notices) ? notices.slice() : [];
    if (!list.length) return null;
    list.sort(function (a, b) {
      const pendingDiff = (b.needs_acknowledgement ? 1 : 0) - (a.needs_acknowledgement ? 1 : 0);
      if (pendingDiff !== 0) return pendingDiff;
      return Number(b.updated_ms || 0) - Number(a.updated_ms || 0);
    });
    return list[0];
  }
  function pendingNoticeFor(c) {
    if (!isGroupConversation(c) || !c.detail || !Array.isArray(c.detail.notices)) return null;
    const pending = c.detail.notices.filter(function (notice) { return notice && notice.needs_acknowledgement; });
    if (!pending.length) return null;
    pending.sort(function (a, b) { return Number(b.updated_ms || 0) - Number(a.updated_ms || 0); });
    return pending[0];
  }
  function renderNoticeStrip() {
    const strip = document.getElementById("notice-strip");
    if (!strip) return;
    const notice = pendingNoticeFor(active);
    if (!notice) {
      strip.hidden = true;
      strip.replaceChildren();
      strip.removeAttribute("data-notice-id");
      strip.removeAttribute("data-version");
      return;
    }
    strip.replaceChildren();
    strip.setAttribute("data-notice-id", notice.notice_id);
    strip.setAttribute("data-version", String(notice.version));
    const icon = el("span", "notice-strip-icon");
    icon.append(svgIcon("Megaphone", 17));
    strip.append(
      icon,
      el("b", "", "群公告"),
      el("span", "notice-strip-body", String(notice.body || "")),
      el("span", "notice-strip-state", notice.needs_acknowledgement ? "待确认" : "已确认")
    );
    const arrow = el("span", "notice-strip-arrow");
    arrow.append(svgIcon("ChevronRight", 15));
    strip.append(arrow);
    strip.hidden = false;
  }
  function explicitRemoteParticipant(c) {
    if (!c) return null;
    const detail = c.detail;
    const profiles = detail && Array.isArray(detail.participants) ? detail.participants : (Array.isArray(c.participants) ? c.participants : []);
    if (!profiles.length) return null;
    const localDomain = ui("send-local-domain") ? ui("send-local-domain").value.trim().toLowerCase() : "";
    const localPeer = ui("send-local-peer") ? ui("send-local-peer").value.trim().toLowerCase() : "";
    let remaining = profiles.slice();
    if (localDomain && localPeer) {
      remaining = remaining.filter(function (p) {
        return !(String(p.domain_id || "").toLowerCase() === localDomain && String(p.peer_id || "").toLowerCase() === localPeer);
      });
    }
    if (remaining.length === 1) return remaining[0];
    const named = remaining.filter(function (p) { return p && typeof p.display_name === "string" && p.display_name.trim(); });
    if (named.length === 1) return named[0];
    if (profiles.length === 1) return profiles[0];
    return null;
  }
  function renderIdentityDetails(c, detail, info) {
    const profiles = detail && Array.isArray(detail.participants) ? detail.participants : (Array.isArray(c.participants) ? c.participants : []);
    const identityEntries = [];
    profiles.forEach(function (p) { (p.endpoints || []).forEach(function (e) { identityEntries.push(e); }); });
    ownerDevices(c).forEach(function (d) { if (d.endpoint_id) identityEntries.push(d); });
    if (!identityEntries.length) return;
    const identity = el("details");
    identity.append(el("summary", "", "查看设备标识"));
    identityEntries.forEach(function (entry) {
      const state = entry.expired ? "Expired" : (entry.state || "Unknown");
      identity.append(el("p", "meta", "端点 " + String(entry.endpoint_id || "未知").slice(0, 16) + " · " + state));
    });
    info.append(identity);
  }
  function renderSharedFiles(c, detail, caps, info) {
    const section = el("section", "info-block");
    section.id = "info-files";
    const head = el("div", "info-block-head");
    const title = el("strong", "", "共享文件");
    const all = el("button", "", "全部");
    all.type = "button";
    all.id = "info-files-all";
    const arrow = svgIcon("ChevronRight", 15);
    all.append(arrow);
    head.append(title, all);
    section.append(head);
    info.append(section);
    if (caps.conversation_files === false || !detail.files || detail.files.state === "unavailable") {
      all.disabled = true;
      all.title = "共享文件关联未开放";
      section.append(el("p", "meta", "共享文件关联尚未接入"));
      return;
    }
    all.addEventListener("click", function () { showPage("files"); });
    const items = Array.isArray(detail.files.items) ? detail.files.items : [];
    if (!items.length) {
      section.append(el("p", "meta", "该会话暂无共享文件"));
      return;
    }
    const list = el("div", "info-file-list");
    items.slice(0, 3).forEach(function (item) {
      const row = el("button", "info-file-row");
      row.type = "button";
      row.setAttribute("data-transfer-id", item.transfer_id || "");
      const icon = el("span", "info-file-icon");
      icon.append(svgIcon("FileText", 20));
      const body = el("span", "a");
      const name = item.name || item.file_name || item.filename || "文件名待获取";
      body.append(el("strong", "", name), el("small", "", formatBytes(item.total_bytes) + " · " + transferStateLabel(item.state)));
      row.append(icon, body);
      row.addEventListener("click", function () { openFileTask(item.transfer_id); });
      list.append(row);
    });
    section.append(list);
  }
  function renderContactInfo(c, detail, caps, info) {
    const note = el("section", "info-block");
    note.id = "info-note";
    const head = el("div", "info-block-head");
    head.append(el("strong", "", "备注"));
    note.append(head);
    if (caps.contact_profiles === false) {
      note.append(el("p", "meta", "联系人资料未开放，暂不可编辑备注"));
    } else {
      const remote = explicitRemoteParticipant(c);
      if (!remote) note.append(el("p", "meta", "对端身份尚不明确，暂不可编辑备注"));
      else contactForm(remote).forEach(function (node) { note.append(node); });
    }
    info.append(note);
    renderSharedFiles(c, detail, caps, info);
  }
  function renderDeviceInfo(c, detail, caps, info) {
    const box = el("section", "info-block info-device");
    box.id = "info-device";
    const head = el("div", "info-block-head");
    head.append(el("strong", "", "设备状态"));
    box.append(head);
    box.append(el("p", "meta", deviceStatusLabel(deviceStateInfo(c))));
    const entries = [];
    if (Array.isArray(detail.participants)) detail.participants.forEach(function (p) { (p.endpoints || []).forEach(function (e) { entries.push(e); }); });
    if (!entries.length) ownerDevices(c).forEach(function (d) { if (d.endpoint_id) entries.push(d); });
    if (entries.length) {
      const list = el("div", "info-endpoint-list");
      entries.forEach(function (entry) {
        const state = entry.expired ? "Expired" : (entry.state || "Unknown");
        list.append(el("p", "meta", "端点 " + String(entry.endpoint_id || "未知").slice(0, 16) + " · " + state));
      });
      box.append(list);
    }
    const send = el("button", "info-primary-button", "打开投送设置");
    send.type = "button";
    send.id = "info-device-send";
    const list = endpoints(c);
    if (!list.length) {
      send.disabled = true;
      send.title = "无有效绑定，无法投送";
      box.append(send, el("p", "meta", "当前没有可用的已验证端点，无法投送"));
    } else {
      send.addEventListener("click", function () {
        if (list.length === 1) target(list[0]);
        openOptions("targets");
      });
      box.append(send);
    }
    info.append(box);
  }
  function openPreferencesPage() {
    openPreferencesDialog("root", document.activeElement);
  }
  function renderGroupInfo(c, detail, caps, info) {
    const members = Array.isArray(detail.members) ? detail.members : [];
    const memberSection = el("section", "info-block");
    memberSection.id = "info-members";
    const memberHead = el("div", "info-block-head");
    const memberTitle = el("strong", "", "群成员");
    memberTitle.append(el("small", "", String(members.length)));
    const membersAll = el("button", "", "查看全部");
    membersAll.type = "button";
    membersAll.id = "info-members-all";
    membersAll.append(svgIcon("ChevronRight", 14));
    const membersAllowed = caps.group_members !== false;
    if (!membersAllowed) {
      membersAll.disabled = true;
      membersAll.setAttribute("aria-disabled", "true");
      membersAll.title = "成员信息未开放";
    } else {
      membersAll.addEventListener("click", function () { openMembersDialog(membersAll); });
    }
    memberHead.append(memberTitle, membersAll);
    memberSection.append(memberHead);
    if (!membersAllowed) {
      memberSection.append(el("p", "meta", "当前会话未开放成员信息"));
    } else if (!members.length) {
      memberSection.append(el("p", "meta", "暂无群成员数据"));
    } else {
      const profiles = Array.isArray(detail.participants) ? detail.participants : (Array.isArray(c.participants) ? c.participants : []);
      const grid = el("div", "member-grid");
      members.slice(0, 4).forEach(function (member) {
        const profile = profiles.find(function (p) { return p && p.domain_id === member.domain_id && p.peer_id === member.peer_id; }) || null;
        const mp = profilePresentation(profile, member.peer_id || member.domain_id || member.endpoint_id);
        const chip = el("button", "member-chip" + (member.revoked ? " revoked" : ""));
        chip.type = "button";
        chip.setAttribute("data-revoked", String(!!member.revoked));
        chip.setAttribute("data-domain-id", member.domain_id || "");
        chip.setAttribute("data-peer-id", member.peer_id || "");
        chip.setAttribute("aria-label", "查看成员 " + mp.title + (member.revoked ? "（已撤销）" : ""));
        chip.append(avatarNode(mp, 38), el("span", "member-chip-name", mp.title));
        chip.addEventListener("click", function () { openMembersDialog(chip); });
        grid.append(chip);
      });
      memberSection.append(grid);
    }
    info.append(memberSection);

    const actionSection = el("section", "info-block");
    const notices = Array.isArray(detail.notices) ? detail.notices : [];
    const latest = pickLatestNotice(notices);
    const noticesAllowed = caps.conversation_notices !== false;
    const annSubtitle = !noticesAllowed ? "当前会话未开放群公告" : latest ? ("第 " + latest.version + " 版 · " + (latest.needs_acknowledgement ? "待我确认" : "已确认")) : "暂无群公告";
    const ann = dialogAction({
      id: "info-announcement",
      icon: "Megaphone",
      title: "群公告",
      subtitle: annSubtitle,
      disabled: !noticesAllowed,
      unavailable: !noticesAllowed,
      unavailableLabel: "未开放",
      onClick: function () { openNoticeDialog(latest ? latest.notice_id : null, ann); },
    });
    const manageAllowed = caps.group_title === true || caps.group_members !== false || caps.conversation_notices !== false;
    const manage = dialogAction({
      id: "info-manage",
      icon: "ShieldCheck",
      title: "群管理",
      subtitle: manageAllowed ? "群名称、成员权限、公告与托管状态" : "群名称、成员与公告均未开放",
      disabled: !manageAllowed,
      unavailable: !manageAllowed,
      unavailableLabel: "未开放",
      onClick: function () { openGroupManageDialog(manage); },
    });
    actionSection.append(ann, manage);
    info.append(actionSection);

    renderSharedFiles(c, detail, caps, info);

    const prefSection = el("section", "info-block");
    prefSection.id = "info-prefs";
    const prefHead = el("div", "info-block-head");
    prefHead.append(el("strong", "", "个人偏好"));
    prefSection.append(prefHead);
    let reminderSubtitle = "跟随全局";
    if (prefsDoc && prefsDoc.preferences && prefsDoc.preferences.alerts) {
      const alerts = prefsDoc.preferences.alerts;
      reminderSubtitle = "跟随全局 · 通知" + (alerts.notifications_enabled ? "开启" : "关闭") + " · 声音" + (alerts.sound_enabled ? "开启" : "关闭") + (alerts.do_not_disturb ? " · 请勿打扰" : "");
    }
    const reminder = dialogAction({
      id: "info-reminder",
      icon: "Bell",
      title: "会话提醒",
      subtitle: reminderSubtitle,
      onClick: function () { openPreferencesPage(); },
    });
    const pin = dialogAction({
      id: "info-pin",
      icon: "Pin",
      title: "置顶会话",
      subtitle: "接口未提供会话级置顶，未实现",
      disabled: true,
      unavailable: true,
    });
    prefSection.append(reminder, pin);
    info.append(prefSection);
  }
  function renderInfoPanel(c, pres, info, historyMessages) {
    const detail = c.detail || null;
    const caps = detail && detail.capabilities ? detail.capabilities : {};
    const group = isGroupConversation(c);
    if (!group) {
      const profile = el("section", "info-block info-profile");
      profile.id = "info-profile";
      const top = el("div", "info-object");
      top.append(avatarNode(pres, 50));
      const topMeta = el("div", "info-object-meta");
      topMeta.append(el("strong", "", pres.title), el("p", "meta", pres.status));
      if (pres.kind === "contact") {
        const remote = explicitRemoteParticipant(c);
        if (remote) {
          const name = remote.display_name && String(remote.display_name).trim();
          topMeta.append(el("p", "meta", "成员 " + (name || pres.title) + (name ? " · 本地备注" : " · 未命名")));
        }
      }
      top.append(topMeta);
      profile.append(top);
      profile.append(el("p", "meta", (Array.isArray(historyMessages) ? historyMessages.length : 0) + " 条已加载消息 · " + Number(c.unread_count || 0) + " 条未读"));
      info.append(profile);
    }
    if (c.detailError) {
      const errorBox = el("section", "info-block info-error");
      errorBox.append(el("strong", "", "资料读取失败"));
      errorBox.append(el("p", "meta error", c.detailError));
      const retry = el("button", "info-retry", "重试加载资料");
      retry.type = "button";
      retry.id = "info-retry";
      retry.addEventListener("click", function () { loadConversationDetail(c); });
      errorBox.append(retry);
      info.append(errorBox);
      renderNoticeStrip();
      return;
    }
    if (!detail) {
      info.append(el("p", "meta", c.detailLoading ? "资料读取中…" : "资料尚未读取"));
      renderNoticeStrip();
      return;
    }
    if (pres.kind === "device") {
      renderDeviceInfo(c, detail, caps, info);
    } else if (group) {
      renderGroupInfo(c, detail, caps, info);
    } else if (pres.kind === "contact") {
      renderContactInfo(c, detail, caps, info);
    } else {
      info.append(el("p", "meta", "本机助手 · 仅本地草稿"));
    }
    if (pres.kind !== "group" && pres.kind !== "assistant") renderIdentityDetails(c, detail, info);
    info.append(el("p", "meta", "历史仅本机可见；标记已读仅在本机生效，不等同对端已读。"));
  }
  let noticeDialog = null;
  function noticesForConversationTarget(cid) {
    const target = threadCache.get(cid) || (active && active.conversation_id === cid ? active : null);
    return { target: target, detail: target && target.detail ? target.detail : null };
  }
  function openNoticeDialog(noticeId, opener) {
    if (!active) return;
    noticeDialog = { conversationId: active.conversation_id, noticeId: noticeId || null, error: "", status: "" };
    openDialog({
      title: "群公告",
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) { renderNoticeDialogInto(body); },
    });
  }
  function renderNoticeDialogInto(body) {
    if (!body || !noticeDialog) return;
    body.replaceChildren();
    const found = noticesForConversationTarget(noticeDialog.conversationId);
    const target = found.target;
    const detail = found.detail;
    if (target && target.detailError) {
      body.append(el("p", "meta error", "公告读取失败：" + target.detailError));
      return;
    }
    if (!detail) {
      body.append(el("p", "meta", "公告读取中…"));
      return;
    }
    const notices = (Array.isArray(detail.notices) ? detail.notices : []).slice();
    notices.sort(function (a, b) {
      if (noticeDialog.noticeId) {
        if (a.notice_id === noticeDialog.noticeId && b.notice_id !== noticeDialog.noticeId) return -1;
        if (b.notice_id === noticeDialog.noticeId && a.notice_id !== noticeDialog.noticeId) return 1;
      }
      return Number(b.updated_ms || 0) - Number(a.updated_ms || 0);
    });
    if (noticeDialog.error) body.append(el("p", "meta error notice-error", noticeDialog.error));
    if (noticeDialog.status) body.append(el("p", "meta notice-dialog-status", noticeDialog.status));
    if (!notices.length) {
      body.append(el("div", "empty", "暂无群公告"));
      return;
    }
    notices.forEach(function (notice) {
      const card = el("div", "notice-detail" + (notice.notice_id === noticeDialog.noticeId ? " focused" : ""));
      card.setAttribute("data-notice-id", notice.notice_id);
      const top = el("div", "notice-detail-top");
      top.append(
        el("strong", "", "群公告"),
        el("span", "notice-tag", "第 " + notice.version + " 版"),
        el("span", notice.needs_acknowledgement ? "notice-state" : "notice-state confirmed", notice.needs_acknowledgement ? "待我确认" : "已确认")
      );
      card.append(top);
      card.append(el("p", "notice-detail-body", String(notice.body || "")));
      const ackText = notice.acknowledged_version === null || notice.acknowledged_version === undefined
        ? "尚未确认"
        : "已确认第 " + notice.acknowledged_version + " 版";
      card.append(el("p", "meta", ackText + " · 更新于 " + new Date(Number(notice.updated_ms) || Date.now()).toLocaleString()));
      if (notice.needs_acknowledgement) {
        const ackButton = el("button", "notice-ack", "确认已知悉第 " + notice.version + " 版");
        ackButton.type = "button";
        ackButton.addEventListener("click", function () {
          ackNoticeFromDialog(noticeDialog.conversationId, notice.notice_id, notice.version, ackButton);
        });
        card.append(ackButton);
      } else {
        card.append(el("div", "notice-ack-done", "已确认第 " + notice.version + " 版"));
      }
      body.append(card);
    });
    body.append(el("p", "meta", "仅打开公告不会登记确认；公告更正后需重新确认。"));
  }
  async function loadConversationDetailForId(cid) {
    const target = threadCache.get(cid) || (active && active.conversation_id === cid ? active : null);
    if (target) return loadConversationDetail(target);
    return null;
  }
  async function refreshActiveConversationDetail() {
    if (!active) return;
    const target = threadCache.get(active.conversation_id) || active;
    await loadConversationDetail(target);
  }
  async function ackNoticeFromDialog(conversationId, noticeId, version, button) {
    if (button) { button.disabled = true; button.textContent = "确认中…"; }
    if (noticeDialog) { noticeDialog.error = ""; noticeDialog.status = ""; }
    try {
      const response = await apiRequest("/api/v1/notices/" + encodeURIComponent(noticeId) + "/ack", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ operation_id: newOperationId(), version: version }),
      });
      const data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        const code = data && data.error ? data.error.code : "HTTP " + response.status;
        if (code === "VERSION_CONFLICT") {
          await loadNotices();
          await loadConversationDetailForId(conversationId);
          if (noticeDialog && noticeDialog.conversationId === conversationId) {
            noticeDialog.error = "公告版本已变更，已重新获取最新版本，请核对后再次确认";
            noticeDialog.status = "";
          }
        } else {
          throw new Error(code);
        }
      } else {
        await loadNotices();
        await loadConversationDetailForId(conversationId);
        if (noticeDialog && noticeDialog.conversationId === conversationId) {
          noticeDialog.error = "";
          noticeDialog.status = "已确认 " + noticeId + " 第 " + version + " 版";
        }
      }
    } catch (error) {
      if (noticeDialog && noticeDialog.conversationId === conversationId) {
        noticeDialog.error = "确认失败：" + (error && error.message ? error.message : "未知错误");
        noticeDialog.status = "";
      }
    }
    if (noticeDialog && dialogActive && dialogEl && dialogEl.open && noticeDialog.conversationId === conversationId) {
      renderNoticeDialogInto(dialogBodyEl);
    }
  }
  function openMembersDialog(opener) {
    if (!active) return;
    const c = active;
    const detail = c.detail || {};
    const caps = detail.capabilities || {};
    const members = Array.isArray(detail.members) ? detail.members : [];
    const profiles = Array.isArray(detail.participants) ? detail.participants : (Array.isArray(c.participants) ? c.participants : []);
    openDialog({
      title: "群成员 · " + members.length,
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) {
        if (caps.group_members === false) {
          body.append(el("p", "meta", "当前会话未开放成员信息"));
          return;
        }
        if (!members.length) {
          body.append(el("div", "empty", "暂无群成员数据"));
          return;
        }
        const list = el("div", "member-list");
        members.forEach(function (member) {
          const profile = profiles.find(function (p) { return p && p.domain_id === member.domain_id && p.peer_id === member.peer_id; }) || null;
          const mp = profilePresentation(profile, member.peer_id || member.domain_id);
          const info = memberEffectiveInfo(member);
          const row = el("button", "entry member-row" + (member.revoked ? " revoked" : ""));
          row.type = "button";
          row.setAttribute("data-domain-id", member.domain_id || "");
          row.setAttribute("data-peer-id", member.peer_id || "");
          row.setAttribute("data-effective", info.value);
          row.setAttribute("data-revoked", String(!!member.revoked));
          row.append(avatarNode(mp, 36));
          const rowBody = el("div", "a");
          rowBody.append(el("div", "", mp.title + (member.revoked ? " · 已撤销" : "")));
          rowBody.append(el("span", "sub", "服务端生效：" + info.label + "（" + info.reason + " · " + info.reasonLabel + "）" + (info.expired ? " · 规则已过期" : "")));
          row.append(rowBody);
          if (member.revoked) {
            row.disabled = true;
            row.setAttribute("aria-disabled", "true");
            row.append(el("span", "entry-status", "已撤销"));
          } else {
            const arrow = svgIcon("ChevronRight", 16);
            arrow.setAttribute("class", "entry-chevron");
            row.append(arrow);
            row.addEventListener("click", function () { openMemberPermissionDialog(member, profiles, c); });
          }
          list.append(row);
        });
        body.append(list);
        body.append(el("p", "meta", "成员权限以服务端生效结果为准；已撤销成员禁止提交权限。"));
      },
    });
  }
  function openMemberPermissionDialog(member, profiles, conversation) {
    const profile = (profiles || []).find(function (p) { return p && p.domain_id === member.domain_id && p.peer_id === member.peer_id; }) || null;
    const mp = profilePresentation(profile, member.peer_id || member.domain_id);
    const initial = memberEffectiveInfo(member);
    openDialog({
      title: "成员权限",
      initialFocusId: "app-dialog-close",
      build: function (body) {
        const summary = el("div", "member-perm-summary");
        summary.append(avatarNode(mp, 42));
        const summaryBody = el("div", "a");
        summaryBody.append(el("strong", "", mp.title));
        summaryBody.append(el("span", "meta", "服务端生效：" + initial.label + "（" + initial.reason + " · " + initial.reasonLabel + "）" + (initial.expired ? " · 规则已过期" : "")));
        summary.append(summaryBody);
        body.append(summary);

        const form = el("div", "member-perm-form");
        const permLabel = el("label", "", "权限");
        const permSelect = el("select");
        permSelect.id = "member-dialog-permission";
        [["inherit", "继承"], ["allow", "允许"], ["deny", "拒绝"]].forEach(function (pair) {
          const option = el("option", "", pair[1]);
          option.value = pair[0];
          permSelect.append(option);
        });
        permSelect.value = "inherit";
        permLabel.append(permSelect);
        const scopeLabel = el("label", "", "范围");
        const scopeSelect = el("select");
        scopeSelect.id = "member-dialog-scope";
        [["all", "全部"], ["messages", "消息"], ["files", "文件"]].forEach(function (pair) {
          const option = el("option", "", pair[1]);
          option.value = pair[0];
          scopeSelect.append(option);
        });
        scopeSelect.value = "all";
        scopeLabel.append(scopeSelect);
        const expiresLabel = el("label", "full", "到期时间（毫秒，可空）");
        const expiresInput = el("input");
        expiresInput.type = "number";
        expiresInput.min = "1";
        expiresInput.id = "member-dialog-expires";
        expiresLabel.append(expiresInput);
        form.append(permLabel, scopeLabel, expiresLabel);
        body.append(form);
        const save = el("button", "dialog-primary", "保存权限");
        save.type = "button";
        save.id = "member-dialog-save";
        save.disabled = true;
        const status = el("p", "meta", "读取权限版本中…");
        status.id = "member-dialog-status";
        status.setAttribute("role", "status");
        body.append(save, status);

        let groupVersion = null;
        const loadVersion = async function () {
          try {
            const response = await apiRequest("/api/v1/members", { cache: "no-store" });
            const data = await response.json().catch(function () { return null; });
            if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
            const group = (Array.isArray(data.groups) ? data.groups : []).find(function (item) { return item && item.conversation_id === conversation.conversation_id; });
            if (!group) {
              status.className = "meta error";
              status.textContent = "未找到该群的权限版本，暂不可保存";
              save.disabled = true;
              return;
            }
            groupVersion = Number(group.version);
            const serverMember = (Array.isArray(group.members) ? group.members : []).find(function (item) { return item.domain_id === member.domain_id && item.peer_id === member.peer_id; });
            const serverInfo = serverMember ? memberEffectiveInfo(serverMember) : initial;
            if (serverMember && serverMember.rule) {
              permSelect.value = serverMember.rule.permission || "inherit";
              scopeSelect.value = serverMember.rule.scope || "all";
              expiresInput.value = serverMember.rule.expires_at_ms === null || serverMember.rule.expires_at_ms === undefined ? "" : String(serverMember.rule.expires_at_ms);
            }
            summaryBody.replaceChildren();
            summaryBody.append(el("strong", "", mp.title));
            summaryBody.append(el("span", "meta", "服务端生效：" + serverInfo.label + "（" + serverInfo.reason + " · " + serverInfo.reasonLabel + "）" + (serverInfo.expired ? " · 规则已过期" : "")));
            status.className = "meta";
            status.textContent = "当前版本 " + groupVersion + " · 可提交权限";
            save.disabled = !!member.revoked;
          } catch (error) {
            status.className = "meta error";
            status.textContent = "权限版本读取失败：" + (error && error.message ? error.message : "未知错误");
            save.disabled = true;
          }
        };
        save.addEventListener("click", async function () {
          if (member.revoked || groupVersion === null) return;
          const expiresRaw = String(expiresInput.value || "").trim();
          const expires = expiresRaw === "" ? null : Number(expiresRaw);
          if (expires !== null && (!Number.isFinite(expires) || expires < 1)) {
            status.className = "meta error";
            status.textContent = "到期时间必须为大于 0 的毫秒数或留空";
            return;
          }
          save.disabled = true;
          status.className = "meta";
          status.textContent = "保存中…";
          try {
            const response = await apiRequest("/api/v1/members", {
              method: "PUT",
              cache: "no-store",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({
                operation_id: newOperationId(),
                conversation_id: conversation.conversation_id,
                member_domain: member.domain_id,
                member_peer: member.peer_id,
                base_version: groupVersion,
                permission: permSelect.value,
                scope: scopeSelect.value,
                expires_at_ms: expires,
              }),
            });
            const data = await response.json().catch(function () { return null; });
            if (!response.ok) {
              const code = data && data.error ? data.error.code : "HTTP " + response.status;
              if (code === "VERSION_CONFLICT") {
                await loadVersion();
                status.className = "meta error";
                status.textContent = "版本冲突，已刷新当前版本 " + groupVersion + "，请重试";
                save.disabled = !!member.revoked;
                return;
              }
              if (code === "MEMBER_REVOKED") {
                status.className = "meta error";
                status.textContent = "成员已撤销，禁止提交权限";
                save.disabled = true;
                return;
              }
              throw new Error(code);
            }
            groupVersion = Number(data.version);
            await loadConversationDetailForId(conversation.conversation_id);
            status.className = "meta";
            status.textContent = "已保存权限，版本 " + groupVersion;
            save.disabled = false;
          } catch (error) {
            status.className = "meta error";
            status.textContent = "保存失败：" + (error && error.message ? error.message : "未知错误");
            save.disabled = false;
          }
        });
        loadVersion();
      },
    });
  }
  function updateConversationTitle(conversation, title) {
    if (!conversation) return;
    const cid = conversation.conversation_id;
    const nextTitle = typeof title === "string" && title.trim() ? title.trim() : null;
    const targets = [
      conversation,
      threads.find(function (item) { return item && item.conversation_id === cid; }),
      threadCache.get(cid),
      active && active.conversation_id === cid ? active : null,
    ];
    targets.forEach(function (item) {
      if (!item) return;
      item.title = nextTitle;
      item.name_trusted = false;
    });
    refreshInboxView();
    if (active && active.conversation_id === cid) drawThread({ preserveAnchor: true });
  }
  function openGroupTitleDialog(conversation, opener) {
    if (!conversation) return;
    openDialog({
      title: "群名称",
      returnFocus: opener || document.activeElement,
      initialFocusId: "group-title-input",
      build: function (body) {
        const wrap = el("div", "group-title-editor");
        wrap.append(el("p", "meta", "仅保存本机显示的群名称（未验证），不代表已验证的远端群资料，也不会同步到其他成员。"));
        const label = el("label", "", "本机群名称（未验证）");
        const input = el("input");
        input.type = "text";
        input.id = "group-title-input";
        input.maxLength = 64;
        input.value = conversation.title || "";
        label.append(input);
        wrap.append(label);
        const status = el("p", "meta", "");
        status.id = "group-title-status";
        status.setAttribute("role", "status");
        wrap.append(status);
        const actions = el("div", "share-dialog-actions");
        const cancel = el("button", "dialog-ghost", "取消");
        cancel.type = "button";
        cancel.id = "group-title-cancel";
        cancel.addEventListener("click", function () { closeDialog(true); });
        const save = el("button", "dialog-primary", "保存");
        save.type = "button";
        save.id = "group-title-save";
        save.addEventListener("click", async function () {
          const title = String(input.value || "").trim();
          if (!title) {
            status.className = "meta error";
            status.textContent = "群名称不能为空";
            return;
          }
          if (Array.from(title).length > 64) {
            status.className = "meta error";
            status.textContent = "群名称不能超过 64 个字符";
            return;
          }
          save.disabled = true;
          status.className = "meta";
          status.textContent = "保存中…";
          try {
            const response = await apiRequest("/api/v1/conversations/" + encodeURIComponent(conversation.conversation_id) + "/title", {
              method: "PUT",
              cache: "no-store",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ operation_id: newOperationId(), title: title }),
            });
            const data = await response.json().catch(function () { return null; });
            if (!response.ok) {
              const code = data && data.error && data.error.code ? data.error.code : "HTTP " + response.status;
              const message = data && data.error && data.error.message ? data.error.message : "";
              throw new Error(code + (message ? "：" + message : ""));
            }
            const savedTitle = data && data.title ? data.title : title;
            input.value = savedTitle;
            updateConversationTitle(conversation, savedTitle);
            status.className = "meta";
            status.textContent = "已保存本机群名称（未验证）：" + savedTitle;
            save.disabled = false;
          } catch (error) {
            status.className = "meta error";
            status.textContent = "保存失败：" + (error && error.message ? error.message : "未知错误");
            save.disabled = false;
          }
        });
        actions.append(cancel, save);
        wrap.append(actions);
        body.append(wrap);
      },
    });
  }
  var hostingWizardState = null;
  var HOSTING_HEX16 = /^[0-9a-fA-F]{32}$/;
  var HOSTING_HEX32 = /^[0-9a-fA-F]{64}$/;
  var HOSTING_CHECK_LABELS = {
    discovery: "发现",
    reachability: "可达",
    trust: "可信",
    device_allow: "设备许可",
    group_delegation: "群委派",
    capacity: "容量",
    replica_verification: "副本校验",
    retrieval_path: "取件路径"
  };
