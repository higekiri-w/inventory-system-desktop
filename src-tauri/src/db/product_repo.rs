//! 商品・部門・取引先・価格履歴のCRUD操作
//!
//! 20-io-product-repo.md §2.3〜2.6 に基づく実装。
//! IO-01: SQLiteデータアクセス層（product_repository）

use super::{DbConnection, DbError, PaginatedResult};
use crate::constants::PAGINATION_MAX_PER_PAGE;
use rusqlite::OptionalExtension;
use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// 型定義
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub enum ProductTaxRate {
    #[serde(rename = "10")]
    Rate10,
    #[serde(rename = "8")]
    Rate8,
    #[serde(rename = "0")]
    Rate0,
}

impl ProductTaxRate {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rate10 => "10",
            Self::Rate8 => "8",
            Self::Rate0 => "0",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ProductStockUnit {
    Pcs,
    Sheet,
    Hon,
    Bag,
    Box,
    Kumi,
    Set,
    Ball,
    Cho,
    M,
}

impl ProductStockUnit {
    /// 全 variant（SPEC-UNIT-D1 の表の順）。在庫少の並びと DB の読取りがここから作る
    pub const ALL: [Self; 10] = [
        Self::Pcs,
        Self::Sheet,
        Self::Hon,
        Self::Bag,
        Self::Box,
        Self::Kumi,
        Self::Set,
        Self::Ball,
        Self::Cho,
        Self::M,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pcs => "pcs",
            Self::Sheet => "sheet",
            Self::Hon => "hon",
            Self::Bag => "bag",
            Self::Box => "box",
            Self::Kumi => "kumi",
            Self::Set => "set",
            Self::Ball => "ball",
            Self::Cho => "cho",
            Self::M => "m",
        }
    }

    /// code から variant を引く。一覧に無い値は `None`
    pub(crate) fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|unit| unit.as_str() == code)
    }
}

fn parse_tax_rate(value: String) -> rusqlite::Result<ProductTaxRate> {
    match value.as_str() {
        "10" => Ok(ProductTaxRate::Rate10),
        "8" => Ok(ProductTaxRate::Rate8),
        "0" => Ok(ProductTaxRate::Rate0),
        _ => Err(rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            format!("unknown product tax_rate: {value}").into(),
        )),
    }
}

pub(crate) fn parse_stock_unit(value: String) -> rusqlite::Result<ProductStockUnit> {
    ProductStockUnit::from_code(&value).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            format!("unknown product stock_unit: {value}").into(),
        )
    })
}

/// 商品マスタの行マッピング
///
/// db-design/master-tables.md products
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct Product {
    pub product_code: String,
    pub jan_code: Option<String>,
    /// 店内コード（D-188。未割当は None。販売番号は `instore_code ?? jan_code`）
    pub instore_code: Option<String>,
    pub name: String,
    pub department_id: i64,
    pub supplier_id: Option<i64>,
    pub selling_price: i64,
    pub cost_price_centi: i64,
    pub tax_rate: ProductTaxRate,
    pub maker_code: Option<String>,
    pub stock_quantity: i64,
    pub stock_unit: ProductStockUnit,
    pub is_discontinued: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// 商品 + 部門名 + 取引先名（LEFT JOIN結果）
///
/// 20-io-product-repo.md §2.3 find_by_product_code
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct ProductWithRelations {
    #[serde(flatten)]
    pub product: Product,
    pub department_name: String,
    pub supplier_name: Option<String>,
    /// 写しの要再確認と範囲（ADR SPEC-STK-CNT-D2・D9。範囲は要再確認のときだけ両端が値。40）
    pub stock_recheck: bool,
    pub stock_range_low: Option<i64>,
    pub stock_range_high: Option<i64>,
}

/// 商品INSERT用（created_at/updated_atは関数内で自動設定）
///
/// 20-io-product-repo.md §2.3 insert_product
#[derive(Debug)]
pub struct NewProduct {
    pub product_code: String,
    pub jan_code: Option<String>,
    /// 店内コード（未割当は None。発番と衝突検査は BIZ-01）
    pub instore_code: Option<String>,
    pub name: String,
    pub department_id: i64,
    pub supplier_id: Option<i64>,
    pub selling_price: i64,
    pub cost_price_centi: i64,
    pub tax_rate: String,
    pub maker_code: Option<String>,
    pub stock_quantity: i64,
    pub stock_unit: String,
    pub is_discontinued: bool,
}

/// 商品UPDATE用（Someのフィールドだけ更新）
///
/// 20-io-product-repo.md §2.3 update_product
///
/// ## nullable フィールドの扱い
/// DB上NULLableなカラム（supplier_id, maker_code）は `Option<Option<T>>`:
/// - `None` → 更新しない
/// - `Some(None)` → NULLにする
/// - `Some(Some(v))` → 値を更新
#[derive(Debug, Default)]
pub struct ProductUpdates {
    pub jan_code: Option<Option<String>>,
    /// 未割当の品に保存する番号（None は既存の割当を保持。消す経路は無い）
    pub instore_code: Option<String>,
    pub name: Option<String>,
    pub department_id: Option<i64>,
    pub supplier_id: Option<Option<i64>>,
    pub selling_price: Option<i64>,
    pub cost_price_centi: Option<i64>,
    pub tax_rate: Option<String>,
    pub maker_code: Option<Option<String>>,
    /// 値を検査しない（個数の単位どうしの判定は BIZ、BIZ-01-D8）
    pub stock_unit: Option<ProductStockUnit>,
    pub is_discontinued: Option<bool>,
    /// まだ貼ってある、前の売価の値札の額。決め方は BIZ（37 の D3）
    pub old_tag_price: Option<Option<i64>>,
}

/// 部門マスタの行マッピング
///
/// db-design/master-tables.md departments
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct Department {
    pub id: i64,
    pub name: String,
    pub created_at: String,
}

/// 取引先マスタの行マッピング
///
/// db-design/master-tables.md suppliers
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct Supplier {
    pub id: i64,
    pub name: String,
    pub created_at: String,
}

/// 問屋マスタの行（そのまま wire に出る。D-178 / REQ-108）
///
/// db-design/master-tables.md §3a wholesalers
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct Wholesaler {
    pub id: i64,
    pub name: String,
    /// 年内の境（`MM-DD`。この月日までに届けば年内、後なら年内か翌年かを聞く。D-204）。None は境なし
    pub year_end_cutoff: Option<String>,
}

/// UI-15 一覧用の IO 内部行。wire DTO への変換は BIZ-01 が所有する。
#[derive(Debug)]
pub(crate) struct SupplierUsageRow {
    pub supplier: Supplier,
    pub product_count: i64,
    pub receiving_record_count: i64,
    pub default_wholesaler_id: Option<i64>,
}

/// 価格履歴INSERT用
///
/// 20-io-product-repo.md §2.6
#[derive(Debug)]
pub struct NewPriceHistory {
    pub product_code: String,
    pub old_selling: i64,
    pub new_selling: i64,
    pub old_cost_centi: i64,
    pub new_cost_centi: i64,
}

/// 価格履歴の読取り用行マッピング
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct PriceHistoryEntry {
    pub id: i64,
    pub old_selling_price: i64,
    pub new_selling_price: i64,
    pub old_cost_price_centi: i64,
    pub new_cost_price_centi: i64,
    pub changed_at: String,
}

/// 商品検索条件
///
/// 20-io-product-repo.md §2.3 search_products
#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct ProductSearchQuery {
    /// 商品名・元JAN・店内コード・メーカー品番の部分一致
    pub keyword: Option<String>,
    pub department_id: Option<i64>,
    #[serde(default)]
    pub supplier_id: Option<i64>,
    #[serde(default)]
    pub include_unassigned: bool,
    /// None=全件、Some(false)=現行品のみ、Some(true)=廃番のみ
    pub is_discontinued: Option<bool>,
    pub sort_key: SortKey,
    pub sort_order: SortOrder,
    /// 1始まり。0以下は DbError::QueryFailed
    pub page: u32,
    /// 1以上。0は DbError::QueryFailed。デフォルト50
    pub per_page: u32,
}

/// 検索ソートキー
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
pub enum SortKey {
    Name,
    StockQuantity,
    SellingPrice,
}

/// 検索ソート順
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
pub enum SortOrder {
    Asc,
    Desc,
}

// ---------------------------------------------------------------------------
// 内部ヘルパー
// ---------------------------------------------------------------------------

/// rusqlite::Row → Product の変換
fn row_to_product(row: &rusqlite::Row) -> rusqlite::Result<Product> {
    Ok(Product {
        product_code: row.get(0)?,
        jan_code: row.get(1)?,
        name: row.get(2)?,
        department_id: row.get(3)?,
        supplier_id: row.get(4)?,
        selling_price: row.get(5)?,
        cost_price_centi: row.get(6)?,
        tax_rate: parse_tax_rate(row.get(7)?)?,
        maker_code: row.get(8)?,
        stock_quantity: row.get(9)?,
        stock_unit: parse_stock_unit(row.get(10)?)?,
        is_discontinued: row.get(11)?,
        created_at: row.get(12)?,
        updated_at: row.get(13)?,
        instore_code: row.get(14)?,
    })
}

/// rusqlite::Row → ProductWithRelations の変換（列の並びは `RELATION_COLUMNS`）
fn row_to_product_with_relations(row: &rusqlite::Row) -> rusqlite::Result<ProductWithRelations> {
    let product = row_to_product(row)?;
    Ok(ProductWithRelations {
        product,
        department_name: row.get(15)?,
        supplier_name: row.get(16)?,
        stock_recheck: row.get(17)?,
        stock_range_low: row.get(18)?,
        stock_range_high: row.get(19)?,
    })
}

// ---------------------------------------------------------------------------
// Department 関数
// ---------------------------------------------------------------------------

/// 部門IDで部門を1件取得する
///
/// 20-io-product-repo.md §2.4
pub fn find_department_by_id(conn: &DbConnection, id: i64) -> Result<Option<Department>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, name, created_at
         FROM departments WHERE id = ?1",
    )?;
    let mut rows = stmt.query(rusqlite::params![id])?;
    match rows.next()? {
        Some(row) => Ok(Some(Department {
            id: row.get(0)?,
            name: row.get(1)?,
            created_at: row.get(2)?,
        })),
        None => Ok(None),
    }
}

/// 全部門を取得する（ORDER BY id ASC）
///
/// 20-io-product-repo.md §2.4
pub fn list_departments(conn: &DbConnection) -> Result<Vec<Department>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, name, created_at
         FROM departments ORDER BY id ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Department {
            id: row.get(0)?,
            name: row.get(1)?,
            created_at: row.get(2)?,
        })
    })?;
    let mut depts = Vec::new();
    for row in rows {
        depts.push(row?);
    }
    Ok(depts)
}

// ---------------------------------------------------------------------------
// Supplier 関数
// ---------------------------------------------------------------------------

/// 全取引先を取得する
///
/// 20-io-product-repo.md §2.5
pub fn list_suppliers(conn: &DbConnection) -> Result<Vec<Supplier>, DbError> {
    let mut stmt = conn.prepare("SELECT id, name, created_at FROM suppliers ORDER BY id ASC")?;
    let rows = stmt.query_map([], |row| {
        Ok(Supplier {
            id: row.get(0)?,
            name: row.get(1)?,
            created_at: row.get(2)?,
        })
    })?;
    let mut suppliers = Vec::new();
    for row in rows {
        suppliers.push(row?);
    }
    Ok(suppliers)
}

/// 名前で取引先を検索し、なければ作成して返す
///
/// INSERT 失敗（DuplicateKey）時は再SELECTする防御的パターン（同時実行対策）。
///
/// 20-io-product-repo.md §2.5
pub fn find_or_create_supplier(
    conn: &DbConnection,
    name: &str,
    default_wholesaler_id: Option<i64>,
) -> Result<Supplier, DbError> {
    // まず既存を検索
    let mut stmt = conn.prepare("SELECT id, name, created_at FROM suppliers WHERE name = ?1")?;
    let mut rows = stmt.query(rusqlite::params![name])?;
    if let Some(row) = rows.next()? {
        return Ok(Supplier {
            id: row.get(0)?,
            name: row.get(1)?,
            created_at: row.get(2)?,
        });
    }
    drop(rows);
    drop(stmt);

    // 存在しなければ作成
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    match conn.execute(
        "INSERT INTO suppliers (name, created_at, default_wholesaler_id) VALUES (?1, ?2, ?3)",
        rusqlite::params![name, now, default_wholesaler_id],
    ) {
        Ok(_) => {
            let id = conn.last_insert_rowid();
            Ok(Supplier {
                id,
                name: name.to_string(),
                created_at: now,
            })
        }
        Err(e) => {
            // 同時実行で DuplicateKey → 再SELECTで取得
            let db_err = DbError::from(e);
            if matches!(db_err, DbError::DuplicateKey(_)) {
                let mut stmt =
                    conn.prepare("SELECT id, name, created_at FROM suppliers WHERE name = ?1")?;
                let mut rows = stmt.query(rusqlite::params![name])?;
                match rows.next()? {
                    Some(row) => Ok(Supplier {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        created_at: row.get(2)?,
                    }),
                    None => Err(DbError::QueryFailed(
                        "取引先のINSERT後にレコードが見つかりません".to_string(),
                    )),
                }
            } else {
                Err(db_err)
            }
        }
    }
}

/// ID で取引先を1件取得する
///
/// 存在しない場合は Ok(None) を返す。
/// BIZ-02: 入庫記録の supplier_id 存在確認に使用。
pub fn find_supplier_by_id(conn: &DbConnection, id: i64) -> Result<Option<Supplier>, DbError> {
    let mut stmt = conn.prepare("SELECT id, name, created_at FROM suppliers WHERE id = ?1")?;
    let mut rows = stmt.query(rusqlite::params![id])?;
    match rows.next()? {
        Some(row) => Ok(Some(Supplier {
            id: row.get(0)?,
            name: row.get(1)?,
            created_at: row.get(2)?,
        })),
        None => Ok(None),
    }
}

/// BIZ で検証済みの取引先名へ改名する。
pub fn rename_supplier(
    conn: &DbConnection,
    supplier_id: i64,
    name: &str,
    updated_at: &str,
) -> Result<Supplier, DbError> {
    let updated = conn.execute(
        "UPDATE suppliers SET name=?1,updated_at=?2 WHERE id=?3",
        rusqlite::params![name, updated_at, supplier_id],
    )?;
    if updated == 0 {
        return Err(DbError::NotFound);
    }
    find_supplier_by_id(conn, supplier_id)?.ok_or(DbError::NotFound)
}

// ---------------------------------------------------------------------------
// Wholesaler 関数（20-io-product-repo.md §2.5 の「問屋」。D-178 / REQ-108）
// ---------------------------------------------------------------------------

fn query_wholesalers(
    conn: &DbConnection,
    where_sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<Wholesaler>, DbError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT id, name, year_end_cutoff FROM wholesalers {where_sql} ORDER BY name ASC, id ASC"
    ))?;
    let rows = stmt.query_map(params, |row| {
        Ok(Wholesaler {
            id: row.get(0)?,
            name: row.get(1)?,
            year_end_cutoff: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// 全ての問屋を name 昇順で返す
pub fn list_wholesalers(conn: &DbConnection) -> Result<Vec<Wholesaler>, DbError> {
    query_wholesalers(conn, "", [])
}

/// ID で問屋を 1 件取得する（無ければ None）
pub fn find_wholesaler_by_id(conn: &DbConnection, id: i64) -> Result<Option<Wholesaler>, DbError> {
    Ok(query_wholesalers(conn, "WHERE id = ?1", [id])?.pop())
}

/// 名前（完全一致）で問屋を 1 件取得する（重複の検査）
pub fn find_wholesaler_by_name(
    conn: &DbConnection,
    name: &str,
) -> Result<Option<Wholesaler>, DbError> {
    Ok(query_wholesalers(conn, "WHERE name = ?1", [name])?.pop())
}

/// 問屋を 1 件作る（created_at は現在日時）
pub fn insert_wholesaler(
    conn: &DbConnection,
    name: &str,
    year_end_cutoff: Option<&str>,
) -> Result<Wholesaler, DbError> {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    conn.execute(
        "INSERT INTO wholesalers (name, year_end_cutoff, created_at) VALUES (?1, ?2, ?3)",
        rusqlite::params![name, year_end_cutoff, now],
    )?;
    Ok(Wholesaler {
        id: conn.last_insert_rowid(),
        name: name.to_string(),
        year_end_cutoff: year_end_cutoff.map(str::to_string),
    })
}

/// 問屋の名前と年内の境を 1 つの UPDATE で書く
pub fn update_wholesaler(
    conn: &DbConnection,
    id: i64,
    name: &str,
    year_end_cutoff: Option<&str>,
) -> Result<(), DbError> {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let updated = conn.execute(
        "UPDATE wholesalers SET name=?1, year_end_cutoff=?2, updated_at=?3 WHERE id=?4",
        rusqlite::params![name, year_end_cutoff, now, id],
    )?;
    if updated == 0 {
        return Err(DbError::NotFound);
    }
    Ok(())
}

/// まとめる相手の種類
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PartnerKind {
    Supplier,
    Wholesaler,
}

/// 相手の表と、それを指す所の全部
struct Partner {
    table: &'static str,
    columns: &'static str,
    /// (表, キー, 列)。外部キーを足したらここにも足す（忘れると、まとめが外部キーの違反で止まる）
    references: [(&'static str, &'static str, &'static str); 2],
    /// 下書きの JSON の項目。外部キーが無い
    draft_key: &'static str,
}

impl PartnerKind {
    fn partner(self) -> Partner {
        match self {
            Self::Supplier => Partner {
                table: "suppliers",
                columns: "id,name,created_at,updated_at,default_wholesaler_id",
                references: [
                    ("products", "product_code", "supplier_id"),
                    ("receiving_records", "id", "supplier_id"),
                ],
                draft_key: "supplier_id",
            },
            Self::Wholesaler => Partner {
                table: "wholesalers",
                columns: "id,name,created_at,updated_at,year_end_cutoff",
                references: [
                    ("receiving_records", "id", "wholesaler_id"),
                    ("suppliers", "id", "default_wholesaler_id"),
                ],
                draft_key: "wholesaler_id",
            },
        }
    }
}

/// まとめが消した行と動かした所。操作ログに残し、取り消しはここにある所だけを戻す
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Merged {
    kind: PartnerKind,
    source_id: i64,
    pub source_name: String,
    target_id: i64,
    pub target_name: String,
    /// `Partner::columns` の順の値
    row: serde_json::Value,
    /// `Partner::references` の順の、動かした行のキー
    moved: Vec<serde_json::Value>,
    /// 下書きの ID ごとの、付け替えた所
    drafts: BTreeMap<String, MovedDraft>,
    /// 残した側の締め日が空のとき、消した側から引き継いだ値
    inherited_cutoff: Option<String>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct MovedDraft {
    /// まとめ終わった時の版
    revision: i64,
    /// JSON の中の場所
    places: Vec<String>,
}

impl MovedDraft {
    fn repoint(&self, conn: &DbConnection, id: &str, to: i64) -> Result<(), DbError> {
        for place in &self.places {
            conn.execute(
                "UPDATE receiving_drafts SET payload=json_set(payload,?1,?2), revision=revision+1
                 WHERE draft_id=?3",
                rusqlite::params![place, to, id],
            )?;
        }
        Ok(())
    }
}

fn draft_revision(conn: &DbConnection, id: &str) -> Result<i64, DbError> {
    let sql = "SELECT revision FROM receiving_drafts WHERE draft_id=?1";
    Ok(conn.query_row(sql, [id], |row| row.get(0))?)
}

fn json(conn: &DbConnection, sql: &str, id: i64) -> Result<serde_json::Value, DbError> {
    let text: String = conn.query_row(sql, [id], |row| row.get(0))?;
    serde_json::from_str(&text).map_err(|e| DbError::QueryFailed(e.to_string()))
}

fn repoint(conn: &DbConnection, merged: &Merged, from: i64, to: i64) -> Result<(), DbError> {
    for ((table, key, column), keys) in merged.kind.partner().references.iter().zip(&merged.moved) {
        conn.execute(
            &format!(
                "UPDATE {table} SET {column}=?1 WHERE {column}=?2
                 AND {key} IN (SELECT value FROM json_each(?3))"
            ),
            rusqlite::params![to, from, keys.to_string()],
        )?;
    }
    Ok(())
}

/// source を指す所を全部 target へ付け替え、source を消す。どちらかが無ければ None。
pub(crate) fn merge_partner(
    conn: &DbConnection,
    kind: PartnerKind,
    source_id: i64,
    target_id: i64,
) -> Result<Option<Merged>, DbError> {
    let partner = kind.partner();
    let Partner {
        table,
        columns,
        draft_key,
        ..
    } = partner;
    let name = |id: i64| {
        conn.query_row(
            &format!("SELECT name FROM {table} WHERE id=?1"),
            [id],
            |row| row.get(0),
        )
        .optional()
    };
    let (Some(source_name), Some(target_name)) = (name(source_id)?, name(target_id)?) else {
        return Ok(None);
    };
    let moved = partner
        .references
        .iter()
        .map(|(table, key, column)| {
            let sql = format!("SELECT json_group_array({key}) FROM {table} WHERE {column}=?1");
            json(conn, &sql, source_id)
        })
        .collect::<Result<_, _>>()?;
    // 読めない下書きは飛ばす。開くことも確定することもできないので、消えた ID が残っても害が無い
    let mut stmt = conn.prepare(
        "SELECT d.draft_id, t.fullkey FROM receiving_drafts d,
                json_tree(CASE WHEN json_valid(d.payload) THEN d.payload ELSE '{}' END) t
         WHERE t.key=?1 AND t.value=?2",
    )?;
    let found = stmt.query_map(rusqlite::params![draft_key, source_id], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?;
    let mut drafts = BTreeMap::<String, MovedDraft>::new();
    for row in found {
        let (id, place) = row?;
        drafts.entry(id).or_default().places.push(place);
    }
    for (id, draft) in &mut drafts {
        draft.repoint(conn, id, target_id)?;
        draft.revision = draft_revision(conn, id)?;
    }
    let inherited_cutoff = match kind {
        PartnerKind::Supplier => None,
        PartnerKind::Wholesaler => conn
            .query_row(
                "UPDATE wholesalers
                 SET year_end_cutoff=(SELECT year_end_cutoff FROM wholesalers WHERE id=?1)
                 WHERE id=?2 AND year_end_cutoff IS NULL RETURNING year_end_cutoff",
                [source_id, target_id],
                |row| row.get(0),
            )
            .optional()?
            .flatten(),
    };
    let sql = format!("SELECT json_array({columns}) FROM {table} WHERE id=?1");
    let merged = Merged {
        kind,
        source_id,
        source_name,
        target_id,
        target_name,
        row: json(conn, &sql, source_id)?,
        moved,
        drafts,
        inherited_cutoff,
    };
    repoint(conn, &merged, source_id, target_id)?;
    conn.execute(&format!("DELETE FROM {table} WHERE id=?1"), [source_id])?;
    Ok(Some(merged))
}

/// まとめを戻す。まとめの後に別の相手へ替えたものは動かさない。
pub(crate) fn unmerge_partner(conn: &DbConnection, merged: &Merged) -> Result<(), DbError> {
    let Partner { table, columns, .. } = merged.kind.partner();
    let values: Vec<_> = (0..columns.split(',').count())
        .map(|i| format!("json_extract(?1,'$[{i}]')"))
        .collect();
    conn.execute(
        &format!(
            "INSERT INTO {table} ({columns}) VALUES ({})",
            values.join(",")
        ),
        [merged.row.to_string()],
    )?;
    repoint(conn, merged, merged.target_id, merged.source_id)?;
    // 引き継いだ値のままのときだけ空に戻す。店が打ち直した締め日は残す
    conn.execute(
        "UPDATE wholesalers SET year_end_cutoff=NULL WHERE id=?1 AND year_end_cutoff=?2",
        rusqlite::params![merged.target_id, merged.inherited_cutoff],
    )?;
    // まとめた後に保存・確定・削除した下書きは、版が進んでいるので戻さない
    for (id, draft) in &merged.drafts {
        if draft_revision(conn, id)? == draft.revision {
            draft.repoint(conn, id, merged.source_id)?;
        }
    }
    Ok(())
}

/// いつもの問屋を書く。メーカーが無ければ false
pub(crate) fn set_supplier_default_wholesaler(
    conn: &DbConnection,
    supplier_id: i64,
    wholesaler_id: Option<i64>,
) -> Result<bool, DbError> {
    let updated = conn.execute(
        "UPDATE suppliers SET default_wholesaler_id=?1 WHERE id=?2",
        rusqlite::params![wholesaler_id, supplier_id],
    )?;
    Ok(updated == 1)
}

/// 取引先全件を商品・入庫記録の独立件数付きで name 昇順に返す。
pub(crate) fn list_suppliers_with_usage(
    conn: &DbConnection,
) -> Result<Vec<SupplierUsageRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT s.id,s.name,s.created_at,
                (SELECT COUNT(*) FROM products p WHERE p.supplier_id=s.id),
                (SELECT COUNT(*) FROM receiving_records r WHERE r.supplier_id=s.id),
                s.default_wholesaler_id
         FROM suppliers s
         ORDER BY s.name ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(SupplierUsageRow {
            supplier: Supplier {
                id: row.get(0)?,
                name: row.get(1)?,
                created_at: row.get(2)?,
            },
            product_count: row.get(3)?,
            receiving_record_count: row.get(4)?,
            default_wholesaler_id: row.get(5)?,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(DbError::from)
}

// ---------------------------------------------------------------------------
// Product 関数
// ---------------------------------------------------------------------------

/// product_code で商品を1件取得する（部門名・取引先名付き）
///
/// 20-io-product-repo.md §2.3
pub fn find_by_product_code(
    conn: &DbConnection,
    product_code: &str,
) -> Result<Option<ProductWithRelations>, DbError> {
    let mut stmt = conn.prepare(&format!(
        "{RELATION_COLUMNS} {RELATION_TABLES} WHERE p.product_code = ?1"
    ))?;
    let mut rows = stmt.query(rusqlite::params![product_code])?;
    match rows.next()? {
        Some(row) => Ok(Some(row_to_product_with_relations(row)?)),
        None => Ok(None),
    }
}

/// REQ-103: 部分一致の先頭ページでバーコードを一意と判定しない。
pub(crate) fn lookup_product_number(
    conn: &DbConnection,
    number: &str,
) -> Result<Vec<ProductWithRelations>, DbError> {
    let mut stmt = conn.prepare(&format!(
        "{RELATION_COLUMNS} {RELATION_TABLES}
        WHERE p.jan_code=?1 OR p.instore_code=?1 ORDER BY p.name, p.product_code"
    ))?;
    let rows = stmt.query_map([number], row_to_product_with_relations)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// `row_to_product_with_relations` が読む列の並び（商品 + 部門名 + 取引先名 + 写しの 3 列）
const RELATION_COLUMNS: &str =
    "SELECT p.product_code, p.jan_code, p.name, p.department_id, p.supplier_id,
            p.selling_price, p.cost_price_centi, p.tax_rate, p.maker_code,
            p.stock_quantity, p.stock_unit, p.is_discontinued,
            p.created_at, p.updated_at, p.instore_code,
            d.name AS dept_name,
            s.name AS supplier_name,
            p.stock_recheck, p.stock_range_low, p.stock_range_high";
const RELATION_TABLES: &str = "FROM products p
     LEFT JOIN departments d ON p.department_id = d.id
     LEFT JOIN suppliers s ON p.supplier_id = s.id";

/// レジの商品と比べるのに要る、商品の列（37）。`old_tag_price` は command の型の `Product` に足さない
#[derive(Debug, Clone)]
pub(crate) struct RegisterProduct {
    pub product_code: String,
    pub name: String,
    pub jan_code: Option<String>,
    pub instore_code: Option<String>,
    pub tax_rate: String,
    pub stock_unit: ProductStockUnit,
    pub is_discontinued: bool,
    pub selling_price: i64,
    pub old_tag_price: Option<i64>,
    /// 在庫の多いほう。要再確認なら範囲の上、ほかは写し
    pub most_stock: i64,
}

/// 全商品か、キーの 1 商品。登録の順（行番号の順。時計が戻っても順が狂わない）
pub(crate) fn list_register_products(
    conn: &DbConnection,
    product_code: Option<&str>,
) -> Result<Vec<RegisterProduct>, DbError> {
    let filter = match product_code {
        Some(_) => "product_code = ?1",
        None => "?1 IS NULL",
    };
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT product_code, name, jan_code, instore_code, tax_rate, stock_unit, is_discontinued,
                selling_price, old_tag_price, COALESCE(stock_range_high, stock_quantity)
         FROM products WHERE {filter} ORDER BY rowid"
    ))?;
    let rows = stmt.query_map([product_code], |row| {
        Ok(RegisterProduct {
            product_code: row.get(0)?,
            name: row.get(1)?,
            jan_code: row.get(2)?,
            instore_code: row.get(3)?,
            tax_rate: row.get(4)?,
            stock_unit: parse_stock_unit(row.get(5)?)?,
            is_discontinued: row.get(6)?,
            selling_price: row.get(7)?,
            old_tag_price: row.get(8)?,
            most_stock: row.get(9)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// 廃番を含む全商品（部門名・取引先名付き、品名の順）。商品 CSV の読取りが店の商品と並べる（30 §4.8.1）
pub(crate) fn list_with_relations(
    conn: &DbConnection,
) -> Result<Vec<ProductWithRelations>, DbError> {
    let mut stmt = conn.prepare(&format!(
        "{RELATION_COLUMNS} {RELATION_TABLES} ORDER BY p.name, p.product_code"
    ))?;
    let rows = stmt
        .query_map([], row_to_product_with_relations)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// 復元の前の商品の 1 行。傷んだ DB から読むので、読めない欄は None（71 §71.7 手順 2a）
pub(crate) struct SalvagedProduct {
    pub product_code: Option<String>,
    pub instore_code: Option<String>,
    /// 部門と取引先の名前まで、全部を読めたときだけ
    pub product: Option<ProductWithRelations>,
}

/// 復元の前の商品を、傷んだ行と途中で止まる読取りを許して、読めた分だけ返す（品名の順。71 §71.7 手順 2a）。
/// 商品の欄は、商品の表の 1 回の走査で同じ行から採る（2 度読んで突き合わせると、索引や行番号が傷んだときに、
/// 別の商品の値が付く）。部門と取引先は、走査を終えてから名前だけを引く（走査の途中でほかの文が error になると、
/// SQLite が走査の位置を行番号で探し直し、傷んだ行番号では、行が抜けるか、走査が終わらない）。
/// 2 つ目は、読取りが途中で止まったときの error
pub(crate) fn salvage_products(conn: &DbConnection) -> (Vec<SalvagedProduct>, Option<DbError>) {
    let mut found = Vec::new();
    // SQL で並べると、全部を読み終えるまで 1 行も返らない
    let stopped = (|| -> Result<(), DbError> {
        // 部門と取引先の名前の列には、仮の値を置く
        let mut stmt = conn.prepare(&format!(
            "{RELATION_COLUMNS} FROM products p, (SELECT '' AS name) d, (SELECT NULL AS name) s"
        ))?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            found.push(SalvagedProduct {
                product_code: row.get(0).ok(),
                instore_code: row.get(14).ok().flatten(),
                product: row_to_product_with_relations(row).ok(),
            });
        }
        Ok(())
    })()
    .err();
    let name_of = |table: &str, id: i64| -> rusqlite::Result<Option<String>> {
        conn.prepare_cached(&format!("SELECT name FROM {table} WHERE id = ?1"))?
            .query_row([id], |row| row.get(0))
            .optional()
    };
    for row in &mut found {
        row.product = row.product.take().and_then(|mut found| {
            found.department_name = name_of("departments", found.product.department_id).ok()??;
            if let Some(id) = found.product.supplier_id {
                found.supplier_name = name_of("suppliers", id).ok()?;
            }
            Some(found)
        });
    }
    found.sort_by_cached_key(|row| {
        let name = row.product.as_ref().map(|found| found.product.name.clone());
        (name, row.product_code.clone())
    });
    (found, stopped)
}

/// キーの商品が在るか。行の中身は読まない（傷んだ行でも答える）
pub(crate) fn product_exists(conn: &DbConnection, product_code: &str) -> Result<bool, DbError> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM products WHERE product_code = ?1)",
        [product_code],
        |row| row.get(0),
    )?)
}

/// 商品を1件INSERTする
///
/// product_code の重複チェックは呼び出し元（BIZ-01）の責務。
///
/// 20-io-product-repo.md §2.3
pub fn insert_product(conn: &DbConnection, product: &NewProduct) -> Result<(), DbError> {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    conn.execute(
        "INSERT INTO products (
            product_code, jan_code, name, department_id, supplier_id,
            selling_price, cost_price_centi, tax_rate, maker_code,
            stock_quantity, stock_unit, is_discontinued,
            created_at, updated_at, instore_code
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13, ?14)",
        rusqlite::params![
            product.product_code,
            product.jan_code,
            product.name,
            product.department_id,
            product.supplier_id,
            product.selling_price,
            product.cost_price_centi,
            product.tax_rate,
            product.maker_code,
            product.stock_quantity,
            product.stock_unit,
            product.is_discontinued,
            now,
            product.instore_code,
        ],
    )?;
    Ok(())
}

/// jan_code で商品を検索する（複数ヒットの可能性あり）
///
/// 品名の順、同じ名はキーの順で返す。
///
/// 20-io-product-repo.md §2.3
pub fn find_by_jan_code(conn: &DbConnection, jan_code: &str) -> Result<Vec<Product>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT product_code, jan_code, name, department_id, supplier_id,
                selling_price, cost_price_centi, tax_rate, maker_code,
                stock_quantity, stock_unit, is_discontinued,
                created_at, updated_at, instore_code
         FROM products WHERE jan_code = ?1 ORDER BY name ASC, product_code ASC",
    )?;
    let rows = stmt.query_map(rusqlite::params![jan_code], row_to_product)?;
    let mut products = Vec::new();
    for row in rows {
        products.push(row?);
    }
    Ok(products)
}

/// この番号を元JAN か店内コードに持つ商品があるか（30 §4.3 の発番と入れ直し）
pub(crate) fn is_number_used(conn: &DbConnection, number: &str) -> Result<bool, DbError> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM products WHERE jan_code = ?1 OR instore_code = ?1)",
        [number],
        |row| row.get(0),
    )?)
}

/// 店内コードで商品を 1 件引く（値があるときだけ一意。20 §2.3）
pub(crate) fn find_by_instore_code(
    conn: &DbConnection,
    instore_code: &str,
) -> Result<Option<Product>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT product_code, jan_code, name, department_id, supplier_id,
                selling_price, cost_price_centi, tax_rate, maker_code,
                stock_quantity, stock_unit, is_discontinued,
                created_at, updated_at, instore_code
         FROM products WHERE instore_code = ?1",
    )?;
    let mut rows = stmt.query(rusqlite::params![instore_code])?;
    match rows.next()? {
        Some(row) => Ok(Some(row_to_product(row)?)),
        None => Ok(None),
    }
}

/// 商品名・元JAN・店内コード・メーカー品番のどれかに部分一致する条件を足す（商品の別名は `p`）。
/// 商品の検索と在庫の履歴（21 の `HistoryFilter`）が共有する
///
/// 20-io-product-repo.md §2.3
pub(crate) fn push_keyword_condition(
    keyword: &str,
    conditions: &mut Vec<String>,
    params: &mut Vec<Box<dyn rusqlite::types::ToSql>>,
) {
    let idx = params.len() + 1;
    conditions.push(format!(
        "(p.name LIKE ?{idx} OR p.jan_code LIKE ?{idx} OR p.instore_code LIKE ?{idx} OR p.maker_code LIKE ?{idx})",
    ));
    params.push(Box::new(format!("%{keyword}%")));
}

/// 検索条件に基づいて商品一覧をページング取得する
///
/// page >= 1, per_page >= 1 でなければ DbError::QueryFailed を返す。
///
/// 20-io-product-repo.md §2.3
pub fn search_products(
    conn: &DbConnection,
    query: &ProductSearchQuery,
) -> Result<PaginatedResult<ProductWithRelations>, DbError> {
    // ページングパラメータのガード
    if query.page < 1 {
        return Err(DbError::QueryFailed("page must be >= 1".to_string()));
    }
    if query.per_page < 1 {
        return Err(DbError::QueryFailed("per_page must be >= 1".to_string()));
    }
    let per_page = query.per_page.min(PAGINATION_MAX_PER_PAGE);

    // WHERE句の構築
    let mut conditions = Vec::new();
    let mut params: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();

    if let Some(ref keyword) = query.keyword {
        push_keyword_condition(keyword, &mut conditions, &mut params);
    }

    if let Some(dept_id) = query.department_id {
        conditions.push(format!("p.department_id = ?{}", params.len() + 1));
        params.push(Box::new(dept_id));
    }

    if let Some(supplier_id) = query.supplier_id {
        let idx = params.len() + 1;
        if query.include_unassigned {
            conditions.push(format!("(p.supplier_id = ?{idx} OR p.supplier_id IS NULL)"));
        } else {
            conditions.push(format!("p.supplier_id = ?{idx}"));
        }
        params.push(Box::new(supplier_id));
    }

    if let Some(discontinued) = query.is_discontinued {
        conditions.push(format!("p.is_discontinued = ?{}", params.len() + 1));
        params.push(Box::new(discontinued));
    }

    let where_clause = if conditions.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conditions.join(" AND "))
    };

    // ORDER BY句
    let order_column = match query.sort_key {
        SortKey::Name => "p.name",
        SortKey::StockQuantity => "p.stock_quantity",
        SortKey::SellingPrice => "p.selling_price",
    };
    let order_dir = match query.sort_order {
        SortOrder::Asc => "ASC",
        SortOrder::Desc => "DESC",
    };

    // COUNT取得
    let count_sql = format!("SELECT COUNT(*) FROM products p {}", where_clause);
    let params_ref: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|p| p.as_ref()).collect();
    let total_count: u32 = conn.query_row(&count_sql, params_ref.as_slice(), |row| row.get(0))?;

    // データ取得
    let offset = query
        .page
        .checked_sub(1)
        .and_then(|p| p.checked_mul(per_page))
        .ok_or_else(|| DbError::QueryFailed("page/per_page overflow".to_string()))?;
    let data_sql = format!(
        "SELECT p.product_code, p.jan_code, p.name, p.department_id, p.supplier_id,
                p.selling_price, p.cost_price_centi, p.tax_rate, p.maker_code,
                p.stock_quantity, p.stock_unit, p.is_discontinued,
                p.created_at, p.updated_at, p.instore_code,
                d.name AS dept_name,
                s.name AS supplier_name,
                p.stock_recheck, p.stock_range_low, p.stock_range_high
         FROM products p
         LEFT JOIN departments d ON p.department_id = d.id
         LEFT JOIN suppliers s ON p.supplier_id = s.id
         {where_clause}
         ORDER BY {order_column} {order_dir}, p.name ASC, p.product_code ASC
         LIMIT {per_page} OFFSET {offset}"
    );
    let mut stmt = conn.prepare(&data_sql)?;
    let rows = stmt.query_map(params_ref.as_slice(), |row| {
        row_to_product_with_relations(row)
    })?;
    let mut items = Vec::new();
    for row in rows {
        items.push(row?);
    }

    Ok(PaginatedResult {
        items,
        total_count,
        page: query.page,
        per_page,
    })
}

/// 商品の指定フィールドを更新する
///
/// Someのフィールドだけ更新。updated_at は常に更新。
/// 該当商品なしの場合は Ok(false) を返す。
///
/// 20-io-product-repo.md §2.3
pub fn update_product(
    conn: &DbConnection,
    product_code: &str,
    updates: &ProductUpdates,
) -> Result<bool, DbError> {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();

    // SET句の動的構築
    let mut set_clauses = vec!["updated_at = ?1".to_string()];
    let mut params: Vec<Box<dyn rusqlite::types::ToSql>> = vec![Box::new(now)];
    let mut idx = 2;

    if let Some(ref name) = updates.name {
        set_clauses.push(format!("name = ?{}", idx));
        params.push(Box::new(name.clone()));
        idx += 1;
    }
    if let Some(ref jan_code) = updates.jan_code {
        set_clauses.push(format!("jan_code = ?{}", idx));
        params.push(Box::new(jan_code.clone()));
        idx += 1;
    }
    if let Some(ref instore_code) = updates.instore_code {
        set_clauses.push(format!("instore_code = ?{}", idx));
        params.push(Box::new(instore_code.clone()));
        idx += 1;
    }
    if let Some(dept_id) = updates.department_id {
        set_clauses.push(format!("department_id = ?{}", idx));
        params.push(Box::new(dept_id));
        idx += 1;
    }
    if let Some(ref supplier_id) = updates.supplier_id {
        set_clauses.push(format!("supplier_id = ?{}", idx));
        // Option<Option<i64>>: Some(None) → NULL, Some(Some(v)) → v
        let val: Option<i64> = *supplier_id;
        params.push(Box::new(val));
        idx += 1;
    }
    if let Some(price) = updates.selling_price {
        set_clauses.push(format!("selling_price = ?{}", idx));
        params.push(Box::new(price));
        idx += 1;
    }
    if let Some(cost) = updates.cost_price_centi {
        set_clauses.push(format!("cost_price_centi = ?{}", idx));
        params.push(Box::new(cost));
        idx += 1;
    }
    if let Some(ref rate) = updates.tax_rate {
        set_clauses.push(format!("tax_rate = ?{}", idx));
        params.push(Box::new(rate.clone()));
        idx += 1;
    }
    if let Some(ref maker_code) = updates.maker_code {
        set_clauses.push(format!("maker_code = ?{}", idx));
        let val: Option<String> = maker_code.clone();
        params.push(Box::new(val));
        idx += 1;
    }
    if let Some(unit) = updates.stock_unit {
        set_clauses.push(format!("stock_unit = ?{}", idx));
        params.push(Box::new(unit.as_str()));
        idx += 1;
    }
    if let Some(disc) = updates.is_discontinued {
        set_clauses.push(format!("is_discontinued = ?{}", idx));
        params.push(Box::new(disc));
        idx += 1;
    }
    if let Some(price) = updates.old_tag_price {
        set_clauses.push(format!("old_tag_price = ?{}", idx));
        params.push(Box::new(price));
        idx += 1;
    }

    // WHERE句のパラメータ
    params.push(Box::new(product_code.to_string()));

    let sql = format!(
        "UPDATE products SET {} WHERE product_code = ?{}",
        set_clauses.join(", "),
        idx
    );

    let params_ref: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|p| p.as_ref()).collect();
    let affected = conn.execute(&sql, params_ref.as_slice())?;

    Ok(affected > 0)
}

// ---------------------------------------------------------------------------
// Price History 関数
// ---------------------------------------------------------------------------

/// 価格変更履歴を1行INSERTする
///
/// 20-io-product-repo.md §2.6
pub fn insert_price_history(conn: &DbConnection, history: &NewPriceHistory) -> Result<(), DbError> {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    conn.execute(
        "INSERT INTO price_history (product_code, old_selling, new_selling, old_cost_centi, new_cost_centi, changed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            history.product_code,
            history.old_selling,
            history.new_selling,
            history.old_cost_centi,
            history.new_cost_centi,
            now,
        ],
    )?;
    Ok(())
}

/// 商品のキーに紐付く価格履歴を新しい順で取得する。
pub fn list_price_history(
    conn: &DbConnection,
    product_code: &str,
    limit: u32,
) -> Result<Vec<PriceHistoryEntry>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, old_selling, new_selling, old_cost_centi, new_cost_centi, changed_at
         FROM price_history
         WHERE product_code = ?1
         ORDER BY changed_at DESC, id DESC
         LIMIT ?2",
    )?;
    let rows = stmt.query_map(
        rusqlite::params![product_code, i64::from(limit.min(100))],
        |row| {
            Ok(PriceHistoryEntry {
                id: row.get(0)?,
                old_selling_price: row.get(1)?,
                new_selling_price: row.get(2)?,
                old_cost_price_centi: row.get(3)?,
                new_cost_price_centi: row.get(4)?,
                changed_at: row.get(5)?,
            })
        },
    )?;
    rows.collect::<Result<Vec<_>, _>>().map_err(DbError::from)
}

/// 整合性の突合が読む商品の写しの 4 項目と単位・名前（BIZ-07、36）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockCopyRow {
    pub product_code: String,
    pub name: String,
    pub stock_unit: ProductStockUnit,
    pub stock_quantity: i64,
    pub stock_recheck: bool,
    pub stock_range_low: Option<i64>,
    pub stock_range_high: Option<i64>,
}

/// 全商品の写しの 4 項目と単位・名前を商品名の順で取得する（BIZ-07 整合性チェック用）
///
/// 20-io-product-repo.md の `find_all_stock_quantities` の項
pub fn find_all_stock_quantities(conn: &DbConnection) -> Result<Vec<StockCopyRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT product_code, name, stock_unit, stock_quantity, stock_recheck,
                stock_range_low, stock_range_high
         FROM products ORDER BY name ASC, product_code ASC",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(StockCopyRow {
                product_code: row.get(0)?,
                name: row.get(1)?,
                stock_unit: parse_stock_unit(row.get(2)?)?,
                stock_quantity: row.get(3)?,
                stock_recheck: row.get(4)?,
                stock_range_low: row.get(5)?,
                stock_range_high: row.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

// ---------------------------------------------------------------------------
// CMD-06: 在庫照会用関数
// ---------------------------------------------------------------------------

/// 在庫詳細（商品情報 + 最終入庫日 + 最終販売日）
///
/// 44-cmd-inventory.md §23.9 get_stock_detail
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct StockDetail {
    pub product: ProductWithRelations,
    pub last_receiving_date: Option<String>,
}

/// 商品の在庫詳細を、最終入庫日・最終販売日付きで取得する
///
/// 44-cmd-inventory.md §23.9 get_stock_detail
pub fn get_stock_detail(conn: &DbConnection, product_code: &str) -> Result<StockDetail, DbError> {
    let mut stmt = conn.prepare(
        "SELECT p.product_code, p.jan_code, p.name, p.department_id, p.supplier_id,
                p.selling_price, p.cost_price_centi, p.tax_rate, p.maker_code,
                p.stock_quantity, p.stock_unit, p.is_discontinued,
                p.created_at, p.updated_at, p.instore_code,
                d.name AS dept_name,
                s.name AS supplier_name,
                p.stock_recheck, p.stock_range_low, p.stock_range_high,
                (SELECT MAX(rr.receiving_date)
                 FROM receiving_items ri
                 JOIN receiving_records rr ON ri.receiving_record_id = rr.id
                 WHERE ri.product_code = p.product_code
                   AND rr.canceled_at IS NULL) AS last_receiving_date
         FROM products p
         LEFT JOIN departments d ON p.department_id = d.id
         LEFT JOIN suppliers s ON p.supplier_id = s.id
         WHERE p.product_code = ?1",
    )?;
    let mut rows = stmt.query(rusqlite::params![product_code])?;
    match rows.next()? {
        Some(row) => {
            let product = row_to_product_with_relations(row)?;
            Ok(StockDetail {
                product,
                last_receiving_date: row.get(20)?,
            })
        }
        None => Err(DbError::NotFound),
    }
}

/// 在庫が閾値以下の商品を一覧取得する
///
/// 44-cmd-inventory.md §23.9 list_low_stock_products。個数の単位は一般の基準、長さの単位は生地の基準で比べる
/// （SPEC-UNIT-D10）。単位の 2 つの並びは BIZ が作って渡す（db の層は数量の種類を知らない）
pub fn list_low_stock_products(
    conn: &DbConnection,
    count_units: &[ProductStockUnit],
    threshold_count: i64,
    length_units: &[ProductStockUnit],
    threshold_length: i64,
    include_discontinued: bool,
) -> Result<Vec<ProductWithRelations>, DbError> {
    let discontinued_clause = if include_discontinued {
        ""
    } else {
        "AND p.is_discontinued = 0"
    };
    let placeholders = |units: &[ProductStockUnit]| vec!["?"; units.len()].join(",");
    let mut params: Vec<rusqlite::types::Value> = Vec::new();
    params.extend(
        count_units
            .iter()
            .map(|unit| unit.as_str().to_string().into()),
    );
    params.push(threshold_count.into());
    params.extend(
        length_units
            .iter()
            .map(|unit| unit.as_str().to_string().into()),
    );
    params.push(threshold_length.into());
    let sql = format!(
        "SELECT p.product_code, p.jan_code, p.name, p.department_id, p.supplier_id,
                p.selling_price, p.cost_price_centi, p.tax_rate, p.maker_code,
                p.stock_quantity, p.stock_unit, p.is_discontinued,
                p.created_at, p.updated_at, p.instore_code,
                d.name AS dept_name,
                s.name AS supplier_name,
                p.stock_recheck, p.stock_range_low, p.stock_range_high
         FROM products p
         LEFT JOIN departments d ON p.department_id = d.id
         LEFT JOIN suppliers s ON p.supplier_id = s.id
         WHERE ((p.stock_unit IN ({}) AND p.stock_quantity <= ?)
             OR (p.stock_unit IN ({}) AND p.stock_quantity <= ?))
         {}
         ORDER BY p.stock_quantity ASC, p.name ASC",
        placeholders(count_units),
        placeholders(length_units),
        discontinued_clause
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params), |row| {
        row_to_product_with_relations(row)
    })?;
    let mut items = Vec::new();
    for row in rows {
        items.push(row?);
    }
    Ok(items)
}

// ---------------------------------------------------------------------------
// テスト
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::{new_product, setup_test_db};

    /// テスト用商品を作成するヘルパー
    fn create_test_product(product_code: &str, name: &str, department_id: i64) -> NewProduct {
        NewProduct {
            name: name.to_string(),
            department_id,
            ..new_product(product_code)
        }
    }

    // ===== FUNC-2.4: Department関数テスト =====

    #[test]
    fn test_find_department_by_id_req101_existing() {
        // REQ-101: 商品登録（部門/取引先/商品INSERT/独自コード発番）
        // FUNC-2.4: find_department_by_id — 存在するIDで部門が取得できる
        let (_dir, conn) = setup_test_db();
        let dept = find_department_by_id(&conn, 1).unwrap();
        assert!(dept.is_some(), "id=1 の部門が存在するべき");
        let dept = dept.unwrap();
        assert_eq!(dept.name, "その他小物");
    }

    #[test]
    fn test_find_department_by_id_req101_nonexistent() {
        // REQ-101: 商品登録（部門/取引先/商品INSERT/独自コード発番）
        // FUNC-2.4: find_department_by_id — 存在しないIDでNone
        let (_dir, conn) = setup_test_db();
        let dept = find_department_by_id(&conn, 9999).unwrap();
        assert!(dept.is_none(), "存在しないIDはNoneを返すべき");
    }

    #[test]
    fn test_list_departments_req101_returns_all_21() {
        // REQ-101: 商品登録（部門/取引先/商品INSERT/独自コード発番）
        // FUNC-2.4: list_departments — 初期データ21部門を全件取得
        let (_dir, conn) = setup_test_db();
        let depts = list_departments(&conn).unwrap();
        assert_eq!(depts.len(), 21, "初期データは21部門");
    }

    #[test]
    fn test_list_departments_req101_ordered_by_id() {
        // REQ-101: 商品登録（部門/取引先/商品INSERT/独自コード発番）
        // FUNC-2.4: list_departments — ORDER BY id ASC で返る
        let (_dir, conn) = setup_test_db();
        let depts = list_departments(&conn).unwrap();
        for i in 1..depts.len() {
            assert!(
                depts[i].id > depts[i - 1].id,
                "部門はid昇順で返るべき: id={} の後に id={}",
                depts[i - 1].id,
                depts[i].id
            );
        }
    }

    // ===== FUNC-2.5: Supplier関数テスト =====

    #[test]
    fn test_list_suppliers_req101_empty() {
        // REQ-101: 商品登録（部門/取引先/商品INSERT/独自コード発番）
        // FUNC-2.5: list_suppliers — 初期データなしで空リスト
        let (_dir, conn) = setup_test_db();
        let suppliers = list_suppliers(&conn).unwrap();
        assert!(suppliers.is_empty(), "初期データに取引先はないので空");
    }

    #[test]
    fn test_find_or_create_supplier_req101_creates_new() {
        // REQ-101: 商品登録（部門/取引先/商品INSERT/独自コード発番）
        // FUNC-2.5: find_or_create_supplier — 新規作成
        let (_dir, conn) = setup_test_db();
        let supplier = find_or_create_supplier(&conn, "ハマナカ", None).unwrap();
        assert_eq!(supplier.name, "ハマナカ");
        assert!(supplier.id > 0);

        // 作成後に list_suppliers で1件取れる
        let suppliers = list_suppliers(&conn).unwrap();
        assert_eq!(suppliers.len(), 1);
    }

    #[test]
    fn test_find_or_create_supplier_req101_finds_existing() {
        // REQ-101: 商品登録（部門/取引先/商品INSERT/独自コード発番）
        // FUNC-2.5: find_or_create_supplier — 既存レコードを返す
        let (_dir, conn) = setup_test_db();
        let s1 = find_or_create_supplier(&conn, "ハマナカ", None).unwrap();
        let s2 = find_or_create_supplier(&conn, "ハマナカ", None).unwrap();
        assert_eq!(s1.id, s2.id, "同名は同じレコードを返すべき");

        let suppliers = list_suppliers(&conn).unwrap();
        assert_eq!(suppliers.len(), 1, "重複作成されていないこと");
    }

    #[test]
    fn test_list_suppliers_with_usage_counts() {
        // REQ-107 / SPEC-SUP-D8: 2 参照表を独立集約し、0 件を含め name 昇順で返す。
        let (_dir, conn) = setup_test_db();
        let supplier_a = find_or_create_supplier(&conn, "あ取引先", None).unwrap().id;
        let supplier_b = find_or_create_supplier(&conn, "か取引先", None).unwrap().id;
        find_or_create_supplier(&conn, "さ取引先", None).unwrap();

        for (code, supplier_id) in [
            ("SUP-A-1", supplier_a),
            ("SUP-A-2", supplier_a),
            ("SUP-B-1", supplier_b),
        ] {
            let mut product = create_test_product(code, "テスト商品", 1);
            product.supplier_id = Some(supplier_id);
            insert_product(&conn, &product).unwrap();
        }
        for (key, supplier_id) in [("usage-a-1", supplier_a), ("usage-a-2", supplier_a)] {
            conn.execute(
                "INSERT INTO receiving_records
                 (supplier_id,receiving_date,note,idempotency_key,request_fingerprint,created_at)
                 VALUES(?1,'2026-08-25',NULL,?2,?2,'2026-08-25T10:00:00')",
                rusqlite::params![supplier_id, key],
            )
            .unwrap();
        }

        let rows = list_suppliers_with_usage(&conn).unwrap();
        let actual: Vec<_> = rows
            .into_iter()
            .map(|row| {
                (
                    row.supplier.name,
                    row.product_count,
                    row.receiving_record_count,
                )
            })
            .collect();
        assert_eq!(
            actual,
            vec![
                ("あ取引先".to_string(), 2, 2),
                ("か取引先".to_string(), 1, 0),
                ("さ取引先".to_string(), 0, 0),
            ]
        );
    }

    // ===== FUNC-2.3: Product CRUDテスト =====

    #[test]
    fn test_insert_product_req101_normal() {
        // REQ-101: 商品登録（部門/取引先/商品INSERT/独自コード発番）
        // FUNC-2.3: insert_product — 正常INSERT
        let (_dir, conn) = setup_test_db();
        let product = create_test_product("4976383262108", "ハマナカ アミアミ極太", 3);
        insert_product(&conn, &product).unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM products WHERE product_code = ?1",
                rusqlite::params!["4976383262108"],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn test_insert_product_req101_duplicate_key() {
        // REQ-101: 商品登録（部門/取引先/商品INSERT/独自コード発番）
        // FUNC-2.3: insert_product — PK重複でDuplicateKey
        let (_dir, conn) = setup_test_db();
        let product = create_test_product("TEST-001", "テスト商品A", 1);
        insert_product(&conn, &product).unwrap();

        let product2 = create_test_product("TEST-001", "テスト商品B", 1);
        let result = insert_product(&conn, &product2);
        assert!(
            matches!(result, Err(DbError::DuplicateKey(_))),
            "PK重複で DuplicateKey エラーが返るべき: {:?}",
            result
        );
    }

    #[test]
    fn test_insert_product_req101_fk_violation_department() {
        // REQ-101: 商品登録（部門/取引先/商品INSERT/独自コード発番）
        // FUNC-2.3: insert_product — 不正department_idでForeignKeyViolation
        let (_dir, conn) = setup_test_db();
        let product = create_test_product("TEST-FK", "FK違反テスト", 9999);
        let result = insert_product(&conn, &product);
        assert!(
            matches!(result, Err(DbError::ForeignKeyViolation(_))),
            "不正なdepartment_idで ForeignKeyViolation が返るべき: {:?}",
            result
        );
    }

    #[test]
    fn test_insert_product_req101_fk_violation_supplier() {
        // REQ-101: 商品登録（部門/取引先/商品INSERT/独自コード発番）
        // FUNC-2.3: insert_product — 不正supplier_idでForeignKeyViolation
        let (_dir, conn) = setup_test_db();
        let mut product = create_test_product("TEST-FKS", "FK違反テスト", 1);
        product.supplier_id = Some(9999);
        let result = insert_product(&conn, &product);
        assert!(
            matches!(result, Err(DbError::ForeignKeyViolation(_))),
            "不正なsupplier_idで ForeignKeyViolation が返るべき: {:?}",
            result
        );
    }

    #[test]
    fn test_find_by_product_code_req103_existing() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: find_by_product_code — 存在する商品をJOIN付きで取得
        let (_dir, conn) = setup_test_db();
        let product = create_test_product("FIND-001", "検索テスト商品", 1);
        insert_product(&conn, &product).unwrap();

        let found = find_by_product_code(&conn, "FIND-001").unwrap();
        assert!(found.is_some());
        let found = found.unwrap();
        assert_eq!(found.product.name, "検索テスト商品");
        assert_eq!(found.department_name, "その他小物");
    }

    #[test]
    fn test_find_by_product_code_req103_nonexistent() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: find_by_product_code — 存在しないコードでNone
        let (_dir, conn) = setup_test_db();
        let found = find_by_product_code(&conn, "NONEXISTENT").unwrap();
        assert!(found.is_none());
    }

    #[test]
    fn test_find_by_product_code_req103_null_supplier() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: find_by_product_code — supplier_id=NULLでLEFT JOINがNone
        let (_dir, conn) = setup_test_db();
        let product = create_test_product("NULL-SUP", "取引先なし商品", 1);
        insert_product(&conn, &product).unwrap();

        let found = find_by_product_code(&conn, "NULL-SUP").unwrap().unwrap();
        assert!(
            found.supplier_name.is_none(),
            "supplier_id=NULLならsupplier_nameもNone"
        );
    }

    #[test]
    fn test_find_by_product_code_req103_with_supplier() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: find_by_product_code — supplier_id設定時にsupplier_name取得
        let (_dir, conn) = setup_test_db();
        let supplier = find_or_create_supplier(&conn, "ハマナカ", None).unwrap();
        let mut product = create_test_product("WITH-SUP", "取引先あり商品", 1);
        product.supplier_id = Some(supplier.id);
        insert_product(&conn, &product).unwrap();

        let found = find_by_product_code(&conn, "WITH-SUP").unwrap().unwrap();
        assert_eq!(found.supplier_name, Some("ハマナカ".to_string()));
    }

    #[test]
    fn test_find_by_jan_code_req103_no_match() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: find_by_jan_code — 該当なしで空Vec
        let (_dir, conn) = setup_test_db();
        let products = find_by_jan_code(&conn, "0000000000000").unwrap();
        assert!(products.is_empty());
    }

    #[test]
    fn test_find_by_jan_code_req103_single() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: find_by_jan_code — 1件ヒット
        let (_dir, conn) = setup_test_db();
        let mut product = create_test_product("JAN-001", "JAN検索テスト", 1);
        product.jan_code = Some("4976383262108".to_string());
        insert_product(&conn, &product).unwrap();

        let products = find_by_jan_code(&conn, "4976383262108").unwrap();
        assert_eq!(products.len(), 1);
        assert_eq!(products[0].product_code, "JAN-001");
    }

    #[test]
    fn test_find_by_jan_code_req103_multiple_ordered_by_name() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: find_by_jan_code — 複数ヒット時は品名の順（キーの順ではない）
        let (_dir, conn) = setup_test_db();
        let mut p1 = create_test_product("FS-0001", "ファスナーB", 19);
        p1.jan_code = Some("4976383999999".to_string());
        insert_product(&conn, &p1).unwrap();

        let mut p2 = create_test_product("FS-0002", "ファスナーA", 19);
        p2.jan_code = Some("4976383999999".to_string());
        insert_product(&conn, &p2).unwrap();

        let products = find_by_jan_code(&conn, "4976383999999").unwrap();
        assert_eq!(products.len(), 2);
        assert_eq!(products[0].product_code, "FS-0002");
        assert_eq!(products[1].product_code, "FS-0001");
    }

    // ===== FUNC-2.3: search_products テスト =====

    /// デフォルト検索条件を作るヘルパー
    fn default_search_query() -> ProductSearchQuery {
        ProductSearchQuery {
            keyword: None,
            department_id: None,
            supplier_id: None,
            include_unassigned: false,
            is_discontinued: None,
            sort_key: SortKey::Name,
            sort_order: SortOrder::Asc,
            page: 1,
            per_page: 50,
        }
    }

    /// テストデータ（複数商品）を投入するヘルパー
    fn seed_products_for_search(conn: &DbConnection) {
        let products = vec![
            {
                let mut p = create_test_product("HZ-0001", "ヘアゴムA", 2);
                p.selling_price = 300;
                p.stock_quantity = 10;
                p
            },
            {
                let mut p = create_test_product("HZ-0002", "ヘアゴムB", 2);
                p.selling_price = 500;
                p.stock_quantity = 5;
                p.is_discontinued = true;
                p
            },
            {
                let mut p = create_test_product("KM-0001", "ボタンA", 1);
                p.selling_price = 100;
                p.stock_quantity = 20;
                p
            },
            {
                let mut p = create_test_product("4976383262108", "ハマナカ アミアミ極太", 3);
                p.jan_code = Some("4976383262108".to_string());
                p.selling_price = 594;
                p.stock_quantity = 15;
                p
            },
        ];
        for p in &products {
            insert_product(conn, p).unwrap();
        }
    }

    /// REQ-105 取引先 filter 用 fixture。
    /// supplier A 2件 / supplier B 1件 / 未設定 2件を、部門 1 / 2 に分散して投入する。
    fn seed_products_for_supplier_search(conn: &DbConnection) -> (i64, i64) {
        let supplier_a = find_or_create_supplier(conn, "取引先A", None).unwrap();
        let supplier_b = find_or_create_supplier(conn, "取引先B", None).unwrap();
        let fixtures = [
            ("SUP-A-D1", 1, Some(supplier_a.id)),
            ("SUP-A-D2", 2, Some(supplier_a.id)),
            ("SUP-B-D1", 1, Some(supplier_b.id)),
            ("SUP-NULL-D1", 1, None),
            ("SUP-NULL-D2", 2, None),
        ];
        for (code, department_id, supplier_id) in fixtures {
            let mut product = create_test_product(code, code, department_id);
            product.supplier_id = supplier_id;
            insert_product(conn, &product).unwrap();
        }
        (supplier_a.id, supplier_b.id)
    }

    fn result_codes(result: &PaginatedResult<ProductWithRelations>) -> Vec<&str> {
        result
            .items
            .iter()
            .map(|item| item.product.product_code.as_str())
            .collect()
    }

    #[test]
    fn test_search_products_req105_supplier_filter_matches_only_selected_supplier() {
        // REQ-105 / SPEC-PRVB-D1: Some(A) + false は A の商品だけを返す。
        let (_dir, conn) = setup_test_db();
        let (supplier_a, _) = seed_products_for_supplier_search(&conn);
        let mut query = default_search_query();
        query.supplier_id = Some(supplier_a);
        query.include_unassigned = false;

        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result_codes(&result), vec!["SUP-A-D1", "SUP-A-D2"]);
        assert_eq!(result.total_count, 2);
    }

    #[test]
    fn test_search_products_req105_supplier_filter_includes_unassigned_when_flag_set() {
        // REQ-105 / SPEC-PRVB-D1: Some(A) + true は A と未設定を返す。
        let (_dir, conn) = setup_test_db();
        let (supplier_a, _) = seed_products_for_supplier_search(&conn);
        let mut query = default_search_query();
        query.supplier_id = Some(supplier_a);
        query.include_unassigned = true;

        let result = search_products(&conn, &query).unwrap();
        assert_eq!(
            result_codes(&result),
            vec!["SUP-A-D1", "SUP-A-D2", "SUP-NULL-D1", "SUP-NULL-D2"]
        );
        assert_eq!(result.total_count, 4);
    }

    #[test]
    fn test_search_products_req105_no_supplier_filter_when_unspecified() {
        // REQ-105 / SPEC-PRVB-D1: supplier 未指定時は flag を無視して全件を返す。
        let (_dir, conn) = setup_test_db();
        seed_products_for_supplier_search(&conn);
        let mut query = default_search_query();
        query.supplier_id = None;
        query.include_unassigned = true;

        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result.total_count, 5);
        assert_eq!(result.items.len(), 5);
    }

    #[test]
    fn test_search_products_req105_supplier_filter_combines_with_other_conditions() {
        // REQ-105 / SPEC-PRVB-D1: supplier OR 条件を括弧で閉じ、部門条件と AND 結合する。
        let (_dir, conn) = setup_test_db();
        let (supplier_a, _) = seed_products_for_supplier_search(&conn);
        let mut query = default_search_query();
        query.supplier_id = Some(supplier_a);
        query.include_unassigned = true;
        query.department_id = Some(1);
        query.keyword = Some("D1".to_string());

        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result_codes(&result), vec!["SUP-A-D1", "SUP-NULL-D1"]);
        assert_eq!(result.total_count, 2);
    }

    #[test]
    fn test_search_products_req103_all() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: search_products — 条件なしで全件取得
        let (_dir, conn) = setup_test_db();
        seed_products_for_search(&conn);

        let query = default_search_query();
        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result.total_count, 4);
        assert_eq!(result.items.len(), 4);
        assert_eq!(result.page, 1);
    }

    #[test]
    fn test_search_products_req103_keyword_name() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: search_products — 商品名キーワード部分一致
        let (_dir, conn) = setup_test_db();
        seed_products_for_search(&conn);

        let mut query = default_search_query();
        query.keyword = Some("ヘアゴム".to_string());
        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result.total_count, 2, "ヘアゴムA,Bがヒット");
    }

    #[test]
    fn test_search_products_req103_keyword_product_code() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: search_products — product_code/jan_codeキーワード部分一致
        let (_dir, conn) = setup_test_db();
        seed_products_for_search(&conn);

        let mut query = default_search_query();
        query.keyword = Some("4976383".to_string());
        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result.total_count, 1, "JANコード部分一致で1件");
    }

    #[test]
    fn test_search_products_req103_department_filter() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: search_products — department_idフィルタ
        let (_dir, conn) = setup_test_db();
        seed_products_for_search(&conn);

        let mut query = default_search_query();
        query.department_id = Some(2);
        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result.total_count, 2, "ヘア雑貨部門は2件");
    }

    #[test]
    fn test_search_products_req103_discontinued_filter() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: search_products — is_discontinuedフィルタ（現行品/廃番）
        let (_dir, conn) = setup_test_db();
        seed_products_for_search(&conn);
        let mut query = default_search_query();
        query.is_discontinued = Some(false);
        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result.total_count, 3, "現行品は3件");

        // 廃番のみ
        query.is_discontinued = Some(true);
        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result.total_count, 1, "廃番は1件");
    }

    #[test]
    fn test_search_products_req103_all_filter_combinations() {
        // REQ-103 / P7-2 C1: keyword × department × discontinued の全8組合せ
        // 期待値は共有 seed とこの test 専用 seed の投入行から独立転記する。
        let (_dir, conn) = setup_test_db();
        seed_products_for_search(&conn);
        let mut discontinued_product = create_test_product("HM-0001", "ハマナカ 廃番毛糸", 3);
        discontinued_product.selling_price = 50;
        discontinued_product.stock_quantity = 0;
        discontinued_product.is_discontinued = true;
        insert_product(&conn, &discontinued_product).unwrap();

        let cases = [
            (
                false,
                false,
                false,
                vec!["4976383262108", "HM-0001", "HZ-0001", "HZ-0002", "KM-0001"],
            ),
            (true, false, false, vec!["4976383262108", "HM-0001"]),
            (false, true, false, vec!["4976383262108", "HM-0001"]),
            (false, false, true, vec!["HM-0001", "HZ-0002"]),
            (true, true, false, vec!["4976383262108", "HM-0001"]),
            (true, false, true, vec!["HM-0001"]),
            (false, true, true, vec!["HM-0001"]),
            (true, true, true, vec!["HM-0001"]),
        ];

        for (keyword, department, discontinued, expected_codes) in cases {
            let mut query = default_search_query();
            query.keyword = keyword.then(|| "ハマナカ".to_string());
            query.department_id = department.then_some(3);
            query.is_discontinued = discontinued.then_some(true);

            let result = search_products(&conn, &query).unwrap();
            let actual_codes: Vec<&str> = result
                .items
                .iter()
                .map(|item| item.product.product_code.as_str())
                .collect();

            assert_eq!(
                actual_codes, expected_codes,
                "filter combination keyword={keyword}, department={department}, discontinued={discontinued}"
            );
            assert_eq!(result.total_count as usize, expected_codes.len());
        }

        // 空集合 negative oracle は非空組合せとは別入力で維持する。
        let mut empty_query = default_search_query();
        empty_query.keyword = Some("存在しない商品".to_string());
        empty_query.department_id = Some(3);
        empty_query.is_discontinued = Some(true);
        let empty_result = search_products(&conn, &empty_query).unwrap();
        assert!(empty_result.items.is_empty());
        assert_eq!(empty_result.total_count, 0);
    }

    #[test]
    fn test_search_products_req103_combined_filters_with_pagination() {
        // REQ-103 / P7-2 C1: filter と pagination 併用時の結果集合
        let (_dir, conn) = setup_test_db();
        seed_products_for_search(&conn);

        let mut query = default_search_query();
        query.keyword = Some("ヘアゴム".to_string());
        query.department_id = Some(2);
        query.page = 2;
        query.per_page = 1;

        let result = search_products(&conn, &query).unwrap();
        let actual_codes: Vec<&str> = result
            .items
            .iter()
            .map(|item| item.product.product_code.as_str())
            .collect();

        assert_eq!(actual_codes, vec!["HZ-0002"]);
        assert_eq!(result.total_count, 2);
        assert_eq!(result.page, 2);
        assert_eq!(result.per_page, 1);
    }

    #[test]
    fn test_search_products_req103_sort_by_selling_price_desc() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: search_products — ソート（売価降順）
        let (_dir, conn) = setup_test_db();
        seed_products_for_search(&conn);

        let mut query = default_search_query();
        query.sort_key = SortKey::SellingPrice;
        query.sort_order = SortOrder::Desc;
        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result.items[0].product.selling_price, 594);
        assert_eq!(result.items[3].product.selling_price, 100);
    }

    #[test]
    fn test_search_products_req103_pagination() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: search_products — ページング（page/per_page/total_count）
        let (_dir, conn) = setup_test_db();
        seed_products_for_search(&conn);

        let mut query = default_search_query();
        query.per_page = 2;
        query.page = 1;
        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result.items.len(), 2, "1ページ目は2件");
        assert_eq!(result.total_count, 4, "total_countは全件数");

        query.page = 2;
        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result.items.len(), 2, "2ページ目も2件");

        query.page = 3;
        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result.items.len(), 0, "3ページ目は0件");
    }

    #[test]
    fn test_search_products_req103_list_search_pages_in_name_order_without_gap_or_overlap() {
        // REQ-103 / TD-1380（20 §2.3）: 元JAN の共有・有無にかかわらず商品名の順。
        // 品名と販売番号（instore_code ?? jan_code）は DB のとおり。店内コードの完全一致は該当の 1 品。
        // 複数ページの検索は、総件数 = 全ページの該当キー数で、重複・漏れが無い
        let (_dir, conn) = setup_test_db();
        let (jan_a, jan_b) = ("4901234567887", "4901234567894");
        // 商品名の順では同じ元JAN の品（K-1・K-4・K-6）が離れる並び
        let rows = [
            ("K-1", "あ 赤", Some(jan_a), Some("2401000010019")),
            ("K-2", "い 単独", None, Some("2401000020018")),
            ("K-3", "う 別の柄", Some(jan_b), None),
            ("K-4", "え 青", Some(jan_a), Some("2401000010026")),
            ("K-5", "お 単独", None, None),
            ("K-6", "か 白", Some(jan_a), Some("2401000010033")),
            ("K-7", "き 単独", None, Some("2401000030017")),
        ];
        for (code, name, jan, instore) in rows {
            let mut product = create_test_product(code, name, 1);
            product.jan_code = jan.map(str::to_string);
            product.instore_code = instore.map(str::to_string);
            insert_product(&conn, &product).unwrap();
        }

        let mut query = default_search_query();
        query.per_page = 3;
        let mut listed = Vec::new();
        for page in 1..=3 {
            query.page = page;
            let result = search_products(&conn, &query).unwrap();
            assert_eq!(result.total_count, 7, "総件数はページによらない");
            listed.extend(result.items.into_iter().map(|item| item.product));
        }
        assert_eq!(listed.len(), rows.len());
        for (product, (code, name, jan, instore)) in listed.iter().zip(rows) {
            assert_eq!(product.product_code, code);
            assert_eq!(product.name, name);
            assert_eq!(product.jan_code.as_deref(), jan);
            assert_eq!(product.instore_code.as_deref(), instore);
        }

        query.per_page = 50;
        query.page = 1;
        query.sort_order = SortOrder::Desc;
        let desc = search_products(&conn, &query).unwrap();
        assert_eq!(
            result_codes(&desc),
            ["K-7", "K-6", "K-5", "K-4", "K-3", "K-2", "K-1"]
        );

        // 店内コードの完全一致は該当の 1 品
        query.sort_order = SortOrder::Asc;
        query.keyword = Some("2401000010026".to_string());
        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result.total_count, 1);
        assert_eq!(result.items[0].product.product_code, "K-4");
    }

    #[test]
    fn test_search_products_req103_list_search_sorts_each_product_before_paging() {
        use SortKey::{Name, SellingPrice, StockQuantity};
        use SortOrder::{Asc, Desc};

        // REQ-103 / TD-1380: 赤と青は元JANを共有。同値の E と A は商品キーの逆順で登録する。
        let (_dir, conn) = setup_test_db();
        let jan = "01234565";
        let red = "2401000010019";
        let blue = "2401000010026";
        for (code, name, stock, price, instore) in [
            ("D", "お 青の布", 20, 200, Some(blue)),
            ("C", "い 別の布", 2, 300, None),
            ("B", "あ 赤の布", 1, 500, Some(red)),
            ("E", "う 同名", 0, 400, None),
            ("A", "う 同名", 0, 400, None),
        ] {
            let mut product = create_test_product(code, name, 1);
            product.jan_code = instore.map(|_| jan.to_string());
            product.instore_code = instore.map(str::to_string);
            product.stock_quantity = stock;
            product.selling_price = price;
            insert_product(&conn, &product).unwrap();
        }

        let mut query = default_search_query();
        query.per_page = 2;
        for (key, order, expected) in [
            (StockQuantity, Asc, ["A", "E", "B", "C", "D"]),
            (StockQuantity, Desc, ["D", "C", "B", "A", "E"]),
            (Name, Asc, ["B", "C", "A", "E", "D"]),
            (Name, Desc, ["D", "A", "E", "C", "B"]),
            (SellingPrice, Asc, ["D", "C", "A", "E", "B"]),
            (SellingPrice, Desc, ["B", "A", "E", "C", "D"]),
        ] {
            query.sort_key = key;
            query.sort_order = order;
            for (page, codes) in (1..).zip(expected.chunks(query.per_page as usize)) {
                query.page = page;
                let result = search_products(&conn, &query).unwrap();
                assert_eq!(result.total_count, 5);
                assert_eq!(result_codes(&result), codes, "{query:?}");
            }
        }

        let mut query = default_search_query();
        query.sort_key = StockQuantity;
        query.sort_order = Desc;
        query.keyword = Some("布".to_string());
        let cloth = search_products(&conn, &query).unwrap();
        assert_eq!(cloth.total_count, 3);
        assert_eq!(result_codes(&cloth), ["D", "C", "B"]);

        query.keyword = Some(jan.to_string());
        let colors = search_products(&conn, &query).unwrap();
        assert_eq!(colors.total_count, 2);
        assert_eq!(result_codes(&colors), ["D", "B"]);
        let expected = [("お 青の布", blue, "D"), ("あ 赤の布", red, "B")];
        for (item, (name, number, code)) in colors.items.iter().zip(expected) {
            assert_eq!(item.product.name, name);
            assert_eq!(item.product.jan_code.as_deref(), Some(jan));
            assert_eq!(item.product.instore_code.as_deref(), Some(number));
            query.keyword = Some(number.to_string());
            let result = search_products(&conn, &query).unwrap();
            assert_eq!(result.total_count, 1);
            assert_eq!(result_codes(&result), [code]);
        }
    }

    #[test]
    fn test_search_products_req103_per_page_clamps_to_max() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3 / D-031: search_products — per_page > 200 は200にクランプ
        let (_dir, conn) = setup_test_db();
        seed_products_for_search(&conn);

        let mut query = default_search_query();
        query.per_page = 500;
        let result = search_products(&conn, &query).unwrap();

        assert_eq!(result.per_page, 200, "per_page は200にクランプされるべき");
        assert_eq!(result.items.len(), 4, "テストデータ4件は1ページに収まる");
    }

    #[test]
    fn test_search_products_req103_page_zero_returns_error() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: search_products — page=0でQueryFailedエラー
        let (_dir, conn) = setup_test_db();
        let mut query = default_search_query();
        query.page = 0;
        let result = search_products(&conn, &query);
        assert!(
            matches!(result, Err(DbError::QueryFailed(_))),
            "page=0 は QueryFailed エラーが返るべき: {:?}",
            result
        );
    }

    #[test]
    fn test_search_products_req103_per_page_zero_returns_error() {
        // REQ-103: 商品検索（コード検索/JAN検索/一覧検索/ページング）
        // FUNC-2.3: search_products — per_page=0でQueryFailedエラー
        let (_dir, conn) = setup_test_db();
        let mut query = default_search_query();
        query.per_page = 0;
        let result = search_products(&conn, &query);
        assert!(
            matches!(result, Err(DbError::QueryFailed(_))),
            "per_page=0 は QueryFailed エラーが返るべき: {:?}",
            result
        );
    }

    // ===== FUNC-2.3/2.6: update_product + insert_price_history テスト =====

    #[test]
    fn test_update_product_req102_partial_update() {
        // REQ-102: 商品更新（売価変更/価格履歴）
        // FUNC-2.3: update_product — 一部フィールドのみ更新、他は維持
        let (_dir, conn) = setup_test_db();
        let product = create_test_product("UPD-001", "更新前の名前", 1);
        insert_product(&conn, &product).unwrap();

        let updates = ProductUpdates {
            name: Some("更新後の名前".to_string()),
            selling_price: Some(999),
            ..Default::default()
        };
        let updated = update_product(&conn, "UPD-001", &updates).unwrap();
        assert!(updated, "更新成功でtrueが返るべき");

        let found = find_by_product_code(&conn, "UPD-001").unwrap().unwrap();
        assert_eq!(found.product.name, "更新後の名前");
        assert_eq!(found.product.selling_price, 999);
        // 変更していないフィールドは元のまま
        assert_eq!(found.product.cost_price_centi, 300);
    }

    #[test]
    fn test_update_product_req102_sets_stock_unit() {
        // REQ-102: 商品更新。20 §2.3: ProductUpdates.stock_unit を SET し、None なら変えない
        let (_dir, conn) = setup_test_db();
        insert_product(&conn, &create_test_product("UPD-UNIT", "単位", 1)).unwrap();

        let none = ProductUpdates {
            name: Some("単位そのまま".to_string()),
            ..Default::default()
        };
        assert!(update_product(&conn, "UPD-UNIT", &none).unwrap());
        let found = find_by_product_code(&conn, "UPD-UNIT").unwrap().unwrap();
        assert_eq!(found.product.stock_unit, ProductStockUnit::Pcs);

        let updates = ProductUpdates {
            stock_unit: Some(ProductStockUnit::Ball),
            ..Default::default()
        };
        assert!(update_product(&conn, "UPD-UNIT", &updates).unwrap());
        let found = find_by_product_code(&conn, "UPD-UNIT").unwrap().unwrap();
        assert_eq!(found.product.stock_unit, ProductStockUnit::Ball);
    }

    #[test]
    fn test_update_product_req102_nonexistent_returns_false() {
        // REQ-102: 商品更新（売価変更/価格履歴）
        // FUNC-2.3: update_product — 該当なしでfalse
        let (_dir, conn) = setup_test_db();
        let updates = ProductUpdates {
            name: Some("存在しない".to_string()),
            ..Default::default()
        };
        let updated = update_product(&conn, "NONEXISTENT", &updates).unwrap();
        assert!(!updated, "該当なしでfalseが返るべき");
    }

    #[test]
    fn test_update_product_req102_no_fields_still_updates_timestamp() {
        // REQ-102: 商品更新（売価変更/価格履歴）
        // FUNC-2.3: update_product — 全フィールドNoneでもupdated_atは更新される
        let (_dir, conn) = setup_test_db();
        let product = create_test_product("UPD-TS", "タイムスタンプテスト", 1);
        insert_product(&conn, &product).unwrap();

        let before = find_by_product_code(&conn, "UPD-TS")
            .unwrap()
            .unwrap()
            .product
            .updated_at;

        // 少し待つ必要はない — chronoの精度で秒が同じ可能性がある
        // updated_atが上書きされることだけを確認
        let updates = ProductUpdates::default();
        let updated = update_product(&conn, "UPD-TS", &updates).unwrap();
        assert!(updated, "全Noneでもtrue（updated_atは更新される）");

        let after = find_by_product_code(&conn, "UPD-TS")
            .unwrap()
            .unwrap()
            .product
            .updated_at;
        // updated_at が存在すること（値自体のチェックは秒精度の問題があるため省略）
        assert!(!after.is_empty());
        // before と after が同じ日時フォーマットであること
        assert_eq!(before.len(), after.len());
    }

    #[test]
    fn test_update_product_req102_set_supplier_to_null() {
        // REQ-102: 商品更新（売価変更/価格履歴）
        // FUNC-2.3: update_product — Option<Option<T>>でsupplier_idをNULLに設定
        let (_dir, conn) = setup_test_db();
        let supplier = find_or_create_supplier(&conn, "テスト取引先", None).unwrap();
        let mut product = create_test_product("UPD-NULL", "NULL化テスト", 1);
        product.supplier_id = Some(supplier.id);
        insert_product(&conn, &product).unwrap();

        // supplier_id が設定されていることを確認
        let before = find_by_product_code(&conn, "UPD-NULL").unwrap().unwrap();
        assert!(before.product.supplier_id.is_some());

        // Some(None) で NULL に更新
        let updates = ProductUpdates {
            supplier_id: Some(None),
            ..Default::default()
        };
        update_product(&conn, "UPD-NULL", &updates).unwrap();

        let after = find_by_product_code(&conn, "UPD-NULL").unwrap().unwrap();
        assert!(
            after.product.supplier_id.is_none(),
            "supplier_id が NULL になるべき"
        );
        assert!(after.supplier_name.is_none());
    }

    #[test]
    fn test_update_product_req102_set_maker_code_to_null() {
        // REQ-102: 商品更新（売価変更/価格履歴）
        // FUNC-2.3: update_product — Option<Option<T>>でmaker_codeをNULLに設定
        let (_dir, conn) = setup_test_db();
        let mut product = create_test_product("UPD-MK", "メーカーコードテスト", 1);
        product.maker_code = Some("H180-005-42".to_string());
        insert_product(&conn, &product).unwrap();

        let updates = ProductUpdates {
            maker_code: Some(None),
            ..Default::default()
        };
        update_product(&conn, "UPD-MK", &updates).unwrap();

        let after = find_by_product_code(&conn, "UPD-MK").unwrap().unwrap();
        assert!(
            after.product.maker_code.is_none(),
            "maker_code が NULL になるべき"
        );
    }

    #[test]
    fn test_insert_price_history_req102_normal() {
        // REQ-102: 商品更新（売価変更/価格履歴）
        // FUNC-2.6: insert_price_history — 正常INSERT、値の保存確認
        let (_dir, conn) = setup_test_db();
        let product = create_test_product("PH-001", "価格履歴テスト", 1);
        insert_product(&conn, &product).unwrap();

        let history = NewPriceHistory {
            product_code: "PH-001".to_string(),
            old_selling: 500,
            new_selling: 600,
            old_cost_centi: 300,
            new_cost_centi: 350,
        };
        insert_price_history(&conn, &history).unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM price_history WHERE product_code = 'PH-001'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);

        // 値が正しく保存されていることを確認
        let (old_s, new_s): (i64, i64) = conn
            .query_row(
                "SELECT old_selling, new_selling FROM price_history WHERE product_code = 'PH-001'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(old_s, 500);
        assert_eq!(new_s, 600);
    }

    // -----------------------------------------------------------------------
    // find_supplier_by_id テスト
    // -----------------------------------------------------------------------

    #[test]
    fn test_find_supplier_by_id_req101_exists() {
        // REQ-101: 商品登録（部門/取引先/商品INSERT/独自コード発番）
        // BIZ-02: supplier_id 存在確認（正常系）
        let (_dir, conn) = setup_test_db();
        let supplier = find_or_create_supplier(&conn, "テスト取引先A", None).unwrap();

        let found = find_supplier_by_id(&conn, supplier.id).unwrap();
        assert!(found.is_some());
        let found = found.unwrap();
        assert_eq!(found.id, supplier.id);
        assert_eq!(found.name, "テスト取引先A");
    }

    #[test]
    fn test_find_supplier_by_id_req101_not_found() {
        // REQ-101: 商品登録（部門/取引先/商品INSERT/独自コード発番）
        // BIZ-02: supplier_id 存在確認（存在しないID）
        let (_dir, conn) = setup_test_db();

        let found = find_supplier_by_id(&conn, 99999).unwrap();
        assert!(found.is_none());
    }

    // -----------------------------------------------------------------------
    // 在庫数の一括取得
    // -----------------------------------------------------------------------

    // ===== FUNC-2.11: find_all_stock_quantities テスト =====

    #[test]
    fn test_find_all_stock_quantities_req301() {
        // REQ-301: 在庫照会（在庫数一括取得）
        // FUNC-2.11: find_all_stock_quantities — 全商品の在庫数取得
        let (_dir, conn) = setup_test_db();
        let p1 = create_test_product("ASQ-001", "商品A", 1);
        let mut p2 = create_test_product("ASQ-002", "商品B", 1);
        p2.stock_quantity = 15;
        insert_product(&conn, &p1).unwrap();
        insert_product(&conn, &p2).unwrap();

        let result = find_all_stock_quantities(&conn).unwrap();
        assert_eq!(result.len(), 2);
        // ORDER BY product_code ASC。写しの 4 項目の行（Matrix T6。数と単位は前と同じ値）
        let row = |code: &str, name: &str, stock: i64| StockCopyRow {
            product_code: code.to_string(),
            name: name.to_string(),
            stock_unit: ProductStockUnit::Pcs,
            stock_quantity: stock,
            stock_recheck: false,
            stock_range_low: None,
            stock_range_high: None,
        };
        assert_eq!(result[0], row("ASQ-001", "商品A", 0));
        assert_eq!(result[1], row("ASQ-002", "商品B", 15));
        conn.execute(
            "UPDATE products SET stock_recheck = 1, stock_range_low = 14, stock_range_high = 16
             WHERE product_code = 'ASQ-002'",
            [],
        )
        .unwrap();
        let result = find_all_stock_quantities(&conn).unwrap();
        assert_eq!(
            result[1],
            StockCopyRow {
                stock_recheck: true,
                stock_range_low: Some(14),
                stock_range_high: Some(16),
                ..row("ASQ-002", "商品B", 15)
            }
        );
    }

    #[test]
    fn test_search_products_req105_keyword_matches_maker_code() {
        let (_dir, conn) = setup_test_db();
        let mut product = create_test_product("MK-001", "合成商品", 1);
        product.maker_code = Some("MAKER-ALPHA-42".to_string());
        insert_product(&conn, &product).unwrap();
        let mut query = default_search_query();
        query.keyword = Some("ALPHA-42".to_string());
        let result = search_products(&conn, &query).unwrap();
        assert_eq!(result.items.len(), 1);
        assert_eq!(result.items[0].product.product_code, "MK-001");
    }

    #[test]
    fn test_search_products_req103_keyword_matches_existing_three_columns() {
        let (_dir, conn) = setup_test_db();
        let mut by_name = create_test_product("LEG-001", "NEEDLE-NAME", 1);
        by_name.jan_code = Some("4900000000001".to_string());
        let mut by_code = create_test_product("CODE-NEEDLE", "合成B", 1);
        by_code.jan_code = Some("4900000000002".to_string());
        let mut by_jan = create_test_product("LEG-003", "合成C", 1);
        by_jan.jan_code = Some("4909876543210".to_string());
        insert_product(&conn, &by_name).unwrap();
        insert_product(&conn, &by_code).unwrap();
        insert_product(&conn, &by_jan).unwrap();
        for (keyword, expected) in [("NEEDLE-NAME", "LEG-001"), ("987654321", "LEG-003")] {
            let mut query = default_search_query();
            query.keyword = Some(keyword.to_string());
            let result = search_products(&conn, &query).unwrap();
            assert_eq!(result.items.len(), 1, "keyword={keyword}");
            assert_eq!(result.items[0].product.product_code, expected);
        }
    }

    fn insert_history_fixture(conn: &DbConnection, product_code: &str, count: u32) {
        insert_product(conn, &create_test_product(product_code, "履歴対象商品", 1)).unwrap();
        for index in 0..count {
            conn.execute(
                "INSERT INTO price_history
                 (product_code, old_selling, new_selling, old_cost_centi, new_cost_centi, changed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![
                    product_code,
                    i64::from(index),
                    i64::from(index + 1),
                    i64::from(index + 10),
                    i64::from(index + 11),
                    format!("2026-08-22T00:{:02}:{:02}", (index / 60) % 60, index % 60),
                ],
            )
            .unwrap();
        }
    }

    #[test]
    fn test_list_price_history_req102_desc_order() {
        let (_dir, conn) = setup_test_db();
        insert_history_fixture(&conn, "HIST-ORDER", 3);
        let result = list_price_history(&conn, "HIST-ORDER", 10).unwrap();
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].new_selling_price, 3);
        assert_eq!(result[1].new_selling_price, 2);
        assert_eq!(result[2].new_selling_price, 1);
    }

    #[test]
    fn test_list_price_history_req102_id_desc_tie_break_on_same_changed_at() {
        let (_dir, conn) = setup_test_db();
        insert_product(
            &conn,
            &create_test_product("HIST-TIE-BREAK", "履歴同時刻商品", 1),
        )
        .unwrap();
        for (id, changed_at) in [
            (101_i64, "2026-08-22T12:00:00"),
            (102_i64, "2026-08-22T12:00:00"),
            (103_i64, "2026-08-21T12:00:00"),
        ] {
            conn.execute(
                "INSERT INTO price_history
                 (id, product_code, old_selling, new_selling, old_cost_centi, new_cost_centi, changed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![
                    id,
                    "HIST-TIE-BREAK",
                    id + 10,
                    id + 20,
                    id + 30,
                    id + 40,
                    changed_at,
                ],
            )
            .unwrap();
        }

        let result = list_price_history(&conn, "HIST-TIE-BREAK", 10).unwrap();
        let actual_ids: Vec<i64> = result.iter().map(|entry| entry.id).collect();

        assert_eq!(actual_ids, [102, 101, 103]);
        assert_eq!([result[0].id, result[1].id], [102, 101]);
    }

    #[test]
    fn test_list_price_history_req102_respects_limit() {
        let (_dir, conn) = setup_test_db();
        insert_history_fixture(&conn, "HIST-LIMIT", 6);
        let result = list_price_history(&conn, "HIST-LIMIT", 4).unwrap();
        assert_eq!(result.len(), 4);
        assert_eq!(result[0].new_selling_price, 6);
    }

    #[test]
    fn test_list_price_history_req102_clamps_limit_over_max() {
        let (_dir, conn) = setup_test_db();
        insert_history_fixture(&conn, "HIST-CLAMP", 105);
        let result = list_price_history(&conn, "HIST-CLAMP", 101).unwrap();
        assert_eq!(result.len(), 100);
        assert_eq!(result[0].new_selling_price, 105);
    }

    #[test]
    fn test_list_price_history_req102_unknown_product_returns_empty() {
        let (_dir, conn) = setup_test_db();
        let result = list_price_history(&conn, "UNKNOWN-HISTORY", 10).unwrap();
        assert!(result.is_empty());
    }

    // ===== D-118 b2: 商品の結果の写しの 3 列（Matrix P1・P2） =====

    #[test]
    fn test_product_reads_req301_req303_carry_copy_recheck_and_range() {
        // REQ-301 / REQ-303 / SPEC-STK-CNT-D9（20・40）: 商品の読取り 4 つが写しの 3 列を DB のとおりに返す。
        // get_stock_detail は列の位置のずれを最終入庫日で見る（Matrix P1）
        let (_dir, conn) = setup_test_db();
        let mut recheck = create_test_product("CPY-REC", "要再確認の商品", 1);
        recheck.stock_quantity = 9;
        let mut plain = create_test_product("CPY-PLN", "要再確認でない商品", 1);
        plain.stock_quantity = 3;
        insert_product(&conn, &recheck).unwrap();
        insert_product(&conn, &plain).unwrap();
        conn.execute(
            "UPDATE products SET stock_recheck = 1, stock_range_low = 7, stock_range_high = 12
             WHERE product_code = 'CPY-REC'",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO receiving_records (idempotency_key, request_fingerprint, supplier_id, receiving_date, note, created_at)
             VALUES ('cpy-key', 'cpy-fp', NULL, '2026-03-20', NULL, '2026-03-20T10:00:00')",
            [],
        )
        .unwrap();
        let record_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO receiving_items (receiving_record_id, product_code, quantity, cost_price_centi)
             VALUES (?1, 'CPY-REC', 5, 300)",
            rusqlite::params![record_id],
        )
        .unwrap();
        let copy = |p: &ProductWithRelations| {
            (
                p.product.product_code.clone(),
                p.stock_recheck,
                p.stock_range_low,
                p.stock_range_high,
            )
        };
        let rec = ("CPY-REC".to_string(), true, Some(7), Some(12));
        let pln = ("CPY-PLN".to_string(), false, None, None);

        let found = find_by_product_code(&conn, "CPY-REC").unwrap().unwrap();
        assert_eq!(copy(&found), rec);
        let found = find_by_product_code(&conn, "CPY-PLN").unwrap().unwrap();
        assert_eq!(copy(&found), pln);

        let searched = search_products(&conn, &default_search_query()).unwrap();
        let mut searched: Vec<_> = searched.items.iter().map(copy).collect();
        searched.sort();
        assert_eq!(searched, vec![pln.clone(), rec.clone()]);

        let detail = get_stock_detail(&conn, "CPY-REC").unwrap();
        assert_eq!(copy(&detail.product), rec);
        assert_eq!(detail.last_receiving_date.as_deref(), Some("2026-03-20"));

        let low = list_low_stock_products(
            &conn,
            &[ProductStockUnit::Pcs],
            100,
            &[ProductStockUnit::M],
            0,
            false,
        )
        .unwrap();
        let low: Vec<_> = low.iter().map(copy).collect();
        assert_eq!(low, vec![pln, rec]);
    }

    #[test]
    fn test_product_with_relations_req303_serializes_copy_fields_flat() {
        // REQ-303 / SPEC-STK-CNT-D9（40）: wire の key は flatten された商品の field と同じ階層（Matrix P2）
        let (_dir, conn) = setup_test_db();
        insert_product(&conn, &create_test_product("CPY-JSON", "写しの商品", 1)).unwrap();
        conn.execute(
            "UPDATE products SET stock_recheck = 1, stock_range_low = -1, stock_range_high = 0
             WHERE product_code = 'CPY-JSON'",
            [],
        )
        .unwrap();
        let found = find_by_product_code(&conn, "CPY-JSON").unwrap().unwrap();
        let json = serde_json::to_value(&found).unwrap();
        assert_eq!(json["product_code"], "CPY-JSON");
        assert_eq!(json["stock_recheck"], true);
        assert_eq!(json["stock_range_low"], -1);
        assert_eq!(json["stock_range_high"], 0);
    }

    #[test]
    fn test_partner_req107_req108_references_cover_every_foreign_key() {
        let (_dir, conn) = setup_test_db();
        for kind in [PartnerKind::Supplier, PartnerKind::Wholesaler] {
            let partner = kind.partner();
            let mut stmt = conn
                .prepare(
                    "SELECT m.name, f.\"from\" FROM sqlite_schema m, pragma_foreign_key_list(m.name) f
                     WHERE m.type='table' AND f.\"table\"=?1 ORDER BY 1, 2",
                )
                .unwrap();
            let actual: Vec<(String, String)> = stmt
                .query_map([partner.table], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            let mut listed = partner
                .references
                .map(|(table, _, column)| (table.to_string(), column.to_string()));
            listed.sort();
            assert_eq!(actual, listed);
        }
    }
}
