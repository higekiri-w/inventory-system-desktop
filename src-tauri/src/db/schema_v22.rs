//! REQ-903 / D-191: 既存の入庫伝票や商品には仮の行を作らない。
pub(crate) const RECEIVING_DRAFTS: &str = "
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
CREATE INDEX receiving_drafts_by_state ON receiving_drafts(state,updated_at DESC,draft_id);
";
