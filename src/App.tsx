import React, { useCallback, useEffect, useState } from "react";
import { Lock } from "lucide-react";
import { Sidebar, type NavTab } from "./components/Sidebar";
import { ExploreQueueView } from "./views/ExploreQueueView";
import { DeepResearchView } from "./views/DeepResearchView";
import { SelectionPoolsView } from "./views/SelectionPoolsView";
import { SettingsView } from "./views/SettingsView";
import { api, isTauriRuntime, subscribeAppEvents } from "./lib/tauri";
import type {
  AppSettings,
  CandidatePoolItem,
  CredentialStatusItem,
  DecisionInput,
  DevelopedPoolSummary,
  FeedbackSummary,
  ResearchTaskView,
  SystemHealthStatus,
  TodayQueueResponse,
  WatchPoolItem,
} from "./types/api";

const DEFAULT_SETTINGS: AppSettings = {
  rec_count: 30,
  pass_cooldown_days: 90,
  resurface_sales_growth_pct: 50,
  watch_remind_days: 14,
  max_running: 1,
  timezone: "Asia/Shanghai",
  confirm_credential_dispatch: false,
  theme: "light",
  reduced_transparency: false,
  reduced_motion: false,
  autostart: true,
  economics: {
    fx_rub_per_cny: 12.44,
    commission_table: [{ category_match: "*", price_max_rub: 1500, pct: 12 }],
    logistics_groups: [
      { name: "Extra Small", max_weight_g: 500, max_price_rub: 1500, base_cny: 3.37, per_g_cny: 0.0281 },
      { name: "Small", max_weight_g: 2000, max_price_rub: 7000, base_cny: 11.5, per_g_cny: 0.0365 },
      { name: "Big", max_weight_g: 25000, max_price_rub: null, base_cny: 24.0, per_g_cny: 0.042 },
    ],
    platform_logistics_fee: { pct: 2, min_rub: 15, max_rub: 200 },
    ads_pct: 8,
    payout_fx_pct: 2,
    target_margin_pct: 15,
    return_loss_factor: 0.1,
    updated_at: "2026-12-14",
  },
};

export const App: React.FC = () => {
  const [activeTab, setActiveTab] = useState<NavTab>("explore");
  const [settingsSection, setSettingsSection] = useState<
    "general" | "economics" | "credentials" | "wizard" | "cloud" | "audit"
  >("general");

  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [queue, setQueue] = useState<TodayQueueResponse | null>(null);
  const [tasks, setTasks] = useState<ResearchTaskView[]>([]);
  const [watchPool, setWatchPool] = useState<WatchPoolItem[]>([]);
  const [candidatePool, setCandidatePool] = useState<CandidatePoolItem[]>([]);
  const [developedSummary, setDevelopedSummary] = useState<DevelopedPoolSummary | null>(null);
  const [feedback, setFeedback] = useState<FeedbackSummary | null>(null);
  const [credentials, setCredentials] = useState<CredentialStatusItem[]>([]);
  const [health, setHealth] = useState<SystemHealthStatus | null>(null);
  const [lastMcpEvent, setLastMcpEvent] = useState<{
    tool_name: string;
    result: string;
    ts: string;
  } | null>(null);

  const refreshAll = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [q, t, w, c, d, f, s, creds, h] = await Promise.all([
        api.getTodayQueue(),
        api.listResearchTasks(),
        api.listWatchPool(),
        api.listCandidatePool(),
        api.getDevelopedPoolSummary(),
        api.getFeedbackSummary(),
        api.getSettings(),
        api.listCredentialStatuses(),
        api.getSystemHealth(),
      ]);
      setQueue(q);
      setTasks(t);
      setWatchPool(w);
      setCandidatePool(c);
      setDevelopedSummary(d);
      setFeedback(f);
      setSettings(s);
      setCredentials(creds);
      setHealth(h);
    } catch (e) {
      console.error("Failed to refresh state:", e);
    }
  }, []);

  useEffect(() => {
    void refreshAll();
    if (isTauriRuntime()) {
      api
        .getPlatformVibrancyMode()
        .then((mode) => {
          document.documentElement.setAttribute(
            "data-vibrancy",
            mode === "css-fallback" ? "css" : "native"
          );
        })
        .catch(() => {});
    }

    let unlisten: (() => void) | undefined;
    subscribeAppEvents((ev) => {
      if (ev.type === "mcp_tool_called") {
        setLastMcpEvent({
          tool_name: String(ev.tool_name),
          result: String(ev.result),
          ts: String(ev.ts),
        });
      }
      if (
        ev.type === "recommendations_updated" ||
        ev.type === "research_task_updated" ||
        ev.type === "research_report_submitted" ||
        ev.type === "run_status_reported" ||
        ev.type === "google_drive_connected"
      ) {
        void refreshAll();
      }
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      if (unlisten) unlisten();
    };
  }, [refreshAll]);

  // Apply theme & accessibility tokens to document root
  useEffect(() => {
    const root = document.documentElement;
    root.setAttribute("data-theme", settings.theme);

    const sysReduceMotion =
      typeof window !== "undefined" &&
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const sysReduceTransparency =
      typeof window !== "undefined" &&
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-reduced-transparency: reduce)").matches;

    root.setAttribute(
      "data-reduced-transparency",
      String(settings.reduced_transparency || sysReduceTransparency)
    );
    root.setAttribute(
      "data-reduced-motion",
      String(settings.reduced_motion || sysReduceMotion)
    );
  }, [settings.theme, settings.reduced_transparency, settings.reduced_motion]);

  const handleToggleTheme = async () => {
    const next: AppSettings = {
      ...settings,
      theme: settings.theme === "light" ? "dark" : "light",
    };
    setSettings(next);
    if (isTauriRuntime()) {
      await api.updateSettings(next).catch(() => {});
    }
  };

  const handleSaveSettings = async (next: AppSettings) => {
    const saved = isTauriRuntime() ? await api.updateSettings(next) : next;
    setSettings(saved);
  };

  const handleDecide = async (input: DecisionInput) => {
    await api.submitDecision(input);
    await refreshAll();
  };

  const handleUndo = async () => {
    await api.undoLastDecision();
    await refreshAll();
  };

  const readOnlyLock = health?.read_only_lock?.is_other_device
    ? health.read_only_lock
    : null;

  return (
    <div
      className="h-screen w-screen flex flex-col overflow-hidden"
      style={{ background: "var(--shell-bg)" }}
    >
      {/* 36px Multi-Device Read-Only Lock Banner (Section 11.4.3) */}
      {readOnlyLock && (
        <div
          className="h-9 px-4 flex items-center justify-between text-[12px] shrink-0"
          style={{
            background: "rgba(245, 158, 11, 0.16)",
            borderBottom: "1px solid rgba(245, 158, 11, 0.28)",
          }}
        >
          <span className="inline-flex items-center gap-2 font-medium">
            <Lock size={13} />
            <span>
              只读模式：另一台设备（{readOnlyLock.hostname}）正在使用中
            </span>
          </span>
          <button
            type="button"
            onClick={async () => {
              await api.takeoverDeviceLock();
              await refreshAll();
            }}
            className="px-3 py-0.5 rounded-full text-[11.5px] font-semibold cursor-pointer border-0 text-white"
            style={{ background: "var(--accent-amber)" }}
          >
            拉取最新快照并接管
          </button>
        </div>
      )}

      <div className="flex-1 flex overflow-hidden min-h-0">
        <Sidebar
          activeTab={activeTab}
          onSelectTab={(tab) => {
            setActiveTab(tab);
            if (tab === "settings") setSettingsSection("general");
          }}
          counts={{
            explore: queue?.items.length ?? 0,
            research: tasks.filter((t) => t.status === "running" || t.status === "queued").length,
            pools:
              watchPool.length +
              candidatePool.length +
              (developedSummary?.items.length ?? 0),
          }}
          health={health}
          onTriggerDxmSync={async () => {
            await api.triggerDxmSync();
            await refreshAll();
          }}
          onTriggerDriveBackup={async () => {
            await api.triggerDriveBackup();
            await refreshAll();
          }}
          onOpenWizard={() => {
            setSettingsSection("wizard");
            setActiveTab("settings");
          }}
        />

        <main className="flex-1 flex flex-col overflow-hidden min-w-0">
          {activeTab === "explore" && (
            <ExploreQueueView
              queue={queue}
              theme={settings.theme}
              onToggleTheme={() => void handleToggleTheme()}
              onDecide={handleDecide}
              onUndo={handleUndo}
              onLoadSample={async () => {
                await api.loadSamplePreviewData();
                await refreshAll();
              }}
              onJumpToPools={() => setActiveTab("pools")}
              onJumpToResearch={() => setActiveTab("research")}
            />
          )}

          {activeTab === "research" && (
            <DeepResearchView
              tasks={tasks}
              onRefresh={refreshAll}
              onBoost={async (id) => {
                await api.boostResearchTask(id);
                await refreshAll();
              }}
              onCancel={async (id) => {
                await api.cancelResearchTask(id);
                await refreshAll();
              }}
              onRetry={async (id) => {
                await api.retryResearchTask(id);
                await refreshAll();
              }}
              onRerun={async (pk) => {
                await api.enqueueResearchTask(pk, 10, "用户手动重跑新版调研");
                await refreshAll();
              }}
            />
          )}

          {activeTab === "pools" && (
            <SelectionPoolsView
              watchPool={watchPool}
              candidatePool={candidatePool}
              developedSummary={developedSummary}
              feedback={feedback}
              onWatchAction={async (productKey, action) => {
                await api.submitDecision({
                  product_key: productKey,
                  action,
                  reason_code: action === "pass" ? "other" : null,
                  reason_note: action === "pass" ? "观察期满移出" : null,
                });
                await refreshAll();
              }}
              onUpdateCandidateStage={async (pk, stage) => {
                await api.updateCandidateStage(pk, stage);
                await refreshAll();
              }}
              onLinkDeveloped={async (pk, sku, ozonId) => {
                await api.linkDevelopedProduct(pk, sku, ozonId);
                await refreshAll();
              }}
            />
          )}

          {activeTab === "settings" && (
            <SettingsView
              initialSection={settingsSection}
              settings={settings}
              credentials={credentials}
              lastMcpEvent={lastMcpEvent}
              onSaveSettings={handleSaveSettings}
              onRefreshAll={refreshAll}
            />
          )}
        </main>
      </div>
    </div>
  );
};

export default App;
