//! 店内コードの発番・衝突検査・割当の照合（30 §4.3、D-188）
//!
//! 形式は `24`＋発番時の部門 2 桁＋仲間 5 桁＋枝番 3 桁＋EAN-13 の検査数字。
//! 採番表の読み書きは `db::instore_code_repo`、ここは規則だけを持つ。

use crate::db::instore_code_repo::{self, NumberUse, NumberUses, Reservation};
use crate::db::product_repo::{self, Product};
use crate::db::{system_repo, DbConnection};

use super::{jan_code, BizError};

use crate::db::instore_code_repo::{ISSUE_BASELINE_KEY, ISSUE_WAIT_KEY};

/// 復元の後に発番を再開するときに進める幅（33 §16.3。控えの後に発行した番号を使い直さないための間隔）
pub(crate) const RESTORE_BRANCH_SKIP: i64 = 100;
pub(crate) const RESTORE_GROUP_SKIP: i64 = 1_000;

/// 発番待ちを解く（33 §16.3）。基準より後の締めの全枠照合と同じ TX の中で呼ぶ（失敗は照合ごと戻り、一度だけ効く）。
/// レジに写っていた店内コードのうち発行先の商品が分かるものは予約に戻す（番号だけの枠は `plu_slots` と、
/// 記録に無い観測の番号が占有として持ち、発番が飛ばす）。そのうえで各仲間の次の枝番と店の次の仲間番号を進め、待ちと基準を消す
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
/// 発行先のキーに予約済みの番号があれば、新しく振らずにそれを返す（予約はキーに 1 つ。CSV の準備の後のフォーム登録など）。
/// 既に使われている 13 桁（`occupied` にある番号。呼出し側が書く前に読んだ占有の状態で、CSV の準備は CSV の中の番号と
/// 対象外の外部番号も足す）は飛ばす。`csv` は CSV の準備の予約を結ぶ内容 hash と元行（30 §4.8）。使い切りは原因と対処の文で止める
pub(crate) fn issue(
    conn: &DbConnection,
    department_id: i64,
    group_no: Option<i64>,
    product_code: Option<&str>,
    csv: Option<(&str, i64)>,
    occupied: &NumberUses,
) -> Result<Reservation, BizError> {
    if let Some(key) = product_code {
        if let Some(reserved) = instore_code_repo::find_reservation_by_product_code(conn, key)? {
            return Ok(reserved);
        }
    }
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
        if occupied.contains_key(&instore_code) {
            continue;
        }
        let reservation = Reservation {
            group_no,
            branch_no,
            product_code: product_code.unwrap_or(&instore_code).to_string(),
            instore_code,
        };
        instore_code_repo::insert_reservation(conn, &reservation, csv)?;
        return Ok(reservation);
    }
}

/// 品を、利用者に見せる語にする（商品コードと品名）
pub(crate) fn describe_product(
    conn: &DbConnection,
    product_code: &str,
) -> Result<String, BizError> {
    Ok(
        match product_repo::find_by_product_code(conn, product_code)? {
            Some(found) => format!("{}「{}」", product_code, found.product.name),
            None => format!("{product_code}（商品は未登録）"),
        },
    )
}

/// 行エラーで確定に入らない行を名指す文（その行が入らない理由と直し方。30 §4.3）
pub(crate) fn describe_held_row(line_no: usize, product: &str) -> String {
    format!(
        "{line_no} 行目（{product}）は行エラーのため取り込まれません。{line_no} 行目のエラーを直して、もう一度読み込んでください"
    )
}

/// 確定で、上書きの要る相手の行を品で名指す文（30 §4.9 手順 1）。確定は上書きを選ばなかった行を受け取らないので、
/// 行番号は示せず、その品の行が CSV に無い場合（読み込みの後に登録が変わった）の直し方 `otherwise` も添える
pub(crate) fn describe_unselected_row(product: &str, otherwise: &str) -> String {
    format!(
        "このCSVに {product}の行があれば、その行の上書きも選んでから確定してください。無ければ、{otherwise}"
    )
}

/// レジで観測した番号の記録（`plu_register_snapshot_unrecorded_codes`）を読めないときの文。原因と、店ができる直し方を示す。
/// 記録を作り直すのは全枠照合だけで、同じ締めの SD の読み直しでは照合しない（33 §16.3）
const MSG_OBSERVED_NUMBERS_UNREADABLE: &str = "レジの登録状況の記録の一部を読めないため、番号の重なりを確かめられません。売上データ取込みでレジの SD を読むと、この記録を作り直します。読んでも直らないときは、次の締め（精算）の後にもう一度読んでください。それでも直らないときは、開発の担当へ連絡してください";

/// 番号の占有の状態を読む（30 §4.3）。観測の記録を読めないときは、原因と直し方の文で止める
pub(crate) fn read_number_uses(conn: &DbConnection) -> Result<NumberUses, BizError> {
    instore_code_repo::read_number_uses(conn)?
        .ok_or_else(|| BizError::ValidationFailed(MSG_OBSERVED_NUMBERS_UNREADABLE.to_string()))
}

/// 許す組（30 §4.3）。同じ番号の 2 つの使い方 `a`・`b` の一致を許すかは、ここだけが決める。DB は読まない。
/// `before`・`after` はその番号の、書く前と書いた後の使い方の全部。書く前の事実を見るのは 3 か所だけ:
/// キーと他品の元JAN の第 3 条件（TD-1272・TD-1274）、キーとレジの枠、店内コード・予約とレジの枠
pub(crate) fn allows_pair(
    a: &NumberUse,
    b: &NumberUse,
    before: &[NumberUse],
    after: &[NumberUse],
) -> bool {
    use NumberUse::{External, Instore, Jan, Key, Reserved, Slot};
    let had = |held: NumberUse| before.contains(&held);
    let has = |held: NumberUse| after.contains(&held);
    let one_way = |a: &NumberUse, b: &NumberUse| {
        Some(match (a, b) {
            // 元JAN どうし（レジの枠は元JAN としての登録、対象外の外部番号も元JAN として扱う）
            (Jan(_) | External | Slot(_), Jan(_) | External | Slot(_)) => true,
            // 元JAN と店内コード・予約は、本人でも許さない
            (Jan(_) | External, Instore(_) | Reserved(_)) => false,
            // 品 P のキーと他品の元JAN: 本人、P の元JAN も同じ番号（単独品）、
            // 書く前から P がそのキーで居て、書く前にその番号を元JAN に持つ品が居た（先登録品の元JAN キー）
            (Key(p), Jan(q)) => {
                p == q
                    || has(Jan(p.clone()))
                    || (had(Key(p.clone())) && before.iter().any(|held| matches!(held, Jan(_))))
            }
            // 対象外の外部番号とキー: P の元JAN も同じ番号か、書く前から P が居た
            (Key(p), External) => has(Jan(p.clone())) || had(Key(p.clone())),
            (Key(p), Instore(q) | Reserved(q)) | (Instore(p), Reserved(q)) => p == q,
            // 本人の旧い枠（書く前から居た品）と、本人に予約済みだった番号の枠
            (Key(p), Slot(_)) => {
                has(Jan(p.clone())) || had(Reserved(p.clone())) || had(Key(p.clone()))
            }
            (Instore(p) | Reserved(p), Slot(_)) => had(Reserved(p.clone())),
            // 別の品どうしの同じ欄（同じ品の同じ使い方は 1 つしか無い）
            (Key(_), Key(_)) | (Instore(_), Instore(_)) | (Reserved(_), Reserved(_)) => false,
            _ => return None,
        })
    };
    one_way(a, b).or_else(|| one_way(b, a)).unwrap_or(false)
}

/// 書込みが新しく作った、許されない一致（番号と 2 つの使い方）
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NumberViolation {
    pub number: String,
    pub a: NumberUse,
    pub b: NumberUse,
}

/// 書いた後の状態で、許されない一致を全部挙げる（30 §4.3 の関門）。
/// 両方の使い方が書く前からあった組は見ない（その書込みが作った一致だけを止める）。番号の昇順
pub(crate) fn new_violations(before: &NumberUses, after: &NumberUses) -> Vec<NumberViolation> {
    let mut found = Vec::new();
    for (number, held) in after {
        let was = before.get(number).map(Vec::as_slice).unwrap_or(&[]);
        for (index, a) in held.iter().enumerate() {
            for b in &held[index + 1..] {
                if (was.contains(a) && was.contains(b)) || allows_pair(a, b, was, held) {
                    continue;
                }
                found.push(NumberViolation {
                    number: number.clone(),
                    a: a.clone(),
                    b: b.clone(),
                });
            }
        }
    }
    found.sort_by(|x, y| x.number.cmp(&y.number));
    found
}

/// 番号の使い方を、利用者に見せる語にする（相手と欄。30 §4.3「行・相手・欄を示す」）
pub(crate) fn describe_use(conn: &DbConnection, held: &NumberUse) -> Result<String, BizError> {
    let named = |product_code: &str| describe_product(conn, product_code);
    Ok(match held {
        NumberUse::Jan(product_code) => format!("{} の元JAN", named(product_code)?),
        NumberUse::Key(product_code) => format!("{} の商品コード", named(product_code)?),
        NumberUse::Instore(product_code) | NumberUse::Reserved(product_code) => {
            format!("{} の店内コード", named(product_code)?)
        }
        NumberUse::Slot(memory_no) => format!("レジの PLU の {memory_no} 番の登録"),
        NumberUse::External => "対象外行の外部番号".to_string(),
    })
}

/// 関門が、入口の文に写せない一致を見つけたときの文（番号・両方の使い方・連絡先）
pub(crate) fn violation_message(
    conn: &DbConnection,
    violation: &NumberViolation,
) -> Result<String, BizError> {
    Ok(format!(
        "番号 {} が {} と {} で重なるため保存を止めました。開発の担当へ連絡してください",
        violation.number,
        describe_use(conn, &violation.a)?,
        describe_use(conn, &violation.b)?,
    ))
}

/// 「このキーにこの 13 桁を付ける」を拒む理由（30 §4.3・§4.9）
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CodeRefusal {
    /// 店内コードの形でない
    BadShape,
    /// 別の品に発行・予約した番号（相手の不変キー）
    Moved { holder: String },
    /// このキーには別の番号を発行・予約済み（その番号）
    Reissued { other: String },
}

/// このキーにこの 13 桁を付けてよいかを、書かずに確かめる（30 §4.3）。番号での予約、（仲間、枝番）での予約、
/// キーでの予約、その番号を持つ商品、そのキーの商品の今の番号の 5 つを引く
pub(crate) fn assignment_refusal(
    conn: &DbConnection,
    key: &str,
    code: &str,
) -> Result<Option<CodeRefusal>, BizError> {
    let Some((group_no, branch_no)) = pair_of(code).filter(|_| is_valid_sales_number(code)) else {
        return Ok(Some(CodeRefusal::BadShape));
    };
    let moved = |holder: String| Ok(Some(CodeRefusal::Moved { holder }));
    let reissued = |other: String| Ok(Some(CodeRefusal::Reissued { other }));
    if let Some(reservation) = instore_code_repo::find_reservation_by_instore_code(conn, code)? {
        if reservation.product_code != key {
            return moved(reservation.product_code);
        }
    } else if let Some(reservation) =
        instore_code_repo::find_reservation_by_pair(conn, group_no, branch_no)?
    {
        // （仲間、枝番）の組は部門をまたいで 1 つ
        return if reservation.product_code == key {
            reissued(reservation.instore_code)
        } else {
            moved(reservation.product_code)
        };
    }
    // キーには予約も番号も 1 つ（予約だけの品・商品だけの品の両方を見る）
    let reserved = instore_code_repo::find_reservation_by_product_code(conn, key)?
        .map(|reservation| reservation.instore_code);
    let assigned =
        product_repo::find_by_product_code(conn, key)?.and_then(|found| found.product.instore_code);
    if let Some(other) = assigned.or(reserved).filter(|other| other != code) {
        return reissued(other);
    }
    match instore_code_repo::find_product_code_by_instore_code(conn, code)? {
        Some(holder) if holder != key => moved(holder),
        _ => Ok(None),
    }
}

/// このキーにこの 13 桁を付ける（30 §4.3・§4.9 手順 2）。確かめてから、予約を保存し（同じ予約は保つ）、
/// 店の次の仲間番号とその仲間の次の枝番を受入済みの最大値より先に保つ。拒むときは何も書かない
pub(crate) fn assign(
    conn: &DbConnection,
    key: &str,
    code: &str,
) -> Result<Option<CodeRefusal>, BizError> {
    if let Some(refusal) = assignment_refusal(conn, key, code)? {
        return Ok(Some(refusal));
    }
    let (group_no, branch_no) = pair_of(code).expect("assignment_refusal が形を確かめた");
    instore_code_repo::accept_assignment(conn, group_no, branch_no)?;
    if instore_code_repo::find_reservation_by_instore_code(conn, code)?.is_none() {
        instore_code_repo::insert_reservation(
            conn,
            &Reservation {
                group_no,
                branch_no,
                product_code: key.to_string(),
                instore_code: code.to_string(),
            },
            None,
        )?;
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
    fn test_number_pairs_req101_table_allows_and_refuses_each_pair() {
        // REQ-101 / 30 §4.3: 許す組の表。各行に許す例と拒む例を 1 つずつ置く（純粋関数。DB を読まない）。
        // 番号は 1 つで、`before`・`after` はその番号の書く前・書いた後の使い方
        use NumberUse::{External, Instore, Jan, Key, Reserved, Slot};
        let key = |p: &str| Key(p.to_string());
        let jan = |p: &str| Jan(p.to_string());
        let instore = |p: &str| Instore(p.to_string());
        let reserved = |p: &str| Reserved(p.to_string());
        // (行の名, a, b, 書く前, 書いた後, 許すか)
        let table: Vec<(
            &str,
            NumberUse,
            NumberUse,
            Vec<NumberUse>,
            Vec<NumberUse>,
            bool,
        )> = vec![
            (
                "元JAN と 元JAN（共有群）",
                jan("P"),
                jan("Q"),
                vec![jan("Q")],
                vec![jan("P"), jan("Q")],
                true,
            ),
            (
                "元JAN と レジの枠",
                jan("P"),
                Slot(7),
                vec![Slot(7)],
                vec![jan("P"), Slot(7)],
                true,
            ),
            (
                "元JAN と 対象外の外部番号",
                jan("P"),
                External,
                vec![],
                vec![jan("P"), External],
                true,
            ),
            (
                "元JAN と 他品の店内コード",
                jan("P"),
                instore("Q"),
                vec![instore("Q")],
                vec![jan("P"), instore("Q")],
                false,
            ),
            (
                "元JAN と 本人の店内コード",
                jan("P"),
                instore("P"),
                vec![instore("P")],
                vec![jan("P"), instore("P")],
                false,
            ),
            (
                "元JAN と 他品への予約",
                jan("P"),
                reserved("Q"),
                vec![reserved("Q")],
                vec![jan("P"), reserved("Q")],
                false,
            ),
            (
                "対象外の外部番号 と 予約",
                External,
                reserved("Q"),
                vec![reserved("Q")],
                vec![External, reserved("Q")],
                false,
            ),
            (
                "キー と 本人の元JAN（単独品）",
                key("P"),
                jan("P"),
                vec![],
                vec![key("P"), jan("P")],
                true,
            ),
            (
                "キー と 他品の元JAN: P の元JAN も同じ番号",
                key("P"),
                jan("Q"),
                vec![jan("Q")],
                vec![key("P"), jan("P"), jan("Q")],
                true,
            ),
            (
                "キー と 他品の元JAN: 新しい品のキーは拒む",
                key("P"),
                jan("Q"),
                vec![jan("Q")],
                vec![key("P"), jan("Q")],
                false,
            ),
            (
                "TD-1272: 先登録品の元JAN の訂正の後に、新しい仲間が元JAN に持つ",
                key("P"),
                jan("R"),
                vec![key("P"), jan("Q")],
                vec![key("P"), jan("Q"), jan("R")],
                true,
            ),
            (
                "TD-1274: 同じ CSV が P の元JAN を直し、別の行が今の元JAN を取る",
                key("P"),
                jan("Q"),
                vec![key("P"), jan("P")],
                vec![key("P"), jan("Q")],
                true,
            ),
            (
                "先登録品のキー: 書く前に元JAN に持つ品が居なければ拒む",
                key("P"),
                jan("Q"),
                vec![key("P")],
                vec![key("P"), jan("Q")],
                false,
            ),
            (
                "キー と 本人の店内コード（JAN 無し・共有群の新規行）",
                key("P"),
                instore("P"),
                vec![],
                vec![key("P"), instore("P"), reserved("P")],
                true,
            ),
            (
                "キー と 他品の店内コード",
                key("P"),
                instore("Q"),
                vec![instore("Q")],
                vec![key("P"), instore("Q")],
                false,
            ),
            (
                "キー と 本人への予約",
                key("P"),
                reserved("P"),
                vec![reserved("P")],
                vec![key("P"), reserved("P")],
                true,
            ),
            (
                "キー と 他品への予約",
                key("P"),
                reserved("Q"),
                vec![reserved("Q")],
                vec![key("P"), reserved("Q")],
                false,
            ),
            (
                "キー と レジの枠: P の元JAN も同じ番号",
                key("P"),
                Slot(7),
                vec![Slot(7)],
                vec![key("P"), jan("P"), Slot(7)],
                true,
            ),
            (
                "キー と レジの枠: 書く前に P への予約がその番号",
                key("P"),
                Slot(7),
                vec![reserved("P"), Slot(7)],
                vec![key("P"), reserved("P"), Slot(7)],
                true,
            ),
            (
                "キー と レジの枠: 書く前から P が居た（本人の旧い枠）",
                key("P"),
                Slot(7),
                vec![key("P")],
                vec![key("P"), Slot(7)],
                true,
            ),
            (
                "キー と レジの枠: 新しい品のキーは拒む",
                key("P"),
                Slot(7),
                vec![Slot(7)],
                vec![key("P"), Slot(7)],
                false,
            ),
            (
                "キー と 対象外の外部番号: 書く前から P が居た",
                key("P"),
                External,
                vec![key("P")],
                vec![key("P"), External],
                true,
            ),
            (
                "キー と 対象外の外部番号: 新しい品のキーは拒む",
                key("P"),
                External,
                vec![],
                vec![key("P"), External],
                false,
            ),
            (
                "店内コード と 本人への予約",
                instore("P"),
                reserved("P"),
                vec![reserved("P")],
                vec![instore("P"), reserved("P")],
                true,
            ),
            (
                "店内コード と 他品への予約",
                instore("P"),
                reserved("Q"),
                vec![reserved("Q")],
                vec![instore("P"), reserved("Q")],
                false,
            ),
            (
                "店内コード と レジの枠: 書く前に P への予約がその番号",
                instore("P"),
                Slot(7),
                vec![reserved("P"), Slot(7)],
                vec![instore("P"), reserved("P"), Slot(7)],
                true,
            ),
            (
                "店内コード と レジの枠: 新しい番号は拒む",
                instore("P"),
                Slot(7),
                vec![Slot(7)],
                vec![instore("P"), reserved("P"), Slot(7)],
                false,
            ),
            (
                "予約 と レジの枠: 書く前に P への予約がその番号",
                reserved("P"),
                Slot(7),
                vec![reserved("P")],
                vec![reserved("P"), Slot(7)],
                true,
            ),
            (
                "予約 と レジの枠: 新しい予約は拒む",
                reserved("P"),
                Slot(7),
                vec![Slot(7)],
                vec![reserved("P"), Slot(7)],
                false,
            ),
            (
                "別の品どうしの店内コード",
                instore("P"),
                instore("Q"),
                vec![instore("Q")],
                vec![instore("P"), instore("Q")],
                false,
            ),
            (
                "別の品どうしの予約",
                reserved("P"),
                reserved("Q"),
                vec![reserved("Q")],
                vec![reserved("P"), reserved("Q")],
                false,
            ),
            (
                "レジの枠どうし",
                Slot(7),
                Slot(8),
                vec![Slot(7)],
                vec![Slot(7), Slot(8)],
                true,
            ),
        ];
        for (name, a, b, before, after, expected) in &table {
            assert_eq!(allows_pair(a, b, before, after), *expected, "{name}");
            assert_eq!(
                allows_pair(b, a, before, after),
                *expected,
                "{name}（逆順）"
            );
            // 関門は、書込みが作った一致だけを同じ答えで返す
            let state = |held: &Vec<NumberUse>| NumberUses::from([("N".to_string(), held.clone())]);
            let pair_reported = new_violations(&state(before), &state(after))
                .iter()
                .any(|found| (&found.a, &found.b) == (a, b) || (&found.a, &found.b) == (b, a));
            assert_eq!(pair_reported, !*expected, "{name}（関門）");
        }
        // 両方が書く前からあった一致は、許さない組でも関門は返さない（その書込みが作った一致でない）
        let old = NumberUses::from([("N".to_string(), vec![jan("P"), instore("Q")])]);
        assert_eq!(new_violations(&old, &old), vec![]);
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
