import { getVersion } from "@tauri-apps/api/app";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  AntigravitySetupStatus,
  AntigravityTemplates,
  AppSettings,
  AuditLogEntry,
  AutomationScheduleConfig,
  AutomationsWriteResult,
  CandidatePoolItem,
  CredentialStatusItem,
  DecisionInput,
  DecisionRecord,
  DevelopedPoolSummary,
  DriveSnapshotEntry,
  FeedbackSummary,
  HtmlExportResult,
  InsightHistoryEntry,
  OneClickSetupResult,
  PassedPoolItem,
  RecRunDetailResponse,
  RecRunSummary,
  ResearchReportView,
  ResearchTaskView,
  SystemHealthStatus,
  TodayQueueResponse,
  WatchPoolItem,
} from "../types/api";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getAppVersion(fallback: string): Promise<string> {
  if (!isTauriRuntime()) {
    return fallback;
  }
  try {
    const version = await getVersion();
    return version || fallback;
  } catch {
    return fallback;
  }
}

export function resolveImageSrc(cachedPath?: string, remoteUrl?: string): string | null {
  if (cachedPath && isTauriRuntime()) {
    return convertFileSrc(cachedPath);
  }
  if (remoteUrl) {
    return remoteUrl;
  }
  return null;
}

export async function openExternalUrl(url: string): Promise<void> {
  if (isTauriRuntime()) {
    await openUrl(url);
  } else {
    window.open(url, "_blank", "noopener,noreferrer");
  }
}

export async function subscribeAppEvents(
  handler: (payload: Record<string, any>) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<Record<string, any>>("ozon-event", (event) => {
    handler(event.payload);
  });
}

export async function getNativeWindowTheme(): Promise<"light" | "dark" | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  try {
    const t = await getCurrentWindow().theme();
    return t === "dark" || t === "light" ? t : null;
  } catch {
    return null;
  }
}

export async function subscribeNativeThemeChanged(
  handler: (theme: "light" | "dark") => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  try {
    return await getCurrentWindow().onThemeChanged(({ payload }) => {
      if (payload === "dark" || payload === "light") {
        handler(payload);
      }
    });
  } catch {
    return () => {};
  }
}

export const api = {
  getTodayQueue: () => invoke<TodayQueueResponse>("get_today_queue"),
  submitDecision: (input: DecisionInput) =>
    invoke<DecisionRecord>("submit_decision", { input }),
  undoLastDecision: () => invoke<DecisionRecord | null>("undo_last_decision"),

  listRecRuns: (limit?: number) =>
    invoke<RecRunSummary[]>("list_rec_runs", { limit: limit ?? 60 }),
  getRecRunDetail: (runDate: string) =>
    invoke<RecRunDetailResponse>("get_rec_run_detail", { runDate }),
  listInsightHistory: (limit?: number) =>
    invoke<InsightHistoryEntry[]>("list_insight_history", { limit: limit ?? 30 }),
  listPassedPool: (limit?: number) =>
    invoke<PassedPoolItem[]>("list_passed_pool", { limit: limit ?? 200 }),
  restorePassedItem: (productKey: string) =>
    invoke<void>("restore_passed_item", { productKey }),
  listLatestResearchReports: () =>
    invoke<ResearchReportView[]>("list_latest_research_reports"),
  exportRunHtmlReport: (runDate: string) =>
    invoke<HtmlExportResult>("export_run_html_report", { runDate }),
  openLocalPath: (path: string) => invoke<void>("open_local_path", { path }),

  listResearchTasks: () => invoke<ResearchTaskView[]>("list_research_tasks"),
  enqueueResearchTask: (productKey: string, priority?: number, userNote?: string) =>
    invoke<ResearchTaskView>("enqueue_research_task", {
      productKey,
      priority: priority ?? 0,
      userNote: userNote ?? null,
    }),
  boostResearchTask: (taskId: string) =>
    invoke<void>("boost_research_task", { taskId }),
  cancelResearchTask: (taskId: string) =>
    invoke<void>("cancel_research_task", { taskId }),
  retryResearchTask: (taskId: string) =>
    invoke<void>("retry_research_task", { taskId }),
  listReportsForProduct: (productKey: string) =>
    invoke<ResearchReportView[]>("list_reports_for_product", { productKey }),

  listWatchPool: () => invoke<WatchPoolItem[]>("list_watch_pool"),
  listCandidatePool: () => invoke<CandidatePoolItem[]>("list_candidate_pool"),
  updateCandidateStage: (productKey: string, stage: string, notes?: string) =>
    invoke<void>("update_candidate_stage", {
      productKey,
      stage,
      notes: notes ?? null,
    }),
  linkDevelopedProduct: (
    productKey: string,
    dxmSkuCode?: string,
    ozonProductId?: string
  ) =>
    invoke<void>("link_developed_product", {
      productKey,
      dxmSkuCode: dxmSkuCode ?? null,
      ozonProductId: ozonProductId ?? null,
    }),
  getDevelopedPoolSummary: () =>
    invoke<DevelopedPoolSummary>("get_developed_pool_summary"),
  getFeedbackSummary: () => invoke<FeedbackSummary>("get_feedback_summary"),

  getSettings: () => invoke<AppSettings>("get_settings"),
  updateSettings: (settings: AppSettings) =>
    invoke<AppSettings>("update_settings", { settings }),
  getSystemHealth: () => invoke<SystemHealthStatus>("get_system_health"),
  listAuditLog: (toolFilter?: string, limit?: number) =>
    invoke<AuditLogEntry[]>("list_audit_log", {
      toolFilter: toolFilter ?? null,
      limit: limit ?? 100,
    }),
  getPlatformVibrancyMode: () => invoke<string>("get_platform_vibrancy_mode"),

  listCredentialStatuses: () =>
    invoke<CredentialStatusItem[]>("list_credential_statuses"),
  saveSeerfarCredential: (username: string, password: string) =>
    invoke<void>("save_seerfar_credential", { username, password }),
  saveDianxiaomiCredential: (
    appId: string,
    appSecret: string,
    accessToken: string,
    refreshToken: string
  ) =>
    invoke<void>("save_dianxiaomi_credential", {
      appId,
      appSecret,
      accessToken,
      refreshToken,
    }),
  testDianxiaomiConnection: () => invoke<number>("test_dianxiaomi_connection"),
  triggerDxmSync: () => invoke<Record<string, any>>("trigger_dxm_sync"),
  deleteCredential: (system: string) =>
    invoke<void>("delete_credential", { system }),

  connectGoogleDrive: () =>
    invoke<{ authorize_url: string; redirect_uri: string }>("connect_google_drive"),
  startGoogleDriveOAuth: (clientId?: string, clientSecret?: string) =>
    invoke<{ authorize_url: string; redirect_uri: string }>(
      "start_google_drive_oauth",
      {
        clientId: clientId || null,
        clientSecret: clientSecret || null,
      }
    ),
  completeGoogleDriveOAuth: (authCode: string) =>
    invoke<void>("complete_google_drive_oauth", { authCode }),
  triggerDriveBackup: () => invoke<string>("trigger_drive_backup"),
  listDriveSnapshots: () => invoke<DriveSnapshotEntry[]>("list_drive_snapshots"),
  restoreDriveSnapshot: (fileId: string) =>
    invoke<string>("restore_drive_snapshot", { fileId }),
  takeoverDeviceLock: () => invoke<void>("takeover_device_lock"),

  getAntigravityTemplates: () =>
    invoke<AntigravityTemplates>("get_antigravity_templates"),
  applyAntigravityMcpConfig: (customPath?: string) =>
    invoke<{ config_path: string; backup_path?: string; generated_snippet: Record<string, unknown> }>(
      "apply_antigravity_mcp_config",
      { customPath: customPath || null }
    ),
  exportAntigravitySkills: (customDir?: string) =>
    invoke<{ target_dir: string; exported_skills: string[]; files_copied: number }>(
      "export_antigravity_skills",
      { customDir: customDir || null }
    ),
  inspectAntigravitySetup: () =>
    invoke<AntigravitySetupStatus>("inspect_antigravity_setup"),
  writeAntigravityAutomations: (schedule?: AutomationScheduleConfig) =>
    invoke<AutomationsWriteResult>("write_antigravity_automations", {
      schedule: schedule ?? null,
    }),
  runAntigravityOneClickSetup: (schedule?: AutomationScheduleConfig) =>
    invoke<OneClickSetupResult>("run_antigravity_one_click_setup", {
      schedule: schedule ?? null,
    }),
};
