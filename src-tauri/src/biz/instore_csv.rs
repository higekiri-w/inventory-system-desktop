//! 番号入りCSV の準備と、商品 CSV の行の採番の分類（30 §4.8、40 §5.4、D-188）
//!
//! 準備は、要採番行にだけ店内コードを予約し、原本を変えずに写しを `{app_data}/product-csv/` へ保存して
//! 読み戻しで全行を照合してから予約を確定する。preview（30 §4.8）は同じ分類を使う。

use std::collections::{HashMap, HashSet};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::db::instore_code_repo::{self, Reservation};
use crate::db::{DbConnection, DbError};
use crate::io::product_csv_importer::{self, ParsedRow};
use crate::io::{product_csv_store, report_csv_exporter};

use super::{instore_code, product_service, BizError};

pub(super) const COL_PRODUCT_CODE: &str = "商品コード";
pub(super) const COL_JAN: &str = "JANコード";
pub(super) const COL_INSTORE: &str = "店内コード";
const COL_DEPARTMENT: &str = "部門ID";

/// CSV の行の欄の値（列なしと空欄は同じ空文字。列の有無は header で見る）
pub(super) fn field<'a>(row: &'a ParsedRow, column: &str) -> &'a str {
    row.fields
        .get(column)
        .map(String::as_str)
        .unwrap_or_default()
}

/// CSV に載らない既存品と同じ元JAN の仲間に入る行の error。新しい色は商品登録の画面から足せる。
/// 登録済みの品の元JAN を直す行は、修正の画面では元JAN を直せないので、相手の行も CSV に入れて準備からやり直す
pub(super) fn color_outside_csv_message(partner_name: &str, overwrite: bool) -> String {
    format!(
        "同じ元JANの商品「{partner_name}」がこのCSVにありません。{}",
        color_outside_csv_fix(overwrite)
    )
}

/// 相手の行が CSV に無いときの直し方
pub(super) fn color_outside_csv_fix(overwrite: bool) -> &'static str {
    if overwrite {
        "その商品の行もこのCSVに入れて、番号入りCSVの準備からやり直してください"
    } else {
        "この色は商品登録の画面から足してください（そこなら両方に番号が付きます）"
    }
}

/// 準備の結果（保存した写しの名前と、読み戻して照合した行数・バイト列の SHA-256。40 §5.4）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PreparedInstoreCsv {
    pub file_name: String,
    pub row_count: u32,
    pub copy_sha256: String,
}

/// 写しの一覧の 1 件（新しい順。60 §60.3）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PreparedInstoreCsvEntry {
    pub file_name: String,
    /// 作った日時（`YYYY-MM-DD HH:MM:SS`。名前から読めなければ空）
    pub created_at: String,
}

#[cfg(test)]
pub(crate) mod hook {
    use std::cell::RefCell;
    use std::path::Path;

    type AfterSave = Box<dyn Fn(&Path)>;
    thread_local! {
        /// 保存の直後・読み戻しの前に、保存した写しへ手を入れる（読み戻しの照合の試験）
        pub static AFTER_SAVE: RefCell<Option<AfterSave>> = const { RefCell::new(None) };
    }
    pub struct HookGuard;
    impl Drop for HookGuard {
        fn drop(&mut self) {
            AFTER_SAVE.with(|hook| *hook.borrow_mut() = None);
        }
    }
    pub fn after_save(action: impl Fn(&Path) + 'static) -> HookGuard {
        AFTER_SAVE.with(|hook| *hook.borrow_mut() = Some(Box::new(action)));
        HookGuard
    }
}

fn import_error(message: impl Into<String>) -> BizError {
    BizError::ImportError(message.into())
}

/// 写しの中身（header と行）を作る。採番した行は店内コードの欄と、空なら商品コードの欄に番号を入れる
fn copy_table(
    headers: &[String],
    rows: &[ParsedRow],
    assigned: &HashMap<usize, Reservation>,
) -> (Vec<String>, Vec<Vec<String>>) {
    let mut copy_headers = headers.to_vec();
    if !copy_headers.iter().any(|header| header == COL_INSTORE) {
        copy_headers.push(COL_INSTORE.to_string());
    }
    let copy_rows = rows
        .iter()
        .map(|row| {
            copy_headers
                .iter()
                .map(|header| expected_cell(row, header, assigned.get(&row.line_no)).to_string())
                .collect()
        })
        .collect();
    (copy_headers, copy_rows)
}

/// 写しのその欄にあるべき値（採番した欄はその行への割当、ほかは入力のまま）
fn expected_cell<'a>(
    row: &'a ParsedRow,
    header: &str,
    assigned: Option<&'a Reservation>,
) -> &'a str {
    let original = field(row, header);
    match assigned {
        Some(reservation) if header == COL_INSTORE => &reservation.instore_code,
        Some(reservation) if header == COL_PRODUCT_CODE && original.is_empty() => {
            &reservation.product_code
        }
        _ => original,
    }
}

/// 割り当てた番号を入れた行（写しと同じ値。preview の芯に渡す）
fn numbered(
    parsed: &product_csv_importer::ImportParseResult,
    assigned: &HashMap<usize, Reservation>,
) -> product_csv_importer::ImportParseResult {
    let mut numbered = product_csv_importer::ImportParseResult {
        headers: parsed.headers.clone(),
        rows: parsed.rows.clone(),
        parse_errors: Vec::new(),
    };
    for row in &mut numbered.rows {
        if let Some(reservation) = assigned.get(&row.line_no) {
            let key = Some(field(row, COL_PRODUCT_CODE))
                .filter(|key| !key.is_empty())
                .unwrap_or(&reservation.product_code)
                .to_string();
            row.fields.insert(COL_PRODUCT_CODE.to_string(), key);
            row.fields
                .insert(COL_INSTORE.to_string(), reservation.instore_code.clone());
        }
    }
    numbered
}

fn mismatched_lines(parsed: &product_csv_importer::ImportParseResult) -> String {
    parsed
        .parse_errors
        .iter()
        .map(|error| error.line_no.to_string())
        .collect::<Vec<_>>()
        .join("・")
}

/// 保存した写しを CSV として読み戻し、行数と全行の全項目を照合する。列数違いでは欄を推測しない
fn verify_copy(
    copy_bytes: &[u8],
    copy_headers: &[String],
    rows: &[ParsedRow],
    assigned: &HashMap<usize, Reservation>,
) -> Result<(), String> {
    let parsed = product_csv_importer::parse_product_csv(copy_bytes)?;
    if parsed.headers != copy_headers {
        return Err("番号入りCSVを読み戻せません（列が元のCSVと一致しません）".to_string());
    }
    if !parsed.parse_errors.is_empty() {
        return Err(format!(
            "番号入りCSVの {} 行目の列数が見出しと一致しません",
            mismatched_lines(&parsed)
        ));
    }
    if parsed.rows.len() != rows.len() {
        return Err(format!(
            "番号入りCSVの行数（{}）が元のCSV（{}）と一致しません",
            parsed.rows.len(),
            rows.len()
        ));
    }
    for (copy, row) in parsed.rows.iter().zip(rows) {
        for header in copy_headers {
            if field(copy, header) != expected_cell(row, header, assigned.get(&row.line_no)) {
                return Err(format!(
                    "番号入りCSVの {} 行目の「{}」が元のCSVと一致しません",
                    row.line_no, header
                ));
            }
        }
    }
    Ok(())
}

/// 対象外の行の外部番号（元表から 1 行 1 番号で貼った文字列。60 §60.4）を番号の集合にする。
/// 空の行は読み飛ばし、数字でない行は行を示して拒む（先頭の 0 は保つ）
pub(super) fn parse_external_numbers(text: &str) -> Result<HashSet<String>, BizError> {
    let mut numbers = HashSet::new();
    for (index, line) in text.lines().enumerate() {
        let number = line.trim();
        if number.is_empty() {
            continue;
        }
        if !number.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(BizError::ValidationFailed(format!(
                "対象外行の外部番号の {} 行目が数字ではありません: '{number}'。番号だけを 1 行に 1 つずつ入れてください",
                index + 1
            )));
        }
        numbers.insert(number.to_string());
    }
    Ok(numbers)
}

/// 採番前・採番後の番号衝突だけを、画面が確定を止めるエラーで返す（40 §5.4）。
fn reject_conflicts(conflicts: &[(usize, String)]) -> Result<(), BizError> {
    if conflicts.is_empty() {
        return Ok(());
    }
    Err(BizError::ValidationFailedAt {
        field: "file_bytes".to_string(),
        message: conflicts
            .iter()
            .map(|(line_no, message)| format!("{line_no} 行目の{message}"))
            .collect::<Vec<_>>()
            .join("\n"),
    })
}

/// 番号入りCSV を準備する（30 §4.8）。予約を確定してから写しを一覧に載せる。掲載に失敗しても予約は保つ。
/// `external_numbers` は照合だけに使い、写しには出さない
pub(crate) fn prepare_instore_code_csv(
    conn: &mut DbConnection,
    app_data_dir: &Path,
    file_bytes: &[u8],
    external_numbers: &str,
) -> Result<PreparedInstoreCsv, BizError> {
    let external = parse_external_numbers(external_numbers)?;
    let parsed = super::product_service::parse_import_file(file_bytes)?;
    if !parsed.parse_errors.is_empty() {
        return Err(import_error(format!(
            "列の数が合わない行があるため、番号入りCSVを準備できません（{} 行目）。元のCSVを直してからやり直してください",
            mismatched_lines(&parsed)
        )));
    }
    let rows = &parsed.rows;
    let content_hash = format!("{:x}", Sha256::digest(file_bytes));

    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;
    // 1. 前の準備がこの内容の元行に使った予約（新しく発番したものも、キーの予約を使い直したものも）の番号を、
    // 先に行へ入れる（再準備と、確定の後の再準備は同じ写しになる。30 §4.8）
    let mut assigned: HashMap<usize, Reservation> =
        instore_code_repo::list_reservations_by_csv_hash(&tx, &content_hash)?
            .into_iter()
            .filter_map(|(line_no, reservation)| {
                Some((usize::try_from(line_no).ok()?, reservation))
            })
            .collect();
    // 2. 外部番号は写しに出ないので、別の PC で取り込む前にここでも照合する。
    let checked = product_service::preview_parsed(&tx, &numbered(&parsed, &assigned), &external)?;
    reject_conflicts(&checked.conflicts)?;
    // 3. 要採番行に発番する。仲間は、芯が書いた後の状態から読んだ、その元JAN の仲間の最小の番号
    let needed: Vec<&ParsedRow> = rows
        .iter()
        .filter(|row| checked.needed_groups.contains_key(&row.line_no))
        .collect();
    if !needed.is_empty() {
        // 発番待ちなら拒む。確定に入る行が持ち込む（仲間、枝番）より先から発番する（部門の違う同じ組を作らない）
        instore_code::ensure_issue_open(&tx)?;
        let entering = checked.preview.valid_rows.iter().chain(
            checked
                .preview
                .duplicate_rows
                .iter()
                .map(|row| &row.import_row),
        );
        for (group_no, branch_no) in entering.filter_map(|row| {
            instore_code::pair_of(row.instore_code.as_deref().unwrap_or_default())
        }) {
            instore_code_repo::accept_assignment(&tx, group_no, branch_no)?;
        }
    }
    // 発番が飛ばす番号: 今の占有と、この CSV の全行の番号、対象外の行の外部番号（30 §4.3）
    let mut occupied = instore_code::read_number_uses(&tx)?;
    let csv_numbers = rows
        .iter()
        .flat_map(|row| [COL_PRODUCT_CODE, COL_JAN, COL_INSTORE].map(|column| field(row, column)));
    for number in csv_numbers.chain(external.iter().map(String::as_str)) {
        occupied.entry(number.to_string()).or_default();
    }
    let mut jan_groups: HashMap<&str, i64> = HashMap::new();
    // 発番の前に、使い直す予約も含めて元JAN ごとの最小の仲間を決める（行順に依存させない）。
    for row in &needed {
        let jan = field(row, COL_JAN);
        if jan.is_empty() {
            continue;
        }
        let key = field(row, COL_PRODUCT_CODE);
        let reserved = instore_code_repo::find_reservation_by_product_code(&tx, key)?;
        for group in checked.needed_groups[&row.line_no]
            .into_iter()
            .chain(reserved.map(|r| r.group_no))
        {
            let smallest = jan_groups.entry(jan).or_insert(group);
            *smallest = (*smallest).min(group);
        }
    }
    for row in needed {
        let (key, jan) = (field(row, COL_PRODUCT_CODE), field(row, COL_JAN));
        // 行エラーの無い行なので、部門は読める
        let department_id = field(row, COL_DEPARTMENT)
            .parse::<i64>()
            .map_err(|_| import_error(format!("{} 行目の部門IDを読めません", row.line_no)))?;
        let group_no = jan_groups.get(jan).copied();
        // この不変キーに予約済みの番号があれば、発番はそれを返す
        let reservation = instore_code::issue(
            &tx,
            department_id,
            group_no,
            (!key.is_empty()).then_some(key),
            Some((&content_hash, row.line_no as i64)),
            &occupied,
        )?;
        if !jan.is_empty() {
            jan_groups.entry(jan).or_insert(reservation.group_no);
        }
        assigned.insert(row.line_no, reservation);
    }

    let (copy_headers, copy_rows) = copy_table(&parsed.headers, rows, &assigned);
    let copy_bytes = report_csv_exporter::export_csv(&copy_headers, &copy_rows);
    if copy_bytes.len() > crate::constants::CSV_IMPORT_FILE_SIZE_LIMIT {
        return Err(import_error(format!(
            "番号を入れた写しの大きさが上限（{}MB）を超えるため、準備を止めました。今回の写しの保存は 0 件、新規予約は 0 件です",
            crate::constants::CSV_IMPORT_FILE_SIZE_LIMIT_MB
        )));
    }

    // 同じ内容の写しが既にあれば、それを使う（再準備で一覧を増やさない）
    let suffix = format!("-{}.csv", &content_hash[..8]);
    let reusable = product_csv_store::list_prepared_csvs(app_data_dir)
        .ok()
        .into_iter()
        .flatten()
        .find(|file| {
            file.file_name.ends_with(&suffix)
                && product_csv_store::read_prepared_csv(app_data_dir, &file.file_name)
                    .is_ok_and(|bytes| bytes == copy_bytes)
        });
    let (file_name, pending) = match reusable {
        Some(file) => (file.file_name, None),
        None => {
            let file_name = format!(
                "product-csv-{}{suffix}",
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            );
            // 仮の名前で保存する。一覧に載せるのは、全行の照合と予約の確定の後（途中で止まれば drop で消える）
            let pending =
                product_csv_store::save_pending_csv(app_data_dir, &file_name, &copy_bytes)
                    .map_err(|error| {
                        tracing::warn!(%error, "番号入りCSVの保存に失敗");
                        import_error(
                            "番号入りCSVを保存できませんでした。今回は新たに番号を予約していません。PCの空き容量を確かめて、もう一度準備してください",
                        )
                    })?;
            #[cfg(test)]
            hook::AFTER_SAVE.with(|hook| {
                if let Some(action) = hook.borrow().as_ref() {
                    action(pending.path());
                }
            });
            (file_name, Some(pending))
        }
    };

    // 読み戻して全行を照合し、通ってから予約を確定する
    let saved_bytes = match &pending {
        Some(pending) => pending.read(),
        None => product_csv_store::read_prepared_csv(app_data_dir, &file_name),
    };
    let copy_sha256 = saved_bytes
        .map_err(|error| format!("番号入りCSVを読み戻せません: {error}"))
        .and_then(|bytes| {
            verify_copy(&bytes, &copy_headers, rows, &assigned)?;
            Ok(format!("{:x}", Sha256::digest(&bytes)))
        })
        .map_err(|message| {
            import_error(format!(
                "{message}。今回は新たに番号を予約していません。もう一度準備してください"
            ))
        })?;
    // 6. 番号を入れた行をもう一度 preview の芯に通す。要採番行と番号の重なりが 0 件のときだけ予約を確定する
    // （準備した写しは、そのまま確定へ進める）
    let numbered_rows = numbered(&parsed, &assigned);
    let recheck = product_service::preview_parsed(&tx, &numbered_rows, &external)?;
    reject_conflicts(&recheck.conflicts)?;
    if let Some(line_no) = recheck.preview.needs_number_lines.first() {
        return Err(import_error(format!(
            "{line_no} 行目に店内コードを入れられませんでした。今回は新たに番号を予約していません。開発の担当へ連絡してください"
        )));
    }
    tx.commit()
        .map_err(|error| BizError::DatabaseError(DbError::from(error)))?;
    if let Some(pending) = pending {
        pending.publish().map_err(|error| {
            tracing::warn!(%error, "番号入りCSVを一覧に載せられませんでした");
            import_error("番号入りCSVを一覧に保存できませんでした。もう一度準備してください")
        })?;
    }
    Ok(PreparedInstoreCsv {
        file_name,
        row_count: rows.len() as u32,
        copy_sha256,
    })
}

fn store_error(error: std::io::Error) -> BizError {
    match error.kind() {
        std::io::ErrorKind::NotFound => {
            BizError::NotFound("番号入りCSVが見つかりません。一覧を開き直してください".to_string())
        }
        std::io::ErrorKind::InvalidInput => {
            BizError::ValidationFailed("番号入りCSVの名前が不正です".to_string())
        }
        _ => {
            tracing::warn!(%error, "番号入りCSVの読み書きに失敗");
            import_error("番号入りCSVを読み書きできませんでした。もう一度お試しください")
        }
    }
}

/// 準備に成功した写しの一覧（新しい順。60 §60.3）
pub(crate) fn list_prepared_instore_csvs(
    app_data_dir: &Path,
) -> Result<Vec<PreparedInstoreCsvEntry>, BizError> {
    Ok(product_csv_store::list_prepared_csvs(app_data_dir)
        .map_err(store_error)?
        .into_iter()
        .map(|file| PreparedInstoreCsvEntry {
            created_at: created_at_of(&file.file_name).unwrap_or_default(),
            file_name: file.file_name,
        })
        .collect())
}

/// `product-csv-YYYYMMDD-HHMMSS-xxxxxxxx.csv` の日時を表示の形にする
fn created_at_of(file_name: &str) -> Option<String> {
    let stamp = file_name.strip_prefix("product-csv-")?.get(..15)?;
    chrono::NaiveDateTime::parse_from_str(stamp, "%Y%m%d-%H%M%S")
        .ok()
        .map(|at| at.format("%Y-%m-%d %H:%M:%S").to_string())
}

/// 写しのバイト列（選んだ写しの再確認の preview に渡す）
pub(crate) fn read_prepared_instore_csv(
    app_data_dir: &Path,
    file_name: &str,
    expected_sha256: Option<&str>,
) -> Result<Vec<u8>, BizError> {
    let bytes =
        product_csv_store::read_prepared_csv(app_data_dir, file_name).map_err(store_error)?;
    // UI-01c-D20: 準備直後の確認では、照合したバイト列をそのまま preview に渡す。
    if expected_sha256.is_some_and(|hash| hash != format!("{:x}", Sha256::digest(&bytes))) {
        return Err(BizError::ValidationFailedAt {
            field: "expected_sha256".to_string(),
            message: "準備したときとファイルの内容が違います。元のCSVを選び直して、もう一度準備してください。".to_string(),
        });
    }
    Ok(bytes)
}

/// 選んだ写しと同じバイト列を外の保存先へ写す（「USB などへ書き出す」）
pub(crate) fn export_prepared_instore_csv(
    app_data_dir: &Path,
    file_name: &str,
    destination: &Path,
) -> Result<(), BizError> {
    product_csv_store::export_prepared_csv(app_data_dir, file_name, destination)
        .map_err(store_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biz::product_service::tests::{
        add_color, allocation_state, count_rows, import_error_messages, instore, jan, make_csv,
        seed_jan_product, stored,
    };
    use crate::biz::product_service::{commit_import, preview_import};
    use crate::cmd::{CmdError, CmdErrorKind};
    use crate::db::system_repo;
    use crate::db::test_support::setup_test_db;
    use serial_test::serial;
    use std::fs;

    const HEADER: &str = "商品コード,商品名,部門ID,売価,原価,税率,JANコード";

    #[test]
    #[serial]
    fn test_prepared_import_req104_copy_identity_and_recovery() {
        // UI-01c-D20: 準備と自動表示の間に、同名・同じ行数でも別の写しなら拒む。
        let (dir, mut conn) = setup_test_db();
        let root = dir.path();
        let csv = make_csv(HEADER, &[",RED,1,500,300,10,"]);
        let first = prepare_instore_code_csv(&mut conn, root, &csv, "").unwrap();
        let expected = Some(first.copy_sha256.as_str());
        let bytes = read_prepared_instore_csv(root, &first.file_name, expected).unwrap();
        assert_eq!(first.copy_sha256, format!("{:x}", Sha256::digest(&bytes)));
        let state = allocation_state(&conn);
        let folder = root.join("product-csv");
        let path = folder.join(&first.file_name);
        let changed = String::from_utf8(bytes).unwrap().replace("RED", "BLUE");
        fs::write(&path, &changed).unwrap();
        for hash in [expected, Some("bad"), expected] {
            assert!(matches!(
                read_prepared_instore_csv(root, &first.file_name, hash),
                Err(BizError::ValidationFailedAt {field, ..}) if field == "expected_sha256"
            ));
        }
        assert_eq!(
            read_prepared_instore_csv(root, &first.file_name, None).unwrap(),
            changed.as_bytes()
        );
        // 時刻は固定せず、差し替えた写しの日時を過去にして同秒の名前衝突だけを避ける。
        let old = folder.join(format!(
            "product-csv-20000101-000000-{}",
            first.file_name.rsplit('-').next().unwrap()
        ));
        fs::rename(path, &old).unwrap();
        let again = prepare_instore_code_csv(&mut conn, root, &csv, "").unwrap();
        assert_eq!(again.copy_sha256, first.copy_sha256);
        read_prepared_instore_csv(root, &again.file_name, expected).unwrap();
        assert_eq!(fs::read(old).unwrap(), changed.as_bytes());
        assert_eq!(allocation_state(&conn), state);
        assert_eq!(listed(root).len(), 2);
    }

    #[test]
    #[serial]
    fn test_prepared_import_req104_direct_commit_numberless_correction() {
        // UI-01c-D20: 番号なしと共有 JAN のキーなし行。予約は元の内容と行に結び付く。
        let (dir, mut conn) = setup_test_db();
        let root = dir.path();
        let shared = jan(51);
        let input = |price| {
            make_csv(
                HEADER,
                &[
                    &format!(",番号なし,1,{price},300,10,"),
                    &format!(",赤,1,500,300,10,{shared}"),
                    &format!(",青,1,500,300,10,{shared}"),
                ],
            )
        };
        let first = prepare_instore_code_csv(&mut conn, root, &input(500), "").unwrap();
        assert_eq!(reservations(&conn), 3);
        assert_eq!(
            first,
            prepare_instore_code_csv(&mut conn, root, &input(500), "").unwrap()
        );
        let other = prepare_instore_code_csv(&mut conn, root, &input(600), "").unwrap();
        assert_eq!(reservations(&conn), 6);
        let previous = copy_rows(root, &first.file_name);
        for (a, b) in previous.iter().zip(copy_rows(root, &other.file_name)) {
            assert_ne!(a.3, b.3);
        }
        let original =
            read_prepared_instore_csv(root, &first.file_name, Some(&first.copy_sha256)).unwrap();
        let corrected = String::from_utf8(original)
            .unwrap()
            .replace("番号なし,1,500", "番号なし,1,600");
        assert!(corrected.contains("番号なし,1,600"));
        let copy = prepare_instore_code_csv(&mut conn, root, corrected.as_bytes(), "").unwrap();
        assert_eq!(copy_rows(root, &copy.file_name), previous);
        assert_eq!(reservations(&conn), 6);
        let (new_dir, mut other_db) = setup_test_db();
        let imported =
            prepare_instore_code_csv(&mut other_db, new_dir.path(), corrected.as_bytes(), "")
                .unwrap();
        assert_eq!(reservations(&other_db), 0);
        assert_eq!(copy_rows(new_dir.path(), &imported.file_name), previous);
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_corrected_csv_prepared_before_commit_keeps_numbers_after_commit() {
        // REQ-104 / 30 §4.8 の①（BIZ-01-D13、TD-1307）: 確定の前にも準備した訂正版は、キーの予約を使い直した行の
        // 対応も残す。写しを確定した後に訂正版と元の CSV を準備し直すと、どちらも最初と同じ番号の同じ写しを返す
        let (dir, mut conn) = setup_test_db();
        let j = jan(167);
        let independent = instore(1, 7, 1);
        let make = |name: &str| {
            make_csv(
                &format!("{HEADER},店内コード"),
                &[
                    &format!("N-1,{name},1,500,300,10,{j},"),
                    &format!("N-2,第二色,1,500,300,10,{j},"),
                    &format!("N-3,既に番号のある品,1,500,300,10,,{independent}"),
                ],
            )
        };
        let (a, b) = (make("訂正前"), make("訂正後"));
        let first_a = prepare_instore_code_csv(&mut conn, dir.path(), &a, "").unwrap();
        let first_b = prepare_instore_code_csv(&mut conn, dir.path(), &b, "").unwrap();
        let bytes_of = |file_name: &str| read_prepared_instore_csv(dir.path(), file_name, None);
        let (copy_a, copy_b) = (
            bytes_of(&first_a.file_name).unwrap(),
            bytes_of(&first_b.file_name).unwrap(),
        );
        // A の準備は、N-3 が持ち込む（仲間 7、枝番 1）より先の仲間から N-1・N-2 に発番する（30 §4.8 の④）。
        // B の写しには、その予約の番号が入る（予約は増えない）
        let numbers: Vec<String> = copy_rows(dir.path(), &first_a.file_name)
            .into_iter()
            .map(|row| row.3)
            .collect();
        assert_eq!(
            numbers,
            [instore(1, 8, 1), instore(1, 8, 2), independent.clone()]
        );
        assert_eq!(
            copy_rows(dir.path(), &first_b.file_name)
                .into_iter()
                .map(|row| row.3)
                .collect::<Vec<_>>(),
            numbers
        );
        assert_eq!(reservations(&conn), 2);

        // B の写しを確定する: 3 品の店内コードが写しの番号になり、N-3 の予約が足される（30 §4.9 手順 2）
        let preview = preview_import(&conn, &copy_b).unwrap();
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        let created = commit_import(&mut conn, preview.valid_rows, vec![], "").unwrap();
        assert_eq!(created.created_count, 3);
        let codes: Vec<Option<String>> = ["N-1", "N-2", "N-3"]
            .map(|code| stored(&conn, code).instore_code)
            .into();
        assert_eq!(codes, numbers.iter().cloned().map(Some).collect::<Vec<_>>());
        assert_eq!(reservations(&conn), 3);
        let state = (
            listed(dir.path()).len(),
            reservations(&conn),
            next_group(&conn),
        );
        assert_eq!(state.0, 2);

        // 確定の後に B を準備し直すと、N-1・N-2 の欄に同じ番号が入る。まず別の保存先で番号だけを見る
        // （番号が違うと、同じ保存先では同じ秒の同じ名前になり、番号を比べる前に掲載の失敗で落ちる）
        let other_store = tempfile::tempdir().unwrap();
        let elsewhere = prepare_instore_code_csv(&mut conn, other_store.path(), &b, "").unwrap();
        assert_eq!(
            copy_rows(other_store.path(), &elsewhere.file_name)
                .into_iter()
                .map(|row| row.3)
                .collect::<Vec<_>>(),
            numbers
        );
        // 同じ保存先に B、続けて A を準備し直す。返る写しは、ファイル名も全 byte も最初の写しと同じ
        let again_b = prepare_instore_code_csv(&mut conn, dir.path(), &b, "").unwrap();
        assert_eq!(bytes_of(&again_b.file_name).unwrap(), copy_b);
        assert_eq!(again_b, first_b);
        let again_a = prepare_instore_code_csv(&mut conn, dir.path(), &a, "").unwrap();
        assert_eq!(bytes_of(&again_a.file_name).unwrap(), copy_a);
        assert_eq!(again_a, first_a);
        // N-1・N-2 の予約には、A の内容からの対応と B の内容からの対応が、どちらも残る（N-3 は番号を持ち込んだ行）
        let expected = vec![(2, numbers[0].clone()), (3, numbers[1].clone())];
        assert_eq!(csv_lines(&conn, &a), expected);
        assert_eq!(csv_lines(&conn, &b), expected);
        assert_eq!(
            (
                listed(dir.path()).len(),
                reservations(&conn),
                next_group(&conn)
            ),
            state
        );
    }

    #[test]
    #[serial]
    fn test_prepared_import_req104_ignored_reservation_write_rolls_back_commit() {
        // REQ-104 / 30 §4.3・§4.9 手順 2: 持ち込んだ番号の予約の書込みが error なしに 0 行で終わると
        // （trigger の RAISE(IGNORE)）、確定は失敗し、商品も採番表も確定の前のまま（予約の無い商品を登録しない）
        let (dir, mut conn) = setup_test_db();
        let j = jan(167);
        let independent = instore(1, 7, 1);
        let csv = make_csv(
            &format!("{HEADER},店内コード"),
            &[
                &format!("N-1,赤,1,500,300,10,{j},"),
                &format!("N-2,青,1,500,300,10,{j},"),
                &format!("N-3,既に番号のある品,1,500,300,10,,{independent}"),
            ],
        );
        let prepared = prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap();
        let copy = read_prepared_instore_csv(dir.path(), &prepared.file_name, None).unwrap();
        let preview = preview_import(&conn, &copy).unwrap();
        assert_eq!(preview.valid_rows.len(), 3);
        // 準備が作った N-1・N-2 の予約だけがあり、N-3 の予約は確定が足す
        assert_eq!(reservations(&conn), 2);
        let before = (
            allocation_state(&conn),
            instore_code_repo::read_allocation(&conn).unwrap(),
        );
        conn.execute_batch(
            "CREATE TRIGGER ignore_n3 BEFORE INSERT ON instore_code_reservations
             WHEN NEW.product_code = 'N-3' BEGIN SELECT RAISE(IGNORE); END;",
        )
        .unwrap();

        let result = commit_import(&mut conn, preview.valid_rows, vec![], "");

        assert!(
            matches!(
                result,
                Err(BizError::DatabaseError(DbError::QueryFailed(_)))
            ),
            "{result:?}"
        );
        assert_eq!(count_rows(&conn, "SELECT COUNT(*) FROM products"), 0);
        assert_eq!(
            (
                allocation_state(&conn),
                instore_code_repo::read_allocation(&conn).unwrap()
            ),
            before
        );
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_blank_copy_after_commit_keeps_assigned_numbers() {
        // REQ-104 / 30 §4.8: 原本の写しを確定した後に、直したCSVを初めて準備すると、割当のある既存品の
        // 店内コード欄は空の写しになる。もう一度準備しても空で、直した内容の対応は 1 行もできない。
        // その写しを上書きで取り込んでも、品の店内コードと採番表は変わらない
        let (dir, mut conn) = setup_test_db();
        let j = jan(167);
        let independent = instore(1, 7, 1);
        let make = |name: &str| {
            make_csv(
                &format!("{HEADER},店内コード"),
                &[
                    &format!("N-1,{name},1,500,300,10,{j},"),
                    &format!("N-2,第二色,1,500,300,10,{j},"),
                    &format!("N-3,既に番号のある品,1,500,300,10,,{independent}"),
                ],
            )
        };
        let first = prepare_instore_code_csv(&mut conn, dir.path(), &make("訂正前"), "").unwrap();
        let bytes = read_prepared_instore_csv(dir.path(), &first.file_name, None).unwrap();
        let preview = preview_import(&conn, &bytes).unwrap();
        commit_import(&mut conn, preview.valid_rows, vec![], "").unwrap();
        let codes =
            |conn: &DbConnection| ["N-1", "N-2", "N-3"].map(|code| stored(conn, code).instore_code);
        let before = codes(&conn);
        assert!(before.iter().all(Option::is_some), "{before:?}");
        let state = allocation_state(&conn);
        let allocation = instore_code_repo::read_allocation(&conn).unwrap();

        let corrected =
            prepare_instore_code_csv(&mut conn, dir.path(), &make("訂正後"), "").unwrap();
        let rows = copy_rows(dir.path(), &corrected.file_name);
        assert_eq!(
            (rows[0].3.as_str(), rows[1].3.as_str()),
            ("", ""),
            "{rows:?}"
        );
        // 確定の前に準備していない内容なので、準備し直しても番号を入れない（今の割当で空欄を埋めない）
        assert_eq!(
            prepare_instore_code_csv(&mut conn, dir.path(), &make("訂正後"), "").unwrap(),
            corrected
        );
        assert_eq!(copy_rows(dir.path(), &corrected.file_name), rows);
        assert!(csv_lines(&conn, &make("訂正後")).is_empty());
        let copy = read_prepared_instore_csv(dir.path(), &corrected.file_name, None).unwrap();
        let preview = preview_import(&conn, &copy).unwrap();
        assert!(preview.needs_number_lines.is_empty());
        assert!(!preview.has_number_conflict);
        // 3 品とも既存なので上書きの行になる
        let rows: Vec<_> = preview
            .duplicate_rows
            .into_iter()
            .map(|row| row.import_row)
            .collect();
        assert_eq!(rows.len(), 3);
        let overwrite = ["N-1", "N-2", "N-3"].map(String::from).to_vec();
        commit_import(&mut conn, rows, overwrite, "").unwrap();

        assert_eq!(stored(&conn, "N-1").name, "訂正後");
        assert_eq!(codes(&conn), before);
        assert_eq!(
            instore_code_repo::read_allocation(&conn).unwrap(),
            allocation
        );
        assert_eq!(allocation_state(&conn), state);
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_two_csv_lines_one_existing_jan() {
        let (_dir, conn) = setup_test_db();
        let j = jan(167);
        seed_jan_product(&conn, "N-1", Some(&j), false);
        let csv = make_csv(
            HEADER,
            &[
                &format!("N-1,一品目,1,500,300,10,{j}"),
                &format!("{j},二品目,1,500,300,10,{}", jan(168)),
            ],
        );
        for extra_db_holder in [false, true] {
            if extra_db_holder {
                seed_jan_product(&conn, "N-OUT", Some(&j), false);
            }
            let preview = preview_import(&conn, &csv).unwrap();
            let errors = import_error_messages(&preview);
            assert!(
                errors
                    .iter()
                    .any(|e| e.0 == 2 && e.1.contains("3 行目の「商品コード」")),
                "{errors:?}"
            );
            assert!(
                errors
                    .iter()
                    .any(|e| e.0 == 3 && e.1.contains("2 行目の「JANコード」")),
                "{errors:?}"
            );
        }
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_shared_instore_code_names_csv_peer_and_existing_jan() {
        let (dir, mut conn) = setup_test_db();
        let number = instore(1, 10, 1);
        seed_jan_product(&conn, "OUT", Some(&number), false);
        let csv = make_csv(
            &format!("{HEADER},店内コード"),
            &[
                &format!("N-1,一品目,1,500,300,10,,{number}"),
                &format!("N-2,二品目,1,500,300,10,,{number}"),
            ],
        );
        let preview = preview_import(&conn, &csv).unwrap();
        assert!(preview.has_number_conflict);
        let errors = import_error_messages(&preview);
        for (line, peer) in [(2, 3), (3, 2)] {
            let message = &errors.iter().find(|(n, _)| *n == line).unwrap().1;
            assert!(
                message.contains(&format!("{peer} 行目の「店内コード」")),
                "{message}"
            );
            assert_eq!(
                message.matches("OUT「商品OUT」 の元JAN").count(),
                1,
                "{message}"
            );
        }
        // REQ-104 / TD-1337: 同じ行の別の相手も、元の行番号を付けて 1 件ずつ改行する。
        let expected: Vec<_> = preview
            .error_rows
            .iter()
            .flat_map(|row| {
                row.errors
                    .iter()
                    .map(|e| format!("{} 行目の{e}", row.line_no))
            })
            .collect();
        assert_eq!(expected.len(), 4, "{expected:?}");
        let message = conflict_text(prepare_instore_code_csv(&mut conn, dir.path(), &csv, ""));
        assert_eq!(message, expected.join("\n"));
        assert!(listed(dir.path()).is_empty());
        assert!(instore_code_repo::read_allocation(&conn)
            .unwrap()
            .is_initial());
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_group_after_reusing_another_preparations_reservation() {
        for (existing_group, reverse) in
            [(true, false), (true, true), (false, false), (false, true)]
        {
            let (dir, mut conn) = setup_test_db();
            let j = jan(167);
            let code = instore(1, 3, 1);
            if existing_group {
                let q = make_csv(
                    &format!("{HEADER},店内コード"),
                    &[&format!("Q,先登録,1,500,300,10,{j},{code}")],
                );
                let p = preview_import(&conn, &q).unwrap();
                commit_import(&mut conn, p.valid_rows, vec![], "").unwrap();
            }
            let initial = make_csv(
                HEADER,
                &[
                    &format!("P,旧準備1,1,500,300,10,{}", jan(168)),
                    &format!("R,旧準備2,1,500,300,10,{}", jan(168)),
                ],
            );
            prepare_instore_code_csv(&mut conn, dir.path(), &initial, "").unwrap();
            let existing = format!("Q,先登録,1,500,300,10,{j},{code}");
            let reused = format!("P,訂正した品,1,500,300,10,{j},");
            let new = format!(",新色,1,500,300,10,{j},");
            let mut lines = vec![reused.as_str(), new.as_str()];
            if existing_group {
                lines.insert(0, existing.as_str());
            }
            if reverse {
                lines.reverse();
            }
            let csv = make_csv(&format!("{HEADER},店内コード"), &lines);
            let output = prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap();
            let rows = copy_rows(dir.path(), &output.file_name);
            assert_eq!(
                rows.iter().find(|row| row.1 == "新色").unwrap().3,
                if existing_group {
                    instore(1, 3, 2)
                } else {
                    instore(1, 1, 3)
                }
            );
        }
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_rejects_duplicate_column() {
        let (dir, mut conn) = setup_test_db();
        let csv = make_csv(&format!("{HEADER},売価"), &[",合成の品,1,1200,300,10,,500"]);
        for error in [
            prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap_err(),
            preview_import(&conn, &csv).unwrap_err(),
        ] {
            let message = error.to_string();
            assert!(
                message.contains("売価")
                    && message.contains("4 列目")
                    && message.contains("8 列目"),
                "{message}"
            );
        }
        assert!(listed(dir.path()).is_empty());
        assert_eq!(reservations(&conn), 0);
        let unnamed = make_csv(
            &format!("{HEADER},,"),
            &[",合成の品,1,1200,300,10,,合成メモ,"],
        );
        for error in [
            prepare_instore_code_csv(&mut conn, dir.path(), &unnamed, "").unwrap_err(),
            preview_import(&conn, &unnamed).unwrap_err(),
        ] {
            assert!(error.to_string().contains("8 列目と 9 列目に、列の名前が無いまま値が入っています。列に名前を付けるか、要らない列を消してから読み直してください"), "{error}");
        }
        assert!(listed(dir.path()).is_empty());
        assert_eq!(reservations(&conn), 0);
        // 名前も値も空の末尾の列は準備・preview とも通す
        let trailing = make_csv(&format!("{HEADER},,"), &[",合成の品,1,1200,300,10,,,"]);
        assert!(preview_import(&conn, &trailing).is_ok());
        prepare_instore_code_csv(&mut conn, dir.path(), &trailing, "").unwrap();
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_shift_into_unnamed_columns_is_field_count_error() {
        let (dir, mut conn) = setup_test_db();
        let csv = make_csv(
            &format!("{HEADER},,"),
            &[
                &format!("N-1,正常な品,1,500,300,10,{},,", jan(9)),
                &format!("N-2,ずれた,品,1,500,300,10,{},,", jan(10)),
            ],
        );
        let preview = preview_import(&conn, &csv).unwrap();
        assert_eq!(preview.valid_rows.len(), 1);
        assert_eq!(preview.valid_rows[0].line_no, 2);
        assert_eq!(
            import_error_messages(&preview),
            vec![(
                3,
                "行3: フィールド数が不一致です（期待9, 実際10）".to_string()
            )]
        );
        // 準備は列数の合わない行を落とした写しを作らず、直す行を示す（30 §4.8）。
        assert_eq!(
            import_error_text(prepare_instore_code_csv(&mut conn, dir.path(), &csv, "")),
            "列の数が合わない行があるため、番号入りCSVを準備できません（3 行目）。元のCSVを直してからやり直してください"
        );
        assert!(listed(dir.path()).is_empty());
        assert_eq!(reservations(&conn), 0);
    }

    const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

    fn reservations(conn: &DbConnection) -> i64 {
        count_rows(conn, "SELECT COUNT(*) FROM instore_code_reservations")
    }

    fn next_group(conn: &DbConnection) -> i64 {
        count_rows(conn, "SELECT next_group_no FROM instore_code_sequence")
    }

    /// その内容（元の CSV のバイト列）の準備の対応（元行、使った予約の店内コード）
    fn csv_lines(conn: &DbConnection, csv: &[u8]) -> Vec<(i64, String)> {
        let hash = format!("{:x}", Sha256::digest(csv));
        let mut statement = conn
            .prepare(
                "SELECT csv_line_no, instore_code FROM instore_code_csv_lines
                 WHERE csv_content_hash = ?1 ORDER BY csv_line_no",
            )
            .unwrap();
        statement
            .query_map([hash], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn listed(dir: &Path) -> Vec<String> {
        list_prepared_instore_csvs(dir)
            .unwrap()
            .into_iter()
            .map(|entry| entry.file_name)
            .collect()
    }

    /// 写しを CSV として読み、行ごとの（商品コード、商品名、JANコード、店内コード）
    fn copy_rows(dir: &Path, file_name: &str) -> Vec<(String, String, String, String)> {
        let bytes = read_prepared_instore_csv(dir, file_name, None).unwrap();
        assert_eq!(bytes[..3], BOM, "写しは BOM 付き UTF-8");
        product_csv_importer::parse_product_csv(&bytes)
            .unwrap()
            .rows
            .iter()
            .map(|row| {
                [COL_PRODUCT_CODE, "商品名", COL_JAN, COL_INSTORE]
                    .map(|column| field(row, column).to_string())
                    .into()
            })
            .collect()
    }

    fn import_error_text(result: Result<PreparedInstoreCsv, BizError>) -> String {
        match result {
            Err(BizError::ImportError(message)) => message,
            other => panic!("ImportError を期待しました: {other:?}"),
        }
    }

    fn conflict_text(result: Result<PreparedInstoreCsv, BizError>) -> String {
        let error = CmdError::from(result.unwrap_err());
        assert_eq!(error.kind, CmdErrorKind::Validation, "{error:?}");
        assert_eq!(error.field.as_deref(), Some("file_bytes"));
        error.message
    }

    fn external_conflict(line: usize, code: &str) -> String {
        format!(
            "{line} 行目の店内コード {code} が、対象外行の外部番号と重なっています。元の資料を確かめて直してください。どちらも正しい番号なら、番号を動かさずに開発の担当へ連絡してください"
        )
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_numbers_only_needed_rows_and_avoids_numbers_in_csv() {
        // REQ-104 / 30 §4.8・§4.3（Test Plan csv_prepare・plu_defaults の CSV の列）: CSV の中の番号（対象外の行の
        // 外部番号）を避け、要採番行（両コード空、店内コード空の共有行のキーあり・なし）だけに発番する。
        // 単独 JAN のキー漏れと CSV 外の色追加は別の行 error。自動保存の失敗の後も再準備で同じ番号、原本は不変
        let (dir, mut conn) = setup_test_db();
        let (shared, single, lone, outside) = (jan(41), jan(42), jan(43), jan(44));
        seed_jan_product(&conn, "D-REG", Some(&outside), false);
        // 対象外の行が元JAN として持つ番号（避けなければ 2 行目に発番される 13 桁）
        let external = instore(2, 1, 1);
        let csv = make_csv(
            HEADER,
            &[
                ",元JANなし,2,500,300,10,",
                &format!("K-1,共有の先,1,500,300,10,{shared}"),
                &format!(",共有の後,1,500,300,10,{shared}"),
                &format!("K-9,通常,1,500,300,10,{single}"),
                &format!(",単独JANのキー漏れ,1,500,300,10,{lone}"),
                &format!("N-C,CSV外の色,1,500,300,10,{outside}"),
                &format!("EXT,外部番号の品,1,500,300,10,{external}"),
            ],
        );
        let original = csv.clone();

        // preview だけでは DB を変えず、要採番行を準備へ戻す
        let before = allocation_state(&conn);
        let preview = preview_import(&conn, &csv).unwrap();
        assert_eq!(preview.needs_number_lines, vec![2, 3, 4]);
        assert_eq!(allocation_state(&conn), before);

        // 自動保存の失敗（置き場を作れない）: 予約は増えない
        let store = dir.path().join("product-csv");
        fs::write(&store, b"").unwrap();
        let message = import_error_text(prepare_instore_code_csv(&mut conn, dir.path(), &csv, ""));
        assert!(message.contains("保存できませんでした"), "{message}");
        assert_eq!(allocation_state(&conn), before);
        fs::remove_file(&store).unwrap();

        // 元表の対象外の行の外部番号（写しに出さず、照合だけに使う）。先頭の 0 のある番号と空行を含む
        let outside_numbers = format!("01234565\n\n{}\n", instore(1, 2, 1));
        let refused = prepare_instore_code_csv(&mut conn, dir.path(), &csv, "0123x\n");
        assert!(
            matches!(&refused, Err(BizError::ValidationFailed(message))
                if message.starts_with("対象外行の外部番号の 1 行目が数字ではありません: '0123x'")),
            "{refused:?}"
        );
        let error = CmdError::from(refused.unwrap_err());
        assert_eq!((error.kind, error.field), (CmdErrorKind::Validation, None));
        assert_eq!(allocation_state(&conn), before);

        let prepared =
            prepare_instore_code_csv(&mut conn, dir.path(), &csv, &outside_numbers).unwrap();
        assert_eq!(prepared.row_count, 7, "照合した行数は入力の件数");
        assert_eq!(csv, original);
        // 2 行目は仲間 1 の枝 1（= CSV の対象外の行の番号）を、3 行目は仲間 2 の枝 1（= 外部番号）を飛ばす。
        // 飛ばした番号は使い直さない
        let (lone_code, first, second) = (instore(2, 1, 2), instore(1, 2, 2), instore(1, 2, 3));
        let text = |value: &str| value.to_string();
        let expected = vec![
            (
                text(&lone_code),
                text("元JANなし"),
                text(""),
                text(&lone_code),
            ),
            (text("K-1"), text("共有の先"), text(&shared), text(&first)),
            (
                text(&second),
                text("共有の後"),
                text(&shared),
                text(&second),
            ),
            (text("K-9"), text("通常"), text(&single), text("")),
            (text(""), text("単独JANのキー漏れ"), text(&lone), text("")),
            (text("N-C"), text("CSV外の色"), text(&outside), text("")),
            (text("EXT"), text("外部番号の品"), text(&external), text("")),
        ];
        assert_eq!(copy_rows(dir.path(), &prepared.file_name), expected);
        assert_eq!(reservations(&conn), 3);

        // 再準備（同じ内容）は同じ予約と同じ写しを使う
        let again =
            prepare_instore_code_csv(&mut conn, dir.path(), &csv, &outside_numbers).unwrap();
        assert_eq!(again, prepared);
        assert_eq!(listed(dir.path()), vec![prepared.file_name.clone()]);
        assert_eq!(reservations(&conn), 3);

        // 写しの preview: 要採番行は残らず、キー漏れと CSV 外の色追加は別々の行 error
        let copy = read_prepared_instore_csv(dir.path(), &prepared.file_name, None).unwrap();
        let preview = preview_import(&conn, &copy).unwrap();
        assert!(preview.needs_number_lines.is_empty());
        assert!(!preview.has_number_conflict);
        assert_eq!(
            import_error_messages(&preview),
            vec![
                (6, text("商品コードが空です")),
                (7, color_outside_csv_message("商品D-REG", false)),
            ]
        );
        commit_import(&mut conn, preview.valid_rows, vec![], "").unwrap();
        // 割当は商品と予約に入り、PLU 対象の既定は「元JAN あり＋有効な店内コード → 1、元JAN なし → 0」（D-189）
        let numbered = stored(&conn, "K-1");
        assert_eq!(numbered.instore_code.as_deref(), Some(first.as_str()));
        assert!(numbered.plu_target);
        let jan_less = stored(&conn, &lone_code);
        assert_eq!(jan_less.instore_code.as_deref(), Some(lone_code.as_str()));
        assert!(!jan_less.plu_target);
        assert_eq!(
            stored(&conn, &second).instore_code.as_deref(),
            Some(second.as_str())
        );
        assert_eq!(stored(&conn, "K-9").instore_code, None);
        assert_eq!(reservations(&conn), 3);
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_copy_matches_bom_utf8_and_cp932_inputs() {
        // REQ-104 / 40 §5.4・60 §60.3（Test Plan csv_prepare）: BOM 付き UTF-8 と CP932 の入力で、日本語・引用符・
        // カンマ・先頭ゼロが写しと preview に一致する。一覧の写しは読み直せ、書出しは選んだ写しと同じバイト列
        let text = format!(
            "{HEADER},メーカー品番\n,\"髪飾り, \"\"桜\"\" の柄\",2,500,300,10,,0012\n,リボン（赤）,2,500,300,10,,\n"
        );
        let utf8 = [&BOM[..], text.as_bytes()].concat();
        let cp932 = encoding_rs::SHIFT_JIS.encode(&text).0.into_owned();
        assert_ne!(utf8[3..], cp932[..]);
        for bytes in [utf8, cp932] {
            let (dir, mut conn) = setup_test_db();
            let prepared = prepare_instore_code_csv(&mut conn, dir.path(), &bytes, "").unwrap();
            assert_eq!(prepared.row_count, 2);
            let listed = list_prepared_instore_csvs(dir.path()).unwrap();
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].file_name, prepared.file_name);
            assert_eq!(listed[0].created_at.len(), "2026-12-10 09:00:00".len());

            let copy = read_prepared_instore_csv(dir.path(), &prepared.file_name, None).unwrap();
            assert_eq!(copy[..3], BOM);
            let preview = preview_import(&conn, &copy).unwrap();
            assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
            let rows: Vec<(&str, Option<&str>, Option<&str>)> = preview
                .valid_rows
                .iter()
                .map(|row| {
                    assert_eq!(Some(row.product_code.as_str()), row.instore_code.as_deref());
                    (
                        row.name.as_str(),
                        row.maker_code.as_deref(),
                        row.instore_code.as_deref(),
                    )
                })
                .collect();
            assert_eq!(
                rows,
                vec![
                    (
                        "髪飾り, \"桜\" の柄",
                        Some("0012"),
                        Some(instore(2, 1, 1).as_str())
                    ),
                    ("リボン（赤）", None, Some(instore(2, 2, 1).as_str())),
                ]
            );

            let destination = dir.path().join("usb.csv");
            export_prepared_instore_csv(dir.path(), &prepared.file_name, &destination).unwrap();
            assert_eq!(fs::read(&destination).unwrap(), copy);
        }
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_readback_mismatch_names_line_and_column_without_reserving() {
        // REQ-104 / 30 §4.8・40 §5.4（Test Plan csv_prepare「表示外の不一致」）: 保存した写しの ① 51 行目の商品名だけを
        // 別の有効な値に変える、② 51・52 行目の番号を入れ替える、③ 51 行目の列数を変える。
        // 値なら欄、列数違いなら欄を推測せず理由を示し、一覧にも予約にも残さない（TD-1319）。
        let rows: Vec<String> = (2..=60)
            .map(|line_no| format!(",品{line_no},2,500,300,10,"))
            .collect();
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        let csv = make_csv(HEADER, &rows);
        let edit_lines = |path: &Path, edit: &dyn Fn(&mut Vec<String>)| {
            let text = fs::read_to_string(path).unwrap();
            let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
            edit(&mut lines);
            fs::write(path, lines.join("\r\n")).unwrap();
        };
        let rename = move |path: &Path| {
            edit_lines(path, &|lines| {
                lines[50] = lines[50].replace("品51", "別の品")
            });
        };
        let swap = move |path: &Path| {
            edit_lines(path, &|lines| {
                let code = |line: &str| line.rsplit(',').next().unwrap().to_string();
                let (a, b) = (code(&lines[50]), code(&lines[51]));
                assert_ne!(a, b);
                lines[50] = format!("{}{b}", lines[50].strip_suffix(a.as_str()).unwrap());
                lines[51] = format!("{}{a}", lines[51].strip_suffix(b.as_str()).unwrap());
            });
        };
        type Tamper = Box<dyn Fn(&Path)>;
        let cases: [(Tamper, &str); 3] = [
            (
                Box::new(rename),
                "番号入りCSVの 51 行目の「商品名」が元のCSVと一致しません",
            ),
            (
                Box::new(swap),
                "番号入りCSVの 51 行目の「店内コード」が元のCSVと一致しません",
            ),
            (
                Box::new(move |path| edit_lines(path, &|lines| lines[50].push(','))),
                "番号入りCSVの 51 行目の列数が見出しと一致しません",
            ),
        ];
        for (tamper, expected) in cases {
            let (dir, mut conn) = setup_test_db();
            let before = instore_code_repo::read_allocation(&conn).unwrap();
            let _guard = hook::after_save(tamper);
            let message =
                import_error_text(prepare_instore_code_csv(&mut conn, dir.path(), &csv, ""));
            assert!(message.starts_with(expected), "{message}");
            assert!(
                message.contains("今回は新たに番号を予約していません"),
                "{message}"
            );
            assert!(listed(dir.path()).is_empty());
            assert_eq!((reservations(&conn), next_group(&conn)), (0, 1));
            // 予約・採番位置・準備の対応のどれも、準備の前と同じ（30 §4.8 の⑤⑥）
            assert_eq!(instore_code_repo::read_allocation(&conn).unwrap(), before);
        }
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_copy_is_listed_only_after_verification_and_reservation() {
        // REQ-104 / 30 §4.8・60 §60.3（Final round 1 の Codex P2-9）: 一覧に載るのは、全行の照合と予約の確定を終えた写しだけ。
        // 保存の直後（照合の前）は一覧に無く、書込みの失敗では一覧・予約とも増えない
        let csv = make_csv(HEADER, &[",要採番,2,500,300,10,"]);
        let (dir, mut conn) = setup_test_db();
        {
            let _fault = crate::io::product_csv_store::fault::fail_write_after(8);
            let error = CmdError::from(
                prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap_err(),
            );
            assert_eq!((error.kind, error.field), (CmdErrorKind::ImportError, None));
            let message = error.message;
            assert!(
                message.starts_with("番号入りCSVを保存できませんでした"),
                "{message}"
            );
            assert!(
                message.contains("今回は新たに番号を予約していません"),
                "{message}"
            );
        }
        assert!(listed(dir.path()).is_empty());
        assert_eq!((reservations(&conn), next_group(&conn)), (0, 1));

        let store = dir.path().to_path_buf();
        let listed_at_save = std::rc::Rc::new(std::cell::RefCell::new(None));
        let seen = listed_at_save.clone();
        let _guard = hook::after_save(move |_| *seen.borrow_mut() = Some(listed(&store)));
        prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap();
        assert_eq!(*listed_at_save.borrow(), Some(Vec::new()));
        assert_eq!(listed(dir.path()).len(), 1);
        assert_eq!(reservations(&conn), 1);
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_publish_failure_keeps_reservation_through_readback_retry() {
        // REQ-104 / TD-1319: 予約確定後の掲載に失敗し、同じ入力で再試行したときの読戻しにも失敗する。
        let (dir, mut conn) = setup_test_db();
        let csv = make_csv(HEADER, &[",要採番,2,500,300,10,"]);
        let store = dir.path().join("product-csv");
        {
            let _guard = hook::after_save(|path| {
                // 仮名の .<日時>.tmp を外した掲載先に同名のディレクトリを置く。
                fs::create_dir(path.with_extension("").with_extension("")).unwrap();
            });
            assert_eq!(
                import_error_text(prepare_instore_code_csv(&mut conn, dir.path(), &csv, "")),
                "番号入りCSVを一覧に保存できませんでした。もう一度準備してください"
            );
        }
        assert!(listed(dir.path()).is_empty());
        assert_eq!((reservations(&conn), next_group(&conn)), (1, 2));
        let before = instore_code_repo::read_allocation(&conn).unwrap();
        let mut entries = fs::read_dir(&store).unwrap();
        let blocker = entries.next().unwrap().unwrap().path();
        assert!(entries.next().is_none(), "仮の写しを残さない");
        fs::remove_dir(blocker).unwrap();
        {
            let _guard = hook::after_save(|path| fs::remove_file(path).unwrap());
            let message =
                import_error_text(prepare_instore_code_csv(&mut conn, dir.path(), &csv, ""));
            assert!(
                message.starts_with("番号入りCSVを読み戻せません"),
                "{message}"
            );
            assert!(
                message.contains("今回は新たに番号を予約していません"),
                "{message}"
            );
        }
        assert!(listed(dir.path()).is_empty());
        assert_eq!(instore_code_repo::read_allocation(&conn).unwrap(), before);
        let saved = prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap();
        assert_eq!(
            copy_rows(dir.path(), &saved.file_name)[0].3,
            instore(2, 1, 1)
        );
        assert_eq!(
            prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap(),
            saved
        );
        assert_eq!(listed(dir.path()), [saved.file_name]);
        assert_eq!(instore_code_repo::read_allocation(&conn).unwrap(), before);
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_oversized_copy_stops_before_saving_and_reserving() {
        // REQ-104 / 30 §4.8（Test Plan csv_prepare「写しの上限超過」）: 上限内の CP932 の入力から作った写し（UTF-8）が
        // `CSV_IMPORT_FILE_SIZE_LIMIT` を超えたら、大きさを理由に止める。保存・一覧・予約は増えない
        let (dir, mut conn) = setup_test_db();
        let old = make_csv(HEADER, &[",前の品,2,500,300,10,"]);
        let first = prepare_instore_code_csv(&mut conn, dir.path(), &old, "").unwrap();
        let before = instore_code_repo::read_allocation(&conn).unwrap();
        let name = "あ".repeat(100_000);
        let mut text = format!("{HEADER}\n");
        for _ in 0..70 {
            text.push_str(&format!(",{name},2,500,300,10,\n"));
        }
        let cp932 = encoding_rs::SHIFT_JIS.encode(&text).0.into_owned();
        assert!(cp932.len() <= crate::constants::CSV_IMPORT_FILE_SIZE_LIMIT);
        assert!(text.len() > crate::constants::CSV_IMPORT_FILE_SIZE_LIMIT);
        let message =
            import_error_text(prepare_instore_code_csv(&mut conn, dir.path(), &cp932, ""));
        assert!(message.contains("上限（20MB）を超える"), "{message}");
        // Final round 1 の Codex P2-18: 分けると同じ元JAN の行が互いに見えなくなるので、分ける案内はしない。
        // 超えたことと、今回の保存・新規予約が 0 件であることを伝える
        assert!(!message.contains("分けて"), "{message}");
        assert!(
            message.contains("今回の写しの保存は 0 件、新規予約は 0 件です"),
            "{message}"
        );
        assert_eq!(listed(dir.path()), [first.file_name]);
        assert_eq!(instore_code_repo::read_allocation(&conn).unwrap(), before);
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req101_issue_wait_refuses_before_reserving() {
        // REQ-101 / 30 §4.3・33 §16.3（Test Plan restore_wait「待ち中は CSV 準備も予約前に拒否」）
        let (dir, mut conn) = setup_test_db();
        system_repo::upsert_setting(&conn, crate::db::instore_code_repo::ISSUE_WAIT_KEY, "1")
            .unwrap();
        let csv = make_csv(HEADER, &[",元JANなし,2,500,300,10,"]);
        let result = prepare_instore_code_csv(&mut conn, dir.path(), &csv, "");
        assert!(
            matches!(&result, Err(BizError::InstoreIssueWait(message)) if message == instore_code::ISSUE_WAIT_MESSAGE),
            "{result:?}"
        );
        assert!(listed(dir.path()).is_empty());
        assert_eq!((reservations(&conn), next_group(&conn)), (0, 1));
        // 新しい番号の要らない CSV は、待ちの間も写しを作れる
        let plain = make_csv(HEADER, &[&format!("K-1,通常,1,500,300,10,{}", jan(45))]);
        prepare_instore_code_csv(&mut conn, dir.path(), &plain, "").unwrap();
        assert_eq!(reservations(&conn), 0);
    }

    #[test]
    #[serial]
    fn test_allocation_req104_explicit_key_cannot_take_an_earlier_reservations_key() {
        // REQ-104 / 30 §4.3: 別のCSVにキーがあっても、先の写しを確定できること。
        let (dir, mut conn) = setup_test_db();
        let key = instore(2, 2, 1);
        let first = make_csv(
            HEADER,
            &[
                &format!("{key},赤,1,500,300,10,{}", jan(252)),
                &format!("B,青,1,500,300,10,{}", jan(252)),
            ],
        );
        let initial = prepare_instore_code_csv(&mut conn, dir.path(), &first, "").unwrap();
        let second = make_csv(
            HEADER,
            &[
                &format!("C,別の赤,2,600,300,10,{}", jan(253)),
                &format!("D,別の青,2,600,300,10,{}", jan(253)),
            ],
        );
        let later = prepare_instore_code_csv(&mut conn, dir.path(), &second, "").unwrap();
        let codes = copy_rows(dir.path(), &later.file_name);
        let bytes =
            read_prepared_instore_csv(dir.path(), &initial.file_name, Some(&initial.copy_sha256))
                .unwrap();
        let preview = preview_import(&conn, &bytes).unwrap();
        assert!(!preview.has_number_conflict, "{:?}", preview.error_rows);
        assert_eq!(codes[0].3, instore(2, 2, 2));
        assert_eq!(codes[1].3, instore(2, 2, 3));
        let saved = commit_import(&mut conn, preview.valid_rows, vec![], "").unwrap();
        assert_eq!(saved.created_count, 2);
        assert_eq!(reservations(&conn), 4);
    }

    #[test]
    #[serial]
    fn test_allocation_req101_issue_skips_key_of_unregistered_csv_reservation() {
        // REQ-101 / REQ-104 / 30 §4.3: 準備だけの品のキーはまだ products に無い。
        let (dir, mut conn) = setup_test_db();
        let key = instore(2, 2, 1);
        let shared = jan(252);
        let csv = make_csv(
            HEADER,
            &[
                &format!("{key},赤,1,500,300,10,{shared}"),
                &format!("B,青,1,500,300,10,{shared}"),
            ],
        );
        prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap();
        let prior = instore_code_repo::find_reservation_by_product_code(&conn, &key)
            .unwrap()
            .unwrap();
        assert_ne!(prior.instore_code, key);
        assert_eq!(next_group(&conn), 2);
        let req = product_service::tests::default_create_request();
        let mut retry = product_service::tests::default_create_request();
        retry.idempotency_key.clone_from(&req.idempotency_key);
        let created = product_service::create_product(&mut conn, req).unwrap();
        assert_eq!(created.product_code, instore(2, 2, 2));
        assert_eq!(
            instore_code_repo::find_reservation_by_product_code(&conn, &key).unwrap(),
            Some(prior)
        );
        let state = allocation_state(&conn);
        assert_eq!(
            product_service::create_product(&mut conn, retry)
                .unwrap()
                .product_code,
            created.product_code
        );
        assert_eq!(allocation_state(&conn), state);
    }

    #[test]
    #[serial]
    fn test_allocation_req101_form_color_after_csv_prepare_uses_number_reserved_for_candidate() {
        // REQ-101 / 30 §4.2 手順 3・§4.3（予約は発行先のキーに 1 つ）: CSV の準備が登録済みの品 P に予約した番号を、
        // 確定の前にフォームから色を足すときも使う（P へ二重に予約して DB の一意制約で落ちない）。足す色だけが次の枝番
        let (dir, mut conn) = setup_test_db();
        let shared = jan(77);
        seed_jan_product(&conn, "P", Some(&shared), true);
        let csv = make_csv(
            HEADER,
            &[
                &format!("P,赤,1,500,300,10,{shared}"),
                &format!(",青,1,500,300,10,{shared}"),
            ],
        );
        prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap();
        let prepared = instore_code_repo::find_reservation_by_product_code(&conn, "P")
            .unwrap()
            .unwrap();
        assert_eq!(prepared.instore_code, instore(1, 1, 1));
        let before = reservations(&conn);

        let color = add_color(&mut conn, &shared, 1).unwrap();
        assert_eq!(
            stored(&conn, "P").instore_code,
            Some(prepared.instore_code.clone())
        );
        assert_eq!(color.reassigned_product_codes, vec!["P".to_string()]);
        // 足した色は同じ仲間の、準備が予約した枝番（1・2）の次
        assert_eq!(color.product_code, instore(1, 1, 3));
        assert_eq!(reservations(&conn), before + 1, "P の予約は増えない");
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_external_number_equal_to_brought_instore_code_stops_prepare() {
        // REQ-104 / 30 §4.3・§4.8（対象外行の外部番号も照合の相手）: 貼った外部番号が、CSV の行に記入済みの
        // 店内コードと同じ番号なら、行と欄を示して準備を止める（写しは一覧に載らず、予約も採番位置も動かない）。
        // 外部番号は写しに出ないので、ここで止めないと別の PC の取込みでは見えない
        let (dir, mut conn) = setup_test_db();
        let external = instore(1, 4, 1);
        let csv = make_csv(
            &format!("{HEADER},店内コード"),
            &[
                &format!("A,持込み,1,500,300,10,,{external}"),
                ",要採番,1,500,300,10,,",
            ],
        );
        let before = (reservations(&conn), next_group(&conn));
        let message = conflict_text(prepare_instore_code_csv(
            &mut conn,
            dir.path(),
            &csv,
            &external,
        ));
        assert_eq!(message, external_conflict(2, &external));
        assert!(listed(dir.path()).is_empty());
        assert_eq!((reservations(&conn), next_group(&conn)), before);

        // 対照: 外部番号が行の元JAN と同じ番号（対象外の行にいる同じ元JAN の色）は止めない
        let shared = jan(78);
        let csv = make_csv(
            HEADER,
            &[
                &format!("{shared},対象外の行と同じ元JAN,1,500,300,10,{shared}"),
                ",要採番,1,500,300,10,",
            ],
        );
        prepare_instore_code_csv(&mut conn, dir.path(), &csv, &shared).unwrap();
        assert_eq!(listed(dir.path()).len(), 1);

        // 対照: 外部番号が、この CSV が触れない登録済みの品の店内コードと同じでも止めない（この準備が作った重なりではない）
        seed_jan_product(&conn, "REG-1", Some(&jan(79)), false);
        add_color(&mut conn, &jan(79), 1).unwrap();
        let registered = stored(&conn, "REG-1").instore_code.unwrap();
        let csv = make_csv(HEADER, &[",別の要採番,1,500,300,10,"]);
        prepare_instore_code_csv(&mut conn, dir.path(), &csv, &registered).unwrap();
        assert_eq!(listed(dir.path()).len(), 2);
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_number_conflict_stops_before_issuing_and_names_row_column_opponent()
    {
        // REQ-104 / 30 §4.3（拒んだ操作は何も残さない）・§4.8: 番号の重なりのある CSV は確定できないので、準備は
        // 発番の前に行・欄・相手を名指して止まる。採番位置・予約・写しの一覧は前と同じ（closure round 2 の P1）
        let (dir, mut conn) = setup_test_db();
        seed_jan_product(&conn, "Q-1", Some(&jan(161)), false);
        let csv = make_csv(
            HEADER,
            &[
                &format!("N-1,色 1,1,500,300,10,{}", jan(162)),
                &format!("N-2,色 2,1,500,300,10,{}", jan(162)),
                &format!("{},キーが他品の元JAN,1,500,300,10,{}", jan(161), jan(163)),
            ],
        );
        let before = (reservations(&conn), next_group(&conn));
        let message = conflict_text(prepare_instore_code_csv(&mut conn, dir.path(), &csv, ""));
        assert_eq!(
            message,
            format!(
                "4 行目の商品コード {} は Q-1「商品Q-1」 の元JAN と重なっています。元の資料を確かめて直し、もう一度読み込んでください。どちらも正しい番号なら、番号を動かさずに開発の担当へ連絡してください",
                jan(161)
            )
        );
        assert!(listed(dir.path()).is_empty());
        assert_eq!((reservations(&conn), next_group(&conn)), before);
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_recheck_rejects_both_reused_numbers_and_rolls_back() {
        // REQ-104 / 30 §4.8 ⑥・TD-1337: 別の CSV で予約した番号は、空欄へ入れた後で初めて外部番号と重なる。
        let (dir, mut conn) = setup_test_db();
        let shared = jan(168);
        let p = format!("P,赤,1,500,300,10,{shared}");
        let q = format!("Q,青,1,500,300,10,{shared}");
        let old = make_csv(HEADER, &[&p, &q]);
        let first = prepare_instore_code_csv(&mut conn, dir.path(), &old, "").unwrap();
        let reserved = copy_rows(dir.path(), &first.file_name);
        let external = format!("{}\n{}", reserved[0].3, reserved[1].3);
        let before = instore_code_repo::read_allocation(&conn).unwrap();
        let csv = make_csv(
            HEADER,
            &[
                &p,
                &q,
                &format!(",新色,1,500,300,10,{shared}"),
                ",別の品,1,500,300,10,",
            ],
        );
        let saved = std::rc::Rc::new(std::cell::RefCell::new(None));
        let seen = saved.clone();
        let _guard = hook::after_save(move |path| {
            *seen.borrow_mut() = Some(path.to_owned());
        });
        let message = conflict_text(prepare_instore_code_csv(
            &mut conn,
            dir.path(),
            &csv,
            &external,
        ));
        assert_eq!(
            message,
            [
                external_conflict(2, &reserved[0].3),
                external_conflict(3, &reserved[1].3)
            ]
            .join("\n")
        );
        let temp = saved.take().expect("採番後の再検査まで進む");
        assert!(!temp.exists());
        assert_eq!(listed(dir.path()), [first.file_name]);
        assert_eq!(instore_code_repo::read_allocation(&conn).unwrap(), before);
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_row_error_row_is_not_a_partner_and_gets_no_number() {
        // REQ-104 / 30 §4.8 の冒頭: 行エラーの行は確定に入らないので、同じ元JAN の相手に数えず、発番もしない
        // （closure round 2 の P2）。写しは作るが、番号の予約は 0 件
        let (dir, mut conn) = setup_test_db();
        let csv = make_csv(
            HEADER,
            &[
                &format!("N-1,取り込める色,1,500,300,10,{}", jan(164)),
                &format!("N-2,行エラーの色,1,高い,300,10,{}", jan(164)),
            ],
        );
        let prepared = prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap();
        assert_eq!(reservations(&conn), 0);
        assert_eq!(
            copy_rows(dir.path(), &prepared.file_name)
                .into_iter()
                .map(|row| row.3)
                .collect::<Vec<_>>(),
            vec!["", ""]
        );
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_new_color_joins_min_group_after_jan_correction_in_same_csv() {
        // REQ-104 / 30 §4.3・§4.8: 同じ CSV が元JAN を直して同じ仲間に入る品（仲間 3）がいるとき、新しい色は
        // 訂正の後の仲間の最小の番号（3）の枝番を受け取る（closure round 2 の P2。訂正の前の DB では仲間 9 だけ）
        let (dir, mut conn) = setup_test_db();
        let assigned = |key: &str, jan_code: &str, code: &str| {
            seed_jan_product(&conn, key, Some(jan_code), false);
            assert_eq!(instore_code::assign(&conn, key, code).unwrap(), None);
            conn.execute(
                "UPDATE products SET instore_code = ?2 WHERE product_code = ?1",
                [key, code],
            )
            .unwrap();
        };
        assigned("P", &jan(165), &instore(1, 3, 1));
        assigned("Q", &jan(166), &instore(1, 9, 1));
        let csv = make_csv(
            HEADER,
            &[
                &format!("P,元JANを直す品,1,500,300,10,{}", jan(166)),
                &format!("Q,今の仲間,1,500,300,10,{}", jan(166)),
                &format!(",新しい色,1,500,300,10,{}", jan(166)),
            ],
        );
        let prepared = prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap();
        assert_eq!(
            copy_rows(dir.path(), &prepared.file_name)[2].3,
            instore(1, 3, 2)
        );
    }

    #[test]
    #[serial]
    fn test_csv_prepare_req104_re_prepare_after_commit_returns_same_copy() {
        // REQ-104 / 30 §4.8（再準備は内容 hash と元行で同じ予約を使う）: 写しを確定した後に、同じ原本・同じ対象外番号で
        // もう一度準備しても、同じ番号の同じ写しを返す（closure round 2 の P2。番号の消えた写しを作らない）
        let (dir, mut conn) = setup_test_db();
        let csv = make_csv(
            HEADER,
            &[
                &format!("N-1,色 1,1,500,300,10,{}", jan(167)),
                &format!(",色 2,1,500,300,10,{}", jan(167)),
            ],
        );
        let first = prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap();
        let copy = read_prepared_instore_csv(dir.path(), &first.file_name, None).unwrap();
        let rows = copy_rows(dir.path(), &first.file_name);
        assert_eq!(
            (rows[0].3.as_str(), rows[1].3.as_str()),
            (instore(1, 1, 1).as_str(), instore(1, 1, 2).as_str())
        );
        let preview = preview_import(&conn, &copy).unwrap();
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        commit_import(&mut conn, preview.valid_rows, vec![], "").unwrap();
        let state = (reservations(&conn), next_group(&conn));

        let again = prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap();
        assert_eq!(again.file_name, first.file_name);
        assert_eq!(
            read_prepared_instore_csv(dir.path(), &again.file_name, None).unwrap(),
            copy
        );
        assert_eq!(listed(dir.path()).len(), 1);
        assert_eq!((reservations(&conn), next_group(&conn)), state);
    }

    #[test]
    #[serial]
    fn test_csv_roundtrip_req104_new_color_needs_partner_overwrite_in_same_commit() {
        // REQ-104 / 30 §4.9 手順 1（Test Plan csv_roundtrip「A を飛ばして B を保存」）: 登録済みの A（上書き）と
        // 新しい色 B（新規）は一緒に確定する。A を外して B だけ確定すると確定全体を戻し、永続変更を残さず、A の品名を示す。
        // 確定の直前に生じた衝突でも書込みは 0 件
        let (dir, mut conn) = setup_test_db();
        let shared = jan(51);
        seed_jan_product(&conn, "A-REG", Some(&shared), true);
        let csv = make_csv(
            HEADER,
            &[
                &format!("A-REG,登録済みの色,1,500,300,10,{shared}"),
                &format!(",新しい色,1,500,300,10,{shared}"),
            ],
        );
        let prepared = prepare_instore_code_csv(&mut conn, dir.path(), &csv, "").unwrap();
        let copy = read_prepared_instore_csv(dir.path(), &prepared.file_name, None).unwrap();
        let preview = preview_import(&conn, &copy).unwrap();
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        let (a_code, b_code) = (instore(1, 1, 1), instore(1, 1, 2));
        let a_row = preview.duplicate_rows[0].import_row.clone();
        let b_row = preview.valid_rows[0].clone();
        assert_eq!(a_row.instore_code.as_deref(), Some(a_code.as_str()));
        assert_eq!(
            (b_row.product_code.as_str(), b_row.instore_code.as_deref()),
            (b_code.as_str(), Some(b_code.as_str()))
        );
        let before = allocation_state(&conn);
        let untouched = |conn: &DbConnection| {
            assert_eq!(allocation_state(conn).3, before.3, "商品は増えない");
            let a = stored(conn, "A-REG");
            assert_eq!((a.instore_code, a.name.as_str()), (None, "商品A-REG"));
        };

        // A を外して B だけ
        // 確定は選ばなかった行を受け取らないので、上書きの要る相手を品（キーと品名）で名指す。
        // 画面に残って選び直せるので、ファイルの選び直しは求めない
        let error = commit_import(&mut conn, vec![b_row.clone()], vec![], "").unwrap_err();
        assert!(
            matches!(&error, BizError::ValidationFailed(text) if *text == format!(
                "商品 {b_code} の行（3 行目）: 同じ元JANの商品 A-REG「商品A-REG」の行も一緒に取り込む必要があります。このCSVに A-REG「商品A-REG」の行があれば、その行の上書きも選んでから確定してください。無ければ、この色は商品登録の画面から足してください（そこなら両方に番号が付きます）。取込みを止めました（どの行も取り込んでいません）"
            )),
            "{error:?}"
        );
        untouched(&conn);

        // 確定の直前に、B の番号を元JAN に持つ品が別の経路で登録された
        seed_jan_product(&conn, "LATE", Some(&b_code), false);
        let error = commit_import(
            &mut conn,
            vec![a_row.clone(), b_row.clone()],
            vec!["A-REG".to_string()],
            "",
        )
        .unwrap_err();
        assert!(
            matches!(&error, BizError::ValidationFailed(text)
                if text.contains(&format!("店内コード {b_code} は LATE「商品LATE」 の元JAN と重なっています"))),
            "{error:?}"
        );
        conn.execute("DELETE FROM products WHERE product_code = 'LATE'", [])
            .unwrap();
        untouched(&conn);

        // A の上書きと B の新規を一緒に確定する
        let result =
            commit_import(&mut conn, vec![a_row, b_row], vec!["A-REG".to_string()], "").unwrap();
        assert_eq!((result.created_count, result.updated_count), (1, 1));
        let a = stored(&conn, "A-REG");
        assert_eq!(a.instore_code.as_deref(), Some(a_code.as_str()));
        assert!(
            a.pos_stock_sync && a.plu_dirty,
            "連動は保ち、レジへは未反映"
        );
        let b = stored(&conn, &b_code);
        assert_eq!(b.instore_code.as_deref(), Some(b_code.as_str()));
        assert_eq!(reservations(&conn), 2);
    }

    #[test]
    #[serial]
    fn test_csv_roundtrip_req104_numbered_csv_on_another_pc_keeps_numbers_and_next_color_joins_min_group(
    ) {
        // REQ-104 / 30 §4.3・§4.9（Test Plan csv_roundtrip「別 PC で割当変更」）: 元JAN の訂正の後で同じ元JAN に
        // 仲間が 2 つある番号入りCSV（並べ替え済み）を別の PC（空の DB）へ取り込む。既発行の 13 桁と不変キーは一致し、
        // 新しい色の仲間は訂正先の最小の仲間、枝番はその仲間の次の値。8 桁の上書き・元JAN なし・列なし・空欄は対照
        let (_dir, mut conn) = setup_test_db();
        let (shared, eight) = (jan(61), "49123456");
        let (first, moved, lone) = (instore(1, 5, 1), instore(3, 3, 2), instore(2, 7, 1));
        let numbered = format!("{HEADER},店内コード");
        let csv = make_csv(
            &numbered,
            &[
                &format!("X-1,先の色,1,500,300,10,{shared},{first}"),
                &format!("{lone},元JANなしの品,2,500,300,10,,{lone}"),
                &format!("X-2,訂正で来た色,3,500,300,10,{shared},{moved}"),
                &format!("E-8,8桁の品,1,500,300,10,{eight},"),
            ],
        );
        let preview = preview_import(&conn, &csv).unwrap();
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        assert!(preview.needs_number_lines.is_empty());
        commit_import(&mut conn, preview.valid_rows, vec![], "").unwrap();
        let assigned = |conn: &DbConnection| -> Vec<Option<String>> {
            ["X-1", "X-2", lone.as_str(), "E-8"]
                .map(|key| stored(conn, key).instore_code)
                .into()
        };
        let expected = vec![
            Some(first.clone()),
            Some(moved.clone()),
            Some(lone.clone()),
            None,
        ];
        assert_eq!(assigned(&conn), expected);
        assert_eq!((reservations(&conn), next_group(&conn)), (3, 8));

        // 列なし（X-1）・8 桁の上書き（E-8）・空欄（元JAN なしの品）は、既存の割当を保つ
        for (header, row, key) in [
            (
                HEADER,
                format!("X-1,先の色（改）,1,500,300,10,{shared}"),
                "X-1",
            ),
            (
                HEADER,
                format!("E-8,8桁の品（改）,1,500,300,10,{eight}"),
                "E-8",
            ),
            (
                numbered.as_str(),
                format!("{lone},元JANなしの品（改）,2,500,300,10,,"),
                lone.as_str(),
            ),
        ] {
            let preview = preview_import(&conn, &make_csv(header, &[&row])).unwrap();
            assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
            let rows = preview
                .duplicate_rows
                .into_iter()
                .map(|row| row.import_row)
                .collect();
            let result = commit_import(&mut conn, rows, vec![key.to_string()], "").unwrap();
            assert_eq!(result.updated_count, 1, "{key}");
            assert!(stored(&conn, key).name.ends_with("（改）"));
        }
        assert_eq!(assigned(&conn), expected);
        assert_eq!(reservations(&conn), 3);

        // 別の品への付替えは、行を示して拒む
        let preview = preview_import(
            &conn,
            &make_csv(&numbered, &[&format!("X-9,別の品,1,500,300,10,,{first}")]),
        )
        .unwrap();
        assert!(preview.has_number_conflict);
        let errors = import_error_messages(&preview);
        assert_eq!(errors.len(), 1);
        assert!(
            errors[0].1.contains(&format!(
                "店内コード {first} は別の商品（X-1）に発行した番号です"
            )),
            "{errors:?}"
        );

        // 新しい色: 仲間は今の元JAN の行に割り当てた最小の仲間（3）、枝番はその仲間の次の値（3）
        let added = add_color(&mut conn, &shared, 1).unwrap();
        assert_eq!(added.instore_code, Some(instore(1, 3, 3)));
    }
}
