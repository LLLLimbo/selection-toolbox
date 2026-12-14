-- Ozon Smart Product Selection System v1.0 Schema
-- SQLite WAL mode is enabled on pool connection.

CREATE TABLE IF NOT EXISTS products (
    product_key TEXT PRIMARY KEY,
    sku TEXT NOT NULL,
    title_ru TEXT NOT NULL,
    title_zh TEXT,
    category TEXT,
    ozon_url TEXT,
    image_urls TEXT NOT NULL DEFAULT '[]',
    cached_images TEXT NOT NULL DEFAULT '[]',
    weight_g REAL,
    launch_date TEXT,
    seller_type TEXT,
    fulfillment TEXT,
    first_seen_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_products_sku ON products(sku);
CREATE INDEX IF NOT EXISTS idx_products_category ON products(category);

CREATE TABLE IF NOT EXISTS product_snapshots (
    product_key TEXT NOT NULL,
    snapshot_date TEXT NOT NULL,
    price_rub REAL,
    sales_30d INTEGER,
    sales_growth_pct REAL,
    revenue_30d_rub REAL,
    rating REAL,
    reviews INTEGER,
    sellers INTEGER,
    gross_margin_pct REAL,
    source TEXT NOT NULL DEFAULT 'seerfar',
    created_at TEXT NOT NULL,
    PRIMARY KEY (product_key, snapshot_date)
);

CREATE INDEX IF NOT EXISTS idx_snapshots_date ON product_snapshots(snapshot_date);

CREATE TABLE IF NOT EXISTS rec_runs (
    run_id TEXT PRIMARY KEY,
    run_date TEXT NOT NULL UNIQUE,
    requested INTEGER NOT NULL,
    actual_count INTEGER NOT NULL,
    skill_version TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'ok',
    message TEXT,
    rejected_hot_json TEXT NOT NULL DEFAULT '[]',
    funnel_json TEXT,
    notes_json TEXT NOT NULL DEFAULT '[]',
    insight_json TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS recommendations (
    run_id TEXT NOT NULL,
    run_date TEXT NOT NULL,
    product_key TEXT NOT NULL,
    rank INTEGER NOT NULL,
    tier TEXT NOT NULL,
    total_score REAL NOT NULL,
    scores_json TEXT NOT NULL,
    core_keyword_json TEXT,
    long_tail_json TEXT NOT NULL DEFAULT '[]',
    reasons_json TEXT NOT NULL DEFAULT '[]',
    risks_json TEXT NOT NULL DEFAULT '[]',
    precedents_json TEXT NOT NULL DEFAULT '[]',
    est_json TEXT,
    purchase_ceiling_cny REAL,
    resurfaced_reason TEXT,
    feedback_adjustments_json TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL,
    PRIMARY KEY (run_date, product_key)
);

CREATE INDEX IF NOT EXISTS idx_recommendations_run_rank ON recommendations(run_date, rank);

CREATE TABLE IF NOT EXISTS decisions (
    decision_id TEXT PRIMARY KEY,
    product_key TEXT NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('pass', 'candidate', 'watch', 'research')),
    reason_code TEXT,
    reason_note TEXT,
    price_rub_at_decision REAL,
    sales_30d_at_decision INTEGER,
    gross_margin_at_decision REAL,
    decided_at TEXT NOT NULL,
    undone INTEGER NOT NULL DEFAULT 0,
    undone_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_decisions_product_time ON decisions(product_key, decided_at DESC);
CREATE INDEX IF NOT EXISTS idx_decisions_active_action ON decisions(undone, action, decided_at DESC);

CREATE TABLE IF NOT EXISTS exclude_keywords (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    keyword_ru TEXT NOT NULL UNIQUE,
    reason TEXT NOT NULL,
    until_date TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS research_tasks (
    task_id TEXT PRIMARY KEY,
    product_key TEXT NOT NULL,
    sku TEXT NOT NULL,
    title_ru TEXT NOT NULL,
    core_keyword_ru TEXT,
    status TEXT NOT NULL CHECK (status IN ('queued', 'running', 'completed', 'failed', 'canceled')),
    priority INTEGER NOT NULL DEFAULT 0,
    lease_owner TEXT,
    lease_token TEXT,
    lease_until INTEGER,
    step TEXT,
    progress_pct INTEGER NOT NULL DEFAULT 0,
    attempts INTEGER NOT NULL DEFAULT 0,
    last_error_code TEXT,
    last_error TEXT,
    user_note TEXT,
    previous_report_version INTEGER,
    created_at TEXT NOT NULL,
    started_at INTEGER,
    finished_at TEXT,
    updated_at TEXT NOT NULL
);

-- Rule 4: At most one open (queued/running) research task per product
CREATE UNIQUE INDEX IF NOT EXISTS one_open_task
    ON research_tasks(product_key)
    WHERE status IN ('queued', 'running');

CREATE INDEX IF NOT EXISTS idx_research_tasks_claim
    ON research_tasks(status, priority DESC, created_at ASC);

CREATE TABLE IF NOT EXISTS research_reports (
    report_id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    product_key TEXT NOT NULL,
    version INTEGER NOT NULL,
    verdict TEXT NOT NULL,
    verdict_label TEXT NOT NULL,
    one_liner TEXT NOT NULL,
    report_json TEXT NOT NULL,
    markdown TEXT NOT NULL,
    is_orphan_draft INTEGER NOT NULL DEFAULT 0,
    drive_synced INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_research_reports_product ON research_reports(product_key, is_orphan_draft, version DESC);

CREATE TABLE IF NOT EXISTS session_locks (
    system TEXT PRIMARY KEY,
    holder TEXT NOT NULL,
    until_epoch INTEGER NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS developed_products (
    product_key TEXT PRIMARY KEY,
    stage TEXT NOT NULL CHECK (stage IN ('candidate', 'developing', 'listed', 'developed')),
    dxm_sku_code TEXT,
    ozon_product_id TEXT,
    predicted_sales_30d INTEGER,
    predicted_margin_pct REAL,
    predicted_price_rub REAL,
    purchase_ceiling_cny REAL,
    reference_cost_cny REAL,
    category TEXT,
    tier TEXT,
    listed_at TEXT,
    first_order_at TEXT,
    notes TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_developed_stage ON developed_products(stage);
CREATE INDEX IF NOT EXISTS idx_developed_dxm_sku ON developed_products(dxm_sku_code);
CREATE INDEX IF NOT EXISTS idx_developed_ozon_id ON developed_products(ozon_product_id);

-- Dianxiaomi Open Platform Mirror Tables
CREATE TABLE IF NOT EXISTS dxm_shops (
    dxm_shop_id TEXT PRIMARY KEY,
    shop_name TEXT,
    platform TEXT NOT NULL,
    auth_status TEXT,
    raw_json TEXT NOT NULL DEFAULT '{}',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS dxm_items (
    sku_code TEXT PRIMARY KEY,
    product_id TEXT,
    cn_name TEXT,
    en_name TEXT,
    category_name TEXT,
    main_image_url TEXT,
    weight_g REAL,
    length_cm REAL,
    width_cm REAL,
    height_cm REAL,
    reference_price_cny REAL,
    purchase_price_cny REAL,
    sku_status TEXT NOT NULL DEFAULT 'on_sale',
    dangerous_type TEXT NOT NULL DEFAULT 'none',
    available_stock INTEGER NOT NULL DEFAULT 0,
    in_transit_stock INTEGER NOT NULL DEFAULT 0,
    unit_price_cny REAL,
    supplier_list_json TEXT NOT NULL DEFAULT '[]',
    source_urls_json TEXT NOT NULL DEFAULT '[]',
    raw_json TEXT NOT NULL DEFAULT '{}',
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_dxm_items_status ON dxm_items(sku_status);
CREATE INDEX IF NOT EXISTS idx_dxm_items_category ON dxm_items(category_name);

CREATE TABLE IF NOT EXISTS dxm_inventory_txns (
    txn_id TEXT PRIMARY KEY,
    sku_code TEXT NOT NULL,
    change_quantity INTEGER NOT NULL,
    transaction_type TEXT,
    inbound_price_cny REAL,
    txn_time TEXT NOT NULL,
    raw_json TEXT NOT NULL DEFAULT '{}'
);

CREATE INDEX IF NOT EXISTS idx_dxm_inv_txns_sku ON dxm_inventory_txns(sku_code, txn_time DESC);

CREATE TABLE IF NOT EXISTS dxm_purchase_orders (
    purchase_order_id TEXT PRIMARY KEY,
    sku_code TEXT,
    supplier_name TEXT,
    payable_amount_cny REAL,
    unit_price_cny REAL,
    quantity INTEGER,
    purchase_type TEXT,
    ordered_at TEXT,
    arrival_time TEXT,
    raw_json TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE IF NOT EXISTS dxm_ozon_listings (
    ozon_product_id TEXT PRIMARY KEY,
    dxm_shop_id TEXT,
    offer_id TEXT,
    sku TEXT,
    dxm_sku_code TEXT,
    name TEXT,
    category TEXT,
    main_image TEXT,
    rating REAL,
    sale_num_7 INTEGER,
    sale_num_14 INTEGER,
    sale_num_30 INTEGER,
    online_time TEXT,
    publish_time TEXT,
    first_order_time TEXT,
    sales_count_30d INTEGER,
    sales_amount_30d_rub REAL,
    refund_rate_pct REAL,
    raw_json TEXT NOT NULL DEFAULT '{}',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS dxm_sales_daily (
    sku_code TEXT NOT NULL,
    sale_date TEXT NOT NULL,
    sales_count INTEGER NOT NULL DEFAULT 0,
    sales_amount REAL NOT NULL DEFAULT 0,
    cancel_count INTEGER NOT NULL DEFAULT 0,
    refund_count INTEGER NOT NULL DEFAULT 0,
    raw_json TEXT NOT NULL DEFAULT '{}',
    PRIMARY KEY (sku_code, sale_date)
);

CREATE TABLE IF NOT EXISTS dxm_store_performance (
    dxm_shop_id TEXT NOT NULL,
    stat_date TEXT NOT NULL,
    paid_amount REAL NOT NULL DEFAULT 0,
    amount_per_buyer REAL,
    refunded_amount REAL NOT NULL DEFAULT 0,
    raw_json TEXT NOT NULL DEFAULT '{}',
    PRIMARY KEY (dxm_shop_id, stat_date)
);

CREATE TABLE IF NOT EXISTS dxm_fees (
    order_id TEXT NOT NULL,
    fee_name TEXT NOT NULL,
    sku_code TEXT,
    category TEXT,
    fee_amount REAL NOT NULL DEFAULT 0,
    currency TEXT,
    settlement_time TEXT,
    raw_json TEXT NOT NULL DEFAULT '{}',
    PRIMARY KEY (order_id, fee_name)
);

CREATE INDEX IF NOT EXISTS idx_dxm_fees_sku ON dxm_fees(sku_code);
CREATE INDEX IF NOT EXISTS idx_dxm_fees_category ON dxm_fees(category);

CREATE TABLE IF NOT EXISTS dxm_ads_daily (
    campaign_id TEXT NOT NULL,
    stat_date TEXT NOT NULL,
    sku_code TEXT,
    category TEXT,
    money_spent REAL NOT NULL DEFAULT 0,
    clicks INTEGER NOT NULL DEFAULT 0,
    ctr REAL,
    orders INTEGER NOT NULL DEFAULT 0,
    orders_money REAL NOT NULL DEFAULT 0,
    drr REAL,
    raw_json TEXT NOT NULL DEFAULT '{}',
    PRIMARY KEY (campaign_id, stat_date)
);

CREATE TABLE IF NOT EXISTS dxm_sync_state (
    endpoint TEXT PRIMARY KEY,
    last_cursor TEXT,
    last_synced_date TEXT,
    last_success_at TEXT,
    last_error TEXT,
    consecutive_failures INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS feedback_metrics (
    dimension TEXT NOT NULL,
    bucket TEXT NOT NULL,
    period TEXT NOT NULL,
    developed_count INTEGER NOT NULL DEFAULT 0,
    hit_count INTEGER NOT NULL DEFAULT 0,
    hit_rate_pct REAL NOT NULL DEFAULT 0,
    margin_gap_pct REAL,
    first_order_days_median REAL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (dimension, bucket, period)
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS credentials_meta (
    system TEXT PRIMARY KEY,
    configured INTEGER NOT NULL DEFAULT 0,
    masked_hint TEXT,
    token_expires_at TEXT,
    refresh_token_expires_at TEXT,
    password_updated_at TEXT,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS audit_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ts TEXT NOT NULL,
    caller TEXT NOT NULL,
    tool_name TEXT NOT NULL,
    target TEXT,
    result TEXT NOT NULL,
    detail TEXT
);

CREATE INDEX IF NOT EXISTS idx_audit_log_ts ON audit_log(ts DESC);
CREATE INDEX IF NOT EXISTS idx_audit_log_tool ON audit_log(tool_name, ts DESC);

CREATE TABLE IF NOT EXISTS cron_heartbeats (
    job_type TEXT PRIMARY KEY,
    last_seen_at TEXT NOT NULL,
    last_tool TEXT NOT NULL,
    last_status TEXT NOT NULL,
    last_message TEXT
);

CREATE TABLE IF NOT EXISTS drive_sync_meta (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
