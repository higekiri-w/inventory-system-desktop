//! レジの会計の 6 つの表の読み書き（docs/db-design/register-tables.md、34）
//!
//! 符号・日・品の判断をしない。transaction は BIZ の `register_sales` が持つ。

use super::{DbConnection, DbError};
use chrono::NaiveDate;
use rusqlite::{params, OptionalExtension, Params, Row};

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn list<T>(
    conn: &DbConnection,
    sql: &str,
    params: impl Params,
    map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>, DbError> {
    let mut statement = conn.prepare_cached(sql)?;
    let rows = statement.query_map(params, map)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn find<T>(
    conn: &DbConnection,
    sql: &str,
    params: impl Params,
    map: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Option<T>, DbError> {
    Ok(conn
        .prepare_cached(sql)?
        .query_row(params, map)
        .optional()?)
}

fn insert(conn: &DbConnection, sql: &str, params: impl Params) -> Result<i64, DbError> {
    Ok(conn.prepare_cached(sql)?.insert(params)?)
}

fn day(column: usize, text: String) -> rusqlite::Result<NaiveDate> {
    text.parse().map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    })
}

/// 最後に読み終えた読取りの印と、読めなかった期間を置く `app_settings` の key。設定の更新からは書けない
pub(crate) const LAST_READ_KEY: &str = "register_last_read";

// ---- レジから読んだ記録

pub(crate) struct DocumentRow {
    pub kind: String,
    pub external_id: String,
    pub sale_id: Option<String>,
    pub version: Option<i64>,
    pub updated_at: String,
    /// JSON（`DocumentBody`）
    pub body: String,
}

const DOCUMENT: &str =
    "SELECT kind, external_id, sale_id, version, updated_at, body FROM register_documents";

fn document_row(row: &Row<'_>) -> rusqlite::Result<DocumentRow> {
    Ok(DocumentRow {
        kind: row.get(0)?,
        external_id: row.get(1)?,
        sale_id: row.get(2)?,
        version: row.get(3)?,
        updated_at: row.get(4)?,
        body: row.get(5)?,
    })
}

pub(crate) fn find_document(
    conn: &DbConnection,
    kind: &str,
    external_id: &str,
) -> Result<Option<DocumentRow>, DbError> {
    find(
        conn,
        &format!("{DOCUMENT} WHERE kind = ?1 AND external_id = ?2"),
        [kind, external_id],
        document_row,
    )
}

/// 番号の順
pub(crate) fn list_payment_documents(
    conn: &DbConnection,
    sale_id: &str,
) -> Result<Vec<DocumentRow>, DbError> {
    list(
        conn,
        &format!("{DOCUMENT} WHERE sale_id = ?1 AND kind = 'payment' ORDER BY external_id"),
        [sale_id],
        document_row,
    )
}

pub(crate) fn save_document(conn: &DbConnection, row: &DocumentRow) -> Result<(), DbError> {
    conn.prepare_cached(
        "INSERT INTO register_documents (kind, external_id, sale_id, version, updated_at, body)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(kind, external_id) DO UPDATE SET
             sale_id = excluded.sale_id, version = excluded.version,
             updated_at = excluded.updated_at, body = excluded.body",
    )?
    .execute(params![
        row.kind,
        row.external_id,
        row.sale_id,
        row.version,
        row.updated_at,
        row.body,
    ])?;
    Ok(())
}

// ---- 求めた結果の写し

pub(crate) struct SaleRow {
    pub sale_id: String,
    pub completed_on: NaiveDate,
    pub day_tentative: bool,
    pub device_on: Option<NaiveDate>,
    pub late_entry: bool,
}

/// 会計と、初めて完了で保存した順の番号
pub(crate) fn find_sale(
    conn: &DbConnection,
    sale_id: &str,
) -> Result<Option<(i64, SaleRow)>, DbError> {
    find(
        conn,
        "SELECT no, sale_id, completed_on, day_tentative, device_on, late_entry
         FROM sales WHERE sale_id = ?1",
        [sale_id],
        |row| {
            Ok((
                row.get(0)?,
                SaleRow {
                    sale_id: row.get(1)?,
                    completed_on: day(2, row.get(2)?)?,
                    day_tentative: row.get(3)?,
                    device_on: row
                        .get::<_, Option<String>>(4)?
                        .map(|text| day(4, text))
                        .transpose()?,
                    late_entry: row.get(5)?,
                },
            ))
        },
    )
}

/// 番号は初めて入れるときに付き、書き直しでは変わらない
pub(crate) fn save_sale(conn: &DbConnection, row: &SaleRow) -> Result<(), DbError> {
    conn.prepare_cached(
        "INSERT INTO sales (sale_id, completed_on, day_tentative, device_on, late_entry)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(sale_id) DO UPDATE SET
             completed_on = excluded.completed_on, day_tentative = excluded.day_tentative,
             device_on = excluded.device_on, late_entry = excluded.late_entry",
    )?
    .execute(params![
        row.sale_id,
        row.completed_on.to_string(),
        row.day_tentative,
        row.device_on.map(|day| day.to_string()),
        row.late_entry,
    ])?;
    Ok(())
}

pub(crate) struct LineRow {
    pub sale_id: String,
    pub line_id: String,
    pub returned: bool,
    pub original_sale_id: Option<String>,
    pub original_line_id: Option<String>,
    pub amount_yen: i64,
    pub discount_yen: i64,
    pub product_code: Option<String>,
    /// `product_code` に決まったときの部門
    pub department_id: Option<i64>,
    pub stock_quantity: Option<i64>,
    pub outcome: String,
    pub ask_reason: Option<String>,
}

const LINE: &str = "SELECT sale_id, line_id, direction = 'returned', original_sale_id,
    original_line_id, amount_yen, discount_yen, product_code, department_id, stock_quantity,
    outcome, ask_reason FROM sale_lines";

fn line_row(row: &Row<'_>) -> rusqlite::Result<LineRow> {
    Ok(LineRow {
        sale_id: row.get(0)?,
        line_id: row.get(1)?,
        returned: row.get(2)?,
        original_sale_id: row.get(3)?,
        original_line_id: row.get(4)?,
        amount_yen: row.get(5)?,
        discount_yen: row.get(6)?,
        product_code: row.get(7)?,
        department_id: row.get(8)?,
        stock_quantity: row.get(9)?,
        outcome: row.get(10)?,
        ask_reason: row.get(11)?,
    })
}

pub(crate) fn find_line(
    conn: &DbConnection,
    sale_id: &str,
    line_id: &str,
) -> Result<Option<LineRow>, DbError> {
    find(
        conn,
        &format!("{LINE} WHERE sale_id = ?1 AND line_id = ?2"),
        [sale_id, line_id],
        line_row,
    )
}

/// 行の番号の順
pub(crate) fn list_lines(conn: &DbConnection, sale_id: &str) -> Result<Vec<LineRow>, DbError> {
    list(
        conn,
        &format!("{LINE} WHERE sale_id = ?1 ORDER BY line_id"),
        [sale_id],
        line_row,
    )
}

/// まだ決まらない行。会計と行の番号の順
pub(crate) fn list_ask_lines(conn: &DbConnection) -> Result<Vec<LineRow>, DbError> {
    list(
        conn,
        &format!("{LINE} WHERE outcome = 'ask' ORDER BY sale_id, line_id"),
        [],
        line_row,
    )
}

/// 元の会計が `sale_id` で、元の行の番号がある、戻った行を持つ会計
pub(crate) fn list_returning_sales(
    conn: &DbConnection,
    sale_id: &str,
) -> Result<Vec<String>, DbError> {
    list(
        conn,
        "SELECT DISTINCT sale_id FROM sale_lines
         WHERE original_sale_id = ?1 AND original_line_id IS NOT NULL",
        [sale_id],
        |row| row.get(0),
    )
}

pub(crate) fn insert_line(conn: &DbConnection, row: &LineRow) -> Result<(), DbError> {
    conn.prepare_cached(
        "INSERT INTO sale_lines (sale_id, line_id, direction, original_sale_id, original_line_id,
             amount_yen, discount_yen, product_code, department_id, stock_quantity, outcome,
             ask_reason)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
    )?
    .execute(params![
        row.sale_id,
        row.line_id,
        if row.returned {
            "returned"
        } else {
            "handed_over"
        },
        row.original_sale_id,
        row.original_line_id,
        row.amount_yen,
        row.discount_yen,
        row.product_code,
        row.department_id,
        row.stock_quantity,
        row.outcome,
        row.ask_reason,
    ])?;
    Ok(())
}

pub(crate) struct MoveRow {
    pub sale_id: String,
    pub line_id: String,
    pub product_code: String,
    pub delta: i64,
}

fn move_row(row: &Row<'_>) -> rusqlite::Result<MoveRow> {
    Ok(MoveRow {
        sale_id: row.get(0)?,
        line_id: row.get(1)?,
        product_code: row.get(2)?,
        delta: row.get(3)?,
    })
}

/// 全部か、1 つの品の動き。会計、行、何件目かの順
pub(crate) fn list_moves(
    conn: &DbConnection,
    product_code: Option<&str>,
) -> Result<Vec<MoveRow>, DbError> {
    let filter = match product_code {
        Some(_) => "product_code = ?1",
        None => "?1 IS NULL",
    };
    list(
        conn,
        &format!(
            "SELECT sale_id, line_id, product_code, delta FROM sale_moves
             WHERE {filter} ORDER BY sale_id, line_id, position"
        ),
        [product_code],
        move_row,
    )
}

/// 行の動きを、渡された順に 0 件目から書く
pub(crate) fn insert_moves(
    conn: &DbConnection,
    sale_id: &str,
    line_id: &str,
    moves: &[(String, i64)],
) -> Result<(), DbError> {
    let mut statement = conn.prepare_cached(
        "INSERT INTO sale_moves (sale_id, line_id, position, product_code, delta)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for (position, (product_code, delta)) in moves.iter().enumerate() {
        statement.execute(params![sale_id, line_id, position, product_code, delta])?;
    }
    Ok(())
}

pub(crate) struct PaymentRow {
    pub kind: String,
    pub external_id: String,
    pub sale_id: Option<String>,
    pub paid_on: NaiveDate,
    pub method: Option<String>,
    pub method_name: Option<String>,
    pub amount_yen: i64,
}

const PAYMENT: &str = "SELECT kind, external_id, sale_id, paid_on, method, method_name,
    amount_yen FROM sale_payments";

fn payment_row(row: &Row<'_>) -> rusqlite::Result<PaymentRow> {
    Ok(PaymentRow {
        kind: row.get(0)?,
        external_id: row.get(1)?,
        sale_id: row.get(2)?,
        paid_on: day(3, row.get(3)?)?,
        method: row.get(4)?,
        method_name: row.get(5)?,
        amount_yen: row.get(6)?,
    })
}

/// 入れる日、番号の順
pub(crate) fn list_payments(
    conn: &DbConnection,
    sale_id: &str,
) -> Result<Vec<PaymentRow>, DbError> {
    list(
        conn,
        &format!("{PAYMENT} WHERE sale_id = ?1 ORDER BY paid_on, external_id"),
        [sale_id],
        payment_row,
    )
}

/// 期間の受け払いのうち、完了した会計が無いもの。会計の番号が無い返金も含む
pub(crate) fn list_payments_without_sale(
    conn: &DbConnection,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<PaymentRow>, DbError> {
    list(
        conn,
        &format!(
            "{PAYMENT} WHERE paid_on BETWEEN ?1 AND ?2
             AND NOT EXISTS (SELECT 1 FROM sales WHERE sales.sale_id = sale_payments.sale_id)"
        ),
        [from.to_string(), to.to_string()],
        payment_row,
    )
}

pub(crate) fn insert_payment(conn: &DbConnection, row: &PaymentRow) -> Result<(), DbError> {
    conn.prepare_cached(
        "INSERT INTO sale_payments (kind, external_id, sale_id, paid_on, method, method_name,
             amount_yen) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?
    .execute(params![
        row.kind,
        row.external_id,
        row.sale_id,
        row.paid_on.to_string(),
        row.method,
        row.method_name,
        row.amount_yen,
    ])?;
    Ok(())
}

pub(crate) fn delete_payment(
    conn: &DbConnection,
    kind: &str,
    external_id: &str,
) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM sale_payments WHERE kind = ?1 AND external_id = ?2",
        [kind, external_id],
    )?;
    Ok(())
}

/// 会計の行と、まだ届いていない受取の写しを消す。支払いと返金は自分の番号で直すので残す
pub(crate) fn delete_copies(conn: &DbConnection, sale_id: &str) -> Result<(), DbError> {
    for sql in [
        "DELETE FROM sale_moves WHERE sale_id = ?1",
        "DELETE FROM sale_lines WHERE sale_id = ?1",
        "DELETE FROM sale_payments WHERE sale_id = ?1 AND kind = 'unlisted'",
    ] {
        conn.prepare_cached(sql)?.execute([sale_id])?;
    }
    Ok(())
}

/// 記録した日、端末の日、効いている日の答え、受け払いを入れる日のどれかが期間に入る会計
pub(crate) fn list_sales_touching(
    conn: &DbConnection,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<String>, DbError> {
    list(
        conn,
        "SELECT sale_id FROM sales WHERE completed_on BETWEEN ?1 AND ?2
         UNION SELECT sale_id FROM sales WHERE device_on BETWEEN ?1 AND ?2
         UNION SELECT sale_id FROM store_answers JOIN sales USING (sale_id)
             WHERE moved_on BETWEEN ?1 AND ?2 AND canceled_at IS NULL
         UNION SELECT sale_id FROM sale_payments JOIN sales USING (sale_id)
             WHERE paid_on BETWEEN ?1 AND ?2",
        [from.to_string(), to.to_string()],
        |row| row.get(0),
    )
}

// ---- 店の答え

pub(crate) fn insert_line_answer(
    conn: &DbConnection,
    sale_id: &str,
    line_id: &str,
    moves: &str,
) -> Result<i64, DbError> {
    insert(
        conn,
        "INSERT INTO store_answers (sale_id, line_id, moves, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![sale_id, line_id, moves, now()],
    )
}

pub(crate) fn insert_day_answer(
    conn: &DbConnection,
    sale_id: &str,
    moved_on: NaiveDate,
) -> Result<i64, DbError> {
    insert(
        conn,
        "INSERT INTO store_answers (sale_id, moved_on, created_at) VALUES (?1, ?2, ?3)",
        params![sale_id, moved_on.to_string(), now()],
    )
}

/// 効いている行への答え（一番後のもの）の JSON
pub(crate) fn find_line_answer(
    conn: &DbConnection,
    sale_id: &str,
    line_id: &str,
) -> Result<Option<String>, DbError> {
    find(
        conn,
        "SELECT moves FROM store_answers
         WHERE sale_id = ?1 AND line_id = ?2 AND canceled_at IS NULL ORDER BY id DESC LIMIT 1",
        [sale_id, line_id],
        |row| row.get(0),
    )
}

/// 効いている日の答え（一番後のもの）
pub(crate) fn find_day_answer(
    conn: &DbConnection,
    sale_id: &str,
) -> Result<Option<NaiveDate>, DbError> {
    find(
        conn,
        "SELECT moved_on FROM store_answers
         WHERE sale_id = ?1 AND line_id IS NULL AND canceled_at IS NULL ORDER BY id DESC LIMIT 1",
        [sale_id],
        |row| day(0, row.get(0)?),
    )
}

/// 効いている答えを取り消し、その（会計、行）を返す。効いている答えでなければ `None`
pub(crate) fn cancel_answer(
    conn: &DbConnection,
    id: i64,
) -> Result<Option<(String, Option<String>)>, DbError> {
    find(
        conn,
        "UPDATE store_answers SET canceled_at = ?1 WHERE id = ?2 AND canceled_at IS NULL
         RETURNING sale_id, line_id",
        params![now(), id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
}
