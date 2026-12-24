//! 起点の schema（店の DB が無い間に、それまでの版を 1 つに畳んだもの。22 §3）
//!
//! 店へ入れる版から後の変更は、ここを直さず新しい版の migration を足す。

/// 起点の版。畳む前の最大の版より大きくし、番号を使い直さない（畳む前の DB を見分けるため）
pub(crate) const BASE_VERSION: i64 = 32;

pub(super) const BASE_SCHEMA: &str = r#"
CREATE TABLE departments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL
);

CREATE TABLE suppliers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL,
    updated_at TEXT
);

CREATE TABLE wholesalers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    year_end_cutoff TEXT CHECK (year_end_cutoff IS NULL OR (length(year_end_cutoff) = 5 AND year_end_cutoff GLOB '[0-1][0-9]-[0-3][0-9]')),
    created_at TEXT NOT NULL,
    updated_at TEXT
);

CREATE TABLE products (
    product_code TEXT PRIMARY KEY,
    jan_code TEXT,
    name TEXT NOT NULL,
    department_id INTEGER NOT NULL REFERENCES departments(id),
    supplier_id INTEGER REFERENCES suppliers(id),
    selling_price INTEGER NOT NULL,
    cost_price_centi INTEGER NOT NULL,
    tax_rate TEXT NOT NULL DEFAULT '10' CHECK(tax_rate IN ('10','8','0')),
    maker_code TEXT,
    stock_quantity INTEGER NOT NULL DEFAULT 0,
    stock_unit TEXT NOT NULL DEFAULT 'pcs' CHECK(stock_unit IN ('pcs','sheet','hon','bag','box','kumi','set','ball','cho','m')),
    is_discontinued BOOLEAN NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    stock_recheck INTEGER NOT NULL DEFAULT 0 CHECK(stock_recheck IN (0,1)),
    stock_range_low INTEGER,
    stock_range_high INTEGER CHECK(
        (stock_recheck = 0 AND stock_range_low IS NULL AND stock_range_high IS NULL)
        OR (stock_recheck = 1 AND stock_range_low IS NOT NULL AND stock_range_high IS NOT NULL
            AND stock_range_low <= stock_range_high)),
    instore_code TEXT CHECK(instore_code IS NULL OR (length(instore_code) = 13 AND substr(instore_code, 1, 2) = '24' AND instore_code NOT GLOB '*[^0-9]*'))
);

CREATE TABLE price_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    product_code TEXT NOT NULL REFERENCES products(product_code),
    old_selling INTEGER NOT NULL,
    new_selling INTEGER NOT NULL,
    old_cost_centi INTEGER NOT NULL,
    new_cost_centi INTEGER NOT NULL,
    changed_at TEXT NOT NULL
);

CREATE TABLE receiving_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    supplier_id INTEGER REFERENCES suppliers(id),
    receiving_date TEXT NOT NULL,
    note TEXT,
    idempotency_key TEXT NOT NULL CHECK(length(idempotency_key) > 0),
    request_fingerprint TEXT NOT NULL CHECK(length(request_fingerprint) > 0),
    created_at TEXT NOT NULL,
    canceled_at TEXT,
    cancel_reason TEXT CHECK ((canceled_at IS NULL) = (cancel_reason IS NULL) AND (cancel_reason IS NULL OR length(trim(cancel_reason)) > 0)),
    wholesaler_id INTEGER REFERENCES wholesalers(id)
);

CREATE TABLE receiving_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    receiving_record_id INTEGER NOT NULL REFERENCES receiving_records(id),
    product_code TEXT NOT NULL REFERENCES products(product_code),
    quantity INTEGER NOT NULL,
    cost_price_centi INTEGER NOT NULL,
    next_year INTEGER CHECK (next_year IN (0, 1)),
    asked_cutoff TEXT CHECK ((asked_cutoff IS NULL) = (next_year IS NULL))
);

CREATE TABLE receiving_drafts (
    draft_id TEXT PRIMARY KEY NOT NULL CHECK(length(draft_id) BETWEEN 1 AND 128),
    revision INTEGER NOT NULL CHECK(revision BETWEEN 1 AND 9007199254740991),
    updated_at TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('editing','deleted','pending','committed')),
    format_version INTEGER NOT NULL,
    payload TEXT NOT NULL,
    request_key TEXT UNIQUE,
    request_json TEXT,
    record_id INTEGER UNIQUE REFERENCES receiving_records(id),
    result_json TEXT,
    CHECK((state IN ('pending','committed')) = (request_key IS NOT NULL)),
    CHECK((request_key IS NULL) = (request_json IS NULL)),
    CHECK((state='committed') = (record_id IS NOT NULL)),
    CHECK((record_id IS NULL) = (result_json IS NULL))
);

CREATE TABLE disposal_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    disposal_date TEXT NOT NULL,
    idempotency_key TEXT NOT NULL CHECK(length(idempotency_key) > 0),
    request_fingerprint TEXT NOT NULL CHECK(length(request_fingerprint) > 0),
    created_at TEXT NOT NULL,
    canceled_at TEXT,
    cancel_reason TEXT CHECK ((canceled_at IS NULL) = (cancel_reason IS NULL) AND (cancel_reason IS NULL OR length(trim(cancel_reason)) > 0))
);

CREATE TABLE disposal_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    disposal_record_id INTEGER NOT NULL REFERENCES disposal_records(id),
    product_code TEXT NOT NULL REFERENCES products(product_code),
    disposal_type TEXT NOT NULL CHECK(disposal_type IN ('disposal','damage','other')),
    quantity INTEGER NOT NULL,
    cost_price_centi INTEGER NOT NULL,
    reason TEXT NOT NULL
);

CREATE TABLE transfer_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    transfer_date TEXT NOT NULL CHECK(length(transfer_date) = 10 AND transfer_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    idempotency_key TEXT NOT NULL CHECK(length(idempotency_key) > 0),
    request_fingerprint TEXT NOT NULL CHECK(length(request_fingerprint) > 0),
    created_at TEXT NOT NULL,
    canceled_at TEXT,
    cancel_reason TEXT CHECK ((canceled_at IS NULL) = (cancel_reason IS NULL) AND (cancel_reason IS NULL OR length(trim(cancel_reason)) > 0))
);

CREATE TABLE transfer_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    transfer_record_id INTEGER NOT NULL REFERENCES transfer_records(id),
    product_code TEXT NOT NULL REFERENCES products(product_code),
    direction TEXT NOT NULL CHECK(direction IN ('out','in')),
    quantity INTEGER NOT NULL CHECK(quantity > 0)
);

CREATE TABLE inventory_movements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    product_code TEXT NOT NULL REFERENCES products(product_code),
    movement_type TEXT NOT NULL CHECK(movement_type IN ('receiving','disposal','stocktake','transfer')),
    quantity INTEGER NOT NULL,
    stock_after INTEGER NOT NULL,
    reference_type TEXT CHECK(reference_type IN ('receiving_record','disposal_record','stocktake','transfer_record') OR reference_type IS NULL),
    reference_id INTEGER,
    note TEXT,
    is_voided BOOLEAN NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    business_date TEXT NOT NULL CHECK(length(business_date) = 10 AND business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    in_count_id INTEGER CHECK (in_count_id >= 0)
);

CREATE TABLE stock_counts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    product_code TEXT NOT NULL REFERENCES products(product_code),
    count_value INTEGER NOT NULL CHECK(count_value >= 0),
    business_date TEXT NOT NULL CHECK(length(business_date) = 10 AND business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    seen_movement_id INTEGER NOT NULL CHECK(seen_movement_id >= 0),
    counted_at TEXT NOT NULL
);

CREATE TABLE stocktakes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    started_at TEXT NOT NULL,
    start_count_id INTEGER NOT NULL CHECK(start_count_id >= 0),
    replaces_id INTEGER UNIQUE REFERENCES stocktakes(id),
    completed_at TEXT,
    status TEXT NOT NULL DEFAULT 'in_progress' CHECK(status IN ('in_progress','completed')),
    total_cost INTEGER,
    base_date TEXT
);

CREATE TABLE stocktake_items (
    stocktake_id INTEGER NOT NULL REFERENCES stocktakes(id),
    product_code TEXT NOT NULL REFERENCES products(product_code),
    count_id INTEGER REFERENCES stock_counts(id),
    difference INTEGER,
    valuation_quantity INTEGER NOT NULL CHECK(valuation_quantity >= 0),
    valuation_cost_price_centi INTEGER NOT NULL,
    initial_stock_included INTEGER CHECK (initial_stock_included IN (0, 1)),
    next_year_quantity INTEGER NOT NULL,
    PRIMARY KEY (stocktake_id, product_code)
);

CREATE TABLE instore_code_sequence (
    id INTEGER PRIMARY KEY CHECK(id = 1),
    next_group_no INTEGER NOT NULL CHECK(next_group_no BETWEEN 1 AND 100000)
);

CREATE TABLE instore_code_groups (
    group_no INTEGER PRIMARY KEY CHECK(group_no BETWEEN 1 AND 99999),
    next_branch_no INTEGER NOT NULL CHECK(next_branch_no BETWEEN 1 AND 1000)
);

CREATE TABLE instore_code_reservations (
    group_no INTEGER NOT NULL REFERENCES instore_code_groups(group_no),
    branch_no INTEGER NOT NULL CHECK(branch_no BETWEEN 1 AND 999),
    product_code TEXT NOT NULL UNIQUE,
    instore_code TEXT NOT NULL UNIQUE CHECK(length(instore_code) = 13 AND substr(instore_code, 1, 2) = '24' AND instore_code NOT GLOB '*[^0-9]*'),
    created_at TEXT NOT NULL,
    PRIMARY KEY (group_no, branch_no)
);

CREATE TABLE instore_code_csv_lines (
    csv_content_hash TEXT NOT NULL,
    csv_line_no INTEGER NOT NULL,
    instore_code TEXT NOT NULL REFERENCES instore_code_reservations(instore_code),
    PRIMARY KEY (csv_content_hash, csv_line_no)
);

CREATE TABLE product_create_requests (
    idempotency_key TEXT PRIMARY KEY CHECK(length(idempotency_key) > 0),
    request_fingerprint TEXT NOT NULL CHECK(length(request_fingerprint) > 0),
    result_json TEXT NOT NULL,
    created_at TEXT NOT NULL,
    batch_unconfirmed INTEGER CHECK (batch_unconfirmed = 1)
);

CREATE TABLE operation_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    operation_type TEXT NOT NULL,
    summary TEXT NOT NULL,
    detail_json TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE register_documents (
    kind TEXT CHECK(kind IN ('sale','payment','refund')),
    external_id TEXT,
    sale_id TEXT,
    version INTEGER,
    updated_at TEXT NOT NULL,
    body TEXT NOT NULL,
    PRIMARY KEY (kind, external_id),
    CHECK(kind IS NOT 'sale' OR sale_id IS NULL)
) STRICT;

CREATE TABLE sales (
    no INTEGER PRIMARY KEY AUTOINCREMENT,
    sale_id TEXT NOT NULL UNIQUE,
    completed_on TEXT NOT NULL,
    day_tentative INTEGER NOT NULL CHECK(day_tentative IN (0,1)),
    device_on TEXT,
    late_entry INTEGER NOT NULL CHECK(late_entry IN (0,1)),
    CHECK(day_tentative = 1 OR device_on IS NULL)
) STRICT;

CREATE TABLE sale_lines (
    sale_id TEXT REFERENCES sales(sale_id),
    line_id TEXT,
    direction TEXT NOT NULL CHECK(direction IN ('handed_over','returned')),
    original_sale_id TEXT,
    original_line_id TEXT,
    amount_yen INTEGER NOT NULL CHECK(amount_yen >= 0),
    discount_yen INTEGER NOT NULL CHECK(discount_yen >= 0),
    product_code TEXT REFERENCES products(product_code),
    department_id INTEGER REFERENCES departments(id),
    stock_quantity INTEGER CHECK(stock_quantity > 0),
    outcome TEXT NOT NULL CHECK(outcome IN ('moves','no_stock','ask')),
    ask_reason TEXT CHECK(ask_reason IN ('unknown_item','quantity_mismatch','quantity_too_large','original_undecided')),
    PRIMARY KEY (sale_id, line_id),
    CHECK((outcome IS 'ask') = (ask_reason IS NOT NULL)),
    CHECK((product_code IS NULL) = (department_id IS NULL)),
    CHECK(direction IS 'returned' OR (original_sale_id IS NULL AND original_line_id IS NULL))
) STRICT;

CREATE TABLE sale_moves (
    sale_id TEXT,
    line_id TEXT,
    position INTEGER CHECK(position IN (0,1)),
    product_code TEXT NOT NULL REFERENCES products(product_code),
    delta INTEGER NOT NULL CHECK(delta <> 0),
    PRIMARY KEY (sale_id, line_id, position),
    FOREIGN KEY (sale_id, line_id) REFERENCES sale_lines(sale_id, line_id)
) STRICT;

CREATE TABLE sale_payments (
    kind TEXT CHECK(kind IN ('payment','refund','unlisted')),
    external_id TEXT,
    sale_id TEXT,
    paid_on TEXT NOT NULL,
    method TEXT CHECK(method IN ('cash','card','voucher','other')),
    method_name TEXT,
    amount_yen INTEGER NOT NULL CHECK(amount_yen <> 0),
    PRIMARY KEY (kind, external_id),
    CHECK((method IS 'other') = (method_name IS NOT NULL)),
    CHECK((kind IS 'refund') = (amount_yen < 0))
) STRICT;

CREATE TABLE store_answers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    sale_id TEXT NOT NULL,
    line_id TEXT,
    moves TEXT,
    moved_on TEXT,
    created_at TEXT NOT NULL,
    canceled_at TEXT,
    CHECK((line_id IS NOT NULL) = (moves IS NOT NULL)),
    CHECK((line_id IS NULL) = (moved_on IS NOT NULL))
) STRICT;

CREATE INDEX idx_stocktake_items_count ON stocktake_items(count_id);
CREATE UNIQUE INDEX idx_receiving_records_idempotency ON receiving_records(idempotency_key);
CREATE UNIQUE INDEX idx_disposal_records_idempotency ON disposal_records(idempotency_key);
CREATE INDEX idx_stock_counts_product_id ON stock_counts(product_code, id);
CREATE INDEX idx_products_jan_code ON products(jan_code);
CREATE INDEX idx_products_department_id ON products(department_id);
CREATE INDEX idx_products_is_discontinued ON products(is_discontinued);
CREATE INDEX idx_inventory_movements_product_date ON inventory_movements(product_code, created_at);
CREATE INDEX idx_inventory_movements_reference ON inventory_movements(reference_type, reference_id);
CREATE INDEX idx_inventory_movements_ledger ON inventory_movements(product_code, business_date);
CREATE UNIQUE INDEX idx_transfer_records_idempotency ON transfer_records(idempotency_key);
CREATE UNIQUE INDEX idx_transfer_items_record_product ON transfer_items(transfer_record_id, product_code);
CREATE UNIQUE INDEX idx_products_instore_code ON products(instore_code) WHERE instore_code IS NOT NULL;
CREATE INDEX receiving_drafts_by_state ON receiving_drafts(state,updated_at DESC,draft_id);
CREATE UNIQUE INDEX idx_product_create_requests_unconfirmed
    ON product_create_requests(batch_unconfirmed) WHERE batch_unconfirmed = 1;
CREATE INDEX idx_register_documents_sale ON register_documents(sale_id);
CREATE INDEX idx_sales_completed_on ON sales(completed_on);
CREATE INDEX idx_sales_device_on ON sales(device_on) WHERE device_on IS NOT NULL;
CREATE INDEX idx_sale_lines_original ON sale_lines(original_sale_id, original_line_id);
CREATE INDEX idx_sale_lines_ask ON sale_lines(outcome) WHERE outcome = 'ask';
CREATE INDEX idx_sale_moves_product ON sale_moves(product_code);
CREATE INDEX idx_sale_payments_sale ON sale_payments(sale_id);
CREATE INDEX idx_sale_payments_paid_on ON sale_payments(paid_on);
CREATE INDEX idx_store_answers_target ON store_answers(sale_id, line_id, id);
CREATE INDEX idx_store_answers_moved_on ON store_answers(moved_on) WHERE moved_on IS NOT NULL;

INSERT INTO departments (id, name, created_at) VALUES
(1, 'その他小物', '2026-04-03T00:00:00'),
(2, 'ヘア雑貨', '2026-04-03T00:00:00'),
(3, '毛糸', '2026-04-03T00:00:00'),
(4, '手芸等材料', '2026-04-03T00:00:00'),
(5, '他化粧品', '2026-04-03T00:00:00'),
(6, 'バッグ', '2026-04-03T00:00:00'),
(7, 'エプロン', '2026-04-03T00:00:00'),
(8, '布', '2026-04-03T00:00:00'),
(9, '糸', '2026-04-03T00:00:00'),
(10, 'ゴム', '2026-04-03T00:00:00'),
(11, '食品', '2026-04-03T00:00:00'),
(12, '宅急便', '2026-04-03T00:00:00'),
(13, 'トワニー', '2026-04-03T00:00:00'),
(14, '雑貨', '2026-04-03T00:00:00'),
(15, '帽子', '2026-04-03T00:00:00'),
(16, 'ビューティ関連', '2026-04-03T00:00:00'),
(17, '本', '2026-04-03T00:00:00'),
(18, 'ボタン', '2026-04-03T00:00:00'),
(19, 'ファスナー', '2026-04-03T00:00:00'),
(20, '針', '2026-04-03T00:00:00'),
(21, 'ノンリンク', '2026-04-03T00:00:00');

INSERT INTO app_settings (key, value, updated_at) VALUES
('stock_low_threshold',        '3',     '2026-04-03T00:00:00'),
('stock_low_threshold_fabric', '500',   '2026-04-03T00:00:00'),
('backup_enabled',             '1',     '2026-04-03T00:00:00'),
('backup_time',                '23:00', '2026-04-03T00:00:00'),
('backup_path',                '',      '2026-04-03T00:00:00'),
('backup_retention_days',      '3',     '2026-04-03T00:00:00'),
('tax_rate_standard',          '10',    '2026-04-03T00:00:00'),
('tax_rate_reduced',           '8',     '2026-04-03T00:00:00'),
('log_retention_days',         '3000',  '2026-04-03T00:00:00');

INSERT INTO instore_code_sequence (id, next_group_no) VALUES (1, 1);
"#;
