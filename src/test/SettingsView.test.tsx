import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { describe, expect, it, vi, beforeEach } from "vitest";
import type { AntigravitySetupStatus, AppSettings } from "../types/api";

const mockInspect = vi.fn();
const mockTemplates = vi.fn();
const mockOneClick = vi.fn();
const mockSaveDxm = vi.fn();
const mockTestDxm = vi.fn();

vi.mock("../lib/tauri", () => ({
  api: {
    inspectAntigravitySetup: (...args: unknown[]) => mockInspect(...args),
    getAntigravityTemplates: (...args: unknown[]) => mockTemplates(...args),
    runAntigravityOneClickSetup: (...args: unknown[]) => mockOneClick(...args),
    saveDianxiaomiCredential: (...args: unknown[]) => mockSaveDxm(...args),
    testDianxiaomiConnection: (...args: unknown[]) => mockTestDxm(...args),
    openLocalPath: vi.fn().mockResolvedValue(undefined),
    applyAntigravityMcpConfig: vi.fn(),
    exportAntigravitySkills: vi.fn(),
    writeAntigravityAutomations: vi.fn(),
    listDriveSnapshots: vi.fn().mockResolvedValue([]),
    listAuditLog: vi.fn().mockResolvedValue([]),
  },
}));

import { SettingsView } from "../views/SettingsView";

const defaultSettings: AppSettings = {
  rec_count: 30,
  pass_cooldown_days: 90,
  resurface_sales_growth_pct: 50,
  watch_remind_days: 14,
  insight_interval_days: 7,
  max_running: 1,
  timezone: "Asia/Shanghai",
  confirm_credential_dispatch: false,
  autostart: true,
  category_scope_enabled: false,
  target_categories: [],
  economics: {
    fx_rub_per_cny: 12.44,
    commission_table: [],
    logistics_groups: [],
    platform_logistics_fee: { pct: 2, min_rub: 15, max_rub: 200 },
    ads_pct: 8,
    payout_fx_pct: 2,
    target_margin_pct: 15,
    return_loss_factor: 0.1,
    updated_at: "2026-12-15",
  },
};

const initialStatus: AntigravitySetupStatus = {
  config_dir: "C:\\Users\\demo\\.gemini\\config",
  config_dir_exists: true,
  mcp_configured: false,
  mcp_path_matches: false,
  mcp_configured_command: null,
  expected_bridge_path: "D:\\OzonSelection\\ozon-sel-mcp.exe",
  skills_installed: false,
  skills_up_to_date: false,
  installed_skills: [],
  daily_automation_installed: false,
  daily_automation_schedule: null,
  daily_hour: 7,
  daily_minute: 30,
  research_automation_installed: false,
  research_automation_schedule: null,
  research_interval_minutes: 10,
  timezone: "Asia/Shanghai",
  all_ready: false,
  needs_attention_reasons: ["尚未配置 AI 助手数据连接"],
};

describe("SettingsView One-Click Antigravity Auto-Setup", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInspect.mockResolvedValue(initialStatus);
    mockTemplates.mockResolvedValue({
      mcp_config_path: "C:\\Users\\demo\\.gemini\\config\\mcp_config.json",
      mcp_snippet: { mcpServers: { "ozon-selection": { command: "ozon-sel-mcp.exe", args: ["--stdio"] } } },
      skills_target_dir: "C:\\Users\\demo\\.gemini\\config\\skills",
      sidecars_target_dir: "C:\\Users\\demo\\.gemini\\config\\sidecars",
      daily_schedule: "30 7 * * *",
      daily_prompt: "daily",
      research_schedule: "*/10 * * * *",
      research_prompt: "research",
      model: "gemini-4-neon-high",
      model_label: "Gemini 4 neon HIGH",
    });
  });

  it("renders status lights and runs one-click auto-setup with chosen schedule", async () => {
    const readyStatus: AntigravitySetupStatus = {
      ...initialStatus,
      mcp_configured: true,
      mcp_path_matches: true,
      skills_installed: true,
      skills_up_to_date: true,
      installed_skills: ["seerfar-ozon-product-selection", "ozon-deep-research"],
      daily_automation_installed: true,
      daily_hour: 8,
      daily_minute: 0,
      research_automation_installed: true,
      research_interval_minutes: 30,
      all_ready: true,
      needs_attention_reasons: [],
    };
    mockOneClick.mockResolvedValue({
      mcp: { config_path: "mcp_config.json", backup_path: null, generated_snippet: {} },
      skills: { target_dir: "skills", exported_skills: ["seerfar-ozon-product-selection", "ozon-deep-research"], files_copied: 10 },
      automations: {
        sidecars_dir: "sidecars",
        automations: [
          { sidecar_id: "ozon-daily-selection", display_name: "Ozon 每日选品", config_path: "a", schedule: "CRON_TZ=Asia/Shanghai 0 8 * * *", model: "gemini-4-neon-high" },
          { sidecar_id: "ozon-deep-research-poll", display_name: "Ozon 深度调研轮询", config_path: "b", schedule: "CRON_TZ=Asia/Shanghai */30 * * * *", model: "gemini-4-neon-high" },
        ],
      },
      status: readyStatus,
    });

    const onRefreshAll = vi.fn().mockResolvedValue(undefined);
    render(
      <SettingsView
        initialSection="wizard"
        settings={defaultSettings}
        credentials={[]}
        lastMcpEvent={null}
        onSaveSettings={vi.fn().mockResolvedValue(undefined)}
        onRefreshAll={onRefreshAll}
      />
    );

    await waitFor(() => {
      expect(screen.getByText("自动选品环境一键配置")).toBeInTheDocument();
    });

    fireEvent.change(screen.getByLabelText("每日选品小时"), { target: { value: "8" } });
    fireEvent.change(screen.getByLabelText("每日选品分钟"), { target: { value: "0" } });
    fireEvent.change(screen.getByLabelText("深度调研检查频率"), { target: { value: "30" } });

    const btn = screen.getByRole("button", { name: /一键自动配置/ });
    fireEvent.click(btn);

    await waitFor(() => {
      expect(mockOneClick).toHaveBeenCalledWith({
        daily_hour: 8,
        daily_minute: 0,
        research_interval_minutes: 30,
        timezone: "Asia/Shanghai",
      });
    });

    await waitFor(() => {
      expect(screen.getByText(/全部自动配置已写入成功/)).toBeInTheDocument();
    });
    expect(onRefreshAll).toHaveBeenCalled();
  });

  it("trims Dianxiaomi credentials on save and refreshes status after connection test", async () => {
    mockSaveDxm.mockResolvedValue(undefined);
    mockTestDxm.mockResolvedValue(2);
    const onRefreshAll = vi.fn().mockResolvedValue(undefined);

    render(
      <SettingsView
        initialSection="credentials"
        settings={defaultSettings}
        credentials={[]}
        lastMcpEvent={null}
        onSaveSettings={vi.fn().mockResolvedValue(undefined)}
        onRefreshAll={onRefreshAll}
      />
    );

    fireEvent.change(screen.getByPlaceholderText("APP ID (clientId)"), {
      target: { value: " f2abc987d43 " },
    });
    fireEvent.change(screen.getByPlaceholderText("APP Secret"), {
      target: { value: " secret123\n" },
    });
    fireEvent.change(screen.getByPlaceholderText("ACCESS_TOKEN"), {
      target: { value: " acc_token " },
    });
    fireEvent.change(screen.getByPlaceholderText("REFRESH_TOKEN"), {
      target: { value: " ref_token " },
    });

    fireEvent.click(screen.getByRole("button", { name: "保存密钥" }));

    await waitFor(() => {
      expect(mockSaveDxm).toHaveBeenCalledWith(
        "f2abc987d43",
        "secret123",
        "acc_token",
        "ref_token"
      );
    });
    expect(onRefreshAll).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "测试连通性" }));

    await waitFor(() => {
      expect(screen.getByText(/检测到 2 个已授权 Ozon 店铺/)).toBeInTheDocument();
    });
    expect(onRefreshAll).toHaveBeenCalledTimes(2);
  });

  it("places configurable insight cycle and disabled-by-default advanced selection mode in General, and removes glass/motion toggles", async () => {
    const onSaveSettings = vi.fn().mockResolvedValue(undefined);
    render(
      <SettingsView
        initialSection="general"
        settings={defaultSettings}
        credentials={[]}
        lastMcpEvent={null}
        onSaveSettings={onSaveSettings}
        onRefreshAll={vi.fn().mockResolvedValue(undefined)}
      />
    );

    // Removed toggles must not exist
    expect(screen.queryByText(/降低毛玻璃透明度/)).not.toBeInTheDocument();
    expect(screen.queryByText(/减弱界面动效/)).not.toBeInTheDocument();

    // Advanced selection mode is now in General, collapsed and disabled by default
    const advBtn = screen.getByRole("button", { name: /高级选品模式/ });
    expect(advBtn).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByText(/未开启 · 全类目自动选品/)).toBeInTheDocument();
    fireEvent.click(advBtn);
    expect(screen.getByLabelText("启用限定类目选品")).not.toBeChecked();

    // Insight interval cycle defaults to 7 days and supports presets + custom values
    const cycleInput = screen.getByLabelText("市场大盘分析报告周期（天）") as HTMLInputElement;
    expect(cycleInput.value).toBe("7");

    fireEvent.click(screen.getByRole("button", { name: "每 3 天" }));
    expect(cycleInput.value).toBe("3");

    fireEvent.change(cycleInput, { target: { value: "10" } });
    fireEvent.click(screen.getByRole("button", { name: "保存设置" }));

    await waitFor(() => {
      expect(onSaveSettings).toHaveBeenCalledWith(
        expect.objectContaining({
          insight_interval_days: 10,
          category_scope_enabled: false,
        })
      );
    });

    // Switch to wizard ("自动选品任务"): Advanced selection mode must NOT appear there
    fireEvent.click(screen.getByRole("button", { name: "自动选品任务" }));
    await waitFor(() => {
      expect(screen.getByText("自动选品环境一键配置")).toBeInTheDocument();
    });
    expect(screen.queryByRole("button", { name: /高级选品模式/ })).not.toBeInTheDocument();
  });
});
