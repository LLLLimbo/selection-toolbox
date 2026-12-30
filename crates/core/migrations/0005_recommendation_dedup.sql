-- The original daily selection must survive later observations of the same SKU.
ALTER TABLE recommendations ADD COLUMN sales_30d_at_selection INTEGER;
ALTER TABLE recommendations ADD COLUMN baseline_source TEXT NOT NULL DEFAULT 'selection';
ALTER TABLE recommendations ADD COLUMN category_id TEXT;
ALTER TABLE recommendations ADD COLUMN target_rule_id TEXT;
ALTER TABLE recommendations ADD COLUMN category_at_selection TEXT;
ALTER TABLE recommendations ADD COLUMN previous_run_date TEXT;
ALTER TABLE recommendations ADD COLUMN previous_sales_30d INTEGER;

UPDATE recommendations AS r
   SET baseline_source = 'snapshot',
       sales_30d_at_selection = (
           SELECT s.sales_30d FROM product_snapshots s
            WHERE s.product_key = r.product_key AND s.snapshot_date = r.run_date
       ),
       category_at_selection = (SELECT p.category FROM products p WHERE p.product_key = r.product_key);

CREATE INDEX idx_recommendations_product_date ON recommendations(product_key, run_date DESC);
CREATE INDEX idx_dxm_ozon_listings_sku ON dxm_ozon_listings(sku);
ALTER TABLE rec_runs ADD COLUMN latest_attempt_id TEXT;
ALTER TABLE rec_runs ADD COLUMN scope_json TEXT;
ALTER TABLE rec_runs ADD COLUMN outcome_json TEXT;

CREATE TABLE recommendation_batches (
    run_date TEXT NOT NULL,
    attempt_id TEXT NOT NULL,
    batch_id TEXT NOT NULL,
    content_digest TEXT NOT NULL,
    added_count INTEGER NOT NULL,
    receipt_json TEXT NOT NULL,
    PRIMARY KEY (run_date, attempt_id, batch_id)
);
