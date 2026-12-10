//! 店内コードの発番・衝突検査・割当の照合（30 §4.3、D-188）
//!
//! 形式は `24`＋発番時の部門 2 桁＋仲間 5 桁＋枝番 3 桁＋EAN-13 の検査数字。
//! 採番表の読み書きは `db::instore_code_repo`、ここは規則だけを持つ。

use std::collections::{HashMap, HashSet};

use crate::db::instore_code_repo::{self, NumberHolder, Reservation};
use crate::db::product_repo::{self, Product};
use crate::db::{plu_slot_repo, system_repo, DbConnection};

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

/// CSV の準備の発番の文脈（予約を内容 hash と元行に結び、CSV の中の番号と対象外の外部番号も飛ばす。30 §4.8）
pub(crate) struct CsvIssue<'a> {
    pub content_hash: &'a str,
    pub line_no: i64,
    pub numbers: &'a CsvNumbers<'a>,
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
/// 既に使われている 13 桁（`is_occupied`）は飛ばす。使い切りは原因と対処の文で止める
pub(crate) fn issue(
    conn: &DbConnection,
    department_id: i64,
    group_no: Option<i64>,
    product_code: Option<&str>,
    csv: Option<&CsvIssue<'_>>,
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
        if is_occupied(conn, &instore_code, csv.map(|csv| csv.numbers))? {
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
    let named = |product_code: &str| describe_product(conn, product_code);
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

/// 照合で当たった相手を、利用者に見せる語にする
pub(crate) fn describe_occupant(
    conn: &DbConnection,
    occupant: &NumberOccupant,
) -> Result<String, BizError> {
    Ok(match occupant {
        NumberOccupant::Holder(holder) => describe_holder(conn, holder)?,
        NumberOccupant::CsvRow { line_no, role } => {
            format!("{line_no} 行目の「{}」", column_of(*role))
        }
        NumberOccupant::CsvPair {
            line_no,
            instore_code,
        } => format!("{line_no} 行目の店内コード {instore_code}"),
        NumberOccupant::External => "対象外行の外部番号".to_string(),
    })
}

/// CSV の欄の名（行の文で使う）
pub(crate) fn column_of(role: NumberRole) -> &'static str {
    match role {
        NumberRole::Jan => "JANコード",
        NumberRole::Key => "商品コード",
        NumberRole::Instore => "店内コード",
    }
}

/// 番号の使い方（30 §4.3 の照合の両側）。並びは強さの順で、同じ CSV の中の重なりは強い欄の行で 1 回だけ示す
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum NumberRole {
    /// 元JAN
    Jan,
    /// 不変キー（商品コード）
    Key,
    /// 店内コード
    Instore,
}

/// 番号を使おうとする品（登録する品・再登録する品・CSV の行）
#[derive(Debug, Clone, Copy)]
pub(crate) struct NumberClaim<'a> {
    pub number: &'a str,
    pub role: NumberRole,
    /// 発行先の不変キー（まだ決まらない新しい品は空）
    pub owner: &'a str,
    /// 本人の元JAN
    pub jan: Option<&'a str>,
}

/// CSV の 1 行の番号（空欄は空文字）
#[derive(Debug, Clone, Copy)]
pub(crate) struct CsvRowNumbers<'a> {
    pub line_no: usize,
    pub key: &'a str,
    pub jan: &'a str,
    pub instore: &'a str,
}

/// 同じ CSV の全行の番号（キー・元JAN・店内コードと、店内コードの（仲間、枝番））と、対象外の行の外部番号（30 §4.3・§4.8）
#[derive(Debug, Default)]
pub(crate) struct CsvNumbers<'a> {
    /// 番号 → それを使う（行、欄）
    uses: HashMap<&'a str, Vec<(CsvRowNumbers<'a>, NumberRole)>>,
    /// （仲間、枝番） → その組の店内コードを持つ行
    pairs: HashMap<(i64, i64), Vec<CsvRowNumbers<'a>>>,
    /// キー → 確定に入るその行
    rows: HashMap<&'a str, CsvRowNumbers<'a>>,
    /// キー → CSV にあるが行エラーで確定に入らないその行
    held: HashMap<&'a str, CsvRowNumbers<'a>>,
    /// 確定の対象の行だけか（上書きを選ばなかった重複行は入っていない）
    selected_only: bool,
    external: HashSet<&'a str>,
}

impl<'a> CsvNumbers<'a> {
    pub(crate) fn new(
        rows: impl IntoIterator<Item = CsvRowNumbers<'a>>,
        external: impl IntoIterator<Item = &'a str>,
    ) -> Self {
        let mut numbers = Self {
            external: external.into_iter().collect(),
            ..Self::default()
        };
        for row in rows {
            for (number, role) in [
                (row.key, NumberRole::Key),
                (row.jan, NumberRole::Jan),
                (row.instore, NumberRole::Instore),
            ] {
                if !number.is_empty() {
                    numbers.uses.entry(number).or_default().push((row, role));
                }
            }
            if let Some(pair) = pair_of(row.instore) {
                numbers.pairs.entry(pair).or_default().push(row);
            }
            if !row.key.is_empty() {
                numbers.rows.entry(row.key).or_insert(row);
            }
        }
        numbers
    }

    /// 行エラーで確定に入らない行を分ける（30 §4.3）。その行の上書きは起きないので、その品の番号は DB の今の値で見て、
    /// 同じ元JAN の相手としても CSV に無いものとして扱う。同じ CSV の行どうしの重なりは変えない
    pub(crate) fn hold(mut self, rows: impl IntoIterator<Item = CsvRowNumbers<'a>>) -> Self {
        for row in rows {
            // そのキーの確定に入る行が別にあれば、その行で見る
            let kept_elsewhere = self
                .rows
                .get(row.key)
                .is_some_and(|kept| kept.line_no != row.line_no);
            if row.key.is_empty() || kept_elsewhere {
                continue;
            }
            self.rows.remove(row.key);
            self.held.entry(row.key).or_insert(row);
        }
        self
    }

    /// 確定の対象の行だけを渡したことを記す（確定の TX）。文が、上書きの要る相手の行を名指せるようにする
    pub(crate) fn selected_only(mut self) -> Self {
        self.selected_only = true;
        self
    }

    /// その不変キーの、確定に入る行
    pub(crate) fn row_of_key(&self, key: &str) -> Option<&CsvRowNumbers<'a>> {
        self.rows.get(key)
    }

    /// その不変キーの、行エラーで確定に入らない行の行番号
    pub(crate) fn held_row_of_key(&self, key: &str) -> Option<usize> {
        self.held.get(key).map(|row| row.line_no)
    }

    /// 確定に入れば、その相手との重なりが無くなる行（`occupants` の `jan_stays` の答えを変える、行エラーの行）。
    /// 元JAN の相手は行が別の値へ直すとき、キーの相手は行が元JAN をそのキーの番号にするとき。
    /// 戻り値は（その品の不変キー、行番号）
    pub(crate) fn held_row_clearing<'h>(
        &self,
        holder: &'h NumberHolder,
        number: &str,
    ) -> Option<(&'h str, usize)> {
        let (product_code, stays_now) = match holder {
            NumberHolder::Jan { product_code } => (product_code.as_str(), true),
            NumberHolder::ProductCode { product_code } => (product_code.as_str(), false),
            _ => return None,
        };
        self.held
            .get(product_code)
            .filter(|row| (row.jan == number) != stays_now)
            .map(|row| (product_code, row.line_no))
    }

    /// 確定の対象の行に、その品の行が入っていないか。入っていなければ、同じ元JAN の相手としても、
    /// 元JAN を直す品としても数えていない
    pub(crate) fn is_unselected(&self, product_code: &str) -> bool {
        self.selected_only && !self.rows.contains_key(product_code)
    }

    /// その相手（品の元JAN・キー）の品が、確定の対象の行に入っていなければ、その品の不変キー
    pub(crate) fn unselected_product_of<'h>(&self, holder: &'h NumberHolder) -> Option<&'h str> {
        match holder {
            NumberHolder::Jan { product_code } | NumberHolder::ProductCode { product_code } => {
                Some(product_code.as_str()).filter(|code| self.is_unselected(code))
            }
            _ => None,
        }
    }
}

/// 番号の照合で当たった相手（30 §4.3「行・相手・欄を示す」）
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NumberOccupant {
    /// DB の商品・予約・レジの枠（レジで観測したが記録に無い番号を含む）
    Holder(NumberHolder),
    /// 同じ CSV の行のその欄
    CsvRow { line_no: usize, role: NumberRole },
    /// 同じ CSV のほかの行の店内コード（13 桁は違うが、同じ（仲間、枝番））
    CsvPair {
        line_no: usize,
        instore_code: String,
    },
    /// 対象外の行の外部番号
    External,
}

/// 照合の相手を、許す組の判定に要る形にしたもの
#[derive(Debug, Clone, Copy)]
enum Other {
    /// 品（DB の商品・予約か CSV の行）がその欄で持つ。`own` は本人か
    Use { role: NumberRole, own: bool },
    /// レジの枠
    Slot,
    /// 対象外の行の外部番号（元JAN として扱い、先頭の桁で由来を決めない）
    External,
    /// 同じ（仲間、枝番）の別の店内コード
    Pair,
    /// 同じ CSV が元JAN を別の値へ直す品の、今の元JAN（確定の後はその品の番号でない）
    Corrected,
}

/// レジで観測した番号の記録（`plu_register_snapshot_unrecorded_codes`）を読めないときの文。原因と、店ができる直し方を示す。
/// 記録を作り直すのは全枠照合だけで、同じ締めの SD の読み直しでは照合しない（33 §16.3）
const MSG_OBSERVED_NUMBERS_UNREADABLE: &str = "レジの登録状況の記録の一部を読めないため、番号の重なりを確かめられません。売上データ取込みでレジの SD を読むと、この記録を作り直します。読んでも直らないときは、次の締め（精算）の後にもう一度読んでください。それでも直らないときは、開発の担当へ連絡してください";

/// 登録済みの品のキーで、店内コードとして発行・予約した番号ではないか（30 §4.3 の「先登録品の元JAN キー」。TD-1272）。
/// 番号の形（先頭 24）では決めない。元JAN を直しても品はこのキーを保つ
fn is_first_registered_jan_key(conn: &DbConnection, key: &str) -> Result<bool, BizError> {
    Ok(product_repo::find_by_product_code(conn, key)?.is_some()
        && !instore_code_repo::find_number_holders(conn, key)?
            .iter()
            .any(|holder| matches!(holder, NumberHolder::InstoreCode { .. })))
}

/// 許す組（30 §4.3）。番号の一致を許すかは、ここだけが決める
fn allows(
    conn: &DbConnection,
    claim: &NumberClaim<'_>,
    other: Other,
    has_jan_partner: bool,
) -> Result<bool, BizError> {
    use NumberRole::{Instore, Jan, Key};
    let own_jan = claim.jan == Some(claim.number);
    let reserved_to_owner = || -> Result<bool, BizError> {
        Ok(
            instore_code_repo::find_reservation_by_instore_code(conn, claim.number)?
                .is_some_and(|reservation| reservation.product_code == claim.owner),
        )
    };
    Ok(match (claim.role, other) {
        // 1. 本人: キーと自分の店内コード（キーと自分の元JAN、同じ欄どうしも）。自分の店内コードを元JAN にはできない
        (
            role,
            Other::Use {
                role: held,
                own: true,
            },
        ) => !matches!((role, held), (Jan, Instore) | (Instore, Jan)),
        // 2. 元JAN どうし（レジの枠は元JAN としての登録、対象外の外部番号も元JAN）
        (Jan, Other::Use { role: Jan, .. } | Other::Slot | Other::External) => true,
        // 3. 仲間の元JAN と先登録品の元JAN キー（TD-1272）。相手のキーは、その番号を元JAN に持つ仲間が今いるときだけ
        (Jan, Other::Use { role: Key, .. }) => has_jan_partner,
        (Key, Other::Use { role: Jan, .. } | Other::External) => {
            own_jan || is_first_registered_jan_key(conn, claim.owner)?
        }
        // 4. 本人の旧い枠（同じキーの登録済みの品の上書きだけ）と、本人に予約済みの番号の枠
        (Key, Other::Slot) => {
            own_jan
                || reserved_to_owner()?
                || product_repo::find_by_product_code(conn, claim.owner)?.is_some()
        }
        (Instore, Other::Slot) => reserved_to_owner()?,
        // 5. 同じ CSV が直して外す元JAN（TD-1274）。その品の新しい元JAN は、CSV の行として照合する
        (_, Other::Corrected) => true,
        _ => false,
    })
}

/// `claim.number` を今使っている相手を全部挙げる（対象外の外部番号、同じ CSV の行、DB の順）
fn occupants(
    conn: &DbConnection,
    claim: &NumberClaim<'_>,
    csv: Option<(&CsvNumbers<'_>, &CsvRowNumbers<'_>)>,
) -> Result<Vec<(NumberOccupant, Other)>, BizError> {
    let mut found = Vec::new();
    if let Some((numbers, row)) = csv {
        if numbers.external.contains(claim.number) {
            found.push((NumberOccupant::External, Other::External));
        }
        // 行は（元行、キー）で見分ける（wire の行は元行が重なりうる）
        let same_row =
            |other: &CsvRowNumbers<'_>| other.line_no == row.line_no && other.key == row.key;
        for (other, role) in numbers.uses.get(claim.number).into_iter().flatten() {
            // 自分自身と、より強い欄（その行の側で示す）は相手にしない
            if (same_row(other) && *role == claim.role) || *role > claim.role {
                continue;
            }
            let own = same_row(other) || (!other.key.is_empty() && other.key == claim.owner);
            found.push((
                NumberOccupant::CsvRow {
                    line_no: other.line_no,
                    role: *role,
                },
                Other::Use { role: *role, own },
            ));
        }
        if claim.role == NumberRole::Instore {
            let same_pair = pair_of(claim.number).and_then(|pair| numbers.pairs.get(&pair));
            for other in same_pair.into_iter().flatten() {
                if !same_row(other) && other.instore != claim.number {
                    found.push((
                        NumberOccupant::CsvPair {
                            line_no: other.line_no,
                            instore_code: other.instore.to_string(),
                        },
                        Other::Pair,
                    ));
                }
            }
        }
    }
    let mut holders = instore_code_repo::find_number_holders(conn, claim.number)?;
    // レジで観測したが記録に無い番号（全枠照合が残す。33 §16.3）も、レジの枠として相手にする
    for memory_no in plu_slot_repo::find_unrecorded_memory_nos(conn, claim.number)?
        .ok_or_else(|| BizError::ValidationFailed(MSG_OBSERVED_NUMBERS_UNREADABLE.to_string()))?
    {
        let holder = NumberHolder::PluSlot { memory_no };
        if !holders.contains(&holder) {
            holders.push(holder);
        }
    }
    // その品の元JAN が、確定の後もこの番号か。同じ CSV に確定に入る行がある品は行の値で見る（上書きは元JAN を行の値にする。
    // TD-1274）。行が無いか、確定に入らない行（`CsvNumbers::hold`）だけなら DB の今の値
    let jan_stays = |key: &str| match csv.and_then(|(numbers, _)| numbers.row_of_key(key)) {
        Some(row) => row.jan == claim.number,
        None => holders.iter().any(
            |holder| matches!(holder, NumberHolder::Jan { product_code } if product_code == key),
        ),
    };
    for holder in &holders {
        let other = match holder {
            NumberHolder::Jan { product_code } if !jan_stays(product_code) => Other::Corrected,
            NumberHolder::Jan { product_code } => Other::Use {
                role: NumberRole::Jan,
                own: product_code == claim.owner,
            },
            // 自分の元JAN と同じ番号のキー（通常の単独品）は、元JAN の側で 1 回だけ見る
            NumberHolder::ProductCode { product_code } if jan_stays(product_code) => continue,
            NumberHolder::ProductCode { product_code } => Other::Use {
                role: NumberRole::Key,
                own: product_code == claim.owner,
            },
            NumberHolder::InstoreCode { product_code } => Other::Use {
                role: NumberRole::Instore,
                own: product_code == claim.owner,
            },
            NumberHolder::PluSlot { .. } => Other::Slot,
        };
        found.push((NumberOccupant::Holder(holder.clone()), other));
    }
    Ok(found)
}

/// 番号の占有の照合（30 §4.3）: `claim` の品がその番号をその欄で使ってよいかを、13 桁全体で確かめる。
/// 相手は、DB の商品キー・元JAN・店内コード・予約（廃番・準備だけを含む）・レジの枠（記録と、観測したが記録に無い番号）と、
/// `csv` を渡せば同じ CSV の全行・対象外の外部番号。フォームの登録・色追加・再登録、CSV の準備・preview・確定が呼ぶ。
/// 同じ CSV が上書きで元JAN を変える品は、DB の今の値でなく確定の後の値（CSV の行）で相手にする（TD-1274）。
/// 許す組（`allows`）に当たらない相手を全部返す（対象外の外部番号、同じ CSV の行、DB の順）
pub(crate) fn find_conflicts(
    conn: &DbConnection,
    claim: &NumberClaim<'_>,
    csv: Option<(&CsvNumbers<'_>, &CsvRowNumbers<'_>)>,
) -> Result<Vec<NumberOccupant>, BizError> {
    let found = occupants(conn, claim, csv)?;
    // 今その番号を元JAN に持つ品（仲間）がいるか。DB の今の値で見て、同じ CSV が直して外す品も数える
    // （確定の後の値だけで数えると、元JAN の入れ替えと、直した品の今の元JAN を新しい品が取る取込みが止まる）
    let has_jan_partner = found
        .iter()
        .any(|(occupant, _)| matches!(occupant, NumberOccupant::Holder(NumberHolder::Jan { .. })));
    let mut conflicts = Vec::new();
    for (occupant, other) in found {
        if !allows(conn, claim, other, has_jan_partner)? {
            conflicts.push(occupant);
        }
    }
    Ok(conflicts)
}

/// その番号を誰かが使っているか（新しい発番は占有を飛ばす。30 §4.3）。相手は `find_conflicts` と同じ 1 つの一覧
fn is_occupied(
    conn: &DbConnection,
    number: &str,
    csv: Option<&CsvNumbers<'_>>,
) -> Result<bool, BizError> {
    // まだどの行のものでもない番号として見る（店内コードの欄は、CSV のどの欄の使用も相手にする）。
    // 同じ CSV が直して外す元JAN も飛ばす（準備の時点ではまだ DB にあり、確定されるとは限らない）
    let claim = NumberClaim {
        number,
        role: NumberRole::Instore,
        owner: "",
        jan: None,
    };
    let no_row = CsvRowNumbers {
        line_no: usize::MAX,
        key: "",
        jan: "",
        instore: "",
    };
    Ok(!occupants(conn, &claim, csv.map(|numbers| (numbers, &no_row)))?.is_empty())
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
