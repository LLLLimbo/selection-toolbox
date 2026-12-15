import React, { useEffect, useRef, useState } from "react";
import * as Popover from "@radix-ui/react-popover";
import {
  TrendingUp,
  Sparkles,
  Microscope,
  Archive,
  Layers,
  Settings,
  PanelLeftClose,
  PanelLeftOpen,
  RefreshCw,
  CloudUpload,
  AlertTriangle,
  CheckCircle2,
} from "lucide-react";
import type { SystemHealthStatus } from "../types/api";
import { APP_VERSION, formatVersionLabel } from "../lib/version";

export type NavTab =
  | "market"
  | "explore"
  | "research"
  | "history"
  | "pools"
  | "settings";

interface SidebarProps {
  activeTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  counts: {
    explore: number;
    research: number;
    history: number;
    pools: number;
  };
  health: SystemHealthStatus | null;
  appVersion?: string;
  onTriggerDxmSync: () => Promise<void>;
  onTriggerDriveBackup: () => Promise<void>;
  onOpenWizard: () => void;
}

export const Sidebar: React.FC<SidebarProps> = ({
  activeTab,
  onSelectTab,
  counts,
  health,
  appVersion = APP_VERSION,
  onTriggerDxmSync,
  onTriggerDriveBackup,
  onOpenWizard,
}) => {
  const [collapsed, setCollapsed] = useState(false);
  const [syncingDxm, setSyncingDxm] = useState(false);
  const [backingUp, setBackingUp] = useState(false);
  const [copiedVersion, setCopiedVersion] = useState(false);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  const versionLabel = formatVersionLabel(appVersion);

  const handleCopyVersion = async () => {
    try {
      await navigator.clipboard?.writeText(versionLabel);
      setCopiedVersion(true);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        setCopiedVersion(false);
      }, 1500);
    } catch {
      // Clipboard may be unavailable in restricted contexts
    }
  };

  const isWarn = health?.overall === "warn";

  const handleDxmSync = async () => {
    setSyncingDxm(true);
    try {
      await onTriggerDxmSync();
    } finally {
      setSyncingDxm(false);
    }
  };

  const handleDriveBackup = async () => {
    setBackingUp(true);
    try {
      await onTriggerDriveBackup();
    } finally {
      setBackingUp(false);
    }
  };

  const navItems: {
    id: NavTab;
    label: string;
    icon: React.ReactNode;
    badge?: number;
  }[] = [
    {
      id: "market",
      label: "市场大盘",
      icon: <TrendingUp size={16} strokeWidth={1.6} />,
    },
    {
      id: "explore",
      label: "今日选品",
      icon: <Sparkles size={16} strokeWidth={1.6} />,
      badge: counts.explore,
    },
    {
      id: "research",
      label: "深度调研",
      icon: <Microscope size={16} strokeWidth={1.6} />,
      badge: counts.research,
    },
    {
      id: "history",
      label: "历史报告",
      icon: <Archive size={16} strokeWidth={1.6} />,
      badge: counts.history > 0 ? counts.history : undefined,
    },
    {
      id: "pools",
      label: "选品池",
      icon: <Layers size={16} strokeWidth={1.6} />,
      badge: counts.pools,
    },
  ];

  return (
    <aside
      className="glass-l1 flex flex-col justify-between shrink-0 select-none transition-[width] duration-200"
      style={{
        width: collapsed ? 64 : 196,
        borderRight: "1px solid var(--border-subtle)",
        padding: collapsed ? "18px 8px 14px" : "18px 12px 14px",
      }}
    >
      {/* Top brand + 5 pure-business navigation views */}
      <div>
        <div
          className="flex items-center justify-between mb-5 px-2"
          data-tauri-drag-region
          style={{ paddingTop: 14 }}
        >
          {!collapsed && (
            <span
              className="text-[12px] font-bold tracking-[0.04em]"
              style={{ color: "var(--text-primary)" }}
            >
              OZON 智能选品
            </span>
          )}
          <button
            type="button"
            onClick={() => setCollapsed((v) => !v)}
            title={collapsed ? "展开侧栏" : "折叠侧栏"}
            className="p-1.5 rounded-lg transition-colors cursor-pointer border-0 bg-transparent"
            style={{ color: "var(--text-muted)" }}
          >
            {collapsed ? (
              <PanelLeftOpen size={15} strokeWidth={1.5} />
            ) : (
              <PanelLeftClose size={15} strokeWidth={1.5} />
            )}
          </button>
        </div>

        <nav className="flex flex-col gap-1" aria-label="主导航">
          {navItems.map((item) => {
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => onSelectTab(item.id)}
                title={collapsed ? item.label : undefined}
                className="flex items-center justify-between rounded-[10px] px-2.5 py-2.5 text-[13.5px] font-medium transition-all duration-180 cursor-pointer border-0"
                style={{
                  background: active ? "var(--pill-active)" : "transparent",
                  color: active
                    ? "var(--text-primary)"
                    : "var(--text-secondary)",
                  boxShadow: active
                    ? "0 2px 8px rgba(15, 23, 42, 0.06)"
                    : "none",
                }}
              >
                <span className="flex items-center gap-2.5 min-w-0">
                  {item.icon}
                  {!collapsed && <span className="truncate">{item.label}</span>}
                </span>
                {!collapsed && typeof item.badge === "number" && (
                  <span
                    className="num text-[11px] px-1.5 py-0.5 rounded-full"
                    style={{
                      background: "var(--pill-bg)",
                      color: "var(--text-muted)",
                    }}
                  >
                    {item.badge}
                  </span>
                )}
              </button>
            );
          })}
        </nav>
      </div>

      {/* Bottom 2 light entries: System Status Pill + Settings */}
      <div
        className="flex flex-col gap-1.5 pt-3"
        style={{ borderTop: "1px solid var(--border-subtle)" }}
      >
        <Popover.Root>
          <Popover.Trigger asChild>
            <button
              type="button"
              className="flex items-center gap-2.5 rounded-[10px] px-2.5 py-2 text-[12px] transition-colors cursor-pointer border-0 text-left w-full"
              style={{
                background: "transparent",
                color: "var(--text-secondary)",
              }}
              title="查看自动任务与同步状态"
            >
              <span
                className="w-2 h-2 rounded-full shrink-0"
                style={{
                  background: isWarn
                    ? "var(--accent-amber)"
                    : "var(--accent-emerald)",
                  boxShadow: isWarn
                    ? "0 0 0 3px rgba(245, 158, 11, 0.24)"
                    : "0 0 0 3px rgba(16, 185, 129, 0.22)",
                }}
              />
              {!collapsed && (
                <span className="truncate">
                  {isWarn
                    ? `有 ${health?.warnings.length ?? 1} 项待关注`
                    : "系统运行正常"}
                </span>
              )}
            </button>
          </Popover.Trigger>

          <Popover.Portal>
            <Popover.Content
              side="top"
              align="start"
              sideOffset={10}
              className="glass-sheet rounded-2xl p-4 w-[310px] z-50"
            >
              <div className="flex items-center justify-between mb-3">
                <span className="text-[13px] font-semibold">自动任务与数据同步</span>
                <button
                  type="button"
                  onClick={onOpenWizard}
                  className="text-[11.5px] font-medium cursor-pointer border-0 bg-transparent"
                  style={{ color: "var(--accent-blue)" }}
                >
                  自动任务设置
                </button>
              </div>

              {health && health.warnings.length > 0 && (
                <div
                  className="rounded-xl p-2.5 mb-3 text-[12px] flex flex-col gap-1"
                  style={{
                    background: "rgba(245, 158, 11, 0.12)",
                    border: "1px solid rgba(245, 158, 11, 0.28)",
                    color: "var(--text-primary)",
                  }}
                >
                  {health.warnings.map((w, i) => (
                    <div key={i} className="flex items-start gap-1.5">
                      <AlertTriangle
                        size={13}
                        className="shrink-0 mt-0.5"
                        style={{ color: "var(--accent-amber)" }}
                      />
                      <span>{w}</span>
                    </div>
                  ))}
                </div>
              )}

              <div className="flex flex-col gap-2 text-[12px] mb-1">
                {health?.crons.map((c) => (
                  <div
                    key={c.job_type}
                    className="flex items-center justify-between rounded-lg px-2.5 py-2"
                    style={{ background: "var(--pill-bg)" }}
                  >
                    <div>
                      <div className="font-medium">
                        {c.job_type === "daily"
                          ? "每日自动选品（07:30）"
                          : "深度调研自动巡检（每 10 分钟）"}
                      </div>
                      <div
                        className="text-[11px]"
                        style={{ color: "var(--text-muted)" }}
                      >
                        {c.last_seen_at
                          ? `最近运行：${c.last_seen_at.slice(0, 16).replace("T", " ")}`
                          : "尚未运行"}
                      </div>
                    </div>
                    {c.overdue ? (
                      <AlertTriangle
                        size={14}
                        style={{ color: "var(--accent-amber)" }}
                      />
                    ) : (
                      <CheckCircle2
                        size={14}
                        style={{ color: "var(--accent-emerald)" }}
                      />
                    )}
                  </div>
                ))}

                <div
                  className="flex items-center justify-between rounded-lg px-2.5 py-2"
                  style={{ background: "var(--pill-bg)" }}
                >
                  <div>
                    <div className="font-medium">店小秘自有货盘</div>
                    <div
                      className="num text-[11px]"
                      style={{ color: "var(--text-muted)" }}
                    >
                      已同步 {health?.dxm_item_count ?? 0} 个 SKU ·{" "}
                      {health?.dxm_last_sync
                        ? health.dxm_last_sync.slice(0, 10)
                        : "未同步"}
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={handleDxmSync}
                    disabled={syncingDxm}
                    className="p-1.5 rounded-lg cursor-pointer border-0"
                    style={{
                      background: "var(--pill-active)",
                      color: "var(--text-primary)",
                    }}
                    title="立即同步店小秘货盘"
                  >
                    <RefreshCw
                      size={13}
                      className={syncingDxm ? "animate-spin" : ""}
                    />
                  </button>
                </div>

                <div
                  className="flex items-center justify-between rounded-lg px-2.5 py-2"
                  style={{ background: "var(--pill-bg)" }}
                >
                  <div>
                    <div className="font-medium">Google 云盘自动备份</div>
                    <div
                      className="num text-[11px]"
                      style={{ color: "var(--text-muted)" }}
                    >
                      {health?.drive_last_backup
                        ? health.drive_last_backup.slice(0, 16).replace("T", " ")
                        : "尚未备份"}
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={handleDriveBackup}
                    disabled={backingUp}
                    className="p-1.5 rounded-lg cursor-pointer border-0"
                    style={{
                      background: "var(--pill-active)",
                      color: "var(--text-primary)",
                    }}
                    title="立即云端备份"
                  >
                    <CloudUpload
                      size={13}
                      className={backingUp ? "animate-pulse" : ""}
                    />
                  </button>
                </div>
              </div>
            </Popover.Content>
          </Popover.Portal>
        </Popover.Root>

        <button
          type="button"
          onClick={() => onSelectTab("settings")}
          title={collapsed ? "系统设置" : undefined}
          className="flex items-center gap-2.5 rounded-[10px] px-2.5 py-2 text-[12.5px] font-medium transition-colors cursor-pointer border-0 text-left w-full"
          style={{
            background:
              activeTab === "settings" ? "var(--pill-active)" : "transparent",
            color:
              activeTab === "settings"
                ? "var(--text-primary)"
                : "var(--text-secondary)",
          }}
        >
          <Settings size={15} strokeWidth={1.5} />
          {!collapsed && <span>系统设置</span>}
        </button>

        <button
          type="button"
          onClick={() => void handleCopyVersion()}
          title={`当前版本 ${versionLabel}（点击复制）`}
          aria-label={`当前版本 ${versionLabel}，点击复制版本号`}
          className={`flex items-center rounded-[8px] px-2.5 py-1 text-[11px] transition-colors cursor-pointer border-0 bg-transparent w-full ${
            collapsed ? "justify-center" : "justify-between"
          }`}
          style={{
            color: copiedVersion ? "var(--accent-emerald)" : "var(--text-muted)",
          }}
        >
          {collapsed ? (
            <span
              data-testid="app-version"
              className="num font-mono text-[10px] truncate"
            >
              {copiedVersion ? "已复制" : versionLabel}
            </span>
          ) : (
            <>
              <span>{copiedVersion ? "已复制版本" : "当前版本"}</span>
              <span
                data-testid="app-version"
                className="num font-mono tracking-tight"
              >
                {versionLabel}
              </span>
            </>
          )}
        </button>
      </div>
    </aside>
  );
};
