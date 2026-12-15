export interface CommissionRule {
  category_match: string;
  price_max_rub: number | null;
  pct: number;
}

export interface LogisticsGroup {
  name: string;
  max_weight_g: number;
  max_price_rub: number | null;
  base_cny: number;
  per_g_cny: number;
}

export interface PlatformLogisticsFee {
  pct: number;
  min_rub: number;
  max_rub: number;
}

export interface EconomicsConfig {
  fx_rub_per_cny: number;
  commission_table: CommissionRule[];
  logistics_groups: LogisticsGroup[];
  platform_logistics_fee: PlatformLogisticsFee;
  ads_pct: number;
  payout_fx_pct: number;
  target_margin_pct: number;
  return_loss_factor: number;
  updated_at: string;
}

export interface TargetCategoryRule {
  id: string;
  name_zh: string;
  path_zh: string;
  name_en: string;
  name_ru: string;
  quota: number;
}

export interface AppSettings {
  rec_count: number;
  pass_cooldown_days: number;
  resurface_sales_growth_pct: number;
  watch_remind_days: number;
  max_running: number;
  timezone: string;
  confirm_credential_dispatch: boolean;
  theme: "light" | "dark";
  reduced_transparency: boolean;
  reduced_motion: boolean;
  autostart: boolean;
  category_scope_enabled: boolean;
  target_categories: TargetCategoryRule[];
  economics: EconomicsConfig;
}

export interface CoreKeyword {
  ru: string;
  zh?: string | null;
  monthly_searches?: number | null;
  search_growth_pct?: number | null;
  market_space?: number | null;
  concentration_pct?: number | null;
  return_rate_pct?: number | null;
  avg_price_rub?: number | null;
}

export interface LongTailKeyword {
  ru: string;
  zh?: string | null;
  monthly_searches?: number | null;
  growth_pct?: number | null;
}

export interface DimensionScores {
  demand: number;
  trend: number;
  comp: number;
  proof: number;
  after: number;
  window: number;
  ship: number;
}

export interface PrecedentItem {
  sku: string;
  price_rub?: number | null;
  sales_30d?: number | null;
  growth_pct?: number | null;
  reviews?: number | null;
  gross_margin_pct?: number | null;
}

export interface EconomicsEstimate {
  logistics_group: string;
  logistics_cny: number;
  purchase_ceiling_cny: number;
  assumptions_note?: string | null;
}

export interface ExploreCardItem {
  product_key: string;
  sku: string;
  ozon_url?: string | null;
  title_ru: string;
  title_zh?: string | null;
  category?: string | null;
  image_urls: string[];
  cached_images: string[];
  is_watchlisted: boolean;
  watch_days?: number | null;
  watch_overdue: boolean;
  delta_sales_pct?: number | null;
  delta_price_rub?: number | null;
  delta_sellers?: number | null;
  delta_rating?: number | null;
  price_rub?: number | null;
  price_cny?: number | null;
  sales_30d?: number | null;
  sales_growth_pct?: number | null;
  revenue_30d_rub?: number | null;
  rating?: number | null;
  reviews?: number | null;
  launch_date?: string | null;
  weight_g?: number | null;
  seller_type?: string | null;
  fulfillment?: string | null;
  gross_margin_pct?: number | null;
  purchase_ceiling_cny?: number | null;
  tier: string;
  total_score: number;
  scores?: DimensionScores | null;
  core_keyword?: CoreKeyword | null;
  long_tail: LongTailKeyword[];
  reasons: string[];
  risks: string[];
  precedents: PrecedentItem[];
  est?: EconomicsEstimate | null;
  resurfaced_reason?: string | null;
  feedback_adjustments: string[];
  tags?: string[];
  warn_tags?: string[];
  current_decision?: string | null;
  current_decision_reason?: string | null;
  has_research_report?: boolean;
  latest_verdict?: string | null;
  latest_verdict_label?: string | null;
  data_incomplete: boolean;
}

export interface RejectedHotItem {
  category: string;
  evidence: string;
  reason: string;
}

export interface SelectionFunnel {
  categories?: number | null;
  products?: number | null;
  reviewed?: number | null;
  candidates?: number | null;
  keywords_checked?: number | null;
  selected?: number | null;
}

export interface TodayQueueResponse {
  run_date?: string | null;
  requested: number;
  total_in_queue: number;
  decided_today: number;
  image_display_rate_pct: number;
  items: ExploreCardItem[];
  all_items?: ExploreCardItem[];
  funnel?: SelectionFunnel | null;
  rejected_hot: RejectedHotItem[];
  notes: string[];
  insight?: Record<string, any> | null;
}

export interface DecisionInput {
  product_key: string;
  action: "pass" | "candidate" | "watch" | "research";
  reason_code?: string | null;
  reason_note?: string | null;
}

export interface DecisionRecord {
  decision_id: string;
  product_key: string;
  action: string;
  reason_code?: string | null;
  reason_note?: string | null;
  decided_at: string;
}

export interface ResearchTaskView {
  task_id: string;
  product_key: string;
  sku: string;
  title_ru: string;
  title_zh?: string | null;
  core_keyword_ru?: string | null;
  status: "queued" | "running" | "completed" | "failed" | "canceled";
  priority: number;
  step?: string | null;
  progress_pct: number;
  attempts: number;
  last_error?: string | null;
  created_at: string;
  updated_at: string;
  latest_version?: number | null;
  latest_verdict?: string | null;
  latest_verdict_label?: string | null;
}

export interface ResearchReportView {
  report_id: string;
  task_id: string;
  product_key: string;
  version: number;
  verdict: "go" | "try" | "watch" | "no";
  verdict_label: string;
  one_liner: string;
  report: Record<string, any>;
  markdown: string;
  is_orphan_draft: boolean;
  created_at: string;
}

export interface WatchPoolItem {
  product_key: string;
  sku: string;
  title_zh?: string | null;
  title_ru: string;
  price_rub?: number | null;
  sales_30d?: number | null;
  delta_sales_pct?: number | null;
  delta_price_rub?: number | null;
  watch_days: number;
  overdue: boolean;
  rating?: number | null;
  reviews?: number | null;
  sellers?: number | null;
  added_at: string;
}

export interface CandidatePoolItem {
  product_key: string;
  sku: string;
  title_zh?: string | null;
  title_ru: string;
  stage: "candidate" | "developing" | "listed" | "developed";
  purchase_ceiling_cny?: number | null;
  reference_cost_cny?: number | null;
  predicted_margin_pct?: number | null;
  predicted_sales_30d?: number | null;
  dxm_sku_code?: string | null;
  ozon_product_id?: string | null;
  notes?: string | null;
  updated_at: string;
}

export interface DailySalePoint {
  date: string;
  sales_count: number;
  sales_amount: number;
  refund_count: number;
}

export interface DevelopedPoolItem {
  product_key: string;
  sku: string;
  title_zh?: string | null;
  title_ru: string;
  stage: string;
  dxm_sku_code?: string | null;
  ozon_product_id?: string | null;
  is_paired: boolean;
  predicted_sales_30d?: number | null;
  actual_sales_30d?: number | null;
  predicted_margin_pct?: number | null;
  actual_margin_pct?: number | null;
  first_order_days?: number | null;
  refund_rate_pct?: number | null;
  actual_ad_drr_pct?: number | null;
  available_stock?: number | null;
  hit_status: "hit" | "below" | "unpaired" | "tracking";
  daily_sales: DailySalePoint[];
}

export interface DevelopedPoolSummary {
  tracking_count: number;
  avg_actual_margin_pct?: number | null;
  avg_predicted_margin_pct?: number | null;
  unpaired_count: number;
  items: DevelopedPoolItem[];
}

export interface FeedbackSummary {
  by_tier: { tier: string; developed: number; hit: number; hit_rate_pct: number }[];
  by_category: {
    category: string;
    developed: number;
    hit_rate_pct: number;
    margin_gap_pct?: number | null;
    first_order_days_median?: number | null;
  }[];
  by_price_band: { from_rub: number; to_rub: number; developed: number; hit_rate_pct: number }[];
  pass_reasons_30d: { code: string; n: number }[];
  notes: string[];
}

export interface AuditLogEntry {
  id: number;
  ts: string;
  caller: string;
  tool_name: string;
  target?: string | null;
  result: string;
  detail?: string | null;
}

export interface CredentialStatusItem {
  system: "seerfar" | "dianxiaomi" | "google_drive";
  configured: boolean;
  masked_hint?: string | null;
  token_expires_at?: string | null;
  refresh_token_expires_at?: string | null;
  password_updated_at?: string | null;
  password_rotation_due: boolean;
  token_expiring_soon: boolean;
  updated_at?: string | null;
}

export interface DeviceLockInfo {
  device_id: string;
  hostname: string;
  heartbeat_at: string;
  is_other_device: boolean;
}

export interface CronStatusItem {
  job_type: string;
  last_seen_at?: string | null;
  last_tool?: string | null;
  last_status: string;
  last_message?: string | null;
  overdue: boolean;
}

export interface SystemHealthStatus {
  overall: "ok" | "warn";
  warnings: string[];
  crons: CronStatusItem[];
  dxm_last_sync?: string | null;
  dxm_item_count: number;
  drive_last_backup?: string | null;
  drive_consecutive_failures: number;
  read_only_lock?: DeviceLockInfo | null;
}

export interface AntigravityTemplates {
  mcp_config_path: string;
  mcp_snippet: Record<string, unknown>;
  skills_target_dir: string;
  sidecars_target_dir: string;
  daily_schedule: string;
  daily_prompt: string;
  research_schedule: string;
  research_prompt: string;
  model: string;
  model_label: string;
}

export interface AutomationScheduleConfig {
  daily_hour: number;
  daily_minute: number;
  research_interval_minutes: number;
  timezone: string;
}

export interface AutomationFileWriteResult {
  sidecar_id: string;
  display_name: string;
  config_path: string;
  backup_path?: string | null;
  schedule: string;
  model: string;
}

export interface AutomationsWriteResult {
  sidecars_dir: string;
  automations: AutomationFileWriteResult[];
}

export interface AntigravitySetupStatus {
  config_dir: string;
  config_dir_exists: boolean;
  mcp_configured: boolean;
  mcp_path_matches: boolean;
  mcp_configured_command?: string | null;
  expected_bridge_path: string;
  skills_installed: boolean;
  skills_up_to_date: boolean;
  installed_skills: string[];
  daily_automation_installed: boolean;
  daily_automation_schedule?: string | null;
  daily_hour: number;
  daily_minute: number;
  research_automation_installed: boolean;
  research_automation_schedule?: string | null;
  research_interval_minutes: number;
  timezone: string;
  all_ready: boolean;
  needs_attention_reasons: string[];
}

export interface OneClickSetupResult {
  mcp: {
    config_path: string;
    backup_path?: string | null;
    generated_snippet: Record<string, unknown>;
  };
  skills: {
    target_dir: string;
    exported_skills: string[];
    files_copied: number;
  };
  automations: AutomationsWriteResult;
  status: AntigravitySetupStatus;
}

export interface DriveSnapshotEntry {
  file_id: string;
  name: string;
  created_time: string;
  size_bytes?: number | null;
  kind: string;
}

export interface RecRunSummary {
  run_id: string;
  run_date: string;
  requested: number;
  actual_count: number;
  skill_version: string;
  status: string;
  has_insight: boolean;
  insight_headline?: string | null;
  tier_counts: Record<string, number>;
  decided_count: number;
  researched_count: number;
  created_at: string;
}

export interface RecRunDetailResponse {
  run_id: string;
  run_date: string;
  requested: number;
  actual_count: number;
  skill_version: string;
  status: string;
  items: ExploreCardItem[];
  funnel?: SelectionFunnel | null;
  rejected_hot: RejectedHotItem[];
  notes: string[];
  insight?: Record<string, any> | null;
}

export interface InsightHistoryEntry {
  run_id: string;
  run_date: string;
  headline?: string | null;
  subline?: string | null;
  insight: Record<string, any>;
  created_at: string;
}

export interface PassedPoolItem {
  product_key: string;
  sku: string;
  title_zh?: string | null;
  title_ru: string;
  category?: string | null;
  price_rub?: number | null;
  sales_30d?: number | null;
  reason_code?: string | null;
  reason_label: string;
  reason_note?: string | null;
  decided_at: string;
}

export interface HtmlExportResult {
  file_path: string;
  file_name: string;
  dir_path: string;
  size_bytes: number;
  item_count: number;
  report_count: number;
}

export const TIER_LABELS: Record<string, string> = {
  main: "主推",
  early: "提前布局",
  secondary: "次推",
  watch: "观察",
};

export const DECISION_LABELS: Record<string, string> = {
  candidate: "已入候选",
  watch: "观察中",
  research: "已深度调研",
  pass: "已淘汰",
};

export const CONFIDENCE_LABELS: Record<string, string> = {
  high: "高",
  medium: "中",
  low: "低",
};

export function passReasonLabel(code?: string | null): string {
  if (!code) return "未填写理由";
  return PASS_REASONS.find((r) => r.code === code)?.label ?? code;
}

export const PASS_REASONS: { code: string; label: string }[] = [
  { code: "low_margin", label: "利润不够" },
  { code: "logistics", label: "物流不划算" },
  { code: "ip_risk", label: "侵权 / 品牌风险" },
  { code: "certification", label: "需要认证资质" },
  { code: "competition", label: "竞争太激烈" },
  { code: "season", label: "季节不对" },
  { code: "duplicate", label: "与货盘/在售重复" },
  { code: "other", label: "其他（填说明）" },
];
