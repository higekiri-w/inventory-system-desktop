//! 店内コードの採番表・予約・登録の再送表（master §1「店内コードの予約」、D-188）
//!
//! 採番の規則と衝突の判定は BIZ（30 §4.2–4.3）。ここは表の読み書きだけを持つ。

use rusqlite::{params, OptionalExtension};

use super::{DbConnection, DbError};

/// 仲間番号・枝番の上限（次の値がこれを超えたら使い切り。30 §4.3）
pub(crate) const MAX_GROUP_NO: i64 = 99_999;
pub(crate) const MAX_BRANCH_NO: i64 = 999;

/// 予約の 1 行（組・発行先の不変キー・発行済み 13 桁）
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reservation {
    pub group_no: i64,
    pub branch_no: i64,
    pub product_code: String,
    pub instore_code: String,
}

const RESERVATION_COLUMNS: &str = "group_no, branch_no, product_code, instore_code";

fn row_to_reservation(row: &rusqlite::Row<'_>) -> rusqlite::Result<Reservation> {
    Ok(Reservation {
        group_no: row.get(0)?,
        branch_no: row.get(1)?,
        product_code: row.get(2)?,
        instore_code: row.get(3)?,
    })
}

/// 店全体の次の仲間番号（使い切りは `MAX_GROUP_NO + 1`）
pub(crate) fn next_group_no(conn: &DbConnection) -> Result<i64, DbError> {
    Ok(conn.query_row(
        "SELECT next_group_no FROM instore_code_sequence WHERE id = 1",
        [],
        |row| row.get(0),
    )?)
}

/// 新しい仲間を 1 つ取り、店全体の次の仲間番号を進める。使い切りは None（何も書かない）
pub(crate) fn take_new_group(conn: &DbConnection) -> Result<Option<i64>, DbError> {
    let group_no = next_group_no(conn)?;
    if group_no > MAX_GROUP_NO {
        return Ok(None);
    }
    conn.execute(
        "INSERT INTO instore_code_groups (group_no, next_branch_no) VALUES (?1, 1)",
        params![group_no],
    )?;
    conn.execute(
        "UPDATE instore_code_sequence SET next_group_no = ?1 WHERE id = 1",
        params![group_no + 1],
    )?;
    Ok(Some(group_no))
}

/// 仲間の次の枝番を 1 つ取り、次の枝番を進める。使い切りは None（何も書かない）
pub(crate) fn take_branch(conn: &DbConnection, group_no: i64) -> Result<Option<i64>, DbError> {
    let branch_no: i64 = conn.query_row(
        "SELECT next_branch_no FROM instore_code_groups WHERE group_no = ?1",
        params![group_no],
        |row| row.get(0),
    )?;
    if branch_no > MAX_BRANCH_NO {
        return Ok(None);
    }
    conn.execute(
        "UPDATE instore_code_groups SET next_branch_no = ?1 WHERE group_no = ?2",
        params![branch_no + 1, group_no],
    )?;
    Ok(Some(branch_no))
}

/// 持ち込まれた（仲間、枝番）を受け入れ、店の次の仲間番号とその仲間の次の枝番を受入済みの最大値より先に保つ
/// （30 §4.9 手順 2。下げない）
pub(crate) fn accept_assignment(
    conn: &DbConnection,
    group_no: i64,
    branch_no: i64,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT OR IGNORE INTO instore_code_groups (group_no, next_branch_no) VALUES (?1, 1)",
        params![group_no],
    )?;
    conn.execute(
        "UPDATE instore_code_groups SET next_branch_no = MAX(next_branch_no, ?2) WHERE group_no = ?1",
        params![group_no, branch_no + 1],
    )?;
    conn.execute(
        "UPDATE instore_code_sequence SET next_group_no = MAX(next_group_no, ?1) WHERE id = 1",
        params![group_no + 1],
    )?;
    Ok(())
}

/// （仲間、枝番）の組を持つ予約（組は部門をまたいで一意。30 §4.3）
pub(crate) fn find_reservation_by_pair(
    conn: &DbConnection,
    group_no: i64,
    branch_no: i64,
) -> Result<Option<Reservation>, DbError> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {RESERVATION_COLUMNS} FROM instore_code_reservations
                 WHERE group_no = ?1 AND branch_no = ?2"
            ),
            params![group_no, branch_no],
            row_to_reservation,
        )
        .optional()?)
}

/// 同じ元JAN を今持つ商品に割り当てた予約のうち、最小の仲間番号（30 §4.3「訂正先の現在の行に割り当てた最小の仲間番号」）
pub(crate) fn min_group_of_jan(
    conn: &DbConnection,
    jan_code: &str,
) -> Result<Option<i64>, DbError> {
    Ok(conn.query_row(
        "SELECT MIN(r.group_no) FROM instore_code_reservations r
         JOIN products p ON p.product_code = r.product_code AND p.instore_code = r.instore_code
         WHERE p.jan_code = ?1",
        params![jan_code],
        |row| row.get(0),
    )?)
}

/// 予約を 1 行足す（CSV 準備の予約は内容 hash と元行に結ぶ。フォームの発番は両方 None）
pub(crate) fn insert_reservation(
    conn: &DbConnection,
    reservation: &Reservation,
    csv_source: Option<(&str, i64)>,
) -> Result<(), DbError> {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    conn.execute(
        "INSERT INTO instore_code_reservations
            (group_no, branch_no, product_code, instore_code, csv_content_hash, csv_line_no, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            reservation.group_no,
            reservation.branch_no,
            reservation.product_code,
            reservation.instore_code,
            csv_source.map(|(hash, _)| hash),
            csv_source.map(|(_, line)| line),
            now
        ],
    )?;
    Ok(())
}

pub(crate) fn find_reservation_by_instore_code(
    conn: &DbConnection,
    instore_code: &str,
) -> Result<Option<Reservation>, DbError> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {RESERVATION_COLUMNS} FROM instore_code_reservations WHERE instore_code = ?1"
            ),
            params![instore_code],
            row_to_reservation,
        )
        .optional()?)
}

pub(crate) fn find_reservation_by_product_code(
    conn: &DbConnection,
    product_code: &str,
) -> Result<Option<Reservation>, DbError> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {RESERVATION_COLUMNS} FROM instore_code_reservations WHERE product_code = ?1"
            ),
            params![product_code],
            row_to_reservation,
        )
        .optional()?)
}

/// 同じ内容 hash の CSV 準備が確定した予約（元行の昇順。再準備で同じ予約を返すため。30 §4.8）
pub(crate) fn list_reservations_by_csv_hash(
    conn: &DbConnection,
    content_hash: &str,
) -> Result<Vec<(i64, Reservation)>, DbError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {RESERVATION_COLUMNS}, csv_line_no FROM instore_code_reservations
         WHERE csv_content_hash = ?1 ORDER BY csv_line_no"
    ))?;
    let rows = stmt
        .query_map(params![content_hash], |row| {
            Ok((row.get(4)?, row_to_reservation(row)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// 13 桁の番号を今持っている相手（30 §4.3 の衝突検査の対象。欄の名と相手の不変キー）
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NumberHolder {
    /// 商品の元JAN
    Jan { product_code: String },
    /// 商品の不変キー
    ProductCode { product_code: String },
    /// 商品の店内コード、または予約（廃番・事前予約を含む）の発行済み番号
    InstoreCode { product_code: String },
    /// レジの PLU の枠（アプリの外で登録された番号を含む）
    PluSlot { memory_no: i64 },
}

/// `number` を持つ相手を全部返す（元JAN・不変キー・店内コード・予約・PLU の枠の順。30 §4.3）
pub(crate) fn find_number_holders(
    conn: &DbConnection,
    number: &str,
) -> Result<Vec<NumberHolder>, DbError> {
    let mut holders = Vec::new();
    let mut codes = |sql: &str, wrap: fn(String) -> NumberHolder| -> Result<(), DbError> {
        let mut stmt = conn.prepare(sql)?;
        for code in stmt.query_map(params![number], |row| row.get::<_, String>(0))? {
            let holder = wrap(code?);
            if !holders.contains(&holder) {
                holders.push(holder);
            }
        }
        Ok(())
    };
    codes(
        "SELECT product_code FROM products WHERE jan_code = ?1 ORDER BY product_code",
        |product_code| NumberHolder::Jan { product_code },
    )?;
    codes(
        "SELECT product_code FROM products WHERE product_code = ?1",
        |product_code| NumberHolder::ProductCode { product_code },
    )?;
    codes(
        "SELECT product_code FROM products WHERE instore_code = ?1
         UNION SELECT product_code FROM instore_code_reservations WHERE instore_code = ?1",
        |product_code| NumberHolder::InstoreCode { product_code },
    )?;
    let mut stmt = conn
        .prepare("SELECT memory_no FROM plu_slots WHERE scanning_code = ?1 ORDER BY memory_no")?;
    for memory_no in stmt.query_map(params![number], |row| row.get(0))? {
        holders.push(NumberHolder::PluSlot {
            memory_no: memory_no?,
        });
    }
    Ok(holders)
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

/// 登録の再送表へ結果を保存する（商品の登録と同じ TX。30 §4.2 手順 8）
pub(crate) fn insert_create_request(
    conn: &DbConnection,
    idempotency_key: &str,
    request_fingerprint: &str,
    result_json: &str,
) -> Result<(), DbError> {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    conn.execute(
        "INSERT INTO product_create_requests
            (idempotency_key, request_fingerprint, result_json, created_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![idempotency_key, request_fingerprint, result_json, now],
    )?;
    Ok(())
}
