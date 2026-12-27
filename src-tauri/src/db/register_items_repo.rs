//! レジの商品との照合の 2 つの表の読み書き（docs/db-design/register-tables.md の 32・33、37）
//!
//! 違いの判断をしない。JSON の中身を読むのは、番号と会計を探す 2 つだけ。transaction は BIZ が持つ。

use super::{DbConnection, DbError};
use rusqlite::params;
use std::collections::HashMap;

/// 商品をどこまで読んだかの印を置く `app_settings` の key。設定の更新からは書けない
pub(crate) const ITEMS_READ_KEY: &str = "register_items_read";

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ItemRow {
    pub external_id: String,
    pub product_code: Option<String>,
    pub mark: Option<String>,
    pub seen: String,
    pub base: String,
    pub candidates: String,
    pub register_only: bool,
    pub gone: bool,
    pub remake: bool,
}

/// 全部か、番号の 1 件
pub(crate) fn list_items(
    conn: &DbConnection,
    external_id: Option<&str>,
) -> Result<Vec<ItemRow>, DbError> {
    let filter = match external_id {
        Some(_) => "external_id = ?1",
        None => "?1 IS NULL",
    };
    let mut statement = conn.prepare_cached(&format!(
        "SELECT external_id, product_code, mark, seen, base, candidates, register_only, gone, remake
         FROM register_items WHERE {filter}"
    ))?;
    let rows = statement.query_map([external_id], |row| {
        Ok(ItemRow {
            external_id: row.get(0)?,
            product_code: row.get(1)?,
            mark: row.get(2)?,
            seen: row.get(3)?,
            base: row.get(4)?,
            candidates: row.get(5)?,
            register_only: row.get(6)?,
            gone: row.get(7)?,
            remake: row.get(8)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// レジの番号 → `product_code`。消えた品も入れる
pub(crate) fn list_links(conn: &DbConnection) -> Result<HashMap<String, String>, DbError> {
    let mut statement = conn.prepare_cached(
        "SELECT external_id, product_code FROM register_items WHERE product_code IS NOT NULL",
    )?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// 前に読んだレジの商品が、この番号を SKU か JAN に持つか（30 §4.3）。結んだ品・レジだけの品・消えた品も見る。
/// ponytail: 全部の行の JSON を読む（合成の 4,000 行で 1 回 3 ms ほど）。登録が遅いと分かったら番号の列と索引を足す
pub(crate) fn is_number_seen(conn: &DbConnection, number: &str) -> Result<bool, DbError> {
    Ok(conn.query_row(
        "SELECT EXISTS(
             SELECT 1 FROM register_items
             WHERE ?1 IN (json_extract(seen, '$.sku'), json_extract(seen, '$.jan')))",
        [number],
        |row| row.get(0),
    )?)
}

pub(crate) fn save_item(conn: &DbConnection, row: &ItemRow) -> Result<(), DbError> {
    conn.prepare_cached(
        "INSERT INTO register_items (external_id, product_code, mark, seen, base, candidates,
             register_only, gone, remake)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(external_id) DO UPDATE SET
             product_code = excluded.product_code, mark = excluded.mark, seen = excluded.seen,
             base = excluded.base, candidates = excluded.candidates,
             register_only = excluded.register_only, gone = excluded.gone,
             remake = excluded.remake",
    )?
    .execute(params![
        row.external_id,
        row.product_code,
        row.mark,
        row.seen,
        row.base,
        row.candidates,
        row.register_only,
        row.gone,
        row.remake,
    ])?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SendRow {
    pub product_code: String,
    pub send_key: String,
    pub external_id: Option<String>,
    pub expected: Option<String>,
    pub body: String,
    pub sent_at: String,
    pub tries: i64,
    pub tried_order: i64,
    pub stopped: Option<String>,
}

pub(crate) fn list_sends(conn: &DbConnection) -> Result<Vec<SendRow>, DbError> {
    let mut statement = conn.prepare_cached(
        "SELECT product_code, send_key, external_id, expected, body, sent_at, tries, tried_order,
             stopped
         FROM register_sends ORDER BY tried_order",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(SendRow {
            product_code: row.get(0)?,
            send_key: row.get(1)?,
            external_id: row.get(2)?,
            expected: row.get(3)?,
            body: row.get(4)?,
            sent_at: row.get(5)?,
            tries: row.get(6)?,
            tried_order: row.get(7)?,
            stopped: row.get(8)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn save_send(conn: &DbConnection, row: &SendRow) -> Result<(), DbError> {
    conn.prepare_cached(
        "INSERT INTO register_sends (product_code, send_key, external_id, expected, body, sent_at,
             tries, tried_order, stopped)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(product_code) DO UPDATE SET
             send_key = excluded.send_key, external_id = excluded.external_id,
             expected = excluded.expected, body = excluded.body, sent_at = excluded.sent_at,
             tries = excluded.tries, tried_order = excluded.tried_order,
             stopped = excluded.stopped",
    )?
    .execute(params![
        row.product_code,
        row.send_key,
        row.external_id,
        row.expected,
        row.body,
        row.sent_at,
        row.tries,
        row.tried_order,
        row.stopped,
    ])?;
    Ok(())
}

pub(crate) fn delete_send(conn: &DbConnection, product_code: &str) -> Result<(), DbError> {
    conn.prepare_cached("DELETE FROM register_sends WHERE product_code = ?1")?
        .execute([product_code])?;
    Ok(())
}

/// 控えを戻した後の形にする（37 の D8）
pub(crate) fn forget(conn: &DbConnection) -> Result<(), DbError> {
    conn.execute("UPDATE register_items SET base = '{}', remake = 0", [])?;
    conn.execute(
        "DELETE FROM register_sends WHERE external_id IS NOT NULL AND stopped IS NULL",
        [],
    )?;
    conn.execute(
        "UPDATE register_sends SET stopped = 'unknown' WHERE stopped IS NULL",
        [],
    )?;
    conn.execute("DELETE FROM app_settings WHERE key = ?1", [ITEMS_READ_KEY])?;
    Ok(())
}

/// レジの番号を持つ会計が在るか。
/// ponytail: 会計の本文を全部読む。外す操作はまれなので、遅いと分かったら番号の列と索引を足す
pub(crate) fn is_item_sold(conn: &DbConnection, external_id: &str) -> Result<bool, DbError> {
    Ok(conn.query_row(
        "SELECT EXISTS(
             SELECT 1 FROM register_documents, json_each(body, '$.sale.lines') AS line
             WHERE kind = 'sale' AND json_extract(line.value, '$.item_id') = ?1)",
        [external_id],
        |row| row.get(0),
    )?)
}
