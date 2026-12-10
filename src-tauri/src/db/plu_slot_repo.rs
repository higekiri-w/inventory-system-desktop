//! IO-01: PLU slot repository（REQ-907）

use super::{DbConnection, DbError};
use rusqlite::{params, OptionalExtension};

/// `app_settings` の PLU の記録の key（plu-tables の key の表）。`plu_slots` の全行と合わせて 1 組で、
/// restore は 1 組で引き継ぐ（71 §71.7 ステップ 6a）。過去の migration はその版の key 名を literal で持つ
pub const SNAPSHOT_AT_KEY: &str = "plu_register_snapshot_at";
pub const SNAPSHOT_SETTLEMENT_NO_KEY: &str = "plu_register_snapshot_settlement_no";
/// 次の締めを待つ印（D-176 (2)）。値は見ず、行があるかだけを見る
pub const SNAPSHOT_WAIT_NEXT_CLOSE_KEY: &str = "plu_register_snapshot_wait_next_close";
/// レジで観測したが `plu_slots` の記録に無い番号（memory No. → 番号の JSON object。33 §16.3）。
/// 全枠照合が毎回丸ごと置き換え、番号の占有の照合（30 §4.3）が読む。無い番号が 0 件なら行を置かない
pub const SNAPSHOT_UNRECORDED_CODES_KEY: &str = "plu_register_snapshot_unrecorded_codes";

/// 観測したが記録に無い番号を置き換える（TX は呼出し側が持つ）
pub fn replace_unrecorded_codes(
    conn: &DbConnection,
    codes: &std::collections::BTreeMap<i64, String>,
) -> Result<(), DbError> {
    if codes.is_empty() {
        return super::system_repo::delete_setting(conn, SNAPSHOT_UNRECORDED_CODES_KEY);
    }
    let value = serde_json::to_string(codes).map_err(|error| {
        DbError::QueryFailed(format!("観測した番号の一覧を保存できません: {error}"))
    })?;
    super::system_repo::upsert_setting(conn, SNAPSHOT_UNRECORDED_CODES_KEY, &value)
}

/// レジで観測したが記録に無い番号の全部（memory No. → 番号）。
/// 値を読めないときは `None`（観測なしと区別する。呼出し側は占有を無いものとして番号を通さない。次の全枠照合が置き換える）
pub fn read_unrecorded_codes(
    conn: &DbConnection,
) -> Result<Option<std::collections::BTreeMap<i64, String>>, DbError> {
    let Some(value) = super::system_repo::get_setting(conn, SNAPSHOT_UNRECORDED_CODES_KEY)? else {
        return Ok(Some(Default::default()));
    };
    Ok(serde_json::from_str(&value).ok())
}

/// その番号を、記録に無い番号として観測した memory No.（昇順）。値を読めないときは `None`
pub fn find_unrecorded_memory_nos(
    conn: &DbConnection,
    number: &str,
) -> Result<Option<Vec<i64>>, DbError> {
    Ok(read_unrecorded_codes(conn)?.map(|codes| {
        codes
            .into_iter()
            .filter(|(_, code)| code == number)
            .map(|(memory_no, _)| memory_no)
            .collect()
    }))
}

/// 精算回数の読み方（BIZ-04 の照合と restore が同じ読み方をする）: 10 進の整数（ASCII の数字だけ。前の 0 は許す）
pub fn parse_settlement_no(value: &str) -> Option<i64> {
    (!value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| value.parse().ok())
        .flatten()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluSlotStatus {
    Free,
    External,
    Reserved,
    Active,
}

impl PluSlotStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::External => "external",
            Self::Reserved => "reserved",
            Self::Active => "active",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "free" => Ok(Self::Free),
            "external" => Ok(Self::External),
            "reserved" => Ok(Self::Reserved),
            "active" => Ok(Self::Active),
            other => Err(rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                format!("unknown plu slot status: {other}").into(),
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluSlot {
    pub memory_no: i64,
    pub scanning_code: Option<String>,
    pub status: PluSlotStatus,
    pub reserved_at: Option<String>,
    pub activated_at: Option<String>,
    pub updated_at: String,
}

pub struct PluSlotUpdate<'a> {
    pub memory_no: i64,
    pub scanning_code: Option<&'a str>,
    pub status: PluSlotStatus,
    pub reserved_at: Option<&'a str>,
    pub activated_at: Option<&'a str>,
    pub updated_at: &'a str,
}

fn row_to_slot(row: &rusqlite::Row<'_>) -> rusqlite::Result<PluSlot> {
    let status: String = row.get(2)?;
    Ok(PluSlot {
        memory_no: row.get(0)?,
        scanning_code: row.get(1)?,
        status: PluSlotStatus::parse(&status)?,
        reserved_at: row.get(3)?,
        activated_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

const SLOT_COLUMNS: &str =
    "memory_no, scanning_code, status, reserved_at, activated_at, updated_at";

pub fn list_slots(conn: &DbConnection) -> Result<Vec<PluSlot>, DbError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SLOT_COLUMNS} FROM plu_slots ORDER BY memory_no"
    ))?;
    let slots = stmt
        .query_map([], row_to_slot)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(slots)
}

pub fn find_slots_by_scanning_code(
    conn: &DbConnection,
    scanning_code: &str,
) -> Result<Vec<PluSlot>, DbError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SLOT_COLUMNS} FROM plu_slots WHERE scanning_code = ?1 ORDER BY memory_no"
    ))?;
    let slots = stmt
        .query_map(params![scanning_code], row_to_slot)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(slots)
}

pub fn find_slot_by_memory_no(
    conn: &DbConnection,
    memory_no: i64,
) -> Result<Option<PluSlot>, DbError> {
    Ok(conn
        .query_row(
            &format!("SELECT {SLOT_COLUMNS} FROM plu_slots WHERE memory_no = ?1"),
            params![memory_no],
            row_to_slot,
        )
        .optional()?)
}

pub fn find_min_free_slot(conn: &DbConnection) -> Result<Option<PluSlot>, DbError> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {SLOT_COLUMNS} FROM plu_slots WHERE status = 'free' ORDER BY memory_no LIMIT 1"
            ),
            [],
            row_to_slot,
        )
        .optional()?)
}

pub fn update_slot(conn: &DbConnection, update: PluSlotUpdate<'_>) -> Result<(), DbError> {
    let changed = conn.execute(
        "UPDATE plu_slots
         SET scanning_code=?2, status=?3, reserved_at=?4, activated_at=?5, updated_at=?6
         WHERE memory_no=?1",
        params![
            update.memory_no,
            update.scanning_code,
            update.status.as_str(),
            update.reserved_at,
            update.activated_at,
            update.updated_at
        ],
    )?;
    if changed != 1 {
        return Err(DbError::QueryFailed(format!(
            "PLU slot {} が見つかりません",
            update.memory_no
        )));
    }
    Ok(())
}

/// 全行を、渡された行に置き換える（restore の引き継ぎ。71 §71.7 ステップ 6a）。TX は呼出し側が持ち、
/// 渡す行が全件であることも呼出し側が確かめる（渡されなかった番号は空きになる）
pub fn replace_all_slots(conn: &DbConnection, slots: &[PluSlot]) -> Result<(), DbError> {
    // 先に全行を空きにする: 行ごとに上書きするだけだと、同じ JAN の reserved / active が途中で 2 行になり partial UNIQUE で落ちる
    conn.execute("UPDATE plu_slots SET scanning_code=NULL, status='free'", [])?;
    for slot in slots {
        update_slot(
            conn,
            PluSlotUpdate {
                memory_no: slot.memory_no,
                scanning_code: slot.scanning_code.as_deref(),
                status: slot.status,
                reserved_at: slot.reserved_at.as_deref(),
                activated_at: slot.activated_at.as_deref(),
                updated_at: &slot.updated_at,
            },
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::setup_test_db;

    #[test]
    fn test_parse_settlement_no_req907_ascii_digits_only() {
        // REQ-907 / 33 §16.3 手順 1（S2）: BIZ-04 の照合と restore が使う 1 か所の読み方
        for (value, expected) in [
            ("42", Some(42)),
            ("0042", Some(42)),
            ("0", Some(0)),
            ("9223372036854775807", Some(i64::MAX)),
            ("9223372036854775808", None),
            ("", None),
            ("+42", None),
            ("-42", None),
            (" 42", None),
            ("4x", None),
            ("４２", None),
        ] {
            assert_eq!(parse_settlement_no(value), expected, "{value:?}");
        }
    }

    #[test]
    fn test_unrecorded_codes_req907_replace_find_and_report_unreadable_value() {
        // REQ-907 / 33 §16.3、30 §4.3: レジで観測したが記録に無い番号は毎回丸ごと置き換え、0 件なら行を置かない。
        // 読めない値は観測なし（空）と区別して None を返す（BIZ が原因と直し方の文で止める）
        let (_dir, conn) = crate::db::test_support::setup_test_db();
        let find = |number: &str| find_unrecorded_memory_nos(&conn, number);
        assert_eq!(find("2402010020012").unwrap(), Some(vec![]));
        let codes = [
            (218, "2402010020012"),
            (217, "2402010020012"),
            (300, "01234565"),
        ]
        .into_iter()
        .map(|(memory_no, code)| (memory_no, code.to_string()))
        .collect();
        replace_unrecorded_codes(&conn, &codes).unwrap();
        assert_eq!(find("2402010020012").unwrap(), Some(vec![217, 218]));
        assert_eq!(find("01234565").unwrap(), Some(vec![300]));
        assert_eq!(
            find("1234565").unwrap(),
            Some(vec![]),
            "先頭の 0 を落とさない"
        );

        crate::db::system_repo::upsert_setting(&conn, SNAPSHOT_UNRECORDED_CODES_KEY, "{broken")
            .unwrap();
        assert_eq!(find("01234565").unwrap(), None);

        replace_unrecorded_codes(&conn, &std::collections::BTreeMap::new()).unwrap();
        assert!(
            !crate::db::system_repo::has_setting(&conn, SNAPSHOT_UNRECORDED_CODES_KEY).unwrap()
        );
        assert_eq!(find("01234565").unwrap(), Some(vec![]));
    }

    #[test]
    fn test_replace_all_slots_req907_swaps_jan_between_slots_and_rolls_back() {
        // REQ-907 / IO-01-D4（71 §71.7 ステップ 6a）: 2 つの枠の間で JAN が入れ替わる行の組を
        // partial UNIQUE の違反なしに書き、TX の rollback で元の行に戻る
        let (_dir, mut conn) = setup_test_db();
        let put = |conn: &DbConnection, memory_no, code: Option<&str>, status| {
            update_slot(
                conn,
                PluSlotUpdate {
                    memory_no,
                    scanning_code: code,
                    status,
                    reserved_at: None,
                    activated_at: None,
                    updated_at: "2026-11-01T00:00:00",
                },
            )
            .unwrap();
        };
        put(&conn, 217, Some("JAN-A"), PluSlotStatus::Active);
        put(&conn, 218, Some("JAN-B"), PluSlotStatus::Reserved);
        put(&conn, 300, Some("LEFT"), PluSlotStatus::External);
        let before = list_slots(&conn).unwrap();

        // 入れ替えた全件（300 番は空き）。全部の列が渡した値になる
        let mut swapped = before.clone();
        swapped[0].scanning_code = Some("JAN-B".to_string());
        swapped[1].scanning_code = Some("JAN-A".to_string());
        swapped[1].reserved_at = Some("2026-11-02T00:00:00".to_string());
        swapped[1].updated_at = "2026-11-03T00:00:00".to_string();
        let at_300 = swapped
            .iter()
            .position(|slot| slot.memory_no == 300)
            .unwrap();
        swapped[at_300].scanning_code = None;
        swapped[at_300].status = PluSlotStatus::Free;

        let tx = conn.transaction().unwrap();
        replace_all_slots(&tx, &swapped).unwrap();
        assert_eq!(list_slots(&tx).unwrap(), swapped);
        tx.rollback().unwrap();
        assert_eq!(list_slots(&conn).unwrap(), before);

        // 書く先に無い memory No. は error（握りつぶさない）。TX ごと戻る
        let mut unknown = swapped.clone();
        unknown[0].memory_no = 5_001;
        let tx = conn.transaction().unwrap();
        assert!(replace_all_slots(&tx, &unknown).is_err());
        tx.rollback().unwrap();
        assert_eq!(list_slots(&conn).unwrap(), before);
    }

    #[test]
    fn test_plu_slot_repo_req907_order_lookup_min_free_update_and_rollback() {
        // REQ-907: A-S4
        let (_dir, mut conn) = setup_test_db();
        for memory_no in 217..=5_000 {
            conn.execute(
                "UPDATE plu_slots SET status='external', scanning_code=?2 WHERE memory_no=?1",
                params![memory_no, format!("SYNTH-{memory_no}")],
            )
            .unwrap();
        }
        for memory_no in [300, 217, 5_000, 401] {
            update_slot(
                &conn,
                PluSlotUpdate {
                    memory_no,
                    scanning_code: None,
                    status: PluSlotStatus::Free,
                    reserved_at: None,
                    activated_at: None,
                    updated_at: "2026-08-18T00:00:00",
                },
            )
            .unwrap();
        }
        assert_eq!(find_min_free_slot(&conn).unwrap().unwrap().memory_no, 217);
        let listed = list_slots(&conn).unwrap();
        assert_eq!(listed.first().unwrap().memory_no, 217);
        assert_eq!(listed.last().unwrap().memory_no, 5_000);

        update_slot(
            &conn,
            PluSlotUpdate {
                memory_no: 300,
                scanning_code: Some("4901234567894"),
                status: PluSlotStatus::Reserved,
                reserved_at: Some("2026-08-18T00:00:00"),
                activated_at: None,
                updated_at: "2026-08-18T00:00:00",
            },
        )
        .unwrap();
        assert_eq!(
            find_slots_by_scanning_code(&conn, "4901234567894").unwrap()[0].memory_no,
            300
        );

        let tx = conn.transaction().unwrap();
        update_slot(
            &tx,
            PluSlotUpdate {
                memory_no: 401,
                scanning_code: Some("ROLLBACK"),
                status: PluSlotStatus::Reserved,
                reserved_at: Some("2026-08-18T00:00:00"),
                activated_at: None,
                updated_at: "2026-08-18T00:00:00",
            },
        )
        .unwrap();
        tx.rollback().unwrap();
        assert_eq!(
            find_slot_by_memory_no(&conn, 401).unwrap().unwrap().status,
            PluSlotStatus::Free
        );
    }
}
