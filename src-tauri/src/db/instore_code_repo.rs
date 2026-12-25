//! 店内コードの次の番号と、登録の再送表（master §1、D-214）
//!
//! 番号の形と重なりの判定は BIZ（30 §4.3）。ここは表の読み書きだけを持つ。

use rusqlite::{params, OptionalExtension};

use super::{DbConnection, DbError};

/// 通し番号の上限（8 桁。次の値がこれを超えたら使い切り。30 §4.3）
pub(crate) const MAX_SERIAL: i64 = 99_999_999;
/// 復元のたびに飛ばす幅（控えの後に出した番号を使い直さない。71 §71.7、TD-1173）
const RESTORE_SKIP: i64 = 1_000;

/// 復元で欠落と分かった品の一覧（JSON 配列。71 §71.7、43 §43.9）
pub(crate) const RESTORE_MISSING_PRODUCTS_KEY: &str = "restore_missing_products";

/// 1 行を書く書込みを流し、書けた行が 1 行であることを確かめる（30 §4.3）。trigger の RAISE(IGNORE) などで
/// error なしに 0 行で終わっても、書けたことにしない（呼出し側の TX ごと戻す）。0 行でも正しい書込みと、
/// 複数の行を書く書込みは通さない
pub(super) fn write_one_row(
    conn: &DbConnection,
    what: &str,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<(), DbError> {
    let written = conn.execute(sql, params)?;
    if written != 1 {
        return Err(DbError::QueryFailed(format!(
            "{what}を書けませんでした（書いた行: {written}）"
        )));
    }
    Ok(())
}

/// 次に出す通し番号（使い切りは `MAX_SERIAL + 1`）
pub(crate) fn next_serial(conn: &DbConnection) -> Result<i64, DbError> {
    Ok(conn.query_row(
        "SELECT next_no FROM instore_code_sequence WHERE id = 1",
        [],
        |row| row.get(0),
    )?)
}

fn set_next_serial(conn: &DbConnection, next: i64) -> Result<(), DbError> {
    write_one_row(
        conn,
        "次の店内コード",
        "UPDATE instore_code_sequence SET next_no = ?1 WHERE id = 1",
        [next],
    )
}

/// 通し番号を 1 つ取り、次へ進める。使い切りは None（何も書かない）
pub(crate) fn take_serial(conn: &DbConnection) -> Result<Option<i64>, DbError> {
    let serial = next_serial(conn)?;
    if serial > MAX_SERIAL {
        return Ok(None);
    }
    set_next_serial(conn, serial + 1)?;
    Ok(Some(serial))
}

/// 店内コードの形（頭 24 の 13 桁）なら、その通し番号
pub(crate) fn serial_of(code: &str) -> Option<i64> {
    if code.len() != 13 || !code.starts_with("24") {
        return None;
    }
    code.get(4..12)?.parse().ok()
}

/// 復元した DB の次の番号を、控え・復元の前の DB・読めた商品と消えた商品の店内コード（`codes`）の
/// 一番大きいほうから、決まった幅だけ進める。`current` は読めなければ None
pub(crate) fn skip_after_restore<'a>(
    conn: &DbConnection,
    current: Option<i64>,
    codes: impl Iterator<Item = &'a str>,
) -> Result<(), DbError> {
    let known = codes
        .filter_map(serial_of)
        .map(|serial| serial + 1)
        .chain(current)
        .fold(next_serial(conn)?, i64::max);
    set_next_serial(conn, known.saturating_add(RESTORE_SKIP).min(MAX_SERIAL + 1))
}

/// 復元で消えた商品の一覧から、キーで前の店内コードを引く。一覧に無ければ None、番号の無い商品は Some(None)
pub(crate) fn find_missing_product(
    conn: &DbConnection,
    product_code: &str,
) -> Result<Option<Option<String>>, DbError> {
    Ok(conn
        .query_row(
            "SELECT json_extract(row.value, '$.instore_code')
             FROM app_settings, json_each(app_settings.value) AS row
             WHERE app_settings.key = ?1 AND json_extract(row.value, '$.product_code') = ?2",
            params![RESTORE_MISSING_PRODUCTS_KEY, product_code],
            |row| row.get(0),
        )
        .optional()?)
}

/// 登録の再送表を鍵で引く（fingerprint と保存した結果の JSON。30 §4.2 手順 2）
pub(crate) fn find_create_request(
    conn: &DbConnection,
    idempotency_key: &str,
) -> Result<Option<(String, String)>, DbError> {
    Ok(conn
        .query_row(
            "SELECT request_fingerprint, result_json FROM product_create_requests
             WHERE idempotency_key = ?1",
            params![idempotency_key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

pub(crate) const BATCH_FINGERPRINT_PREFIX: &str = "batch-v1:";

/// 登録の再送表へ結果を保存する（商品の登録と同じ TX。30 §4.2 手順 8）
pub(crate) fn insert_create_request(
    conn: &DbConnection,
    idempotency_key: &str,
    request_fingerprint: &str,
    result_json: &str,
) -> Result<(), DbError> {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let unconfirmed = request_fingerprint
        .starts_with(BATCH_FINGERPRINT_PREFIX)
        .then_some(1);
    write_one_row(
        conn,
        "登録の再送表の行",
        "INSERT INTO product_create_requests
            (idempotency_key, request_fingerprint, result_json, created_at, batch_unconfirmed)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            idempotency_key,
            request_fingerprint,
            result_json,
            now,
            unconfirmed
        ],
    )
}

pub(crate) fn find_unconfirmed_batch(
    conn: &DbConnection,
) -> Result<Option<(String, String, String)>, DbError> {
    Ok(conn
        .query_row(
            "SELECT idempotency_key, created_at, result_json FROM product_create_requests
             WHERE batch_unconfirmed = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?)
}

/// 確認済みの同じ表への再送も一致とし、単品や別の表には触れない。
pub(crate) fn acknowledge_batch(conn: &DbConnection, key: &str) -> Result<bool, DbError> {
    Ok(conn.execute(
        "UPDATE product_create_requests SET batch_unconfirmed = NULL
         WHERE idempotency_key = ?1 AND request_fingerprint GLOB ?2",
        params![key, format!("{BATCH_FINGERPRINT_PREFIX}*")],
    )? == 1)
}
