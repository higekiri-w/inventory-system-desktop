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
        let Some((group_no, branch_no)) = pair_of(code).filter(|_| valid_issue_department(code))
        else {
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

const ISSUE_DEPARTMENTS: std::ops::RangeInclusive<i64> = 1..=21;

fn is_instore_ean13(code: &str) -> bool {
    code.len() == 13 && code.starts_with("24") && jan_code::validate(code).is_ok()
}

/// 店内コードの部門は発番時のもの。現在の所属部門とは照合しない（30 §4.3）。
fn valid_issue_department(code: &str) -> bool {
    code.get(2..4)
        .and_then(|digits| digits.parse::<i64>().ok())
        .is_some_and(|id| ISSUE_DEPARTMENTS.contains(&id))
}

pub(crate) fn is_instore_code_shape(code: &str) -> bool {
    is_instore_ean13(code) && valid_issue_department(code)
}

/// 部門・仲間・枝番から 13 桁を組み立てる（検査数字は BIZ の JAN 検証と同じ計算）
fn compose(department_id: i64, group_no: i64, branch_no: i64) -> String {
    let body = format!("24{department_id:02}{group_no:05}{branch_no:03}");
    let check = jan_code::ean13_check_digit(&body);
    format!("{body}{check}")
}

/// 部門が範囲外でも（仲間、枝番）の衝突は調べる。割当・回復には発番時の部門の検査も要る（30 §4.3）。
pub(crate) fn pair_of(instore_code: &str) -> Option<(i64, i64)> {
    if !is_instore_ean13(instore_code) {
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
            if !is_instore_code_shape(&reserved.instore_code) {
                return Err(BizError::ValidationFailed(format!(
                    "商品 {key} に予約した店内コード {} が正しい番号ではありません。開発の担当へ連絡してください",
                    reserved.instore_code
                )));
            }
            return Ok(reserved);
        }
    }
    if !ISSUE_DEPARTMENTS.contains(&department_id) {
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
        // 準備だけの品は products にまだ無い。別の品へ発行しても先の写しを確定できるよう、
        // 予約済みの別番号の発行先と重なる候補を飛ばす（30 §4.3）。
        if occupied.contains_key(&instore_code)
            || instore_code_repo::find_reservation_by_product_code(conn, &instore_code)?.is_some()
        {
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
    /// 部門の違う別の番号が同じ（仲間、枝番）を使っている
    PairTaken { holder: String, other: String },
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
    // 単独の拒否では、同じ組の別番号も従来どおり付替えとして返す。
    Ok(assignment_refusals(conn, key, code)?
        .into_iter()
        .next()
        .map(|reason| match reason {
            CodeRefusal::PairTaken { holder, .. } => CodeRefusal::Moved { holder },
            reason => reason,
        }))
}

/// CSV は持込み先と持込み元の両方を示す。同じ品の同じ割当と予約は 1 件（30 §4.3）。
pub(super) fn assignment_refusals(
    conn: &DbConnection,
    key: &str,
    code: &str,
) -> Result<Vec<CodeRefusal>, BizError> {
    use CodeRefusal::{BadShape, Moved, PairTaken, Reissued};
    let mut reasons = Vec::new();
    let mut add = |reason| {
        if !reasons.contains(&reason) {
            reasons.push(reason);
        }
    };
    let pair = pair_of(code);
    if pair.is_none() || !valid_issue_department(code) {
        add(BadShape);
    }
    if let Some(reservation) = instore_code_repo::find_reservation_by_instore_code(conn, code)? {
        if reservation.product_code != key {
            add(Moved {
                holder: reservation.product_code,
            });
        }
    }
    if let Some((group_no, branch_no)) = pair {
        if let Some(reservation) =
            instore_code_repo::find_reservation_by_pair(conn, group_no, branch_no)?
        {
            let Reservation {
                product_code: holder,
                instore_code: other,
                ..
            } = reservation;
            if other != code {
                add(if holder == key {
                    Reissued { other }
                } else {
                    PairTaken { holder, other }
                });
            }
        }
    }
    // 商品と予約が食い違う場合も、片方で他方を隠さない。
    let assigned =
        product_repo::find_by_product_code(conn, key)?.and_then(|found| found.product.instore_code);
    let reserved = instore_code_repo::find_reservation_by_product_code(conn, key)?
        .map(|reservation| reservation.instore_code);
    for other in [assigned, reserved].into_iter().flatten() {
        if other != code {
            add(Reissued { other });
        }
    }
    if let Some(holder) = instore_code_repo::find_product_code_by_instore_code(conn, code)? {
        if holder != key {
            add(Moved { holder });
        }
    }
    Ok(reasons)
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
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) enum SalesNumberLookup {
    /// 固有番号は照合済みの 1 品、共有元JAN は候補の集合、該当なしは空
    Products(Vec<Product>),
    /// 店内コードの割当を渡せない（元JAN の検索で救済しない）
    Refused(AssignmentRefusal),
}

/// 販売番号から商品を引く。店内コードの予約・割当を先に照合し、どちらにも無いときだけ元JAN で候補を引く（30 §4.3）
#[cfg_attr(not(test), expect(dead_code))]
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

/// 店内コードの表とラベルから除く理由（30 §4.3、41 §17.6）
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum InstoreBarcodeExcludedReason {
    /// 店内コードが無く、有効な元JAN を別の品と共有する（番号入りCSV の準備で番号が付く）
    NoInstoreCode,
    /// 店内コードが無く、有効な元JAN を共有しない（元JAN で売る品）
    Standalone,
    /// 商品も同じキーの予約も無い
    ProductMissing,
    /// 番号とキーの割当を照合できない（`assignment` に原因）
    AssignmentMismatch,
    /// 店内コードの形が正しくないか、店内コードが無く元JAN が販売番号に使えない
    InvalidNumber,
}

/// 照合できた品（表とラベルに刷る）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct InstoreBarcodeVerified {
    pub product_code: String,
    pub name: String,
    pub original_jan: Option<String>,
    pub instore_code: String,
}

/// 除く品。品名が無いのは商品の無いキーだけ。`assignment` は `AssignmentMismatch` だけが持つ
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct InstoreBarcodeExcluded {
    pub product_code: String,
    pub name: Option<String>,
    pub original_jan: Option<String>,
    pub instore_code: Option<String>,
    pub reason: InstoreBarcodeExcludedReason,
    pub assignment: Option<AssignmentRefusal>,
}

/// 表とラベルの読取りの結果（41 §17.6）。`verified` は元JAN の仲間ごと（元JAN の順、仲間の中は商品コードの順）、
/// その後に元JAN の無い品を商品コードの順。`excluded` は入力の順
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct InstoreBarcodes {
    pub verified: Vec<InstoreBarcodeVerified>,
    pub excluded: Vec<InstoreBarcodeExcluded>,
}

/// 選んだ品の店内コードを照合して、表とラベルに刷る品と除く品に分ける（30 §4.3）。読むだけで、採番も予約もしない
pub(crate) fn get_instore_barcodes(
    conn: &DbConnection,
    product_codes: &[String],
) -> Result<InstoreBarcodes, BizError> {
    if product_codes.is_empty() {
        return Err(BizError::ValidationFailed(
            "印刷する品を選んでください".to_string(),
        ));
    }
    let mut seen = std::collections::HashSet::new();
    if let Some(twice) = product_codes.iter().find(|key| !seen.insert(key.as_str())) {
        return Err(BizError::ValidationFailed(format!(
            "同じ品（{twice}）が 2 回選ばれています。選び直してください"
        )));
    }
    let mut verified = Vec::new();
    let mut excluded = Vec::new();
    use InstoreBarcodeExcludedReason as R;
    for key in product_codes {
        let product = product_repo::find_by_product_code(conn, key)?.map(|found| found.product);
        let name = product.as_ref().map(|p| p.name.clone());
        let original_jan = product.as_ref().and_then(|p| p.jan_code.clone());
        let mut exclude = |reason, instore_code, assignment| {
            excluded.push(InstoreBarcodeExcluded {
                product_code: key.clone(),
                name: name.clone(),
                original_jan: original_jan.clone(),
                instore_code,
                reason,
                assignment,
            })
        };
        let number = match product.map(|p| p.instore_code) {
            // 店内コードが無ければ今の販売番号は元JAN。番号として使えるかを、共有の判定より先に見る
            Some(None) => {
                let reason = match original_jan.as_deref() {
                    Some(jan) if is_valid_sales_number(jan) => {
                        let shared = product_repo::find_by_jan_code(conn, jan)?
                            .iter()
                            .any(|other| &other.product_code != key);
                        if shared {
                            R::NoInstoreCode
                        } else {
                            R::Standalone
                        }
                    }
                    _ => R::InvalidNumber,
                };
                exclude(reason, None, None);
                continue;
            }
            Some(Some(number)) => number,
            None => match instore_code_repo::find_reservation_by_product_code(conn, key)? {
                Some(reservation) => reservation.instore_code,
                None => {
                    exclude(R::ProductMissing, None, None);
                    continue;
                }
            },
        };
        if let Some(refusal) = check_instore_assignment(conn, key, &number)? {
            exclude(R::AssignmentMismatch, Some(number), Some(refusal));
            continue;
        }
        // DB の CHECK は検査数字・部門・仲間番号・枝番を見ない。今の所属部門とは照らさない
        if !is_instore_code_shape(&number) || pair_of(&number).is_none() {
            exclude(R::InvalidNumber, Some(number), None);
            continue;
        }
        // 割当の照合は商品の欠落を拒むので、ここでは品名がある
        let Some(name) = name.clone() else {
            exclude(R::ProductMissing, Some(number), None);
            continue;
        };
        verified.push(InstoreBarcodeVerified {
            product_code: key.clone(),
            name,
            original_jan,
            instore_code: number,
        });
    }
    verified.sort_by(|a, b| {
        (a.original_jan.is_none(), &a.original_jan, &a.product_code).cmp(&(
            b.original_jan.is_none(),
            &b.original_jan,
            &b.product_code,
        ))
    });
    Ok(InstoreBarcodes { verified, excluded })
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
    fn test_allocation_req104_assignment_checks_both_records_and_keeps_single_reason() {
        // REQ-104 / 30 §4.3: 商品と予約の一方が持込み値と同じでも、他方の違いは拒む。
        let (_dir, conn) = setup_test_db();
        assign(&conn, "A", CODE, 1);
        let assigned = compose(1, 2, 1);
        conn.execute(
            "UPDATE products SET instore_code=?1 WHERE product_code='A'",
            [&assigned],
        )
        .unwrap();
        for (input, other) in [(&assigned[..], CODE), (CODE, &assigned[..])] {
            assert_eq!(
                assignment_refusals(&conn, "A", input).unwrap(),
                [CodeRefusal::Reissued {
                    other: other.into()
                }]
            );
        }
        assert_eq!(
            assignment_refusal(&conn, "B", &compose(2, 1, 1)).unwrap(),
            Some(CodeRefusal::Moved { holder: "A".into() })
        );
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
        type Row = (
            &'static str,
            NumberUse,
            NumberUse,
            Vec<NumberUse>,
            Vec<NumberUse>,
            bool,
        );
        let table: Vec<Row> = vec![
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

    /// 商品の欄を直に書く（表とラベルの試験。通常の操作で作れない保存値も作る）
    fn set_product(conn: &DbConnection, key: &str, column: &str, value: Option<&str>) {
        conn.execute(
            &format!("UPDATE products SET {column} = ?1 WHERE product_code = ?2"),
            rusqlite::params![value, key],
        )
        .unwrap();
    }

    /// 割当は合うが検査数字だけが違う番号（S-CHECK に入れ、期待にもこの値を使う）
    fn bad_check_code() -> String {
        let mut code = compose(1, 9, 1);
        code.replace_range(12..13, if code.ends_with('0') { "1" } else { "0" });
        code
    }

    /// 表とラベルの試験の DB（Test Plan instore_barcodes の (a)(b)）
    fn seed_barcode_world(conn: &DbConnection) {
        const JAN_SHARED: &str = "4901234567887";
        const JAN_ALONE: &str = "49123456";
        // (a) 同じ元JAN の 2 品と元JAN の無い品。廃番の品とレジの対象外の品
        assign(conn, "A001", &compose(1, 1, 1), 1);
        assign(conn, "A003", &compose(1, 2, 1), 2);
        assign(conn, "A002", &compose(1, 3, 1), 3);
        assign(conn, "A004", &compose(1, 4, 1), 4);
        assign(conn, "A005", &compose(1, 5, 1), 5);
        for (key, name) in [
            ("A001", "毛糸 赤"),
            ("A003", "毛糸 青"),
            ("A002", "ボタン"),
            ("A004", "廃番の品"),
            ("A005", "レジに載せない品"),
        ] {
            set_product(conn, key, "name", Some(name));
        }
        set_product(conn, "A001", "jan_code", Some(JAN_SHARED));
        set_product(conn, "A003", "jan_code", Some(JAN_SHARED));
        set_product(conn, "A004", "is_discontinued", Some("1"));
        set_product(conn, "A005", "plu_target", Some("0"));
        // 別の元JAN の品。商品コードは A001 より前で、元JAN は後（元JAN の順と商品コードの順が逆）
        assign(conn, "A000", &compose(1, 20, 1), 20);
        set_product(conn, "A000", "name", Some("毛糸 緑"));
        set_product(conn, "A000", "jan_code", Some("4912345678904"));

        // (b) 予約だけが残るキー（商品が無い）
        conn.execute(
            "INSERT INTO instore_code_groups (group_no, next_branch_no) VALUES (6, 2)",
            [],
        )
        .unwrap();
        instore_code_repo::insert_reservation(
            conn,
            &Reservation {
                group_no: 6,
                branch_no: 1,
                product_code: "K-RES".to_string(),
                instore_code: compose(1, 6, 1),
            },
            None,
        )
        .unwrap();
        // 店内コードの無い品: 共有する有効な元JAN（相手は廃番）、共有しない有効な元JAN、
        // 8 桁の全桁 0（共有しない）、13 桁の全桁 0（2 品で共有）、元JAN 無し
        for (key, jan_code) in [
            ("N-SHARE", Some("4512345678906")),
            ("N-PARTNER", Some("4512345678906")),
            ("N-ALONE", Some(JAN_ALONE)),
            ("N-ZERO8", Some("00000000")),
            ("N-ZERO13A", Some("0000000000000")),
            ("N-ZERO13B", Some("0000000000000")),
            ("N-NOJAN", None),
        ] {
            seed_product(conn, key);
            set_product(conn, key, "jan_code", jan_code);
        }
        set_product(conn, "N-PARTNER", "is_discontinued", Some("1"));
        // 予約を消した品
        assign(conn, "R-DEL", &compose(1, 7, 1), 7);
        conn.execute(
            "DELETE FROM instore_code_reservations WHERE product_code = 'R-DEL'",
            [],
        )
        .unwrap();
        // 別の品に予約した番号を持つ品
        seed_product(conn, "R-OTHER");
        set_product(conn, "R-OTHER", "instore_code", Some(&compose(1, 8, 1)));
        conn.execute(
            "INSERT INTO instore_code_groups (group_no, next_branch_no) VALUES (8, 2)",
            [],
        )
        .unwrap();
        instore_code_repo::insert_reservation(
            conn,
            &Reservation {
                group_no: 8,
                branch_no: 1,
                product_code: "R-OWNER".to_string(),
                instore_code: compose(1, 8, 1),
            },
            None,
        )
        .unwrap();
        // 割当は合うが形の正しくない番号: 検査数字の違い・部門 22・仲間番号 0・枝番 0
        let bad_check = bad_check_code();
        for (index, (key, code)) in [
            ("S-CHECK", bad_check.as_str()),
            ("S-DEPT22", "2422000010014"),
            ("S-GROUP0", "2401000000010"),
            ("S-BRANCH0", "2401000010002"),
        ]
        .into_iter()
        .enumerate()
        {
            assign(conn, key, code, 10 + index as i64);
        }
    }

    fn excluded_of(
        key: &str,
        name: Option<&str>,
        original_jan: Option<&str>,
        instore_code: Option<&str>,
        reason: InstoreBarcodeExcludedReason,
        assignment: Option<AssignmentRefusal>,
    ) -> InstoreBarcodeExcluded {
        InstoreBarcodeExcluded {
            product_code: key.to_string(),
            name: name.map(str::to_string),
            original_jan: original_jan.map(str::to_string),
            instore_code: instore_code.map(str::to_string),
            reason,
            assignment,
        }
    }

    fn keys(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|key| key.to_string()).collect()
    }

    /// (a)(b) の期待を照らす（(d) は書込みを拒む接続で同じものを呼ぶ）
    fn assert_barcode_world(conn: &DbConnection) {
        use InstoreBarcodeExcludedReason as R;
        // (a) キーの逆の順で渡しても、元JAN の仲間ごと（元JAN の順、仲間の中は商品コードの順）、その後に元JAN の無い品
        let result = get_instore_barcodes(conn, &keys(&["A003", "A002", "A001", "A000"])).unwrap();
        let verified =
            |key: &str, name: &str, jan: Option<&str>, code: String| InstoreBarcodeVerified {
                product_code: key.to_string(),
                name: name.to_string(),
                original_jan: jan.map(str::to_string),
                instore_code: code,
            };
        assert_eq!(
            result.verified,
            [
                verified("A001", "毛糸 赤", Some("4901234567887"), compose(1, 1, 1)),
                verified("A003", "毛糸 青", Some("4901234567887"), compose(1, 2, 1)),
                verified("A000", "毛糸 緑", Some("4912345678904"), compose(1, 20, 1)),
                verified("A002", "ボタン", None, compose(1, 3, 1)),
            ]
        );
        assert!(result.excluded.is_empty());
        // 廃番の品とレジの対象外の品も照合できた側に出る
        let result = get_instore_barcodes(conn, &keys(&["A005", "A004", "A003", "A001"])).unwrap();
        let codes: Vec<&str> = result
            .verified
            .iter()
            .map(|item| item.product_code.as_str())
            .collect();
        assert_eq!(codes, ["A001", "A003", "A004", "A005"]);
        assert!(result.excluded.is_empty());

        // (b) 理由ごとに別の品。除く品は入力の順で、番号と元JAN を落とさない
        let input = [
            "K-RES",
            "K-NONE",
            "N-SHARE",
            "N-ALONE",
            "N-ZERO8",
            "N-ZERO13A",
            "N-ZERO13B",
            "N-NOJAN",
            "R-DEL",
            "R-OTHER",
            "S-CHECK",
            "S-DEPT22",
            "S-GROUP0",
            "S-BRANCH0",
        ];
        let result = get_instore_barcodes(conn, &keys(&input)).unwrap();
        assert!(result.verified.is_empty(), "{:?}", result.verified);
        let name = Some("テスト商品");
        let bad_check = bad_check_code();
        assert_eq!(
            result.excluded,
            [
                excluded_of(
                    "K-RES",
                    None,
                    None,
                    Some(&compose(1, 6, 1)),
                    R::AssignmentMismatch,
                    Some(refusal(
                        AssignmentRefusalReason::ProductMissing,
                        "K-RES",
                        &compose(1, 6, 1)
                    )),
                ),
                excluded_of("K-NONE", None, None, None, R::ProductMissing, None),
                excluded_of(
                    "N-SHARE",
                    name,
                    Some("4512345678906"),
                    None,
                    R::NoInstoreCode,
                    None
                ),
                excluded_of("N-ALONE", name, Some("49123456"), None, R::Standalone, None),
                excluded_of(
                    "N-ZERO8",
                    name,
                    Some("00000000"),
                    None,
                    R::InvalidNumber,
                    None
                ),
                excluded_of(
                    "N-ZERO13A",
                    name,
                    Some("0000000000000"),
                    None,
                    R::InvalidNumber,
                    None
                ),
                excluded_of(
                    "N-ZERO13B",
                    name,
                    Some("0000000000000"),
                    None,
                    R::InvalidNumber,
                    None
                ),
                excluded_of("N-NOJAN", name, None, None, R::InvalidNumber, None),
                excluded_of(
                    "R-DEL",
                    name,
                    None,
                    Some(&compose(1, 7, 1)),
                    R::AssignmentMismatch,
                    Some(refusal(
                        AssignmentRefusalReason::ReservationMissing,
                        "R-DEL",
                        &compose(1, 7, 1)
                    )),
                ),
                excluded_of(
                    "R-OTHER",
                    name,
                    None,
                    Some(&compose(1, 8, 1)),
                    R::AssignmentMismatch,
                    Some(refusal(
                        AssignmentRefusalReason::Mismatch,
                        "R-OTHER",
                        &compose(1, 8, 1)
                    )),
                ),
                excluded_of(
                    "S-CHECK",
                    name,
                    None,
                    Some(&bad_check),
                    R::InvalidNumber,
                    None
                ),
                excluded_of(
                    "S-DEPT22",
                    name,
                    None,
                    Some("2422000010014"),
                    R::InvalidNumber,
                    None
                ),
                excluded_of(
                    "S-GROUP0",
                    name,
                    None,
                    Some("2401000000010"),
                    R::InvalidNumber,
                    None
                ),
                excluded_of(
                    "S-BRANCH0",
                    name,
                    None,
                    Some("2401000010002"),
                    R::InvalidNumber,
                    None
                ),
            ]
        );
        // 品名が空なのは商品の無いキーの 2 つだけ
        let unnamed: Vec<&str> = result
            .excluded
            .iter()
            .filter(|item| item.name.is_none())
            .map(|item| item.product_code.as_str())
            .collect();
        assert_eq!(unnamed, ["K-RES", "K-NONE"]);
    }

    #[test]
    fn test_instore_barcodes_req101_verifies_assignment_and_shape_and_orders_by_original_jan() {
        // REQ-101 / 30 §4.3、41 §17.6（Test Plan instore_barcodes）: 割当と形を照合できた品だけを刷る側に出し、
        // 除く品は理由・番号・元JAN つきで入力の順に返す。元JAN の検査は共有の判定より先（closure r4 の P3-2）
        let (_dir, conn) = setup_test_db();
        seed_barcode_world(&conn);
        // 形の試験の 3 つは検査数字が合う（検査数字だけの検査では通ってしまう番号）
        for code in ["2422000010014", "2401000000010", "2401000010002"] {
            assert!(jan_code::validate(code).is_ok(), "{code}");
        }
        assert_barcode_world(&conn);

        // (c) 空の入力と、同じキーが 2 回ある入力は何も読まずに拒む
        for input in [keys(&[]), keys(&["A001", "A002", "A001"])] {
            assert!(
                matches!(
                    get_instore_barcodes(&conn, &input),
                    Err(BizError::ValidationFailed(_))
                ),
                "{input:?}"
            );
        }

        // (d) 書込みを拒む接続でも同じ結果を得る（刷るたびに番号を振らない。AC4）
        conn.execute_batch("PRAGMA query_only = ON").unwrap();
        assert!(conn
            .execute("DELETE FROM instore_code_reservations", [])
            .is_err());
        assert_barcode_world(&conn);
    }

    // ===== 入口 × 組の表（30 §4.3）=====

    use crate::biz::instore_csv::{list_prepared_instore_csvs, prepare_instore_code_csv};
    use crate::biz::product_service::tests::{
        add_color, default_create_request, instore, jan, make_csv, seed_jan_product, stored,
    };
    use crate::biz::product_service::{
        commit_import, create_product, preview_import, ImportRow, ProductCreateRequest,
        ProductCreateResult, ProductReregisterTarget,
    };
    use crate::db::test_support::dump;
    use serial_test::serial;
    use std::path::Path;

    /// 表のどの入口の試験も同じ DB から始める。番号は全部、合成の値
    struct World {
        /// 元JAN の無い登録済みの品 Q（キー = 店内コード）
        xq: String,
        /// 予約だけ残る品（商品は無い）。再登録の発行先と番号
        xl: String,
        /// 同じく予約だけ残る品で、番号がレジの 218 番の枠にもある
        xl2: String,
        /// 元JAN をキーにした先登録品 S（キー = 元JAN）。色を足したので店内コード `xs` を持ち、仲間が 1 品いる
        ks: String,
        xs: String,
        /// 元JAN をキーにした先登録品（仲間なし）
        ks2: String,
        /// 登録済みの品 R-1 の元JAN
        jr: String,
        /// キーが 13 桁の番号で、元JAN は別の番号の登録済みの品
        knum: String,
        /// レジの 217 番の枠の番号（どの品の番号でもない）
        jslot: String,
        /// レジの 219 番の枠の番号（店内コードの形で、まだ発番していない）
        xslot: String,
    }

    fn set_slot(conn: &DbConnection, memory_no: i64, number: &str) {
        conn.execute(
            "UPDATE plu_slots SET status = 'external', scanning_code = ?2 WHERE memory_no = ?1",
            rusqlite::params![memory_no, number],
        )
        .unwrap();
    }

    fn seed_world(conn: &mut DbConnection) -> World {
        let create = |conn: &mut DbConnection, jan_code: Option<String>| {
            let request = ProductCreateRequest {
                jan_code,
                ..default_create_request()
            };
            create_product(conn, request).unwrap().product_code
        };
        let xq = create(conn, None);
        let (xl, xl2) = (create(conn, None), create(conn, None));
        conn.execute(
            "DELETE FROM products WHERE product_code IN (?1, ?2)",
            [&xl, &xl2],
        )
        .unwrap();
        let ks = create(conn, Some(jan(202)));
        assert_eq!(ks, jan(202), "単独品のキーは入力した元JAN");
        add_color(conn, &ks, 2).unwrap();
        let xs = stored(conn, &ks).instore_code.unwrap();
        let ks2 = create(conn, Some(jan(206)));
        seed_jan_product(conn, "R-1", Some(&jan(201)), false);
        seed_jan_product(conn, &jan(204), Some(&jan(205)), false);
        let world = World {
            xq,
            xl,
            xl2,
            ks,
            xs,
            ks2,
            jr: jan(201),
            knum: jan(204),
            jslot: jan(203),
            xslot: instore(1, 70, 1),
        };
        set_slot(conn, 217, &world.jslot);
        set_slot(conn, 218, &world.xl2);
        set_slot(conn, 219, &world.xslot);
        world
    }

    /// 拒んだ後に前と同じでなければならないもの: 商品・予約・採番位置・再送の記録と、番号入りCSV の一覧
    fn snapshot(
        conn: &DbConnection,
        dir: &Path,
    ) -> (Vec<Vec<Vec<rusqlite::types::Value>>>, Vec<String>) {
        (
            [
                "SELECT * FROM products ORDER BY product_code",
                "SELECT * FROM instore_code_reservations ORDER BY instore_code",
                "SELECT * FROM instore_code_groups ORDER BY group_no",
                "SELECT * FROM instore_code_sequence",
                "SELECT * FROM product_create_requests ORDER BY 1",
            ]
            .map(|sql| dump(conn, sql))
            .into(),
            list_prepared_instore_csvs(dir)
                .unwrap()
                .into_iter()
                .map(|entry| entry.file_name)
                .collect(),
        )
    }

    /// CSV の 1 行（商品コード、JANコード、店内コード、上書きか）
    type Line = (String, String, String, bool);

    fn line(key: &str, jan_code: &str, code: &str) -> Line {
        (
            key.to_string(),
            jan_code.to_string(),
            code.to_string(),
            false,
        )
    }

    fn overwrite(key: &str, jan_code: &str, code: &str) -> Line {
        (
            key.to_string(),
            jan_code.to_string(),
            code.to_string(),
            true,
        )
    }

    fn csv_of(lines: &[Line]) -> Vec<u8> {
        let rows: Vec<String> = lines
            .iter()
            .enumerate()
            .map(|(index, (key, jan_code, code, _))| {
                format!("{key},行{},1,500,300,10,{jan_code},{code}", index + 2)
            })
            .collect();
        make_csv(
            "商品コード,商品名,部門ID,売価,原価,税率,JANコード,店内コード",
            &rows.iter().map(String::as_str).collect::<Vec<_>>(),
        )
    }

    /// 確定が受ける行（preview が返す行と同じ値）と、上書きを選んだ商品コード
    fn wire_of(lines: &[Line]) -> (Vec<ImportRow>, Vec<String>) {
        let filled = |text: &String| Some(text.clone()).filter(|text| !text.is_empty());
        let rows = lines
            .iter()
            .enumerate()
            .map(|(index, (key, jan_code, code, _))| ImportRow {
                line_no: index + 2,
                product_code: key.clone(),
                name: format!("行{}", index + 2),
                department_id: 1,
                selling_price: 500,
                cost_price_centi: 30_000,
                tax_rate: "10".to_string(),
                stock_unit: None,
                initial_stock: None,
                jan_code: filled(jan_code),
                maker_code: None,
                supplier_id: None,
                pos_stock_sync: None,
                plu_target: None,
                instore_code: filled(code),
                warnings: Vec::new(),
            })
            .collect();
        let overwrites = lines
            .iter()
            .filter(|line| line.3)
            .map(|line| line.0.clone())
            .collect();
        (rows, overwrites)
    }

    fn reregister(key: &str, code: &str, jan_code: Option<&str>) -> ProductCreateRequest {
        ProductCreateRequest {
            name: "登録し直す品".to_string(),
            jan_code: jan_code.map(str::to_string),
            reregister: Some(ProductReregisterTarget {
                product_code: key.to_string(),
                instore_code: code.to_string(),
            }),
            ..default_create_request()
        }
    }

    fn create_with_jan(
        conn: &mut DbConnection,
        jan_code: &str,
    ) -> Result<ProductCreateResult, BizError> {
        let request = ProductCreateRequest {
            jan_code: Some(jan_code.to_string()),
            ..default_create_request()
        };
        create_product(conn, request)
    }

    /// 次に発番する番号（部門 `department`、新しい仲間の枝番 1）
    fn next_number(conn: &DbConnection, department: u64) -> String {
        let group: i64 = conn
            .query_row(
                "SELECT next_group_no FROM instore_code_sequence",
                [],
                |row| row.get(0),
            )
            .unwrap();
        instore(department, group as u64, 1)
    }

    #[test]
    #[serial]
    fn test_allocation_req104_invalid_issue_department_cannot_exhaust_groups() {
        // REQ-104 / 30 §4.3・4.9: 部門 1 の行でも、店内コードの発番時の部門は 01〜21 に限る。
        let (dir, mut conn) = setup_test_db();
        let before = snapshot(&conn, dir.path());
        let zero = "2400999990012";
        for code in [zero, &instore(22, 99_999, 1)] {
            let lines = [line("OK", "", ""), line("BAD", "", code)];
            let (rows, overwrites) = wire_of(&lines);
            let result = commit_import(&mut conn, rows, overwrites, "");
            assert_eq!(
                instore_code_repo::next_group_no(&conn).unwrap(),
                1,
                "{result:?}"
            );
            assert!(matches!(
                result, Err(BizError::ValidationFailed(message))
                if message.contains("店内コードが正しい番号ではありません") && message.contains(code)
            ));
            let preview = preview_import(&conn, &csv_of(&lines)).unwrap();
            assert!(!preview.has_number_conflict);
            assert_eq!(preview.valid_rows.len(), 1);
            assert_eq!(preview.error_rows[0].line_no, 3);
            assert_eq!(snapshot(&conn, dir.path()), before);
        }
        // 同じ数字でも元JAN は有効。発番時 21 の番号は所属が 1 でも使える。
        let code = instore(21, 1, 1);
        let (rows, overwrites) = wire_of(&[line("A", "", &code), line("B", zero, "")]);
        commit_import(&mut conn, rows, overwrites, "").unwrap();
        assert_eq!(stored(&conn, "A").instore_code, Some(code));
        assert_eq!(stored(&conn, "B").jan_code.as_deref(), Some(zero));
        let next = create_product(&mut conn, default_create_request()).unwrap();
        assert_eq!(next.product_code, instore(2, 2, 1));
    }

    #[test]
    fn test_restore_assignment_req907_observed_invalid_department_only_applies_restore_skip() {
        // REQ-907 / 33 §16.3: 復元後に観測した部門00の店内コードで仲間番号を使い切らない。
        let (_dir, conn) = setup_test_db();
        let code = "2400999990012";
        seed_jan_product(&conn, "P", None, false);
        conn.execute(
            "UPDATE products SET instore_code=?1 WHERE product_code='P'",
            [code],
        )
        .unwrap();
        resume_issue_after_restore(&conn, &[code.to_string()]).unwrap();
        // 33 §16.3 の復元用の繰上げだけが残る。観測値の仲間 99999 には進めない。
        assert_eq!(instore_code_repo::next_group_no(&conn).unwrap(), 1_001);
        assert!(
            instore_code_repo::find_reservation_by_product_code(&conn, "P")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn test_allocation_req104_invalid_issue_department_keeps_pair_conflicts() {
        // REQ-104 / 30 §4.3: 部門の形式エラーでも、別の行と重なる仲間・枝番を見落とさない。
        let (_dir, conn) = setup_test_db();
        let csv = csv_of(&[
            line("A", "", "2400999990012"),
            line("B", "", &instore(1, 99_999, 1)),
        ]);
        let preview = preview_import(&conn, &csv).unwrap();
        assert!(preview.has_number_conflict);
        assert_eq!(preview.error_rows.len(), 2);
        assert_eq!(preview.error_rows[0].errors.len(), 2);
    }

    #[test]
    fn test_allocation_req101_issue_department_bounds_before_reservation() {
        // REQ-101 / 30 §4.3: 発番時の部門が範囲外なら採番位置を進めず、予約も使わない。
        let (_dir, conn) = setup_test_db();
        for department in [0, 22] {
            assert!(matches!(
                issue(&conn, department, None, None, None, &Default::default()),
                Err(BizError::ValidationFailed(_))
            ));
        }
        assert!(instore_code_repo::read_allocation(&conn)
            .unwrap()
            .is_initial());
        let issued = issue(&conn, 21, None, None, None, &Default::default()).unwrap();
        assert_eq!(issued.instore_code, instore(21, 1, 1));

        assign(&conn, "BAD", &instore(0, 2, 1), 2);
        assert!(matches!(
            issue(&conn, 1, None, Some("BAD"), None, &Default::default()),
            Err(BizError::ValidationFailed(_))
        ));
    }

    #[test]
    #[serial]
    fn test_allocation_req101_color_keeps_min_group_when_reusing_csv_reservation() {
        // REQ-101・REQ-104 / 30 §4.2–4.3: 仲間 1 は再登録待ちのため、単独品の CSV 準備では仲間 2 を予約する。
        let (dir, mut conn) = setup_test_db();
        let lost = issue(&conn, 2, None, None, None, &Default::default()).unwrap();
        let j = jan(207);
        create_with_jan(&mut conn, &j).unwrap();
        let csv = csv_of(&[overwrite(&j, &j, ""), line("", &j, "")]);
        prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap();
        assert_eq!(stored(&conn, &j).instore_code, None);

        let target = reregister(&lost.product_code, &lost.instore_code, Some(&j));
        create_product(&mut conn, target).unwrap();
        let color = add_color(&mut conn, &j, 3).unwrap();
        assert_eq!(
            stored(&conn, &lost.product_code).instore_code,
            Some(instore(2, 1, 1))
        );
        assert_eq!(stored(&conn, &j).instore_code, Some(instore(1, 2, 1)));
        assert_eq!(color.instore_code, Some(instore(3, 1, 2)));
    }

    /// 復元の入口: B（元JAN あり）を登録して控えを取り、色追加で B に店内コード X を発番してから、控えに `alter` を
    /// 加えて（合成。別の系統の控え）戻す。戻り値は「X が B の店内コードとして、相手の使い方と並んで残るか」
    fn restore_keeps_pair(
        alter: fn(&rusqlite::Connection, &str, &str),
        opponent_stays: fn(&DbConnection, &str, &str) -> bool,
    ) -> bool {
        let (dir, mut conn) = setup_test_db();
        let b = create_with_jan(&mut conn, &jan(1)).unwrap().product_code;
        let backup: std::path::PathBuf =
            crate::mnt::backup::create_backup(&conn, &dir.path().join("b"))
                .unwrap()
                .file_path
                .into();
        add_color(&mut conn, &jan(1), 2).unwrap();
        let x = stored(&conn, &b).instore_code.unwrap();
        let backup_conn = rusqlite::Connection::open(&backup).unwrap();
        alter(&backup_conn, &b, &x);
        drop(backup_conn);
        let (conn, _) = crate::mnt::backup::restore_backup(
            conn,
            &backup,
            &dir.path().join("test.db"),
            crate::biz::instore_code::allows_pair,
        )
        .unwrap();
        // 予約は、渡しても渡さなくても残る（71 §71.7 手順 6a の 6）
        assert_eq!(
            instore_code_repo::find_reservation_by_instore_code(&conn, &x)
                .unwrap()
                .map(|reservation| reservation.product_code),
            Some(b.clone())
        );
        stored(&conn, &b).instore_code.as_deref() == Some(x.as_str())
            && opponent_stays(&conn, &b, &x)
    }

    enum Cell<T> {
        /// この入口はこの組を作れない（理由）
        Na(&'static str),
        Run(T),
    }
    use Cell::{Na, Run};

    type FormOp = fn(&mut DbConnection, &World) -> Result<ProductCreateResult, BizError>;
    type PrepareInput = fn(&World) -> (Vec<Line>, String);

    /// 表の 1 行（組）と、入口ごとの操作
    struct Pair {
        name: &'static str,
        /// `allows_pair` に渡す 2 つの使い方と、その番号の書く前・書いた後の使い方（表の答え）
        uses: (NumberUse, NumberUse, Vec<NumberUse>, Vec<NumberUse>),
        register: Cell<FormOp>,
        add_color: Cell<FormOp>,
        reregister: Cell<FormOp>,
        /// CSV の preview と確定（同じ行）
        csv: Cell<fn(&World) -> Vec<Line>>,
        /// 準備と確定で共用する行と対象外番号。`None` なら CSV の行を外部番号なしで準備する
        prepare: Option<PrepareInput>,
        restore: Cell<fn() -> bool>,
        /// 発番の飛ばし: 次に発番する番号を相手に持たせてから発番し、その番号を飛ばしたかを返す
        issue: Cell<fn(&mut DbConnection, &Path) -> bool>,
    }

    fn pair(
        name: &'static str,
        a: NumberUse,
        b: NumberUse,
        before: Vec<NumberUse>,
        after: Vec<NumberUse>,
    ) -> Pair {
        Pair {
            name,
            uses: (a, b, before, after),
            register: Na("登録のキーは入力した元JAN か発番した番号で、この組の新しい側にならない"),
            add_color: Na("色追加は既にある元JAN を足し、番号は発番する"),
            reregister: Na("再登録は、予約の発行先と番号の組しか受けない"),
            csv: Na("通常の preview では対象外番号を受け取らない"),
            prepare: None,
            restore: Na("復元が戻すのは、引き継いだ予約の番号の店内コードだけ"),
            issue: Na("発番が作るのは店内コードと予約だけで、この組の新しい側にならない"),
        }
    }

    /// 新しい品を発番で登録し、`x`（発番の前に読んだ次の番号）を飛ばしたか
    fn issued_skips(conn: &mut DbConnection, x: &str) -> bool {
        create_product(conn, default_create_request())
            .unwrap()
            .product_code
            != x
    }

    fn pairs() -> Vec<Pair> {
        use NumberUse::{External, Instore, Jan, Key, Reserved, Slot};
        let key = |p: &str| Key(p.to_string());
        let jan_of = |p: &str| Jan(p.to_string());
        let code = |p: &str| Instore(p.to_string());
        let reserved = |p: &str| Reserved(p.to_string());
        vec![
            Pair {
                register: Na("同じ元JAN の品がいれば、色追加の確認に入る"),
                add_color: Run(|conn, w| add_color(conn, &w.ks, 2)),
                reregister: Run(|conn, w| create_product(conn, reregister(&w.xl, &w.xl, Some(&w.jr)))),
                csv: Run(|_| {
                    vec![
                        line("N-1", &jan(210), &instore(1, 60, 1)),
                        line("N-2", &jan(210), &instore(1, 60, 2)),
                    ]
                }),
                restore: Na("復元は元JAN を足さない"),
                ..pair(
                    "元JAN と 元JAN",
                    jan_of("P"),
                    jan_of("Q"),
                    vec![jan_of("Q")],
                    vec![jan_of("P"), jan_of("Q")],
                )
            },
            Pair {
                register: Run(|conn, w| create_with_jan(conn, &w.jslot)),
                reregister: Run(|conn, w| create_product(conn, reregister(&w.xl, &w.xl, Some(&w.jslot)))),
                csv: Run(|w| vec![line("N-1", &w.jslot, "")]),
                restore: Na("復元は元JAN を足さない"),
                ..pair(
                    "元JAN と レジの枠",
                    jan_of("P"),
                    Slot(217),
                    vec![Slot(217)],
                    vec![jan_of("P"), Slot(217)],
                )
            },
            Pair {
                prepare: Some(|_| (vec![line("N-1", &jan(211), "")], jan(211))),
                ..pair(
                    "元JAN と 対象外行の外部番号",
                    jan_of("P"),
                    External,
                    vec![],
                    vec![jan_of("P"), External],
                )
            },
            Pair {
                register: Run(|conn, w| create_with_jan(conn, &w.xq)),
                reregister: Run(|conn, w| create_product(conn, reregister(&w.xl, &w.xl, Some(&w.xq)))),
                csv: Run(|w| vec![line("N-1", &w.xq, "")]),
                // TD-1278: 控えの他品 A の元JAN が X。A の元JAN を空にして B に X を渡すので、この組は残らない
                restore: Run(|| {
                    restore_keeps_pair(
                        |backup, _, x| seed_jan_product(backup, "A-1", Some(x), false),
                        |conn, _, x| stored(conn, "A-1").jan_code.as_deref() == Some(x),
                    )
                }),
                issue: Run(|conn, _| {
                    let x = next_number(conn, 2);
                    seed_jan_product(conn, "A-1", Some(&x), false);
                    issued_skips(conn, &x)
                }),
                ..pair(
                    "元JAN と 他品の店内コード・予約",
                    jan_of("P"),
                    code("Q"),
                    vec![code("Q")],
                    vec![jan_of("P"), code("Q")],
                )
            },
            Pair {
                register: Na("元JAN のある登録は発番しない"),
                reregister: Run(|conn, w| create_product(conn, reregister(&w.xl, &w.xl, Some(&w.xl)))),
                csv: Run(|w| vec![overwrite(&w.xq, &w.xq, "")]),
                // 控えの B 自身の元JAN が X。B の元JAN を空にして X を渡すので、この組は残らない
                restore: Run(|| {
                    restore_keeps_pair(
                        |backup, b, x| {
                            backup
                                .execute(
                                    "UPDATE products SET jan_code = ?2 WHERE product_code = ?1",
                                    [b, x],
                                )
                                .unwrap();
                        },
                        |conn, b, x| stored(conn, b).jan_code.as_deref() == Some(x),
                    )
                }),
                ..pair(
                    "元JAN と 本人の店内コード",
                    jan_of("P"),
                    code("P"),
                    vec![code("P")],
                    vec![jan_of("P"), code("P")],
                )
            },
            Pair {
                // 行が持ち込む店内コードと同じ番号を、対象外行が持つ（登録済みの品の番号との一致は、この準備が作らないので見ない）
                prepare: Some(|_| (vec![line("N-1", "", &instore(1, 64, 1))], instore(1, 64, 1))),
                // 準備の発番は、対象外行の外部番号を飛ばす
                issue: Run(|conn, dir| {
                    let x = next_number(conn, 1);
                    prepare_instore_code_csv(conn, dir, &csv_of(&[line("", "", "")]), &x).unwrap();
                    instore_code_repo::find_reservation_by_instore_code(conn, &x)
                        .unwrap()
                        .is_none()
                }),
                ..pair(
                    "対象外行の外部番号 と 店内コード・予約",
                    External,
                    code("P"),
                    vec![],
                    vec![External, code("P"), reserved("P")],
                )
            },
            Pair {
                register: Na("同じ元JAN の品がいれば、色追加の確認に入る"),
                csv: Run(|w| {
                    vec![
                        overwrite("R-1", &w.jr, &instore(1, 61, 1)),
                        line(&w.jr, &w.jr, &instore(1, 61, 2)),
                    ]
                }),
                ..pair(
                    "キー と 他品の元JAN（自分の元JAN も同じ番号）",
                    key("P"),
                    jan_of("Q"),
                    vec![jan_of("Q")],
                    vec![key("P"), jan_of("P"), jan_of("Q")],
                )
            },
            Pair {
                csv: Run(|w| vec![line(&w.jr, &jan(213), "")]),
                ..pair(
                    "キー と 他品の元JAN（新しい品のキー）",
                    key("P"),
                    jan_of("Q"),
                    vec![jan_of("Q")],
                    vec![key("P"), jan_of("Q")],
                )
            },
            Pair {
                add_color: Run(|conn, w| add_color(conn, &w.ks, 2)),
                csv: Run(|w| vec![overwrite(&w.ks, &jan(214), "")]),
                ..pair(
                    "TD-1272: 先登録品の元JAN キー と 仲間の元JAN（先登録品の元JAN を直す）",
                    key("P"),
                    jan_of("Q"),
                    vec![key("P"), jan_of("P"), jan_of("Q")],
                    vec![key("P"), jan_of("Q")],
                )
            },
            Pair {
                csv: Run(|w| vec![overwrite(&w.ks2, &jan(215), ""), line("N-1", &w.ks2, "")]),
                ..pair(
                    "TD-1274: 同じ CSV が元JAN を直し、別の行がその今の元JAN を取る",
                    key("P"),
                    jan_of("Q"),
                    vec![key("P"), jan_of("P")],
                    vec![key("P"), jan_of("Q")],
                )
            },
            Pair {
                prepare: Some(|w| (vec![overwrite(&w.knum, &jan(205), ""), line("N-1", &jan(216), "")], w.knum.clone())),
                ..pair(
                    "キー と 対象外行の外部番号（書く前から居る品）",
                    key("P"),
                    External,
                    vec![key("P")],
                    vec![key("P"), External],
                )
            },
            Pair {
                prepare: Some(|_| (vec![line(&jan(217), &jan(218), "")], jan(217))),
                ..pair(
                    "キー と 対象外行の外部番号（新しい品のキー）",
                    key("P"),
                    External,
                    vec![],
                    vec![key("P"), External],
                )
            },
            Pair {
                register: Run(|conn, w| create_with_jan(conn, &w.xs)),
                csv: Run(|w| vec![line(&w.xs, &jan(219), "")]),
                // 控えの他品 A のキーが X（キーは変えられない）。B に渡さず、予約を残す
                restore: Run(|| {
                    restore_keeps_pair(
                        |backup, _, x| seed_jan_product(backup, x, None, false),
                        |_, _, _| true,
                    )
                }),
                issue: Run(|conn, _| {
                    let x = next_number(conn, 2);
                    seed_jan_product(conn, &x, None, false);
                    issued_skips(conn, &x)
                }),
                ..pair(
                    "キー と 他品の店内コード・予約",
                    key("P"),
                    code("Q"),
                    vec![code("Q")],
                    vec![key("P"), code("Q")],
                )
            },
            Pair {
                register: Run(|conn, _| create_product(conn, default_create_request())),
                add_color: Run(|conn, w| add_color(conn, &w.ks, 2)),
                reregister: Run(|conn, w| create_product(conn, reregister(&w.xl, &w.xl, None))),
                csv: Run(|_| vec![line(&instore(1, 62, 1), "", &instore(1, 62, 1))]),
                restore: Na("キーが店内コードの品は、控えに無ければ欠落品の一覧に残る（番号を戻す先が無い）"),
                issue: Na("発番した番号は、その品のキー・店内コード・予約になる（飛ばさない）"),
                ..pair(
                    "キー と 本人の店内コード・予約",
                    key("P"),
                    code("P"),
                    vec![],
                    vec![key("P"), code("P"), reserved("P")],
                )
            },
            Pair {
                register: Run(|conn, w| create_with_jan(conn, &w.jslot)),
                csv: Run(|w| vec![line(&w.jslot, &w.jslot, "")]),
                ..pair(
                    "キー と レジの枠（自分の元JAN も同じ番号）",
                    key("P"),
                    Slot(217),
                    vec![Slot(217)],
                    vec![key("P"), jan_of("P"), Slot(217)],
                )
            },
            Pair {
                csv: Run(|w| vec![line(&w.jslot, &jan(220), "")]),
                ..pair(
                    "キー と レジの枠（新しい品のキー）",
                    key("P"),
                    Slot(217),
                    vec![Slot(217)],
                    vec![key("P"), Slot(217)],
                )
            },
            Pair {
                reregister: Run(|conn, w| create_product(conn, reregister(&w.xl, &w.xl, None))),
                csv: Run(|w| vec![line(&w.xl, "", &w.xl)]),
                // 控えの B は番号が空。予約のとおり X を戻す
                restore: Run(|| restore_keeps_pair(|_, _, _| (), |_, _, _| true)),
                issue: Na("発番した番号は、その品のキー・店内コード・予約になる（飛ばさない）"),
                ..pair(
                    "店内コード と 本人への予約",
                    code("P"),
                    reserved("P"),
                    vec![reserved("P")],
                    vec![code("P"), reserved("P")],
                )
            },
            Pair {
                reregister: Run(|conn, w| create_product(conn, reregister("OTHER", &w.xl, None))),
                csv: Run(|w| vec![line("N-1", "", &w.xl)]),
                // 控えの他品 A が X を店内コードに持つ。B に渡さず、予約を残す
                restore: Run(|| {
                    restore_keeps_pair(
                        |backup, _, x| {
                            seed_jan_product(backup, "A-1", None, false);
                            backup
                                .execute(
                                    "UPDATE products SET instore_code = ?1 WHERE product_code = 'A-1'",
                                    [x],
                                )
                                .unwrap();
                        },
                        |_, _, _| true,
                    )
                }),
                // 仲間の次の枝番の番号が、別の品に予約済み（採番位置だけが古い）。色追加の発番はその番号を飛ばす
                issue: Run(|conn, _| {
                    let s = jan(202);
                    let (group_no, _) = pair_of(&stored(conn, &s).instore_code.unwrap()).unwrap();
                    let x = instore(2, group_no as u64, 3);
                    let reservation = Reservation {
                        group_no,
                        branch_no: 3,
                        product_code: "OTHER".to_string(),
                        instore_code: x.clone(),
                    };
                    instore_code_repo::insert_reservation(conn, &reservation, None).unwrap();
                    add_color(conn, &s, 2).unwrap().product_code != x
                }),
                ..pair(
                    "店内コード と 他品への予約",
                    code("P"),
                    reserved("Q"),
                    vec![reserved("Q")],
                    vec![code("P"), reserved("Q")],
                )
            },
            Pair {
                reregister: Run(|conn, w| create_product(conn, reregister(&w.xl2, &w.xl2, None))),
                csv: Run(|w| vec![line(&w.xl2, "", &w.xl2)]),
                ..pair(
                    "店内コード・予約 と レジの枠（本人への予約が先にある）",
                    code("P"),
                    Slot(218),
                    vec![reserved("P"), Slot(218)],
                    vec![code("P"), reserved("P"), Slot(218)],
                )
            },
            Pair {
                csv: Run(|w| vec![line("N-1", "", &w.xslot)]),
                issue: Run(|conn, _| {
                    let x = next_number(conn, 2);
                    set_slot(conn, 220, &x);
                    issued_skips(conn, &x)
                }),
                ..pair(
                    "店内コード・予約 と レジの枠（予約が無い）",
                    code("P"),
                    Slot(219),
                    vec![Slot(219)],
                    vec![code("P"), reserved("P"), Slot(219)],
                )
            },
            Pair {
                csv: Run(|_| {
                    vec![
                        line("N-1", "", &instore(1, 63, 1)),
                        line("N-2", "", &instore(1, 63, 1)),
                    ]
                }),
                issue: Run(|conn, _| {
                    let x = next_number(conn, 2);
                    seed_jan_product(conn, "A-1", None, false);
                    conn.execute(
                        "UPDATE products SET instore_code = ?1 WHERE product_code = 'A-1'",
                        [&x],
                    )
                    .unwrap();
                    issued_skips(conn, &x)
                }),
                ..pair(
                    "別の品どうしの店内コード",
                    code("P"),
                    code("Q"),
                    vec![code("Q")],
                    vec![code("P"), code("Q")],
                )
            },
            Pair {
                register: Run(|conn, w| create_with_jan(conn, &w.knum)),
                csv: Na("同じ商品コードの行は、登録済みならその品の上書きの候補で、CSV の中の 2 行なら「CSV内で商品コードが重複しています」の行エラー（番号の検査の前）"),
                ..pair(
                    "別の品どうしのキー",
                    key("P"),
                    key("Q"),
                    vec![key("Q")],
                    vec![key("P"), key("Q")],
                )
            },
        ]
    }

    #[test]
    #[serial]
    fn test_number_entries_req101_req104_req907_every_entry_answers_as_the_pair_table() {
        // REQ-101・REQ-104・REQ-907 / 30 §4.3・§4.8・§4.9、71 §71.7: 入口 × 組の表。入口は、フォームの登録・色追加・再登録、
        // CSV の preview・確定、準備、復元、発番の飛ばし。各マスで、(1) 許す組の表（`allows_pair`）と同じ答え、
        // (2) 拒んだ後は DB・採番位置・番号入りCSV の一覧が前と同じ、(3) 同じ入力の preview と確定、外部番号ありなら準備と確定が同じ答え、を確かめる。
        // その入口が組を作れないマスは「当たらない」と理由を書く。preview は許す組でも DB を変えない
        const ENTRIES: [&str; 8] = [
            "登録",
            "色追加",
            "再登録",
            "preview",
            "確定",
            "準備",
            "復元",
            "発番の飛ばし",
        ];
        let word = |allowed: bool| if allowed { "許す" } else { "拒む" }.to_string();
        // 1 マス: 同じ DB から始め、操作の答えを表と比べ、拒んだら前と同じことを確かめる
        let attempt = |name: &str,
                       entry: &str,
                       expected: bool,
                       op: &dyn Fn(&mut DbConnection, &World, &Path) -> Result<(), String>|
         -> String {
            let (dir, mut conn) = setup_test_db();
            let world = seed_world(&mut conn);
            let before = snapshot(&conn, dir.path());
            let result = op(&mut conn, &world, dir.path());
            assert_eq!(
                result.is_ok(),
                expected,
                "{name} × {entry}: 表の答えと違う（{result:?}）"
            );
            if !expected || entry == "preview" {
                assert_eq!(
                    snapshot(&conn, dir.path()),
                    before,
                    "{name} × {entry}: DB・採番位置・写しの一覧が前と同じ"
                );
            }
            match result {
                Ok(()) => word(true),
                Err(message) => format!("拒む（{message}）"),
            }
        };
        let mut grid = Vec::new();
        for pair in pairs() {
            let (a, b, before, after) = &pair.uses;
            let expected = allows_pair(a, b, before, after);
            let name = pair.name;
            let form = |entry: &str, cell: &Cell<FormOp>| match cell {
                Na(reason) => format!("当たらない（{reason}）"),
                Run(op) => attempt(name, entry, expected, &|conn, world, _| {
                    op(conn, world)
                        .map(|_| ())
                        .map_err(|error| error.to_string())
                }),
            };
            let mut cells = vec![
                form("登録", &pair.register),
                form("色追加", &pair.add_color),
                form("再登録", &pair.reregister),
            ];
            cells.push(match &pair.csv {
                Na(reason) => format!("当たらない（{reason}）"),
                Run(lines) => attempt(name, "preview", expected, &|conn, world, _| {
                    let preview = preview_import(conn, &csv_of(&lines(world))).unwrap();
                    if preview.has_number_conflict {
                        return Err(format!("{:?}", preview.error_rows));
                    }
                    assert!(
                        preview.error_rows.is_empty() && preview.needs_number_lines.is_empty(),
                        "{name}: 許す例は、どの行もそのまま確定に入る（{:?}）",
                        preview.error_rows
                    );
                    Ok(())
                }),
            });
            for entry in ["確定", "準備"] {
                cells.push(match (pair.prepare, &pair.csv) {
                    (None, Na(reason)) => format!("当たらない（{reason}）"),
                    (input, csv) => attempt(name, entry, expected, &|conn, world, dir| {
                        let (lines, external) = match (input, csv) {
                            (Some(input), _) => input(world),
                            (None, Run(lines)) => (lines(world), String::new()),
                            (None, Na(_)) => unreachable!(),
                        };
                        if entry == "準備" {
                            return prepare_instore_code_csv(conn, dir, &csv_of(&lines), &external)
                                .map(|_| ())
                                .map_err(|error| error.to_string());
                        }
                        let (rows, overwrites) = wire_of(&lines);
                        match commit_import(conn, rows, overwrites, &external) {
                            Ok(_) => Ok(()),
                            Err(BizError::ValidationFailed(message)) => Err(message),
                            Err(other) => panic!("{name} × 確定: 文の無い error: {other:?}"),
                        }
                    }),
                });
            }
            cells.push(match &pair.restore {
                Na(reason) => format!("当たらない（{reason}）"),
                Run(restore) => {
                    assert_eq!(restore(), expected, "{name} × 復元: 表の答えと違う");
                    word(expected)
                }
            });
            cells.push(match &pair.issue {
                Na(reason) => format!("当たらない（{reason}）"),
                Run(issue) => {
                    let (dir, mut conn) = setup_test_db();
                    seed_world(&mut conn);
                    assert!(!expected, "{name}: 発番の飛ばしは拒む組だけに当たる");
                    assert!(
                        issue(&mut conn, dir.path()),
                        "{name} × 発番の飛ばし: 飛ばさなかった"
                    );
                    "拒む（飛ばす）".to_string()
                }
            });
            grid.push((name, expected, cells));
        }
        // 報告用の表（`--nocapture` で読む）
        for (name, expected, cells) in &grid {
            println!("■ {name} — 表: {}", word(*expected));
            for (entry, cell) in ENTRIES.iter().zip(cells) {
                println!("  {entry}: {cell}");
            }
        }
        assert_eq!(grid.len(), 22);
        assert!(grid
            .iter()
            .all(|(_, _, cells)| cells.len() == ENTRIES.len()));
    }

    #[test]
    fn test_number_pairs_req101_small_exhaustive_reads_before_only_in_three_places() {
        // REQ-101 / 30 §4.3: 小さい総当たり（使い方 9 種。書く前・書いた後はその全部の部分集合）。
        // (1) 許す組は 2 つの使い方の順によらない (2) 書く前の事実で答えが変わるのは、キーと他品の元JAN・
        // キーと外部番号・キーと枠・店内コードや予約と枠の組だけ (3) 関門は、許さない組のうち両方が書く前からあった
        // もの以外を全部挙げ、何も書かなければ何も挙げない
        use NumberUse::{External, Instore, Jan, Key, Reserved, Slot};
        let p = || "P".to_string();
        let q = || "Q".to_string();
        let universe = [
            Key(p()),
            Key(q()),
            Jan(p()),
            Jan(q()),
            Instore(p()),
            Instore(q()),
            Reserved(p()),
            Slot(1),
            External,
        ];
        let subset = |bits: usize| -> Vec<NumberUse> {
            (0..universe.len())
                .filter(|index| bits & (1 << index) != 0)
                .map(|index| universe[index].clone())
                .collect()
        };
        let reads_before = |a: &NumberUse, b: &NumberUse| {
            let one_way = |a: &NumberUse, b: &NumberUse| match (a, b) {
                (Key(p), Jan(q)) => p != q,
                (Key(_), External | Slot(_)) | (Instore(_) | Reserved(_), Slot(_)) => true,
                _ => false,
            };
            one_way(a, b) || one_way(b, a)
        };
        let all = 1 << universe.len();
        for after_bits in 0..all {
            let after = subset(after_bits);
            for before_bits in 0..all {
                let before = subset(before_bits);
                let mut refused = Vec::new();
                for (i, a) in after.iter().enumerate() {
                    for b in &after[i + 1..] {
                        let allowed = allows_pair(a, b, &before, &after);
                        assert_eq!(allowed, allows_pair(b, a, &before, &after), "{a:?} {b:?}");
                        if !reads_before(a, b) {
                            assert_eq!(allowed, allows_pair(a, b, &[], &after), "{a:?} {b:?}");
                        }
                        if !allowed && !(before.contains(a) && before.contains(b)) {
                            refused.push((a.clone(), b.clone()));
                        }
                    }
                }
                // 関門は 4 回に 1 回だけ比べる（全部の組合せで許す組の性質は見ている）
                if (after_bits + before_bits) % 4 != 0 {
                    continue;
                }
                let uses =
                    |held: &Vec<NumberUse>| NumberUses::from([("N".to_string(), held.clone())]);
                let found: Vec<(NumberUse, NumberUse)> =
                    new_violations(&uses(&before), &uses(&after))
                        .into_iter()
                        .map(|violation| (violation.a, violation.b))
                        .collect();
                assert_eq!(found, refused, "{before:?} -> {after:?}");
                if before_bits == after_bits {
                    assert!(found.is_empty(), "何も書かなければ何も挙げない: {after:?}");
                }
            }
        }
    }

    #[test]
    #[serial]
    fn test_number_entries_req104_small_exhaustive_csv_preview_and_commit_agree_and_keep_invariant()
    {
        // REQ-104 / 30 §4.3・§4.9: 小さい総当たり。商品コード 3 × JANコード 5 × 店内コード 3 の行を、1 行と 2 行の CSV に
        // 全部並べる。(1) preview は DB を変えない (2) preview が番号の衝突を示す CSV は、確定も文で拒んで DB を変えない
        // (3) preview がそのまま確定できると示す CSV は確定でき、書いた後の状態に新しい許されない一致が無い
        let (dir, mut conn) = setup_test_db();
        let w = seed_world(&mut conn);
        let seed_path = dir.path().join("seed.db");
        conn.execute("VACUUM INTO ?1", [seed_path.to_str().unwrap()])
            .unwrap();
        let uses_before = read_number_uses(&conn).unwrap();
        let before = snapshot(&conn, dir.path());
        let keys = ["N-1", w.ks2.as_str(), w.jr.as_str()];
        let fresh = jan(231);
        let jans = [
            "",
            w.jr.as_str(),
            w.ks2.as_str(),
            w.xq.as_str(),
            fresh.as_str(),
        ];
        let codes = ["", &instore(1, 65, 1), w.xl.as_str()];
        let mut rows = Vec::new();
        for key in keys {
            for jan_code in jans {
                for code in codes {
                    // 登録済みの品の行は上書き
                    rows.push((
                        key.to_string(),
                        jan_code.to_string(),
                        code.to_string(),
                        key == w.ks2,
                    ));
                }
            }
        }
        let mut cases: Vec<Vec<Line>> = rows.iter().map(|row| vec![row.clone()]).collect();
        for first in &rows {
            for second in &rows {
                let mut second = second.clone();
                if first.0 == "N-1" && second.0 == "N-1" {
                    second.0 = "N-2".to_string();
                }
                // 同じ商品コードの 2 行は preview の行エラー（「CSV内で商品コードが重複しています」）で、確定に 2 行は入らない
                if first.0 != second.0 {
                    cases.push(vec![first.clone(), second]);
                }
            }
        }
        let (mut refused, mut accepted) = (0, 0);
        for lines in cases {
            let preview = preview_import(&conn, &csv_of(&lines)).unwrap();
            assert_eq!(
                snapshot(&conn, dir.path()),
                before,
                "preview は DB を変えない: {lines:?}"
            );
            let (wire, overwrites) = wire_of(&lines);
            if preview.has_number_conflict {
                match commit_import(&mut conn, wire, overwrites, "") {
                    Err(BizError::ValidationFailed(_)) => {}
                    other => {
                        panic!("preview が衝突を示した CSV を確定が拒まない: {lines:?}: {other:?}")
                    }
                }
                assert_eq!(
                    snapshot(&conn, dir.path()),
                    before,
                    "拒んだ確定は DB を変えない: {lines:?}"
                );
                refused += 1;
            } else if preview.error_rows.is_empty() && preview.needs_number_lines.is_empty() {
                let case_path = dir.path().join("case.db");
                std::fs::copy(&seed_path, &case_path).unwrap();
                let mut case =
                    crate::db::open_existing_database(case_path.to_str().unwrap()).unwrap();
                if let Err(error) = commit_import(&mut case, wire, overwrites, "") {
                    panic!("preview が通した CSV を確定が拒んだ: {lines:?}: {error}");
                }
                let uses_after = read_number_uses(&case).unwrap();
                assert_eq!(
                    new_violations(&uses_before, &uses_after),
                    vec![],
                    "{lines:?}"
                );
                accepted += 1;
            }
        }
        // 空振りしない（どちらの側も十分に通る）
        assert!(
            refused >= 100 && accepted >= 20,
            "拒む {refused} 件・通す {accepted} 件"
        );
        println!("総当たり: 拒む {refused} 件・通す {accepted} 件");
    }
}
