//! 店内コードの採番表・予約・登録の再送表（master §1「店内コードの予約」、D-188）
//!
//! 採番の規則と衝突の判定は BIZ（30 §4.2–4.3）。ここは表の読み書きだけを持つ。

use rusqlite::{params, OptionalExtension};

use super::{DbConnection, DbError};

/// 仲間番号・枝番の上限（次の値がこれを超えたら使い切り。30 §4.3）
pub(crate) const MAX_GROUP_NO: i64 = 99_999;
pub(crate) const MAX_BRANCH_NO: i64 = 999;

/// 発番待ちの印と基準回数の key（`app_settings`。71 §71.7 手順 6a の 5、33 §16.3）
pub(crate) const ISSUE_WAIT_KEY: &str = "instore_issue_wait";
pub(crate) const ISSUE_BASELINE_KEY: &str = "instore_issue_baseline";
/// 復元で欠落と分かった品の一覧（JSON 配列。71 §71.7 手順 6a の 6、68 §68.4）
pub(crate) const RESTORE_MISSING_PRODUCTS_KEY: &str = "restore_missing_products";
/// 復元が元JAN を空にした品の一覧（JSON 配列。71 §71.7 手順 6a の 6、68 §68.4）
pub(crate) const RESTORE_JAN_CLEARED_PRODUCTS_KEY: &str = "restore_jan_cleared_products";
/// 復元のたびに書く、戻した控えの作成日時（71 §71.7 手順 6a の 7、MNT-01-D15）。「控えより後の売上を取り込む」の印で、使う人が外すと空文字
pub(crate) const RESTORE_SALES_REIMPORT_SINCE_KEY: &str = "restore_sales_reimport_since";
/// PLU の書出し識別値（22 §30。復元で消す）
pub(crate) const PLU_EXPORT_ID_KEY: &str = "plu_export_id";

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

/// 1 行を書く書込みを流し、書けた行が 1 行であることを確かめる（30 §4.3）。trigger の RAISE(IGNORE) などで
/// error なしに 0 行で終わっても、書けたことにしない（呼出し側の TX ごと戻す）。0 行でも正しい書込みと、
/// 複数の行を書く書込みは通さない
fn write_one_row(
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
    write_one_row(
        conn,
        "仲間",
        "INSERT INTO instore_code_groups (group_no, next_branch_no) VALUES (?1, 1)",
        params![group_no],
    )?;
    write_one_row(
        conn,
        "次の仲間番号",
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
    write_one_row(
        conn,
        "次の枝番",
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
    // もうある仲間は 0 行で正しい。足せなかった仲間は、次の UPDATE が 1 行でないことで分かる
    conn.execute(
        "INSERT OR IGNORE INTO instore_code_groups (group_no, next_branch_no) VALUES (?1, 1)",
        params![group_no],
    )?;
    write_one_row(
        conn,
        "次の枝番",
        "UPDATE instore_code_groups SET next_branch_no = MAX(next_branch_no, ?2) WHERE group_no = ?1",
        params![group_no, branch_no + 1],
    )?;
    write_one_row(
        conn,
        "次の仲間番号",
        "UPDATE instore_code_sequence SET next_group_no = MAX(next_group_no, ?1) WHERE id = 1",
        params![group_no + 1],
    )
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

/// 予約を 1 行足す
pub(crate) fn insert_reservation(
    conn: &DbConnection,
    reservation: &Reservation,
) -> Result<(), DbError> {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    write_one_row(
        conn,
        "予約",
        "INSERT INTO instore_code_reservations
            (group_no, branch_no, product_code, instore_code, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            reservation.group_no,
            reservation.branch_no,
            reservation.product_code,
            reservation.instore_code,
            now
        ],
    )
}

/// 準備の対応を 1 行足す: この内容（内容 hash の全桁）の元行の準備が、この店内コードの予約を使った（30 §4.8）。
/// 同じ内容の同じ元行に 2 行目は書けない（主キー）
pub(crate) fn insert_csv_line(
    conn: &DbConnection,
    content_hash: &str,
    line_no: i64,
    instore_code: &str,
) -> Result<(), DbError> {
    write_one_row(
        conn,
        "準備の対応",
        "INSERT INTO instore_code_csv_lines (csv_content_hash, csv_line_no, instore_code)
         VALUES (?1, ?2, ?3)",
        params![content_hash, line_no, instore_code],
    )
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

/// 同じ内容 hash の CSV 準備が元行ごとに使った予約（元行の昇順。再準備で同じ予約を返すため。30 §4.8）
pub(crate) fn list_reservations_by_csv_hash(
    conn: &DbConnection,
    content_hash: &str,
) -> Result<Vec<(i64, Reservation)>, DbError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {RESERVATION_COLUMNS}, csv_line_no
         FROM instore_code_csv_lines JOIN instore_code_reservations USING (instore_code)
         WHERE csv_content_hash = ?1 ORDER BY csv_line_no"
    ))?;
    let rows = stmt
        .query_map(params![content_hash], |row| {
            Ok((row.get(4)?, row_to_reservation(row)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// 番号の使い方（30 §4.3）。品の使い方は発行先の不変キーを持つ
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum NumberUse {
    /// 品の不変キー（商品コード）
    Key(String),
    /// 品の元JAN
    Jan(String),
    /// 品の店内コード
    Instore(String),
    /// 品への予約（廃番・準備だけを含む）
    Reserved(String),
    /// レジの PLU の枠（記録と、観測したが記録に無い番号。memory No.）
    Slot(i64),
    /// 対象外の行の外部番号（CSV の準備と確定で照合する）
    External,
}

/// 許す組（30 §4.3）の判定の形（同じ番号の 2 つの使い方、その番号の書く前・書いた後の使い方の全部）。
/// 決まりは BIZ の `instore_code::allows_pair` だけが持ち、復元（MNT）には CMD が渡す（71 §71.7）
pub(crate) type NumberPairRule = fn(&NumberUse, &NumberUse, &[NumberUse], &[NumberUse]) -> bool;

/// 番号 → その番号の使い方の全部
pub(crate) type NumberUses = std::collections::HashMap<String, Vec<NumberUse>>;

/// 品の使い方を、発行先の不変キーから作る
type UseOf = fn(String) -> NumberUse;

/// 番号の占有の状態を、商品・予約・レジの枠・観測の記録から 1 回で読む（30 §4.3）。
/// 観測の記録を読めないときは `None`（占有を無いものとして通さない）
pub(crate) fn read_number_uses(conn: &DbConnection) -> Result<Option<NumberUses>, DbError> {
    let mut uses = NumberUses::new();
    let mut add = |number: String, held: NumberUse| {
        let held_by = uses.entry(number).or_default();
        if !held_by.contains(&held) {
            held_by.push(held);
        }
    };
    let owned: [(&str, UseOf); 4] = [
        (
            "SELECT jan_code, product_code FROM products WHERE jan_code IS NOT NULL ORDER BY product_code",
            NumberUse::Jan,
        ),
        ("SELECT product_code, product_code FROM products", NumberUse::Key),
        (
            "SELECT instore_code, product_code FROM products WHERE instore_code IS NOT NULL ORDER BY product_code",
            NumberUse::Instore,
        ),
        (
            "SELECT instore_code, product_code FROM instore_code_reservations ORDER BY product_code",
            NumberUse::Reserved,
        ),
    ];
    for (sql, wrap) in owned {
        let mut stmt = conn.prepare(sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            add(row.get(0)?, wrap(row.get(1)?));
        }
    }
    let mut stmt = conn.prepare(
        "SELECT scanning_code, memory_no FROM plu_slots WHERE scanning_code IS NOT NULL ORDER BY memory_no",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        add(row.get(0)?, NumberUse::Slot(row.get(1)?));
    }
    let Some(observed) = super::plu_slot_repo::read_unrecorded_codes(conn)? else {
        return Ok(None);
    };
    for (memory_no, number) in observed {
        add(number, NumberUse::Slot(memory_no));
    }
    Ok(Some(uses))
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

/// 採番表の一式（店の次の仲間番号・各仲間の次の枝番・予約の全行〈廃番・事前予約を含む〉・準備の対応の全行。
/// 71 §71.7 手順 2a・6a）
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AllocationTables {
    next_group_no: i64,
    /// （仲間、次の枝番）
    groups: Vec<(i64, i64)>,
    /// `instore_code_reservations` の全列（列の順のまま）
    reservations: Vec<Vec<rusqlite::types::Value>>,
    /// `instore_code_csv_lines` の全行（内容 hash と元行の順）
    csv_lines: Vec<CsvLine>,
}

/// 準備の対応の 1 行（内容 hash の全桁、元行、使った予約の店内コード）
type CsvLine = (String, i64, String);

impl AllocationTables {
    /// 一度も発番していない表か（次の仲間 1・仲間 0 件・予約 0 件）。前の PC の表を回収できた証拠にならない
    pub(crate) fn is_initial(&self) -> bool {
        self.next_group_no == 1 && self.groups.is_empty() && self.reservations.is_empty()
    }

    /// `other` の予約を 1 件も落とさず、次の値も `other` より前へ戻さないか（71 §71.7 手順 6a の 5）
    pub(crate) fn covers(&self, other: &AllocationTables) -> bool {
        // 予約は（仲間、枝番、不変キー、店内コード）で比べる（作成日時は割当ではない）
        let identity = |row: &Vec<rusqlite::types::Value>| row[..4].to_vec();
        let mine: Vec<_> = self.reservations.iter().map(identity).collect();
        self.next_group_no >= other.next_group_no
            && other
                .reservations
                .iter()
                .all(|row| mine.contains(&identity(row)))
            && other.groups.iter().all(|(group_no, next_branch_no)| {
                self.groups
                    .iter()
                    .any(|(mine, next)| mine == group_no && next >= next_branch_no)
            })
    }

    /// 復元が引き継ぐ準備の対応だけを持つ一式にする（71 §71.7 手順 6a の 5）。`self` は採った表。
    /// `other` は、今の採番表を採ったときの控えの表で、その対応も合わせる（`covers` が真なので、控えの予約は
    /// `self` にも同じ番号である）。今の採番表を採らないときは `None`（控えの対応だけ）
    pub(crate) fn carry_csv_lines(&self, other: Option<&AllocationTables>) -> AllocationTables {
        use rusqlite::types::Value;
        use std::collections::{BTreeMap, HashSet};
        // （内容 hash、元行）→ 使った予約の店内コード。同じ組が両側で別の予約を指すときは、どちらが正しいかを
        // 決められないので、両方除く（None）
        let mut lines: BTreeMap<(&str, i64), Option<&str>> = BTreeMap::new();
        let other_lines = other.into_iter().flat_map(|tables| &tables.csv_lines);
        for (hash, line_no, code) in self.csv_lines.iter().chain(other_lines) {
            lines
                .entry((hash.as_str(), *line_no))
                .and_modify(|kept| *kept = kept.filter(|kept| kept == code))
                .or_insert(Some(code.as_str()));
        }
        // 番号＝商品キーの予約（商品コードが空の行への発番）は、別の DB が同じ番号を別の品に発番すると予約の 4 列まで
        // 同じになり、どちらの品の予約かを見分けられない。指す対応を残すと、準備が別の品の商品コードと店内コードを
        // 行に入れるので、キーのある予約を指す対応だけを残す（TD-1512）
        let keyed: HashSet<&str> = self
            .reservations
            .iter()
            .filter(|row| row[2] != row[3])
            .filter_map(|row| match &row[3] {
                Value::Text(code) => Some(code.as_str()),
                _ => None,
            })
            .collect();
        let csv_lines = lines
            .into_iter()
            .filter_map(|((hash, line_no), code)| {
                let code = code.filter(|code| keyed.contains(code))?;
                Some((hash.to_string(), line_no, code.to_string()))
            })
            .collect();
        AllocationTables {
            next_group_no: self.next_group_no,
            groups: self.groups.clone(),
            reservations: self.reservations.clone(),
            csv_lines,
        }
    }
}

fn all_rows(conn: &DbConnection, sql: &str) -> Result<Vec<Vec<rusqlite::types::Value>>, DbError> {
    let mut stmt = conn.prepare(sql)?;
    let columns = stmt.column_count();
    let rows = stmt
        .query_map([], |row| (0..columns).map(|index| row.get(index)).collect())?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// 採番表の一式を読む
pub(crate) fn read_allocation(conn: &DbConnection) -> Result<AllocationTables, DbError> {
    let mut stmt =
        conn.prepare("SELECT group_no, next_branch_no FROM instore_code_groups ORDER BY group_no")?;
    let groups = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut stmt = conn.prepare(
        "SELECT csv_content_hash, csv_line_no, instore_code
         FROM instore_code_csv_lines ORDER BY csv_content_hash, csv_line_no",
    )?;
    let csv_lines = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(AllocationTables {
        next_group_no: next_group_no(conn)?,
        groups,
        reservations: all_rows(
            conn,
            "SELECT group_no, branch_no, product_code, instore_code, created_at
             FROM instore_code_reservations ORDER BY group_no, branch_no",
        )?,
        csv_lines,
    })
}

/// 採番表の一式を `tables` に置き換える（呼出し側の TX の中で使う）。予約・仲間・次の値の書込みは行数を確かめない。
/// 呼出し側が、同じ TX の最後に一式を読み直して確かめる（71 §71.7 手順 6a の 8）
pub(crate) fn replace_allocation(
    conn: &DbConnection,
    tables: &AllocationTables,
) -> Result<(), DbError> {
    // 対応は予約を外部キーで指すので、消すときは対応が先、足すときは予約の後
    conn.execute("DELETE FROM instore_code_csv_lines", [])?;
    conn.execute("DELETE FROM instore_code_reservations", [])?;
    conn.execute("DELETE FROM instore_code_groups", [])?;
    conn.execute(
        "UPDATE instore_code_sequence SET next_group_no = ?1 WHERE id = 1",
        params![tables.next_group_no],
    )?;
    for (group_no, next_branch_no) in &tables.groups {
        conn.execute(
            "INSERT INTO instore_code_groups (group_no, next_branch_no) VALUES (?1, ?2)",
            params![group_no, next_branch_no],
        )?;
    }
    for row in &tables.reservations {
        conn.execute(
            "INSERT INTO instore_code_reservations
                (group_no, branch_no, product_code, instore_code, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params_from_iter(row),
        )?;
    }
    for (content_hash, line_no, instore_code) in &tables.csv_lines {
        insert_csv_line(conn, content_hash, *line_no, instore_code)?;
    }
    Ok(())
}

/// 予約の全行（発行先の不変キーと店内コード）
pub(crate) fn list_reservations(conn: &DbConnection) -> Result<Vec<Reservation>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT group_no, branch_no, product_code, instore_code
         FROM instore_code_reservations ORDER BY group_no, branch_no",
    )?;
    let rows = stmt
        .query_map([], row_to_reservation)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// 不変キーごとの（店内コード、元JAN）。復元では書込み前に欠落品と戻す番号を決め、最後に読み直す。
pub(crate) type ProductNumbers =
    std::collections::HashMap<String, (Option<String>, Option<String>)>;

pub(crate) fn read_product_numbers(conn: &DbConnection) -> Result<ProductNumbers, DbError> {
    let mut stmt = conn.prepare("SELECT product_code, instore_code, jan_code FROM products")?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// 予約の発行先の商品の番号が空なら、予約の番号を戻す（71 §71.7 手順 6a の 6）。
/// 戻してよいかは呼出し側が先に確かめる（番号を別の品が持つ不一致では呼ばない）
pub(crate) fn restore_empty_instore_code(
    conn: &DbConnection,
    reservation: &Reservation,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE products SET instore_code = ?2 WHERE product_code = ?1 AND instore_code IS NULL",
        params![reservation.product_code, reservation.instore_code],
    )?;
    Ok(())
}

/// その番号の、商品と予約での使い方（レジの枠を除く。復元の割当の検査が読む。71 §71.7 手順 6a の 6）
pub(crate) fn product_uses_of(
    conn: &DbConnection,
    number: &str,
) -> Result<Vec<NumberUse>, DbError> {
    let mut uses = Vec::new();
    let owned: [(&str, UseOf); 4] = [
        (
            "SELECT product_code FROM products WHERE jan_code = ?1 ORDER BY product_code",
            NumberUse::Jan,
        ),
        (
            "SELECT product_code FROM products WHERE product_code = ?1",
            NumberUse::Key,
        ),
        (
            "SELECT product_code FROM products WHERE instore_code = ?1 ORDER BY product_code",
            NumberUse::Instore,
        ),
        (
            "SELECT product_code FROM instore_code_reservations WHERE instore_code = ?1",
            NumberUse::Reserved,
        ),
    ];
    for (sql, wrap) in owned {
        let mut stmt = conn.prepare(sql)?;
        for product_code in stmt.query_map(params![number], |row| row.get(0))? {
            uses.push(wrap(product_code?));
        }
    }
    Ok(uses)
}

/// その番号を元JAN に持つ品の元JAN を空にし、空にした品の不変キーと品名を返す（71 §71.7 手順 6a の 6）
pub(crate) fn clear_jan_code(
    conn: &DbConnection,
    number: &str,
) -> Result<Vec<(String, String)>, DbError> {
    let mut stmt = conn.prepare(
        "UPDATE products SET jan_code = NULL WHERE jan_code = ?1 RETURNING product_code, name",
    )?;
    let mut cleared = stmt
        .query_map(params![number], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<(String, String)>, _>>()?;
    cleared.sort();
    Ok(cleared)
}

/// 店内コードを今持っている商品の不変キー
pub(crate) fn find_product_code_by_instore_code(
    conn: &DbConnection,
    instore_code: &str,
) -> Result<Option<String>, DbError> {
    Ok(conn
        .query_row(
            "SELECT product_code FROM products WHERE instore_code = ?1",
            params![instore_code],
            |row| row.get(0),
        )
        .optional()?)
}

/// 復元の後の再開（33 §16.3）: 各仲間の次の枝番と店の次の仲間番号を進める（上限で止める。使い切りは発番の側が拒む）
/// 呼出し側が待ちと基準を消した後に照合できるよう、進めた後にあるはずの一式を返す。
pub(crate) fn skip_after_restore(
    conn: &DbConnection,
    branch_skip: i64,
    group_skip: i64,
) -> Result<AllocationTables, DbError> {
    let mut expected = read_allocation(conn)?;
    expected.next_group_no = (expected.next_group_no + group_skip).min(MAX_GROUP_NO + 1);
    for (_, next) in &mut expected.groups {
        *next = (*next + branch_skip).min(MAX_BRANCH_NO + 1);
    }
    conn.execute(
        "UPDATE instore_code_groups SET next_branch_no = MIN(next_branch_no + ?1, ?2)",
        params![branch_skip, MAX_BRANCH_NO + 1],
    )?;
    write_one_row(
        conn,
        "次の仲間番号",
        "UPDATE instore_code_sequence SET next_group_no = ?1 WHERE id = 1",
        params![expected.next_group_no],
    )?;
    Ok(expected)
}
