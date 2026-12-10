//! 店内コードの発番・衝突検査・割当の照合（30 §4.3、D-188）
//!
//! 形式は `24`＋発番時の部門 2 桁＋仲間 5 桁＋枝番 3 桁＋EAN-13 の検査数字。
//! 採番表の読み書きは `db::instore_code_repo`、ここは規則だけを持つ。

use crate::db::instore_code_repo::{self, NumberHolder, Reservation};
use crate::db::product_repo::{self, Product};
use crate::db::{system_repo, DbConnection};

use super::{jan_code, BizError};

use crate::db::instore_code_repo::{ISSUE_BASELINE_KEY, ISSUE_WAIT_KEY};

/// 復元の後に発番を再開するときに進める幅（33 §16.3。控えの後に発行した番号を使い直さないための間隔）
pub(crate) const RESTORE_BRANCH_SKIP: i64 = 100;
pub(crate) const RESTORE_GROUP_SKIP: i64 = 1_000;

/// 発番待ちを解く（33 §16.3）。基準より後の締めの全枠照合と同じ TX の中で呼ぶ（失敗は照合ごと戻り、一度だけ効く）。
/// レジに写っていた店内コードのうち発行先の商品が分かるものは予約に戻す（番号だけの枠は `plu_slots` が占有として持ち、
/// 発番が飛ばす）。そのうえで各仲間の次の枝番と店の次の仲間番号を進め、待ちと基準を消す
pub(crate) fn resume_issue_after_restore(
    conn: &DbConnection,
    observed_codes: &[String],
) -> Result<(), BizError> {
    for code in observed_codes {
        let Some((group_no, branch_no)) = pair_of(code) else {
            continue;
        };
        if instore_code_repo::find_reservation_by_instore_code(conn, code)?.is_some()
            || instore_code_repo::find_reservation_by_pair(conn, group_no, branch_no)?.is_some()
        {
            continue;
        }
        let Some(product_code) = instore_code_repo::find_product_code_by_instore_code(conn, code)?
        else {
            continue;
        };
        // 同じ不変キーに別の番号の予約があれば不一致（予約を残し、入口の割当検査が拒む）
        if instore_code_repo::find_reservation_by_product_code(conn, &product_code)?.is_some() {
            continue;
        }
        instore_code_repo::accept_assignment(conn, group_no, branch_no)?;
        instore_code_repo::insert_reservation(
            conn,
            &Reservation {
                group_no,
                branch_no,
                product_code,
                instore_code: code.clone(),
            },
            None,
        )?;
    }
    instore_code_repo::skip_after_restore(conn, RESTORE_BRANCH_SKIP, RESTORE_GROUP_SKIP)?;
    system_repo::delete_setting(conn, ISSUE_WAIT_KEY)?;
    system_repo::delete_setting(conn, ISSUE_BASELINE_KEY)?;
    Ok(())
}

/// 発番待ちの案内（商品フォームと CSV の準備で同じ文。51・60）
pub(crate) const ISSUE_WAIT_MESSAGE: &str = "控えを戻した後、レジの登録との照合がまだ済んでいないため、新しい店内コードを発番できません。レジを締めてから SD カードを読み込み、次の締めの照合が済むと登録できます";

/// 発番待ちなら、新しい番号の予約の前に拒む（30 §4.3）
pub(crate) fn ensure_issue_open(conn: &DbConnection) -> Result<(), BizError> {
    if system_repo::get_setting(conn, ISSUE_WAIT_KEY)?.is_some() {
        return Err(BizError::InstoreIssueWait(ISSUE_WAIT_MESSAGE.to_string()));
    }
    Ok(())
}

/// 販売番号として有効か（全桁 0 を除く ASCII 数字 8/13 桁で検査数字が合う。30 §4.3）
pub(crate) fn is_valid_sales_number(number: &str) -> bool {
    jan_code::validate(number).is_ok() && number.bytes().any(|digit| digit != b'0')
}

/// 店内コードの形か（先頭 `24` の 13 桁で検査数字が合う）
pub(crate) fn is_instore_code_shape(code: &str) -> bool {
    code.len() == 13 && code.starts_with("24") && jan_code::validate(code).is_ok()
}

/// 部門・仲間・枝番から 13 桁を組み立てる（検査数字は BIZ の JAN 検証と同じ計算）
fn compose(department_id: i64, group_no: i64, branch_no: i64) -> String {
    let body = format!("24{department_id:02}{group_no:05}{branch_no:03}");
    let check = jan_code::ean13_check_digit(&body);
    format!("{body}{check}")
}

/// CSV の準備の発番の文脈（予約を内容 hash と元行に結び、CSV の中にある番号も飛ばす。30 §4.8）
pub(crate) struct CsvIssue<'a> {
    pub content_hash: &'a str,
    pub line_no: i64,
    pub taken: &'a std::collections::HashSet<String>,
}

/// 店内コードの 13 桁から（仲間、枝番）を読む（持込み・回復時の照合と繰上げだけに使う。30 §4.3）
pub(crate) fn pair_of(instore_code: &str) -> Option<(i64, i64)> {
    if !is_instore_code_shape(instore_code) {
        return None;
    }
    let pair = (
        instore_code[4..9].parse().ok()?,
        instore_code[9..12].parse().ok()?,
    );
    (pair.0 >= 1 && pair.1 >= 1).then_some(pair)
}

/// 新しい店内コードを 1 つ予約する（30 §4.3）。
/// `group_no` が None なら新しい仲間、Some ならその仲間の次の枝番。
/// `product_code` が None なら発番した番号そのものを発行先の不変キーにする（JAN 無し・共有群の新規行）。
/// 既に使われている 13 桁（元JAN・不変キー・予約・PLU の枠）は飛ばす。使い切りは原因と対処の文で止める
pub(crate) fn issue(
    conn: &DbConnection,
    department_id: i64,
    group_no: Option<i64>,
    product_code: Option<&str>,
    csv: Option<&CsvIssue<'_>>,
) -> Result<Reservation, BizError> {
    // ponytail: 部門 2 桁は部門 ID（seed は 1〜21）。部門を 100 以上に増やすときは桁の割当を設計から決め直す
    if !(1..=99).contains(&department_id) {
        return Err(BizError::ValidationFailed(
            "この部門には店内コードを発番できません".to_string(),
        ));
    }
    let group_no = match group_no {
        Some(group_no) => group_no,
        None => instore_code_repo::take_new_group(conn)?.ok_or_else(|| {
            BizError::ValidationFailed(
                "店内コードの仲間番号（99999 まで）を使い切ったため、新しい番号を発番できません。開発の担当へ「発番範囲を使い切った」と連絡してください"
                    .to_string(),
            )
        })?,
    };
    loop {
        let branch_no = instore_code_repo::take_branch(conn, group_no)?.ok_or_else(|| {
            BizError::ValidationFailed(
                "この商品の仲間の枝番（999 まで）を使い切ったため、新しい色を足せません。登録済みの品なら一覧からその品を選んでください。新しい品なら開発の担当へ「発番範囲を使い切った」と連絡してください"
                    .to_string(),
            )
        })?;
        let instore_code = compose(department_id, group_no, branch_no);
        if csv.is_some_and(|csv| csv.taken.contains(&instore_code))
            || !instore_code_repo::find_number_holders(conn, &instore_code)?.is_empty()
        {
            continue;
        }
        let reservation = Reservation {
            group_no,
            branch_no,
            product_code: product_code.unwrap_or(&instore_code).to_string(),
            instore_code,
        };
        instore_code_repo::insert_reservation(
            conn,
            &reservation,
            csv.map(|csv| (csv.content_hash, csv.line_no)),
        )?;
        return Ok(reservation);
    }
}

/// 番号の衝突の相手を、利用者に見せる語にする（欄と相手。30 §4.3「行・相手・欄を示す」）
pub(crate) fn describe_holder(
    conn: &DbConnection,
    holder: &NumberHolder,
) -> Result<String, BizError> {
    let named = |product_code: &str| -> Result<String, BizError> {
        Ok(
            match product_repo::find_by_product_code(conn, product_code)? {
                Some(found) => format!("{}「{}」", product_code, found.product.name),
                None => format!("{product_code}（商品は未登録）"),
            },
        )
    };
    Ok(match holder {
        NumberHolder::Jan { product_code } => format!("{} の元JAN", named(product_code)?),
        NumberHolder::ProductCode { product_code } => {
            format!("{} の商品コード", named(product_code)?)
        }
        NumberHolder::InstoreCode { product_code } => {
            format!("{} の店内コード", named(product_code)?)
        }
        NumberHolder::PluSlot { memory_no } => format!("レジの PLU の {memory_no} 番の登録"),
    })
}

/// 登録済みの品の、店内コードの形でないキーか（30 §4.3 の「先登録品の元JAN キー」。元JAN を直しても品はこのキーを保つ）
// ponytail: 店内コードの形（先頭 24）の番号を元JAN としてキーにした品は外れ、仲間の元JAN との重なりで止まる。
// その品の元JAN の訂正が要るようになったら、キーが店内コードとして発行・予約されていないことで見分ける
pub(crate) fn is_registered_jan_key(conn: &DbConnection, key: &str) -> Result<bool, BizError> {
    Ok(!is_instore_code_shape(key) && product_repo::find_by_product_code(conn, key)?.is_some())
}

/// `number` を、発行先 `owner`（不変キー）と元JAN `jan` の品が使ってよいかを 13 桁全体で確かめる（30 §4.3）。
/// 許すのは、本人のキーと本人の店内コード、元JAN どうしの一致、仲間の元JAN と先登録品の元JAN キーの一致。
/// それ以外の相手がいれば、最初の相手を返す
pub(crate) fn find_conflict(
    conn: &DbConnection,
    number: &str,
    owner: &str,
    jan: Option<&str>,
) -> Result<Option<NumberHolder>, BizError> {
    let number_is_own_jan = jan == Some(number);
    let holders = instore_code_repo::find_number_holders(conn, number)?;
    // 今その番号を元JAN に持つ品（仲間）がいるか
    let has_jan_partner = holders
        .iter()
        .any(|holder| matches!(holder, NumberHolder::Jan { .. }));
    for holder in holders {
        let allowed = match &holder {
            // 元JAN を直した先登録品は、キーが元の仲間の元JAN と同じ番号のまま残る（TD-1272）
            NumberHolder::Jan { product_code } => {
                number_is_own_jan
                    || product_code == owner
                    || (number == owner && is_registered_jan_key(conn, owner)?)
            }
            // 相手のキーは先登録品の元JAN キーで、その番号の元JAN の仲間が今いるなら許す
            // （相手が元JAN を直した後も。TD-1272）
            NumberHolder::ProductCode { product_code } => {
                product_code == owner || (number_is_own_jan && has_jan_partner)
            }
            NumberHolder::InstoreCode { product_code } => product_code == owner,
            // レジの枠は、元JAN としての登録か、本人に予約済みの番号なら本人のレジ登録
            NumberHolder::PluSlot { .. } => {
                number_is_own_jan
                    || instore_code_repo::find_reservation_by_instore_code(conn, number)?
                        .is_some_and(|reservation| reservation.product_code == owner)
            }
        };
        if !allowed {
            return Ok(Some(holder));
        }
    }
    Ok(None)
}

/// 割当を渡せない理由（71 §71.7 手順 6a。②・③は理由とキー・番号を示して商品を渡さない）
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AssignmentRefusalReason {
    /// 予約はあるが、発行先の商品が無い
    ProductMissing,
    /// 商品に番号はあるが、予約が無い
    ReservationMissing,
    /// 予約の発行先・番号と商品の割当が違う
    Mismatch,
}

/// 割当の拒否（理由・不変キー・番号。予約は残す）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AssignmentRefusal {
    pub reason: AssignmentRefusalReason,
    pub product_code: String,
    pub instore_code: String,
}

/// 発行先 `product_code` と店内コード `instore_code` の組を、商品と予約の両方で照合する（30 §4.3）。
/// `Ok(None)` は利用可、`Ok(Some(_))` は予約を残した拒否
pub(crate) fn check_instore_assignment(
    conn: &DbConnection,
    product_code: &str,
    instore_code: &str,
) -> Result<Option<AssignmentRefusal>, BizError> {
    let refuse = |reason| {
        Ok(Some(AssignmentRefusal {
            reason,
            product_code: product_code.to_string(),
            instore_code: instore_code.to_string(),
        }))
    };
    let Some(reservation) =
        instore_code_repo::find_reservation_by_instore_code(conn, instore_code)?
    else {
        return refuse(AssignmentRefusalReason::ReservationMissing);
    };
    let Some(found) = product_repo::find_by_product_code(conn, product_code)? else {
        return refuse(AssignmentRefusalReason::ProductMissing);
    };
    if reservation.product_code != product_code
        || found.product.instore_code.as_deref() != Some(instore_code)
    {
        return refuse(AssignmentRefusalReason::Mismatch);
    }
    Ok(None)
}

/// 販売番号の照会の結果（30 §4.3）
#[derive(Debug)]
pub(crate) enum SalesNumberLookup {
    /// 固有番号は照合済みの 1 品、共有元JAN は候補の集合、該当なしは空
    Products(Vec<Product>),
    /// 店内コードの割当を渡せない（元JAN の検索で救済しない）
    Refused(AssignmentRefusal),
}

/// 販売番号から商品を引く。店内コードの予約・割当を先に照合し、どちらにも無いときだけ元JAN で候補を引く（30 §4.3）
pub(crate) fn find_products_by_sales_number(
    conn: &DbConnection,
    number: &str,
) -> Result<SalesNumberLookup, BizError> {
    let reservation = instore_code_repo::find_reservation_by_instore_code(conn, number)?;
    let assigned = product_repo::find_by_instore_code(conn, number)?;
    // 発行先のキー: 予約があればその発行先、無ければ番号を持つ商品
    let key = match (&reservation, &assigned) {
        (Some(reservation), _) => reservation.product_code.clone(),
        (None, Some(product)) => product.product_code.clone(),
        (None, None) => {
            return Ok(SalesNumberLookup::Products(product_repo::find_by_jan_code(
                conn, number,
            )?))
        }
    };
    Ok(match check_instore_assignment(conn, &key, number)? {
        Some(refusal) => SalesNumberLookup::Refused(refusal),
        None => SalesNumberLookup::Products(assigned.into_iter().collect()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::{seed_product, setup_test_db};

    const CODE: &str = "2401000010019";

    /// 商品 `key` に店内コードを割り当て、予約も置く
    fn assign(conn: &DbConnection, key: &str, instore_code: &str, group_no: i64) {
        seed_product(conn, key);
        conn.execute(
            "UPDATE products SET instore_code = ?1 WHERE product_code = ?2",
            [instore_code, key],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO instore_code_groups (group_no, next_branch_no) VALUES (?1, 2)",
            [group_no],
        )
        .unwrap();
        instore_code_repo::insert_reservation(
            conn,
            &Reservation {
                group_no,
                branch_no: 1,
                product_code: key.to_string(),
                instore_code: instore_code.to_string(),
            },
            None,
        )
        .unwrap();
    }

    fn refusal(reason: AssignmentRefusalReason, key: &str, code: &str) -> AssignmentRefusal {
        AssignmentRefusal {
            reason,
            product_code: key.to_string(),
            instore_code: code.to_string(),
        }
    }

    #[test]
    fn test_compose_req101_builds_24_department_group_branch_and_check_digit() {
        // REQ-101 / 30 §4.3: 24＋部門 2 桁＋仲間 5 桁＋枝番 3 桁＋EAN-13 の検査数字（手計算の 2 例）
        assert_eq!(compose(1, 1, 1), "2401000010019");
        assert_eq!(compose(2, 1, 1), "2402000010016");
        assert!(is_instore_code_shape(&compose(21, 99_999, 999)));
    }

    #[test]
    fn test_sales_number_req101_rejects_all_zero_and_bad_check_digit() {
        // REQ-101 / 30 §4.3: 販売番号は全桁 0 を除く ASCII 数字 8/13 桁で検査数字が合うもの
        for valid in ["4901234567887", "49123456", CODE] {
            assert!(is_valid_sales_number(valid), "{valid}");
        }
        for invalid in ["0000000000000", "00000000", "4901234567890", "KE-0001", ""] {
            assert!(!is_valid_sales_number(invalid), "{invalid}");
        }
    }

    #[test]
    fn test_check_instore_assignment_req101_usable_only_when_product_and_reservation_agree() {
        // REQ-101 / 30 §4.3、71 §71.7 手順 6a（Test Plan restore_assignment の照合の入口）:
        // 発行先と番号が商品・予約の両方で一致するときだけ利用可。違えば予約を残して理由・キー・番号を返す
        let (_dir, conn) = setup_test_db();
        assign(&conn, "KEY-A", CODE, 1);
        assert_eq!(
            check_instore_assignment(&conn, "KEY-A", CODE).unwrap(),
            None
        );

        // 商品の欠落
        conn.execute("DELETE FROM products WHERE product_code = 'KEY-A'", [])
            .unwrap();
        assert_eq!(
            check_instore_assignment(&conn, "KEY-A", CODE).unwrap(),
            Some(refusal(
                AssignmentRefusalReason::ProductMissing,
                "KEY-A",
                CODE
            ))
        );
        // 番号の不一致（同じキーの商品はあるが、番号が空）
        seed_product(&conn, "KEY-A");
        assert_eq!(
            check_instore_assignment(&conn, "KEY-A", CODE).unwrap(),
            Some(refusal(AssignmentRefusalReason::Mismatch, "KEY-A", CODE))
        );
        // 発行先の違う予約
        seed_product(&conn, "KEY-B");
        assert_eq!(
            check_instore_assignment(&conn, "KEY-B", CODE).unwrap(),
            Some(refusal(AssignmentRefusalReason::Mismatch, "KEY-B", CODE))
        );
        // どの拒否でも予約は残る
        let reservations: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM instore_code_reservations",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(reservations, 1);
    }

    #[test]
    fn test_find_products_by_sales_number_req101_checks_assignment_before_jan() {
        // REQ-101 / 30 §4.3（Test Plan restore_assignment）: 固有番号は照合済みの 1 品、共有の元JAN は候補の集合、
        // 該当なしは空。商品に店内コードがあり予約だけ欠けた 1 件は、予約欠落の理由・キー・番号を返し、
        // 元JAN の検索へ進まず商品を渡さない
        let (_dir, conn) = setup_test_db();
        assign(&conn, "KEY-A", CODE, 1);
        let products = |number: &str| match find_products_by_sales_number(&conn, number).unwrap() {
            SalesNumberLookup::Products(products) => products
                .into_iter()
                .map(|product| product.product_code)
                .collect::<Vec<_>>(),
            SalesNumberLookup::Refused(refusal) => panic!("{number}: {refusal:?}"),
        };
        assert_eq!(products(CODE), vec!["KEY-A"]);
        assert!(products("4901234567887").is_empty());
        for key in ["JAN-1", "JAN-2"] {
            seed_product(&conn, key);
        }
        conn.execute(
            "UPDATE products SET jan_code = '4901234567887' WHERE product_code LIKE 'JAN-%'",
            [],
        )
        .unwrap();
        assert_eq!(products("4901234567887"), vec!["JAN-1", "JAN-2"]);

        // 予約だけ欠けた番号を、同じ番号を元JAN に持つ別の品で救済しない
        conn.execute("DELETE FROM instore_code_reservations", [])
            .unwrap();
        conn.execute(
            "UPDATE products SET jan_code = ?1 WHERE product_code = 'JAN-1'",
            [CODE],
        )
        .unwrap();
        match find_products_by_sales_number(&conn, CODE).unwrap() {
            SalesNumberLookup::Refused(refused) => assert_eq!(
                refused,
                refusal(AssignmentRefusalReason::ReservationMissing, "KEY-A", CODE)
            ),
            SalesNumberLookup::Products(products) => panic!("商品を渡した: {products:?}"),
        }
    }
}
