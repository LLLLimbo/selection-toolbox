import React, { useCallback, useEffect, useState } from "react";
import { Lock, Sparkles, X } from "lucide-react";
import { Sidebar, type NavTab } from "./components/Sidebar";
import { MarketDashboardView } from "./views/MarketDashboardView";
import { ExploreQueueView } from "./views/ExploreQueueView";
import { DeepResearchView } from "./views/DeepResearchView";
import { HistoryReportsView } from "./views/HistoryReportsView";
import { SelectionPoolsView } from "./views/SelectionPoolsView";
import { SettingsView } from "./views/SettingsView";
import {
  api,
  getAppVersion,
  isTauriRuntime,
  subscribeAppEvents,
} from "./lib/tauri";
import { APP_VERSION } from "./lib/version";
import type {
  AntigravitySetupStatus,
  AppSettings,
  CandidatePoolItem,
  CredentialStatusItem,
  DecisionInput,
  DevelopedPoolSummary,
  FeedbackSummary,
  InsightHistoryEntry,
  PassedPoolItem,
  RecRunSummary,
  ResearchReportView,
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
  category_scope_enabled: false,
  target_categories: [],
  economics: {
    fx_rub_per_cny: 12.44,
    commission_table: [
      { category_match: "*", price_max_rub: 1500, pct: 12 },
      { category_match: "*", price_max_rub: null, pct: 15 },
    ],
    logistics_groups: [
      { name: "Extra Small", max_weight_g: 500, max_price_rub: 1500, base_cny: 3.37, per_g_cny: 0.0281 },
      { name: "Budget", max_weight_g: 2000, max_price_rub: 1500, base_cny: 25.83, per_g_cny: 0.0191 },
      { name: "Small", max_weight_g: 2000, max_price_rub: 7000, base_cny: 17.97, per_g_cny: 0.0281 },
      { name: "Big", max_weight_g: 25000, max_price_rub: null, base_cny: 40.44, per_g_cny: 0.0191 },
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

  const [focusExploreKey, setFocusExploreKey] = useState<string | null>(null);
  const [focusResearchKey, setFocusResearchKey] = useState<string | null>(null);

  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [queue, setQueue] = useState<TodayQueueResponse | null>(null);
  const [tasks, setTasks] = useState<ResearchTaskView[]>([]);
  const [latestReports, setLatestReports] = useState<ResearchReportView[]>([]);
  const [runs, setRuns] = useState<RecRunSummary[]>([]);
  const [insights, setInsights] = useState<InsightHistoryEntry[]>([]);
  const [watchPool, setWatchPool] = useState<WatchPoolItem[]>([]);
  const [candidatePool, setCandidatePool] = useState<CandidatePoolItem[]>([]);
  const [passedPool, setPassedPool] = useState<PassedPoolItem[]>([]);
  const [developedSummary, setDevelopedSummary] = useState<DevelopedPoolSummary | null>(null);
  const [feedback, setFeedback] = useState<FeedbackSummary | null>(null);
  const [credentials, setCredentials] = useState<CredentialStatusItem[]>([]);
  const [health, setHealth] = useState<SystemHealthStatus | null>(null);
  const [appVersion, setAppVersion] = useState<string>(APP_VERSION);
  const [agSetupStatus, setAgSetupStatus] = useState<AntigravitySetupStatus | null>(null);
  const [setupBannerDismissed, setSetupBannerDismissed] = useState(false);
  const [lastMcpEvent, setLastMcpEvent] = useState<{
    tool_name: string;
    result: string;
    ts: string;
  } | null>(null);

  const refreshAll = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [q, t, lr, r, ins, w, c, pp, d, f, s, creds, h, ag] = await Promise.all([
        api.getTodayQueue(),
        api.listResearchTasks(),
        api.listLatestResearchReports(),
        api.listRecRuns(60),
        api.listInsightHistory(30),
        api.listWatchPool(),
        api.listCandidatePool(),
        api.listPassedPool(200),
        api.getDevelopedPoolSummary(),
        api.getFeedbackSummary(),
        api.getSettings(),
        api.listCredentialStatuses(),
        api.getSystemHealth(),
        api.inspectAntigravitySetup().catch(() => null),
      ]);
      setQueue(q);
      setTasks(t);
      setLatestReports(lr);
      setRuns(r);
      setInsights(ins);
      setWatchPool(w);
      setCandidatePool(c);
      setPassedPool(pp);
      setDevelopedSummary(d);
      setFeedback(f);
      setSettings(s);
      setCredentials(creds);
      setHealth(h);
      setAgSetupStatus(ag);
    } catch (e) {
      console.error("Failed to refresh state:", e);
    }
  }, []);

  useEffect(() => {
    void refreshAll();
    void getAppVersion(APP_VERSION).then((ver) => setAppVersion(ver));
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

  const handleJumpToProduct = (productKey: string) => {
    setFocusExploreKey(productKey);
    setActiveTab("explore");
  };

  const handleJumpToResearchReport = (productKey?: string) => {
    setFocusResearchKey(productKey ?? null);
    setActiveTab("research");
  };

  const readOnlyLock = health?.read_only_lock?.is_other_device
    ? health.read_only_lock
    : null;

  const allTodayProducts = queue?.all_items ?? queue?.items ?? [];

  return (
    <div
      className="h-screen w-screen flex flex-col overflow-hidden"
      style={{ background: "var(--shell-bg)" }}
    >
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
              只读模式：另一台电脑（{readOnlyLock.hostname}）正在使用中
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
            同步最新数据并切换为本机操作
          </button>
        </div>
      )}

      {!readOnlyLock &&
        agSetupStatus &&
        !agSetupStatus.all_ready &&
        !setupBannerDismissed &&
        !(activeTab === "settings" && settingsSection === "wizard") && (
          <div
            className="h-9 px-4 flex items-center justify-between text-[12px] shrink-0"
            style={{
              background: "rgba(37, 99, 235, 0.1)",
              borderBottom: "1px solid rgba(37, 99, 235, 0.22)",
            }}
          >
            <span className="inline-flex items-center gap-2 font-medium truncate">
              <Sparkles size={13} style={{ color: "var(--accent-blue)" }} />
              <span className="truncate">
                自动选品环境待配置：
                {agSetupStatus.needs_attention_reasons[0] || "点击右侧按钮即可一键自动完成"}
              </span>
            </span>
            <div className="flex items-center gap-2 shrink-0">
              <button
                type="button"
                onClick={() => {
                  setSettingsSection("wizard");
                  setActiveTab("settings");
                }}
                className="px-3 py-0.5 rounded-full text-[11.5px] font-semibold cursor-pointer border-0 text-white"
                style={{ background: "var(--accent-blue)" }}
              >
                前往一键配置
              </button>
              <button
                type="button"
                aria-label="暂时收起提示"
                onClick={() => setSetupBannerDismissed(true)}
                className="p-0.5 rounded bg-transparent border-0 cursor-pointer"
                style={{ color: "var(--text-muted)" }}
              >
                <X size={13} />
              </button>
            </div>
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
            explore: allTodayProducts.length,
            research: latestReports.length || tasks.length,
            history: runs.length,
            pools:
              watchPool.length +
              candidatePool.length +
              (developedSummary?.items.length ?? 0),
          }}
          health={health}
          appVersion={appVersion}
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
          {activeTab === "market" && (
            <MarketDashboardView
              insights={insights}
              fallbackInsight={queue?.insight}
              fallbackRunDate={queue?.run_date}
              products={allTodayProducts}
              theme={settings.theme}
              onToggleTheme={() => void handleToggleTheme()}
              onJumpToProduct={handleJumpToProduct}
              onJumpToQueue={() => setActiveTab("explore")}
            />
          )}

          {activeTab === "explore" && (
            <ExploreQueueView
              queue={queue}
              theme={settings.theme}
              focusProductKey={focusExploreKey}
              onClearFocus={() => setFocusExploreKey(null)}
              onToggleTheme={() => void handleToggleTheme()}
              onDecide={handleDecide}
              onUndo={handleUndo}
              onJumpToPools={() => setActiveTab("pools")}
              onJumpToResearch={(pk) => handleJumpToResearchReport(pk)}
              onJumpToHistory={() => setActiveTab("history")}
              onJumpToMarket={() => setActiveTab("market")}
            />
          )}

          {activeTab === "research" && (
            <DeepResearchView
              tasks={tasks}
              latestReports={latestReports}
              products={allTodayProducts}
              economics={settings.economics}
              focusProductKey={focusResearchKey}
              onClearFocus={() => setFocusResearchKey(null)}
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
                await api.enqueueResearchTask(pk, 10, "运营手动发起重新调研");
                await refreshAll();
              }}
            />
          )}

          {activeTab === "history" && (
            <HistoryReportsView
              runs={runs}
              onRefreshAll={refreshAll}
              onJumpToReport={(pk) => handleJumpToResearchReport(pk)}
            />
          )}

          {activeTab === "pools" && (
            <SelectionPoolsView
              watchPool={watchPool}
              candidatePool={candidatePool}
              passedPool={passedPool}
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
              onRestorePassed={async (productKey) => {
                await api.restorePassedItem(productKey);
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
