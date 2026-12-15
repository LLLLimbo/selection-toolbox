import React, { useEffect, useState } from "react";
import {
  CheckCircle2,
  Copy,
  KeyRound,
  Sliders,
  Calculator,
  Wand2,
  Cloud,
  ScrollText,
  Download,
  RefreshCw,
  AlertTriangle,
  Clock,
  FolderOpen,
  Sparkles,
  ChevronDown,
} from "lucide-react";
import type {
  AntigravitySetupStatus,
  AntigravityTemplates,
  AppSettings,
  AuditLogEntry,
  AutomationScheduleConfig,
  CredentialStatusItem,
  DriveSnapshotEntry,
} from "../types/api";
import { api } from "../lib/tauri";

type SettingsSection =
  | "general"
  | "economics"
  | "credentials"
  | "wizard"
  | "cloud"
  | "audit";

interface SettingsViewProps {
  initialSection?: SettingsSection;
  settings: AppSettings;
  credentials: CredentialStatusItem[];
  lastMcpEvent: { tool_name: string; result: string; ts: string } | null;
  onSaveSettings: (s: AppSettings) => Promise<void>;
  onRefreshAll: () => Promise<void>;
}

export const SettingsView: React.FC<SettingsViewProps> = ({
  initialSection = "general",
  settings,
  credentials,
  lastMcpEvent,
  onSaveSettings,
  onRefreshAll,
}) => {
  const [section, setSection] = useState<SettingsSection>(initialSection);
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  // Credentials form state (never pre-populated with plaintext!)
  const [sfUser, setSfUser] = useState("");
  const [sfPass, setSfPass] = useState("");
  const [dxmAppId, setDxmAppId] = useState("");
  const [dxmSecret, setDxmSecret] = useState("");
  const [dxmAccess, setDxmAccess] = useState("");
  const [dxmRefresh, setDxmRefresh] = useState("");
  const [gdConnecting, setGdConnecting] = useState(false);

  // One-click Antigravity Auto-Setup state
  const [setupStatus, setSetupStatus] = useState<AntigravitySetupStatus | null>(null);
  const [setupBusy, setSetupBusy] = useState(false);
  const [setupJustCompleted, setSetupJustCompleted] = useState(false);
  const [scheduleDraft, setScheduleDraft] = useState<AutomationScheduleConfig>({
    daily_hour: 7,
    daily_minute: 30,
    research_interval_minutes: 10,
    timezone: "Asia/Shanghai",
  });
  const [templates, setTemplates] = useState<AntigravityTemplates | null>(null);
  const [showAdvancedDetails, setShowAdvancedDetails] = useState(false);

  // Cloud & Audit state
  const [snapshots, setSnapshots] = useState<DriveSnapshotEntry[]>([]);
  const [auditLogs, setAuditLogs] = useState<AuditLogEntry[]>([]);
  const [auditFilter, setAuditFilter] = useState("");

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  useEffect(() => {
    setSection(initialSection);
  }, [initialSection]);

  const refreshAntigravityStatus = async (syncDraft = false) => {
    try {
      const [st, tpl] = await Promise.all([
        api.inspectAntigravitySetup(),
        api.getAntigravityTemplates(),
      ]);
      setSetupStatus(st);
      setTemplates(tpl);
      if (syncDraft) {
        setScheduleDraft({
          daily_hour: st.daily_hour,
          daily_minute: st.daily_minute,
          research_interval_minutes: st.research_interval_minutes,
          timezone: st.timezone || "Asia/Shanghai",
        });
      }
    } catch {
      // Ignore outside Tauri runtime
    }
  };

  useEffect(() => {
    if (section === "wizard") {
      void refreshAntigravityStatus(true);
    } else if (section === "cloud") {
      api.listDriveSnapshots().then(setSnapshots).catch(() => setSnapshots([]));
    } else if (section === "audit") {
      api
        .listAuditLog(auditFilter || undefined, 150)
        .then(setAuditLogs)
        .catch(() => setAuditLogs([]));
    }
  }, [section, auditFilter]);

  const flash = (msg: string) => {
    setNotice(msg);
    const duration = msg.includes("失败") ? 8000 : 4000;
    window.setTimeout(() => setNotice((prev) => (prev === msg ? null : prev)), duration);
  };

  const handleSaveSettings = async () => {
    setSaving(true);
    try {
      await onSaveSettings(draft);
      flash("已保存，下次自动选品将按新参数执行。");
    } catch (e) {
      flash(`保存失败：${String(e)}`);
    } finally {
      setSaving(false);
    }
  };

  const seerfarConfigured = credentials.find((c) => c.system === "seerfar")?.configured ?? false;
  const dxmConfigured = credentials.find((c) => c.system === "dianxiaomi")?.configured ?? false;
  const driveConfigured = credentials.find((c) => c.system === "google_drive")?.configured ?? false;
  const allThreeGreen = seerfarConfigured && dxmConfigured && driveConfigured;

  const navItems: { id: SettingsSection; label: string; icon: React.ReactNode }[] = [
    { id: "general", label: "常规与推荐", icon: <Sliders size={15} /> },
    { id: "economics", label: "费率与测算", icon: <Calculator size={15} /> },
    { id: "credentials", label: "平台账号连接", icon: <KeyRound size={15} /> },
    { id: "wizard", label: "自动选品任务", icon: <Wand2 size={15} /> },
    { id: "cloud", label: "云端备份与恢复", icon: <Cloud size={15} /> },
    { id: "audit", label: "高级 · 自动化记录", icon: <ScrollText size={15} /> },
  ];

  return (
    <div className="flex-1 flex overflow-hidden">
      {/* Lightweight Secondary Left Sub-Nav */}
      <aside
        className="glass-l1 w-[200px] shrink-0 p-3.5 flex flex-col gap-1"
        style={{ borderRight: "1px solid var(--border-subtle)" }}
      >
        <div
          className="text-[11px] font-semibold px-2.5 py-1.5 mb-1"
          style={{ color: "var(--text-muted)" }}
        >
          设置与系统管理
        </div>
        {navItems.map((it) => {
          const active = section === it.id;
          return (
            <button
              key={it.id}
              type="button"
              onClick={() => setSection(it.id)}
              className="flex items-center gap-2.5 px-2.5 py-2 rounded-[10px] text-[13px] font-medium border-0 cursor-pointer text-left transition-all"
              style={{
                background: active ? "var(--pill-active)" : "transparent",
                color: active ? "var(--text-primary)" : "var(--text-secondary)",
              }}
            >
              {it.icon}
              <span>{it.label}</span>
            </button>
          );
        })}
      </aside>

      {/* Single-Column Generous Whitespace Content */}
      <div className="flex-1 overflow-y-auto px-8 py-6">
        {notice && (
          <div
            className="max-w-[660px] mx-auto mb-4 rounded-xl px-4 py-2.5 text-[12.5px] font-medium"
            style={
              notice.includes("失败")
                ? {
                    background: "rgba(239, 68, 68, 0.12)",
                    border: "1px solid rgba(239, 68, 68, 0.3)",
                    color: "var(--text-primary)",
                  }
                : {
                    background: "rgba(16, 185, 129, 0.14)",
                    border: "1px solid rgba(16, 185, 129, 0.26)",
                    color: "var(--text-primary)",
                  }
            }
          >
            {notice}
          </div>
        )}

        {/* Section 1: General & Recommendation Settings */}
        {section === "general" && (
          <div className="max-w-[640px] mx-auto flex flex-col gap-5">
            <h2 className="text-[18px] font-semibold">常规与推荐参数</h2>
            <div className="glass-l2 rounded-2xl p-5 flex flex-col gap-4">
              <div className="grid grid-cols-2 gap-4">
                <label className="flex flex-col gap-1.5 text-[12.5px]">
                  <span style={{ color: "var(--text-secondary)" }}>每日推荐条数 N（5–100）</span>
                  <input
                    type="number"
                    min={5}
                    max={100}
                    value={draft.rec_count}
                    onChange={(e) => setDraft({ ...draft, rec_count: Number(e.target.value) })}
                    className="opaque-input rounded-xl px-3 py-2 num"
                  />
                </label>

                <label className="flex flex-col gap-1.5 text-[12.5px]">
                  <span style={{ color: "var(--text-secondary)" }}>不感兴趣去重窗口（天）</span>
                  <input
                    type="number"
                    min={1}
                    max={365}
                    value={draft.pass_cooldown_days}
                    onChange={(e) =>
                      setDraft({ ...draft, pass_cooldown_days: Number(e.target.value) })
                    }
                    className="opaque-input rounded-xl px-3 py-2 num"
                  />
                </label>

                <label className="flex flex-col gap-1.5 text-[12.5px]">
                  <span style={{ color: "var(--text-secondary)" }}>数据显著变化复苏阈值（%）</span>
                  <input
                    type="number"
                    min={10}
                    max={500}
                    value={draft.resurface_sales_growth_pct}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        resurface_sales_growth_pct: Number(e.target.value),
                      })
                    }
                    className="opaque-input rounded-xl px-3 py-2 num"
                  />
                </label>

                <label className="flex flex-col gap-1.5 text-[12.5px]">
                  <span style={{ color: "var(--text-secondary)" }}>观察池超时提醒（天）</span>
                  <input
                    type="number"
                    min={1}
                    max={90}
                    value={draft.watch_remind_days}
                    onChange={(e) =>
                      setDraft({ ...draft, watch_remind_days: Number(e.target.value) })
                    }
                    className="opaque-input rounded-xl px-3 py-2 num"
                  />
                </label>
              </div>

              <div
                className="flex flex-col gap-2.5 pt-3"
                style={{ borderTop: "1px solid var(--border-subtle)" }}
              >
                <label className="flex items-center justify-between text-[13px] cursor-pointer">
                  <span>降低毛玻璃透明度（无障碍高对比纯色）</span>
                  <input
                    type="checkbox"
                    checked={draft.reduced_transparency}
                    onChange={(e) =>
                      setDraft({ ...draft, reduced_transparency: e.target.checked })
                    }
                  />
                </label>
                <label className="flex items-center justify-between text-[13px] cursor-pointer">
                  <span>减弱界面动效</span>
                  <input
                    type="checkbox"
                    checked={draft.reduced_motion}
                    onChange={(e) => setDraft({ ...draft, reduced_motion: e.target.checked })}
                  />
                </label>
                <label className="flex items-center justify-between text-[13px] cursor-pointer">
                  <span>自动选品登录 Seerfar 前弹窗确认（无人值守请保持关闭）</span>
                  <input
                    type="checkbox"
                    checked={draft.confirm_credential_dispatch}
                    onChange={(e) =>
                      setDraft({ ...draft, confirm_credential_dispatch: e.target.checked })
                    }
                  />
                </label>
              </div>

              <button
                type="button"
                disabled={saving}
                onClick={() => void handleSaveSettings()}
                className="self-start px-5 py-2 rounded-xl text-[13px] font-semibold text-white border-0 cursor-pointer"
                style={{ background: "var(--accent-blue)" }}
              >
                {saving ? "保存中..." : "保存设置"}
              </button>
            </div>
          </div>
        )}

        {/* Section 2: Economics & Fee Tables */}
        {section === "economics" && (
          <div className="max-w-[640px] mx-auto flex flex-col gap-5">
            <h2 className="text-[18px] font-semibold">汇率、佣金与物流测算参数</h2>
            <div className="glass-l2 rounded-2xl p-5 flex flex-col gap-4">
              <div className="grid grid-cols-2 gap-4">
                <label className="flex flex-col gap-1.5 text-[12.5px]">
                  <span style={{ color: "var(--text-secondary)" }}>汇率（₽ / ¥）</span>
                  <input
                    type="number"
                    step="0.01"
                    value={draft.economics.fx_rub_per_cny}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        economics: {
                          ...draft.economics,
                          fx_rub_per_cny: Number(e.target.value),
                        },
                      })
                    }
                    className="opaque-input rounded-xl px-3 py-2 num"
                  />
                </label>

                <label className="flex flex-col gap-1.5 text-[12.5px]">
                  <span style={{ color: "var(--text-secondary)" }}>默认广告推广占比（%）</span>
                  <input
                    type="number"
                    step="0.5"
                    value={draft.economics.ads_pct}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        economics: { ...draft.economics, ads_pct: Number(e.target.value) },
                      })
                    }
                    className="opaque-input rounded-xl px-3 py-2 num"
                  />
                </label>

                <label className="flex flex-col gap-1.5 text-[12.5px]">
                  <span style={{ color: "var(--text-secondary)" }}>目标净利率（%）</span>
                  <input
                    type="number"
                    step="0.5"
                    value={draft.economics.target_margin_pct}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        economics: {
                          ...draft.economics,
                          target_margin_pct: Number(e.target.value),
                        },
                      })
                    }
                    className="opaque-input rounded-xl px-3 py-2 num"
                  />
                </label>

                <label className="flex flex-col gap-1.5 text-[12.5px]">
                  <span style={{ color: "var(--text-secondary)" }}>收款换汇费率（%）</span>
                  <input
                    type="number"
                    step="0.1"
                    value={draft.economics.payout_fx_pct}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        economics: {
                          ...draft.economics,
                          payout_fx_pct: Number(e.target.value),
                        },
                      })
                    }
                    className="opaque-input rounded-xl px-3 py-2 num"
                  />
                </label>
              </div>

              <div
                className="pt-3"
                style={{ borderTop: "1px solid var(--border-subtle)" }}
              >
                <div className="flex items-center justify-between mb-2">
                  <div className="text-[12px] font-semibold">
                    跨境物流 4 档费率（500 g 与 1,500 ₽ 为核心临界线）
                  </div>
                  <button
                    type="button"
                    onClick={() =>
                      setDraft({
                        ...draft,
                        economics: {
                          ...draft.economics,
                          logistics_groups: [
                            { name: "Extra Small", max_weight_g: 500, max_price_rub: 1500, base_cny: 3.37, per_g_cny: 0.0281 },
                            { name: "Budget", max_weight_g: 2000, max_price_rub: 1500, base_cny: 25.83, per_g_cny: 0.0191 },
                            { name: "Small", max_weight_g: 2000, max_price_rub: 7000, base_cny: 17.97, per_g_cny: 0.0281 },
                            { name: "Big", max_weight_g: 25000, max_price_rub: null, base_cny: 40.44, per_g_cny: 0.0191 },
                          ],
                        },
                      })
                    }
                    className="text-[11.5px] font-medium bg-transparent border-0 cursor-pointer"
                    style={{ color: "var(--accent-blue)" }}
                  >
                    恢复官方 4 档默认（含 Budget 档）
                  </button>
                </div>
                <div className="flex flex-col gap-2">
                  {draft.economics.logistics_groups.map((g, idx) => (
                    <div
                      key={g.name}
                      className="grid grid-cols-4 gap-2 items-center rounded-xl p-2.5 text-[12px]"
                      style={{ background: "var(--pill-bg)" }}
                    >
                      <span className="font-semibold">{g.name}</span>
                      <span className="num">≤{g.max_weight_g} g</span>
                      <input
                        type="number"
                        step="0.01"
                        value={g.base_cny}
                        onChange={(e) => {
                          const groups = [...draft.economics.logistics_groups];
                          groups[idx] = { ...g, base_cny: Number(e.target.value) };
                          setDraft({
                            ...draft,
                            economics: { ...draft.economics, logistics_groups: groups },
                          });
                        }}
                        className="opaque-input rounded-lg px-2 py-1 num"
                        title="基础运费 ¥"
                      />
                      <input
                        type="number"
                        step="0.0001"
                        value={g.per_g_cny}
                        onChange={(e) => {
                          const groups = [...draft.economics.logistics_groups];
                          groups[idx] = { ...g, per_g_cny: Number(e.target.value) };
                          setDraft({
                            ...draft,
                            economics: { ...draft.economics, logistics_groups: groups },
                          });
                        }}
                        className="opaque-input rounded-lg px-2 py-1 num"
                        title="每克单价 ¥/g"
                      />
                    </div>
                  ))}
                </div>
              </div>

              <button
                type="button"
                disabled={saving}
                onClick={() => void handleSaveSettings()}
                className="self-start px-5 py-2 rounded-xl text-[13px] font-semibold text-white border-0 cursor-pointer"
                style={{ background: "var(--accent-blue)" }}
              >
                保存测算参数
              </button>
            </div>
          </div>
        )}

        {/* Section 3: Keychain Credentials (F7) */}
        {section === "credentials" && (
          <div className="max-w-[640px] mx-auto flex flex-col gap-5">
            <h2 className="text-[18px] font-semibold">凭证与系统钥匙串</h2>
            <p className="text-[12.5px]" style={{ color: "var(--text-secondary)" }}>
              所有明文凭证均保存在操作系统钥匙串（macOS Keychain / Windows 凭据管理器），绝不写入本地数据库或日志。店小秘仅保存开放平台密钥与 Token，不保存账号密码。
            </p>

            {/* Seerfar Card */}
            <div className="glass-l2 rounded-2xl p-5 flex flex-col gap-3">
              <div className="flex items-center justify-between">
                <span className="text-[14px] font-semibold">1. Seerfar 专用子账号</span>
                <span
                  className="text-[11.5px] px-2.5 py-0.5 rounded-full"
                  style={
                    seerfarConfigured
                      ? { background: "rgba(16,185,129,0.14)", color: "#059669" }
                      : { background: "var(--pill-bg)", color: "var(--text-muted)" }
                  }
                >
                  {seerfarConfigured
                    ? `已配置 (${credentials.find((c) => c.system === "seerfar")?.masked_hint})`
                    : "未配置"}
                </span>
              </div>
              <div className="grid grid-cols-2 gap-3">
                <input
                  type="text"
                  value={sfUser}
                  onChange={(e) => setSfUser(e.target.value)}
                  placeholder="Seerfar 账号"
                  className="opaque-input rounded-xl px-3 py-2 text-[13px]"
                />
                <input
                  type="password"
                  value={sfPass}
                  onChange={(e) => setSfPass(e.target.value)}
                  placeholder="Seerfar 密码"
                  className="opaque-input rounded-xl px-3 py-2 text-[13px]"
                />
              </div>
              <button
                type="button"
                onClick={async () => {
                  try {
                    await api.saveSeerfarCredential(sfUser.trim(), sfPass);
                    setSfUser("");
                    setSfPass("");
                    await onRefreshAll();
                    flash("Seerfar 凭证已安全存入系统钥匙串。");
                  } catch (e) {
                    flash(`保存失败：${String(e)}`);
                  }
                }}
                className="self-start px-4 py-1.5 rounded-xl text-[12.5px] font-medium text-white border-0 cursor-pointer"
                style={{ background: "var(--accent-blue)" }}
              >
                保存到钥匙串
              </button>
            </div>

            {/* Dianxiaomi Open API Card */}
            <div className="glass-l2 rounded-2xl p-5 flex flex-col gap-3">
              <div className="flex items-center justify-between">
                <span className="text-[14px] font-semibold">2. 店小秘开放平台 API</span>
                <span
                  className="text-[11.5px] px-2.5 py-0.5 rounded-full"
                  style={
                    dxmConfigured
                      ? { background: "rgba(16,185,129,0.14)", color: "#059669" }
                      : { background: "var(--pill-bg)", color: "var(--text-muted)" }
                  }
                >
                  {dxmConfigured
                    ? `已配置 (${credentials.find((c) => c.system === "dianxiaomi")?.masked_hint})`
                    : "未配置"}
                </span>
              </div>
              <div className="grid grid-cols-2 gap-3">
                <input
                  type="text"
                  value={dxmAppId}
                  onChange={(e) => setDxmAppId(e.target.value)}
                  placeholder="APP ID (clientId)"
                  className="opaque-input rounded-xl px-3 py-2 text-[13px]"
                />
                <input
                  type="password"
                  value={dxmSecret}
                  onChange={(e) => setDxmSecret(e.target.value)}
                  placeholder="APP Secret"
                  className="opaque-input rounded-xl px-3 py-2 text-[13px]"
                />
                <input
                  type="password"
                  value={dxmAccess}
                  onChange={(e) => setDxmAccess(e.target.value)}
                  placeholder="ACCESS_TOKEN"
                  className="opaque-input rounded-xl px-3 py-2 text-[13px]"
                />
                <input
                  type="password"
                  value={dxmRefresh}
                  onChange={(e) => setDxmRefresh(e.target.value)}
                  placeholder="REFRESH_TOKEN"
                  className="opaque-input rounded-xl px-3 py-2 text-[13px]"
                />
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      await api.saveDianxiaomiCredential(
                        dxmAppId.trim(),
                        dxmSecret.trim(),
                        dxmAccess.trim(),
                        dxmRefresh.trim()
                      );
                      setDxmAppId("");
                      setDxmSecret("");
                      setDxmAccess("");
                      setDxmRefresh("");
                      await onRefreshAll();
                      flash("店小秘开放平台密钥已存入系统钥匙串。");
                    } catch (e) {
                      flash(`保存失败：${String(e)}`);
                    }
                  }}
                  className="px-4 py-1.5 rounded-xl text-[12.5px] font-medium text-white border-0 cursor-pointer"
                  style={{ background: "var(--accent-blue)" }}
                >
                  保存密钥
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      const shops = await api.testDianxiaomiConnection();
                      await onRefreshAll();
                      flash(`店小秘连通成功！检测到 ${shops} 个已授权 Ozon 店铺。`);
                    } catch (e) {
                      flash(`连通测试失败：${String(e)}`);
                    }
                  }}
                  className="px-4 py-1.5 rounded-xl text-[12.5px] font-medium cursor-pointer"
                  style={{
                    background: "var(--pill-bg)",
                    border: "1px solid var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                >
                  测试连通性
                </button>
              </div>
            </div>

            {/* Google Drive OAuth Card (Built-in Client ID, 1-Click Loopback Sign-In) */}
            <div className="glass-l2 rounded-2xl p-5 flex flex-col gap-3">
              <div className="flex items-center justify-between">
                <span className="text-[14px] font-semibold">3. Google Drive 云端持久化</span>
                <span
                  className="text-[11.5px] px-2.5 py-0.5 rounded-full"
                  style={
                    driveConfigured
                      ? { background: "rgba(16,185,129,0.14)", color: "#059669" }
                      : { background: "var(--pill-bg)", color: "var(--text-muted)" }
                  }
                >
                  {driveConfigured
                    ? `已授权 (${credentials.find((c) => c.system === "google_drive")?.masked_hint || "Google"})`
                    : "未授权"}
                </span>
              </div>
              <p className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
                客户端已内置 Google OAuth 桌面应用凭证，仅申请应用专属隐藏目录（<code>drive.appdata</code>）与报告归档（<code>drive.file</code>）权限，点击下方按钮一键登录即可自动完成授权。
              </p>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={gdConnecting}
                  onClick={async () => {
                    setGdConnecting(true);
                    try {
                      await api.connectGoogleDrive();
                      flash("已打开浏览器进入 Google 授权页，完成登录后客户端将自动保存授权。");
                    } catch (e) {
                      flash(`发起授权失败：${String(e)}`);
                    } finally {
                      setGdConnecting(false);
                    }
                  }}
                  className="px-4 py-2 rounded-xl text-[12.5px] font-semibold text-white border-0 cursor-pointer disabled:opacity-50"
                  style={{ background: "var(--accent-emerald)" }}
                >
                  {gdConnecting
                    ? "正在打开 Google 授权..."
                    : driveConfigured
                      ? "重新授权 Google Drive"
                      : "一键登录 Google Drive"}
                </button>
                {driveConfigured && (
                  <button
                    type="button"
                    onClick={async () => {
                      await api.deleteCredential("google_drive");
                      await onRefreshAll();
                      flash("已断开 Google Drive 授权。");
                    }}
                    className="px-3.5 py-2 rounded-xl text-[12px] cursor-pointer"
                    style={{
                      background: "var(--pill-bg)",
                      border: "1px solid var(--border-subtle)",
                      color: "var(--text-secondary)",
                    }}
                  >
                    断开连接
                  </button>
                )}
              </div>
            </div>
          </div>
        )}

        {/* Section 4: One-Click Antigravity Auto-Setup Console */}
        {section === "wizard" && (
          <div className="max-w-[700px] mx-auto flex flex-col gap-5">
            {/* Header + Overall Readiness */}
            <div className="flex items-start justify-between gap-4">
              <div>
                <h2 className="text-[18px] font-semibold">自动选品环境一键配置</h2>
                <p className="text-[12.5px] mt-1" style={{ color: "var(--text-secondary)" }}>
                  点击下方按钮即可自动完成 AI 助手连接、内置选品方案与自动定时任务配置，无需手动编辑配置文件。
                </p>
              </div>
              <button
                type="button"
                onClick={() => void refreshAntigravityStatus(false)}
                className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-[12px] cursor-pointer shrink-0"
                style={{
                  background: "var(--pill-bg)",
                  border: "1px solid var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                <RefreshCw size={13} />
                <span>重新检测</span>
              </button>
            </div>

            {/* Antigravity Not Found Soft Hint */}
            {setupStatus && !setupStatus.config_dir_exists && (
              <div
                className="rounded-2xl p-4 flex items-start gap-3 text-[12.5px]"
                style={{
                  background: "rgba(245, 158, 11, 0.12)",
                  border: "1px solid rgba(245, 158, 11, 0.28)",
                }}
              >
                <AlertTriangle size={16} className="shrink-0 mt-0.5" style={{ color: "var(--accent-amber)" }} />
                <div>
                  <div className="font-semibold">暂未检测到本机 Antigravity 配置目录</div>
                  <div className="mt-0.5" style={{ color: "var(--text-secondary)" }}>
                    您仍可以直接点击下方「一键自动配置」，客户端会提前在标准目录生成所需文件；安装并打开 Antigravity 后即可直接生效。
                  </div>
                </div>
              </div>
            )}

            {/* 4 Live Health Status Cards */}
            <div className="grid grid-cols-2 gap-3">
              {[
                {
                  title: "1. AI 助手数据连接",
                  ok: Boolean(setupStatus?.mcp_configured && setupStatus?.mcp_path_matches),
                  badge: !setupStatus
                    ? "检测中..."
                    : setupStatus.mcp_configured && setupStatus.mcp_path_matches
                      ? "已就绪"
                      : setupStatus.mcp_configured
                        ? "路径需更新"
                        : "未配置",
                  desc: !setupStatus
                    ? "正在读取本机连接配置"
                    : setupStatus.mcp_configured && setupStatus.mcp_path_matches
                      ? "已正确指向当前客户端程序，原有其他工具配置已自动保留。"
                      : setupStatus.mcp_configured
                        ? "检测到客户端安装目录有变化，一键配置会自动更新连接路径。"
                        : "一键配置将自动建立客户端与 AI 助手之间的安全数据通道。",
                },
                {
                  title: "2. 选品与深度调研方案",
                  ok: Boolean(setupStatus?.skills_installed && setupStatus?.skills_up_to_date),
                  badge: !setupStatus
                    ? "检测中..."
                    : setupStatus.skills_installed && setupStatus.skills_up_to_date
                      ? "已是最新"
                      : setupStatus.skills_installed
                        ? "有新版本"
                        : "未安装",
                  desc: !setupStatus
                    ? "正在比对内置方案版本"
                    : setupStatus.skills_installed && setupStatus.skills_up_to_date
                      ? "已同步最新 v2.1 每日选品与深度调研执行方案。"
                      : setupStatus.skills_installed
                        ? "客户端内置方案已更新，点击一键配置即可无感升级。"
                        : "将自动安装每日选品与单品深度调研两套内置执行方案。",
                },
                {
                  title: "3. 自动定时任务",
                  ok: Boolean(
                    setupStatus?.daily_automation_installed &&
                      setupStatus?.research_automation_installed
                  ),
                  badge: !setupStatus
                    ? "检测中..."
                    : setupStatus.daily_automation_installed &&
                        setupStatus.research_automation_installed
                      ? "已创建 (2/2)"
                      : "未创建",
                  desc: !setupStatus
                    ? "正在检查定时任务模板"
                    : setupStatus.daily_automation_installed &&
                        setupStatus.research_automation_installed
                      ? `每日 ${String(setupStatus.daily_hour).padStart(2, "0")}:${String(setupStatus.daily_minute).padStart(2, "0")} 选品 · 每 ${setupStatus.research_interval_minutes} 分钟检查深度调研`
                      : "将自动生成「Ozon 每日选品」与「Ozon 深度调研轮询」两项任务。",
                },
                {
                  title: "4. 实时连通监测",
                  ok: Boolean(lastMcpEvent),
                  badge: lastMcpEvent ? "已收到回调" : "待首次运行",
                  desc: lastMcpEvent
                    ? `最近收到数据回调：${lastMcpEvent.ts.slice(0, 19).replace("T", " ")}（运行正常）`
                    : "在 Antigravity 中开启任务并运行一次后，此处会自动亮绿提示。",
                },
              ].map((card) => (
                <div
                  key={card.title}
                  className="glass-l2 rounded-2xl p-4 flex flex-col gap-1.5"
                  style={{
                    border: card.ok
                      ? "1px solid rgba(16, 185, 129, 0.28)"
                      : "1px solid var(--border-subtle)",
                  }}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[13px] font-semibold">{card.title}</span>
                    <span
                      className="text-[11px] font-semibold px-2 py-0.5 rounded-full"
                      style={
                        card.ok
                          ? { background: "rgba(16, 185, 129, 0.14)", color: "#059669" }
                          : { background: "rgba(245, 158, 11, 0.14)", color: "#d97706" }
                      }
                    >
                      {card.ok ? "✓ " : "• "}
                      {card.badge}
                    </span>
                  </div>
                  <div className="text-[11.5px] leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                    {card.desc}
                  </div>
                </div>
              ))}
            </div>

            {/* Platform Credentials Pre-Check Strip */}
            <div className="glass-l2 rounded-2xl px-4 py-3 flex items-center justify-between gap-3 flex-wrap">
              <div className="flex items-center gap-3 flex-wrap text-[12px]">
                <span className="font-semibold" style={{ color: "var(--text-secondary)" }}>
                  平台账号状态：
                </span>
                {[
                  ["Seerfar", seerfarConfigured],
                  ["店小秘", dxmConfigured],
                  ["Google 云盘", driveConfigured],
                ].map(([label, ok]) => (
                  <span
                    key={String(label)}
                    className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11.5px] font-medium"
                    style={
                      ok
                        ? { background: "rgba(16, 185, 129, 0.12)", color: "#059669" }
                        : { background: "var(--pill-bg)", color: "var(--text-muted)" }
                    }
                  >
                    {ok ? "✓" : "○"} {label}
                  </span>
                ))}
              </div>
              {!allThreeGreen && (
                <button
                  type="button"
                  onClick={() => setSection("credentials")}
                  className="text-[12px] font-medium bg-transparent border-0 cursor-pointer"
                  style={{ color: "var(--accent-blue)" }}
                >
                  前往补充账号 →
                </button>
              )}
            </div>

            {/* Schedule Picker + Primary One-Click Setup Card */}
            <div className="glass-l2 rounded-2xl p-5 flex flex-col gap-4">
              <div className="flex items-center justify-between">
                <div className="inline-flex items-center gap-2 text-[14px] font-semibold">
                  <Clock size={15} style={{ color: "var(--accent-blue)" }} />
                  <span>自动运行时间设置</span>
                </div>
                <span
                  className="text-[11.5px] px-2.5 py-0.5 rounded-full"
                  style={{ background: "var(--pill-bg)", color: "var(--text-secondary)" }}
                >
                  默认模型：{templates?.model_label || "Gemini 4 neon HIGH"}
                </span>
              </div>

              <div className="grid grid-cols-3 gap-3">
                <label className="flex flex-col gap-1.5 text-[12px]">
                  <span style={{ color: "var(--text-secondary)" }}>每天自动选品时间</span>
                  <div className="flex items-center gap-1.5">
                    <select
                      aria-label="每日选品小时"
                      value={scheduleDraft.daily_hour}
                      onChange={(e) =>
                        setScheduleDraft({
                          ...scheduleDraft,
                          daily_hour: Number(e.target.value),
                        })
                      }
                      className="opaque-input rounded-xl px-2.5 py-2 text-[13px] num flex-1"
                    >
                      {Array.from({ length: 24 }, (_, h) => (
                        <option key={h} value={h}>
                          {String(h).padStart(2, "0")} 点
                        </option>
                      ))}
                    </select>
                    <select
                      aria-label="每日选品分钟"
                      value={scheduleDraft.daily_minute}
                      onChange={(e) =>
                        setScheduleDraft({
                          ...scheduleDraft,
                          daily_minute: Number(e.target.value),
                        })
                      }
                      className="opaque-input rounded-xl px-2.5 py-2 text-[13px] num flex-1"
                    >
                      {[0, 15, 30, 45].map((m) => (
                        <option key={m} value={m}>
                          {String(m).padStart(2, "0")} 分
                        </option>
                      ))}
                    </select>
                  </div>
                </label>

                <label className="flex flex-col gap-1.5 text-[12px]">
                  <span style={{ color: "var(--text-secondary)" }}>深度调研自动检查频率</span>
                  <select
                    aria-label="深度调研检查频率"
                    value={scheduleDraft.research_interval_minutes}
                    onChange={(e) =>
                      setScheduleDraft({
                        ...scheduleDraft,
                        research_interval_minutes: Number(e.target.value),
                      })
                    }
                    className="opaque-input rounded-xl px-3 py-2 text-[13px]"
                  >
                    <option value={5}>每 5 分钟检查一次</option>
                    <option value={10}>每 10 分钟检查一次（推荐）</option>
                    <option value={15}>每 15 分钟检查一次</option>
                    <option value={20}>每 20 分钟检查一次</option>
                    <option value={30}>每 30 分钟检查一次</option>
                    <option value={60}>每 1 小时检查一次</option>
                  </select>
                </label>

                <label className="flex flex-col gap-1.5 text-[12px]">
                  <span style={{ color: "var(--text-secondary)" }}>执行时区</span>
                  <select
                    aria-label="执行时区"
                    value={scheduleDraft.timezone}
                    onChange={(e) =>
                      setScheduleDraft({
                        ...scheduleDraft,
                        timezone: e.target.value,
                      })
                    }
                    className="opaque-input rounded-xl px-3 py-2 text-[13px]"
                  >
                    <option value="Asia/Shanghai">北京时间 (Asia/Shanghai)</option>
                    <option value="Asia/Hong_Kong">香港时间 (Asia/Hong_Kong)</option>
                    <option value="Europe/Moscow">莫斯科时间 (Europe/Moscow)</option>
                    <option value="Asia/Tokyo">东京时间 (Asia/Tokyo)</option>
                    <option value="UTC">协调世界时 (UTC)</option>
                  </select>
                </label>
              </div>

              <div className="flex items-center gap-3 pt-1 flex-wrap">
                <button
                  type="button"
                  disabled={setupBusy}
                  onClick={async () => {
                    setSetupBusy(true);
                    try {
                      const res = await api.runAntigravityOneClickSetup(scheduleDraft);
                      setSetupStatus(res.status);
                      setSetupJustCompleted(true);
                      await onRefreshAll();
                      flash(
                        `一键配置完成！已同步连接、${res.skills.exported_skills.length} 套选品方案与 ${res.automations.automations.length} 个定时任务。`
                      );
                    } catch (e) {
                      await refreshAntigravityStatus(false);
                      flash(`一键配置失败：${String(e)}`);
                    } finally {
                      setSetupBusy(false);
                    }
                  }}
                  className="inline-flex items-center gap-2 px-5 py-2.5 rounded-xl text-[13.5px] font-semibold text-white border-0 cursor-pointer disabled:opacity-60"
                  style={{ background: "var(--accent-emerald)" }}
                >
                  <Sparkles size={15} />
                  <span>
                    {setupBusy
                      ? "正在自动写入配置..."
                      : setupStatus?.all_ready
                        ? "一键更新配置与运行时间"
                        : "一键自动配置（连接 + 选品方案 + 定时任务）"}
                  </span>
                </button>

                {setupStatus?.config_dir && (
                  <button
                    type="button"
                    onClick={() => void api.openLocalPath(setupStatus.config_dir)}
                    className="inline-flex items-center gap-1.5 px-3.5 py-2.5 rounded-xl text-[12.5px] cursor-pointer"
                    style={{
                      background: "var(--pill-bg)",
                      border: "1px solid var(--border-subtle)",
                      color: "var(--text-secondary)",
                    }}
                  >
                    <FolderOpen size={14} />
                    <span>打开配置目录</span>
                  </button>
                )}
              </div>
            </div>

            {/* Plain-Language Final Step Reminder */}
            {(setupJustCompleted || setupStatus?.all_ready) && (
              <div
                className="rounded-2xl p-4 flex items-start gap-3"
                style={{
                  background: "rgba(16, 185, 129, 0.1)",
                  border: "1px solid rgba(16, 185, 129, 0.28)",
                }}
              >
                <CheckCircle2
                  size={18}
                  className="shrink-0 mt-0.5"
                  style={{ color: "var(--accent-emerald)" }}
                />
                <div className="flex flex-col gap-1.5 text-[12.5px]">
                  <div className="font-semibold">
                    {setupJustCompleted
                      ? "全部自动配置已写入成功！只需最后 2 个小动作即可开始每天自动选品："
                      : "本地自动配置已就绪，请确认已在 Antigravity 中开启任务开关："}
                  </div>
                  <ol
                    className="list-decimal pl-5 flex flex-col gap-1 leading-relaxed"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    <li>
                      若 <strong>Antigravity</strong> 当前正在运行，请刷新或重启一次，以加载最新的数据连接。
                    </li>
                    <li>
                      打开 Antigravity 左侧的 <strong>定时任务（Automations）</strong>，找到{" "}
                      <strong>「Ozon 每日选品」</strong> 和 <strong>「Ozon 深度调研轮询」</strong>
                      ，将右侧开关拨至开启状态即可。
                    </li>
                  </ol>
                </div>
              </div>
            )}

            {/* Collapsible Advanced / Technical Details */}
            <div className="glass-l2 rounded-2xl overflow-hidden">
              <button
                type="button"
                onClick={() => setShowAdvancedDetails((v) => !v)}
                className="w-full px-4 py-3 flex items-center justify-between text-[12.5px] font-medium bg-transparent border-0 cursor-pointer"
                style={{ color: "var(--text-secondary)" }}
              >
                <span>高级 · 分项操作与技术详情（普通运营无需关注）</span>
                <ChevronDown
                  size={15}
                  className="transition-transform"
                  style={{
                    transform: showAdvancedDetails ? "rotate(180deg)" : "rotate(0deg)",
                  }}
                />
              </button>

              {showAdvancedDetails && (
                <div
                  className="px-4 pb-4 pt-3 flex flex-col gap-3 text-[12px]"
                  style={{ borderTop: "1px solid var(--border-subtle)" }}
                >
                  <div className="flex items-center gap-2 flex-wrap">
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          const res = await api.applyAntigravityMcpConfig();
                          await refreshAntigravityStatus(false);
                          flash(`已单独写入连接配置：${res.config_path}`);
                        } catch (e) {
                          flash(`写入失败：${String(e)}`);
                        }
                      }}
                      className="px-3 py-1.5 rounded-lg text-[12px] cursor-pointer"
                      style={{
                        background: "var(--pill-bg)",
                        border: "1px solid var(--border-subtle)",
                        color: "var(--text-primary)",
                      }}
                    >
                      仅写入 MCP 连接
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          const res = await api.exportAntigravitySkills();
                          await refreshAntigravityStatus(false);
                          flash(
                            `已同步 ${res.exported_skills.join("、")}（共 ${res.files_copied} 个文件）`
                          );
                        } catch (e) {
                          flash(`同步失败：${String(e)}`);
                        }
                      }}
                      className="inline-flex items-center gap-1 px-3 py-1.5 rounded-lg text-[12px] cursor-pointer"
                      style={{
                        background: "var(--pill-bg)",
                        border: "1px solid var(--border-subtle)",
                        color: "var(--text-primary)",
                      }}
                    >
                      <Download size={12} />
                      <span>仅同步 2 套内置 Skill</span>
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          const res = await api.writeAntigravityAutomations(scheduleDraft);
                          await refreshAntigravityStatus(false);
                          flash(`已重新生成 ${res.automations.length} 个定时任务文件。`);
                        } catch (e) {
                          flash(`写入失败：${String(e)}`);
                        }
                      }}
                      className="px-3 py-1.5 rounded-lg text-[12px] cursor-pointer"
                      style={{
                        background: "var(--pill-bg)",
                        border: "1px solid var(--border-subtle)",
                        color: "var(--text-primary)",
                      }}
                    >
                      仅写入定时任务
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        void navigator.clipboard.writeText(
                          JSON.stringify(templates?.mcp_snippet ?? {}, null, 2)
                        );
                        flash("已复制 MCP 配置片段");
                      }}
                      className="inline-flex items-center gap-1 px-3 py-1.5 rounded-lg text-[12px] cursor-pointer"
                      style={{
                        background: "var(--pill-bg)",
                        border: "1px solid var(--border-subtle)",
                        color: "var(--text-primary)",
                      }}
                    >
                      <Copy size={12} />
                      <span>复制 MCP 片段</span>
                    </button>
                  </div>

                  <div className="flex flex-col gap-1" style={{ color: "var(--text-muted)" }}>
                    <div>配置目录：{setupStatus?.config_dir || templates?.mcp_config_path || "~/.gemini/config"}</div>
                    <div>当前程序桥接路径：{setupStatus?.expected_bridge_path || "—"}</div>
                  </div>

                  <pre
                    className="opaque-chart rounded-xl p-3 text-[11px] overflow-x-auto"
                    style={{ color: "var(--text-primary)" }}
                  >
                    {JSON.stringify(templates?.mcp_snippet ?? {}, null, 2)}
                  </pre>
                </div>
              )}
            </div>
          </div>
        )}

      {/* Section 5: Google Drive Snapshots & Restore */}
        {section === "cloud" && (
          <div className="max-w-[640px] mx-auto flex flex-col gap-4">
            <div className="flex items-center justify-between">
              <h2 className="text-[18px] font-semibold">Google Drive 快照与恢复</h2>
              <button
                type="button"
                onClick={async () => {
                  try {
                    await api.triggerDriveBackup();
                    const list = await api.listDriveSnapshots();
                    setSnapshots(list);
                    flash("已生成 zstd 压缩快照并上传至 Google Drive appDataFolder。");
                  } catch (e) {
                    flash(`备份失败：${String(e)}`);
                  }
                }}
                className="px-4 py-1.5 rounded-xl text-[12.5px] font-semibold text-white border-0 cursor-pointer"
                style={{ background: "var(--accent-blue)" }}
              >
                立即备份快照
              </button>
            </div>
            <div className="glass-l2 rounded-2xl p-4 flex flex-col gap-2">
              {snapshots.length === 0 ? (
                <div className="py-8 text-center text-[13px]" style={{ color: "var(--text-muted)" }}>
                  暂无云端备份（请先在「平台账号连接」完成 Google 云盘授权）。
                </div>
              ) : (
                snapshots.map((s) => (
                  <div
                    key={s.file_id}
                    className="flex items-center justify-between rounded-xl px-3.5 py-2.5 text-[12.5px]"
                    style={{ background: "var(--pill-bg)" }}
                  >
                    <div>
                      <div className="font-medium num">{s.name}</div>
                      <div className="text-[11px] num" style={{ color: "var(--text-muted)" }}>
                        {s.created_time.slice(0, 19).replace("T", " ")} ·{" "}
                        {s.size_bytes ? `${Math.round(s.size_bytes / 1024)} KB` : "—"}
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          const msg = await api.restoreDriveSnapshot(s.file_id);
                          flash(msg);
                        } catch (e) {
                          flash(`恢复失败：${String(e)}`);
                        }
                      }}
                      className="px-3 py-1 rounded-lg text-[12px] cursor-pointer"
                      style={{
                        background: "var(--pill-active)",
                        border: "1px solid var(--border-subtle)",
                        color: "var(--accent-blue)",
                      }}
                    >
                      恢复此快照
                    </button>
                  </div>
                ))
              )}
            </div>
          </div>
        )}

        {/* Section 6: MCP Audit Log */}
        {section === "audit" && (
          <div className="max-w-[740px] mx-auto flex flex-col gap-4">
            <div className="flex items-center justify-between">
              <h2 className="text-[18px] font-semibold">高级 · 自动化调用记录</h2>
              <select
                aria-label="按工具筛选"
                value={auditFilter}
                onChange={(e) => setAuditFilter(e.target.value)}
                className="opaque-input rounded-xl px-3 py-1.5 text-[12.5px]"
              >
                <option value="">全部工具</option>
                <option value="get_credential">get_credential（凭证访问）</option>
                <option value="save_recommendations">save_recommendations</option>
                <option value="claim_research_task">claim_research_task</option>
                <option value="submit_research_report">submit_research_report</option>
                <option value="ping">ping</option>
              </select>
            </div>
            <div className="glass-l2 rounded-2xl p-3 flex flex-col gap-1.5">
              {auditLogs.length === 0 ? (
                <div className="py-8 text-center text-[13px]" style={{ color: "var(--text-muted)" }}>
                  暂无审计记录。
                </div>
              ) : (
                auditLogs.map((a) => (
                  <div
                    key={a.id}
                    className="grid grid-cols-[140px_145px_80px_1fr] items-center gap-2 px-3 py-2 rounded-lg text-[12px]"
                    style={{ background: "var(--pill-bg)" }}
                  >
                    <span className="num" style={{ color: "var(--text-muted)" }}>
                      {a.ts.slice(0, 19).replace("T", " ")}
                    </span>
                    <code className="truncate font-medium">{a.tool_name}</code>
                    <span
                      className="font-medium"
                      style={{
                        color:
                          a.result === "ok"
                            ? "var(--accent-emerald)"
                            : a.result === "denied"
                              ? "var(--accent-red)"
                              : "var(--accent-amber)",
                      }}
                    >
                      {a.result}
                    </span>
                    <span className="truncate" style={{ color: "var(--text-secondary)" }}>
                      {a.target ? `[${a.target}] ` : ""}
                      {a.detail || a.caller}
                    </span>
                  </div>
                ))
              )}
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
