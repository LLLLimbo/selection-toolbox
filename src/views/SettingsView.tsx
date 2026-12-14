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
} from "lucide-react";
import type {
  AntigravityTemplates,
  AppSettings,
  AuditLogEntry,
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

  // Wizard state (F8: 5 steps)
  const [wizardStep, setWizardStep] = useState(1);
  const [templates, setTemplates] = useState<AntigravityTemplates | null>(null);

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

  useEffect(() => {
    if (section === "wizard") {
      api.getAntigravityTemplates().then(setTemplates).catch(() => {});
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
    window.setTimeout(() => setNotice(null), 4000);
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
            style={{
              background: "rgba(16, 185, 129, 0.14)",
              border: "1px solid rgba(16, 185, 129, 0.26)",
              color: "var(--text-primary)",
            }}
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
                    await api.saveSeerfarCredential(sfUser, sfPass);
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
                        dxmAppId,
                        dxmSecret,
                        dxmAccess,
                        dxmRefresh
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

        {/* Section 4: 5-Step Antigravity Onboarding Wizard (F8, centered 640px card) */}
        {section === "wizard" && (
          <div className="max-w-[640px] mx-auto flex flex-col items-center">
            {/* 5-Dot Step Indicator */}
            <div className="flex items-center gap-3 mb-5">
              {[1, 2, 3, 4, 5].map((s) => (
                <button
                  key={s}
                  type="button"
                  onClick={() => setWizardStep(s)}
                  className="flex items-center gap-1.5 px-3 py-1 rounded-full text-[12px] font-medium border-0 cursor-pointer"
                  style={{
                    background:
                      wizardStep === s ? "var(--accent-blue)" : "var(--pill-bg)",
                    color: wizardStep === s ? "#fff" : "var(--text-secondary)",
                  }}
                >
                  <span>第 {s} 步</span>
                </button>
              ))}
            </div>

            <div className="glass-l2 w-full rounded-2xl p-6 flex flex-col gap-4">
              {wizardStep === 1 && (
                <>
                  <h3 className="text-[16px] font-semibold">第 1 步：确认三类外部凭证</h3>
                  <div className="flex flex-col gap-2">
                    {[
                      ["Seerfar 专用子账号", seerfarConfigured],
                      ["店小秘开放平台 API", dxmConfigured],
                      ["Google Drive 备份授权", driveConfigured],
                    ].map(([label, ok]) => (
                      <div
                        key={String(label)}
                        className="flex items-center justify-between rounded-xl px-3.5 py-2.5 text-[13px]"
                        style={{ background: "var(--pill-bg)" }}
                      >
                        <span>{label}</span>
                        <span
                          className="font-medium"
                          style={{ color: ok ? "var(--accent-emerald)" : "var(--accent-amber)" }}
                        >
                          {ok ? "✓ 已就绪" : "待配置"}
                        </span>
                      </div>
                    ))}
                  </div>
                  <div className="flex items-center justify-between pt-2">
                    <button
                      type="button"
                      onClick={() => setSection("credentials")}
                      className="px-4 py-2 rounded-xl text-[12.5px] cursor-pointer"
                      style={{
                        background: "var(--pill-bg)",
                        border: "1px solid var(--border-subtle)",
                        color: "var(--text-primary)",
                      }}
                    >
                      前往填写凭证
                    </button>
                    <button
                      type="button"
                      onClick={() => setWizardStep(2)}
                      className="px-4 py-2 rounded-xl text-[12.5px] font-semibold text-white border-0 cursor-pointer"
                      style={{ background: "var(--accent-blue)" }}
                    >
                      {allThreeGreen ? "下一步" : "跳过并继续"}
                    </button>
                  </div>
                </>
              )}

              {wizardStep === 2 && (
                <>
                  <h3 className="text-[16px] font-semibold">第 2 步：注册 ozon-selection MCP 服务</h3>
                  <p className="text-[12.5px]" style={{ color: "var(--text-secondary)" }}>
                    将自动合并写入 <code>{templates?.mcp_config_path || "~/.gemini/config/mcp_config.json"}</code>
                    ，保留您已有的其他 MCP 服务并自动备份原文件。
                  </p>
                  <pre
                    className="opaque-chart rounded-xl p-3 text-[11.5px] overflow-x-auto"
                    style={{ color: "var(--text-primary)" }}
                  >
                    {JSON.stringify(templates?.mcp_snippet ?? {}, null, 2)}
                  </pre>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          const res = await api.applyAntigravityMcpConfig();
                          flash(`已写入 ${res.config_path}`);
                        } catch (e) {
                          flash(`写入失败：${String(e)}`);
                        }
                      }}
                      className="px-4 py-2 rounded-xl text-[12.5px] font-semibold text-white border-0 cursor-pointer"
                      style={{ background: "var(--accent-emerald)" }}
                    >
                      一键自动写入
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        void navigator.clipboard.writeText(
                          JSON.stringify(templates?.mcp_snippet ?? {}, null, 2)
                        );
                        flash("已复制 MCP 配置片段");
                      }}
                      className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-xl text-[12.5px] cursor-pointer"
                      style={{
                        background: "var(--pill-bg)",
                        border: "1px solid var(--border-subtle)",
                        color: "var(--text-primary)",
                      }}
                    >
                      <Copy size={13} />
                      <span>复制片段</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => setWizardStep(3)}
                      className="ml-auto px-4 py-2 rounded-xl text-[12.5px] font-semibold text-white border-0 cursor-pointer"
                      style={{ background: "var(--accent-blue)" }}
                    >
                      下一步
                    </button>
                  </div>
                </>
              )}

              {wizardStep === 3 && (
                <>
                  <h3 className="text-[16px] font-semibold">第 3 步：导出两套内置 Skill（v2.0）</h3>
                  <p className="text-[12.5px]" style={{ color: "var(--text-secondary)" }}>
                    将内置的 <code>seerfar-ozon-product-selection</code> 与{" "}
                    <code>ozon-deep-research</code> 导出到{" "}
                    <code>{templates?.skills_target_dir || "~/.gemini/config/skills/"}</code>。
                  </p>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          const res = await api.exportAntigravitySkills();
                          flash(
                            `已导出 ${res.exported_skills.join("、")}（共 ${res.files_copied} 个文件）`
                          );
                        } catch (e) {
                          flash(`导出失败：${String(e)}`);
                        }
                      }}
                      className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl text-[12.5px] font-semibold text-white border-0 cursor-pointer"
                      style={{ background: "var(--accent-emerald)" }}
                    >
                      <Download size={14} />
                      <span>一键导出 Skill</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => setWizardStep(4)}
                      className="ml-auto px-4 py-2 rounded-xl text-[12.5px] font-semibold text-white border-0 cursor-pointer"
                      style={{ background: "var(--accent-blue)" }}
                    >
                      下一步
                    </button>
                  </div>
                </>
              )}

              {wizardStep === 4 && (
                <>
                  <h3 className="text-[16px] font-semibold">第 4 步：在 Antigravity 创建两个定时任务</h3>
                  <p className="text-[12.5px]" style={{ color: "var(--text-secondary)" }}>
                    两个定时任务统一指定模型：{" "}
                    <strong>{templates?.model_label || "Gemini 4 neon HIGH"}</strong>（
                    <code className="num text-[11.5px]">
                      --model={templates?.model || "gemini-4-neon-high"}
                    </code>
                    ）
                  </p>
                  {[
                    ["每日选品", templates?.daily_schedule || "30 7 * * *", templates?.daily_prompt || ""],
                    ["深度调研轮询", templates?.research_schedule || "*/10 * * * *", templates?.research_prompt || ""],
                  ].map(([title, cron, prompt]) => (
                    <div
                      key={title}
                      className="rounded-xl p-3.5"
                      style={{ background: "var(--pill-bg)" }}
                    >
                      <div className="flex items-center justify-between mb-1.5">
                        <span className="text-[13px] font-semibold">
                          {title} · <code className="num text-[11.5px]">{cron}</code> ·{" "}
                          <code className="num text-[11.5px]">
                            {templates?.model_label || "Gemini 4 neon HIGH"}
                          </code>
                        </span>
                        <button
                          type="button"
                          onClick={() => {
                            void navigator.clipboard.writeText(prompt);
                            flash(`已复制「${title}」提示词`);
                          }}
                          className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11.5px] cursor-pointer"
                          style={{
                            background: "var(--pill-active)",
                            border: "1px solid var(--border-subtle)",
                            color: "var(--text-primary)",
                          }}
                        >
                          <Copy size={12} />
                          <span>复制提示词</span>
                        </button>
                      </div>
                      <pre
                        className="text-[11.5px] whitespace-pre-wrap leading-relaxed"
                        style={{ color: "var(--text-secondary)" }}
                      >
                        {prompt}
                      </pre>
                    </div>
                  ))}
                  <button
                    type="button"
                    onClick={() => setWizardStep(5)}
                    className="self-end px-4 py-2 rounded-xl text-[12.5px] font-semibold text-white border-0 cursor-pointer"
                    style={{ background: "var(--accent-blue)" }}
                  >
                    下一步：连通性测试
                  </button>
                </>
              )}

              {wizardStep === 5 && (
                <>
                  <h3 className="text-[16px] font-semibold">第 5 步：实时连通性监听</h3>
                  <p className="text-[12.5px]" style={{ color: "var(--text-secondary)" }}>
                    请在 Antigravity 中手动运行一次「深度调研轮询」或调用 <code>ping</code> /{" "}
                    <code>claim_research_task</code>，本页会自动检测并亮绿。
                  </p>
                  <div
                    className="rounded-xl p-4 flex items-center gap-3"
                    style={{
                      background: lastMcpEvent
                        ? "rgba(16, 185, 129, 0.12)"
                        : "var(--pill-bg)",
                      border: lastMcpEvent
                        ? "1px solid rgba(16, 185, 129, 0.28)"
                        : "1px solid var(--border-subtle)",
                    }}
                  >
                    {lastMcpEvent ? (
                      <CheckCircle2 size={20} style={{ color: "var(--accent-emerald)" }} />
                    ) : (
                      <RefreshCw size={18} className="animate-spin" style={{ color: "var(--accent-blue)" }} />
                    )}
                    <div className="text-[13px]">
                      {lastMcpEvent ? (
                        <>
                          <div className="font-semibold">连通成功！</div>
                          <div className="text-[12px] num" style={{ color: "var(--text-secondary)" }}>
                            最近调用：<code>{lastMcpEvent.tool_name}</code>（{lastMcpEvent.result}）·{" "}
                            {lastMcpEvent.ts.slice(0, 19).replace("T", " ")}
                          </div>
                        </>
                      ) : (
                        <span>正在静默等待来自 Antigravity 的 MCP 调用...</span>
                      )}
                    </div>
                  </div>
                </>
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

      {/* Unused icon import safeguard */}
      <span className="hidden">
        <AlertTriangle size={1} />
      </span>
    </div>
  );
};
