//! BIZ-04: PLU書出しロジック
//!
//! 商品マスタからカシオレジスターツール用PLUファイルを生成し、
//! 保存後に利用者が確認した対象だけ plu_dirty/plu_exported_at を更新する。
//! レジの占有は毎日の SD の読取りで照合する（D-117 (3)）。アプリは枠を消さない（D-117 (1)）。
//!
//! docs/function-design/33-biz-plu-export-service.md に基づく実装。

use crate::constants::SCANNING_PLU_MEMORY_START;
use crate::db::plu_slot_repo::{
    self, parse_settlement_no, PluSlot, PluSlotStatus, PluSlotUpdate, SNAPSHOT_AT_KEY,
    SNAPSHOT_SETTLEMENT_NO_KEY, SNAPSHOT_WAIT_NEXT_CLOSE_KEY,
};
use crate::db::product_repo::{self, Product, ProductForPlu, ProductUpdates};
use crate::db::system_repo::{self, NewOperationLog};
use crate::db::DbConnection;
use crate::io::plu_formatter::{self, PluExportRow, PluFileOutput};
use crate::io::z004_parser;
use sha2::{Digest, Sha256};

use super::{instore_code, BizError};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

// ---------------------------------------------------------------------------
// 型定義
// ---------------------------------------------------------------------------

/// 書出しモード
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ExportMode {
    /// 全件（is_discontinued=0）
    Full,
    /// 差分（plu_dirty=1）
    Diff,
}

/// PLUファイル生成リクエスト
#[derive(Debug)]
pub struct PluExportPrepareRequest {
    pub mode: ExportMode,
}

/// PLUファイル生成結果
#[derive(Debug)]
pub struct PluExportPreparedResult {
    /// IO-04生成のPLUファイルデータ
    pub plu_output: PluFileOutput,
    /// 書出し件数
    pub count: usize,
    /// PLUファイルに含めた商品コード一覧
    pub target_product_codes: Vec<String>,
    pub prepared_rows: Vec<PluPreparedRow>,
    /// PLUファイルに含めなかった商品一覧
    pub excluded: Vec<PluExcludedProduct>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluExcludedProduct {
    pub product_code: String,
    pub jan_code: Option<String>,
    pub name: String,
    pub memory_no: Option<i64>,
    pub reason: PluExcludedReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluExcludedReason {
    MissingJan,
    InvalidJanFormat,
    InvalidCheckDigit,
    GroupPriceMismatch,
    NoFreeSlot,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct PluPreparedRow {
    pub memory_no: i64,
    pub target_product_codes: Vec<String>,
    /// 照合の値: IO-04 が file に書いたこの行の全 11 列の CP932 の byte 列の SHA-256（hex）。
    /// confirm が今の商品から同じ値を求め直して比べる（33 §16.5）
    pub content_hash: String,
}

#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct PluRegisterSnapshotSummary {
    pub snapshot_at: Option<String>,
    /// 精算回数の key があるか（UI-08 が `snapshot_at` が無いときの知らせの文を分ける。67 §67.9）
    pub has_settlement_no: bool,
    /// 最後に照合した締めの精算回数。照合日時があり key を整数として読めるときだけ Some（UI-08-D11）
    pub settlement_no: Option<i64>,
}

/// 照合に使った締め（33 §16.3 手順 2 で選んだ 1 本の Z004 の精算の識別メタ）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PluRegisterSnapshotSettlement {
    pub settlement_no: i64,
    /// IO-02 の `settled_at`（`YYYY-MM-DDTHH:MM`、レジの時計）。読めなければ None
    pub settled_at: Option<String>,
}

/// SD の読取りの後の照合の結果（33 §16.3。wire は `kind` で分ける。45 §45.6a 手順 2a）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PluRegisterSnapshotRefresh {
    /// 選んだ締めで照合した
    Refreshed(PluRegisterSnapshotSettlement),
    /// 選んだ締めは照合日時のある前回の照合と同じ精算回数で、照合し直さなかった（今の照合がこの締めのもの）
    AlreadyCurrent(PluRegisterSnapshotSettlement),
    /// 選んだ Z004 の精算回数が前回の照合より小さくて照合しなかった
    SkippedOlder,
    /// ほかの照合しないとき・使える Z004 が無いとき（CMD は照合の失敗もこれにする）
    Unchanged,
}

/// PLU保存済み確認リクエスト
#[derive(Debug, Clone)]
pub struct PluExportConfirmRequest {
    pub product_codes: Vec<String>,
    pub prepared_rows: Vec<PluPreparedRow>,
}

/// 保存した行が今の商品と合わず、未反映に残した商品（33 §16.5）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PluRemainingProduct {
    pub product_code: String,
    pub name: String,
    pub reason: PluRemainingReason,
}

/// 未反映に残した理由。UI-08 が知らせの文を分ける（67 §67.9）
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PluRemainingReason {
    /// 保存の後に、同じ JAN の代表の商品が代わった
    RepresentativeChanged,
    /// 保存の後に、出力の行の中身が変わった（代表は同じ）
    ContentChanged,
}

/// PLU保存済み確認結果
#[derive(Debug)]
pub struct PluExportConfirmResult {
    pub updated_count: usize,
    pub confirmed_at: String,
    pub remaining_products: Vec<PluRemainingProduct>,
}

// ---------------------------------------------------------------------------
// 公開関数
// ---------------------------------------------------------------------------

/// SD の読取りで得た Z004 から、精算回数が最大の 1 本でレジの占有を照合する（33 §16.3 手順 1〜3）
pub fn refresh_plu_register_snapshot_from_sd(
    conn: &mut DbConnection,
    z004_files: &[Vec<u8>],
) -> Result<PluRegisterSnapshotRefresh, BizError> {
    // 手順 1〜2: 精算回数を読めた中の最大の 1 本。同じ値で bytes が違えば照合しない
    let mut best: Option<(PluRegisterSnapshotSettlement, &[u8])> = None;
    let mut ambiguous = false;
    for bytes in z004_files {
        let Some(settlement) = read_settlement(bytes) else {
            continue;
        };
        match &best {
            Some((max, _)) if settlement.settlement_no < max.settlement_no => {}
            Some((max, kept)) if settlement.settlement_no == max.settlement_no => {
                ambiguous |= *kept != bytes.as_slice()
            }
            _ => {
                best = Some((settlement, bytes.as_slice()));
                ambiguous = false;
            }
        }
    }
    let Some((settlement, bytes)) = best else {
        return Ok(PluRegisterSnapshotRefresh::Unchanged);
    };
    let settlement_no = settlement.settlement_no;
    if ambiguous {
        tracing::warn!(
            settlement_no,
            "同じ精算回数で中身の違う Z004 があるので、レジの占有を照合しませんでした"
        );
        return Ok(PluRegisterSnapshotRefresh::Unchanged);
    }
    let previous = match system_repo::get_setting(conn, SNAPSHOT_SETTLEMENT_NO_KEY)? {
        None => None,
        Some(value) => match parse_settlement_no(&value) {
            None => {
                tracing::warn!(
                    "前回の照合の精算回数を読めないので、レジの占有を照合しませんでした"
                );
                return Ok(PluRegisterSnapshotRefresh::Unchanged);
            }
            Some(previous) if settlement_no < previous => {
                tracing::warn!(
                    settlement_no,
                    previous,
                    "SD の Z004 の精算回数が前回の照合より小さいので、レジの占有を照合しませんでした"
                );
                return Ok(PluRegisterSnapshotRefresh::SkippedOlder);
            }
            Some(previous) => Some(previous),
        },
    };
    // 発番待ち（33 §16.3）: 基準がまだ無ければ、この読取りの N を基準に覚える（ここまで来た N は下の表の最初の 2 行。
    // PLU の待つ印の有無に依らない）。基準を決めた読取りでは解かず、基準より後の締めの全枠照合と同じ TX で解く
    let release_issue_wait =
        if system_repo::has_setting(conn, crate::db::instore_code_repo::ISSUE_WAIT_KEY)? {
            match system_repo::get_setting(conn, crate::db::instore_code_repo::ISSUE_BASELINE_KEY)?
            {
                None => {
                    system_repo::upsert_setting(
                        conn,
                        crate::db::instore_code_repo::ISSUE_BASELINE_KEY,
                        &settlement_no.to_string(),
                    )?;
                    false
                }
                // 読めない基準では解かない（待ちを保つ）
                Some(baseline) => {
                    parse_settlement_no(&baseline).is_some_and(|baseline| settlement_no > baseline)
                }
            }
        } else {
            false
        };
    if system_repo::has_setting(conn, SNAPSHOT_WAIT_NEXT_CLOSE_KEY)? {
        // 待つ印（新しい PC に戻した後。D-176 (2)）: 戻した後に最初に読んだ SD の締めは、前の PC が
        // レジへ入れた枠より前かもしれないので照合に使わず、精算回数だけを覚える。次の締めの SD から照合する
        let tx = conn.transaction().map_err(db_tx_error)?;
        if previous != Some(settlement_no) {
            system_repo::upsert_setting(
                &tx,
                SNAPSHOT_SETTLEMENT_NO_KEY,
                &settlement_no.to_string(),
            )?;
        }
        system_repo::delete_setting(&tx, SNAPSHOT_WAIT_NEXT_CLOSE_KEY)?;
        tx.commit().map_err(db_tx_error)?;
        return Ok(PluRegisterSnapshotRefresh::Unchanged);
    }
    // 既に写した観測。confirm したばかりの枠を、書込みの前の Z004 で未反映へ戻さない。
    // 照合日時が無い（引き継がなかった restore の後・migration の後）ときも照合しない: backup の後に
    // レジへ書いた枠は、同じ精算の Z004 に写っていないので、照合すると空きと見て別の商品に割り当てうる。
    // 照合日時があれば key は最後に照合した精算回数なので、今の照合がこの締めのもの（33 §16.3 手順 2、D-183）
    if previous == Some(settlement_no) {
        return Ok(match system_repo::get_setting(conn, SNAPSHOT_AT_KEY)? {
            Some(_) => PluRegisterSnapshotRefresh::AlreadyCurrent(settlement),
            None => PluRegisterSnapshotRefresh::Unchanged,
        });
    }
    import_plu_register_snapshot(conn, bytes, settlement_no, release_issue_wait)?;
    Ok(PluRegisterSnapshotRefresh::Refreshed(settlement))
}

/// 照合の本体（33 §16.3 の表）。1 つの TX で枠・app_settings・操作ログを書く
fn import_plu_register_snapshot(
    conn: &mut DbConnection,
    raw_bytes: &[u8],
    settlement_no: i64,
    release_issue_wait: bool,
) -> Result<(), BizError> {
    let observed = z004_parser::parse_plu_register_snapshot(raw_bytes)
        .map_err(|error| BizError::ImportError(error.to_string()))?;
    let observed_numbers: BTreeMap<i64, String> = observed
        .iter()
        .filter_map(|slot| Some((slot.memory_no, slot.raw_code.clone()?)))
        .collect();
    let observed_codes: Vec<String> = observed_numbers.values().cloned().collect();
    let snapshot_at = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let tx = conn.transaction().map_err(db_tx_error)?;

    // 判定は照合の前の状態で行う（同じ照合の中で先に変えた枠の結果を、後の枠の判定に使わない）
    let before: HashMap<i64, PluSlot> = plu_slot_repo::list_slots(&tx)?
        .into_iter()
        .map(|slot| (slot.memory_no, slot))
        .collect();
    let managed_jans: HashSet<&str> = before
        .values()
        .filter(|slot| matches!(slot.status, PluSlotStatus::Reserved | PluSlotStatus::Active))
        .filter_map(|slot| slot.scanning_code.as_deref())
        .collect();
    // 同じ Z004 の中で同じ JAN を複数の空き枠で観測したら、最小の memory No. だけを採用する
    // （観測は IO-02 が memory No. の昇順に並べて返す。行の並びには依らない）
    let mut adopted: HashSet<String> = HashSet::new();
    let (mut conflict, mut missing, mut dropped, mut duplicate, mut released) = (0, 0, 0, 0, 0);
    let set_slot = |memory_no: i64, code: Option<&str>, status: PluSlotStatus, kept: &PluSlot| {
        let active = status == PluSlotStatus::Active;
        plu_slot_repo::update_slot(
            &tx,
            PluSlotUpdate {
                memory_no,
                scanning_code: code,
                status,
                reserved_at: active.then_some(kept.reserved_at.as_deref()).flatten(),
                activated_at: active.then_some(snapshot_at.as_str()),
                updated_at: &snapshot_at,
            },
        )
    };

    for observed_slot in observed.into_iter().filter(|slot| slot.memory_no >= 217) {
        let current = before.get(&observed_slot.memory_no).ok_or_else(|| {
            BizError::ImportError(format!(
                "PLU slot {} が存在しません",
                observed_slot.memory_no
            ))
        })?;
        let no = current.memory_no;
        let current_code = current.scanning_code.as_deref();
        match (observed_slot.raw_code.as_deref(), current.status) {
            (None, PluSlotStatus::Reserved) => {}
            (None, PluSlotStatus::Free) if current_code.is_none() => {}
            (None, PluSlotStatus::Free | PluSlotStatus::External) => {
                set_slot(no, None, PluSlotStatus::Free, current)?
            }
            (None, PluSlotStatus::Active) => {
                missing += 1;
                mark_target_products_dirty(&tx, current_code)?;
            }
            (Some(code), PluSlotStatus::Free) => {
                let eligible =
                    validate_plu_jan(Some(code)).is_ok() && has_target_product(&tx, code)?;
                if !eligible {
                    set_slot(no, Some(code), PluSlotStatus::External, current)?;
                } else if managed_jans.contains(code) || !adopted.insert(code.to_string()) {
                    duplicate += 1;
                    set_slot(no, Some(code), PluSlotStatus::External, current)?;
                } else {
                    set_slot(no, Some(code), PluSlotStatus::Active, current)?;
                }
            }
            (Some(code), PluSlotStatus::Reserved) if current_code == Some(code) => {
                set_slot(no, Some(code), PluSlotStatus::Active, current)?;
            }
            (Some(code), PluSlotStatus::Reserved) => {
                dropped += 1;
                set_slot(no, Some(code), PluSlotStatus::External, current)?;
            }
            (Some(code), PluSlotStatus::Active | PluSlotStatus::External)
                if current_code == Some(code) => {}
            (Some(code), PluSlotStatus::Active) => {
                // アプリが書く商品が無い JAN の枠は、レジ側の登録を書き直さない
                if current_code.map_or(Ok(false), |jan| has_target_product(&tx, jan))? {
                    conflict += 1;
                    mark_target_products_dirty(&tx, current_code)?;
                } else {
                    released += 1;
                    set_slot(no, Some(code), PluSlotStatus::External, current)?;
                }
            }
            (Some(code), PluSlotStatus::External) => {
                set_slot(no, Some(code), PluSlotStatus::External, current)?;
            }
        }
    }

    let (free_count, external_count, app_managed_count): (i64, i64, i64) = tx
        .query_row(
            "SELECT SUM(status='free'), SUM(status='external'), SUM(status IN ('reserved','active'))
             FROM plu_slots",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(crate::db::DbError::from)?;
    // 観測したが記録に無い番号（アプリの記録を保った枠の観測値と、枠を持たない memory No. の番号）を占有として残す。
    // 番号の占有の照合が読み、新しい発番は飛ばす（30 §4.3「既知の占有」、下の「番号だけの枠は占有で塞ぐ」）
    let recorded: HashSet<String> = plu_slot_repo::list_slots(&tx)?
        .into_iter()
        .filter_map(|slot| slot.scanning_code)
        .collect();
    let unrecorded: BTreeMap<i64, String> = observed_numbers
        .into_iter()
        .filter(|(_, code)| !recorded.contains(code))
        .collect();
    plu_slot_repo::replace_unrecorded_codes(&tx, &unrecorded)?;
    system_repo::upsert_setting(&tx, SNAPSHOT_AT_KEY, &snapshot_at)?;
    system_repo::upsert_setting(&tx, SNAPSHOT_SETTLEMENT_NO_KEY, &settlement_no.to_string())?;
    // 件数だけを残す（実コード・名称・単価は入れない）
    system_repo::insert_operation_log(
        &tx,
        &NewOperationLog {
            operation_type: "plu_register_snapshot_import".to_string(),
            summary: format!("レジ登録状況を読み込みました（conflict {conflict}件）"),
            detail_json: Some(
                serde_json::json!({
                    "free_count": free_count,
                    "external_count": external_count,
                    "app_managed_count": app_managed_count,
                    "conflict_count": conflict,
                    "missing_count": missing,
                    "dropped_count": dropped,
                    "duplicate_count": duplicate,
                    "released_count": released,
                })
                .to_string(),
            ),
        },
    )?;
    if release_issue_wait {
        instore_code::resume_issue_after_restore(&tx, &observed_codes)?;
    }
    tx.commit().map_err(db_tx_error)
}

pub fn get_plu_slot_summary(conn: &DbConnection) -> Result<PluRegisterSnapshotSummary, BizError> {
    let snapshot_at = system_repo::get_setting(conn, SNAPSHOT_AT_KEY)?;
    let key = system_repo::get_setting(conn, SNAPSHOT_SETTLEMENT_NO_KEY)?;
    // 照合日時が無ければ key は照合した締めとは限らない（restore の後・待つ印で覚えただけ。DR-3）
    let settlement_no = snapshot_at
        .as_ref()
        .and(key.as_deref())
        .and_then(parse_settlement_no);
    Ok(PluRegisterSnapshotSummary {
        snapshot_at,
        has_settlement_no: key.is_some(),
        settlement_no,
    })
}

/// 指定モードでPLUファイルを生成し、slot予約を永続化する。
///
/// 33-biz-plu-export-service.md セクション16.4
pub fn prepare_plu_export(
    conn: &mut DbConnection,
    req: PluExportPrepareRequest,
) -> Result<PluExportPreparedResult, BizError> {
    if system_repo::get_setting(conn, SNAPSHOT_AT_KEY)?.is_none() {
        // 文は止まった理由（一度も照合していない・restore の後）に依らない形。直し方は UI-08 の未照合の知らせが持つ
        return Err(BizError::ValidationFailed(
            "register_snapshot_required: レジの登録状況の照合が済んでいないので書き出せません。PLU 書出しの画面の案内に従ってください".to_string(),
        ));
    }
    let tx = conn.transaction().map_err(db_tx_error)?;
    // 群は、その JAN の対象の商品の全員で作る（Diff も。未反映の商品だけで比べると、共有 JAN の片方の変更を見逃す）
    let targets = product_repo::find_active_products_for_plu(&tx)?;
    let selected =
        |product: &ProductForPlu| req.mode == ExportMode::Full || product.product.plu_dirty;

    let mut excluded = Vec::new();
    let mut valid_groups: BTreeMap<String, Vec<&ProductForPlu>> = BTreeMap::new();
    for product in &targets {
        match validate_plu_jan(product.product.jan_code.as_deref()) {
            Ok(jan) => valid_groups
                .entry(jan.to_string())
                .or_default()
                .push(product),
            Err(reason) if selected(product) => excluded.push(excluded_product(product, reason)),
            Err(_) => {}
        }
    }

    let mut rows = Vec::new();
    let mut prepared_rows = Vec::new();
    let mut target_product_codes = Vec::new();
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    for (jan, group) in valid_groups {
        if !group.iter().any(|product| selected(product)) {
            continue;
        }
        let Some(first) = group_representative(&group) else {
            excluded.extend(
                group
                    .iter()
                    .map(|p| excluded_product(p, PluExcludedReason::GroupPriceMismatch)),
            );
            continue;
        };

        let slots = plu_slot_repo::find_slots_by_scanning_code(&tx, &jan)?;
        let reserve = |memory_no: i64, status: PluSlotStatus| {
            plu_slot_repo::update_slot(
                &tx,
                PluSlotUpdate {
                    memory_no,
                    scanning_code: Some(&jan),
                    status,
                    reserved_at: (status == PluSlotStatus::Reserved).then_some(now.as_str()),
                    activated_at: (status == PluSlotStatus::Active).then_some(now.as_str()),
                    updated_at: &now,
                },
            )
        };
        // sticky → 同じコードの external の採用（最小の memory No.）→ 最小の空き
        let memory_no = if let Some(slot) = slots
            .iter()
            .find(|slot| matches!(slot.status, PluSlotStatus::Reserved | PluSlotStatus::Active))
        {
            slot.memory_no
        } else if let Some(slot) = slots
            .iter()
            .find(|slot| slot.status == PluSlotStatus::External)
        {
            reserve(slot.memory_no, PluSlotStatus::Active)?;
            slot.memory_no
        } else if let Some(slot) = plu_slot_repo::find_min_free_slot(&tx)? {
            reserve(slot.memory_no, PluSlotStatus::Reserved)?;
            slot.memory_no
        } else {
            excluded.extend(
                group
                    .iter()
                    .map(|p| excluded_product(p, PluExcludedReason::NoFreeSlot)),
            );
            continue;
        };

        let row = export_row(memory_no, first);
        let group_codes: Vec<String> = group
            .iter()
            .map(|p| p.product.product_code.clone())
            .collect();
        target_product_codes.extend(group_codes.iter().cloned());
        prepared_rows.push(PluPreparedRow {
            memory_no,
            target_product_codes: group_codes,
            content_hash: row_content_hash(&row)?,
        });
        rows.push(row);
    }
    excluded.sort_by(|a, b| a.product_code.cmp(&b.product_code));

    rows.sort_by_key(|row| row.memory_no);
    prepared_rows.sort_by_key(|row| row.memory_no);
    let count = rows.len();

    if rows.is_empty() {
        return Err(BizError::ValidationFailed(build_all_excluded_message(
            &excluded,
        )));
    }

    let plu_output = plu_formatter::generate_plu_tsv(&rows).map_err(format_error)?;

    tx.commit().map_err(db_tx_error)?;

    Ok(PluExportPreparedResult {
        plu_output,
        count,
        target_product_codes,
        prepared_rows,
        excluded,
    })
}

/// 保存済み確認された商品のうち、出力の行が今も同じ分だけPLU未反映状態を解除する。
///
/// 33-biz-plu-export-service.md セクション16.5
pub fn confirm_plu_export_saved(
    conn: &mut DbConnection,
    req: PluExportConfirmRequest,
) -> Result<PluExportConfirmResult, BizError> {
    if req.product_codes.is_empty() {
        return Err(BizError::ValidationFailed(
            "書出し済みにする商品がありません".to_string(),
        ));
    }
    if req.prepared_rows.is_empty() {
        return Err(BizError::ValidationFailed(
            "prepared_rows が空です".to_string(),
        ));
    }
    let mut seen = HashSet::new();
    for code in &req.product_codes {
        if code.trim().is_empty() {
            return Err(BizError::ValidationFailed("商品コードが空です".to_string()));
        }
        if !seen.insert(code) {
            return Err(BizError::ValidationFailed(format!(
                "同じ商品コードが複数含まれています: {}",
                code
            )));
        }
    }

    let confirmed_at = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let mut updated_count = 0;
    let mut remaining_products = Vec::new();
    {
        let tx = conn.transaction().map_err(db_tx_error)?;

        let prepared_codes: BTreeSet<_> = req
            .prepared_rows
            .iter()
            .flat_map(|row| row.target_product_codes.iter().cloned())
            .collect();
        let request_codes: BTreeSet<_> = req.product_codes.iter().cloned().collect();
        // request の重複は上で拒んだので、数が合わなければ行の側に同じ商品コードが 2 回ある
        let prepared_len: usize = req
            .prepared_rows
            .iter()
            .map(|row| row.target_product_codes.len())
            .sum();
        if prepared_codes != request_codes || prepared_len != request_codes.len() {
            return Err(BizError::ValidationFailed(
                "prepare と confirm の商品集合が一致しません".to_string(),
            ));
        }
        // 今の商品から行を求め直すための、JAN ごとの対象の商品の全員（prepare と同じ出どころ）
        let targets = product_repo::find_active_products_for_plu(&tx)?;
        let mut memory_numbers = HashSet::new();
        for row in &req.prepared_rows {
            if !memory_numbers.insert(row.memory_no) {
                return Err(BizError::ValidationFailed(
                    "同じPLUメモリNo.が複数含まれています".to_string(),
                ));
            }
            let slot =
                plu_slot_repo::find_slot_by_memory_no(&tx, row.memory_no)?.ok_or_else(|| {
                    BizError::ValidationFailed(format!("PLU slot {} が存在しません", row.memory_no))
                })?;
            if row.target_product_codes.is_empty() {
                return Err(BizError::ValidationFailed(
                    "product行の商品集合が空です".to_string(),
                ));
            }
            if !matches!(slot.status, PluSlotStatus::Reserved | PluSlotStatus::Active) {
                return Err(BizError::ValidationFailed(
                    "PLU slot状態がprepare時と一致しません".to_string(),
                ));
            }
            let mut row_products = Vec::with_capacity(row.target_product_codes.len());
            for product_code in &row.target_product_codes {
                let product =
                    product_repo::find_by_product_code(&tx, product_code)?.ok_or_else(|| {
                        BizError::NotFound(format!("商品 {} が見つかりません", product_code))
                    })?;
                if product.product.jan_code.as_deref() != slot.scanning_code.as_deref() {
                    return Err(BizError::ValidationFailed(
                        "prepare と confirm のJAN/slot対応が一致しません".to_string(),
                    ));
                }
                row_products.push(product.product);
            }

            // 保存の後に出力の行が変わった商品は、未反映に残す（書き出した file は古い内容）。
            // 今の商品から行を作れない（PLU の文字コードで表せない名称など）ときも、行が変わった扱い
            let group: Vec<&ProductForPlu> = targets
                .iter()
                .filter(|p| p.product.jan_code.as_deref() == slot.scanning_code.as_deref())
                .collect();
            // 更新して数える・返すのは、保存時の商品のうち今も対象の商品だけ（廃番・対象外にした商品は変えない）
            row_products.retain(|product| {
                group
                    .iter()
                    .any(|p| p.product.product_code == product.product_code)
            });
            let current_hash = group_representative(&group)
                .and_then(|first| row_content_hash(&export_row(slot.memory_no, first)).ok());
            if current_hash.as_deref() != Some(row.content_hash.as_str()) {
                // 反映済みだった商品（代表が廃番になった群の残り）も未反映にして、
                // 結果と未反映の一覧をそろえ、次の差分で書き出せるようにする
                let dirty = ProductUpdates {
                    plu_dirty: Some(true),
                    ..Default::default()
                };
                // 代表は群の最小の商品コード（group_representative）。保存の時点の群は行の商品の全員
                let current_first = group.iter().map(|p| &p.product.product_code).min();
                let reason = if current_first != row.target_product_codes.iter().min() {
                    PluRemainingReason::RepresentativeChanged
                } else {
                    PluRemainingReason::ContentChanged
                };
                for product in row_products {
                    if !product.plu_dirty {
                        product_repo::update_product(&tx, &product.product_code, &dirty)?;
                    }
                    remaining_products.push(PluRemainingProduct {
                        product_code: product.product_code,
                        name: product.name,
                        reason,
                    });
                }
                continue;
            }

            if slot.status == PluSlotStatus::Reserved {
                plu_slot_repo::update_slot(
                    &tx,
                    PluSlotUpdate {
                        memory_no: slot.memory_no,
                        scanning_code: slot.scanning_code.as_deref(),
                        status: PluSlotStatus::Active,
                        reserved_at: slot.reserved_at.as_deref(),
                        activated_at: Some(&confirmed_at),
                        updated_at: &confirmed_at,
                    },
                )?;
            }
            let updates = ProductUpdates {
                plu_dirty: Some(false),
                plu_exported_at: Some(Some(confirmed_at.clone())),
                ..Default::default()
            };
            for product in &row_products {
                if !product_repo::update_product(&tx, &product.product_code, &updates)? {
                    return Err(BizError::NotFound(format!(
                        "商品 {} が見つかりません",
                        product.product_code
                    )));
                }
            }
            // 件数は、確認の前に未反映だった商品だけ（反映済みの商品を「外した」と数えない）
            updated_count += row_products.iter().filter(|p| p.plu_dirty).count();
        }

        system_repo::insert_operation_log(
            &tx,
            &NewOperationLog {
                operation_type: "plu_export".to_string(),
                summary: format!("PLU書出し済み確認を記録しました（{updated_count}件）"),
                detail_json: Some(
                    serde_json::json!({
                        "count": updated_count,
                        "product_count": updated_count,
                        "remaining_count": remaining_products.len(),
                        "confirmed_at": confirmed_at,
                    })
                    .to_string(),
                ),
            },
        )?;
        tx.commit().map_err(db_tx_error)?;
    }

    Ok(PluExportConfirmResult {
        updated_count,
        confirmed_at,
        remaining_products,
    })
}

/// plu_dirty=1の商品一覧を返す（UI-08の差分対象プレビュー用）
///
/// 33-biz-plu-export-service.md セクション16.6.1
pub fn list_plu_dirty(conn: &DbConnection) -> Result<Vec<Product>, BizError> {
    Ok(product_repo::find_plu_dirty_products(conn)?)
}

fn validate_plu_jan(jan_code: Option<&str>) -> Result<&str, PluExcludedReason> {
    let Some(jan) = jan_code else {
        return Err(PluExcludedReason::MissingJan);
    };
    if jan.len() != 13 || !jan.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(PluExcludedReason::InvalidJanFormat);
    }
    if !plu_formatter::is_valid_ean13_code(jan) {
        return Err(PluExcludedReason::InvalidCheckDigit);
    }
    Ok(jan)
}

fn excluded_product(product: &ProductForPlu, reason: PluExcludedReason) -> PluExcludedProduct {
    PluExcludedProduct {
        product_code: product.product.product_code.clone(),
        jan_code: product.product.jan_code.clone(),
        name: product.product.name.clone(),
        memory_no: None,
        reason,
    }
}

/// 同じ JAN の対象の商品の群の代表（商品コードの最小。D-028）。売価か税率がそろわなければ None
fn group_representative<'a>(group: &[&'a ProductForPlu]) -> Option<&'a ProductForPlu> {
    let first = *group
        .iter()
        .min_by(|a, b| a.product.product_code.cmp(&b.product.product_code))?;
    group
        .iter()
        .all(|p| {
            p.product.selling_price == first.product.selling_price
                && p.product.tax_rate == first.product.tax_rate
        })
        .then_some(first)
}

fn export_row(memory_no: i64, product: &ProductForPlu) -> PluExportRow {
    PluExportRow {
        memory_no,
        product_code: product.product.product_code.clone(),
        jan_code: product.product.jan_code.clone(),
        name: product.product.name.clone(),
        selling_price: product.product.selling_price,
        tax_rate: product.product.tax_rate.as_str().to_string(),
        department_name: product.department_name.clone(),
    }
}

/// 同じ JAN の対象の商品の群の代表と、その群が今レジへ出す行
pub(crate) struct RepresentativeRow {
    pub product_code: String,
    /// memory No. を固定した 1 行の byte 列。行を作れない（名称を PLU の文字コードで表せないなど）ときは None
    pub row: Option<Vec<u8>>,
}

/// その JAN の対象の商品の群の代表と行。群が無い・売価か税率がそろわないときは None。
/// 行を作れないときも代表は返す（交代した代表を黙って残さず、次の差分で文字コードの検査が名指せるように）。
/// BIZ-01 が、商品の変更の前後で出力の行が変わったかを比べる（33 §16.6）
pub(crate) fn representative_row(
    conn: &DbConnection,
    jan_code: &str,
) -> Result<Option<RepresentativeRow>, BizError> {
    let targets = product_repo::find_active_products_for_plu_by_jan(conn, jan_code)?;
    let group: Vec<&ProductForPlu> = targets.iter().collect();
    Ok(group_representative(&group).map(|first| {
        let row = export_row(SCANNING_PLU_MEMORY_START as i64, first);
        RepresentativeRow {
            product_code: first.product.product_code.clone(),
            row: plu_formatter::format_plu_row(&row).ok(),
        }
    }))
}

/// 照合の値。入力は IO-04 が file に書く 1 行の byte 列だけ（切り詰めで落ちる名称の末尾は入らない）
fn row_content_hash(row: &PluExportRow) -> Result<String, BizError> {
    let bytes = plu_formatter::format_plu_row(row).map_err(format_error)?;
    Ok(format!("{:x}", Sha256::digest(&bytes)))
}

fn format_error(error: plu_formatter::PluFormatError) -> BizError {
    BizError::ExportError(format!("PLUファイルの生成に失敗しました: {}", error))
}

/// 精算回数と精算日時（IO-02 の精算の識別メタ）。読めない bytes・読めない精算回数は None
fn read_settlement(bytes: &[u8]) -> Option<PluRegisterSnapshotSettlement> {
    let metadata = z004_parser::parse_z004(bytes).ok()?.settlement_metadata?;
    Some(PluRegisterSnapshotSettlement {
        settlement_no: parse_settlement_no(metadata.settlement_no.as_deref()?)?,
        settled_at: metadata.settled_at,
    })
}

fn build_all_excluded_message(excluded: &[PluExcludedProduct]) -> String {
    let details = excluded
        .iter()
        .map(|p| format!("{}（{}）", p.product_code, excluded_reason_label(&p.reason)))
        .collect::<Vec<_>>()
        .join("、");
    // 案内は除外の理由に結ぶ: 空き枠の不足・売価と税率の不一致は、JAN を直しても書き出せない
    let jan_guidance = if excluded.iter().any(|p| {
        matches!(
            p.reason,
            PluExcludedReason::MissingJan
                | PluExcludedReason::InvalidJanFormat
                | PluExcludedReason::InvalidCheckDigit
        )
    }) {
        "商品マスタで13桁JANを確認してください。"
    } else {
        ""
    };
    format!("PLUファイルに書き出せる商品がありません。{jan_guidance}対象: {details}")
}

fn excluded_reason_label(reason: &PluExcludedReason) -> &'static str {
    match reason {
        PluExcludedReason::MissingJan => "JAN未登録",
        PluExcludedReason::InvalidJanFormat => "JANが13桁ではありません",
        PluExcludedReason::InvalidCheckDigit => "JANのチェックディジットが不正です",
        PluExcludedReason::GroupPriceMismatch => "同じJANの商品で売価または税率が一致していません",
        PluExcludedReason::NoFreeSlot => "レジの空きスロットがありません",
    }
}

fn db_tx_error(error: rusqlite::Error) -> BizError {
    BizError::DatabaseError(crate::db::DbError::QueryFailed(error.to_string()))
}

/// その JAN に対象の商品（`plu_target=1`・未廃番）があるか
fn has_target_product(conn: &DbConnection, jan_code: &str) -> Result<bool, BizError> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM products WHERE jan_code=?1 AND plu_target=1 AND is_discontinued=0)",
        rusqlite::params![jan_code],
        |row| row.get(0),
    ).map_err(crate::db::DbError::from)?)
}

fn mark_target_products_dirty(conn: &DbConnection, jan_code: Option<&str>) -> Result<(), BizError> {
    if let Some(jan_code) = jan_code {
        conn.execute(
            "UPDATE products SET plu_dirty=1 WHERE jan_code=?1 AND plu_target=1",
            rusqlite::params![jan_code],
        )
        .map_err(crate::db::DbError::from)?;
    }
    Ok(())
}

// ===========================================================================
// テスト
// ===========================================================================

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::db::product_repo::{self, NewProduct};
    use crate::db::test_support::setup_test_db;

    fn valid_jan_from_seed(seed: u64) -> String {
        let body = format!("{:012}", 490_000_000_000_u64 + seed);
        let sum: u32 = body
            .chars()
            .enumerate()
            .map(|(idx, ch)| {
                let digit = ch.to_digit(10).unwrap();
                if idx % 2 == 0 {
                    digit
                } else {
                    digit * 3
                }
            })
            .sum();
        let check = (10 - (sum % 10)) % 10;
        format!("{}{}", body, check)
    }

    fn jan_seed_from_product_code(product_code: &str) -> u64 {
        product_code
            .bytes()
            .fold(0_u64, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u64))
            % 900_000
    }

    /// テスト用に商品を登録するヘルパー
    fn seed_product_for_plu(
        conn: &DbConnection,
        product_code: &str,
        name: &str,
        department_id: i64,
        is_discontinued: bool,
        plu_dirty: bool,
    ) {
        let jan_code = valid_jan_from_seed(jan_seed_from_product_code(product_code));
        seed_product_for_plu_with_jan(
            conn,
            product_code,
            Some(&jan_code),
            name,
            department_id,
            is_discontinued,
            plu_dirty,
        );
    }

    /// 照合日時も書く。restore の後の gate の test では使わない
    fn seed_product_for_plu_with_jan(
        conn: &DbConnection,
        product_code: &str,
        jan_code: Option<&str>,
        name: &str,
        department_id: i64,
        is_discontinued: bool,
        plu_dirty: bool,
    ) {
        let product = NewProduct {
            instore_code: None,
            product_code: product_code.to_string(),
            jan_code: jan_code.map(String::from),
            name: name.to_string(),
            department_id,
            supplier_id: None,
            selling_price: 500,
            cost_price_centi: 300,
            tax_rate: "10".to_string(),
            maker_code: None,
            stock_quantity: 10,
            stock_unit: "pcs".to_string(),
            is_discontinued,
            plu_dirty,
            plu_exported_at: None,
            plu_target: true,
            pos_stock_sync: true,
        };
        product_repo::insert_product(conn, &product).unwrap();
        system_repo::upsert_setting(conn, "plu_register_snapshot_at", "2026-08-18T00:00:00")
            .unwrap();
    }

    /// 今の商品から求めた行の照合の値（test の fixture 用。無い商品は一致しない値）
    fn current_hash(conn: &DbConnection, memory_no: i64, product_code: &str) -> String {
        product_repo::find_active_products_for_plu(conn)
            .unwrap()
            .iter()
            .find(|product| product.product.product_code == product_code)
            .map(|product| row_content_hash(&export_row(memory_no, product)).unwrap())
            .unwrap_or_else(|| "no-such-product".to_string())
    }

    fn prepared_rows_for_codes(conn: &DbConnection, codes: &[String]) -> Vec<PluPreparedRow> {
        let now = "2026-08-18T00:00:00";
        let mut rows = Vec::new();
        for (index, code) in codes
            .iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .enumerate()
        {
            let memory_no = 217 + index as i64;
            let scanning_code = product_repo::find_by_product_code(conn, code)
                .unwrap()
                .and_then(|product| product.product.jan_code)
                .unwrap_or_else(|| format!("SYNTH-{index}"));
            plu_slot_repo::update_slot(
                conn,
                PluSlotUpdate {
                    memory_no,
                    scanning_code: Some(&scanning_code),
                    status: PluSlotStatus::Reserved,
                    reserved_at: Some(now),
                    activated_at: None,
                    updated_at: now,
                },
            )
            .unwrap();
            rows.push(PluPreparedRow {
                memory_no,
                target_product_codes: vec![(*code).clone()],
                content_hash: current_hash(conn, memory_no, code),
            });
        }
        rows
    }

    /// 合成の全枠の Z004（layout A、CP932・CRLF、5,000 行）。`codes` に無い枠は空
    pub(crate) fn snapshot_bytes(settlement_no: &str, codes: &[(i64, String)]) -> Vec<u8> {
        let by_memory: std::collections::HashMap<i64, &str> = codes
            .iter()
            .map(|(memory_no, code)| (*memory_no, code.as_str()))
            .collect();
        let mut text = format!(
            "\"マシンNo.   \",\"0001\"\r\n\"ファイル    \",\"Z004_SYNTH\"\r\n\"精算回数    \",\"{settlement_no}\"\r\n\"日付        \",\"2026-08-15\"\r\n\"時刻        \",\"18:30\"\r\n\r\n\"メモリNo.\",\"ｽｷｬﾆﾝｸﾞｺｰﾄﾞ\",\"名称\",\"個数\",\"金額\"\r\n"
        );
        for memory_no in 1..=5_000 {
            let code = by_memory
                .get(&(memory_no as i64))
                .copied()
                .unwrap_or("00000000000000");
            text.push_str(&format!("{memory_no},{code},,0,0\r\n"));
        }
        let (bytes, _, _) = encoding_rs::SHIFT_JIS.encode(&text);
        bytes.into_owned()
    }

    fn put_slot(conn: &DbConnection, memory_no: i64, code: Option<&str>, status: PluSlotStatus) {
        let activated = (status == PluSlotStatus::Active).then_some("2026-08-17T00:00:00");
        let reserved = (status == PluSlotStatus::Reserved).then_some("2026-08-17T00:00:00");
        plu_slot_repo::update_slot(
            conn,
            PluSlotUpdate {
                memory_no,
                scanning_code: code,
                status,
                reserved_at: reserved,
                activated_at: activated,
                updated_at: "2026-08-17T00:00:00",
            },
        )
        .unwrap();
    }

    fn slot(conn: &DbConnection, memory_no: i64) -> PluSlot {
        plu_slot_repo::find_slot_by_memory_no(conn, memory_no)
            .unwrap()
            .unwrap()
    }

    fn prepare(conn: &mut DbConnection, mode: ExportMode) -> PluExportPreparedResult {
        prepare_plu_export(conn, PluExportPrepareRequest { mode }).unwrap()
    }

    fn memory_numbers(result: &PluExportPreparedResult) -> Vec<i64> {
        result
            .prepared_rows
            .iter()
            .map(|row| row.memory_no)
            .collect()
    }

    fn set_plu_state(conn: &DbConnection, product_code: &str, plu_target: bool, plu_dirty: bool) {
        conn.execute(
            "UPDATE products SET plu_target=?2, plu_dirty=?3 WHERE product_code=?1",
            rusqlite::params![product_code, plu_target, plu_dirty],
        )
        .unwrap();
    }

    fn plu_dirty(conn: &DbConnection, product_code: &str) -> bool {
        product_repo::find_by_product_code(conn, product_code)
            .unwrap()
            .unwrap()
            .product
            .plu_dirty
    }

    /// 枠・app_settings・操作ログの全行（照合しないときに何も変わらないことの比較用）
    fn reconcile_state(conn: &DbConnection) -> Vec<Vec<Vec<rusqlite::types::Value>>> {
        use crate::db::test_support::dump;
        vec![
            dump(conn, "SELECT * FROM plu_slots ORDER BY memory_no"),
            dump(conn, "SELECT * FROM app_settings ORDER BY key"),
            dump(conn, "SELECT * FROM operation_logs ORDER BY id"),
            dump(
                conn,
                "SELECT product_code, plu_dirty FROM products ORDER BY 1",
            ),
        ]
    }

    #[test]
    fn test_prepare_plu_export_req907_requires_snapshot_without_writes() {
        // REQ-907 / 33 §16.3 の gate: 一度も照合していなければ、空きを仮定せずに拒む
        // 拒否の文は止まった理由に依らない（restore の後も同じ文。直し方は UI-08 が出す）
        let (_dir, mut conn) = setup_test_db();
        let summary = get_plu_slot_summary(&conn).unwrap();
        assert_eq!(summary.snapshot_at, None);
        assert!(!summary.has_settlement_no);
        let before = reconcile_state(&conn);
        let result = prepare_plu_export(
            &mut conn,
            PluExportPrepareRequest {
                mode: ExportMode::Full,
            },
        );
        assert!(
            matches!(result, Err(BizError::ValidationFailed(ref message)) if message == "register_snapshot_required: レジの登録状況の照合が済んでいないので書き出せません。PLU 書出しの画面の案内に従ってください"),
            "{result:?}"
        );
        assert_eq!(reconcile_state(&conn), before);
    }

    #[test]
    fn test_import_plu_register_snapshot_req907_reconciliation_table() {
        // REQ-907 / BIZ-04-D3: 33 §16.3 の表の行ごと。判定は照合の前の状態で行う
        let (_dir, mut conn) = setup_test_db();
        let jan = |seed| valid_jan_from_seed(seed);
        let seed = |code: &str, jan: &str, plu_target: bool| {
            seed_product_for_plu_with_jan(&conn, code, Some(jan), code, 1, false, false);
            set_plu_state(&conn, code, plu_target, false);
        };
        let (eligible, managed_active, managed_reserved) = (jan(81), jan(86), jan(87));
        let (missing, conflict, reserved_same, dropped) = (jan(82), jan(83), jan(84), jan(85));
        let (untargeted, no_product, off_target, dropped_then_seen) =
            (jan(88), jan(89), jan(90), jan(91));
        seed("SNAP-ELIG", &eligible, true);
        seed("SNAP-MANAGED-A", &managed_active, true);
        seed("SNAP-MANAGED-R", &managed_reserved, true);
        seed("SNAP-MISS", &missing, true);
        seed("SNAP-MISS-OFF", &missing, false);
        seed("SNAP-CONFLICT", &conflict, true);
        seed("SNAP-UNTARGETED", &untargeted, false);
        seed("SNAP-OFF", &off_target, false);
        seed("SNAP-PRE", &dropped_then_seen, true);
        system_repo::delete_setting(&conn, SNAPSHOT_AT_KEY).unwrap();

        put_slot(&conn, 219, Some("RES-EMPTY"), PluSlotStatus::Reserved);
        put_slot(&conn, 220, Some(&reserved_same), PluSlotStatus::Reserved);
        put_slot(&conn, 221, Some(&missing), PluSlotStatus::Active);
        put_slot(&conn, 222, Some(&conflict), PluSlotStatus::Active);
        put_slot(&conn, 223, Some("EXT-EMPTY"), PluSlotStatus::External);
        put_slot(&conn, 224, Some("EXT-SAME"), PluSlotStatus::External);
        put_slot(&conn, 225, Some("EXT-OLD"), PluSlotStatus::External);
        put_slot(&conn, 229, Some(&dropped), PluSlotStatus::Reserved);
        put_slot(&conn, 231, Some(&managed_active), PluSlotStatus::Active);
        put_slot(&conn, 233, Some(&managed_reserved), PluSlotStatus::Reserved);
        put_slot(&conn, 235, Some(&untargeted), PluSlotStatus::Active);
        put_slot(&conn, 236, Some(&no_product), PluSlotStatus::Active);
        put_slot(
            &conn,
            239,
            Some(&dropped_then_seen),
            PluSlotStatus::Reserved,
        );
        let untouched_free = slot(&conn, 238);

        import_plu_register_snapshot(
            &mut conn,
            &snapshot_bytes(
                "0042",
                &[
                    (217, eligible.clone()),
                    (218, eligible.clone()),
                    (220, reserved_same.clone()),
                    (222, "DIFFERENT-A".to_string()),
                    (224, "EXT-SAME".to_string()),
                    (225, "EXT-NEW".to_string()),
                    (229, "DIFFERENT-R".to_string()),
                    (230, "12345678EEEEEE".to_string()),
                    (231, managed_active.clone()),
                    (232, managed_active.clone()),
                    (234, managed_reserved.clone()),
                    (235, "DIFFERENT-U".to_string()),
                    (236, "DIFFERENT-N".to_string()),
                    (237, off_target.clone()),
                    (239, "DIFFERENT-P".to_string()),
                    (240, dropped_then_seen.clone()),
                ],
            ),
            42,
            false,
        )
        .unwrap();

        let state = |memory_no| {
            let slot = slot(&conn, memory_no);
            (slot.status, slot.scanning_code)
        };
        let code = |value: &str| Some(value.to_string());
        use PluSlotStatus::{Active, External, Free, Reserved};
        // occupied × free: 対象の JAN は最小の番号だけ採用し、残りは external（観測コードを保持）
        assert_eq!(state(217), (Active, code(&eligible)));
        assert!(slot(&conn, 217).activated_at.is_some());
        assert_eq!(state(218), (External, code(&eligible)));
        // 空 × reserved は維持、同一コード × reserved は active（reserved_at は保つ）
        assert_eq!(state(219), (Reserved, code("RES-EMPTY")));
        assert_eq!(state(220), (Active, code(&reserved_same)));
        assert_eq!(
            slot(&conn, 220).reserved_at.as_deref(),
            Some("2026-08-17T00:00:00")
        );
        // 空 × active は維持して missing、別コード × active（対象の商品あり）は維持して conflict
        assert_eq!(state(221), (Active, code(&missing)));
        assert_eq!(state(222), (Active, code(&conflict)));
        // 空 × external は free、同一コードは維持、別コードは観測値で更新
        assert_eq!(state(223), (Free, None));
        assert_eq!(state(224), (External, code("EXT-SAME")));
        assert_eq!(state(225), (External, code("EXT-NEW")));
        // 別コード × reserved は external（reservation_dropped）
        assert_eq!(state(229), (External, code("DIFFERENT-R")));
        // occupied × free: 対象の JAN でないコードは external
        assert_eq!(state(230), (External, code("12345678EEEEEE")));
        assert_eq!(state(237), (External, code(&off_target)));
        // アプリの枠を持つ JAN の重複の観測は external。アプリの枠は変えない
        assert_eq!(state(231), (Active, code(&managed_active)));
        assert_eq!(state(232), (External, code(&managed_active)));
        assert_eq!(state(233), (Reserved, code(&managed_reserved)));
        assert_eq!(state(234), (External, code(&managed_reserved)));
        // 別コード × active（対象の商品が無い JAN）は external
        assert_eq!(state(235), (External, code("DIFFERENT-U")));
        assert_eq!(state(236), (External, code("DIFFERENT-N")));
        // 照合の前の状態で判定: 239 の予約が同じ照合で落ちても、240 の観測は「アプリの枠を持つ JAN」の重複
        assert_eq!(state(239), (External, code("DIFFERENT-P")));
        assert_eq!(state(240), (External, code(&dropped_then_seen)));
        // 空 × free は何も書かない
        assert_eq!(slot(&conn, 238), untouched_free);

        // dirty にするのは plu_target=1 の商品だけ
        for (product_code, expected) in [
            ("SNAP-MISS", true),
            ("SNAP-MISS-OFF", false),
            ("SNAP-CONFLICT", true),
            ("SNAP-UNTARGETED", false),
            ("SNAP-ELIG", false),
        ] {
            assert_eq!(plu_dirty(&conn, product_code), expected, "{product_code}");
        }

        let summary = get_plu_slot_summary(&conn).unwrap();
        assert_eq!(
            summary.snapshot_at,
            system_repo::get_setting(&conn, SNAPSHOT_AT_KEY).unwrap()
        );
        assert!(summary.snapshot_at.is_some());
        assert_eq!(summary.settlement_no, Some(42));
        assert_eq!(
            system_repo::get_setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY)
                .unwrap()
                .as_deref(),
            Some("42")
        );
        let detail: String = conn
            .query_row(
                "SELECT detail_json FROM operation_logs WHERE operation_type='plu_register_snapshot_import'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let detail: serde_json::Value = serde_json::from_str(&detail).unwrap();
        assert_eq!(
            detail,
            serde_json::json!({
                "free_count": 4_784 - 19,
                "external_count": 12,
                "app_managed_count": 7,
                "conflict_count": 1,
                "missing_count": 1,
                "dropped_count": 2,
                "duplicate_count": 4,
                "released_count": 2,
            })
        );
    }

    #[test]
    fn test_import_plu_register_snapshot_req907_rolls_back_settings_log_and_slots() {
        // REQ-907: 照合の枠・key・操作ログは 1 つの TX。途中の失敗で何も残らない
        let (_dir, mut conn) = setup_test_db();
        system_repo::upsert_setting(&conn, SNAPSHOT_AT_KEY, "before-at").unwrap();
        system_repo::upsert_setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY, "7").unwrap();
        put_slot(&conn, 218, Some("EXT-EMPTY"), PluSlotStatus::External);
        // 操作ログの INSERT（TX の最後の書込み）を失敗させる
        conn.execute_batch(
            "CREATE TRIGGER fail_snapshot_log BEFORE INSERT ON operation_logs
             WHEN NEW.operation_type = 'plu_register_snapshot_import'
             BEGIN SELECT RAISE(ABORT, 'injected'); END;",
        )
        .unwrap();
        let before = reconcile_state(&conn);

        let result = import_plu_register_snapshot(
            &mut conn,
            &snapshot_bytes("0008", &[(217, "12345678EEEEEE".to_string())]),
            8,
            false,
        );

        assert!(matches!(result, Err(BizError::DatabaseError(_))));
        assert_eq!(reconcile_state(&conn), before);
    }

    #[test]
    fn test_refresh_plu_register_snapshot_from_sd_req907_picks_max_settlement_no() {
        // REQ-907 / 33 §16.3 手順 1〜2: 精算回数が最大の 1 本だけを照合する
        let (_dir, mut conn) = setup_test_db();
        let at = |memory_no: i64, code: &str| vec![(memory_no, code.to_string())];
        let files = vec![
            snapshot_bytes("0003", &at(300, "OLD-3")),
            b"not a z004".to_vec(),
            snapshot_bytes("0010", &at(301, "NEW-10")),
            snapshot_bytes("x1", &at(302, "BAD-NO")),
            snapshot_bytes("0007", &at(303, "OLD-7")),
        ];

        let refresh = refresh_plu_register_snapshot_from_sd(&mut conn, &files).unwrap();

        assert!(matches!(refresh, PluRegisterSnapshotRefresh::Refreshed(_)));
        assert_eq!(slot(&conn, 301).scanning_code.as_deref(), Some("NEW-10"));
        for memory_no in [300, 302, 303] {
            assert_eq!(slot(&conn, memory_no).status, PluSlotStatus::Free);
        }
        assert_eq!(
            system_repo::get_setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY)
                .unwrap()
                .as_deref(),
            Some("10")
        );

        // 同じ精算回数で bytes の違う 2 本は照合しない。bytes が同じなら照合する
        let before = reconcile_state(&conn);
        let ambiguous = vec![
            snapshot_bytes("0011", &at(304, "A")),
            snapshot_bytes("0011", &at(305, "B")),
        ];
        assert!(matches!(
            refresh_plu_register_snapshot_from_sd(&mut conn, &ambiguous).unwrap(),
            PluRegisterSnapshotRefresh::Unchanged
        ));
        assert_eq!(reconcile_state(&conn), before);
        let same = vec![ambiguous[0].clone(), ambiguous[0].clone()];
        assert!(matches!(
            refresh_plu_register_snapshot_from_sd(&mut conn, &same).unwrap(),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        assert_eq!(slot(&conn, 304).scanning_code.as_deref(), Some("A"));
    }

    #[test]
    fn test_refresh_plu_register_snapshot_from_sd_req907_key_comparison() {
        // REQ-907 / 33 §16.3 手順 2〜3: key が無い・より大きいときだけ照合する。ほかは何も変えない
        // （等しいときは照合日時の有無で結果の種類だけが分かれる。equal_settlement_no_is_current_only_with_snapshot_at の test）
        let (_dir, mut conn) = setup_test_db();
        let file = |settlement_no: &str| {
            vec![snapshot_bytes(
                settlement_no,
                &[(300, format!("CODE-{settlement_no}"))],
            )]
        };
        // key が無い → 照合する
        assert!(matches!(
            refresh_plu_register_snapshot_from_sd(&mut conn, &file("0010")).unwrap(),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));

        type Case = (
            &'static str,
            Vec<Vec<u8>>,
            fn(&PluRegisterSnapshotRefresh) -> bool,
        );
        let unchanged: fn(&PluRegisterSnapshotRefresh) -> bool =
            |refresh| matches!(refresh, PluRegisterSnapshotRefresh::Unchanged);
        let cases: [Case; 4] = [
            ("等しい", file("0010"), |refresh| {
                matches!(refresh, PluRegisterSnapshotRefresh::AlreadyCurrent(_))
            }),
            ("小さい", file("0009"), |refresh| {
                matches!(refresh, PluRegisterSnapshotRefresh::SkippedOlder)
            }),
            ("使える Z004 が無い", vec![b"garbage".to_vec()], unchanged),
            ("Z004 が 0 本", Vec::new(), unchanged),
        ];
        for (label, files, expected) in cases {
            let before = reconcile_state(&conn);
            let refresh = refresh_plu_register_snapshot_from_sd(&mut conn, &files).unwrap();
            assert!(expected(&refresh), "{label}: {refresh:?}");
            assert_eq!(reconcile_state(&conn), before, "{label}");
        }

        // より大きい → 照合する
        assert!(matches!(
            refresh_plu_register_snapshot_from_sd(&mut conn, &file("0011")).unwrap(),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        assert_eq!(slot(&conn, 300).scanning_code.as_deref(), Some("CODE-0011"));
        assert_eq!(
            system_repo::get_setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY)
                .unwrap()
                .as_deref(),
            Some("11")
        );

        // key が整数として読めない → 大きい精算回数でも照合しない
        system_repo::upsert_setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY, "1x").unwrap();
        let before = reconcile_state(&conn);
        assert!(unchanged(
            &refresh_plu_register_snapshot_from_sd(&mut conn, &file("0099")).unwrap()
        ));
        assert_eq!(reconcile_state(&conn), before);
    }

    /// `snapshot_bytes` の「時刻」行の値を置き換える（ほかの行に `18:30` は無い）
    fn snapshot_bytes_at(settlement_no: &str, time: &str, codes: &[(i64, String)]) -> Vec<u8> {
        let bytes = snapshot_bytes(settlement_no, codes);
        let (text, _, _) = encoding_rs::SHIFT_JIS.decode(&bytes);
        let text = text.replacen("\"18:30\"", &format!("\"{time}\""), 1);
        encoding_rs::SHIFT_JIS.encode(&text).0.into_owned()
    }

    fn settlement(settlement_no: i64, settled_at: Option<&str>) -> PluRegisterSnapshotSettlement {
        PluRegisterSnapshotSettlement {
            settlement_no,
            settled_at: settled_at.map(str::to_string),
        }
    }

    #[test]
    fn test_refresh_plu_register_snapshot_from_sd_req907_refreshed_returns_selected_settlement() {
        // REQ-907 / 33 §16.3 手順 2（D-183 の AC1）: 照合した結果は、選んだ最大の 1 本の精算回数と精算日時を返す
        // （窓のほかの Z004・前回の照合の値でない）。時刻の壊れた Z004 でも照合は成り立ち、精算日時だけが None
        let (_dir, mut conn) = setup_test_db();
        let files = vec![
            snapshot_bytes_at("0003", "17:00", &[]),
            snapshot_bytes_at("0010", "19:05", &[(300, "NEW-10".to_string())]),
            snapshot_bytes_at("0007", "20:00", &[]),
        ];
        assert_eq!(
            refresh_plu_register_snapshot_from_sd(&mut conn, &files).unwrap(),
            PluRegisterSnapshotRefresh::Refreshed(settlement(10, Some("2026-08-15T19:05")))
        );
        assert_eq!(slot(&conn, 300).scanning_code.as_deref(), Some("NEW-10"));

        let broken = vec![
            snapshot_bytes_at("0011", "25:00", &[(301, "NEW-11".to_string())]),
            snapshot_bytes_at("0010", "19:05", &[]),
        ];
        assert_eq!(
            refresh_plu_register_snapshot_from_sd(&mut conn, &broken).unwrap(),
            PluRegisterSnapshotRefresh::Refreshed(settlement(11, None))
        );
        assert_eq!(slot(&conn, 301).scanning_code.as_deref(), Some("NEW-11"));
        assert_eq!(
            setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY).as_deref(),
            Some("11")
        );
    }

    #[test]
    fn test_refresh_plu_register_snapshot_from_sd_req907_equal_settlement_no_is_current_only_with_snapshot_at(
    ) {
        // REQ-907 / 33 §16.3 手順 2（D-183 の AC2、O3）: 選んだ精算回数が key と等しく照合日時があるときだけ既に照合済みで、
        // 照合した締めの値を返し、何も書かない。照合日時が無い等しい SD・待つ印・同じ精算回数で中身の違う Z004 は Unchanged
        let (_dir, mut conn) = setup_test_db();
        let sd = |time: &str| vec![snapshot_bytes_at("0042", time, &occupied_217())];
        assert!(matches!(
            refresh_plu_register_snapshot_from_sd(&mut conn, &sd("17:30")).unwrap(),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));

        // 照合日時がある: 既に照合済み。値は今回の読取りで選んだ 1 本のもの
        let before = reconcile_state(&conn);
        assert_eq!(
            refresh_plu_register_snapshot_from_sd(&mut conn, &sd("17:31")).unwrap(),
            PluRegisterSnapshotRefresh::AlreadyCurrent(settlement(42, Some("2026-08-15T17:31")))
        );
        assert_eq!(reconcile_state(&conn), before);

        // 同じ読取りの中に同じ精算回数で中身の違う Z004: 照合しない
        let ambiguous = vec![
            snapshot_bytes_at("0042", "17:30", &[]),
            sd("17:30").remove(0),
        ];
        assert_eq!(
            refresh_plu_register_snapshot_from_sd(&mut conn, &ambiguous).unwrap(),
            PluRegisterSnapshotRefresh::Unchanged
        );
        assert_eq!(reconcile_state(&conn), before);

        // 照合日時が無い（引き継がなかった restore の後・migration の後）: 照合していないので Unchanged
        system_repo::delete_setting(&conn, SNAPSHOT_AT_KEY).unwrap();
        let before = reconcile_state(&conn);
        assert_eq!(
            refresh_plu_register_snapshot_from_sd(&mut conn, &sd("17:30")).unwrap(),
            PluRegisterSnapshotRefresh::Unchanged
        );
        assert_eq!(reconcile_state(&conn), before);

        // 待つ印で等しい精算回数を読む: 待つ印を消すだけで Unchanged
        system_repo::upsert_setting(&conn, SNAPSHOT_WAIT_NEXT_CLOSE_KEY, "").unwrap();
        assert_eq!(
            refresh_plu_register_snapshot_from_sd(&mut conn, &sd("17:30")).unwrap(),
            PluRegisterSnapshotRefresh::Unchanged
        );
        assert_eq!(setting(&conn, SNAPSHOT_AT_KEY), None);
    }

    #[test]
    fn test_get_plu_slot_summary_req907_settlement_no_only_with_snapshot_at() {
        // REQ-907 / 33 §16.2（D-183 の AC3、DR-3）: settlement_no は照合日時があり key を整数として読めるときだけ Some。
        // has_settlement_no は key があるかのまま（67 §67.9 の場合分け）
        let (_dir, mut conn) = setup_test_db();
        let summary = |conn: &DbConnection| {
            let summary = get_plu_slot_summary(conn).unwrap();
            (
                summary.snapshot_at.is_some(),
                summary.has_settlement_no,
                summary.settlement_no,
            )
        };
        // 一度も照合していない
        assert_eq!(summary(&conn), (false, false, None));

        // 照合した
        read_sd(&mut conn, "0042", &[]);
        assert_eq!(summary(&conn), (true, true, Some(42)));

        // key が整数として読めない（開発者が key を壊したとき）
        system_repo::upsert_setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY, "4x").unwrap();
        assert_eq!(summary(&conn), (true, true, None));

        // 照合日時が無い（restore の後・migration の後・待つ印で覚えただけ）
        system_repo::upsert_setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY, "43").unwrap();
        system_repo::delete_setting(&conn, SNAPSHOT_AT_KEY).unwrap();
        assert_eq!(summary(&conn), (false, true, None));
    }

    /// 今の DB の backup を作り、その path を返す（file 名は秒までなので、backup ごとに別の folder に置く）
    fn backup_of(conn: &DbConnection, dir: &tempfile::TempDir, folder: &str) -> std::path::PathBuf {
        crate::mnt::backup::create_backup(conn, &dir.path().join(folder))
            .unwrap()
            .file_path
            .into()
    }

    /// `setup_test_db` の DB へ restore する
    fn restore(
        conn: DbConnection,
        dir: &tempfile::TempDir,
        backup: &std::path::Path,
    ) -> DbConnection {
        crate::mnt::backup::restore_backup(
            conn,
            backup,
            &dir.path().join("test.db"),
            crate::biz::instore_code::allows_pair,
        )
        .unwrap()
        .0
    }

    /// 合成の全枠の Z004 を 1 本読む
    fn read_sd(
        conn: &mut DbConnection,
        settlement_no: &str,
        codes: &[(i64, String)],
    ) -> PluRegisterSnapshotRefresh {
        refresh_plu_register_snapshot_from_sd(conn, &[snapshot_bytes(settlement_no, codes)])
            .unwrap()
    }

    /// 217 番にレジ側の別のコードが入った観測
    fn occupied_217() -> Vec<(i64, String)> {
        vec![(217, "12345678EEEEEE".to_string())]
    }

    fn setting(conn: &DbConnection, key: &str) -> Option<String> {
        system_repo::get_setting(conn, key).unwrap()
    }

    fn export_refused(conn: &mut DbConnection) -> bool {
        let result = prepare_plu_export(
            conn,
            PluExportPrepareRequest {
                mode: ExportMode::Diff,
            },
        );
        matches!(result, Err(BizError::ValidationFailed(ref message)) if message.starts_with("register_snapshot_required"))
    }

    fn slot_rows(conn: &DbConnection) -> Vec<Vec<rusqlite::types::Value>> {
        crate::db::test_support::dump(conn, "SELECT * FROM plu_slots ORDER BY memory_no")
    }

    // ===== D-188: 復元と店内コードの採番（71 §71.7 ステップ 2a・6a、33 §16.3） =====

    use crate::biz::instore_code::{
        check_instore_assignment, find_products_by_sales_number, AssignmentRefusalReason,
        SalesNumberLookup,
    };
    use crate::biz::product_service::tests::{
        add_color, allocation_state, default_create_request, instore, jan, make_csv, stored,
    };
    use crate::biz::product_service::{
        commit_import, create_product, preview_import, ProductCreateRequest,
    };
    use crate::db::instore_code_repo::{ISSUE_BASELINE_KEY, ISSUE_WAIT_KEY};
    use crate::db::product_repo::ProductStockUnit;
    use crate::mnt::backup::{
        RestoreBackupResult, RestoreJanClearedProduct, RestoreMissingProduct,
        RestorePreviousProduct, RestorePreviousStockRange,
    };

    fn restore_with_result(
        conn: DbConnection,
        dir: &tempfile::TempDir,
        backup: &std::path::Path,
    ) -> (DbConnection, RestoreBackupResult) {
        crate::mnt::backup::restore_backup(
            conn,
            backup,
            &dir.path().join("test.db"),
            crate::biz::instore_code::allows_pair,
        )
        .unwrap()
    }

    /// 元JAN の無い品を登録する（部門 2。不変キー = 店内コード）。発番待ちなら Err
    fn create_numbered(conn: &mut DbConnection, name: &str) -> Result<String, BizError> {
        create_product(
            conn,
            ProductCreateRequest {
                name: name.to_string(),
                ..default_create_request()
            },
        )
        .map(|created| created.product_code)
    }

    fn issue_waiting(conn: &DbConnection) -> bool {
        setting(conn, ISSUE_WAIT_KEY).is_some()
    }

    fn reservation_rows(conn: &DbConnection) -> Vec<Vec<rusqlite::types::Value>> {
        crate::db::test_support::dump(
            conn,
            "SELECT group_no, branch_no, product_code, instore_code FROM instore_code_reservations
             ORDER BY group_no, branch_no",
        )
    }

    fn missing_json(conn: &DbConnection) -> serde_json::Value {
        serde_json::from_str(&setting(conn, "restore_missing_products").unwrap()).unwrap()
    }

    /// `default_create_request` の値で登録した品の、復元の前の値の 1 組（43 §43.9。期待値の独立の転記）
    fn default_previous(name: &str) -> serde_json::Value {
        serde_json::json!({
            "name": name, "jan_code": null, "department_name": "ヘア雑貨", "supplier_name": null,
            "selling_price": 500, "cost_price_centi": 300, "tax_rate": "10", "stock_unit": "pcs",
            "stock_quantity": 0, "stock_range": null, "maker_code": null,
            "pos_stock_sync": true, "is_discontinued": false,
        })
    }

    /// 行（JSON の object）から欄を 1 つずつ除いた行を、除いた欄の道の名と一緒に返す（入れ子の object の中の欄も除く）。
    /// 欄の名は渡された行（型から作った行）から来るので、試験に欄の名を並べない（43 §43.9 の行の形の決まり）
    fn rows_without_one_field(row: &serde_json::Value) -> Vec<(String, serde_json::Value)> {
        fn paths(value: &serde_json::Value, prefix: &[String], out: &mut Vec<Vec<String>>) {
            for (key, child) in value.as_object().into_iter().flatten() {
                let path = [prefix, std::slice::from_ref(key)].concat();
                out.push(path.clone());
                paths(child, &path, out);
            }
        }
        let mut all = Vec::new();
        paths(row, &[], &mut all);
        all.into_iter()
            .map(|path| {
                let mut broken = row.clone();
                let (last, parents) = path.split_last().unwrap();
                let mut target = &mut broken;
                for key in parents {
                    target = &mut target[key.as_str()];
                }
                target.as_object_mut().unwrap().remove(last).unwrap();
                (path.join("."), broken)
            })
            .collect()
    }

    /// 全部の欄に値のある「控えに無い品」の行（型から作る。欄を足したら compile がここを指す）
    fn full_missing_row(product_code: &str, instore_code: &str) -> RestoreMissingProduct {
        RestoreMissingProduct {
            product_code: product_code.to_string(),
            instore_code: instore_code.to_string(),
            has_reservation: false,
            previous: Some(RestorePreviousProduct {
                name: "一覧だけの品".to_string(),
                jan_code: Some(jan(5)),
                department_name: "ヘア雑貨".to_string(),
                supplier_name: Some("一覧だけの取引先".to_string()),
                selling_price: 700,
                cost_price_centi: 250,
                tax_rate: crate::db::product_repo::ProductTaxRate::Rate8,
                stock_unit: ProductStockUnit::Ball,
                stock_quantity: 9,
                stock_range: Some(RestorePreviousStockRange { low: 7, high: 12 }),
                maker_code: Some("MK-9".to_string()),
                pos_stock_sync: false,
                is_discontinued: true,
            }),
        }
    }

    /// TD-1278 の合成: 控えの時点の品A の元JAN が X で、控えの後に品B へ X を発番した DB と、その控え。
    /// `color` は控えの後に足した B の色（戻すと欠落する）
    struct StaleJan {
        dir: tempfile::TempDir,
        conn: DbConnection,
        backup: std::path::PathBuf,
        key_a: String,
        key_b: String,
        x: String,
        color: String,
    }

    fn stale_jan_backup(plu_target: bool) -> StaleJan {
        let (dir, mut conn) = setup_test_db();
        let named = |name: &str, jan_code: String| ProductCreateRequest {
            name: name.to_string(),
            jan_code: Some(jan_code),
            plu_target,
            ..default_create_request()
        };
        let key_b = create_product(&mut conn, named("品B", jan(1)))
            .unwrap()
            .product_code;
        let key_a = create_product(&mut conn, named("品A", jan(2)))
            .unwrap()
            .product_code;
        let x = instore(2, 1, 1);
        // 合成: 控えの時点の A の元JAN は X（控えの後に、店が CSV で直した）
        let set_jan = |conn: &DbConnection, value: &str| {
            conn.execute(
                "UPDATE products SET jan_code = ?2 WHERE product_code = ?1",
                [key_a.as_str(), value],
            )
            .unwrap();
        };
        set_jan(&conn, &x);
        let backup = backup_of(&conn, &dir, "b");
        set_jan(&conn, &jan(2));
        // 控えの後: B に色を足し、B に X を発番する（X はもう誰も使っていない）
        let color = add_color(&mut conn, &jan(1), 2).unwrap().product_code;
        assert_eq!(
            stored(&conn, &key_b).instore_code.as_deref(),
            Some(x.as_str())
        );
        StaleJan {
            dir,
            conn,
            backup,
            key_a,
            key_b,
            x,
            color,
        }
    }

    /// 商品 CSV の上書きで、品A の元JAN を入れる（元JAN を変える道はこれだけ。51 UI-01b-D5）
    fn overwrite_jan_of_a(conn: &mut DbConnection, key_a: &str, jan_code: &str) {
        let csv = make_csv(
            "商品コード,商品名,部門ID,売価,原価,税率,JANコード",
            &[&format!("{key_a},品A,2,500,300,10,{jan_code}")],
        );
        let preview = preview_import(conn, &csv).unwrap();
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        let rows = preview
            .duplicate_rows
            .into_iter()
            .map(|row| row.import_row)
            .collect();
        commit_import(conn, rows, vec![key_a.to_string()], "").unwrap();
    }

    #[test]
    fn test_restore_wait_req907_new_pc_resumes_issue_once_in_reconcile_tx_after_baseline() {
        // REQ-907 / 33 §16.3、71 §71.7 ステップ 6a の 5（D-188、Test Plan restore_wait の 1 つ目の試行）:
        // 新しい PC に戻すと控えの採番表から発番待ちで始まる。戻し直しても待ちと基準を保ち、基準より後の締めの
        // 全枠照合と同じ TX で、予約の回復・繰上げ・待ちの解除が一度だけ起きる（失敗は全体が戻る）
        let (old_dir, mut old_pc) = setup_test_db();
        let key_a = create_numbered(&mut old_pc, "控えの前の品").unwrap();
        assert_eq!(key_a, instore(2, 1, 1));
        let backup = backup_of(&old_pc, &old_dir, "b");

        let (dir, new_pc) = setup_test_db();
        let (mut conn, result) = restore_with_result(new_pc, &dir, &backup);
        assert!(result.used_backup_allocation);
        assert!(issue_waiting(&conn));
        assert_eq!(setting(&conn, ISSUE_BASELINE_KEY), None);
        // 待ちの間は、新しい番号の要る登録を予約の前に拒む（理由を識別できる）
        let before_issue = allocation_state(&conn);
        assert!(matches!(
            create_numbered(&mut conn, "待ちの間"),
            Err(BizError::InstoreIssueWait(_))
        ));
        assert_eq!(allocation_state(&conn), before_issue);

        // 同じ PC で同じ控えを戻し直す: 発番待ちのまま・基準なし
        let (mut conn, again) = restore_with_result(conn, &dir, &backup);
        assert!(
            again.used_backup_allocation,
            "待ちの間は剥がす案内を出し続ける"
        );
        assert!(issue_waiting(&conn));
        assert_eq!(setting(&conn, ISSUE_BASELINE_KEY), None);

        // 基準にできる最初の SD: 基準を覚えるだけで、解除しない
        read_sd(&mut conn, "0050", &[]);
        assert_eq!(setting(&conn, ISSUE_BASELINE_KEY).as_deref(), Some("50"));
        assert!(issue_waiting(&conn));
        // 再び戻し直す: 待ちと基準を保つ
        let (mut conn, _) = restore_with_result(conn, &dir, &backup);
        assert!(issue_waiting(&conn));
        assert_eq!(setting(&conn, ISSUE_BASELINE_KEY).as_deref(), Some("50"));
        // 同じ SD の再読: 基準より後ではないので解除しない
        read_sd(&mut conn, "0050", &[]);
        assert!(issue_waiting(&conn));
        assert_eq!(allocation_state(&conn), before_issue);

        // 合成の破損: 商品に番号があり予約だけ欠けた状態にし、レジにはその番号と、発行先の分からない番号がある
        conn.execute("DELETE FROM instore_code_reservations", [])
            .unwrap();
        let unknown = instore(2, 1_002, 1);
        let register = [(217, key_a.clone()), (218, unknown.clone())];
        // 後の締めの全枠照合で、待ちの解除の最後の書込みを失敗させる
        conn.execute_batch(
            "CREATE TRIGGER fail_issue_resume BEFORE DELETE ON app_settings
             WHEN OLD.key = 'instore_issue_baseline'
             BEGIN SELECT RAISE(ABORT, 'injected'); END;",
        )
        .unwrap();
        let before_failure = (
            reconcile_state(&conn),
            allocation_state(&conn),
            reservation_rows(&conn),
        );
        let failed =
            refresh_plu_register_snapshot_from_sd(&mut conn, &[snapshot_bytes("0051", &register)]);
        assert!(
            matches!(failed, Err(BizError::DatabaseError(_))),
            "{failed:?}"
        );
        assert_eq!(
            (
                reconcile_state(&conn),
                allocation_state(&conn),
                reservation_rows(&conn)
            ),
            before_failure,
            "失敗した照合は枠・key・採番表・予約のどれも残さない"
        );
        assert!(issue_waiting(&conn));
        assert!(matches!(
            create_numbered(&mut conn, "失敗の後"),
            Err(BizError::InstoreIssueWait(_))
        ));

        // 再起動・再試行: 同じ SD で確定する。予約の回復・繰上げ・発番の再開が一度だけ起きる
        conn.execute_batch("DROP TRIGGER fail_issue_resume")
            .unwrap();
        assert!(matches!(
            read_sd(&mut conn, "0051", &register),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        assert!(!issue_waiting(&conn));
        assert_eq!(setting(&conn, ISSUE_BASELINE_KEY), None);
        assert_eq!(
            check_instore_assignment(&conn, &key_a, &key_a).unwrap(),
            None,
            "発行先の分かる番号は予約に戻る"
        );
        let resumed = allocation_state(&conn);
        assert_eq!(resumed.0, 1_002, "店の次の仲間番号 2 を 1,000 進める");
        let next_branch: i64 = conn
            .query_row(
                "SELECT next_branch_no FROM instore_code_groups WHERE group_no = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(next_branch, 102, "各仲間の次の枝番 2 を 100 進める");
        // 再読では二重に繰り上げない
        read_sd(&mut conn, "0051", &register);
        assert_eq!(allocation_state(&conn), resumed);
        // 番号だけの枠は占有として塞がり、新しい発番はその番号を飛ばす
        let created = create_numbered(&mut conn, "再開の後").unwrap();
        assert_eq!(created, instore(2, 1_002, 2));
        assert_ne!(created, unknown);

        // 戻し直し: 直前の採番表（繰上げの後）を回収し、待ちに戻らない。控えに無い品は復元の後に直す品の一覧に出る
        // （商品と再送の表は控えの時点へ戻るので、採番表の 3 つの値と予約の行で比べる）
        let tables = |conn: &DbConnection| {
            let (next_group, groups, reservations, ..) = allocation_state(conn);
            (next_group, groups, reservations, reservation_rows(conn))
        };
        let before_restore = tables(&conn);
        let (conn, last) = restore_with_result(conn, &dir, &backup);
        assert!(!last.used_backup_allocation);
        assert!(!issue_waiting(&conn));
        assert_eq!(tables(&conn), before_restore);
        assert_eq!(
            last.missing_products
                .iter()
                .map(|missing| (missing.product_code.as_str(), missing.has_reservation))
                .collect::<Vec<_>>(),
            vec![(created.as_str(), true)]
        );
    }

    #[test]
    fn test_allocation_req907_number_observed_on_register_but_not_in_record_stays_occupied() {
        // REQ-907 / 30 §4.3（既知の占有）、33 §16.3（番号だけの枠は占有で塞ぐ）: 全枠照合がアプリの記録を保った枠
        // （active の枠で記録と違う番号を観測）でも、観測した番号は占有として残り、発番が飛ばす。
        // 持込みの店内コードとしても枠を名指して止める。レジから消えた後の照合で占有は外れる
        let (old_dir, mut old_pc) = setup_test_db();
        create_numbered(&mut old_pc, "旧PCで発行").unwrap();
        let old_jan = jan(77);
        create_product(
            &mut old_pc,
            ProductCreateRequest {
                jan_code: Some(old_jan.clone()),
                plu_target: true,
                ..default_create_request()
            },
        )
        .unwrap();
        read_sd(&mut old_pc, "0040", &[(217, old_jan.clone())]);
        let backup = backup_of(&old_pc, &old_dir, "b");

        let (dir, fresh) = setup_test_db();
        let (mut conn, result) = restore_with_result(fresh, &dir, &backup);
        assert!(result.used_backup_allocation);
        // 繰上げ（仲間 2 → 1002）の後に最初に発番される番号を、レジが 217 番に持っている
        let observed = instore(2, 1_002, 1);
        read_sd(&mut conn, "0050", &[]);
        read_sd(&mut conn, "0051", &[(217, observed.clone())]);
        let slot = |conn: &DbConnection| -> (String, String) {
            conn.query_row(
                "SELECT status, scanning_code FROM plu_slots WHERE memory_no = 217",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
        };
        assert_eq!(
            slot(&conn),
            ("active".to_string(), old_jan.clone()),
            "枠はアプリの記録を保つ"
        );

        let issued = create_numbered(&mut conn, "新PCの別品").unwrap();
        assert_eq!(
            issued,
            instore(2, 1_002, 2),
            "観測した番号を飛ばして次の枝番"
        );

        // 持込みの店内コードとしても、枠を名指して止める
        let csv = make_csv(
            "商品コード,商品名,部門ID,売価,原価,税率,JANコード,店内コード",
            &[&format!("X-9,持込み,2,500,300,10,,{observed}")],
        );
        let preview = preview_import(&conn, &csv).unwrap();
        assert!(preview.has_number_conflict);
        assert!(
            preview.error_rows[0].errors[0].contains(&format!(
                "店内コード {observed} は レジの PLU の 217 番の登録 と重なっています"
            )),
            "{:?}",
            preview.error_rows
        );
        // 商品コードとしても止める。観測しただけの番号（記録に無い）は次の書出しと締めで外れうるので、
        // 記録にある枠の文（PLU をレジへ書いても残る）にはしない
        let csv = make_csv(
            "商品コード,商品名,部門ID,売価,原価,税率,JANコード",
            &[&format!(
                "{observed},キーが観測の番号,2,500,300,10,{}",
                jan(79)
            )],
        );
        let preview = preview_import(&conn, &csv).unwrap();
        assert_eq!(
            preview.error_rows[0].errors,
            vec![format!(
                "商品コード {observed} は レジの PLU の 217 番の登録 と重なっています。元の資料を確かめて直し、もう一度読み込んでください。どちらも正しい番号なら、番号を動かさずに開発の担当へ連絡してください"
            )]
        );

        // 次の締めでレジの 217 番が記録どおりに戻れば、観測した番号の占有は外れる
        read_sd(&mut conn, "0052", &[(217, old_jan.clone())]);
        let preview = preview_import(&conn, &csv).unwrap();
        assert!(
            !preview.has_number_conflict && preview.error_rows.is_empty(),
            "{:?}",
            preview.error_rows
        );
    }

    #[test]
    fn test_allocation_req907_unreadable_observed_numbers_stop_with_cause_and_fix_until_next_close()
    {
        // REQ-907 / 30 §4.3（既知の占有）、33 §16.3: レジで観測した番号の記録を読めないとき、占有を無いものとして
        // 番号を通さない。登録と CSV の preview は、原因と直し方（売上データ取込みでレジの SD を読む。だめなら次の締めの後）
        // の文で止まる。文のとおり、同じ締めの SD では直らず、次の締めの SD の全枠照合が記録を作り直す
        let (_dir, mut conn) = setup_test_db();
        read_sd(&mut conn, "0040", &[]);
        system_repo::upsert_setting(
            &conn,
            crate::db::plu_slot_repo::SNAPSHOT_UNRECORDED_CODES_KEY,
            "{broken",
        )
        .unwrap();
        let message = "レジの登録状況の記録の一部を読めないため、番号の重なりを確かめられません。売上データ取込みでレジの SD を読むと、この記録を作り直します。読んでも直らないときは、次の締め（精算）の後にもう一度読んでください。それでも直らないときは、開発の担当へ連絡してください";
        let stopped = |result: Result<String, BizError>| match result {
            Err(BizError::ValidationFailed(text)) => assert_eq!(text, message),
            other => panic!("原因と直し方の文で止まるはず: {other:?}"),
        };
        stopped(create_numbered(&mut conn, "止まる登録"));
        let csv = make_csv(
            "商品コード,商品名,部門ID,売価,原価,税率,JANコード",
            &[&format!("X-1,止まる行,2,500,300,10,{}", jan(78))],
        );
        stopped(preview_import(&conn, &csv).map(|_| String::new()));

        read_sd(&mut conn, "0040", &[]);
        stopped(create_numbered(&mut conn, "同じ締めの後"));

        read_sd(&mut conn, "0041", &[]);
        create_numbered(&mut conn, "次の締めの後").unwrap();
        assert_eq!(preview_import(&conn, &csv).unwrap().valid_rows.len(), 1);
    }

    #[test]
    fn test_restore_wait_req907_same_pc_without_allocation_keeps_plu_export_and_waits_for_issue() {
        // REQ-907 / 33 §16.3、71 §71.7 ステップ 2a・6a（Test Plan restore_wait の 2 つ目の試行）:
        // 照合日時のある PLU の記録は引き継げて、採番表だけ回収できない同じ PC。直後の PLU 書出しは通り、
        // 新しい番号の要る登録は待つ。基準より後の締めの全枠照合で一度だけ再開する
        let (dir, mut conn) = setup_test_db();
        let key_a = create_numbered(&mut conn, "控えの前の品").unwrap();
        assert!(matches!(
            read_sd(&mut conn, "0040", &[]),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        let backup = backup_of(&conn, &dir, "b");
        // 合成の破損: 採番表を読めなくする（PLU の記録は読める）
        conn.execute_batch("DROP TABLE instore_code_reservations")
            .unwrap();

        let (mut conn, result) = restore_with_result(conn, &dir, &backup);
        assert!(result.used_backup_allocation);
        assert!(
            setting(&conn, SNAPSHOT_AT_KEY).is_some() && !export_refused(&mut conn),
            "PLU の記録は引き継がれ、書出しは通る"
        );
        assert!(matches!(
            create_numbered(&mut conn, "待ちの間"),
            Err(BizError::InstoreIssueWait(_))
        ));
        assert_eq!(
            check_instore_assignment(&conn, &key_a, &key_a).unwrap(),
            None
        );

        // 基準を決めた読取り（全枠照合はする）では解除しない
        assert!(matches!(
            read_sd(&mut conn, "0041", &[]),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        assert_eq!(setting(&conn, ISSUE_BASELINE_KEY).as_deref(), Some("41"));
        assert!(issue_waiting(&conn));
        // 基準より後の締めの全枠照合で再開する
        read_sd(&mut conn, "0042", &[]);
        assert!(!issue_waiting(&conn));
        let resumed = allocation_state(&conn);
        assert_eq!(resumed.0, 1_002);
        // 次の締めでは繰り上げない（一度だけ）
        read_sd(&mut conn, "0043", &[]);
        assert_eq!(allocation_state(&conn), resumed);
        assert_eq!(
            create_numbered(&mut conn, "再開の後").unwrap(),
            instore(2, 1_002, 1)
        );
    }

    #[test]
    fn test_restore_wait_req907_unissued_tables_are_not_adopted_so_new_pc_waits() {
        // REQ-907 / 71 §71.7 ステップ 6a の 5・§71.13（Final round 1 の Codex P1-1 / Opus P2-1）:
        // 初期のまま（次の仲間 1・仲間 0 件・予約 0 件）の採番表は、前の PC の表を回収できた証拠にならないので採用しない。
        // 初回の発番の前の控えを新しい PC に戻すと、控えの表から発番待ちで始まり、前の PC が控えの後に出した番号を出さない
        let (old_dir, mut old_pc) = setup_test_db();
        let backup = backup_of(&old_pc, &old_dir, "b");
        let paper = create_numbered(&mut old_pc, "控えの後に前のPCで発行").unwrap();
        assert_eq!(paper, instore(2, 1, 1));

        let (dir, new_pc) = setup_test_db();
        let (mut conn, result) = restore_with_result(new_pc, &dir, &backup);
        assert!(
            result.used_backup_allocation,
            "控えの日時と剥がす案内を出す"
        );
        assert!(issue_waiting(&conn));
        assert!(matches!(
            create_numbered(&mut conn, "待ちの間"),
            Err(BizError::InstoreIssueWait(_))
        ));

        // 戻し直しでも待ちと基準を保つ（待ちの間の表は初期のままでも、待ち・基準ごと引き継ぐ）
        read_sd(&mut conn, "0050", &[]);
        assert_eq!(setting(&conn, ISSUE_BASELINE_KEY).as_deref(), Some("50"));
        let (mut conn, again) = restore_with_result(conn, &dir, &backup);
        assert!(again.used_backup_allocation);
        assert!(issue_waiting(&conn));
        assert_eq!(setting(&conn, ISSUE_BASELINE_KEY).as_deref(), Some("50"));
        read_sd(&mut conn, "0050", &[]);
        assert!(issue_waiting(&conn));

        // 基準より後の締めの全枠照合で再開し、仲間番号を 1,000 進めた先から出す
        read_sd(&mut conn, "0051", &[]);
        assert!(!issue_waiting(&conn));
        let created = create_numbered(&mut conn, "再開の後").unwrap();
        assert_eq!(created, instore(2, 1_001, 1));
        assert_ne!(created, paper);
    }

    #[test]
    fn test_restore_wait_req907_reconcile_of_baseline_close_keeps_waiting() {
        // REQ-907 / 33 §16.3（Final round 1 の Opus P3-1）: 待ちを解くのは基準より後の締めの全枠照合だけ。
        // 基準を覚えた読取りの照合が失敗し（最後に照合した精算回数 40 < 基準 41）、同じ締めを読み直して
        // 全枠照合が通っても、基準と同じ締めでは解かない
        let (dir, mut conn) = setup_test_db();
        create_numbered(&mut conn, "控えの前の品").unwrap();
        read_sd(&mut conn, "0040", &[]);
        let backup = backup_of(&conn, &dir, "b");
        conn.execute_batch("DROP TABLE instore_code_reservations")
            .unwrap();
        let (mut conn, _) = restore_with_result(conn, &dir, &backup);
        assert!(issue_waiting(&conn));

        conn.execute_batch(
            "CREATE TRIGGER fail_reconcile BEFORE INSERT ON operation_logs
             BEGIN SELECT RAISE(ABORT, 'injected'); END;",
        )
        .unwrap();
        let failed =
            refresh_plu_register_snapshot_from_sd(&mut conn, &[snapshot_bytes("0041", &[])]);
        assert!(
            matches!(failed, Err(BizError::DatabaseError(_))),
            "{failed:?}"
        );
        assert_eq!(setting(&conn, ISSUE_BASELINE_KEY).as_deref(), Some("41"));
        assert_eq!(
            setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY).as_deref(),
            Some("40")
        );
        conn.execute_batch("DROP TRIGGER fail_reconcile").unwrap();

        assert!(matches!(
            read_sd(&mut conn, "0041", &[]),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        assert!(
            issue_waiting(&conn),
            "基準と同じ締めの全枠照合では待ちを解かない"
        );
        assert_eq!(setting(&conn, ISSUE_BASELINE_KEY).as_deref(), Some("41"));
        read_sd(&mut conn, "0042", &[]);
        assert!(!issue_waiting(&conn));
    }

    #[test]
    fn test_restore_limit_req907_same_backup_twice_reissues_same_number_and_keeps_peel_guidance() {
        // REQ-907 / D-188（Test Plan restore_limit「同じ控えを 2 回戻す限界」）: 控えの後に発行して刷った番号は、
        // その後の控えが PC の外へ写る前に PC をもう一度失うと、同じ控えからの再開で同じ 13 桁がもう一度出る。
        // 繰上げの幅では防げないので、どちらの復元も「控えより後に発行したラベルを剥がす」案内（控えの作成日時つき）を返す
        let (old_dir, mut old_pc) = setup_test_db();
        let shared = jan(1);
        create_product(
            &mut old_pc,
            ProductCreateRequest {
                jan_code: Some(shared.clone()),
                ..default_create_request()
            },
        )
        .unwrap();
        add_color(&mut old_pc, &shared, 2).unwrap(); // 仲間 1 の枝 1・2。控えの次の枝番は 3
        let backup = backup_of(&old_pc, &old_dir, "b");
        let created_at = crate::mnt::backup::list_backups(&old_dir.path().join("b")).unwrap()[0]
            .created_at
            .clone();

        // 失った PC ごとに: 新しい PC へ戻し、基準の SD と後の締めを読んで再開し、同じ群・同じ部門に色を足す
        let reissue = || {
            let (dir, fresh) = setup_test_db();
            let (mut conn, result) = restore_with_result(fresh, &dir, &backup);
            read_sd(&mut conn, "0050", &[]);
            read_sd(&mut conn, "0051", &[]);
            assert!(!issue_waiting(&conn));
            let paper = add_color(&mut conn, &shared, 2)
                .unwrap()
                .instore_code
                .unwrap();
            (paper, result)
        };
        let (first_paper, first) = reissue();
        assert_eq!(first_paper, instore(2, 1, 103));
        // レジに登録せず、発番の後の控えが無いまま PC を再度失う
        let (second_paper, second) = reissue();

        assert_eq!(
            second_paper, first_paper,
            "限界: 同じ控えからは 13 桁全体が同じ番号がもう一度出る（幅の中なら防げる、とは保証しない）"
        );
        for result in [first, second] {
            assert!(result.used_backup_allocation);
            assert_eq!(result.backup_created_at, created_at);
        }
    }

    #[test]
    fn test_restore_assignment_req907_gives_back_empty_number_and_keeps_reservations_on_both_paths()
    {
        // REQ-907 / 71 §71.7 ステップ 6a の 6（Test Plan restore_assignment）: 同じ PC の採番表の引継ぎでも、
        // 新しい PC の控えからの回復でも、同じキーで番号が空なら予約の番号を戻し、一致なら保つ。
        // 商品の欠落と番号の不一致は予約を保ち、②・③ の入口に商品を渡さず理由を返す
        let (dir, mut conn) = setup_test_db();
        let key_empty = create_numbered(&mut conn, "番号が空になる品").unwrap();
        let key_kept = create_numbered(&mut conn, "一致の品").unwrap();
        let key_other = create_numbered(&mut conn, "不一致の品").unwrap();
        let wrong = instore(2, 900, 1);
        // 合成: 控えの時点で、1 品は番号が空、1 品は予約と違う番号を持つ
        conn.execute(
            "UPDATE products SET instore_code = NULL WHERE product_code = ?1",
            [&key_empty],
        )
        .unwrap();
        conn.execute(
            "UPDATE products SET instore_code = ?2 WHERE product_code = ?1",
            [&key_other, &wrong],
        )
        .unwrap();
        let backup = backup_of(&conn, &dir, "b");
        // 控えの後に登録した品（戻すと欠落する）
        let key_missing = create_numbered(&mut conn, "控えの後の品").unwrap();

        let check = |conn: &DbConnection, with_missing: bool| {
            assert_eq!(
                stored(conn, &key_empty).instore_code.as_deref(),
                Some(key_empty.as_str()),
                "同じキーで番号が空なら戻す"
            );
            assert_eq!(
                check_instore_assignment(conn, &key_kept, &key_kept).unwrap(),
                None
            );
            // 不一致: 番号は書き換えず、予約を残し、入口は理由・キー・番号を返して商品を渡さない
            assert_eq!(
                stored(conn, &key_other).instore_code.as_deref(),
                Some(wrong.as_str())
            );
            let refused = |number: &str| match find_products_by_sales_number(conn, number).unwrap()
            {
                SalesNumberLookup::Refused(refusal) => {
                    (refusal.reason, refusal.product_code, refusal.instore_code)
                }
                SalesNumberLookup::Products(products) => panic!("商品を渡した: {products:?}"),
            };
            assert_eq!(
                refused(&key_other),
                (
                    AssignmentRefusalReason::Mismatch,
                    key_other.clone(),
                    key_other.clone()
                )
            );
            let reserved: Vec<String> = reservation_rows(conn)
                .into_iter()
                .map(|row| match &row[2] {
                    rusqlite::types::Value::Text(key) => key.clone(),
                    other => panic!("{other:?}"),
                })
                .collect();
            if with_missing {
                assert_eq!(
                    refused(&key_missing),
                    (
                        AssignmentRefusalReason::ProductMissing,
                        key_missing.clone(),
                        key_missing.clone()
                    )
                );
                assert_eq!(
                    reserved,
                    [key_empty.as_str(), &key_kept, &key_other, &key_missing]
                );
            } else {
                assert_eq!(reserved, [key_empty.as_str(), &key_kept, &key_other]);
            }
        };

        // 経路 1: 同じ PC（復元の前の採番表を引き継ぐ）
        let (conn, same_pc) = restore_with_result(conn, &dir, &backup);
        assert!(!same_pc.used_backup_allocation);
        check(&conn, true);
        assert_eq!(
            missing_json(&conn),
            serde_json::json!([{
                "product_code": key_missing, "instore_code": key_missing, "has_reservation": true,
                "previous": default_previous("控えの後の品")
            }])
        );
        assert_eq!(
            serde_json::to_value(&same_pc.missing_products).unwrap(),
            missing_json(&conn)
        );

        // 経路 2: 新しい PC（控えの採番表から回復する）。欠落は無いので、前の一覧があっても空の配列で置き換える
        let (new_dir, new_pc) = setup_test_db();
        system_repo::upsert_setting(&new_pc, "restore_missing_products", "[]").unwrap();
        let (new_conn, new_pc_result) = restore_with_result(new_pc, &new_dir, &backup);
        assert!(new_pc_result.used_backup_allocation);
        check(&new_conn, false);
        assert_eq!(missing_json(&new_conn), serde_json::json!([]));
        assert!(new_pc_result.missing_products.is_empty());
    }

    #[test]
    fn test_restore_assignment_req907_reserved_number_wins_over_stale_backup_jan_and_csv_fixes_the_jan(
    ) {
        // REQ-907 / 71 §71.7 ステップ 6a の 6、30 §4.3、68 §68.4（TD-1278）: 引き継いだ予約の番号 X が、控えの他品 A の
        // 元JAN と重なるとき。発番は使われている番号を飛ばすので、控えの「A の元JAN は X」は古い。復元は成功し、
        // B に X を渡し、A の元JAN を空にして一覧に残す。X の照会は B を返し、A は商品 CSV の上書きで JAN を入れ直せる
        let StaleJan {
            dir,
            conn,
            backup,
            key_a,
            key_b,
            x,
            color,
        } = stale_jan_backup(false);

        let (mut conn, result) = restore_with_result(conn, &dir, &backup);
        assert_eq!(
            stored(&conn, &key_b).instore_code.as_deref(),
            Some(x.as_str())
        );
        assert_eq!(stored(&conn, &key_a).jan_code, None);
        match find_products_by_sales_number(&conn, &x).unwrap() {
            SalesNumberLookup::Products(products) => assert_eq!(
                products
                    .iter()
                    .map(|p| p.product_code.as_str())
                    .collect::<Vec<_>>(),
                [key_b.as_str()]
            ),
            SalesNumberLookup::Refused(refusal) => panic!("B を返さない: {refusal:?}"),
        }
        let listed = serde_json::json!([{
            "product_code": key_a, "name": "品A", "number": x,
            "holder_product_code": key_b, "holder_name": "品B"
        }]);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(
                &setting(&conn, "restore_jan_cleared_products").unwrap()
            )
            .unwrap(),
            listed
        );
        assert_eq!(
            serde_json::to_value(&result.jan_cleared_products).unwrap(),
            listed
        );
        // 控えの後の色は欠落品として、予約つきで一覧に残る（今までどおり）
        assert_eq!(
            missing_json(&conn)[0]["product_code"],
            serde_json::json!(color)
        );

        // A を商品 CSV の上書きで直す。画面の一覧は、元JAN が入った品を出さない（68 §68.4）
        overwrite_jan_of_a(&mut conn, &key_a, &jan(3));
        assert_eq!(stored(&conn, &key_a).jan_code, Some(jan(3)));
        assert_eq!(
            stored(&conn, &key_b).instore_code.as_deref(),
            Some(x.as_str())
        );

        // 戻し直し: 同じ控えでも同じ結果（A の元JAN は空、B は X、一覧は 1 件）
        let (conn, again) = restore_with_result(conn, &dir, &backup);
        assert_eq!(stored(&conn, &key_a).jan_code, None);
        assert_eq!(
            stored(&conn, &key_b).instore_code.as_deref(),
            Some(x.as_str())
        );
        assert_eq!(
            serde_json::to_value(&again.jan_cleared_products).unwrap(),
            listed
        );
    }

    #[test]
    fn test_restore_assignment_req907_unreadable_jan_cleared_list_in_backup_rolls_restore_back() {
        // REQ-907 / 71 §71.7 ステップ 6a（復元した DB の読み書きの失敗は巻き戻す）・8、68 §68.4: 控えに残る
        // 「元JAN を空にした品」の一覧は、key が無いときだけ空。値を読めない・解釈できない控えを、空の一覧として
        // 戻さない（A の JAN を直す手掛かりが消える）。復元は失敗し、再オープンした DB の元JAN・予約・2 つの一覧は
        // 復元の直前のまま、入力の控えは同じバイト列。行の形は返却値と同じ（43 §43.9 の行の形の決まり）で、
        // どの欄も null でも要る（欄の欠けを null と読まない。欄は型から作った行から 1 つずつ除き、試験に名を並べない）。
        // 対照: `holder_name` が null の行と、値が正常な同じ控えは戻せて、A は重複せず 1 件
        let StaleJan {
            dir,
            conn,
            backup,
            key_a,
            key_b,
            x,
            ..
        } = stale_jan_backup(false);
        let (mut conn, _) = restore_with_result(conn, &dir, &backup);
        // A が一覧に残ったまま（元JAN は空）取った控え
        let listed_backup = backup_of(&conn, &dir, "listed");
        // 控えの後に進めた状態（巻き戻しの先が、控えでなく復元の直前であることを見分ける）
        overwrite_jan_of_a(&mut conn, &key_a, &jan(3));
        create_numbered(&mut conn, "控えの後の品").unwrap();
        let state = |conn: &DbConnection| {
            (
                stored(conn, &key_a).jan_code,
                reservation_rows(conn),
                setting(conn, "restore_missing_products"),
                setting(conn, "restore_jan_cleared_products"),
            )
        };
        let db_path = dir.path().join("test.db");
        // 控えの写しの一覧の値を書き換える（`value` は SQL の literal）
        let backup_with_list = |name: &str, value: &str| {
            let copy = dir.path().join(format!("{name}.db"));
            std::fs::copy(&listed_backup, &copy).unwrap();
            rusqlite::Connection::open(&copy)
                .unwrap()
                .execute(
                    &format!(
                        "UPDATE app_settings SET value = {value}
                         WHERE key = 'restore_jan_cleared_products'"
                    ),
                    [],
                )
                .unwrap();
            copy
        };
        // 型から作った正しい行と、その行から欄を 1 つずつ除いた行、`holder_name` が null の行
        let full_row = RestoreJanClearedProduct {
            product_code: key_a.clone(),
            name: "品A".to_string(),
            number: x.clone(),
            holder_product_code: key_b.clone(),
            holder_name: Some("品B".to_string()),
        };
        let row_with_null_holder_name = serde_json::to_value(RestoreJanClearedProduct {
            holder_name: None,
            ..full_row.clone()
        })
        .unwrap();
        let without_one_field = rows_without_one_field(&serde_json::to_value(&full_row).unwrap());
        assert!(
            without_one_field.len() >= 5,
            "欄ごとに 1 行: {without_one_field:?}"
        );
        let mut broken_values = vec![
            (
                "値を文字列として読めない（BLOB）".to_string(),
                "X'5B5D'".to_string(),
            ),
            ("JSON として解釈できない".to_string(), "'{'".to_string()),
            (
                "行の形が違う".to_string(),
                r#"'[{"product_code":"A"}]'"#.to_string(),
            ),
        ];
        broken_values.extend(
            without_one_field
                .into_iter()
                .map(|(field, row)| (format!("{field} の欄だけ欠ける"), format!("'[{row}]'"))),
        );
        for (index, (label, broken_value)) in broken_values.into_iter().enumerate() {
            let broken = backup_with_list(&format!("broken-{index}"), &broken_value);
            let backup_bytes = std::fs::read(&broken).unwrap();
            let before = state(&conn);

            match crate::mnt::backup::restore_backup(
                conn,
                &broken,
                &db_path,
                crate::biz::instore_code::allows_pair,
            ) {
                Err(crate::mnt::backup::RestoreError::Recovered(_)) => {}
                Err(other) => panic!("{label}: 元の DB へ戻した失敗を期待しました: {other}"),
                Ok((_, result)) => panic!(
                    "{label}: 復元が成功しました（一覧 {:?}）",
                    result.jan_cleared_products
                ),
            }

            conn = crate::db::open_existing_database(db_path.to_str().unwrap()).unwrap();
            assert_eq!(state(&conn), before, "{label}");
            assert_eq!(std::fs::read(&broken).unwrap(), backup_bytes, "{label}");
        }

        // 対照: `holder_name` が null（発行先の品名が分からない）の行は戻せて、null のまま残る
        let null_holder_name = backup_with_list(
            "null-holder-name",
            &format!("'[{row_with_null_holder_name}]'"),
        );
        let (conn, result) = restore_with_result(conn, &dir, &null_holder_name);
        assert_eq!(
            serde_json::to_value(&result.jan_cleared_products).unwrap(),
            serde_json::json!([row_with_null_holder_name])
        );
        assert_eq!(stored(&conn, &key_a).jan_code, None);

        let (conn, result) = restore_with_result(conn, &dir, &listed_backup);
        let listed: Vec<&str> = result
            .jan_cleared_products
            .iter()
            .map(|entry| entry.product_code.as_str())
            .collect();
        assert_eq!(listed, [key_a.as_str()]);
        assert_eq!(stored(&conn, &key_a).jan_code, None);
    }

    /// 一覧の画面が数える品（68 §68.4）: 保存した 2 つの一覧のうち、控えに無い品は商品が無い間、
    /// 元JAN を空にした品は商品の元JAN が空の間
    fn open_on_fix_list(conn: &DbConnection) -> usize {
        let entries = |key: &str| -> Vec<serde_json::Value> {
            serde_json::from_str(&setting(conn, key).unwrap()).unwrap()
        };
        let product = |entry: &serde_json::Value| {
            product_repo::find_by_product_code(conn, entry["product_code"].as_str().unwrap())
                .unwrap()
        };
        let missing = entries("restore_missing_products")
            .iter()
            .filter(|entry| product(entry).is_none())
            .count();
        let jan_cleared = entries("restore_jan_cleared_products")
            .iter()
            .filter(|entry| product(entry).is_some_and(|found| found.product.jan_code.is_none()))
            .count();
        missing + jan_cleared
    }

    #[test]
    fn test_restore_assignment_req907_backup_taken_after_jan_fix_counts_same_on_home_and_list() {
        // REQ-907 / 68 §68.4（ホームと一覧は同じ品を数える）、71 §71.7 ステップ 6a の 6: 一覧から JAN を入れ直した後に
        // 取った新しい控えには、直し終わった A が一覧に残っている。その控えを戻しても、A の元JAN は入ったままで、
        // 復元の結果（ホームの件数）は A を数えず、一覧の画面が数える品と同じ
        let StaleJan {
            dir,
            conn,
            backup,
            key_a,
            ..
        } = stale_jan_backup(false);
        let (mut conn, first) = restore_with_result(conn, &dir, &backup);
        let home = |result: &RestoreBackupResult| {
            result.missing_products.len() + result.jan_cleared_products.len()
        };
        // 直す前: 欠落した色と A の 2 件を、ホームと一覧が同じに数える
        assert_eq!((home(&first), open_on_fix_list(&conn)), (2, 2));

        overwrite_jan_of_a(&mut conn, &key_a, &jan(3));
        let fixed_backup = backup_of(&conn, &dir, "fixed");
        let (conn, result) = restore_with_result(conn, &dir, &fixed_backup);

        assert_eq!(stored(&conn, &key_a).jan_code, Some(jan(3)));
        assert!(
            result.jan_cleared_products.is_empty(),
            "{:?}",
            result.jan_cleared_products
        );
        assert_eq!(
            setting(&conn, "restore_jan_cleared_products").as_deref(),
            Some("[]")
        );
        assert_eq!((home(&result), open_on_fix_list(&conn)), (1, 1));
    }

    #[test]
    fn test_restore_assignment_req907_req402_jan_cleared_product_is_excluded_from_plu_export_with_reason(
    ) {
        // REQ-907・REQ-402 / 71 §71.7 ステップ 6a の 6、33 §16.4（TD-1278）: 復元が元JAN を空にした品 A は、PLU の対象の
        // まま JAN の無い登録済みの品になる。書出しは止まらず、A を理由（JAN未登録）つきの対象外にし、ほかの品は書き出す
        let StaleJan {
            dir,
            conn,
            backup,
            key_a,
            key_b,
            ..
        } = stale_jan_backup(true);
        let (mut conn, result) = restore_with_result(conn, &dir, &backup);
        assert_eq!(result.jan_cleared_products.len(), 1);
        let a = stored(&conn, &key_a);
        assert_eq!(
            (a.jan_code, a.instore_code, a.plu_target),
            (None, None, true)
        );

        // 合成: レジの登録状況の照合が済んだ状態（復元の後は、照合まで書出しが止まる）
        system_repo::upsert_setting(&conn, SNAPSHOT_AT_KEY, "after-restore").unwrap();
        let prepared = prepare_plu_export(
            &mut conn,
            PluExportPrepareRequest {
                mode: ExportMode::Full,
            },
        )
        .unwrap();
        let excluded: Vec<(&str, &PluExcludedReason)> = prepared
            .excluded
            .iter()
            .map(|item| (item.product_code.as_str(), &item.reason))
            .collect();
        assert_eq!(excluded, [(key_a.as_str(), &PluExcludedReason::MissingJan)]);
        assert_eq!(prepared.target_product_codes, vec![key_b]);
    }

    #[test]
    fn test_restore_assignment_req907_number_held_as_another_products_key_keeps_reservation_only() {
        // REQ-907 / 71 §71.7 ステップ 6a の 6、30 §4.3: 引き継いだ予約の番号 X が、控えの他品 A の商品コードのとき
        // （キーは変えられない）。許す組に無いので何も変えない: B に渡さず、A の元JAN も外さず、予約を残し、照会は拒む。
        // 拒む理由は発行先 B が控えに居るかで分かれる: 居れば不一致、居なければ（登録し直すまで）商品の欠落
        for (b_in_backup, reason) in [
            (true, AssignmentRefusalReason::Mismatch),
            (false, AssignmentRefusalReason::ProductMissing),
        ] {
            let (dir, mut conn) = setup_test_db();
            let x = instore(2, 1, 1);
            let b = ProductCreateRequest {
                jan_code: Some(jan(1)),
                ..default_create_request()
            };
            let (key_b, backup) = if b_in_backup {
                let key_b = create_product(&mut conn, b).unwrap().product_code;
                (key_b, backup_of(&conn, &dir, "b"))
            } else {
                let backup = backup_of(&conn, &dir, "b");
                (create_product(&mut conn, b).unwrap().product_code, backup)
            };
            add_color(&mut conn, &jan(1), 2).unwrap();
            assert_eq!(
                stored(&conn, &key_b).instore_code.as_deref(),
                Some(x.as_str())
            );
            // 合成: 別の系統の控え。控えには X をキー・元JAN に持つ単独品 A が居る（同じ系統では、発番が X を飛ばすので起きない）
            let backup_conn = rusqlite::Connection::open(&backup).unwrap();
            crate::biz::product_service::tests::seed_jan_product(&backup_conn, &x, Some(&x), false);
            drop(backup_conn);

            let (conn, result) = restore_with_result(conn, &dir, &backup);
            if b_in_backup {
                assert_eq!(stored(&conn, &key_b).instore_code, None);
            } else {
                assert!(product_repo::find_by_product_code(&conn, &key_b)
                    .unwrap()
                    .is_none());
            }
            assert_eq!(stored(&conn, &x).jan_code.as_deref(), Some(x.as_str()));
            assert!(result.jan_cleared_products.is_empty());
            assert!(
                matches!(
                    find_products_by_sales_number(&conn, &x).unwrap(),
                    SalesNumberLookup::Refused(refusal) if refusal.reason == reason
                ),
                "発行先が控えに居る: {b_in_backup}"
            );
            assert_eq!(reservation_rows(&conn).len(), 2);
        }
    }

    #[test]
    fn test_restore_missing_req907_list_keeps_reservation_flag_and_details_across_re_restore() {
        // REQ-907 / 71 §71.7 ステップ 2a・6a の 6、43 §43.9、68 §68.4（Test Plan restore_missing の復元の側）:
        // 欠落品の一覧は予約あり／なしを組ごとに持ち、戻し直しても保つ。準備だけの予約はキー・番号・予約ありで
        // 復元の前の値の 1 組は無い（`previous` が null）。予約の無い組も一覧に残し、予約は作らない
        let (dir, mut conn) = setup_test_db();
        create_numbered(&mut conn, "控えの前の品").unwrap();
        let backup = backup_of(&conn, &dir, "b");
        let key_reserved = create_numbered(&mut conn, "予約ありの品").unwrap();
        let prepared_only =
            crate::biz::instore_code::issue(&conn, 2, None, None, None, &Default::default())
                .unwrap()
                .instore_code;
        let key_unreserved = create_numbered(&mut conn, "予約なしの品").unwrap();
        conn.execute(
            "DELETE FROM instore_code_reservations WHERE product_code = ?1",
            [&key_unreserved],
        )
        .unwrap();
        let expected = serde_json::json!([
            { "product_code": key_reserved, "instore_code": key_reserved, "has_reservation": true,
              "previous": default_previous("予約ありの品") },
            { "product_code": prepared_only, "instore_code": prepared_only, "has_reservation": true,
              "previous": null },
            { "product_code": key_unreserved, "instore_code": key_unreserved, "has_reservation": false,
              "previous": default_previous("予約なしの品") },
        ]);

        let (conn, first) = restore_with_result(conn, &dir, &backup);
        assert_eq!(
            serde_json::to_value(&first.missing_products).unwrap(),
            expected
        );
        assert_eq!(missing_json(&conn), expected);
        let reservations = reservation_rows(&conn);
        assert_eq!(reservations.len(), 3, "予約の無い組に予約を作らない");

        // 戻し直し（復元の前の products にはもう無い品）: 前回の一覧から復元の前の値の 1 組と予約の有無を保つ
        let (conn, second) = restore_with_result(conn, &dir, &backup);
        assert_eq!(
            serde_json::to_value(&second.missing_products).unwrap(),
            expected
        );
        assert_eq!(missing_json(&conn), expected);
        assert_eq!(reservation_rows(&conn), reservations);
    }

    #[test]
    fn test_restore_missing_req907_unreadable_current_products_or_list_keeps_reserved_rows_and_warns(
    ) {
        // REQ-907 / 71 §71.7 ステップ 2a・6a の 6、68 §68.4: 復元の前の商品・前回の一覧を読めなくても復元は続け、
        // 記録（warn）を残す。採用した予約の発行先は、復元の前の値の 1 組なしで一覧に残す（準備だけの予約と同じ形）
        let broken = [
            (
                "商品を読めない",
                "UPDATE products SET name = X'41' WHERE name = '予約ありの品'",
                "復元の前の商品を読めない",
            ),
            (
                "前回の一覧を読めない",
                "DELETE FROM products WHERE name = '予約ありの品';
                 INSERT INTO app_settings (key, value, updated_at)
                 VALUES ('restore_missing_products', X'5B5D', '2026-12-10T00:00:00')",
                "前回の復元の後に直す品の一覧（控えに無い品）を読めない",
            ),
        ];
        for (label, break_sql, warning) in broken {
            let (dir, mut conn) = setup_test_db();
            create_numbered(&mut conn, "控えの前の品").unwrap();
            let backup = backup_of(&conn, &dir, "b");
            let key_reserved = create_numbered(&mut conn, "予約ありの品").unwrap();
            // 合成の破損（採番表は読める）
            conn.execute_batch(break_sql).unwrap();

            let ((conn, result), logs) =
                crate::test_tracing::capture(|| restore_with_result(conn, &dir, &backup));

            assert!(!result.used_backup_allocation, "{label}");
            let expected = serde_json::json!([
                { "product_code": key_reserved, "instore_code": key_reserved, "has_reservation": true,
                  "previous": null },
            ]);
            assert_eq!(
                serde_json::to_value(&result.missing_products).unwrap(),
                expected,
                "{label}"
            );
            assert_eq!(missing_json(&conn), expected, "{label}");
            assert!(
                logs.contains("WARN") && logs.contains(warning),
                "{label}: {logs}"
            );
        }
    }

    #[test]
    fn test_restore_missing_req907_previous_set_keeps_products_values_right_before_restore() {
        // REQ-907 / 71 §71.7 ステップ 2a・6a の 6、43 §43.9、MNT-01-D14（TD-1284・1285・1288・1292）: 控えに無い品の行は、
        // 復元の直前の products の値の 1 組（部門・取引先は名前、`m` の品は cm、負の在庫数、廃番の印、要再確認の範囲）を持ち、
        // 保存した一覧と復元の結果が同じ形。準備だけの予約は null。復元は在庫の記録を作らない。戻し直しは、まだ登録し直して
        // いない品の 1 組を前回の一覧から保ち、登録し直して値を変えた品は今の商品の 1 組だけになる（前回の値と混ぜない）
        let (dir, mut conn) = setup_test_db();
        let first = create_product(
            &mut conn,
            ProductCreateRequest {
                name: "控えの色".to_string(),
                jan_code: Some(jan(1)),
                initial_stock: 5,
                ..default_create_request()
            },
        )
        .unwrap()
        .product_code;
        let backup = backup_of(&conn, &dir, "b");
        let movements = |conn: &DbConnection| {
            crate::db::test_support::dump(conn, "SELECT * FROM inventory_movements ORDER BY id")
        };
        let backup_movements = movements(&rusqlite::Connection::open(&backup).unwrap());
        assert_eq!(backup_movements.len(), 1);

        // 控えの後: 控えに無い取引先と、既定と違う値の品
        let supplier =
            crate::biz::product_service::create_supplier(&conn, "控えの後の取引先".to_string())
                .unwrap();
        let mut create = |request: ProductCreateRequest| {
            let created = create_product(&mut conn, request).unwrap();
            (created.product_code, created.instore_code.unwrap())
        };
        let color = create(ProductCreateRequest {
            name: "控えの後の色".to_string(),
            jan_code: Some(jan(1)),
            department_id: 1,
            selling_price: 1200,
            cost_price_centi: 8333,
            tax_rate: crate::db::product_repo::ProductTaxRate::Rate8,
            stock_unit: ProductStockUnit::Ball,
            initial_stock: 7,
            maker_code: Some("MK-1".to_string()),
            supplier_id: Some(supplier.id),
            pos_stock_sync: false,
            confirmed_candidate_keys: Some(vec![first.clone()]),
            ..default_create_request()
        });
        let cloth = create(ProductCreateRequest {
            name: "控えの後の布".to_string(),
            stock_unit: ProductStockUnit::M,
            initial_stock: 130,
            pos_stock_sync: false,
            ..default_create_request()
        });
        let named = |name: &str| ProductCreateRequest {
            name: name.to_string(),
            ..default_create_request()
        };
        let discontinued = create(named("控えの後の廃番"));
        let recheck = create(named("控えの後の要再確認"));
        let prepared_only =
            crate::biz::instore_code::issue(&conn, 2, None, None, None, &Default::default())
                .unwrap()
                .instore_code;
        // 合成: 負の在庫数と、要再確認の写し（在庫数 9、範囲 7〜12）
        crate::biz::product_service::toggle_discontinue(&mut conn, &discontinued.0).unwrap();
        conn.execute(
            "UPDATE products SET stock_quantity = -4 WHERE product_code = ?1",
            [&discontinued.0],
        )
        .unwrap();
        conn.execute(
            "UPDATE products SET stock_quantity = 9, stock_recheck = 1, stock_range_low = 7,
             stock_range_high = 12 WHERE product_code = ?1",
            [&recheck.0],
        )
        .unwrap();
        assert!(movements(&conn).len() > backup_movements.len());

        let row = |pair: &(String, String), previous: serde_json::Value| {
            serde_json::json!({
                "product_code": pair.0, "instore_code": pair.1, "has_reservation": true,
                "previous": previous,
            })
        };
        let color_previous = serde_json::json!({
            "name": "控えの後の色", "jan_code": jan(1), "department_name": "その他小物",
            "supplier_name": "控えの後の取引先", "selling_price": 1200, "cost_price_centi": 8333,
            "tax_rate": "8", "stock_unit": "ball", "stock_quantity": 7, "stock_range": null,
            "maker_code": "MK-1", "pos_stock_sync": false, "is_discontinued": false,
        });
        let mut cloth_previous = default_previous("控えの後の布");
        cloth_previous["stock_unit"] = "m".into();
        cloth_previous["stock_quantity"] = 130.into();
        cloth_previous["pos_stock_sync"] = false.into();
        let mut discontinued_previous = default_previous("控えの後の廃番");
        discontinued_previous["stock_quantity"] = (-4).into();
        discontinued_previous["is_discontinued"] = true.into();
        let mut recheck_previous = default_previous("控えの後の要再確認");
        recheck_previous["stock_quantity"] = 9.into();
        recheck_previous["stock_range"] = serde_json::json!({ "low": 7, "high": 12 });
        let rest = serde_json::json!([
            row(&cloth, cloth_previous),
            row(&discontinued, discontinued_previous),
            row(&recheck, recheck_previous),
            row(
                &(prepared_only.clone(), prepared_only),
                serde_json::Value::Null
            ),
        ]);
        let with_color = |color_previous: serde_json::Value| {
            let mut rows = vec![row(&color, color_previous)];
            rows.extend(rest.as_array().unwrap().iter().cloned());
            serde_json::Value::Array(rows)
        };

        let (conn, result) = restore_with_result(conn, &dir, &backup);
        let expected = with_color(color_previous);
        assert_eq!(
            serde_json::to_value(&result.missing_products).unwrap(),
            expected
        );
        assert_eq!(missing_json(&conn), expected);
        assert_eq!(
            movements(&conn),
            backup_movements,
            "復元は在庫の記録を作らない"
        );

        // 戻し直し（復元の前の products にはもう無い品）: 前回の一覧の 1 組を保つ
        let (mut conn, again) = restore_with_result(conn, &dir, &backup);
        assert_eq!(
            serde_json::to_value(&again.missing_products).unwrap(),
            expected
        );

        // 値を変えて登録し直した品は、戻し直すと今の商品の 1 組だけになる（前回の取引先・品番・売価と混ざらない）
        create_product(
            &mut conn,
            ProductCreateRequest {
                name: "直した色".to_string(),
                jan_code: Some(jan(1)),
                selling_price: 999,
                initial_stock: 2,
                reregister: Some(crate::biz::product_service::ProductReregisterTarget {
                    product_code: color.0.clone(),
                    instore_code: color.1.clone(),
                }),
                ..default_create_request()
            },
        )
        .unwrap();
        let (conn, third) = restore_with_result(conn, &dir, &backup);
        let mut reregistered_previous = default_previous("直した色");
        reregistered_previous["jan_code"] = jan(1).into();
        reregistered_previous["selling_price"] = 999.into();
        reregistered_previous["stock_quantity"] = 2.into();
        let expected = with_color(reregistered_previous);
        assert_eq!(
            serde_json::to_value(&third.missing_products).unwrap(),
            expected
        );
        assert_eq!(missing_json(&conn), expected);
    }

    /// 控えの後に登録した予約ありの品が 1 つある DB と、その控え（戻すとその品が欠ける）
    fn one_missing_product() -> (tempfile::TempDir, DbConnection, std::path::PathBuf, String) {
        let (dir, mut conn) = setup_test_db();
        create_numbered(&mut conn, "控えの前の品").unwrap();
        let backup = backup_of(&conn, &dir, "b");
        let key = create_numbered(&mut conn, "予約ありの品").unwrap();
        (dir, conn, backup, key)
    }

    /// 復元の前の DB の前回の一覧（`restore_missing_products`）に値を置く（`value` は SQL の literal）
    fn set_previous_list(conn: &DbConnection, value: &str) {
        conn.execute(
            &format!(
                "INSERT OR REPLACE INTO app_settings (key, value, updated_at)
                 VALUES ('restore_missing_products', {value}, '2026-12-10T00:00:00')"
            ),
            [],
        )
        .unwrap();
    }

    fn sql_literal(rows: &serde_json::Value) -> String {
        format!("'{rows}'")
    }

    #[test]
    fn test_restore_missing_req907_previous_set_comes_from_product_then_valid_previous_list_then_null(
    ) {
        // REQ-907 / 71 §71.7 ステップ 2a・6a の 6（1 組の拾い方）、MNT-01-D14: 1 組は、その組について、商品を読めたら
        // 商品のもの、次に有効な前回の一覧の行のもの、どちらにも無ければ null。片方だけが壊れた両方向で、もう片方の 1 組を
        // 落とさない。どの試行も復元は成功する
        const PRODUCT: u8 = 0;
        const LIST: u8 = 1;
        const NONE: u8 = 2;
        let cases = [
            ("どちらも読める", false, None, PRODUCT),
            (
                "前回の一覧の値を読めない（BLOB）",
                false,
                Some("X'5B5D'"),
                PRODUCT,
            ),
            ("前回の一覧が JSON でない", false, Some("'{'"), PRODUCT),
            (
                "前回の一覧の行の形が違う",
                false,
                Some(r#"'[{"product_code":"A"}]'"#),
                PRODUCT,
            ),
            ("商品を読めず、前回の一覧は有効", true, None, LIST),
            ("両方とも読めない", true, Some("'{'"), NONE),
        ];
        for (label, break_product, broken_list, source) in cases {
            let (dir, conn, backup, key) = one_missing_product();
            let listed = RestoreMissingProduct {
                has_reservation: true,
                ..full_missing_row(&key, &key)
            };
            let valid_list = sql_literal(&serde_json::json!([listed]));
            set_previous_list(&conn, broken_list.unwrap_or(&valid_list));
            if break_product {
                // 合成の破損（採番表は読める）
                conn.execute(
                    "UPDATE products SET name = X'41' WHERE product_code = ?1",
                    [&key],
                )
                .unwrap();
            }

            let (conn, result) = restore_with_result(conn, &dir, &backup);

            let previous = match source {
                PRODUCT => default_previous("予約ありの品"),
                LIST => serde_json::to_value(&listed.previous).unwrap(),
                _ => serde_json::Value::Null,
            };
            let expected = serde_json::json!([{
                "product_code": key, "instore_code": key, "has_reservation": true,
                "previous": previous,
            }]);
            assert_eq!(
                serde_json::to_value(&result.missing_products).unwrap(),
                expected,
                "{label}"
            );
            assert_eq!(missing_json(&conn), expected, "{label}");
        }
    }

    #[test]
    fn test_restore_missing_req907_same_number_with_different_keys_are_two_rows_and_same_pair_is_one(
    ) {
        // REQ-907 / 71 §71.7 ステップ 6a の 6（発注 1550 の Finding Y1）: 照合の鍵は不変キーと店内コードの組。
        // 店内コードが同じで商品キーが違う 2 組も、商品キーが同じで店内コードが違う 2 組も別の行で、同じ組は
        // 予約・商品・前回の一覧の 3 つに在っても 1 行（照合を番号だけ・キーだけにすると行が減る）
        let (dir, conn, backup, key) = one_missing_product();
        let other_number = instore(2, 900, 1);
        let unlisted = |product_code: &str, instore_code: &str| RestoreMissingProduct {
            previous: None,
            ..full_missing_row(product_code, instore_code)
        };
        set_previous_list(
            &conn,
            &sql_literal(&serde_json::json!([
                unlisted("OTHER-KEY", &key),
                unlisted(&key, &other_number),
                full_missing_row(&key, &key),
            ])),
        );

        let (conn, result) = restore_with_result(conn, &dir, &backup);

        let expected = serde_json::json!([
            { "product_code": key, "instore_code": key, "has_reservation": true,
              "previous": default_previous("予約ありの品") },
            { "product_code": "OTHER-KEY", "instore_code": key, "has_reservation": false,
              "previous": null },
            { "product_code": key, "instore_code": other_number, "has_reservation": false,
              "previous": null },
        ]);
        assert_eq!(
            serde_json::to_value(&result.missing_products).unwrap(),
            expected
        );
        assert_eq!(missing_json(&conn), expected);
    }

    #[test]
    fn test_restore_missing_req907_row_shape_rule_rejects_missing_fields_and_out_of_order_range() {
        // REQ-907 / 43 §43.9（行の形の決まり）、71 §71.7 ステップ 2a、MNT-01-D14: 復元の前の DB の前回の一覧は、欄が 1 つでも
        // 欠けた行（入れ子の `previous`・`stock_range` の中も。欄は型から作った行から除き、試験に名を並べない）・広げる前の形・
        // 範囲の値の並びが違う行があれば、形が違う一覧として引き継がない（null と読み替えない）。復元は成功して記録を残し、
        // 一覧にしか無かった行は消え、予約の発行先は商品の 1 組で残る。値が null の欄と、両端が等しい範囲は読める
        let listed = full_missing_row("ONLY-LIST", &instore(2, 800, 1));
        let with_previous = |change: &dyn Fn(&mut RestorePreviousProduct)| {
            let mut row = listed.clone();
            change(row.previous.as_mut().unwrap());
            serde_json::to_value(row).unwrap()
        };
        let full = serde_json::to_value(&listed).unwrap();
        let without_one_field = rows_without_one_field(&full);
        assert!(
            without_one_field.len() >= 19,
            "行・previous・stock_range の欄ごとに 1 行: {without_one_field:?}"
        );
        let mut cases: Vec<(String, serde_json::Value, bool)> = without_one_field
            .into_iter()
            .map(|(field, row)| (format!("{field} の欄が欠ける"), row, false))
            .collect();
        cases.extend([
            (
                "広げる前の形（行の直下に name・jan_code、previous なし）".to_string(),
                serde_json::json!({
                    "product_code": "ONLY-LIST", "instore_code": listed.instore_code,
                    "has_reservation": false, "name": "一覧だけの品", "jan_code": null,
                }),
                false,
            ),
            (
                "範囲の low が high より大きい".to_string(),
                with_previous(&|previous| {
                    previous.stock_range = Some(RestorePreviousStockRange { low: 12, high: 7 })
                }),
                false,
            ),
            (
                "在庫数が範囲の外".to_string(),
                with_previous(&|previous| previous.stock_quantity = 13),
                false,
            ),
            ("全部の欄に値がある".to_string(), full.clone(), true),
            (
                "両端が等しい範囲".to_string(),
                with_previous(&|previous| {
                    previous.stock_quantity = 5;
                    previous.stock_range = Some(RestorePreviousStockRange { low: 5, high: 5 });
                }),
                true,
            ),
            (
                "値が null の欄（欄はある）".to_string(),
                with_previous(&|previous| {
                    previous.jan_code = None;
                    previous.supplier_name = None;
                    previous.stock_range = None;
                    previous.maker_code = None;
                }),
                true,
            ),
            (
                "previous が null（欄はある）".to_string(),
                serde_json::to_value(RestoreMissingProduct {
                    previous: None,
                    ..listed.clone()
                })
                .unwrap(),
                true,
            ),
        ]);
        for (label, listed_row, readable) in cases {
            let (dir, conn, backup, key) = one_missing_product();
            set_previous_list(&conn, &sql_literal(&serde_json::json!([listed_row])));

            let ((conn, result), logs) =
                crate::test_tracing::capture(|| restore_with_result(conn, &dir, &backup));

            let mut expected = vec![serde_json::json!({
                "product_code": key, "instore_code": key, "has_reservation": true,
                "previous": default_previous("予約ありの品"),
            })];
            if readable {
                expected.push(listed_row);
            }
            let expected = serde_json::Value::Array(expected);
            assert_eq!(
                serde_json::to_value(&result.missing_products).unwrap(),
                expected,
                "{label}"
            );
            assert_eq!(missing_json(&conn), expected, "{label}");
            assert_eq!(
                logs.contains("前回の復元の後に直す品の一覧（控えに無い品）を読めない"),
                !readable,
                "{label}: {logs}"
            );
        }

        // 控えの DB に残っていた同じ key の値は、広げる前の形でも壊れた値でも読まずに置き換える（復元の結果に響かない）
        for value in ["'{'", r#"'[{"product_code":"A","name":"旧"}]'"#] {
            let (dir, conn, backup, key) = one_missing_product();
            set_previous_list(&rusqlite::Connection::open(&backup).unwrap(), value);
            let (conn, result) = restore_with_result(conn, &dir, &backup);
            let expected = serde_json::json!([{
                "product_code": key, "instore_code": key, "has_reservation": true,
                "previous": default_previous("予約ありの品"),
            }]);
            assert_eq!(
                serde_json::to_value(&result.missing_products).unwrap(),
                expected,
                "{value}"
            );
            assert_eq!(missing_json(&conn), expected, "{value}");
        }
    }

    #[test]
    fn test_restore_missing_req907_product_copy_with_stock_outside_range_keeps_pair_without_its_set(
    ) {
        // REQ-907 / 43 §43.9（行の形の決まり: `low <= stock_quantity <= high`）、71 §71.7 ステップ 2a・6a の 6
        // （発注 1541 の Finding C4、発注 1544 の Finding K1）: 要再確認の写しの在庫数が範囲の外の品（products の CHECK が
        // 守るのは low ≤ high だけ）は、合わない 1 組を一覧に書かず、読めた商品キーと店内コードの組は残す。予約の無い品でも
        // 1 件が残り、`previous` は有効な前回の一覧の行があればその 1 組、無ければ null。保存した一覧は次の復元でも読める
        for with_previous_list in [false, true] {
            let (dir, conn, backup, key) = one_missing_product();
            // 合成: 予約の無い品にし、写しを在庫数 13・範囲 7〜12 にする
            conn.execute(
                "DELETE FROM instore_code_reservations WHERE product_code = ?1",
                [&key],
            )
            .unwrap();
            conn.execute(
                "UPDATE products SET stock_quantity = 13, stock_recheck = 1, stock_range_low = 7,
                 stock_range_high = 12 WHERE product_code = ?1",
                [&key],
            )
            .unwrap();
            let listed = full_missing_row(&key, &key);
            if with_previous_list {
                set_previous_list(&conn, &sql_literal(&serde_json::json!([listed])));
            }

            let ((conn, result), logs) =
                crate::test_tracing::capture(|| restore_with_result(conn, &dir, &backup));

            let previous = if with_previous_list {
                serde_json::to_value(&listed.previous).unwrap()
            } else {
                serde_json::Value::Null
            };
            let expected = serde_json::json!([{
                "product_code": key, "instore_code": key, "has_reservation": false,
                "previous": previous,
            }]);
            assert_eq!(
                serde_json::to_value(&result.missing_products).unwrap(),
                expected,
                "前回の一覧あり: {with_previous_list}"
            );
            assert_eq!(missing_json(&conn), expected);
            assert!(
                logs.contains("WARN") && logs.contains("並びが合わない"),
                "{logs}"
            );
            // 保存した一覧は行の形の決まりに合う（次の復元が引き継ぐ）
            let (_conn, again) = restore_with_result(conn, &dir, &backup);
            assert_eq!(again.missing_products, result.missing_products);
        }
    }

    #[test]
    fn test_sales_reimport_req901_restore_writes_backup_created_at_every_time_and_rolls_back_on_write_failure(
    ) {
        // REQ-901 / 71 §71.7 ステップ 6a の 7・8、43 §43.9、MNT-01-D15（TD-1290）: 復元は成功のたびに、復元先の
        // `restore_sales_reimport_since` に結果の `backup_created_at` と同じ文字列を書く（直す品が 0 件でも。使う人が
        // 空文字にした後の戻し直しでも。控えの DB に別の値・空文字が残っていても。file 名が規約に合わない控えは file 名）。
        // 品の 2 つの一覧と結果の形は変わらない。この key の書込みの失敗は復元の失敗で、元の DB へ戻る
        const KEY: &str = "restore_sales_reimport_since";
        let (dir, mut conn) = setup_test_db();
        create_numbered(&mut conn, "控えの前の品").unwrap();
        let backup = backup_of(&conn, &dir, "b");
        assert_eq!(setting(&conn, KEY), None);

        let (conn, first) = restore_with_result(conn, &dir, &backup);
        assert!(first.missing_products.is_empty() && first.jan_cleared_products.is_empty());
        let created_at = first.backup_created_at.clone();
        assert!(
            chrono::NaiveDateTime::parse_from_str(&created_at, "%Y-%m-%d %H:%M:%S").is_ok(),
            "{created_at}"
        );
        assert_eq!(setting(&conn, KEY).as_deref(), Some(created_at.as_str()));
        assert_eq!(
            serde_json::to_value(&first).unwrap(),
            serde_json::json!({
                "used_backup_allocation": first.used_backup_allocation,
                "backup_created_at": created_at,
                "missing_products": [],
                "jan_cleared_products": [],
            }),
            "結果に欄を足さない"
        );

        // 使う人が一覧から外した（空文字）後に、同じ控えを戻し直す
        system_repo::upsert_setting(&conn, KEY, "").unwrap();
        let (conn, again) = restore_with_result(conn, &dir, &backup);
        assert_eq!(again, first);
        assert_eq!(setting(&conn, KEY).as_deref(), Some(created_at.as_str()));

        // 控えの DB に残っていた値（別の日時・空文字）は読まずに置き換える。file 名が規約に合わない控えは file 名が入る
        let mut conn = conn;
        for (name, stale) in [
            ("renamed-1.db", "2001-01-01 00:00:00"),
            ("renamed-2.db", ""),
        ] {
            let renamed = dir.path().join(name);
            std::fs::copy(&backup, &renamed).unwrap();
            system_repo::upsert_setting(&rusqlite::Connection::open(&renamed).unwrap(), KEY, stale)
                .unwrap();
            let (restored, result) = restore_with_result(conn, &dir, &renamed);
            assert_eq!(result.backup_created_at, name);
            assert_eq!(setting(&restored, KEY).as_deref(), Some(name));
            conn = restored;
        }

        // 失敗の注入（控えの中の trigger。production に hook を足さない）: 復元は失敗して元の DB へ戻り、値は復元の前のまま
        let blocked = dir.path().join("blocked.db");
        std::fs::copy(&backup, &blocked).unwrap();
        rusqlite::Connection::open(&blocked)
            .unwrap()
            .execute_batch(&format!(
                "CREATE TRIGGER block_insert BEFORE INSERT ON app_settings WHEN NEW.key = '{KEY}'
                 BEGIN SELECT RAISE(ABORT, 'injected'); END;
                 CREATE TRIGGER block_update BEFORE UPDATE ON app_settings WHEN NEW.key = '{KEY}'
                 BEGIN SELECT RAISE(ABORT, 'injected'); END;"
            ))
            .unwrap();
        let blocked_bytes = std::fs::read(&blocked).unwrap();
        let before = (
            setting(&conn, KEY),
            setting(&conn, "restore_missing_products"),
            setting(&conn, "restore_jan_cleared_products"),
        );
        assert_eq!(before.0.as_deref(), Some("renamed-2.db"));
        let db_path = dir.path().join("test.db");
        match crate::mnt::backup::restore_backup(
            conn,
            &blocked,
            &db_path,
            crate::biz::instore_code::allows_pair,
        ) {
            Err(crate::mnt::backup::RestoreError::Recovered(_)) => {}
            Err(other) => panic!("元の DB へ戻した失敗を期待しました: {other}"),
            Ok((_, result)) => panic!("復元が成功しました: {result:?}"),
        }
        let reopened = crate::db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(
            (
                setting(&reopened, KEY),
                setting(&reopened, "restore_missing_products"),
                setting(&reopened, "restore_jan_cleared_products"),
            ),
            before
        );
        assert_eq!(std::fs::read(&blocked).unwrap(), blocked_bytes);
    }

    #[test]
    fn test_refresh_plu_register_snapshot_from_sd_req907_not_carried_restore_stays_stopped_on_equal_settlement_no(
    ) {
        // REQ-907 / 33 §16.3 手順 2・§16.8（owner の決定 TD-954・TD-979）: 引き継がなかった restore の後は
        // 照合日時が無い。backup と同じ精算回数の SD では照合せず、書出しは次の精算の SD を読むまで止まる
        // （等しい SD で照合すると、backup の後にレジへ書いた枠を空きと見て、別の商品に同じ枠を割り当てうる）。
        // 同じ PC の restore は 1 組を引き継いで止まらない（D-176 (1)）ので、backup の方が精算回数の大きい形で作る
        let (dir, mut conn) = setup_test_db();
        // 店内コードを発番済みの店にする（未発番の店の restore は発番待ちで始まり、照合しない読取りでも基準を覚える。
        // 71 §71.7 ステップ 6a の 5。この試験は PLU の記録だけを見る）
        create_numbered(&mut conn, "発番済みの店").unwrap();
        seed_product_for_plu(&conn, "RESTORE-A", "A", 1, false, true);
        assert!(matches!(
            read_sd(&mut conn, "0042", &occupied_217()),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        let backup = backup_of(&conn, &dir, "backups");
        system_repo::upsert_setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY, "41").unwrap();
        let mut conn = restore(conn, &dir, &backup);
        // 照合日時が無く、精算回数の記録は残る（UI-08 が restore の後の知らせを出す条件。67 §67.9）
        let summary = get_plu_slot_summary(&conn).unwrap();
        assert_eq!(summary.snapshot_at, None);
        assert!(summary.has_settlement_no);

        let before = reconcile_state(&conn);
        assert!(matches!(
            read_sd(&mut conn, "0042", &occupied_217()),
            PluRegisterSnapshotRefresh::Unchanged
        ));
        assert_eq!(reconcile_state(&conn), before);
        assert!(export_refused(&mut conn));

        // 次の精算の SD を読むと照合され、書出しが通る
        assert!(matches!(
            read_sd(&mut conn, "0043", &occupied_217()),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        assert_eq!(
            memory_numbers(&prepare(&mut conn, ExportMode::Diff)),
            vec![218]
        );
    }

    #[test]
    fn test_restore_then_stale_sd_req907_does_not_free_register_slot() {
        // REQ-907 / 33 §16.3 手順 2・§16.8（D-176 (1)。経路ア）: restore は最後に照合した精算回数と枠を
        // 復元の前の DB のまま残すので、restore の前の最後の照合より古い SD では照合せず、レジで使われている枠を空きと見ない
        let (dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "STALE-A", "A", 1, false, true);
        assert!(matches!(
            read_sd(&mut conn, "0040", &[]),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        let backup = backup_of(&conn, &dir, "backups");
        assert!(matches!(
            read_sd(&mut conn, "0045", &occupied_217()),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        let mut conn = restore(conn, &dir, &backup);

        // 217 番が空だった精算 42 の SD: 照合せず、枠も照合日時も変わらない
        let before = reconcile_state(&conn);
        assert!(matches!(
            read_sd(&mut conn, "0042", &[]),
            PluRegisterSnapshotRefresh::SkippedOlder
        ));
        assert_eq!(reconcile_state(&conn), before);
        // 書出しは止まらず、レジで使われている 217 番を予約しない
        assert_eq!(
            memory_numbers(&prepare(&mut conn, ExportMode::Diff)),
            vec![218]
        );
        assert_eq!(slot(&conn, 217).status, PluSlotStatus::External);

        assert!(matches!(
            read_sd(&mut conn, "0046", &occupied_217()),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        assert_eq!(slot(&conn, 217).status, PluSlotStatus::External);
        assert_eq!(
            slot(&conn, 217).scanning_code,
            Some(occupied_217()[0].1.clone())
        );
    }

    #[test]
    fn test_restore_then_export_req907_keeps_slot_written_before_restore() {
        // REQ-907 / 33 §16.3 の gate・§16.4 手順 4〜5・§16.9（D-176 (1)。経路イ）: backup の後にレジへ書いた枠を、
        // restore の後に別の商品へ割り当てない。同じ PC の restore の後は書出しが止まらない
        for read_sd_after_restore in [false, true] {
            let (dir, mut conn) = setup_test_db();
            // prepare は JAN の昇順に枠を取る。枠の表が backup へ戻っていれば、JAN の小さい B が 217 番を取る
            let (jan_b, jan_a) = (valid_jan_from_seed(1), valid_jan_from_seed(2));
            seed_product_for_plu_with_jan(&conn, "SLOT-A", Some(&jan_a), "A", 1, false, true);
            seed_product_for_plu_with_jan(&conn, "SLOT-B", Some(&jan_b), "B", 1, false, false);
            set_plu_state(&conn, "SLOT-B", false, false);
            assert!(matches!(
                read_sd(&mut conn, "0042", &[]),
                PluRegisterSnapshotRefresh::Refreshed(_)
            ));
            let backup = backup_of(&conn, &dir, "backups");
            let saved = prepare(&mut conn, ExportMode::Diff);
            assert_eq!(memory_numbers(&saved), vec![217]);
            confirm(&mut conn, &saved);

            let mut conn = restore(conn, &dir, &backup);
            if read_sd_after_restore {
                // 書込みの前の締めの SD（217 番はまだ空）
                assert!(matches!(
                    read_sd(&mut conn, "0043", &[]),
                    PluRegisterSnapshotRefresh::Refreshed(_)
                ));
            }
            set_plu_state(&conn, "SLOT-B", true, true);
            let diff = prepare(&mut conn, ExportMode::Diff);

            let row_of = |code: &str| {
                diff.prepared_rows
                    .iter()
                    .find(|row| row.target_product_codes == [code])
                    .map(|row| row.memory_no)
            };
            assert_eq!(row_of("SLOT-B"), Some(218), "{read_sd_after_restore}");
            assert_eq!(row_of("SLOT-A"), Some(217), "{read_sd_after_restore}");
            let a_slot = slot(&conn, 217);
            assert_eq!(a_slot.scanning_code.as_deref(), Some(jan_a.as_str()));
            assert_eq!(a_slot.status, PluSlotStatus::Active);
            let (text, _, _) = encoding_rs::SHIFT_JIS.decode(&diff.plu_output.bytes);
            assert!(
                !text
                    .lines()
                    .any(|line| line.starts_with("000217") && line.contains(&jan_b)),
                "{text}"
            );
        }
    }

    #[test]
    fn test_restore_keyless_backup_then_same_sd_req907_keeps_current_record_without_reconcile() {
        // REQ-907 / 33 §16.3 手順 2・§16.8（D-176 (1)）: 最初の照合より前に作った backup（精算回数の key が無い）を
        // 戻しても、PLU の記録は復元の前の DB の 1 組で、同じ精算の SD では照合せず、restore の前に取った枠を空きにしない
        let (dir, mut conn) = setup_test_db();
        // 店内コードを発番済みの店にする（未発番の店の restore は発番待ちで始まり、照合しない読取りでも基準を覚える。
        // 71 §71.7 ステップ 6a の 5。この試験は PLU の記録だけを見る）
        create_numbered(&mut conn, "発番済みの店").unwrap();
        let jan_a = valid_jan_from_seed(2);
        seed_product_for_plu_with_jan(&conn, "KEYLESS-A", Some(&jan_a), "A", 1, false, true);
        // 一度も照合していない DB（seed の helper が書いた照合日時を外す）
        system_repo::delete_setting(&conn, SNAPSHOT_AT_KEY).unwrap();
        let backup = backup_of(&conn, &dir, "backups");
        assert!(matches!(
            read_sd(&mut conn, "0042", &[]),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        assert_eq!(
            memory_numbers(&prepare(&mut conn, ExportMode::Diff)),
            vec![217]
        );
        let record = |conn: &DbConnection| {
            (
                slot_rows(conn),
                setting(conn, SNAPSHOT_SETTLEMENT_NO_KEY),
                setting(conn, SNAPSHOT_AT_KEY),
                setting(conn, SNAPSHOT_WAIT_NEXT_CLOSE_KEY),
            )
        };
        let before_restore = record(&conn);
        assert_eq!(before_restore.1.as_deref(), Some("42"));
        assert!(before_restore.2.is_some());

        let mut conn = restore(conn, &dir, &backup);

        assert_eq!(record(&conn), before_restore);
        let before = reconcile_state(&conn);
        // 1 組（照合日時つき）を引き継いだので、今の照合はこの締めのもの（D-183）
        assert!(matches!(
            read_sd(&mut conn, "0042", &[]),
            PluRegisterSnapshotRefresh::AlreadyCurrent(PluRegisterSnapshotSettlement {
                settlement_no: 42,
                ..
            })
        ));
        assert_eq!(reconcile_state(&conn), before);
        let a_slot = slot(&conn, 217);
        assert_eq!(a_slot.scanning_code.as_deref(), Some(jan_a.as_str()));
        assert_eq!(a_slot.status, PluSlotStatus::Reserved);
    }

    #[test]
    fn test_refresh_plu_register_snapshot_from_sd_req907_wait_flag_records_first_sd_without_reconcile(
    ) {
        // REQ-907 / 33 §16.3 手順 2 の待つ印の分岐（D-176 (2)）: 待つ印があるときは、最初に読んだ SD では照合せず
        // 精算回数だけを覚えて待つ印を消す。古い SD・読めない key・使えない Z004 では待つ印を残す。待つ印が無ければ今までどおり
        let (_dir, mut conn) = setup_test_db();
        let sd = |settlement_no: &str| vec![snapshot_bytes(settlement_no, &occupied_217())];
        let unchanged: fn(&PluRegisterSnapshotRefresh) -> bool =
            |refresh| matches!(refresh, PluRegisterSnapshotRefresh::Unchanged);
        // (場合, 読む前の key, 読む Z004, 期待する結果, 読んだ後の key, 読んだ後に待つ印が残るか)
        type Case = (
            &'static str,
            Option<&'static str>,
            Vec<Vec<u8>>,
            fn(&PluRegisterSnapshotRefresh) -> bool,
            Option<&'static str>,
            bool,
        );
        let cases: [Case; 7] = [
            ("key が無い", None, sd("0043"), unchanged, Some("43"), false),
            (
                "N が key より大きい",
                Some("42"),
                sd("0043"),
                unchanged,
                Some("43"),
                false,
            ),
            (
                "N が key と等しい",
                Some("0043"),
                sd("0043"),
                unchanged,
                Some("0043"),
                false,
            ),
            (
                "N が key より小さい",
                Some("44"),
                sd("0043"),
                |refresh| matches!(refresh, PluRegisterSnapshotRefresh::SkippedOlder),
                Some("44"),
                true,
            ),
            (
                "key が整数として読めない",
                Some("4x"),
                sd("0043"),
                unchanged,
                Some("4x"),
                true,
            ),
            (
                "使える Z004 が無い",
                Some("42"),
                vec![b"garbage".to_vec()],
                unchanged,
                Some("42"),
                true,
            ),
            (
                "同じ値で中身の違う Z004",
                Some("42"),
                vec![snapshot_bytes("0043", &[]), sd("0043").remove(0)],
                unchanged,
                Some("42"),
                true,
            ),
        ];
        let untouched = |conn: &DbConnection| {
            (
                slot_rows(conn),
                crate::db::test_support::dump(conn, "SELECT * FROM operation_logs ORDER BY id"),
                setting(conn, SNAPSHOT_AT_KEY),
            )
        };
        let before = untouched(&conn);
        assert_eq!(before.2, None);
        for (label, key_before, files, expected, key_after, wait_after) in cases {
            system_repo::delete_setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY).unwrap();
            if let Some(key) = key_before {
                system_repo::upsert_setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY, key).unwrap();
            }
            // 値は見ない（空文字でも印）
            system_repo::upsert_setting(&conn, SNAPSHOT_WAIT_NEXT_CLOSE_KEY, "").unwrap();

            let refresh = refresh_plu_register_snapshot_from_sd(&mut conn, &files).unwrap();

            assert!(expected(&refresh), "{label}: {refresh:?}");
            assert_eq!(
                setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY).as_deref(),
                key_after,
                "{label}"
            );
            assert_eq!(
                setting(&conn, SNAPSHOT_WAIT_NEXT_CLOSE_KEY).is_some(),
                wait_after,
                "{label}"
            );
            // 照合はしない: 枠・操作ログは変わらず、照合日時は無いまま
            assert_eq!(untouched(&conn), before, "{label}");
        }

        // key の書込みと待つ印の削除は 1 つの TX: 待つ印を消せなければ key も変わらず、次の読取りでやり直す
        system_repo::upsert_setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY, "42").unwrap();
        system_repo::upsert_setting(&conn, SNAPSHOT_WAIT_NEXT_CLOSE_KEY, "1").unwrap();
        conn.execute_batch(
            "CREATE TRIGGER block_wait_delete BEFORE DELETE ON app_settings
             WHEN OLD.key = 'plu_register_snapshot_wait_next_close'
             BEGIN SELECT RAISE(ABORT, 'injected'); END;",
        )
        .unwrap();
        assert!(refresh_plu_register_snapshot_from_sd(&mut conn, &sd("0043")).is_err());
        assert_eq!(
            setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY).as_deref(),
            Some("42")
        );
        assert!(setting(&conn, SNAPSHOT_WAIT_NEXT_CLOSE_KEY).is_some());
        conn.execute_batch("DROP TRIGGER block_wait_delete")
            .unwrap();
        assert!(unchanged(&read_sd(&mut conn, "0043", &occupied_217())));
        assert_eq!(
            setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY).as_deref(),
            Some("43")
        );
        assert_eq!(setting(&conn, SNAPSHOT_WAIT_NEXT_CLOSE_KEY), None);

        // 待つ印を消した後は今の規則だけが働く: 同じ精算は照合せず、次の締めの SD で照合する
        let state = reconcile_state(&conn);
        assert!(unchanged(&read_sd(&mut conn, "0043", &occupied_217())));
        assert_eq!(reconcile_state(&conn), state);
        assert!(matches!(
            read_sd(&mut conn, "0044", &occupied_217()),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        assert_eq!(slot(&conn, 217).status, PluSlotStatus::External);
        assert!(setting(&conn, SNAPSHOT_AT_KEY).is_some());

        // 待つ印が無い DB（新しく入れた店）の最初の読取りは、今までどおり照合する
        let (_dir, mut fresh) = setup_test_db();
        assert!(matches!(
            read_sd(&mut fresh, "0043", &occupied_217()),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
    }

    #[test]
    fn test_restore_on_db_without_settlement_no_req907_waits_for_close_after_first_sd() {
        // REQ-907 / 33 §16.3 手順 2・§16.8、71 §71.7 ステップ 6a（D-176 (2)、DR-5。新しい PC の経路イ）:
        // 一度も照合していない DB に戻した後は、最初に読んだ SD では照合せず、それより後の締めの SD まで書出しを止める
        let (old_dir, mut old_pc) = setup_test_db();
        seed_product_for_plu(&old_pc, "NEWPC-A", "A", 1, false, true);
        system_repo::delete_setting(&old_pc, SNAPSHOT_AT_KEY).unwrap();
        let keyless = backup_of(&old_pc, &old_dir, "keyless");
        let mut backup_at = |settlement_no: &str| {
            assert!(matches!(
                read_sd(&mut old_pc, settlement_no, &[]),
                PluRegisterSnapshotRefresh::Refreshed(_)
            ));
            backup_of(&old_pc, &old_dir, settlement_no)
        };
        let (backup_40, backup_42) = (backup_at("0040"), backup_at("0042"));
        // 新しい PC: 一度も照合していない DB へ、順に戻す
        let new_pc = |backups: &[&std::path::Path]| {
            let (dir, mut conn) = setup_test_db();
            for backup in backups {
                conn = restore(conn, &dir, backup);
            }
            (dir, conn)
        };
        let key = |conn: &DbConnection| setting(conn, SNAPSHOT_SETTLEMENT_NO_KEY);
        let waiting = |conn: &DbConnection| setting(conn, SNAPSHOT_WAIT_NEXT_CLOSE_KEY).is_some();
        let unchanged = |refresh| matches!(refresh, PluRegisterSnapshotRefresh::Unchanged);
        let refreshed = |refresh| matches!(refresh, PluRegisterSnapshotRefresh::Refreshed(_));

        // (1) と (6): 先に key 40 の backup を戻し、SD を読まずに key 42 の backup で戻し直しても、待ちは外れない
        let both: [&std::path::Path; 2] = [&backup_40, &backup_42];
        for backups in [&both[1..], &both[..]] {
            let (_dir, mut conn) = new_pc(backups);
            let label = backups.len();
            let summary = get_plu_slot_summary(&conn).unwrap();
            assert_eq!(summary.snapshot_at, None, "{label}");
            assert!(summary.has_settlement_no, "{label}");
            assert_eq!(key(&conn).as_deref(), Some("42"), "{label}");
            assert!(waiting(&conn), "{label}");

            // 今の SD（217 番が空）: 精算回数を覚えるだけで、照合しない
            let slots = slot_rows(&conn);
            assert!(unchanged(read_sd(&mut conn, "0043", &[])), "{label}");
            assert_eq!(slot_rows(&conn), slots, "{label}");
            assert_eq!(setting(&conn, SNAPSHOT_AT_KEY), None, "{label}");
            assert_eq!(key(&conn).as_deref(), Some("43"), "{label}");
            assert!(!waiting(&conn), "{label}");
            assert!(export_refused(&mut conn), "{label}");
            // 同じ SD をもう一度読んでも何も変わらない
            let state = reconcile_state(&conn);
            assert!(unchanged(read_sd(&mut conn, "0043", &[])), "{label}");
            assert_eq!(reconcile_state(&conn), state, "{label}");

            // 次の締めの SD（前の PC がレジへ入れた 217 番が写っている）: 照合し、書出しが戻る
            assert!(
                refreshed(read_sd(&mut conn, "0044", &occupied_217())),
                "{label}"
            );
            assert_eq!(slot(&conn, 217).status, PluSlotStatus::External, "{label}");
            assert_eq!(
                memory_numbers(&prepare(&mut conn, ExportMode::Diff)),
                vec![218],
                "{label}"
            );
        }

        // (2) 最初に backup と同じ精算を読む: 照合せず、key はそのまま、待つ印が消え、次の締めで照合する
        let (_dir, mut conn) = new_pc(&both[1..]);
        assert!(unchanged(read_sd(&mut conn, "0042", &[])));
        assert_eq!(key(&conn).as_deref(), Some("42"));
        assert!(!waiting(&conn));
        assert_eq!(setting(&conn, SNAPSHOT_AT_KEY), None);
        assert!(refreshed(read_sd(&mut conn, "0043", &[])));

        // (3) 最初に古い SD を読む: 基準にしない（待つ印を残す）
        let (_dir, mut conn) = new_pc(&both[1..]);
        assert!(matches!(
            read_sd(&mut conn, "0041", &[]),
            PluRegisterSnapshotRefresh::SkippedOlder
        ));
        assert!(waiting(&conn));
        assert_eq!(key(&conn).as_deref(), Some("42"));

        // (4) backup に key が無い: 最初の SD で key を覚え、照合しない
        let (_dir, mut conn) = new_pc(&[keyless.as_path()]);
        let summary = get_plu_slot_summary(&conn).unwrap();
        assert_eq!(summary.snapshot_at, None);
        assert!(!summary.has_settlement_no);
        assert!(waiting(&conn));
        assert!(unchanged(read_sd(&mut conn, "0043", &[])));
        assert_eq!(key(&conn).as_deref(), Some("43"));
        assert_eq!(setting(&conn, SNAPSHOT_AT_KEY), None);
        assert!(!waiting(&conn));

        // (5) restore をしていない DB（待つ印も key も無い）: 最初の Z004 で今までどおり照合する
        let (_dir, mut conn) = setup_test_db();
        assert!(refreshed(read_sd(&mut conn, "0043", &[])));
    }

    #[test]
    fn test_restore_backup_with_blob_wait_flag_req907_reopens_export_after_next_close() {
        // REQ-907 / 33 §16.3 手順 2（D-176 (2)）: 待つ印は行があるかだけを見て、値を読まない。
        // 控えの待つ印の値が BLOB でも、戻した後の最初の SD で精算回数を覚え、次の締めの SD で照合して書出しが戻る
        let (backup_dir, backup_conn) = setup_test_db();
        seed_product_for_plu(&backup_conn, "BLOB-A", "A", 1, false, true);
        system_repo::delete_setting(&backup_conn, SNAPSHOT_AT_KEY).unwrap();
        system_repo::upsert_setting(&backup_conn, SNAPSHOT_SETTLEMENT_NO_KEY, "42").unwrap();
        backup_conn
            .execute(
                "INSERT INTO app_settings (key, value, updated_at) VALUES (?1, X'31', '2026-11-01T00:00:00')",
                [SNAPSHOT_WAIT_NEXT_CLOSE_KEY],
            )
            .unwrap();
        let backup = backup_of(&backup_conn, &backup_dir, "blob");
        // 復元の前の DB: key が無い（復元が待つ印を書き直す）と、backup より小さい key（控えの印が残る）
        for current_key in [None, Some("40")] {
            let (dir, conn) = setup_test_db();
            if let Some(key) = current_key {
                system_repo::upsert_setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY, key).unwrap();
            }
            let mut conn = restore(conn, &dir, &backup);
            assert!(export_refused(&mut conn), "{current_key:?}");

            let first =
                refresh_plu_register_snapshot_from_sd(&mut conn, &[snapshot_bytes("0043", &[])]);
            assert!(
                matches!(first, Ok(PluRegisterSnapshotRefresh::Unchanged)),
                "{current_key:?}: {first:?}"
            );
            assert_eq!(
                setting(&conn, SNAPSHOT_SETTLEMENT_NO_KEY).as_deref(),
                Some("43"),
                "{current_key:?}"
            );
            let second = read_sd(&mut conn, "0044", &occupied_217());
            assert!(
                matches!(second, PluRegisterSnapshotRefresh::Refreshed(_)),
                "{current_key:?}: {second:?}"
            );
            assert!(!export_refused(&mut conn), "{current_key:?}");
        }
    }

    #[test]
    fn test_restore_then_confirm_of_pre_restore_export_req907_is_decided_by_row_hash() {
        // REQ-907 / 33 §16.5（変えない規則の確かめ）: restore の前に保存した書出しの confirm は、引き継いだ枠で
        // 枠の状態の検査を通り、復元した DB の商品から求めた行が同じ商品だけを未反映から外す。
        // restore で対象でなくなった商品は変えず、数えず、返さない
        let (dir, mut conn) = setup_test_db();
        let jan = valid_jan_from_seed;
        seed_product_for_plu_with_jan(&conn, "ROW-SAME", Some(&jan(1)), "SAME", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "ROW-PRICE", Some(&jan(2)), "PRICE", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "ROW-OFF", Some(&jan(3)), "OFF", 1, false, false);
        set_plu_state(&conn, "ROW-OFF", false, false);
        assert!(matches!(
            read_sd(&mut conn, "0042", &[]),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        let backup = backup_of(&conn, &dir, "backups");
        // backup の後: 値段を直し、対象でなかった商品を対象にして、書き出す（confirm はまだ）
        conn.execute(
            "UPDATE products SET selling_price = 800 WHERE product_code = 'ROW-PRICE'",
            [],
        )
        .unwrap();
        set_plu_state(&conn, "ROW-OFF", true, true);
        let saved = prepare(&mut conn, ExportMode::Full);
        assert_eq!(memory_numbers(&saved), vec![217, 218, 219]);

        let mut conn = restore(conn, &dir, &backup);
        let result = confirm(&mut conn, &saved);

        assert_eq!(result.updated_count, 1);
        assert_eq!(
            result.remaining_products,
            vec![PluRemainingProduct {
                product_code: "ROW-PRICE".to_string(),
                name: "PRICE".to_string(),
                reason: PluRemainingReason::ContentChanged,
            }]
        );
        assert_eq!(dirty_codes(&conn), vec!["ROW-PRICE"]);
        assert!(!plu_dirty(&conn, "ROW-OFF"));
        assert_eq!(slot(&conn, 217).status, PluSlotStatus::Active);
        assert_eq!(slot(&conn, 218).status, PluSlotStatus::Reserved);
        assert_eq!(slot(&conn, 219).status, PluSlotStatus::Reserved);
    }

    #[test]
    fn test_restore_then_confirm_of_pre_restore_export_req907_rejects_whole_file_when_product_missing_or_jan_differs(
    ) {
        // REQ-907 / 33 §16.5（変えない規則の確かめ）: restore の前に保存した書出しに、復元した DB に無い商品の行・
        // JAN が backup の時点へ戻って枠と合わない商品の行が 1 つでもあれば、全体を拒み、ほかの行の商品も枠も変えない
        let jan = valid_jan_from_seed;
        for missing_product in [true, false] {
            let (dir, mut conn) = setup_test_db();
            seed_product_for_plu_with_jan(&conn, "ROW-KEEP", Some(&jan(1)), "KEEP", 1, false, true);
            if !missing_product {
                seed_product_for_plu_with_jan(
                    &conn,
                    "ROW-JAN",
                    Some(&jan(3)),
                    "JAN",
                    1,
                    false,
                    true,
                );
            }
            assert!(matches!(
                read_sd(&mut conn, "0042", &[]),
                PluRegisterSnapshotRefresh::Refreshed(_)
            ));
            let backup = backup_of(&conn, &dir, "backups");
            if missing_product {
                // backup の後に作った商品
                seed_product_for_plu_with_jan(
                    &conn,
                    "ROW-NEW",
                    Some(&jan(2)),
                    "NEW",
                    1,
                    false,
                    true,
                );
            } else {
                // backup の後に JAN を直した商品
                conn.execute(
                    "UPDATE products SET jan_code = ?1 WHERE product_code = 'ROW-JAN'",
                    [jan(4)],
                )
                .unwrap();
            }
            let saved = prepare(&mut conn, ExportMode::Full);
            assert_eq!(memory_numbers(&saved), vec![217, 218]);

            let mut conn = restore(conn, &dir, &backup);
            let slots = slot_rows(&conn);
            let result = confirm_plu_export_saved(
                &mut conn,
                PluExportConfirmRequest {
                    product_codes: saved.target_product_codes.clone(),
                    prepared_rows: saved.prepared_rows.clone(),
                },
            );

            if missing_product {
                assert!(matches!(result, Err(BizError::NotFound(_))), "{result:?}");
            } else {
                assert!(
                    matches!(result, Err(BizError::ValidationFailed(_))),
                    "{result:?}"
                );
            }
            assert!(plu_dirty(&conn, "ROW-KEEP"), "{missing_product}");
            assert_eq!(slot_rows(&conn), slots, "{missing_product}");
            assert_eq!(slot(&conn, 217).status, PluSlotStatus::Reserved);
        }
    }

    #[test]
    fn test_restore_then_diff_req907_rewrites_product_confirmed_after_backup() {
        // REQ-907 / 33 §16.4 手順 2・§16.6.1（D-176 (3)、DR-6）: backup の後に値段を直してレジへ入れて確認した商品が、
        // restore の後に前の値段で反映済みのまま残らず、次の差分が復元した DB の値で同じ枠へ書き直す
        let (dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "DIFF-A", "A", 1, false, true);
        assert!(matches!(
            read_sd(&mut conn, "0042", &[]),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        let at_backup = prepare(&mut conn, ExportMode::Diff);
        confirm(&mut conn, &at_backup);
        assert!(dirty_codes(&conn).is_empty());
        let backup = backup_of(&conn, &dir, "backups");
        conn.execute(
            "UPDATE products SET selling_price = 800, plu_dirty = 1 WHERE product_code = 'DIFF-A'",
            [],
        )
        .unwrap();
        let after_backup = prepare(&mut conn, ExportMode::Diff);
        confirm(&mut conn, &after_backup);
        assert!(dirty_codes(&conn).is_empty());
        assert_ne!(
            after_backup.prepared_rows[0].content_hash,
            at_backup.prepared_rows[0].content_hash
        );

        // SD を読まずに差分を書き出す
        let mut conn = restore(conn, &dir, &backup);
        assert_eq!(dirty_codes(&conn), vec!["DIFF-A"]);
        let diff = prepare(&mut conn, ExportMode::Diff);
        // backup の時点の売価の行（照合の値が同じ）で、restore の前と同じ memory No.
        assert_eq!(memory_numbers(&diff), memory_numbers(&after_backup));
        assert_eq!(
            diff.prepared_rows[0].content_hash,
            at_backup.prepared_rows[0].content_hash
        );
    }

    #[test]
    fn test_import_plu_register_snapshot_req907_min_memory_no_and_stale_free_code() {
        // REQ-907 / 33 §16.3: 同じ JAN の複数の観測は、Z004 の行の並びによらず最小の memory No. を採用する。
        // 空の観測の free の枠にコードが残っていれば NULL に戻す
        let (_dir, mut conn) = setup_test_db();
        let jan = valid_jan_from_seed(231);
        seed_product_for_plu_with_jan(&conn, "ORDER-A", Some(&jan), "A", 1, false, false);
        put_slot(&conn, 300, Some("STALE"), PluSlotStatus::Free);
        let mut bytes = snapshot_bytes("0001", &[(217, jan.clone()), (218, jan.clone())]);
        // 217 と 218 の行を入れ替える（同じコードなので、番号の末尾の 1 桁の入替えで足りる）
        let line_start = |needle: &[u8]| {
            bytes
                .windows(needle.len())
                .position(|window| window == needle)
                .unwrap()
        };
        let (first, second) = (line_start(b"\r\n217,") + 4, line_start(b"\r\n218,") + 4);
        bytes.swap(first, second);

        import_plu_register_snapshot(&mut conn, &bytes, 1, false).unwrap();

        assert_eq!(slot(&conn, 217).status, PluSlotStatus::Active);
        assert_eq!(slot(&conn, 218).status, PluSlotStatus::External);
        assert_eq!(
            (slot(&conn, 300).status, slot(&conn, 300).scanning_code),
            (PluSlotStatus::Free, None)
        );
    }

    #[test]
    fn test_prepare_plu_export_req907_uses_min_free_and_sticky_allocation() {
        // REQ-907 / PLU-25: 最小の空きを取り、confirm の前の書き出し直し（Diff の後の Full）は同じ memory No.
        let (_dir, mut conn) = setup_test_db();
        let jan_a = valid_jan_from_seed(101);
        let jan_b = valid_jan_from_seed(102);
        seed_product_for_plu_with_jan(&conn, "ALLOC-A", Some(&jan_a), "A", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "ALLOC-B", Some(&jan_b), "B", 1, false, true);
        conn.execute(
            "UPDATE plu_slots SET status='external', scanning_code='EXT-' || memory_no",
            [],
        )
        .unwrap();
        for memory_no in [217, 300, 401, 5_000] {
            put_slot(&conn, memory_no, None, PluSlotStatus::Free);
        }

        let first = prepare(&mut conn, ExportMode::Diff);
        assert_eq!(memory_numbers(&first), vec![217, 300]);
        let second = prepare(&mut conn, ExportMode::Full);
        assert_eq!(memory_numbers(&second), vec![217, 300]);
        assert_eq!(second.prepared_rows, first.prepared_rows);
        let reserved: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM plu_slots WHERE status='reserved'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(reserved, 2);
    }

    #[test]
    fn test_prepare_plu_export_req907_adopts_min_external_before_free() {
        // REQ-907 / 33 §16.4 手順 5: 同じコードの external があれば、最小の番号を採用して新しく予約しない
        let (_dir, mut conn) = setup_test_db();
        let jan = valid_jan_from_seed(111);
        seed_product_for_plu_with_jan(&conn, "ADOPT", Some(&jan), "adopt", 1, false, true);
        put_slot(&conn, 300, Some(&jan), PluSlotStatus::External);
        put_slot(&conn, 218, Some(&jan), PluSlotStatus::External);
        let free_before: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM plu_slots WHERE status='free'",
                [],
                |row| row.get(0),
            )
            .unwrap();

        let result = prepare(&mut conn, ExportMode::Diff);

        assert_eq!(memory_numbers(&result), vec![218]);
        assert_eq!(slot(&conn, 218).status, PluSlotStatus::Active);
        assert!(slot(&conn, 218).activated_at.is_some());
        assert_eq!(slot(&conn, 300).status, PluSlotStatus::External);
        let free_after: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM plu_slots WHERE status='free'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(free_after, free_before);
    }

    #[test]
    fn test_prepare_plu_export_req907_reallocates_after_reservation_dropped() {
        // REQ-907 / B-F2: register 側で失われた予約 memory は external のまま再利用しない。
        let (_dir, mut conn) = setup_test_db();
        let jan = valid_jan_from_seed(116);
        seed_product_for_plu_with_jan(
            &conn,
            "RESERVATION-DROPPED",
            Some(&jan),
            "reservation dropped",
            1,
            false,
            true,
        );
        put_slot(&conn, 300, Some(&jan), PluSlotStatus::Reserved);
        import_plu_register_snapshot(
            &mut conn,
            &snapshot_bytes("0001", &[(300, "DIFFERENT-SYNTH".to_string())]),
            1,
            false,
        )
        .unwrap();
        assert_eq!(slot(&conn, 300).status, PluSlotStatus::External);

        let prepared = prepare(&mut conn, ExportMode::Diff);

        assert_eq!(
            memory_numbers(&prepared),
            vec![217],
            "再予約は最小の free slot を使う"
        );
        let replacement = slot(&conn, 217);
        assert_eq!(replacement.status, PluSlotStatus::Reserved);
        assert_eq!(replacement.scanning_code.as_deref(), Some(jan.as_str()));
        assert_eq!(slot(&conn, 300).status, PluSlotStatus::External);
    }

    #[test]
    fn test_confirm_plu_export_req907_activates_reserved_slot_and_is_idempotent() {
        // REQ-907 / 33 §16.5: reserved → active。同じ結果への再 confirm は成功し、別の枠は拒む
        let (_dir, mut conn) = setup_test_db();
        let jan = valid_jan_from_seed(121);
        seed_product_for_plu_with_jan(&conn, "CONFIRM-A", Some(&jan), "confirm", 1, false, true);
        put_slot(&conn, 217, Some(&jan), PluSlotStatus::Reserved);
        let row = |memory_no| PluPreparedRow {
            memory_no,
            target_product_codes: vec!["CONFIRM-A".to_string()],
            content_hash: current_hash(&conn, memory_no, "CONFIRM-A"),
        };
        let req = PluExportConfirmRequest {
            product_codes: vec!["CONFIRM-A".to_string()],
            prepared_rows: vec![row(217)],
        };
        let other_slot = PluExportConfirmRequest {
            product_codes: vec!["CONFIRM-A".to_string()],
            prepared_rows: vec![row(219)],
        };

        let result = confirm_plu_export_saved(&mut conn, req.clone()).unwrap();

        assert_eq!(result.updated_count, 1);
        assert!(result.remaining_products.is_empty());
        assert_eq!(slot(&conn, 217).status, PluSlotStatus::Active);
        assert!(!plu_dirty(&conn, "CONFIRM-A"));
        confirm_plu_export_saved(&mut conn, req).unwrap();
        assert!(matches!(
            confirm_plu_export_saved(&mut conn, other_slot),
            Err(BizError::ValidationFailed(_))
        ));
    }

    #[test]
    fn test_prepare_plu_export_req907_no_free_slot_excludes_only_affected_groups() {
        // REQ-907: A-P4 non-empty output paired with NoFreeSlot exclusions.
        let (_dir, mut conn) = setup_test_db();
        let active_jan = valid_jan_from_seed(131);
        seed_product_for_plu_with_jan(
            &conn,
            "HAS-SLOT",
            Some(&active_jan),
            "active",
            1,
            false,
            true,
        );
        seed_product_for_plu(&conn, "NO-SLOT-A", "A", 1, false, true);
        seed_product_for_plu(&conn, "NO-SLOT-B", "B", 1, false, true);
        conn.execute(
            "UPDATE plu_slots SET status='external', scanning_code='EXT-' || memory_no",
            [],
        )
        .unwrap();
        put_slot(&conn, 217, Some(&active_jan), PluSlotStatus::Active);

        let result = prepare(&mut conn, ExportMode::Full);
        assert_eq!(memory_numbers(&result), vec![217]);
        let no_free: Vec<_> = result
            .excluded
            .iter()
            .filter(|item| item.reason == PluExcludedReason::NoFreeSlot)
            .collect();
        assert_eq!(no_free.len(), 2);
    }

    #[test]
    fn test_prepare_plu_export_req907_never_emits_rows_for_untargeted_slots() {
        // REQ-907 / 33 §16.4 手順 6・D-117 (1): 対象の商品を持たない JAN の枠・external・free の行も、clear 行も出さない
        let (_dir, mut conn) = setup_test_db();
        let jan = |seed| valid_jan_from_seed(seed);
        let (dirty_jan, clean_jan, off_jan, discontinued_jan, orphan_jan) =
            (jan(141), jan(142), jan(145), jan(146), jan(147));
        seed_product_for_plu_with_jan(&conn, "ROW-DIRTY", Some(&dirty_jan), "d", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "ROW-CLEAN", Some(&clean_jan), "c", 1, false, false);
        seed_product_for_plu_with_jan(&conn, "ROW-OFF", Some(&off_jan), "o", 1, false, true);
        set_plu_state(&conn, "ROW-OFF", false, true);
        seed_product_for_plu_with_jan(
            &conn,
            "ROW-DISC",
            Some(&discontinued_jan),
            "x",
            1,
            true,
            true,
        );
        put_slot(&conn, 300, Some(&dirty_jan), PluSlotStatus::Reserved);
        put_slot(&conn, 217, Some(&clean_jan), PluSlotStatus::Active);
        put_slot(&conn, 401, Some(&off_jan), PluSlotStatus::Active);
        put_slot(&conn, 402, Some("EXTERNAL"), PluSlotStatus::External);
        put_slot(&conn, 403, Some(&discontinued_jan), PluSlotStatus::Active);
        put_slot(&conn, 404, Some(&orphan_jan), PluSlotStatus::Reserved);
        let slots_before = crate::db::test_support::dump(&conn, "SELECT * FROM plu_slots");

        let full = prepare(&mut conn, ExportMode::Full);
        let diff = prepare(&mut conn, ExportMode::Diff);

        assert_eq!(memory_numbers(&full), vec![217, 300]);
        assert_eq!(memory_numbers(&diff), vec![300]);
        for (result, expected_lines) in [(&full, 3), (&diff, 2)] {
            let (text, _, _) = encoding_rs::SHIFT_JIS.decode(&result.plu_output.bytes);
            assert_eq!(text.lines().count(), expected_lines);
            assert!(!text.contains("00000000000000"), "clear 行が無い");
            for code in [&off_jan, &discontinued_jan, &orphan_jan] {
                assert!(!text.contains(code.as_str()));
            }
        }
        assert_eq!(
            crate::db::test_support::dump(&conn, "SELECT * FROM plu_slots"),
            slots_before
        );
    }

    #[test]
    fn test_prepare_plu_export_req907_keeps_invalid_jan_slot_without_output() {
        // REQ-907: A-E6 invalid JAN is excluded without output for its slot.
        let (_dir, mut conn) = setup_test_db();
        let invalid_jan = "4901234567890";
        let valid_jan = valid_jan_from_seed(143);
        seed_product_for_plu_with_jan(
            &conn,
            "INVALID-SLOT",
            Some(invalid_jan),
            "invalid",
            1,
            false,
            true,
        );
        seed_product_for_plu_with_jan(
            &conn,
            "VALID-SLOT",
            Some(&valid_jan),
            "valid",
            1,
            false,
            true,
        );
        put_slot(&conn, 217, Some(invalid_jan), PluSlotStatus::Active);
        put_slot(&conn, 218, Some(&valid_jan), PluSlotStatus::Active);

        for mode in [ExportMode::Full, ExportMode::Diff] {
            let result = prepare(&mut conn, mode);
            assert_eq!(memory_numbers(&result), vec![218]);
            assert!(result.excluded.iter().any(|item| {
                item.product_code == "INVALID-SLOT"
                    && item.reason == PluExcludedReason::InvalidCheckDigit
            }));
            let slot = slot(&conn, 217);
            assert_eq!(slot.status, PluSlotStatus::Active);
            assert_eq!(slot.scanning_code.as_deref(), Some(invalid_jan));
        }
    }

    fn import_row(product_code: &str, jan: &str) -> crate::biz::product_service::ImportRow {
        crate::biz::product_service::ImportRow {
            instore_code: None,
            line_no: 2,
            product_code: product_code.to_string(),
            name: "new".to_string(),
            department_id: 1,
            selling_price: 500,
            cost_price_centi: 300,
            tax_rate: "10".to_string(),
            stock_unit: Some("pcs".to_string()),
            initial_stock: None,
            jan_code: Some(jan.to_string()),
            maker_code: None,
            supplier_id: None,
            pos_stock_sync: Some(true),
            plu_target: None,
            warnings: Vec::new(),
        }
    }

    #[test]
    fn test_product_service_req907_keeps_slot_on_untarget_discontinue_and_jan_change() {
        // REQ-907 / BIZ-04-D6（33 §16.6、D-117 (1)）: 対象外化・廃番化・JAN の変更で枠の状態を変えない
        use crate::biz::product_service::{self, ProductUpdateRequest};
        let (_dir, mut conn) = setup_test_db();
        let jan = |seed| valid_jan_from_seed(seed);
        let (off_active, off_reserved, discontinued, old_jan, new_jan) =
            (jan(151), jan(152), jan(161), jan(171), jan(172));
        for (code, jan_code) in [
            ("OFF-ACTIVE", &off_active),
            ("OFF-RESERVED", &off_reserved),
            ("DISC-SLOT", &discontinued),
            ("JAN-CHANGE", &old_jan),
        ] {
            seed_product_for_plu_with_jan(&conn, code, Some(jan_code), code, 1, false, false);
        }
        put_slot(&conn, 217, Some(&off_active), PluSlotStatus::Active);
        put_slot(&conn, 218, Some(&off_reserved), PluSlotStatus::Reserved);
        put_slot(&conn, 219, Some(&discontinued), PluSlotStatus::Active);
        put_slot(&conn, 220, Some(&old_jan), PluSlotStatus::Active);
        let slots_before = crate::db::test_support::dump(&conn, "SELECT * FROM plu_slots");

        for code in ["OFF-ACTIVE", "OFF-RESERVED"] {
            product_service::update_product(
                &mut conn,
                code,
                &ProductUpdateRequest {
                    plu_target: Some(false),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        assert!(product_service::toggle_discontinue(&mut conn, "DISC-SLOT").unwrap());
        assert!(!product_service::toggle_discontinue(&mut conn, "DISC-SLOT").unwrap());
        product_service::commit_import(
            &mut conn,
            vec![import_row("JAN-CHANGE", &new_jan)],
            vec!["JAN-CHANGE".to_string()],
            "",
        )
        .unwrap();

        assert_eq!(
            crate::db::test_support::dump(&conn, "SELECT * FROM plu_slots"),
            slots_before
        );
        // 廃番解除は plu_target を戻さない。JAN の変更（商品 CSV の上書き）は未反映にする
        let product = |code| {
            product_repo::find_by_product_code(&conn, code)
                .unwrap()
                .unwrap()
                .product
        };
        assert!(!product("DISC-SLOT").plu_target);
        assert!(product("JAN-CHANGE").plu_target && product("JAN-CHANGE").plu_dirty);

        // 新しい JAN は次の prepare で別の枠を取り、前の JAN の枠は書き出さない
        let prepared = prepare(&mut conn, ExportMode::Diff);
        assert_eq!(memory_numbers(&prepared), vec![221]);
        assert_eq!(
            slot(&conn, 221).scanning_code.as_deref(),
            Some(new_jan.as_str())
        );
        assert_eq!(slot(&conn, 220).status, PluSlotStatus::Active);
    }

    #[test]
    fn test_prepare_plu_export_req907_retarget_reuses_same_memory_no() {
        // REQ-907 / 33 §16.4 手順 4: 対象外にした後に対象へ戻した商品は、前と同じ枠を使う
        use crate::biz::product_service::{self, ProductUpdateRequest};
        let (_dir, mut conn) = setup_test_db();
        let jan = valid_jan_from_seed(181);
        seed_product_for_plu_with_jan(&conn, "RETARGET", Some(&jan), "r", 1, false, false);
        put_slot(&conn, 300, Some(&jan), PluSlotStatus::Active);
        for plu_target in [false, true] {
            product_service::update_product(
                &mut conn,
                "RETARGET",
                &ProductUpdateRequest {
                    plu_target: Some(plu_target),
                    ..Default::default()
                },
            )
            .unwrap();
        }

        for mode in [ExportMode::Diff, ExportMode::Full] {
            assert_eq!(memory_numbers(&prepare(&mut conn, mode)), vec![300]);
        }
        assert_eq!(slot(&conn, 217).status, PluSlotStatus::Free);
    }

    #[test]
    fn test_prepare_plu_export_req907_shared_jan_partial_change_excluded_in_diff_and_full() {
        // REQ-907 / 33 §16.4 手順 2・3: 群はその JAN の対象の商品の全員で作る。
        // 共有 JAN の片方だけ税率を変えると、Diff も Full も group_price_mismatch で除外する
        use crate::biz::product_service::{self, ProductUpdateRequest};
        use crate::db::product_repo::ProductTaxRate;
        let (_dir, mut conn) = setup_test_db();
        let shared = valid_jan_from_seed(191);
        let other = valid_jan_from_seed(192);
        seed_product_for_plu_with_jan(&conn, "SHARED-A", Some(&shared), "A", 1, false, false);
        seed_product_for_plu_with_jan(&conn, "SHARED-B", Some(&shared), "B", 1, false, false);
        seed_product_for_plu_with_jan(&conn, "OTHER", Some(&other), "O", 1, false, true);
        put_slot(&conn, 300, Some(&shared), PluSlotStatus::Active);
        product_service::update_product(
            &mut conn,
            "SHARED-B",
            &ProductUpdateRequest {
                tax_rate: Some(ProductTaxRate::Rate8),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(plu_dirty(&conn, "SHARED-B") && !plu_dirty(&conn, "SHARED-A"));

        for mode in [ExportMode::Diff, ExportMode::Full] {
            let result = prepare(&mut conn, mode);
            assert_eq!(memory_numbers(&result), vec![217], "{mode:?}");
            assert_eq!(result.target_product_codes, vec!["OTHER".to_string()]);
            let mismatched: Vec<&str> = result
                .excluded
                .iter()
                .filter(|item| item.reason == PluExcludedReason::GroupPriceMismatch)
                .map(|item| item.product_code.as_str())
                .collect();
            assert_eq!(mismatched, vec!["SHARED-A", "SHARED-B"], "{mode:?}");
        }
        assert_eq!(slot(&conn, 300).status, PluSlotStatus::Active);
    }

    #[test]
    fn test_confirm_plu_export_saved_req907_clears_only_rows_with_unchanged_content() {
        // REQ-907 / 33 §16.5（D-160 (5)）: 保存の後に出力の行が変わった商品は未反映のまま残す。
        // 合否は IO-04 が書く行の byte 列だけで決める（CP932 の 16 バイトで落ちる末尾だけの変更は同じ行）
        use crate::biz::product_service::{self, ProductUpdateRequest};
        use sha2::{Digest, Sha256};
        let (_dir, mut conn) = setup_test_db();
        let jan = |seed| valid_jan_from_seed(seed);
        let (head_jan, tail_jan, same_jan) = (jan(201), jan(202), jan(203));
        seed_product_for_plu_with_jan(&conn, "ROW-HEAD", Some(&head_jan), "A-HEAD", 1, false, true);
        seed_product_for_plu_with_jan(
            &conn,
            "ROW-TAIL",
            Some(&tail_jan),
            "ABCDEFGHIJKLMNOPQRS",
            1,
            false,
            true,
        );
        seed_product_for_plu_with_jan(&conn, "ROW-SAME", Some(&same_jan), "SAME", 1, false, true);

        let prepared = prepare(&mut conn, ExportMode::Diff);
        assert_eq!(memory_numbers(&prepared), vec![217, 218, 219]);
        // 照合の値の独立の期待値: file の 1 行（11 列、CRLF なし）の CP932 の byte 列の SHA-256
        let line = format!(
            "000219\t{same_jan}\tSAME            \t500\t税1(内税)\tいいえ\tいいえ\tいいえ\tいいえ\t無し\tその他小物"
        );
        let (line_bytes, _, _) = encoding_rs::SHIFT_JIS.encode(&line);
        assert_eq!(
            prepared.prepared_rows[2].content_hash,
            format!("{:x}", Sha256::digest(&line_bytes))
        );

        // 保存の後: 名称の先頭の 1 文字を変える／切り詰めで落ちる末尾（17 バイト目より後）だけを変える
        for (code, name) in [("ROW-HEAD", "B-HEAD"), ("ROW-TAIL", "ABCDEFGHIJKLMNOPQRX")] {
            product_service::update_product(
                &mut conn,
                code,
                &ProductUpdateRequest {
                    name: Some(name.to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
        }

        let result = confirm_plu_export_saved(
            &mut conn,
            PluExportConfirmRequest {
                product_codes: prepared.target_product_codes,
                prepared_rows: prepared.prepared_rows,
            },
        )
        .unwrap();

        assert_eq!(
            result.remaining_products,
            vec![PluRemainingProduct {
                product_code: "ROW-HEAD".to_string(),
                name: "B-HEAD".to_string(),
                // TD-951: 代表は同じで、行の中身が変わった
                reason: PluRemainingReason::ContentChanged,
            }]
        );
        assert_eq!(result.updated_count, 2);
        assert!(plu_dirty(&conn, "ROW-HEAD"));
        assert!(!plu_dirty(&conn, "ROW-TAIL") && !plu_dirty(&conn, "ROW-SAME"));
        assert_eq!(slot(&conn, 217).status, PluSlotStatus::Reserved);
        assert_eq!(slot(&conn, 218).status, PluSlotStatus::Active);
        assert_eq!(slot(&conn, 219).status, PluSlotStatus::Active);
    }

    fn confirm(conn: &mut DbConnection, saved: &PluExportPreparedResult) -> PluExportConfirmResult {
        confirm_plu_export_saved(
            conn,
            PluExportConfirmRequest {
                product_codes: saved.target_product_codes.clone(),
                prepared_rows: saved.prepared_rows.clone(),
            },
        )
        .unwrap()
    }

    fn dirty_codes(conn: &DbConnection) -> Vec<String> {
        list_plu_dirty(conn)
            .unwrap()
            .into_iter()
            .map(|product| product.product_code)
            .collect()
    }

    #[test]
    fn test_confirm_plu_export_saved_req907_unencodable_current_product_stays_as_mismatch() {
        // REQ-907 / 33 §16.5: 保存の後に PLU の文字コードで表せない名称になった商品は、その行だけ不一致として残す。
        // confirm の全体を error にしない（ほかの行は外す）
        use crate::biz::product_service::{self, ProductUpdateRequest};
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "ENC-A", "PlainA", 1, false, true);
        seed_product_for_plu(&conn, "ENC-B", "PlainB", 1, false, true);
        let saved = prepare(&mut conn, ExportMode::Diff);
        product_service::update_product(
            &mut conn,
            "ENC-B",
            &ProductUpdateRequest {
                name: Some("毛糸🧶".to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        let result = confirm(&mut conn, &saved);

        assert_eq!(result.updated_count, 1);
        assert_eq!(
            result.remaining_products,
            vec![PluRemainingProduct {
                product_code: "ENC-B".to_string(),
                name: "毛糸🧶".to_string(),
                reason: PluRemainingReason::ContentChanged,
            }]
        );
        assert_eq!(dirty_codes(&conn), vec!["ENC-B"]);
        // prepare の文字コードの検査は保つ
        assert!(matches!(
            prepare_plu_export(
                &mut conn,
                PluExportPrepareRequest {
                    mode: ExportMode::Diff
                }
            ),
            Err(BizError::ExportError(_))
        ));
    }

    #[test]
    fn test_list_plu_dirty_req907_excludes_discontinued_products() {
        // REQ-907 / 33 §16.6.1: 未反映の一覧は書出しの対象（未廃番）と同じ範囲。
        // 廃番の商品で「レジにバーコード登録する」を入れ直しても、差分の対象に数えない
        use crate::biz::product_service::{self, ProductUpdateRequest};
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "DISC-A", "A", 1, false, true);
        product_service::toggle_discontinue(&mut conn, "DISC-A").unwrap();
        product_service::update_product(
            &mut conn,
            "DISC-A",
            &ProductUpdateRequest {
                plu_target: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        let product = product_repo::find_by_product_code(&conn, "DISC-A")
            .unwrap()
            .unwrap()
            .product;
        assert!(product.is_discontinued && product.plu_target && product.plu_dirty);

        assert_eq!(dirty_codes(&conn), Vec::<String>::new());
    }

    #[test]
    fn test_confirm_plu_export_saved_req907_counts_only_products_that_were_dirty() {
        // REQ-907 / 33 §16.5: 件数と操作ログは、確認の前に未反映だった商品だけを数える
        let (_dir, mut conn) = setup_test_db();
        let shared = valid_jan_from_seed(211);
        seed_product_for_plu(&conn, "COUNT-CLEAN", "clean", 1, false, false);
        seed_product_for_plu_with_jan(&conn, "COUNT-S1", Some(&shared), "S", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "COUNT-S2", Some(&shared), "S", 1, false, false);
        let saved = prepare(&mut conn, ExportMode::Full);
        assert_eq!(saved.target_product_codes.len(), 3);

        let result = confirm(&mut conn, &saved);

        assert_eq!(result.updated_count, 1);
        assert!(result.remaining_products.is_empty());
        let detail: String = conn
            .query_row(
                "SELECT detail_json FROM operation_logs WHERE operation_type = 'plu_export'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let detail: serde_json::Value = serde_json::from_str(&detail).unwrap();
        assert_eq!(
            (&detail["count"], &detail["product_count"]),
            (&serde_json::json!(1), &serde_json::json!(1))
        );
        // 何も外さない確認（全員が反映済み）は成功し、件数は 0
        assert_eq!(confirm(&mut conn, &saved).updated_count, 0);
    }

    #[test]
    fn test_confirm_plu_export_saved_req907_marks_new_representative_dirty_after_discontinue() {
        // REQ-907 / 33 §16.5（owner の決定 TD-947）: 共有 JAN の代表を廃番にした後の確認は、
        // 今も対象の商品を未反映にして返す。結果と未反映の一覧が同じで、次の差分で書き出せる
        use crate::biz::product_service;
        let (_dir, mut conn) = setup_test_db();
        let shared = valid_jan_from_seed(221);
        seed_product_for_plu_with_jan(&conn, "REP-A", Some(&shared), "NameA", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "REP-B", Some(&shared), "NameB", 1, false, true);
        let saved = prepare(&mut conn, ExportMode::Full);
        assert_eq!(confirm(&mut conn, &saved).updated_count, 2);
        assert_eq!(dirty_codes(&conn), Vec::<String>::new());

        product_service::toggle_discontinue(&mut conn, "REP-A").unwrap();
        let result = confirm(&mut conn, &saved);

        assert_eq!(result.updated_count, 0);
        assert_eq!(
            result.remaining_products,
            vec![PluRemainingProduct {
                product_code: "REP-B".to_string(),
                name: "NameB".to_string(),
                // TD-951: 代表（REP-A）が廃番で抜け、REP-B が代表に代わった
                reason: PluRemainingReason::RepresentativeChanged,
            }]
        );
        assert_eq!(dirty_codes(&conn), vec!["REP-B"]);
        let diff = prepare(&mut conn, ExportMode::Diff);
        assert_eq!(memory_numbers(&diff), memory_numbers(&saved));
        assert_eq!(diff.target_product_codes, vec!["REP-B".to_string()]);
    }

    #[test]
    fn test_confirm_plu_export_saved_req907_marks_reflected_group_member_dirty_when_row_changed() {
        // REQ-907 / 33 §16.5（owner の決定 TD-947）: 一致しない行は、反映済みだった商品も未反映にして返す。
        // 代表の廃番は toggle_discontinue が先に残る代表を未反映にするので、代表の名称の変更で確かめる
        use crate::biz::product_service::{self, ProductUpdateRequest};
        let (_dir, mut conn) = setup_test_db();
        let shared = valid_jan_from_seed(251);
        seed_product_for_plu_with_jan(&conn, "GRP-A", Some(&shared), "NameA", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "GRP-B", Some(&shared), "NameB", 1, false, true);
        let saved = prepare(&mut conn, ExportMode::Full);
        assert_eq!(confirm(&mut conn, &saved).updated_count, 2);
        product_service::update_product(
            &mut conn,
            "GRP-A",
            &ProductUpdateRequest {
                name: Some("Renamed".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(dirty_codes(&conn), vec!["GRP-A"]);

        let result = confirm(&mut conn, &saved);

        let remaining: Vec<_> = result
            .remaining_products
            .iter()
            .map(|product| (product.product_code.as_str(), product.reason))
            .collect();
        assert_eq!(
            remaining,
            vec![
                ("GRP-A", PluRemainingReason::ContentChanged),
                ("GRP-B", PluRemainingReason::ContentChanged),
            ]
        );
        assert_eq!(dirty_codes(&conn), vec!["GRP-A", "GRP-B"]);
    }

    #[test]
    fn test_toggle_discontinue_req907_marks_new_representative_dirty_when_row_changes() {
        // REQ-907 / 30 §4.5・33 §16.6: 確認を終えた後に共有 JAN の代表を廃番にすると出力の行が変わるので、
        // 残る代表を未反映にする（保存済みの書出しが無くても、未反映の一覧と次の差分に出る）
        use crate::biz::product_service;
        let (_dir, mut conn) = setup_test_db();
        let (changed, same) = (valid_jan_from_seed(231), valid_jan_from_seed(232));
        seed_product_for_plu_with_jan(&conn, "TGL-A", Some(&changed), "NameA", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "TGL-B", Some(&changed), "NameB", 1, false, true);
        // 代表が代わっても 11 列が同じ群は、レジの登録がもう正しいので未反映にしない
        seed_product_for_plu_with_jan(&conn, "TGL-S1", Some(&same), "Same", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "TGL-S2", Some(&same), "Same", 1, false, true);
        let saved = prepare(&mut conn, ExportMode::Full);
        assert_eq!(confirm(&mut conn, &saved).updated_count, 4);
        assert_eq!(dirty_codes(&conn), Vec::<String>::new());

        product_service::toggle_discontinue(&mut conn, "TGL-A").unwrap();
        product_service::toggle_discontinue(&mut conn, "TGL-S1").unwrap();

        assert_eq!(dirty_codes(&conn), vec!["TGL-B"]);
        let diff = prepare(&mut conn, ExportMode::Diff);
        assert_eq!(diff.target_product_codes, vec!["TGL-B".to_string()]);
        assert_eq!(memory_numbers(&diff), vec![217]);
    }

    #[test]
    fn test_toggle_discontinue_req907_marks_unencodable_new_representative_dirty() {
        // REQ-907 / 30 §4.4 手順 5a: 交代した代表の行を作れない（名称を PLU の文字コードで表せない）ときも、
        // その代表を未反映にする。黙って残さず、次の差分で文字コードの検査が名指す
        use crate::biz::product_service;
        let (_dir, mut conn) = setup_test_db();
        let shared = valid_jan_from_seed(281);
        seed_product_for_plu_with_jan(&conn, "EMO-A", Some(&shared), "NameA", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "EMO-B", Some(&shared), "毛糸🧶", 1, false, true);
        let saved = prepare(&mut conn, ExportMode::Full);
        assert_eq!(confirm(&mut conn, &saved).updated_count, 2);
        assert_eq!(dirty_codes(&conn), Vec::<String>::new());

        product_service::toggle_discontinue(&mut conn, "EMO-A").unwrap();

        assert_eq!(dirty_codes(&conn), vec!["EMO-B"]);
        let diff = prepare_plu_export(
            &mut conn,
            PluExportPrepareRequest {
                mode: ExportMode::Diff,
            },
        );
        match diff {
            Err(BizError::ExportError(message)) => assert!(message.contains("EMO-B"), "{message}"),
            other => panic!("ExportError が期待されるが {:?} が返った", other),
        }
    }

    #[test]
    fn test_update_product_req907_untarget_marks_new_representative_dirty_when_row_changes() {
        // REQ-907 / 30 §4.4 手順 5a・33 §16.6: 確認を終えた後に共有 JAN の代表を対象外にしても、
        // 出力の行が変わるので、残る代表を未反映にする
        use crate::biz::product_service::{self, ProductUpdateRequest};
        let (_dir, mut conn) = setup_test_db();
        let (changed, same) = (valid_jan_from_seed(261), valid_jan_from_seed(262));
        seed_product_for_plu_with_jan(&conn, "OFF-A", Some(&changed), "NameA", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "OFF-B", Some(&changed), "NameB", 1, false, true);
        // 代表が代わっても 11 列が同じ群は未反映にしない
        seed_product_for_plu_with_jan(&conn, "OFF-S1", Some(&same), "Same", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "OFF-S2", Some(&same), "Same", 1, false, true);
        let saved = prepare(&mut conn, ExportMode::Full);
        assert_eq!(confirm(&mut conn, &saved).updated_count, 4);

        for code in ["OFF-A", "OFF-S1"] {
            product_service::update_product(
                &mut conn,
                code,
                &ProductUpdateRequest {
                    plu_target: Some(false),
                    ..Default::default()
                },
            )
            .unwrap();
        }

        assert_eq!(dirty_codes(&conn), vec!["OFF-B"]);
        let diff = prepare(&mut conn, ExportMode::Diff);
        assert_eq!(diff.target_product_codes, vec!["OFF-B".to_string()]);
        assert_eq!(memory_numbers(&diff), vec![217]);
    }

    #[test]
    fn test_commit_import_req907_overwrite_marks_new_representative_dirty_when_member_leaves() {
        // REQ-907 / 30 §4.9 手順 6 d・33 §16.6: 商品 CSV の上書きで共有 JAN の代表が群から抜ける
        // （JAN の変更・PLU対象 0）と出力の行が変わるので、残る代表を未反映にする
        use crate::biz::product_service;
        let (_dir, mut conn) = setup_test_db();
        let (jan_group, off_group, new_jan) = (
            valid_jan_from_seed(271),
            valid_jan_from_seed(272),
            valid_jan_from_seed(273),
        );
        seed_product_for_plu_with_jan(&conn, "CSV-A", Some(&jan_group), "NameA", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "CSV-B", Some(&jan_group), "NameB", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "CSV-C", Some(&off_group), "NameC", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "CSV-D", Some(&off_group), "NameD", 1, false, true);
        // 共有 JAN の群は在庫連動にできない（30）ので、連動なしの商品にして、行も連動を変えない
        conn.execute("UPDATE products SET pos_stock_sync=0", [])
            .unwrap();
        let saved = prepare(&mut conn, ExportMode::Full);
        assert_eq!(confirm(&mut conn, &saved).updated_count, 4);

        let row = |code, jan: &str, plu_target| product_service::ImportRow {
            instore_code: None,
            pos_stock_sync: None,
            plu_target,
            ..import_row(code, jan)
        };
        product_service::commit_import(
            &mut conn,
            vec![
                row("CSV-A", &new_jan, None),
                row("CSV-C", &off_group, Some(false)),
            ],
            vec!["CSV-A".to_string(), "CSV-C".to_string()],
            "",
        )
        .unwrap();

        // CSV-A は JAN の変更で自分も未反映（上書きの今までの規則）。CSV-C は対象外なので一覧に出ない
        assert_eq!(dirty_codes(&conn), vec!["CSV-A", "CSV-B", "CSV-D"]);
    }

    #[test]
    fn test_confirm_plu_export_saved_req907_same_row_after_representative_change_updates_only_current_targets(
    ) {
        // REQ-907 / 33 §16.5: 代表が代わっても出力の行（11 列）が同じなら確認を受ける（レジの登録はもう正しい）。
        // 更新して数えるのは、保存時の商品のうち今も対象の商品だけ（廃番にした前の代表を「外した」と数えない）
        use crate::biz::product_service;
        let (_dir, mut conn) = setup_test_db();
        let shared = valid_jan_from_seed(241);
        seed_product_for_plu_with_jan(&conn, "SAME-A", Some(&shared), "Same", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "SAME-B", Some(&shared), "Same", 1, false, true);
        let saved = prepare(&mut conn, ExportMode::Diff);
        product_service::toggle_discontinue(&mut conn, "SAME-A").unwrap();

        let result = confirm(&mut conn, &saved);

        assert_eq!(result.updated_count, 1);
        assert!(result.remaining_products.is_empty());
        assert_eq!(dirty_codes(&conn), Vec::<String>::new());
        assert_eq!(slot(&conn, 217).status, PluSlotStatus::Active);
        let old = product_repo::find_by_product_code(&conn, "SAME-A")
            .unwrap()
            .unwrap()
            .product;
        assert!(old.plu_dirty && old.plu_exported_at.is_none());
        let detail: String = conn
            .query_row(
                "SELECT detail_json FROM operation_logs WHERE operation_type = 'plu_export'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let detail: serde_json::Value = serde_json::from_str(&detail).unwrap();
        assert_eq!(detail["product_count"], serde_json::json!(1));
    }

    #[test]
    fn test_prepare_plu_export_req907_all_excluded_message_ties_jan_guidance_to_reason() {
        // REQ-907 / 33 §16.4: 全件が除外のときの案内は除外の理由に結ぶ。
        // 空き枠の不足だけなら、JAN を直しても書き出せないので、JAN の確認を案内しない
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "NO-SLOT-ONLY", "B", 1, false, true);
        conn.execute(
            "UPDATE plu_slots SET status='external', scanning_code='EXT-' || memory_no",
            [],
        )
        .unwrap();
        let message = |conn: &mut DbConnection| {
            let req = PluExportPrepareRequest {
                mode: ExportMode::Diff,
            };
            match prepare_plu_export(conn, req) {
                Err(BizError::ValidationFailed(message)) => message,
                other => panic!("ValidationFailed が期待されるが {:?} が返った", other),
            }
        };

        let only_no_free = message(&mut conn);
        assert!(only_no_free.contains("NO-SLOT-ONLY（レジの空きスロットがありません）"));
        assert!(!only_no_free.contains("JAN"), "{only_no_free}");

        // JAN の理由の商品が混ざれば、JAN の確認を案内する
        seed_product_for_plu_with_jan(&conn, "JAN-NONE", None, "JANなし", 1, false, true);
        assert!(message(&mut conn).contains("商品マスタで13桁JANを確認してください"));
    }

    #[test]
    fn test_prepare_plu_export_req402_does_not_update_dirty_or_exported_at() {
        // REQ-402 / D-027: PLUファイル生成だけでは未反映を解除しない
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "PLU-P01", "準備対象A", 1, false, true);
        seed_product_for_plu(&conn, "PLU-P02", "準備対象B", 1, false, true);

        let req = PluExportPrepareRequest {
            mode: ExportMode::Diff,
        };
        let result = prepare_plu_export(&mut conn, req).unwrap();

        assert_eq!(result.count, 2);
        assert_eq!(
            result.target_product_codes,
            vec!["PLU-P01".to_string(), "PLU-P02".to_string()]
        );
        assert!(!result.plu_output.bytes.is_empty());

        for code in ["PLU-P01", "PLU-P02"] {
            let product = product_repo::find_by_product_code(&conn, code)
                .unwrap()
                .unwrap();
            assert!(
                product.product.plu_dirty,
                "{code} remains dirty after prepare"
            );
            assert!(
                product.product.plu_exported_at.is_none(),
                "{code} exported_at remains unset after prepare"
            );
        }
    }

    #[test]
    fn test_confirm_plu_export_saved_req402_updates_only_requested_products() {
        // REQ-402 / D-027: 保存後確認した exact product_code set だけ未反映解除する
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "PLU-CF1", "確認対象A", 1, false, true);
        seed_product_for_plu(&conn, "PLU-CF2", "確認対象B", 1, false, true);
        seed_product_for_plu(&conn, "PLU-CF3", "未確認対象", 1, false, true);

        let req = PluExportConfirmRequest {
            product_codes: vec!["PLU-CF1".to_string(), "PLU-CF2".to_string()],
            prepared_rows: prepared_rows_for_codes(
                &conn,
                &["PLU-CF1".to_string(), "PLU-CF2".to_string()],
            ),
        };
        let result = confirm_plu_export_saved(&mut conn, req).unwrap();

        assert_eq!(result.updated_count, 2);
        assert!(result.confirmed_at.contains('T'));

        for code in ["PLU-CF1", "PLU-CF2"] {
            let product = product_repo::find_by_product_code(&conn, code)
                .unwrap()
                .unwrap();
            assert!(!product.product.plu_dirty, "{code} was confirmed");
            assert!(
                product.product.plu_exported_at.is_some(),
                "{code} exported_at was set"
            );
        }

        let untouched = product_repo::find_by_product_code(&conn, "PLU-CF3")
            .unwrap()
            .unwrap();
        assert!(
            untouched.product.plu_dirty,
            "unconfirmed product remains dirty"
        );
        assert!(
            untouched.product.plu_exported_at.is_none(),
            "unconfirmed product exported_at remains unset"
        );
    }

    #[test]
    fn test_confirm_plu_export_saved_req402_accepts_target_codes_exceeding_row_limit() {
        // REQ-402 / REQ-907: confirm は商品件数ではなく prepared row の exact set を検証する。
        let (_dir, mut conn) = setup_test_db();
        let product_codes: Vec<String> = (0..=4_784)
            .map(|idx| format!("PLU-LIMIT-{idx:04}"))
            .collect();
        let shared_jan = valid_jan_from_seed(9_999);

        {
            let tx = conn.transaction().unwrap();
            for code in &product_codes {
                seed_product_for_plu_with_jan(&tx, code, Some(&shared_jan), code, 1, false, true);
            }
            tx.commit().unwrap();
        }

        plu_slot_repo::update_slot(
            &conn,
            PluSlotUpdate {
                memory_no: 217,
                scanning_code: Some(&shared_jan),
                status: PluSlotStatus::Reserved,
                reserved_at: Some("2026-08-18T00:00:00"),
                activated_at: None,
                updated_at: "2026-08-18T00:00:00",
            },
        )
        .unwrap();
        let prepared_rows = vec![PluPreparedRow {
            memory_no: 217,
            target_product_codes: product_codes.clone(),
            content_hash: current_hash(&conn, 217, &product_codes[0]),
        }];
        let result = confirm_plu_export_saved(
            &mut conn,
            PluExportConfirmRequest {
                product_codes: product_codes.clone(),
                prepared_rows,
            },
        )
        .unwrap();

        assert_eq!(result.updated_count, product_codes.len());
        for code in [
            product_codes.first().unwrap(),
            product_codes.last().unwrap(),
        ] {
            let product = product_repo::find_by_product_code(&conn, code)
                .unwrap()
                .unwrap();
            assert!(!product.product.plu_dirty, "{code} was confirmed");
            assert!(
                product.product.plu_exported_at.is_some(),
                "{code} exported_at was set"
            );
        }
    }

    #[test]
    fn test_confirm_plu_export_saved_req402_rejects_invalid_sets_and_rolls_back() {
        // REQ-402 / D-027: 空・重複・欠番は拒否し、途中更新しない
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "PLU-RB1", "ロールバックA", 1, false, true);
        seed_product_for_plu(&conn, "PLU-RB2", "ロールバックB", 1, false, true);

        let empty = confirm_plu_export_saved(
            &mut conn,
            PluExportConfirmRequest {
                product_codes: vec![],
                prepared_rows: vec![],
            },
        );
        assert!(matches!(empty, Err(BizError::ValidationFailed(_))));

        let duplicate_rows = prepared_rows_for_codes(&conn, &["PLU-RB1".to_string()]);
        let duplicate = confirm_plu_export_saved(
            &mut conn,
            PluExportConfirmRequest {
                product_codes: vec!["PLU-RB1".to_string(), "PLU-RB1".to_string()],
                prepared_rows: duplicate_rows,
            },
        );
        assert!(matches!(duplicate, Err(BizError::ValidationFailed(_))));

        // 1 行の中の同じ商品コード（集合の比較では消える重複）
        let mut duplicate_in_row = prepared_rows_for_codes(&conn, &["PLU-RB1".to_string()]);
        duplicate_in_row[0]
            .target_product_codes
            .push("PLU-RB1".to_string());
        let duplicate_in_row = confirm_plu_export_saved(
            &mut conn,
            PluExportConfirmRequest {
                product_codes: vec!["PLU-RB1".to_string()],
                prepared_rows: duplicate_in_row,
            },
        );
        assert!(matches!(
            duplicate_in_row,
            Err(BizError::ValidationFailed(_))
        ));

        let missing_rows =
            prepared_rows_for_codes(&conn, &["PLU-RB1".to_string(), "NO-SUCH-PLU".to_string()]);
        let missing = confirm_plu_export_saved(
            &mut conn,
            PluExportConfirmRequest {
                product_codes: vec!["PLU-RB1".to_string(), "NO-SUCH-PLU".to_string()],
                prepared_rows: missing_rows,
            },
        );
        assert!(matches!(missing, Err(BizError::NotFound(_))));

        for code in ["PLU-RB1", "PLU-RB2"] {
            let product = product_repo::find_by_product_code(&conn, code)
                .unwrap()
                .unwrap();
            assert!(
                product.product.plu_dirty,
                "{code} remains dirty after failed confirm"
            );
            assert!(
                product.product.plu_exported_at.is_none(),
                "{code} exported_at remains unset after failed confirm"
            );
        }
    }

    #[test]
    fn test_prepare_plu_export_req402_full_mode() {
        // REQ-402: PLU書出し
        // BIZ-04: Fullモードで全active商品が書出され、DB状態は更新されないこと
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "PLU-001", "テスト毛糸A", 1, false, true);
        seed_product_for_plu(&conn, "PLU-002", "テスト毛糸B", 1, false, false);
        seed_product_for_plu(&conn, "PLU-DISC", "廃番品", 1, true, true);

        let req = PluExportPrepareRequest {
            mode: ExportMode::Full,
        };
        let result = prepare_plu_export(&mut conn, req).unwrap();

        assert_eq!(result.count, 2, "廃番を除いた2件が書出される");
        assert_eq!(
            result.target_product_codes,
            vec!["PLU-001".to_string(), "PLU-002".to_string()]
        );
        assert!(!result.plu_output.bytes.is_empty());

        let p1 = product_repo::find_by_product_code(&conn, "PLU-001")
            .unwrap()
            .unwrap();
        assert!(p1.product.plu_dirty, "prepareではplu_dirtyを更新しない");
        assert!(p1.product.plu_exported_at.is_none());

        let p2 = product_repo::find_by_product_code(&conn, "PLU-002")
            .unwrap()
            .unwrap();
        assert!(
            !p2.product.plu_dirty,
            "元からplu_dirty=0だった商品はそのまま"
        );
        assert!(p2.product.plu_exported_at.is_none());
    }

    #[test]
    fn test_prepare_plu_export_req402_rate8_uses_tax2_internal() {
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "PLU-TAX8", "税率8商品", 1, false, true);
        conn.execute(
            "UPDATE products SET tax_rate = '8' WHERE product_code = 'PLU-TAX8'",
            [],
        )
        .unwrap();

        let result = prepare_plu_export(
            &mut conn,
            PluExportPrepareRequest {
                mode: ExportMode::Diff,
            },
        )
        .unwrap();
        let (decoded, _, had_errors) = encoding_rs::SHIFT_JIS.decode(&result.plu_output.bytes);
        assert!(!had_errors);
        assert!(decoded.contains("税2(内税)"), "PLU output: {decoded}");
    }

    #[test]
    fn test_prepare_plu_export_req402_diff_mode() {
        // REQ-402: PLU書出し
        // BIZ-04: Diffモードでplu_dirty=1の商品のみ書出されること
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "PLU-D01", "ダーティ商品", 1, false, true);
        seed_product_for_plu(&conn, "PLU-C01", "クリーン商品", 1, false, false);

        let req = PluExportPrepareRequest {
            mode: ExportMode::Diff,
        };
        let result = prepare_plu_export(&mut conn, req).unwrap();

        assert_eq!(result.count, 1, "plu_dirty=1の1件のみ");
        assert_eq!(result.target_product_codes, vec!["PLU-D01".to_string()]);

        let clean = product_repo::find_by_product_code(&conn, "PLU-C01")
            .unwrap()
            .unwrap();
        assert!(!clean.product.plu_dirty);
        assert!(clean.product.plu_exported_at.is_none(), "未書出しのまま");
    }

    #[test]
    fn test_prepare_plu_export_req402_empty_returns_validation_error() {
        // REQ-402: PLU書出し
        // BIZ-04: 0件 → ValidationFailed
        let (_dir, mut conn) = setup_test_db();

        let req = PluExportPrepareRequest {
            mode: ExportMode::Diff,
        };
        let result = prepare_plu_export(&mut conn, req);

        assert!(matches!(result, Err(BizError::ValidationFailed(_))));
    }

    #[test]
    fn test_plu_format_failure_req402_maps_to_export_error() {
        // REQ-402 / BIZ-04-D2: formatter failure は書出し専用 error 語彙へ変換する。
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "PLU-ERR", "合成商品😀", 1, false, true);

        let result = prepare_plu_export(
            &mut conn,
            PluExportPrepareRequest {
                mode: ExportMode::Diff,
            },
        );

        assert!(
            matches!(
                result,
                Err(BizError::ExportError(ref message))
                    if message.starts_with("PLUファイルの生成に失敗しました:")
            ),
            "unexpected result: {result:?}"
        );
    }

    #[test]
    fn test_prepare_plu_export_req402_excludes_products_without_valid_13_digit_jan() {
        // REQ-402 / D-028 / CV17 1.1.1: JAN不備商品は全体失敗ではなく対象外リストへ分離する。
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "JAN-OK", "JAN正常", 1, false, true);
        seed_product_for_plu_with_jan(&conn, "JAN-NONE", None, "JANなし", 1, false, true);
        seed_product_for_plu_with_jan(
            &conn,
            "JAN-SHORT",
            Some("12345678"),
            "JAN短い",
            1,
            false,
            true,
        );
        seed_product_for_plu_with_jan(
            &conn,
            "JAN-BAD",
            Some("4901234567890"),
            "JAN検査桁不正",
            1,
            false,
            true,
        );

        let result = prepare_plu_export(
            &mut conn,
            PluExportPrepareRequest {
                mode: ExportMode::Diff,
            },
        )
        .unwrap();

        assert_eq!(result.count, 1);
        assert_eq!(result.target_product_codes, vec!["JAN-OK".to_string()]);
        assert_eq!(result.excluded.len(), 3);
        assert!(result.excluded.iter().any(|excluded| {
            excluded.product_code == "JAN-NONE"
                && matches!(excluded.reason, PluExcludedReason::MissingJan)
        }));
        assert!(result.excluded.iter().any(|excluded| {
            excluded.product_code == "JAN-SHORT"
                && matches!(excluded.reason, PluExcludedReason::InvalidJanFormat)
        }));
        assert!(result.excluded.iter().any(|excluded| {
            excluded.product_code == "JAN-BAD"
                && matches!(excluded.reason, PluExcludedReason::InvalidCheckDigit)
        }));
    }

    #[test]
    fn test_prepare_plu_export_req402_fails_when_all_targets_are_excluded_with_details() {
        // REQ-402 / D-028: 全件が要修正の場合は、商品コードと理由をValidationFailedに含める。
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu_with_jan(&conn, "JAN-NONE", None, "JANなし", 1, false, true);
        seed_product_for_plu_with_jan(
            &conn,
            "JAN-SHORT",
            Some("12345678"),
            "JAN短い",
            1,
            false,
            true,
        );

        let result = prepare_plu_export(
            &mut conn,
            PluExportPrepareRequest {
                mode: ExportMode::Diff,
            },
        );

        match result {
            Err(BizError::ValidationFailed(message)) => {
                assert!(message.contains("PLUファイルに書き出せる商品がありません"));
                assert!(message.contains("商品マスタで13桁JANを確認してください"));
                assert!(message.contains("JAN-NONE（JAN未登録）"));
                assert!(message.contains("JAN-SHORT（JANが13桁ではありません）"));
            }
            other => panic!("ValidationFailed が期待されるが {:?} が返った", other),
        }
    }

    #[test]
    fn test_prepare_plu_export_req402_deduplicates_same_jan_and_confirm_clears_group() {
        // REQ-402 / D-028: 同一JAN同価格は代表1行、confirm対象はグループ全員を解除する。
        let (_dir, mut conn) = setup_test_db();
        let same_jan = valid_jan_from_seed(7001);
        seed_product_for_plu_with_jan(
            &conn,
            "DEDUP-B",
            Some(&same_jan),
            "代表候補B",
            1,
            false,
            true,
        );
        seed_product_for_plu_with_jan(
            &conn,
            "DEDUP-A",
            Some(&same_jan),
            "代表候補A",
            1,
            false,
            true,
        );

        let mismatch_jan = valid_jan_from_seed(7002);
        seed_product_for_plu_with_jan(
            &conn,
            "MISMATCH-A",
            Some(&mismatch_jan),
            "不一致A",
            1,
            false,
            true,
        );
        seed_product_for_plu_with_jan(
            &conn,
            "MISMATCH-B",
            Some(&mismatch_jan),
            "不一致B",
            1,
            false,
            true,
        );
        product_repo::update_product(
            &conn,
            "MISMATCH-B",
            &ProductUpdates {
                selling_price: Some(700),
                ..Default::default()
            },
        )
        .unwrap();

        let result = prepare_plu_export(
            &mut conn,
            PluExportPrepareRequest {
                mode: ExportMode::Diff,
            },
        )
        .unwrap();

        assert_eq!(result.count, 1);
        assert_eq!(
            result.target_product_codes,
            vec!["DEDUP-A".to_string(), "DEDUP-B".to_string()]
        );
        assert!(!result.plu_output.bytes.is_empty());
        assert!(result.excluded.iter().any(|excluded| {
            excluded.product_code == "MISMATCH-A"
                && matches!(excluded.reason, PluExcludedReason::GroupPriceMismatch)
        }));
        assert!(result.excluded.iter().any(|excluded| {
            excluded.product_code == "MISMATCH-B"
                && matches!(excluded.reason, PluExcludedReason::GroupPriceMismatch)
        }));

        confirm_plu_export_saved(
            &mut conn,
            PluExportConfirmRequest {
                product_codes: result.target_product_codes,
                prepared_rows: result.prepared_rows,
            },
        )
        .unwrap();

        let dedup_a = product_repo::find_by_product_code(&conn, "DEDUP-A")
            .unwrap()
            .unwrap();
        let dedup_b = product_repo::find_by_product_code(&conn, "DEDUP-B")
            .unwrap()
            .unwrap();
        assert!(!dedup_a.product.plu_dirty, "DEDUP-A should be cleared");
        assert!(!dedup_b.product.plu_dirty, "DEDUP-B should be cleared");
    }

    #[test]
    fn test_confirm_plu_export_saved_req402_exported_at_updated() {
        // REQ-402: PLU書出し
        // BIZ-04: 保存済み確認で plu_exported_at が更新されること
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "PLU-AT1", "タイムスタンプ確認", 1, false, true);

        let prepared_rows = prepared_rows_for_codes(&conn, &["PLU-AT1".to_string()]);
        confirm_plu_export_saved(
            &mut conn,
            PluExportConfirmRequest {
                product_codes: vec!["PLU-AT1".to_string()],
                prepared_rows,
            },
        )
        .unwrap();

        let p = product_repo::find_by_product_code(&conn, "PLU-AT1")
            .unwrap()
            .unwrap();
        assert!(p.product.plu_exported_at.is_some());
        // ISO 8601形式であること
        let exported_at = p.product.plu_exported_at.unwrap();
        assert!(exported_at.contains('T'), "ISO 8601形式: {}", exported_at);
    }

    #[test]
    fn test_confirm_plu_export_saved_req402_operation_log_recorded() {
        // REQ-402: PLU書出し
        // BIZ-04: 保存済み確認の operation_log が記録されること
        let (_dir, mut conn) = setup_test_db();
        seed_product_for_plu(&conn, "PLU-LOG", "ログ確認", 1, false, true);

        let prepared_rows = prepared_rows_for_codes(&conn, &["PLU-LOG".to_string()]);
        confirm_plu_export_saved(
            &mut conn,
            PluExportConfirmRequest {
                product_codes: vec!["PLU-LOG".to_string()],
                prepared_rows,
            },
        )
        .unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM operation_logs WHERE operation_type = 'plu_export'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1, "plu_export ログが1件記録される");

        let detail_json: String = conn
            .query_row(
                "SELECT detail_json FROM operation_logs WHERE operation_type = 'plu_export'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(detail_json.contains(r#""count":1"#));
        assert!(detail_json.contains(r#""confirmed_at":"#));
    }

    #[test]
    fn test_prepare_plu_export_req402_scanning_plu_limit() {
        // REQ-402 / REQ-907: 固定件数で全体を拒否せず、空き不足分だけ no_free_slot にする。
        let (_dir, mut conn) = setup_test_db();
        for idx in 0..=4_784 {
            let code = format!("OL-{:04}", idx);
            let jan = valid_jan_from_seed(idx as u64);
            seed_product_for_plu_with_jan(&conn, &code, Some(&jan), "上限確認", 1, false, true);
        }

        let req = PluExportPrepareRequest {
            mode: ExportMode::Full,
        };
        let result = prepare_plu_export(&mut conn, req).unwrap();
        assert_eq!(result.prepared_rows.len(), 4_784);
        assert_eq!(result.excluded.len(), 1);
        assert!(matches!(
            result.excluded[0].reason,
            PluExcludedReason::NoFreeSlot
        ));
    }

    #[test]
    fn test_list_plu_dirty_req402() {
        // REQ-402: PLU書出し
        // BIZ-04: list_plu_dirty は plu_dirty=1 の商品リストを返す
        let (_dir, conn) = setup_test_db();
        seed_product_for_plu(&conn, "LD-001", "ダーティA", 1, false, true);
        seed_product_for_plu(&conn, "LD-002", "ダーティB", 1, false, true);
        seed_product_for_plu(&conn, "LD-003", "クリーン", 1, false, false);

        let result = list_plu_dirty(&conn).unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].product_code, "LD-001");
        assert_eq!(result[1].product_code, "LD-002");
    }
}
