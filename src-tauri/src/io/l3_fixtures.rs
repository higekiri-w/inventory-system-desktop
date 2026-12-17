//! b1 の Windows L3 の入力物の生成（packet の Test Plan の「L3 の fixture の表」。合成の値だけ。TD-296）
//!
//! 精算日を L3 の日 T からの相対で決めるので file は tracked にせず、ここで T から作る。
//! 商品一括 import の CSV 2 つと layout A の Z004 7 つ（CP932・CRLF、マシンNo. `0001`）。
//! 通常の test は固定の T で作って読み戻し（CI で生成の誤りを止める）、手元で走らせる ignore の test は
//! env の `INVENTORY_L3_DAY`（`YYYY-MM-DD`）と `INVENTORY_L3_OUT`（出力の folder）で手元で作る。

use crate::io::{product_csv_importer, z004_parser};
use chrono::{Days, NaiveDate};
use std::path::Path;

/// L3 の商品（表の P1〜P6）。部門は作り直した空の DB にある初期の部門 `1`
struct L3Product {
    code: &'static str,
    name: &'static str,
    unit: &'static str,
    linked: bool,
    initial_stock: &'static str,
    selling_price: i64,
    cost: &'static str,
}

const PRODUCTS: [L3Product; 6] = [
    L3Product {
        code: "L3-P1",
        name: "合成P1",
        unit: "pcs",
        linked: true,
        initial_stock: "10",
        selling_price: 1000,
        cost: "500.00",
    },
    L3Product {
        code: "L3-P2",
        name: "合成P2",
        unit: "pcs",
        linked: true,
        initial_stock: "10",
        selling_price: 1000,
        cost: "500.00",
    },
    L3Product {
        code: "L3-P3",
        name: "合成P3",
        unit: "pcs",
        linked: true,
        initial_stock: "10",
        selling_price: 1000,
        cost: "500.00",
    },
    L3Product {
        code: "L3-P4",
        name: "合成P4",
        unit: "m",
        linked: true,
        initial_stock: "5",
        selling_price: 300,
        cost: "150.00",
    },
    L3Product {
        code: "L3-P5",
        name: "合成P5",
        unit: "pcs",
        linked: false,
        initial_stock: "10",
        selling_price: 1000,
        cost: "500.00",
    },
    L3Product {
        code: "L3-P6",
        name: "合成P6",
        unit: "pcs",
        linked: true,
        initial_stock: "10",
        selling_price: 1000,
        cost: "500.00",
    },
];

/// Z004 の file（名前・精算回数・T からの日数・行〈商品の番号 1〜6、数量、金額〉）
type Settlement = (&'static str, i64, i64, &'static [(usize, i32, i32)]);

const SETTLEMENTS: [Settlement; 7] = [
    ("z004-0101.csv", 101, -3, &[(3, 1, 1000), (5, 1, 1000)]),
    ("z004-0102.csv", 102, -2, &[(1, 1, 1000)]),
    ("z004-0102-other.csv", 102, -2, &[(1, 2, 2000)]),
    ("z004-0099.csv", 99, 0, &[(2, 1, 1000)]),
    // 正常な行が全て 0（売上も movement も作らない精算）
    ("z004-0104.csv", 104, 0, &[(1, 0, 0)]),
    ("z004-0200.csv", 200, 365, &[(2, 1, 1000)]),
    ("z004-0103.csv", 103, -1, &[(3, 1, 1000)]),
];

const PRODUCT_HEADER: &str =
    "商品コード,商品名,部門ID,売価,原価,税率,JANコード,在庫単位,初期在庫,POS在庫連動";

/// 合成の 13 桁の JAN（`29` で始まる店内の範囲、check digit が合う）
fn jan(index: usize) -> String {
    let body = format!("29000000000{index}");
    let sum: u32 = body
        .bytes()
        .enumerate()
        .map(|(i, b)| u32::from(b - b'0') * if i % 2 == 0 { 1 } else { 3 })
        .sum();
    format!("{body}{}", (10 - sum % 10) % 10)
}

fn cp932(lines: &[String]) -> Vec<u8> {
    let text = lines.join("\r\n") + "\r\n";
    let (encoded, _, had_errors) = encoding_rs::SHIFT_JIS.encode(&text);
    assert!(!had_errors, "CP932 で書けない文字があります");
    encoded.into_owned()
}

fn product_line(product: &L3Product, jan_code: &str) -> String {
    format!(
        "{},{},1,{},{},10,{},{},{},{}",
        product.code,
        product.name,
        product.selling_price,
        product.cost,
        jan_code,
        product.unit,
        product.initial_stock,
        u8::from(product.linked)
    )
}

fn settlement_date(day: NaiveDate, offset: i64) -> NaiveDate {
    if offset >= 0 {
        day.checked_add_days(Days::new(offset.unsigned_abs()))
    } else {
        day.checked_sub_days(Days::new(offset.unsigned_abs()))
    }
    .expect("精算日が日付の範囲の外です")
}

fn z004(settlement_no: i64, date: NaiveDate, rows: &[(usize, i32, i32)]) -> Vec<u8> {
    let mut lines = vec![
        "\"マシンNo.   \",\"0001\"".to_string(),
        "\"ファイル    \",\"Z004\"".to_string(),
        format!("\"精算回数    \",\"{settlement_no:04}\""),
        format!("\"日付        \",\"{}\"", date.format("%Y-%m-%d")),
        "\"時刻        \",\"20:00\"".to_string(),
        String::new(),
        "\"レコード    \",\"ｽｷｬﾆﾝｸﾞｺｰﾄﾞ \",\"キャラクター\",\"個数        \",\"金額        \""
            .to_string(),
    ];
    for (line, (index, quantity, amount)) in rows.iter().enumerate() {
        lines.push(format!(
            "\"{}\",\"{}\",\"{}\",\"{quantity}\",\"{amount}\"",
            line + 1,
            jan(*index),
            PRODUCTS[index - 1].name
        ));
    }
    cp932(&lines)
}

/// T から 9 file（名前と中身）を作る
fn l3_files(day: NaiveDate) -> Vec<(&'static str, Vec<u8>)> {
    let mut new_lines = vec![PRODUCT_HEADER.to_string()];
    new_lines.extend(
        PRODUCTS
            .iter()
            .enumerate()
            .map(|(i, product)| product_line(product, &jan(i + 1))),
    );
    // P1 の上書きの行（JAN を P2 の JAN に。L3-12 の共有 JAN の拒否）
    let conflict_lines = vec![
        PRODUCT_HEADER.to_string(),
        product_line(&PRODUCTS[0], &jan(2)),
    ];
    let mut files = vec![
        ("products-new.csv", cp932(&new_lines)),
        ("products-jan-conflict.csv", cp932(&conflict_lines)),
    ];
    files.extend(
        SETTLEMENTS.iter().map(|(name, no, offset, rows)| {
            (*name, z004(*no, settlement_date(day, *offset), rows))
        }),
    );
    files
}

fn write_l3_files(dir: &Path, day: NaiveDate) {
    std::fs::create_dir_all(dir).expect("出力の folder を作れません");
    for (name, bytes) in l3_files(day) {
        std::fs::write(dir.join(name), bytes).expect("file を書けません");
    }
}

/// 書いた file を parser で読み戻し、表の精算回数・精算日・行・商品と同じことを確かめる
fn assert_parse_back(dir: &Path, day: NaiveDate) {
    let read = |name: &str| std::fs::read(dir.join(name)).expect("file を読めません");
    for (name, no, offset, rows) in SETTLEMENTS {
        let result = z004_parser::parse_z004(&read(name)).expect(name);
        let metadata = result.settlement_metadata.as_ref().expect(name);
        assert_eq!(metadata.machine_no.as_deref(), Some("0001"), "{name}");
        assert_eq!(
            metadata.settlement_no.as_deref(),
            Some(format!("{no:04}").as_str()),
            "{name}"
        );
        assert_eq!(
            result.settlement_date,
            settlement_date(day, offset).format("%Y-%m-%d").to_string(),
            "{name}"
        );
        assert!(result.parse_errors.is_empty(), "{name}");
        let parsed: Vec<(String, i32, i32)> = result
            .parsed_rows
            .iter()
            .map(|row| (row.normalized_jan.clone(), row.quantity, row.amount))
            .collect();
        let expected: Vec<(String, i32, i32)> = rows
            .iter()
            .map(|(index, quantity, amount)| (jan(*index), *quantity, *amount))
            .collect();
        assert_eq!(parsed, expected, "{name}");
    }

    let field = |row: &product_csv_importer::ParsedRow, key: &str| {
        row.fields.get(key).cloned().unwrap_or_default()
    };
    let new = product_csv_importer::parse_product_csv(&read("products-new.csv")).unwrap();
    assert!(new.parse_errors.is_empty());
    assert_eq!(new.rows.len(), PRODUCTS.len());
    for (i, (row, product)) in new.rows.iter().zip(PRODUCTS.iter()).enumerate() {
        assert_eq!(field(row, "商品コード"), product.code);
        assert_eq!(field(row, "部門ID"), "1");
        assert_eq!(field(row, "JANコード"), jan(i + 1));
        assert_eq!(field(row, "在庫単位"), product.unit);
        assert_eq!(field(row, "初期在庫"), product.initial_stock);
        assert_eq!(field(row, "売価"), product.selling_price.to_string());
        assert_eq!(field(row, "原価"), product.cost);
        assert_eq!(
            field(row, "POS在庫連動"),
            u8::from(product.linked).to_string()
        );
    }
    let conflict =
        product_csv_importer::parse_product_csv(&read("products-jan-conflict.csv")).unwrap();
    assert_eq!(conflict.rows.len(), 1);
    assert_eq!(field(&conflict.rows[0], "商品コード"), "L3-P1");
    assert_eq!(field(&conflict.rows[0], "JANコード"), jan(2));
}

#[test]
fn test_l3_fixtures_req401_req104_generated_files_parse_back() {
    // REQ-401 / REQ-104 / b1 Matrix F1（AC12）: 固定の T で 9 file を作り、parser で読み戻すと表と同じ
    let day = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
    let dir = tempfile::tempdir().unwrap();
    write_l3_files(dir.path(), day);
    let mut names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names.len(), 9);
    assert_parse_back(dir.path(), day);
    // JAN の check digit が合う（13 桁全体の重み 1・3 の和が 10 の倍数。生成の式と独立に確かめる）
    for index in 1..=PRODUCTS.len() {
        let code = jan(index);
        let sum: u32 = code
            .bytes()
            .rev()
            .enumerate()
            .map(|(i, b)| u32::from(b - b'0') * if i % 2 == 0 { 1 } else { 3 })
            .sum();
        assert_eq!((code.len(), sum % 10), (13, 0), "{code}");
    }
}

#[test]
#[ignore = "INVENTORY_L3_DAY（YYYY-MM-DD）と INVENTORY_L3_OUT（出力の folder）を与えて手元で実行する"]
fn write_b1_l3_fixtures() {
    // b1 の L3 の日に Coordinator が走らせる（packet の S9 と Test Plan の L3）
    let day = std::env::var("INVENTORY_L3_DAY").expect("INVENTORY_L3_DAY が未設定です");
    let day = NaiveDate::parse_from_str(&day, "%Y-%m-%d")
        .ok()
        .filter(|parsed| parsed.format("%Y-%m-%d").to_string() == day)
        .expect("INVENTORY_L3_DAY は YYYY-MM-DD で与えてください");
    let out = std::env::var_os("INVENTORY_L3_OUT").expect("INVENTORY_L3_OUT が未設定です");
    let dir = Path::new(&out);
    write_l3_files(dir, day);
    assert_parse_back(dir, day);
    println!(
        "b1 の L3 の file を {} に書きました（T = {day}）",
        dir.display()
    );
}

/// SD の一括取込みと EJ の取込み（(A-1)。packet の S9 と `## L3`）と Z004（(B)。packet `2026-11-26-z004-sd-bulk-b` の S5）の入力物。
/// 合成の SD の folder `sd-a`・`sd-b`・`sd-c`・`sd-z`・`sd-z2` と手で選ぶ EJ を L3 の日 T から作る。日報は tracked の
/// `tests/fixtures/daily-report/` の 3 本の日付と精算回数の行を置き換え、EJ は IO-08 の合成の組立てで作る（TD-296）。
/// 読み戻しに BIZ-08 の scan と一括取込みを使うので、層の検査（test だけの cross-layer）のため cfg(test) の module に置く
#[cfg(test)]
mod sd_bulk {
    use crate::biz::csv_import_service::test_support::{create_test_product_with_jan, stock_copy};
    use crate::biz::daily_report_import_service::{
        commit_register_sd_bulk_import, import_ej_records, scan_register_sd_daily_reports,
        DailyReportSdCandidateStatus, DailyReportSdScanResult, DailyReportSdScanSnapshot,
        DailyReportSdSelection, EjSourceFile, RegisterSdBulkItem, RegisterSdBulkOutcome,
        RegisterSdBulkSource, RegisterSdEjSummary,
    };
    use crate::biz::inventory_service::{create_manual_sale, create_receiving, list_movements};
    use crate::biz::stocktake_service::{
        get_stocktake_items, save_stock_count, start_stocktake, SaveStockCountRequest,
    };
    use crate::db::inventory_repo::MovementQuery;
    use crate::db::test_support::setup_test_db;
    use crate::db::DbConnection;
    use crate::io::ej_parser::synthetic::{file as ej_bytes, header, item, totals, NAME_A, NAME_B};
    use crate::io::REGISTER_SD_FOLDER;
    use chrono::{Days, NaiveDate};
    use std::path::{Path, PathBuf};

    /// 日報の束（T からの日数・精算回数・名前の接尾字）
    const SD_A_BUNDLES: [(i64, &str, char); 3] =
        [(-1, "0001", ' '), (0, "0002", ' '), (0, "0003", 'A')];
    const SD_C_BUNDLE: (i64, &str, char) = (1, "0004", ' ');

    fn day_at(day: NaiveDate, offset: i64) -> NaiveDate {
        if offset < 0 {
            day - Days::new(offset.unsigned_abs())
        } else {
            day + Days::new(offset as u64)
        }
    }

    /// tracked の 3 本の対象日と精算回数の行を置き換えた bytes（Z001・Z002・Z005 の順）
    fn bundle(date: NaiveDate, settlement: &str) -> Vec<(&'static str, Vec<u8>)> {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/daily-report");
        ["Z001", "Z002", "Z005"]
            .into_iter()
            .map(|kind| {
                let bytes = std::fs::read(base.join(format!("{kind}_260321.CSV"))).unwrap();
                let (text, _, errors) = encoding_rs::SHIFT_JIS.decode(&bytes);
                assert!(!errors);
                let settlement_line = "\"精算回数    \",\"0001\"";
                assert_eq!(text.matches("2026-03-21").count(), 1, "{kind}");
                assert_eq!(text.matches(settlement_line).count(), 1, "{kind}");
                let text = text
                    .replace("2026-03-21", &date.format("%Y-%m-%d").to_string())
                    .replace(
                        settlement_line,
                        &format!("\"精算回数    \",\"{settlement}\""),
                    );
                (kind, encoding_rs::SHIFT_JIS.encode(&text).0.into_owned())
            })
            .collect()
    }

    /// 合成の取引の記録（番号は 6 桁、時刻は day の 10:00 + 分）
    pub(super) fn ej_records(
        day: NaiveDate,
        numbers: std::ops::RangeInclusive<u32>,
    ) -> Vec<String> {
        numbers
            .map(|number| {
                let at = format!("{} 10:{:02}", day.format("%Y-%m-%d"), number % 60);
                [
                    header("", &at, &format!("{number:06}")),
                    vec![item(NAME_A, 120), item(NAME_B, 380)],
                    totals(2, 500),
                ]
                .concat()
            })
            .collect::<Vec<_>>()
            .concat()
    }

    pub(super) fn ej_name(day: NaiveDate, seq: Option<u16>) -> String {
        match seq {
            Some(seq) => format!("EJ{}_{seq:04}.TXT", day.format("%y%m%d")),
            None => format!("EJ{}.TXT", day.format("%y%m%d")),
        }
    }

    pub(super) fn put(root: &Path, relative: &str, bytes: &[u8]) {
        let path = relative
            .split('\\')
            .fold(root.to_path_buf(), |path, part| path.join(part));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    pub(super) fn put_bundle(
        root: &Path,
        day: NaiveDate,
        (offset, settlement, suffix): (i64, &str, char),
    ) {
        let date = day_at(day, offset);
        for (kind, bytes) in bundle(date, settlement) {
            let relative = format!(
                "XZ\\{}\\{kind}_{}{suffix}.CSV",
                date.format("%Y\\%m"),
                date.format("%d")
            );
            put(root, &relative, &bytes);
        }
    }

    pub(super) fn sd_root(base: &Path) -> PathBuf {
        REGISTER_SD_FOLDER
            .iter()
            .fold(base.to_path_buf(), |path, part| path.join(part))
    }

    /// 書く出力先（`out` の下）
    const OUTPUTS: [&str; 6] = ["sd-a", "sd-b", "sd-c", "ej-manual", "sd-z", "sd-z2"];
    /// 今日の T の入口が書く出力先（`out` の下）
    const SD_Z_OUTPUTS: [&str; 2] = ["sd-z", "sd-z2"];

    /// env の L3 の日 T（`INVENTORY_L3_DAY`、`YYYY-MM-DD`）と出力の folder（`INVENTORY_L3_OUT`）
    fn l3_env() -> (NaiveDate, PathBuf) {
        let day = std::env::var("INVENTORY_L3_DAY").expect("INVENTORY_L3_DAY が未設定です");
        let day = NaiveDate::parse_from_str(&day, "%Y-%m-%d")
            .ok()
            .filter(|parsed| parsed.format("%Y-%m-%d").to_string() == day)
            .expect("INVENTORY_L3_DAY は YYYY-MM-DD で与えてください");
        let out = std::env::var_os("INVENTORY_L3_OUT").expect("INVENTORY_L3_OUT が未設定です");
        (day, PathBuf::from(out))
    }

    /// `outputs` が 1 つでも `out` に既にあれば何も書かずに止める（違う T の古い file が残り、L3 の数が変わるため）
    fn refuse_existing_outputs(out: &Path, outputs: &[&str]) {
        let existing: Vec<&str> = outputs
            .iter()
            .copied()
            .filter(|name| out.join(name).exists())
            .collect();
        assert!(
            existing.is_empty(),
            "{} に前の入力物 {} があるので作りませんでした。空の folder を INVENTORY_L3_OUT に指定してください",
            out.display(),
            existing.join("・")
        );
    }

    /// Z004 の商品の行（商品の番号・個数・金額）
    type Z004Rows = &'static [(usize, i32, i32)];
    /// (B) の Z004（T からの日数・精算回数・名前の接尾字・行〈商品の番号・個数・金額〉）。商品の行の JAN は `jan(1)`、
    /// T の後の精算には登録の無い JAN（`jan(2)`）の行も 1 つ置く
    const SD_Z_Z004S: [(i64, i64, char, Z004Rows); 4] = [
        (-2, 1, ' ', &[(1, 1, 1000)]),
        (-1, 2, ' ', &[(1, 1, 1000)]),
        (0, 3, ' ', &[(1, 2, 2000)]),
        (0, 4, 'A', &[(1, 3, 3000), (2, 1, 1000)]),
    ];

    fn z004_relative(date: NaiveDate, suffix: char) -> String {
        format!(
            "XZ\\{}\\Z004_{}{suffix}.CSV",
            date.format("%Y\\%m"),
            date.format("%d")
        )
    }

    /// `sd-z`（日報の束・Z004 の 4 本・形の外れた Z004 の 1 本）と、形の外れた 1 本を除いた `sd-z2` を書く
    fn write_sd_z(out: &Path, day: NaiveDate) {
        for folder in SD_Z_OUTPUTS {
            let root = sd_root(&out.join(folder));
            std::fs::create_dir_all(root.join("XZ_BKUP")).unwrap();
            for bundle in SD_A_BUNDLES {
                put_bundle(&root, day, bundle);
            }
            for (offset, settlement_no, suffix, rows) in SD_Z_Z004S {
                let date = day_at(day, offset);
                put(
                    &root,
                    &z004_relative(date, suffix),
                    &super::z004(settlement_no, date, rows),
                );
            }
        }
        // CR を全部外して LF だけにする（IO-09-D4 の形の外れ。CP932 の 2 byte 目に CR は無い）
        let lf: Vec<u8> = super::z004(5, day, &[(1, 1, 1000)])
            .into_iter()
            .filter(|byte| *byte != b'\r')
            .collect();
        put(&sd_root(&out.join("sd-z")), &z004_relative(day, 'B'), &lf);
    }

    /// 今日の T の入口（受入台本の第 2 版）: `out` の下に sd-z・sd-z2 だけを書く。出力先が 1 つでも既にあれば何も書かずに止める
    fn write_sd_z_files(out: &Path, day: NaiveDate) {
        refuse_existing_outputs(out, &SD_Z_OUTPUTS);
        write_sd_z(out, day);
    }

    /// `out` の下に sd-a・sd-b・sd-c・ej-manual・sd-z・sd-z2 を書き、手で選ぶ EJ の path を返す。
    /// 出力先が 1 つでも既にあれば何も書かずに止める
    fn write_sd_bulk_files(out: &Path, day: NaiveDate) -> PathBuf {
        refuse_existing_outputs(out, &OUTPUTS);
        let before = day_at(day, -1);
        let next = day_at(day, 1);
        // sd-a: T−1 と T（精算 2 回）の束、`XZ` の伸びる EJ（最後が保留）、`XZ_BKUP` の EJ（000104〜000105 が欠け）、LF の読めない EJ
        let sd_a = sd_root(&out.join("sd-a"));
        std::fs::create_dir_all(sd_a.join("XZ_BKUP")).unwrap();
        for bundle in SD_A_BUNDLES {
            put_bundle(&sd_a, day, bundle);
        }
        put(
            &sd_a,
            &format!("XZ\\{}", ej_name(day, None)),
            &ej_bytes(&ej_records(day, 106..=108)),
        );
        put(
            &sd_a,
            &format!("XZ_BKUP\\{}", ej_name(before, Some(1))),
            &ej_bytes(&ej_records(before, 101..=103)),
        );
        // CR を全部外して LF だけにする（CP932 の 2 byte 目に CR は無い）
        let lf: Vec<u8> = ej_bytes(&ej_records(before, 104..=105))
            .into_iter()
            .filter(|byte| *byte != b'\r')
            .collect();
        put(
            &sd_a,
            &format!("XZ_BKUP\\{}", ej_name(before, Some(2))),
            &lf,
        );
        // 手で選ぶ EJ: 欠けの 000104〜000105（CRLF。名前は連番つきなので最後まで入る）
        let manual = out.join("ej-manual").join(ej_name(before, Some(2)));
        std::fs::create_dir_all(manual.parent().unwrap()).unwrap();
        std::fs::write(&manual, ej_bytes(&ej_records(before, 104..=105))).unwrap();
        // sd-b: 同じ束と `XZ_BKUP` の EJ だけ
        let sd_b = sd_root(&out.join("sd-b"));
        std::fs::create_dir_all(sd_b.join("XZ_BKUP")).unwrap();
        for bundle in SD_A_BUNDLES {
            put_bundle(&sd_b, day, bundle);
        }
        put(
            &sd_b,
            &format!("XZ_BKUP\\{}", ej_name(before, Some(1))),
            &ej_bytes(&ej_records(before, 101..=103)),
        );
        // sd-c: T+1 の束と、T+1 の記録まで伸びた `XZ` の EJ
        let sd_c = sd_root(&out.join("sd-c"));
        std::fs::create_dir_all(sd_c.join("XZ_BKUP")).unwrap();
        put_bundle(&sd_c, day, SD_C_BUNDLE);
        let grown = [ej_records(day, 106..=108), ej_records(next, 109..=110)].concat();
        put(
            &sd_c,
            &format!("XZ\\{}", ej_name(day, None)),
            &ej_bytes(&grown),
        );
        write_sd_z(out, day);
        manual
    }

    fn scan(
        conn: &DbConnection,
        out: &Path,
        folder: &str,
        today: NaiveDate,
    ) -> DailyReportSdScanResult {
        scan_register_sd_daily_reports(
            conn,
            DailyReportSdSelection::Selected(out.join(folder)),
            today,
            None,
        )
        .unwrap()
    }

    fn statuses(result: &DailyReportSdScanResult) -> Vec<DailyReportSdCandidateStatus> {
        result
            .scan
            .candidates
            .iter()
            .map(|candidate| candidate.status)
            .collect()
    }

    /// 候補の中身の日付（並べ替え済み。日付の置換を確かめる）
    fn report_dates(result: &DailyReportSdScanResult) -> Vec<String> {
        let mut dates: Vec<String> = result
            .scan
            .candidates
            .iter()
            .map(|candidate| candidate.report_date.clone().unwrap_or_default())
            .collect();
        dates.sort();
        dates
    }

    fn summary(
        new_count: i64,
        held_count: i64,
        unreadable_file_count: i64,
    ) -> Option<RegisterSdEjSummary> {
        Some(RegisterSdEjSummary {
            new_count,
            held_count,
            conflict_count: 0,
            unreadable_file_count,
        })
    }

    /// `## L3` の表の順（L3-1 → L3-3 → L3-1b → L3-2 の 2 回）に読み戻し、表の数と同じことを確かめる
    fn assert_l3_flow(out: &Path, manual: &Path, day: NaiveDate) {
        use DailyReportSdCandidateStatus::{Imported, NotImported};
        let today = day_at(day, 2);
        let (_dir, mut conn) = setup_test_db();
        let app = out.join("app");
        // L3-1
        let a = scan(&conn, out, "sd-a", today);
        assert_eq!(statuses(&a), [NotImported; 3]);
        let text = |offset| day_at(day, offset).format("%Y-%m-%d").to_string();
        assert_eq!(report_dates(&a), [text(-1), text(0), text(0)]);
        assert_eq!(a.scan.ej, summary(5, 1, 1));
        let bulk =
            commit_register_sd_bulk_import(&mut conn, &a.snapshot, &[], &app, today).unwrap();
        assert_eq!(bulk.items.len(), 4);
        assert!(bulk.items[..3]
            .iter()
            .all(|item| matches!(item.outcome, RegisterSdBulkOutcome::ImportedDailyReport(_))));
        let RegisterSdBulkOutcome::ImportedEj(ej) = &bulk.items[3].outcome else {
            panic!("{:?}", bulk.items[3].outcome);
        };
        assert_eq!((ej.inserted_count, ej.held_count), (5, 1));
        assert_eq!(ej.unreadable_files, [ej_name(day_at(day, -1), Some(2))]);
        let gaps: Vec<(&str, &str)> = ej
            .gaps
            .iter()
            .map(|gap| (gap.from_no.as_str(), gap.to_no.as_str()))
            .collect();
        assert_eq!(gaps, [("000104", "000105")]);
        // L3-3
        let manual_file = EjSourceFile {
            filename: manual.file_name().unwrap().to_string_lossy().into_owned(),
            sd_relative_path: None,
            bytes: std::fs::read(manual).unwrap(),
        };
        let filled = import_ej_records(&mut conn, vec![manual_file], &app).unwrap();
        assert_eq!((filled.inserted_count, filled.gaps.len()), (2, 0));
        // L3-1b: 押せない（日報は全部取込み済み、EJ の 4 つの数が 0）
        let b = scan(&conn, out, "sd-b", today);
        assert_eq!(statuses(&b), [Imported; 3]);
        assert_eq!(b.scan.ej, summary(0, 0, 0));
        // L3-2 の 1 回目: T の最後が入り、保留は T+1 の最後の 1 件
        let c = scan(&conn, out, "sd-c", today);
        assert_eq!(statuses(&c), [NotImported]);
        assert_eq!(report_dates(&c), [text(1)]);
        assert_eq!(c.scan.ej, summary(2, 1, 0));
        let bulk =
            commit_register_sd_bulk_import(&mut conn, &c.snapshot, &[], &app, today).unwrap();
        assert!(matches!(
            bulk.items[0].outcome,
            RegisterSdBulkOutcome::ImportedDailyReport(_)
        ));
        // L3-2 の 2 回目: 保留だけ
        let again = scan(&conn, out, "sd-c", today);
        assert_eq!(statuses(&again), [Imported]);
        assert_eq!(again.scan.ej, summary(0, 1, 0));
    }

    /// L3-P1（JAN は `jan(1)`、在庫連動、在庫 `stock`）だけを、登録日を T から `registered` 日にして持つ DB
    fn z004_product_db(
        day: NaiveDate,
        registered: i64,
        stock: i64,
    ) -> (tempfile::TempDir, DbConnection) {
        let (dir, conn) = setup_test_db();
        create_test_product_with_jan(&conn, "L3-P1", &super::jan(1), stock, true);
        conn.execute(
            "UPDATE products SET created_at = ?1",
            [format!(
                "{}T10:00:00",
                day_at(day, registered).format("%Y-%m-%d")
            )],
        )
        .unwrap();
        (dir, conn)
    }

    /// 一括取込みの結果の Z004 の項目（精算日と、取り込めば `{status}:{skipped_count}`、飛ばせば `skipped`）
    fn z004_outcomes(items: &[RegisterSdBulkItem]) -> Vec<(Option<String>, String)> {
        items
            .iter()
            .filter_map(|item| match (&item.source, &item.outcome) {
                (
                    RegisterSdBulkSource::Z004 {
                        settlement_date, ..
                    },
                    outcome,
                ) => Some((
                    settlement_date.clone(),
                    match outcome {
                        RegisterSdBulkOutcome::ImportedZ004(result) => {
                            format!("{:?}:{}", result.status, result.skipped_count)
                        }
                        RegisterSdBulkOutcome::Skipped { .. } => "skipped".to_string(),
                        other => format!("{other:?}"),
                    },
                )),
                _ => None,
            })
            .collect()
    }

    /// (B) の `## L3` の L3-1・L3-2 の数: T から `registered` 日に商品を登録した DB で sd-z を読み、一括の後に sd-z2 を読む。
    /// ponytail: 期待する数は登録日 T−1 の組の値。ほかの登録日で数を確かめるときは期待値も引数にする
    fn assert_z004_flow(out: &Path, day: NaiveDate, registered: i64) {
        let (_dir, mut conn) = z004_product_db(day, registered, 10);
        let app = out.join("app-z");
        // L3-1・L3-2 の境で飛ばす T−2・T−1 の Z004 は、どちらの SD でも scan が読んでいる（数えないのは O1 の判定）
        let excluded = [-2, -1].map(|offset| z004_relative(day_at(day, offset), ' '));
        let assert_listed = |snapshot: &DailyReportSdScanSnapshot| {
            for path in &excluded {
                assert!(
                    snapshot
                        .z004_files
                        .iter()
                        .any(|file| &file.sd_relative_path == path),
                    "{path}"
                );
            }
        };
        // L3-1: T−2・T−1 の Z004 は O1 で数えない
        let z = scan(&conn, out, "sd-z", day);
        assert_listed(&z.snapshot);
        assert_eq!(
            (z.scan.z004_new_count, z.scan.z004_unreadable_count),
            (2, 1)
        );
        let bulk = commit_register_sd_bulk_import(&mut conn, &z.snapshot, &[], &app, day).unwrap();
        let z004 = z004_outcomes(&bulk.items);
        let t = Some(day.format("%Y-%m-%d").to_string());
        assert_eq!(
            z004,
            [
                (None, "skipped".to_string()),
                (t.clone(), "Completed:0".to_string()),
                (t, "CompletedPartial:1".to_string()),
            ]
        );
        assert_eq!(stock_copy(&conn, "L3-P1").0, 5);
        // L3-2: 押せない（日報は取込み済み、Z004 の 2 つの数が 0、EJ は無い）
        let z2 = scan(&conn, out, "sd-z2", day);
        assert_listed(&z2.snapshot);
        assert_eq!(statuses(&z2), [DailyReportSdCandidateStatus::Imported; 3]);
        assert_eq!(
            (
                z2.scan.z004_new_count,
                z2.scan.z004_unreadable_count,
                &z2.scan.ej
            ),
            (0, 0, &None)
        );
    }

    /// 受入台本の第 2 版の第 1 部（AC9）の Step 2・4: 登録日 T−3・在庫 0 の DB で入庫 12・手動販売 3 の後に sd-z を
    /// 一括で取り込み、計数 1 を保存して入れ直した後の棚卸し一覧の差異を見る
    fn assert_acceptance_flow(out: &Path, day: NaiveDate) {
        let (_dir, mut conn) = z004_product_db(day, -3, 0);
        let date = day.format("%Y-%m-%d").to_string();
        let receiving = serde_json::from_value(serde_json::json!({
            "idempotency_key": "ac9-receiving", "supplier_id": null, "receiving_date": date,
            "note": null,
            "items": [{"product_code": "L3-P1", "quantity": 12, "cost_price_centi": 60_000}]
        }))
        .unwrap();
        assert!(create_receiving(&mut conn, receiving).unwrap().created);
        let sale = serde_json::from_value(serde_json::json!({
            "idempotency_key": "ac9-sale", "sale_date": date, "reason": "other", "note": null,
            "items": [{"product_code": "L3-P1", "quantity": 3, "amount": 300}],
            "confirmation_token": null
        }))
        .unwrap();
        let sale = create_manual_sale(&mut conn, sale).unwrap();
        assert!(sale.created && !sale.needs_confirmation);
        assert_eq!(stock_copy(&conn, "L3-P1").0, 9);

        // Step 2: 「まとめて取り込む」で精算 1〜4 が全部入り、形の外れた 1 本は読めない Z004
        let z = scan(&conn, out, "sd-z", day);
        let text = |offset| Some(day_at(day, offset).format("%Y-%m-%d").to_string());
        // 日報の候補は T−1・T・T だけ（T+1 の日報を書けば未来の日付で止まる）
        assert_eq!(
            report_dates(&z),
            [text(-1), text(0), text(0)].map(Option::unwrap)
        );
        assert_eq!(
            (z.scan.z004_new_count, z.scan.z004_unreadable_count),
            (4, 1)
        );
        let bulk =
            commit_register_sd_bulk_import(&mut conn, &z.snapshot, &[], &out.join("app-ac9"), day)
                .unwrap();
        assert_eq!(
            z004_outcomes(&bulk.items),
            [
                (None, "skipped".to_string()),
                (text(-2), "Completed:0".to_string()),
                (text(-1), "Completed:0".to_string()),
                (text(0), "Completed:0".to_string()),
                (text(0), "CompletedPartial:1".to_string()),
            ]
        );
        assert_eq!(stock_copy(&conn, "L3-P1").0, 2);
        // 在庫変動履歴（新しい順）: 精算回数・増減・変動後在庫
        let history = list_movements(
            &conn,
            &MovementQuery {
                product_code: "L3-P1".to_string(),
                date_from: None,
                date_to: None,
                movement_type: None,
                page: 1,
                per_page: 50,
            },
        )
        .unwrap();
        let rows: Vec<(Option<i64>, i64, i64)> = history
            .items
            .iter()
            .map(|item| {
                let movement = item.movement.as_ref().unwrap();
                (item.settlement_no, movement.quantity, movement.stock_after)
            })
            .collect();
        assert_eq!(
            rows,
            [
                (Some(4), -3, 2),
                (Some(3), -2, 5),
                (None, -3, 9),
                (None, 12, 12),
                (Some(2), -1, 7),
                (Some(1), -1, 8),
            ]
        );

        // Step 4: 計数 1 を「数を保存」（要再確認）→「入れ直す」で 1 → 棚卸し一覧の差異 -4
        let stocktake = start_stocktake(&mut conn).unwrap();
        let (items, _) =
            get_stocktake_items(&conn, stocktake.stocktake_id, None, None, 1, 50).unwrap();
        let item_id = items.items[0].id;
        let save = |conn: &mut DbConnection, fresh| {
            save_stock_count(
                conn,
                &SaveStockCountRequest {
                    product_code: "L3-P1".to_string(),
                    count_value: 1,
                    fresh,
                    business_date: date.clone(),
                    stocktake_item_id: Some(item_id),
                },
                &date,
            )
            .unwrap()
        };
        assert!(!save(&mut conn, false).recount_reasons.is_empty());
        assert!(save(&mut conn, true).recount_reasons.is_empty());
        let (items, _) =
            get_stocktake_items(&conn, stocktake.stocktake_id, None, None, 1, 50).unwrap();
        assert_eq!(
            (items.items[0].count_value, items.items[0].difference),
            (Some(1), Some(-4))
        );
    }

    #[test]
    fn test_l3_fixtures_req401_sd_z_today_reads_back() {
        // REQ-401 / packet 2026-12-01-acceptance-scenario-v2 の AC9（Test Plan）: 今日の T の入口の処理で sd-z・sd-z2 を作り、
        // (B) の読み戻しを当て、受入台本の第 1 部の Step 2・4 の数（Z004 の新規 4・変動後在庫 8・7・5・2・差異 -4）を確かめる
        let today = chrono::Local::now().date_naive();
        let dir = tempfile::tempdir().unwrap();
        write_sd_z_files(dir.path(), today);
        assert_z004_flow(dir.path(), today, -1);
        assert_acceptance_flow(dir.path(), today);
    }

    #[test]
    fn test_l3_fixtures_req401_sd_z004_inputs_read_back() {
        // REQ-401 / packet 2026-11-26-z004-sd-bulk-b の S5（Test Plan の L3 の入力物）: 固定の T で作った sd-z を、T−1 に商品を
        // 1 つ登録した DB の scan で読み戻すと z004_new_count 2・z004_unreadable_count 1、sd-z2 は読めない Z004 が 0
        let day = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
        let dir = tempfile::tempdir().unwrap();
        write_sd_bulk_files(dir.path(), day);
        assert_z004_flow(dir.path(), day, -1);
    }

    #[test]
    fn test_l3_fixtures_req401_sd_bulk_inputs_read_back() {
        // REQ-401 / packet S9（Test Plan の L3 の入力物）: 固定の T で作り、scan と一括取込みで読み戻すと `## L3` の数
        let day = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let manual = write_sd_bulk_files(dir.path(), day);
        assert_l3_flow(dir.path(), &manual, day);
    }

    #[test]
    fn test_l3_fixtures_req401_sd_bulk_refuses_existing_outputs() {
        // REQ-401 / packet S9（Final round 1 #9）: 同じ出力先に作り直すと古い T の file が残るので、書く前に止めて理由を出す
        let dir = tempfile::tempdir().unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
        write_sd_bulk_files(dir.path(), day);
        let next = day + Days::new(1);
        let error = std::panic::catch_unwind(|| write_sd_bulk_files(dir.path(), next)).unwrap_err();
        let message = error.downcast_ref::<String>().unwrap();
        assert!(
            message.contains(
                "前の入力物 sd-a・sd-b・sd-c・ej-manual・sd-z・sd-z2 があるので作りませんでした"
            ),
            "{message}"
        );
        // 何も書いていない（次の T の `XZ` の EJ が無い）
        let sd_a = sd_root(&dir.path().join("sd-a"));
        assert!(!sd_a.join("XZ").join(ej_name(next, None)).exists());
        assert!(sd_a.join("XZ").join(ej_name(day, None)).exists());
        // 今日の T の入口も、sd-z・sd-z2 が残る出力先には書かない
        let error = std::panic::catch_unwind(|| write_sd_z_files(dir.path(), next)).unwrap_err();
        let message = error.downcast_ref::<String>().unwrap();
        assert!(
            message.contains("前の入力物 sd-z・sd-z2 があるので作りませんでした"),
            "{message}"
        );
        let next_z004 = z004_relative(next, 'B').replace('\\', "/");
        assert!(!sd_root(&dir.path().join("sd-z")).join(next_z004).exists());
    }

    #[test]
    #[ignore = "INVENTORY_L3_DAY（YYYY-MM-DD）と INVENTORY_L3_OUT（出力の folder）を与えて手元で実行する"]
    fn write_sd_bulk_l3_fixtures() {
        // (A-1) の L3 の前に Coordinator が走らせる。T+1 の束を未来の日付にしないため、T は L3 の日の前日より前にする
        let (day, out) = l3_env();
        let out = out.as_path();
        let manual = write_sd_bulk_files(out, day);
        // 読み戻しは別の一時 folder の写しで行い、出力の folder に app の写しを残さない
        let check = tempfile::tempdir().unwrap();
        let check_manual = write_sd_bulk_files(check.path(), day);
        assert_l3_flow(check.path(), &check_manual, day);
        assert_z004_flow(check.path(), day, -1);
        println!(
            "(A-1)・(B) の L3 の入力物を {} に書きました（T = {day}。sd-a・sd-b・sd-c・sd-z・sd-z2 と、手で選ぶ EJ {}）",
            out.display(),
            manual.display()
        );
    }

    #[test]
    #[ignore = "INVENTORY_L3_DAY（今日の YYYY-MM-DD）と INVENTORY_L3_OUT（出力の folder）を与えて手元で実行する"]
    fn write_sd_z_today_l3_fixtures() {
        // 受入台本の第 2 版の第 1 部の 2 回目の日に管理者が走らせる。T+1 の日報を書かず読まないので、T は今日でよい
        let (day, out) = l3_env();
        write_sd_z_files(&out, day);
        // 読み戻しは別の一時 folder の写しで行い、出力の folder に app の写しを残さない
        let check = tempfile::tempdir().unwrap();
        write_sd_z_files(check.path(), day);
        assert_z004_flow(check.path(), day, -1);
        println!(
            "受入台本の第 1 部の合成の SD を {} に書きました（T = {day}。sd-z・sd-z2）",
            out.display()
        );
    }
}

/// PLU の書出しの見直しの runtime の L3 の入力物（packet `2026-11-24-plu-redesign-runtime` の S10、`## L3`）。
/// 全枠の Z004（5,000 行、CP932・CRLF）だけを持つ合成の SD の folder を 2 つ作る:
/// `sd-a` は読取りの窓の日数ぶんの bytes の違う Z004、`sd-b` はどの Z004 も精算回数が `sd-a` の最大より小さい。
/// 読み戻しに BIZ-08 の scan と BIZ-04 の照合を使うので cfg(test) の module に置く（`sd_bulk` と同じ理由）
#[cfg(test)]
mod plu_snapshot {
    use super::{cp932, jan, settlement_date};
    use crate::biz::daily_report_import_service::{
        scan_register_sd_daily_reports, DailyReportSdSelection,
    };
    use crate::biz::plu_export_service::{
        refresh_plu_register_snapshot_from_sd, PluRegisterSnapshotRefresh,
        PluRegisterSnapshotSettlement,
    };
    use crate::db::test_support::setup_test_db;
    use crate::db::DbConnection;
    use crate::io::REGISTER_SD_FOLDER;
    use chrono::NaiveDate;
    use std::path::Path;

    /// 読取りの窓の日数（37 §37.9 手順 2 の 30 日）
    const WINDOW_DAYS: i64 = 30;
    /// `sd-a` の精算回数は 101〜130、`sd-b` は 1〜3（どれも `sd-a` の最大より小さい）
    const SD_A_FIRST_SETTLEMENT: i64 = 101;
    const SD_B_DAYS: i64 = 3;
    const OUTPUTS: [&str; 2] = ["sd-a", "sd-b"];

    /// 全枠の Z004。217〜219 番だけがレジの既存の登録（合成の JAN）で、ほかは空
    pub(super) fn full_slot_z004(settlement_no: i64, date: NaiveDate) -> Vec<u8> {
        let mut lines = vec![
            "\"マシンNo.   \",\"0001\"".to_string(),
            "\"ファイル    \",\"Z004\"".to_string(),
            format!("\"精算回数    \",\"{settlement_no:04}\""),
            format!("\"日付        \",\"{}\"", date.format("%Y-%m-%d")),
            "\"時刻        \",\"20:00\"".to_string(),
            String::new(),
            "\"レコード    \",\"ｽｷｬﾆﾝｸﾞｺｰﾄﾞ \",\"キャラクター\",\"個数        \",\"金額        \""
                .to_string(),
        ];
        for memory_no in 1..=5_000_usize {
            let (code, name) = match memory_no {
                217..=219 => (format!("{}E", jan(memory_no - 216)), "合成の既存登録"),
                _ => ("00000000000000".to_string(), ""),
            };
            lines.push(format!(
                "\"{memory_no:04}\",\"{code}\",\"{name}\",\"0\",\"0\""
            ));
        }
        cp932(&lines)
    }

    /// `out/{folder}` の SD の `XZ` に、`day` から `days` 日ぶん遡った各日の Z004 を置く（精算回数は古い日から `first`〜）
    pub(super) fn write_sd(out: &Path, folder: &str, day: NaiveDate, days: i64, first: i64) {
        let root = REGISTER_SD_FOLDER
            .iter()
            .fold(out.join(folder), |path, part| path.join(part));
        for index in 0..days {
            let date = settlement_date(day, index + 1 - days);
            let dir = root
                .join("XZ")
                .join(date.format("%Y").to_string())
                .join(date.format("%m").to_string());
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join(format!("Z004_{} .CSV", date.format("%d"))),
                full_slot_z004(first + index, date),
            )
            .unwrap();
        }
    }

    /// 出力先が既にあれば何も書かずに止める（違う T の古い file が残るため）
    fn write_plu_snapshot_files(out: &Path, day: NaiveDate) {
        let existing: Vec<&str> = OUTPUTS
            .into_iter()
            .filter(|name| out.join(name).exists())
            .collect();
        assert!(
            existing.is_empty(),
            "{} に前の入力物 {} があるので作りませんでした。空の folder を INVENTORY_L3_OUT に指定してください",
            out.display(),
            existing.join("・")
        );
        write_sd(out, "sd-a", day, WINDOW_DAYS, SD_A_FIRST_SETTLEMENT);
        write_sd(out, "sd-b", day, SD_B_DAYS, 1);
    }

    pub(super) fn refresh(
        conn: &mut DbConnection,
        out: &Path,
        folder: &str,
        today: NaiveDate,
    ) -> (usize, PluRegisterSnapshotRefresh) {
        let scanned = scan_register_sd_daily_reports(
            conn,
            DailyReportSdSelection::Selected(out.join(folder)),
            today,
            None,
        )
        .unwrap();
        let z004s: Vec<Vec<u8>> = scanned
            .snapshot
            .z004_files
            .into_iter()
            .map(|file| file.bytes)
            .collect();
        let refresh = refresh_plu_register_snapshot_from_sd(conn, &z004s).unwrap();
        (z004s.len(), refresh)
    }

    /// `## L3` の L3-1 → L3-2 の順に読み戻す
    fn assert_l3_flow(out: &Path, day: NaiveDate) {
        let (_dir, mut conn) = setup_test_db();
        let (count, first) = refresh(&mut conn, out, "sd-a", day);
        assert_eq!(
            count as i64, WINDOW_DAYS,
            "bytes の違う Z004 が窓の日数ぶん"
        );
        // L3-1: 照合した締めは sd-a の最大の精算回数（130）と、その日の fixture の時刻 20:00
        let latest = PluRegisterSnapshotSettlement {
            settlement_no: SD_A_FIRST_SETTLEMENT + WINDOW_DAYS - 1,
            settled_at: Some(format!("{}T20:00", day.format("%Y-%m-%d"))),
        };
        assert_eq!(first, PluRegisterSnapshotRefresh::Refreshed(latest.clone()));
        // L3-1 の読み直し: 同じ SD をもう一度読むと既に照合済みで、同じ締めを返す
        let (_, again) = refresh(&mut conn, out, "sd-a", day);
        assert_eq!(again, PluRegisterSnapshotRefresh::AlreadyCurrent(latest));
        let setting = |key: &str| crate::db::system_repo::get_setting(&conn, key).unwrap();
        assert_eq!(
            setting("plu_register_snapshot_settlement_no"),
            Some((SD_A_FIRST_SETTLEMENT + WINDOW_DAYS - 1).to_string())
        );
        let external: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM plu_slots WHERE status = 'external'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(external, 3);
        let (count, second) = refresh(&mut conn, out, "sd-b", day);
        assert_eq!(count as i64, SD_B_DAYS);
        assert_eq!(second, PluRegisterSnapshotRefresh::SkippedOlder);
    }

    #[test]
    fn test_l3_fixtures_req907_plu_snapshot_inputs_read_back() {
        // REQ-907 / packet S10: 固定の T で作り、scan と照合で読み戻すと sd-a は照合し、sd-b は古い SD として照合しない
        let day = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();
        let dir = tempfile::tempdir().unwrap();
        write_plu_snapshot_files(dir.path(), day);
        assert_l3_flow(dir.path(), day);
    }

    #[test]
    #[ignore = "INVENTORY_L3_DAY（YYYY-MM-DD）と INVENTORY_L3_OUT（出力の folder）を与えて手元で実行する"]
    fn write_plu_snapshot_l3_fixtures() {
        // L3 の前に Coordinator が走らせる。T は L3 の日（Z004 の日付を未来にしない）
        let day = std::env::var("INVENTORY_L3_DAY").expect("INVENTORY_L3_DAY が未設定です");
        let day = NaiveDate::parse_from_str(&day, "%Y-%m-%d")
            .ok()
            .filter(|parsed| parsed.format("%Y-%m-%d").to_string() == day)
            .expect("INVENTORY_L3_DAY は YYYY-MM-DD で与えてください");
        let out = std::env::var_os("INVENTORY_L3_OUT").expect("INVENTORY_L3_OUT が未設定です");
        let out = Path::new(&out);
        write_plu_snapshot_files(out, day);
        assert_l3_flow(out, day);
        println!(
            "PLU の runtime の L3 の入力物を {} に書きました（T = {day}。sd-a・sd-b）",
            out.display()
        );
    }
}

/// 店内コードの①（packet `2026-12-10-instore-code-products-csv` の `## L3`）の入力物。合成の値だけ:
/// - `instore-csv/`: 商品CSV（BOM 付き UTF-8 と CP932 の同じ内容）、対象外行の外部番号、通常エラー混在・番号衝突の CSV、
///   準備で外部番号と重なる 2 品と選び直し用の同名・別名の CSV、
///   準備済み A＋B の元の CSV `products-ab.csv`（先にフォームで JAN `jan(6)` の単独品 A を登録し、この CSV を準備して写しを確定する。A は上書き）、
///   JAN を入れ直す品の行だけの CSV `products-fix-jan.csv`（復元の後の一覧の「商品 CSV で入れ直す」で使う）
/// - `instore-backup/`: 店内コードの付いた商品と予約を持つ合成 DB の控え（新しい PC への復元 = 発番待ちの入口）。
///   JAN の欄に、控えの後の品へ発番される番号を入れ誤った品を 1 件持つ
/// - `instore-current/inventory.db`: 復元の前の DB。これに `instore-backup` を戻すと、予約ありの品（元JAN のある色と、無い品）と
///   予約なしの品、元JAN を空にした品（JAN を入れ直す品）が、復元の後に直す品の一覧に残る。通常の操作だけで作った状態で、
///   同じ状態は画面からも作れる（`seeded_db`・`write_current_db` の手順）。控えの後の品の在庫の要再確認（範囲 0〜5 個）だけは、
///   写しの列へ直に書く（計数と同じ日の入出庫から作ると、生成の日付に依る）
/// - `instore-sd-1`・`instore-sd-2`: 全枠の Z004 だけの合成の SD（基準になる締めと、その後の締め）
///
/// 読み戻しに BIZ の準備・取込み・復元・照合を使うので cfg(test) の module に置く（`sd_bulk` と同じ理由）
#[cfg(test)]
mod instore_code {
    use super::plu_snapshot::{refresh, write_sd};
    use super::{cp932, jan};
    use crate::biz::instore_code::{
        find_products_by_sales_number, pair_of, AssignmentRefusalReason, SalesNumberLookup,
    };
    use crate::biz::instore_csv::{
        list_prepared_instore_csvs, prepare_instore_code_csv, read_prepared_instore_csv,
    };
    use crate::biz::plu_export_service::PluRegisterSnapshotRefresh;
    use crate::biz::product_service::tests::{add_color, default_create_request, instore};
    use crate::biz::product_service::{
        commit_import, create_product, create_supplier, preview_import, toggle_discontinue,
        ProductCreateRequest, ProductReregisterTarget,
    };
    use crate::biz::BizError;
    use crate::db::product_repo::{ProductStockUnit, ProductTaxRate};
    use crate::db::test_support::setup_test_db;
    use crate::db::DbConnection;
    use crate::mnt::backup::{
        RestoreMissingProduct, RestorePreviousProduct, RestorePreviousStockRange,
    };
    use chrono::NaiveDate;
    use std::path::{Path, PathBuf};

    const OUTPUTS: [&str; 5] = [
        "instore-csv",
        "instore-backup",
        "instore-current",
        "instore-sd-1",
        "instore-sd-2",
    ];
    /// 復元の前の DB にだけある品（控えを戻すと欠落する）: 予約のある品と、予約の無い品
    const AFTER_BACKUP_NAME: &str = "合成 控えの後の品";
    const UNRESERVED_NAME: &str = "合成 予約の無い品";
    /// 控えの後に足した、控えの色と同じ元JAN の色（控えに無く、予約があり、元JAN を持つ。再登録で元JAN を引き継ぐ）
    const AFTER_BACKUP_COLOR_NAME: &str = "合成 控えの後の色";
    /// 控えの後に足した取引先（控えの後の色が持つ。戻したデータに無いので、再登録の画面は未選択で名指す。51 §7.5 Create 2a）
    const AFTER_BACKUP_SUPPLIER_NAME: &str = "合成 控えの後の取引先";
    /// 復元のたびに書く、戻した控えの作成日時の key（71 §71.7 手順 6a の 7）
    const SALES_REIMPORT_SINCE_KEY: &str = "restore_sales_reimport_since";
    /// 控えの時点の元JAN が、控えの後の品に発番された番号と同じ品（控えを戻すと元JAN が空になる。71 §71.7 手順 6a の 6）
    const FIX_JAN_NAME: &str = "合成 JAN を入れ直す品";
    /// 基準になる締めと、その後の締めの精算回数
    const BASELINE_SETTLEMENT: i64 = 201;
    const HEADER: &str = "商品コード,商品名,部門ID,売価,原価,税率,JANコード,店内コード";
    /// 対象外行の外部番号（先頭の 0 のある JAN-8 と、最初に発番されるはずの店内コード）
    fn external_numbers() -> String {
        format!("01234565\r\n{}\r\n", first_issued())
    }
    /// 空の DB・部門 1 で最初に発番される 13 桁（仲間 1・枝 1）。外部番号に入れて、発番が飛ばすことを確かめる
    fn first_issued() -> String {
        "2401000010019".to_string()
    }

    /// 復元の前の DB で、控えの後の品に発番される 13 桁（部門 1・仲間 1003・枝 1。控えは仲間 1・2 を使い、控えの採番表からの再開で仲間番号を `RESTORE_GROUP_SKIP` だけ繰り上げる）
    fn after_backup_issued() -> String {
        "2401010030014".to_string()
    }

    /// JAN を入れ直す品の行だけの CSV（商品コードは、JAN で登録した品の不変キー = 登録の時の JAN）
    fn fix_jan_lines(jan_code: &str) -> Vec<String> {
        vec![
            HEADER.to_string(),
            format!("{},{FIX_JAN_NAME},1,500,300,10,{jan_code},", jan(7)),
        ]
    }

    /// 商品 CSV の上書きで、JAN を入れ直す品の元JAN を変える（元JAN を変える道はこれだけ。51 UI-01b-D5）
    fn overwrite_fix_jan(conn: &mut DbConnection, csv: &[u8]) {
        let preview = preview_import(conn, csv).unwrap();
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        let rows = preview
            .duplicate_rows
            .into_iter()
            .map(|row| row.import_row)
            .collect();
        let saved = commit_import(conn, rows, vec![jan(7)], "").unwrap();
        assert_eq!(saved.updated_count, 1);
    }

    /// 対象CSV: JAN のある通常の行、JAN の無い行（要採番）、同じ JAN の 2 行（要採番）
    fn target_lines() -> Vec<String> {
        vec![
            HEADER.to_string(),
            format!("L3C-JAN,合成 JAN の品,1,500,300,10,{},", jan(1)),
            ",合成 番号の無い品,1,600,300,10,,".to_string(),
            format!("L3C-RED,合成 毛糸 赤,1,700,300,10,{},", jan(2)),
            format!("L3C-BLUE,合成 毛糸 青,1,700,300,10,{},", jan(2)),
        ]
    }

    /// 準備済み A＋B の元の CSV: 登録済みの単独品 A（商品コード = 元JAN）の上書きの行と、同じ元JAN で商品コードが空の B の行
    fn ab_lines() -> Vec<String> {
        vec![
            HEADER.to_string(),
            format!("{0},合成 CSVの A,1,700,300,10,{0},", jan(6)),
            format!(",合成 CSVの B,1,700,300,10,{},", jan(6)),
        ]
    }

    /// 元JAN のある単独品 A をフォームと同じ道で登録し、不変キーを返す（初期在庫の入庫 = 履歴 1 件）
    fn register_a(conn: &mut DbConnection) -> String {
        let request = ProductCreateRequest {
            name: "合成 CSVの A".to_string(),
            jan_code: Some(jan(6)),
            department_id: 1,
            initial_stock: 5,
            ..default_create_request()
        };
        create_product(conn, request).unwrap().product_code
    }

    fn utf8_bom(lines: &[String]) -> Vec<u8> {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend((lines.join("\r\n") + "\r\n").into_bytes());
        bytes
    }

    /// 店内コードの付いた品（元JAN なしの 1 品と、同じ元JAN の 2 色）と、JAN を入れ誤った品を持つ合成 DB
    fn seeded_db() -> (tempfile::TempDir, DbConnection, [String; 3]) {
        let (dir, mut conn) = setup_test_db();
        let request = |name: &str, jan_code: Option<String>| ProductCreateRequest {
            name: name.to_string(),
            jan_code,
            department_id: 1,
            initial_stock: 5,
            ..default_create_request()
        };
        let lone = create_product(&mut conn, request("合成 控えの品", None)).unwrap();
        let first = create_product(&mut conn, request("合成 控えの色 1", Some(jan(3)))).unwrap();
        let second = add_color(&mut conn, &jan(3), 1).unwrap();
        // JAN `jan(7)` で登録した品の JAN の欄を、商品 CSV の上書きで、まだ誰も使っていない店内コードの形の番号にする
        create_product(&mut conn, request(FIX_JAN_NAME, Some(jan(7)))).unwrap();
        overwrite_fix_jan(&mut conn, &utf8_bom(&fix_jan_lines(&after_backup_issued())));
        let keys = [lone.product_code, first.product_code, second.product_code];
        (dir, conn, keys)
    }

    fn write_instore_files(out: &Path, day: NaiveDate) {
        let existing: Vec<&str> = OUTPUTS
            .into_iter()
            .filter(|name| out.join(name).exists())
            .collect();
        assert!(
            existing.is_empty(),
            "{} に前の入力物 {} があるので作りませんでした。空の folder を INVENTORY_L3_OUT に指定してください",
            out.display(),
            existing.join("・")
        );
        let csv = out.join("instore-csv");
        std::fs::create_dir_all(csv.join("changed")).unwrap();
        let put = |name: &str, bytes: Vec<u8>| std::fs::write(csv.join(name), bytes).unwrap();
        let target = utf8_bom(&target_lines());
        put("products-utf8bom.csv", target.clone());
        put("products-cp932.csv", cp932(&target_lines()));
        put("external-numbers.txt", external_numbers().into_bytes());
        // 通常エラー混在: 売価が数でない 1 行と、正常な 1 行
        put(
            "products-errors.csv",
            utf8_bom(&[
                HEADER.to_string(),
                format!("L3C-OK,合成 正常の品,1,500,300,10,{},", jan(4)),
                format!("L3C-NG,合成 売価の誤り,1,abc,300,10,{},", jan(5)),
            ]),
        );
        // 番号衝突: 2 行が同じ店内コードを持つ
        put(
            "products-conflict.csv",
            utf8_bom(&[
                HEADER.to_string(),
                format!("L3C-X1,合成 衝突 1,1,500,300,10,,{}", first_issued()),
                format!("L3C-X2,合成 衝突 2,1,500,300,10,,{}", first_issued()),
            ]),
        );
        // 準備で初めて 2 行とも重なる。選び直しではファイル名と内容を別々に変える。
        let (a, b) = (first_issued(), instore(1, 2, 1));
        let numbered = utf8_bom(&[
            HEADER.to_string(),
            format!("L3C-P1,合成 準備 1,1,500,300,10,,{a}"),
            format!("L3C-P2,合成 準備 2,1,500,300,10,,{b}"),
        ]);
        put("products-prepare-conflict.csv", numbered.clone());
        put(
            "prepare-conflict-external.txt",
            format!("{a}\r\n{b}\r\n").into_bytes(),
        );
        put("reselect.csv", numbered);
        put("changed/reselect.csv", target);
        put("products-ab.csv", utf8_bom(&ab_lines()));
        put("products-fix-jan.csv", utf8_bom(&fix_jan_lines(&jan(7))));
        let (_dir, conn, _) = seeded_db();
        crate::mnt::backup::create_backup(&conn, &out.join("instore-backup")).unwrap();
        write_sd(out, "instore-sd-1", day, 1, BASELINE_SETTLEMENT);
        write_sd(out, "instore-sd-2", day, 1, BASELINE_SETTLEMENT + 1);
        write_current_db(out, day);
    }

    fn backup_file(out: &Path) -> PathBuf {
        std::fs::read_dir(out.join("instore-backup"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .next()
            .expect("控えがありません")
    }

    /// 復元の前の DB を、画面と同じ操作の順で作って `instore-current/inventory.db` に書く:
    /// 1. 空の DB に、部門 2 の元JAN なしの品を登録する（控えの品とは別のキーになる）
    /// 2. `instore-backup` を戻す（採番表は控えの予約を持たないので引き継がず、1 の品は予約なしで一覧に残る）
    /// 3. 基準の SD と後の締めの SD を読んで発番を再開する
    /// 4. JAN を入れ誤った品の JAN を、商品 CSV の上書きで正しい JAN に直す（入れ誤っていた番号が空く）
    /// 5. 元JAN なしの品を登録する（控えに無く、予約がある。4 で空いた番号が発番される）。修正の画面で廃番にし、
    ///    在庫を要再確認（範囲 0〜5 個、代表の値 0）にする（TD-1288・TD-1296。範囲は写しの列へ直に書く）
    /// 6. 取引先を足し、控えの色と同じ元JAN の色を、既定と違う売価・原価・初期在庫・メーカー品番とその取引先で足す
    ///    （控えに無く、予約があり、元JAN を持つ。再登録の画面に入る値。TD-1284・TD-1285）
    fn write_current_db(out: &Path, day: NaiveDate) {
        let numbered = |conn: &mut DbConnection, name: &str, department_id: i64| {
            let request = ProductCreateRequest {
                name: name.to_string(),
                department_id,
                ..default_create_request()
            };
            create_product(conn, request).unwrap().instore_code
        };
        let (dir, mut conn) = setup_test_db();
        numbered(&mut conn, UNRESERVED_NAME, 2);
        let (mut conn, _) = crate::mnt::backup::restore_backup(
            conn,
            &backup_file(out),
            &dir.path().join("test.db"),
            crate::biz::instore_code::allows_pair,
        )
        .unwrap();
        refresh(&mut conn, out, "instore-sd-1", day);
        refresh(&mut conn, out, "instore-sd-2", day);
        overwrite_fix_jan(&mut conn, &read(out, "products-fix-jan.csv"));
        assert_eq!(
            numbered(&mut conn, AFTER_BACKUP_NAME, 1),
            Some(after_backup_issued()),
            "控えの品の JAN の欄にあった番号が、控えの後の品に発番される"
        );
        toggle_discontinue(&mut conn, &after_backup_issued()).unwrap();
        conn.execute(
            "UPDATE products SET stock_recheck = 1, stock_range_low = 0, stock_range_high = 5
             WHERE product_code = ?1",
            [after_backup_issued()],
        )
        .unwrap();
        // 画面と同じ 2 段: 同じ元JAN の確認が返り、表示された候補を確認して送り直す
        let supplier_id = create_supplier(&conn, AFTER_BACKUP_SUPPLIER_NAME.to_string())
            .unwrap()
            .id;
        let color = |confirmed_candidate_keys| ProductCreateRequest {
            name: AFTER_BACKUP_COLOR_NAME.to_string(),
            jan_code: Some(jan(3)),
            department_id: 1,
            selling_price: 1200,
            cost_price_centi: 80_000,
            initial_stock: 7,
            maker_code: Some("L3-MK-1".to_string()),
            supplier_id: Some(supplier_id),
            confirmed_candidate_keys,
            ..default_create_request()
        };
        let shown = match create_product(&mut conn, color(None)) {
            Err(BizError::JanCandidates { candidates, .. }) => candidates
                .into_iter()
                .map(|candidate| candidate.product_code)
                .collect(),
            other => panic!("同じ元JAN の確認を期待しました: {other:?}"),
        };
        create_product(&mut conn, color(Some(shown))).unwrap();
        let folder = out.join("instore-current");
        std::fs::create_dir_all(&folder).unwrap();
        conn.execute(
            "VACUUM INTO ?1",
            [folder.join("inventory.db").to_str().unwrap()],
        )
        .unwrap();
    }

    fn read(out: &Path, name: &str) -> Vec<u8> {
        std::fs::read(out.join("instore-csv").join(name)).unwrap()
    }

    // REQ-104 / TD-1337・1385: 元の 2 行は確定可能。対象外番号を渡すと両行の理由を返して止まる。
    fn assert_prepare_conflicts(out: &Path) {
        let (dir, mut conn) = setup_test_db();
        let csv = read(out, "products-prepare-conflict.csv");
        assert_eq!(read(out, "reselect.csv"), csv);
        assert_eq!(
            read(out, "changed/reselect.csv"),
            read(out, "products-utf8bom.csv")
        );
        let preview = preview_import(&conn, &csv).unwrap();
        assert!(preview.needs_number_lines.is_empty() && !preview.has_number_conflict);
        assert!(preview.error_rows.is_empty() && preview.duplicate_rows.is_empty());
        let [a, b] = &preview.valid_rows[..] else {
            panic!("正常な 2 行を期待しました");
        };
        assert_ne!(a.product_code, b.product_code);
        assert!(a.jan_code.is_none() && b.jan_code.is_none());
        let codes = [a, b].map(|row| row.instore_code.as_deref().unwrap());
        assert_ne!(pair_of(codes[0]).unwrap().0, pair_of(codes[1]).unwrap().0);
        let external = String::from_utf8(read(out, "prepare-conflict-external.txt")).unwrap();
        assert_eq!(external.lines().collect::<Vec<_>>(), codes);
        let Err(BizError::ValidationFailedAt { field, message }) =
            prepare_instore_code_csv(&mut conn, dir.path(), &csv, &external)
        else {
            panic!("対象外行の外部番号との衝突を期待しました");
        };
        assert_eq!(field, "file_bytes");
        let lines: Vec<_> = message.lines().collect();
        assert_eq!(lines.len(), 2, "{message}");
        for (i, code) in codes.iter().enumerate() {
            assert!(
                lines[i].starts_with(&format!(
                    "{} 行目の店内コード {code} が、対象外行の外部番号",
                    i + 2
                )),
                "{message}"
            );
        }
        assert!(crate::db::instore_code_repo::read_allocation(&conn)
            .unwrap()
            .is_initial());
        assert!(list_prepared_instore_csvs(dir.path()).unwrap().is_empty());
    }

    /// `## L3` の行の順に読み戻す（番号・履歴・予約・SD の締め回数）
    fn assert_instore_flow(out: &Path, day: NaiveDate) {
        let external = String::from_utf8(read(out, "external-numbers.txt")).unwrap();
        // 商品登録・一覧: 色を足しても、前からある品のキーと履歴（初期在庫の入庫の記録）が残り、2 品が別の番号を持つ
        let (_seed_dir, seeded, [lone, first, second]) = seeded_db();
        let numbers: Vec<Option<String>> = [&lone, &first, &second]
            .into_iter()
            .map(|key| {
                seeded
                    .query_row(
                        "SELECT instore_code FROM products WHERE product_code = ?1",
                        [key],
                        |row| row.get(0),
                    )
                    .unwrap()
            })
            .collect();
        assert!(numbers.iter().all(Option::is_some) && numbers[1] != numbers[2]);
        let history: i64 = seeded
            .query_row(
                "SELECT COUNT(*) FROM inventory_movements WHERE product_code = ?1",
                [&first],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(history, 1, "色を足した後も、前からある品の履歴が残る");

        // 商品CSVの準備: BOM 付き UTF-8 と CP932 のどちらも、行数・日本語・番号が写しと一致し、外部番号を使わない
        let mut prepared_numbers = Vec::new();
        for name in ["products-utf8bom.csv", "products-cp932.csv"] {
            let (_dir, mut conn) = setup_test_db();
            let data = tempfile::tempdir().unwrap();
            let prepared =
                prepare_instore_code_csv(&mut conn, data.path(), &read(out, name), &external)
                    .unwrap();
            assert_eq!(prepared.row_count, 4, "{name}");
            let copy = read_prepared_instore_csv(data.path(), &prepared.file_name, None).unwrap();
            let preview = preview_import(&conn, &copy).unwrap();
            assert!(preview.needs_number_lines.is_empty() && !preview.has_number_conflict);
            let rows: Vec<(String, Option<String>)> = preview
                .valid_rows
                .iter()
                .map(|row| (row.name.clone(), row.instore_code.clone()))
                .collect();
            assert_eq!(rows[0], ("合成 JAN の品".to_string(), None), "{name}");
            let issued: Vec<String> = rows[1..]
                .iter()
                .map(|(_, code)| code.clone().unwrap())
                .collect();
            assert!(
                !issued.contains(&first_issued()),
                "{name}: 外部番号を飛ばす"
            );
            // CSVの確定: 準備済みの写しは、表示の番号のまま保存される（予約も同じ数）
            let saved = commit_import(&mut conn, preview.valid_rows, vec![], "").unwrap();
            assert_eq!(saved.created_count, 4, "{name}");
            let reservations: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM instore_code_reservations",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(reservations, 3, "{name}");
            prepared_numbers.push(issued);
        }
        assert_eq!(
            prepared_numbers[0], prepared_numbers[1],
            "文字コードで番号は変わらない"
        );

        // CSVの確定: 通常エラー混在は正常行だけ、要採番・番号衝突は確定不可（画面が preview の値で止める）
        let (_dir, conn) = setup_test_db();
        let errors = preview_import(&conn, &read(out, "products-errors.csv")).unwrap();
        assert_eq!((errors.valid_rows.len(), errors.error_rows.len()), (1, 1));
        assert!(errors.needs_number_lines.is_empty() && !errors.has_number_conflict);
        let needs = preview_import(&conn, &read(out, "products-utf8bom.csv")).unwrap();
        assert_eq!(needs.needs_number_lines, vec![3, 4, 5]);
        let conflict = preview_import(&conn, &read(out, "products-conflict.csv")).unwrap();
        assert!(conflict.has_number_conflict);
        // 同じ番号の 2 行は、両方の行が相手の行番号と欄を示す（30 §4.3、TD-1277）
        let names_other_row: Vec<(usize, bool)> = conflict
            .error_rows
            .iter()
            .map(|row| {
                let other = format!("{} 行目の「店内コード」と重なっています", 5 - row.line_no);
                (
                    row.line_no,
                    row.errors.iter().any(|error| error.contains(&other)),
                )
            })
            .collect();
        assert_eq!(names_other_row, [(2, true), (3, true)]);

        // CSVの確定（準備済み A＋B）: 登録済みの単独品 A の上書きと、同じ元JAN で商品コードが空の B。
        // 準備した写しを確定すると、A の履歴を保ち、両品の表示の番号と保存の番号が一致する
        let (_dir, mut conn) = setup_test_db();
        let a = register_a(&mut conn);
        let data = tempfile::tempdir().unwrap();
        let prepared =
            prepare_instore_code_csv(&mut conn, data.path(), &read(out, "products-ab.csv"), "")
                .unwrap();
        let copy = read_prepared_instore_csv(data.path(), &prepared.file_name, None).unwrap();
        let preview = preview_import(&conn, &copy).unwrap();
        assert!(preview.needs_number_lines.is_empty() && !preview.has_number_conflict);
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        assert_eq!(
            (preview.duplicate_rows.len(), preview.valid_rows.len()),
            (1, 1)
        );
        let a_row = preview.duplicate_rows[0].import_row.clone();
        assert_eq!(a_row.product_code, a);
        let b = preview.valid_rows[0].product_code.clone();
        let shown = [
            a_row.instore_code.clone().unwrap(),
            preview.valid_rows[0].instore_code.clone().unwrap(),
        ];
        assert_ne!(shown[0], shown[1]);
        let mut rows = preview.valid_rows;
        rows.push(a_row);
        let saved = commit_import(&mut conn, rows, vec![a.clone()], "").unwrap();
        assert_eq!((saved.created_count, saved.updated_count), (1, 1));
        let saved_number = |key: &str| -> String {
            conn.query_row(
                "SELECT instore_code FROM products WHERE product_code = ?1",
                [key],
                |row| row.get(0),
            )
            .unwrap()
        };
        assert_eq!([saved_number(&a), saved_number(&b)], shown);
        let history: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM inventory_movements WHERE product_code = ?1",
                [&a],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(history, 1, "上書きの後も A の履歴が残る");

        assert_prepare_conflicts(out);

        let backup = backup_file(out);
        // 復元の後に直す品（`## L3` の復元の 3 行の操作の列）: 復元の前の DB で `products-utf8bom.csv` を準備してから
        // （確定しない）控えを戻すと 7 件。控えの後の品 2（元JAN のある色と、無い品）、準備だけの予約 3（復元の前の値なし）、
        // 予約なしの品 1（前回の一覧の残り）と、下の JAN を入れ直す品 1
        let work = tempfile::tempdir().unwrap();
        let db_path = work.path().join("inventory.db");
        std::fs::copy(out.join("instore-current").join("inventory.db"), &db_path).unwrap();
        let mut current = crate::db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        let data = tempfile::tempdir().unwrap();
        let csv = read(out, "products-utf8bom.csv");
        prepare_instore_code_csv(&mut current, data.path(), &csv, "").unwrap();
        let restore = |conn: DbConnection, db_path: &Path| {
            crate::mnt::backup::restore_backup(
                conn,
                &backup,
                db_path,
                crate::biz::instore_code::allows_pair,
            )
            .unwrap()
        };
        let setting = |conn: &DbConnection, key: &str| {
            crate::db::system_repo::get_setting(conn, key).unwrap()
        };
        let set = |conn: &DbConnection, key: &str, value: &str| {
            crate::db::system_repo::upsert_setting(conn, key, value).unwrap()
        };
        // 一覧から外す（画面の「対応したので一覧から外す」と同じ保存: 残す行だけを書く）
        let keep = |conn: &DbConnection, rows: Vec<&RestoreMissingProduct>| {
            set(
                conn,
                "restore_missing_products",
                &serde_json::to_string(&rows).unwrap(),
            )
        };
        // 戻し直しで引き継ぐ組の比べ方: 商品キー・店内コード・予約の有無（行の全体は比べない。登録し直した品は 1 組が変わる）
        let pairs = |rows: &[RestoreMissingProduct]| -> Vec<(String, String, bool)> {
            rows.iter()
                .map(|row| {
                    (
                        row.product_code.clone(),
                        row.instore_code.clone(),
                        row.has_reservation,
                    )
                })
                .collect()
        };
        let (restored, result) = restore(current, &db_path);
        assert!(!result.used_backup_allocation, "同じ PC の採番表を引き継ぐ");
        let missing: Vec<(Option<&str>, bool)> = result
            .missing_products
            .iter()
            .map(|missing| {
                (
                    missing
                        .previous
                        .as_ref()
                        .map(|previous| previous.name.as_str()),
                    missing.has_reservation,
                )
            })
            .collect();
        assert_eq!(
            missing,
            [
                (Some(AFTER_BACKUP_COLOR_NAME), true),
                (Some(AFTER_BACKUP_NAME), true),
                (None, true),
                (None, true),
                (None, true),
                (Some(UNRESERVED_NAME), false),
            ]
        );
        // 復元の前の値の 1 組（43 §43.9）: 再登録の画面に入る値（51 §7.5 Create 2a）と、一覧が出す値（68 §68.4）。
        // 控えの後の品は、復元の前の DB で廃番・要再確認（範囲 0〜5 個、代表の値 0）
        let plain = |name: &str, department_name: &str| RestorePreviousProduct {
            name: name.to_string(),
            jan_code: None,
            department_name: department_name.to_string(),
            supplier_name: None,
            selling_price: 500,
            cost_price_centi: 300,
            tax_rate: ProductTaxRate::Rate10,
            stock_unit: ProductStockUnit::Pcs,
            stock_quantity: 0,
            stock_range: None,
            maker_code: None,
            pos_stock_sync: true,
            is_discontinued: false,
        };
        let color_previous = RestorePreviousProduct {
            jan_code: Some(jan(3)),
            supplier_name: Some(AFTER_BACKUP_SUPPLIER_NAME.to_string()),
            selling_price: 1200,
            cost_price_centi: 80_000,
            stock_quantity: 7,
            maker_code: Some("L3-MK-1".to_string()),
            ..plain(AFTER_BACKUP_COLOR_NAME, "その他小物")
        };
        let after_backup_previous = RestorePreviousProduct {
            stock_range: Some(RestorePreviousStockRange { low: 0, high: 5 }),
            is_discontinued: true,
            ..plain(AFTER_BACKUP_NAME, "その他小物")
        };
        let unreserved_previous = plain(UNRESERVED_NAME, "ヘア雑貨");
        let previous_of = |rows: &[RestoreMissingProduct], product_code: &str| {
            rows.iter()
                .find(|row| row.product_code == product_code)
                .and_then(|row| row.previous.clone())
        };
        let [color_key, after_backup_key, unreserved_key] =
            [0, 1, 5].map(|index| result.missing_products[index].product_code.clone());
        assert_eq!(
            [&color_key, &after_backup_key, &unreserved_key]
                .map(|key| previous_of(&result.missing_products, key)),
            [
                Some(color_previous.clone()),
                Some(after_backup_previous.clone()),
                Some(unreserved_previous.clone())
            ]
        );
        // 一覧の先頭の項目（控えより後の売上の取込み）の印: 戻した控えの作成日時（規約どおりの名前の控えなので日時）
        assert!(
            chrono::NaiveDateTime::parse_from_str(&result.backup_created_at, "%Y-%m-%d %H:%M:%S")
                .is_ok(),
            "{}",
            result.backup_created_at
        );
        assert_eq!(
            setting(&restored, SALES_REIMPORT_SINCE_KEY).as_ref(),
            Some(&result.backup_created_at)
        );
        // JAN を入れ直す品: 控えの元JAN は、控えの後の品に発番した番号。復元は元JAN を空にして一覧に残し、
        // 商品 CSV（`products-fix-jan.csv`）の上書きで JAN が入る（画面の一覧は、JAN が入った品を出さない。68 §68.4）
        let cleared: Vec<(&str, &str, Option<&str>)> = result
            .jan_cleared_products
            .iter()
            .map(|entry| {
                (
                    entry.name.as_str(),
                    entry.number.as_str(),
                    entry.holder_name.as_deref(),
                )
            })
            .collect();
        let number = after_backup_issued();
        assert_eq!(
            cleared,
            [(FIX_JAN_NAME, number.as_str(), Some(AFTER_BACKUP_NAME))]
        );
        // 番号の発行先（控えの後の品）は控えに無い。登録し直すまで、その番号の照会は予約を残して商品を渡さない
        // （発行先が控えに居る試行は restore_assignment の試験。71 §71.7 手順 6a の 6）
        assert!(matches!(
            find_products_by_sales_number(&restored, &number).unwrap(),
            SalesNumberLookup::Refused(refusal)
                if refusal.reason == AssignmentRefusalReason::ProductMissing
        ));
        // 一覧から外した項目（先頭の項目、準備だけの 1 件、JAN を入れ直す品）は、同じ控えを戻し直すと再び出て、同じ 7 件に戻る
        // （外すのは一覧の保存だけで、予約と控えの元JAN は残る。先頭の項目は復元のたびに出る。68 §68.4）
        set(&restored, SALES_REIMPORT_SINCE_KEY, "");
        keep(
            &restored,
            result
                .missing_products
                .iter()
                .filter(|missing| missing.product_code != "L3C-RED")
                .collect(),
        );
        set(&restored, "restore_jan_cleared_products", "[]");
        let (mut restored, again) = restore(restored, &db_path);
        // まだ登録し直していないので、復元の前の値の 1 組も前回の一覧から保つ
        assert_eq!(again, result);
        assert_eq!(
            setting(&restored, SALES_REIMPORT_SINCE_KEY).as_ref(),
            Some(&again.backup_created_at)
        );
        // 準備だけの予約は、CSV の商品コード（空の行は発番した店内コード）が商品キーになる
        let prepared_keys: Vec<(&str, bool)> = again.missing_products[2..5]
            .iter()
            .map(|missing| {
                (
                    missing.product_code.as_str(),
                    missing.product_code == missing.instore_code,
                )
            })
            .collect();
        assert_eq!(
            prepared_keys[1..],
            [("L3C-RED", false), ("L3C-BLUE", false)]
        );
        assert!(prepared_keys[0].1);
        // 準備だけの 3 件を外す（予約は残る）
        keep(
            &restored,
            again
                .missing_products
                .iter()
                .filter(|missing| missing.previous.is_some())
                .collect(),
        );
        // 登録の要求は、復元の前の値の 1 組から作る（51 §7.5 Create 2a が欄に入れる値。部門と取引先は名前で引き、
        // 戻したデータに無い取引先は画面と同じく足してから選ぶ。廃番の印は要求に無い）
        let request_from = |conn: &DbConnection, previous: &RestorePreviousProduct| {
            let department_id = conn
                .query_row(
                    "SELECT id FROM departments WHERE name = ?1",
                    [&previous.department_name],
                    |row| row.get(0),
                )
                .unwrap();
            let supplier_id = previous
                .supplier_name
                .clone()
                .map(|name| create_supplier(conn, name).unwrap().id);
            ProductCreateRequest {
                name: previous.name.clone(),
                jan_code: previous.jan_code.clone(),
                department_id,
                supplier_id,
                selling_price: previous.selling_price,
                cost_price_centi: previous.cost_price_centi,
                tax_rate: previous.tax_rate,
                stock_unit: previous.stock_unit,
                initial_stock: previous.stock_quantity,
                maker_code: previous.maker_code.clone(),
                pos_stock_sync: previous.pos_stock_sync,
                ..default_create_request()
            }
        };
        let movement_count = |conn: &DbConnection, product_code: &str| -> i64 {
            conn.query_row(
                "SELECT COUNT(*) FROM inventory_movements WHERE product_code = ?1",
                [product_code],
                |row| row.get(0),
            )
            .unwrap()
        };
        // 予約ありの 2 品は、同じキー・番号のまま登録し直せる。元JAN のある色は元JAN を引き継ぐ（51 §7.5）。
        // 元JAN の無い品の番号は、復元が JAN を入れ直す品の元JAN から外した番号（71 §71.7 手順 6a の 6）。
        // 作られる在庫の記録は通常の登録と同じ（初期在庫が 0 より大きい品に 1 件、0 の品に 0 件。TD-1285）
        for (missing, movements) in again.missing_products[..2].iter().zip([1, 0]) {
            let request = ProductCreateRequest {
                reregister: Some(ProductReregisterTarget {
                    product_code: missing.product_code.clone(),
                    instore_code: missing.instore_code.clone(),
                }),
                ..request_from(&restored, missing.previous.as_ref().unwrap())
            };
            let reregistered = create_product(&mut restored, request).unwrap();
            assert_eq!(
                (reregistered.product_code, reregistered.instore_code),
                (
                    missing.product_code.clone(),
                    Some(missing.instore_code.clone())
                )
            );
            assert_eq!(movement_count(&restored, &missing.product_code), movements);
        }
        let fix_jan = |conn: &DbConnection| -> Option<String> {
            conn.query_row(
                "SELECT jan_code FROM products WHERE product_code = ?1",
                [jan(7)],
                |row| row.get(0),
            )
            .unwrap()
        };
        assert_eq!(fix_jan(&restored), None);
        overwrite_fix_jan(&mut restored, &read(out, "products-fix-jan.csv"));
        assert_eq!(fix_jan(&restored), Some(jan(7)));
        // ここから道を分ける（同じ状態の写しを作って、別々に戻し直す）
        let fork = |conn: &DbConnection, name: &str| {
            let path = work.path().join(name);
            conn.execute("VACUUM INTO ?1", [path.to_str().unwrap()])
                .unwrap();
            let conn = crate::db::open_existing_database(path.to_str().unwrap()).unwrap();
            (conn, path)
        };
        let without_old_row = |rows: &[RestoreMissingProduct]| -> Vec<RestoreMissingProduct> {
            rows.iter()
                .filter(|missing| missing.product_code != unreserved_key)
                .cloned()
                .collect()
        };
        // 引き継ぐ組（通常の登録で入れ直していない行）: 予約ありの元の 2 品と、準備だけの予約 3 件
        let carried = pairs(&again.missing_products[..5]);
        // 登録し直してから戻し直した品の 1 組は、直近の商品の値（控えの後の品は、登録し直した後は表示中で要再確認でない）
        let reregistered_previous = RestorePreviousProduct {
            stock_range: None,
            is_discontinued: false,
            ..after_backup_previous.clone()
        };
        let assert_reregistered = |rows: &[RestoreMissingProduct], label: &str| {
            assert_eq!(
                [&color_key, &after_backup_key].map(|key| previous_of(rows, key)),
                [
                    Some(color_previous.clone()),
                    Some(reregistered_previous.clone())
                ],
                "{label}"
            );
        };

        // 道 A（予約の無い品を登録せずに外してから戻し直す）: その品だけが出ず 6 件（一覧にしか記録が無い。68 §68.4）。
        // JAN を入れ直す品は再び出て、同じ CSV でもう一度 JAN が入る
        let (unregistered, unregistered_path) = fork(&restored, "unregistered.db");
        keep(
            &unregistered,
            without_old_row(&again.missing_products).iter().collect(),
        );
        let (mut unregistered, third) = restore(unregistered, &unregistered_path);
        assert_eq!(pairs(&third.missing_products), carried);
        assert_reregistered(&third.missing_products, "道 A");
        assert_eq!(third.jan_cleared_products, again.jan_cleared_products);
        assert_eq!(fix_jan(&unregistered), None);
        overwrite_fix_jan(&mut unregistered, &read(out, "products-fix-jan.csv"));
        assert_eq!(fix_jan(&unregistered), Some(jan(7)));

        // 試行 1: 予約の無い品を、「くわしく見る」の復元の前の値で通常の商品登録に入れる（部門「ヘア雑貨」、元JAN なし、
        // 再登録の指定なし）。付く商品キーは前のキーと違う（採番表の次の仲間が 1006 で、前の番号の仲間は 1。68 UI-11b-D18 の限界 (a)）
        assert_eq!(unreserved_key, "2402000010016");
        let request = request_from(&restored, &unreserved_previous);
        let registered = create_product(&mut restored, request).unwrap();
        let new_key = registered.product_code.clone();
        assert_eq!(
            (new_key.as_str(), registered.instore_code.as_deref()),
            ("2402010060018", Some("2402010060018"))
        );
        // 通常の登録は一覧の行と結び付かない: 前のキーの商品は無いままで、項目は残る（使う人が外す）
        assert!(
            crate::db::product_repo::find_by_product_code(&restored, &unreserved_key)
                .unwrap()
                .is_none()
        );
        let new_row = (new_key.clone(), new_key.clone(), true);
        let old_row = (unreserved_key.clone(), unreserved_key.clone(), false);
        let sorted = |mut rows: Vec<(String, String, bool)>| {
            rows.sort();
            rows
        };

        // 道 B（前の行を外さずに戻し直す。外し忘れ）: 8 件。同じ品名の 2 項目が並ぶ（新しいキーの予約あり、前のキーの予約なし。
        // 68 UI-11b-D18 の限界 (c)）
        let (forgot, forgot_path) = fork(&restored, "forgot.db");
        let (_forgot, eighth) = restore(forgot, &forgot_path);
        assert_eq!(
            sorted(pairs(&eighth.missing_products)),
            sorted([carried.clone(), vec![new_row.clone(), old_row]].concat())
        );
        assert_eq!(
            eighth.missing_products.len() + eighth.jan_cleared_products.len(),
            8
        );
        assert_eq!(
            [&new_key, &unreserved_key].map(|key| previous_of(&eighth.missing_products, key)),
            [
                Some(unreserved_previous.clone()),
                Some(unreserved_previous.clone())
            ]
        );
        assert_reregistered(&eighth.missing_products, "道 B");

        // 試行 1 の続き → 試行 2: 前の行と先頭の項目を外してから戻し直すと 7 件（JAN を入れ直す品 1、準備だけの予約 3、
        // 予約ありの品 3。登録した品が新しいキーの予約ありで出て、外した前の番号の項目は出ない）。先頭の項目も再び出る
        let listed: Vec<RestoreMissingProduct> =
            serde_json::from_str(&setting(&restored, "restore_missing_products").unwrap()).unwrap();
        keep(&restored, without_old_row(&listed).iter().collect());
        set(&restored, SALES_REIMPORT_SINCE_KEY, "");
        let (mut restored, seventh) = restore(restored, &db_path);
        assert_eq!(
            sorted(pairs(&seventh.missing_products)),
            sorted([carried, vec![new_row]].concat())
        );
        assert_eq!(
            seventh.missing_products.len() + seventh.jan_cleared_products.len(),
            7
        );
        assert_eq!(
            previous_of(&seventh.missing_products, &new_key),
            Some(unreserved_previous)
        );
        assert_reregistered(&seventh.missing_products, "試行 2");
        assert_eq!(seventh.jan_cleared_products, again.jan_cleared_products);
        assert_eq!(
            setting(&restored, SALES_REIMPORT_SINCE_KEY).as_ref(),
            Some(&seventh.backup_created_at)
        );
        // JAN を入れ直す品は再び出て（JAN は再び空）、同じ CSV でもう一度 JAN が入る（L3 の「最後の 1 件を CSV で直す」試行）
        assert_eq!(fix_jan(&restored), None);
        overwrite_fix_jan(&mut restored, &read(out, "products-fix-jan.csv"));
        assert_eq!(fix_jan(&restored), Some(jan(7)));

        // 発番待ち: 新しい PC へ控えを戻すと待ちで始まり、基準の SD（締め 201）では解けず、後の締め（202）の照合で再開する
        let (dir, fresh) = setup_test_db();
        let (mut conn, result) = crate::mnt::backup::restore_backup(
            fresh,
            &backup,
            &dir.path().join("test.db"),
            crate::biz::instore_code::allows_pair,
        )
        .unwrap();
        assert!(result.used_backup_allocation && result.missing_products.is_empty());
        assert!(
            result.jan_cleared_products.is_empty(),
            "新しい PC には、その番号の予約が無い"
        );
        let numbered = |conn: &mut DbConnection| {
            create_product(
                conn,
                ProductCreateRequest {
                    department_id: 1,
                    ..default_create_request()
                },
            )
        };
        let waiting = |conn: &mut DbConnection| {
            let data = tempfile::tempdir().unwrap();
            let csv = read(out, "products-utf8bom.csv");
            matches!(numbered(conn), Err(BizError::InstoreIssueWait(_)))
                && matches!(
                    prepare_instore_code_csv(conn, data.path(), &csv, ""),
                    Err(BizError::InstoreIssueWait(_))
                )
        };
        assert!(waiting(&mut conn));
        refresh(&mut conn, out, "instore-sd-1", day);
        let setting = |conn: &DbConnection, key: &str| {
            crate::db::system_repo::get_setting(conn, key).unwrap()
        };
        assert_eq!(
            setting(&conn, "instore_issue_baseline"),
            Some(BASELINE_SETTLEMENT.to_string())
        );
        assert!(waiting(&mut conn), "基準の読取りでは新しい発番は 0 件");
        let (_, later) = refresh(&mut conn, out, "instore-sd-2", day);
        assert!(matches!(later, PluRegisterSnapshotRefresh::Refreshed(_)));
        assert_eq!(setting(&conn, "instore_issue_wait"), None);
        assert!(numbered(&mut conn).unwrap().instore_code.is_some());
    }

    #[test]
    fn test_l3_fixtures_req104_req907_instore_code_inputs_read_back() {
        // REQ-104・REQ-907 / packet 2026-12-10-instore-code-products-csv の `## L3`: 固定の T で作り、
        // 準備・取込み・復元・照合で読み戻すと、番号・履歴・予約・SD の締め回数が L3 の期待と合う
        let day = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();
        let dir = tempfile::tempdir().unwrap();
        write_instore_files(dir.path(), day);
        assert_instore_flow(dir.path(), day);
    }

    #[test]
    #[ignore = "INVENTORY_L3_DAY（YYYY-MM-DD）と INVENTORY_L3_OUT（出力の folder）を与えて手元で実行する"]
    fn write_instore_code_l3_fixtures() {
        // L3 の前に Coordinator が走らせる。T は L3 の日（Z004 の日付を未来にしない）
        let day = std::env::var("INVENTORY_L3_DAY").expect("INVENTORY_L3_DAY が未設定です");
        let day = NaiveDate::parse_from_str(&day, "%Y-%m-%d")
            .ok()
            .filter(|parsed| parsed.format("%Y-%m-%d").to_string() == day)
            .expect("INVENTORY_L3_DAY は YYYY-MM-DD で与えてください");
        let out = std::env::var_os("INVENTORY_L3_OUT").expect("INVENTORY_L3_OUT が未設定です");
        let out = Path::new(&out);
        write_instore_files(out, day);
        // 読み戻しは別の一時 folder の写しで行う（出力の folder を読むだけでも足りるが、同じ生成を確かめる）
        let check = tempfile::tempdir().unwrap();
        write_instore_files(check.path(), day);
        assert_instore_flow(check.path(), day);
        println!(
            "店内コードの①の L3 の入力物を {} に書きました（T = {day}。instore-csv・instore-backup・instore-current・instore-sd-1・instore-sd-2）",
            out.display()
        );
    }
}

/// ③ 売上・返品・棚卸しの店内コード対応の L3 の入力物（Plan Packet instore-code-sales（docs/plans、2026-12-16） の
/// `## L3` と S11。合成の値だけ）。品と番号と精算回数は固定で、日付だけを T から作る。元JAN と店内コードは検査数字が合う。
/// 在庫は、最初の 3 行（選ぶ行・結果と記録・取り消して選び直す）を `sales-db/inventory.db` の 1 つの新しい写しで続けて行い、
/// ほかの行はそれぞれ新しい写しから始めたときの値（下の読み戻しの試験が確かめる）。
///
/// | 品 | 品名 | 元JAN | 店内コード | 在庫連動 | 操作の前 | 単独の Z004 の後 | SD の一括の後 | 返品の保存の後 → 精算 304 の後 |
/// |---|---|---|---|---|---|---|---|---|
/// | L3S-RED | 合成 赤 | 4900000091014 | 2401091010011 | する | 10 | 9 | 8 | 10 → 11 |
/// | L3S-BLUE | 合成 青 | 4900000091014 | 2401091010028 | する | 10 | 9 | 10 | 10 → 10 |
/// | L3S-OWN | 合成 固有の紙 | なし | 2401091020010 | する | 10 | 9 | 10 | 10 → 10 |
/// | L3S-SOLO | 合成 単独JAN | 4900000091021 | なし | する | 10 | 9 | 8 | 10 → 10 |
/// | L3S-MIS | 合成 割当の合わない品 | なし | 2401091030019（予約を消した） | する | 10 | 10 | 10 | 10 → 10 |
/// | L3S-NOSYNC | 合成 連動しない品 | 4900000091038 | なし | しない | 10 | 10 | 10 | 11 → 11 |
/// | L3S-MEM-A | 合成 仲間A | 4900000091045 | 2401091040018 | する | 10 | 10 | 10 | 10 → 10 |
/// | L3S-MEM-B | 合成 仲間B | 4900000091045 | なし | する | 10 | 10 | 10 | 10 → 10 |
/// | L3S-STOCK | 合成 写しのずれ | 4900000091052 | なし | する | 写し 12（記録は 10） | 12 | 12 | 12 → 12 |
///
/// 単独の Z004 は精算 301（T）の `sales-z004/Z004_L3S_0301.CSV`。行は固有の店内コード・単独JAN・共有の元JAN 2 行・
/// 割当の合わない番号の順。1 回目（共有の 1 行目に青、2 行目に「この行は決められない」）の後は青 9・赤 10・固有 9・
/// 単独 9 で、取り消すと全部 10 に戻る。表の値は取り消して選び直した（1 行目に青、2 行目に赤）後。
/// SD の一括は `sales-sd/`（日報の束〈T−1、精算 0299〉、Z004 の精算 298 と 299〈どちらも T−1 の同じ精算日で、file 名の
/// 接尾字が空白の `Z004_{日} .CSV` と `A` の `Z004_{日}A.CSV`〉。どちらも共有の元JAN 1 行と単独JAN 1 行、EJ 1 本）で、
/// どちらの Z004 も共有の行に赤を選ぶ。返品は赤と連動しない品の戻りを 1 件ずつ「読んだ」で
/// 保存し、続けて `sales-returns-z004/Z004_L3S_0304.CSV`（精算 304、T。赤の店内コードの負の行）を取り込む。
/// 棚卸しと整合性チェックは在庫を動かさない
///
/// 読み戻しに BIZ の取込み・返品・棚卸し・整合性を使うので cfg(test) の module に置く（`sd_bulk` と同じ理由）
#[cfg(test)]
mod instore_sales {
    use super::cp932;
    use super::sd_bulk::{ej_name, ej_records, put, put_bundle, sd_root};
    use crate::biz::csv_import_service::test_support::{
        choose, create_test_product_with_jan, stock_copy, undecidable,
        LAYOUT_A_FIRST_DATA_LINE as L,
    };
    use crate::biz::csv_import_service::{
        commit_csv_import, get_csv_import_record, parse_and_validate, rollback_csv_import,
        CachedPreview, CommitRequest, CsvImportErrorType, CsvParseAndValidateRequest, RowAnswer,
    };
    use crate::biz::daily_report_import_service::{
        commit_register_sd_bulk_import, scan_register_sd_daily_reports, DailyReportSdSelection,
        FileAnswers, RegisterSdBulkOutcome,
    };
    use crate::biz::instore_code::{reserve_for_test, AllocationCause};
    use crate::biz::integrity_service::run_integrity_check;
    use crate::biz::inventory_service::{create_return, ReturnCreateRequest, ReturnItemInput};
    use crate::biz::stocktake_service::{
        find_stocktake_item, start_stocktake, StocktakeItemLookup, StocktakeItemQuery,
    };
    use crate::db::return_repo::{ReturnDirection, ReturnExchangeType};
    use crate::db::sales_repo::CsvImportStatus;
    use crate::db::test_support::setup_test_db;
    use crate::db::DbConnection;
    use crate::io::ej_parser::synthetic::file as ej_bytes;
    use chrono::{Days, NaiveDate};
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    const SHARED: &str = "4900000091014";
    const SOLO: &str = "4900000091021";
    const OUTPUTS: [&str; 4] = ["sales-db", "sales-z004", "sales-sd", "sales-returns-z004"];

    struct Codes {
        red: String,
        own: String,
        mis: String,
    }

    fn date(day: NaiveDate, back: u64) -> NaiveDate {
        day - Days::new(back)
    }

    fn z004(settlement_no: i64, on: NaiveDate, rows: &[(&str, &str, i32, i32)]) -> Vec<u8> {
        let mut lines = vec![
            "\"マシンNo.   \",\"0001\"".to_string(),
            "\"ファイル    \",\"Z004\"".to_string(),
            format!("\"精算回数    \",\"{settlement_no:04}\""),
            format!("\"日付        \",\"{}\"", on.format("%Y-%m-%d")),
            "\"時刻        \",\"20:00\"".to_string(),
            String::new(),
            "\"レコード    \",\"ｽｷｬﾆﾝｸﾞｺｰﾄﾞ \",\"キャラクター\",\"個数        \",\"金額        \""
                .to_string(),
        ];
        for (index, (number, name, quantity, amount)) in rows.iter().enumerate() {
            lines.push(format!(
                "\"{}\",\"{number}\",\"{name}\",\"{quantity}\",\"{amount}\"",
                index + 1
            ));
        }
        cp932(&lines)
    }

    /// 上の表の品の DB を作る
    fn seeded(conn: &DbConnection, day: NaiveDate) -> Codes {
        let product = |code: &str, name: &str, jan: Option<&str>, linked: bool| {
            create_test_product_with_jan(conn, code, jan.unwrap_or("4999999999999"), 10, linked);
            conn.execute(
                "UPDATE products SET name = ?2, jan_code = ?3, created_at = ?4 WHERE product_code = ?1",
                rusqlite::params![
                    code,
                    name,
                    jan,
                    format!("{}T09:00:00", date(day, 30).format("%Y-%m-%d"))
                ],
            )
            .unwrap();
        };
        product("L3S-RED", "合成 赤", Some(SHARED), true);
        product("L3S-BLUE", "合成 青", Some(SHARED), true);
        product("L3S-OWN", "合成 固有の紙", None, true);
        product("L3S-SOLO", "合成 単独JAN", Some(SOLO), true);
        product("L3S-MIS", "合成 割当の合わない品", None, true);
        product(
            "L3S-NOSYNC",
            "合成 連動しない品",
            Some("4900000091038"),
            false,
        );
        product("L3S-MEM-A", "合成 仲間A", Some("4900000091045"), true);
        product("L3S-MEM-B", "合成 仲間B", Some("4900000091045"), true);
        product("L3S-STOCK", "合成 写しのずれ", Some("4900000091052"), true);
        let red = reserve_for_test(conn, "L3S-RED", 1, 9101, 1);
        reserve_for_test(conn, "L3S-BLUE", 1, 9101, 2);
        let own = reserve_for_test(conn, "L3S-OWN", 1, 9102, 1);
        let mis = reserve_for_test(conn, "L3S-MIS", 1, 9103, 1);
        reserve_for_test(conn, "L3S-MEM-A", 1, 9104, 1);
        conn.execute(
            "DELETE FROM instore_code_reservations WHERE product_code = 'L3S-MIS'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE products SET stock_quantity = 12 WHERE product_code = 'L3S-STOCK'",
            [],
        )
        .unwrap();
        Codes { red, own, mis }
    }

    fn sales_rows(codes: &Codes) -> Vec<(&str, &str, i32, i32)> {
        vec![
            (codes.own.as_str(), "固有", 1, 300),
            (SOLO, "単独", 1, 200),
            (SHARED, "共有1", 1, 500),
            (SHARED, "共有2", 1, 500),
            (codes.mis.as_str(), "割当不一致", 1, 100),
        ]
    }

    fn write_sales_files(out: &Path, day: NaiveDate) {
        for folder in OUTPUTS {
            assert!(!out.join(folder).exists(), "{folder} が既にあります");
        }
        let (_dir, conn) = setup_test_db();
        let codes = seeded(&conn, day);
        let db = out.join("sales-db");
        std::fs::create_dir_all(&db).unwrap();
        conn.execute(
            "VACUUM INTO ?1",
            [db.join("inventory.db").to_str().unwrap()],
        )
        .unwrap();
        let z = out.join("sales-z004");
        std::fs::create_dir_all(&z).unwrap();
        std::fs::write(
            z.join("Z004_L3S_0301.CSV"),
            z004(301, day, &sales_rows(&codes)),
        )
        .unwrap();
        let root = sd_root(&out.join("sales-sd"));
        put_bundle(&root, day, (-1, "0299", ' '));
        // 同じ精算日の別の精算（SPEC-STK-CNT-D4）を、L3 で見出しと結果の行から見分ける
        let on = date(day, 1);
        for (suffix, settlement) in [(' ', 298), ('A', 299)] {
            put(
                &root,
                &format!(
                    "XZ\\{}\\Z004_{}{suffix}.CSV",
                    on.format("%Y\\%m"),
                    on.format("%d")
                ),
                &z004(
                    settlement,
                    on,
                    &[(SHARED, "共有", 1, 500), (SOLO, "単独", 1, 200)],
                ),
            );
        }
        put(
            &root,
            &format!("XZ_BKUP\\{}", ej_name(date(day, 1), Some(1))),
            &ej_bytes(&ej_records(date(day, 1), 101..=102)),
        );
        let returns = out.join("sales-returns-z004");
        std::fs::create_dir_all(&returns).unwrap();
        std::fs::write(
            returns.join("Z004_L3S_0304.CSV"),
            z004(304, day, &[(codes.red.as_str(), "赤の返品", -1, -500)]),
        )
        .unwrap();
    }

    /// 作った DB の新しい写しを開く（L3 の最初の 3 行は 1 つの写しで続け、ほかの行はそれぞれ新しい写し）
    fn open_copy(out: &Path, work: &Path, name: &str) -> DbConnection {
        let path = work.join(format!("{name}.db"));
        std::fs::copy(out.join("sales-db/inventory.db"), &path).unwrap();
        crate::db::init_database(path.to_str().unwrap()).unwrap()
    }

    fn stock(conn: &DbConnection, code: &str) -> i64 {
        stock_copy(conn, code).0
    }

    fn stocks<const N: usize>(conn: &DbConnection, codes: [&str; N]) -> [i64; N] {
        codes.map(|code| stock(conn, code))
    }

    /// 上の doc comment の表の順の在庫（表の列の値を試験が確かめる）
    fn table_stocks(conn: &DbConnection) -> [i64; 9] {
        stocks(
            conn,
            [
                "L3S-RED",
                "L3S-BLUE",
                "L3S-OWN",
                "L3S-SOLO",
                "L3S-MIS",
                "L3S-NOSYNC",
                "L3S-MEM-A",
                "L3S-MEM-B",
                "L3S-STOCK",
            ],
        )
    }

    fn commit_file(
        conn: &mut DbConnection,
        bytes: Vec<u8>,
        answers: Vec<RowAnswer>,
        today: &str,
    ) -> crate::biz::csv_import_service::ImportResult {
        let parsed = parse_and_validate(
            conn,
            CsvParseAndValidateRequest {
                file_bytes: bytes,
                filename: "Z004.CSV".into(),
                today: today.into(),
            },
        )
        .unwrap();
        commit_csv_import(
            conn,
            CommitRequest {
                cached_data: CachedPreview {
                    created_at: Instant::now(),
                    matched_rows: parsed.matched_rows,
                    error_rows: parsed.error_rows,
                    preview_data: parsed.preview_data,
                    settlement: parsed.settlement,
                },
                answers,
                today: today.into(),
            },
        )
        .unwrap()
    }

    fn assert_sales_flow(out: &Path, day: NaiveDate) {
        let work = tempfile::tempdir().unwrap();
        let today = day.format("%Y-%m-%d").to_string();
        // Z004 は CP932・CRLF で、精算回数とマシンNo. を持つ
        let sales = std::fs::read(out.join("sales-z004/Z004_L3S_0301.CSV")).unwrap();
        assert!(!encoding_rs::SHIFT_JIS.decode(&sales).2 && sales.windows(2).any(|w| w == b"\r\n"));
        let meta = crate::io::z004_parser::parse_z004(&sales)
            .unwrap()
            .settlement_metadata
            .unwrap();
        assert_eq!(
            (meta.machine_no.as_deref(), meta.settlement_no.as_deref()),
            (Some("0001"), Some("0301"))
        );

        // 選ぶ行 → 取込みの結果と記録 → 取り消して選び直す
        let mut conn = open_copy(out, work.path(), "sales");
        let preview = parse_and_validate(
            &conn,
            CsvParseAndValidateRequest {
                file_bytes: sales.clone(),
                filename: "Z004.CSV".into(),
                today: today.clone(),
            },
        )
        .unwrap();
        let unresolved: Vec<(usize, Vec<String>)> = preview
            .preview_data
            .unresolved_rows
            .iter()
            .map(|row| {
                (
                    row.line_no,
                    row.candidates.iter().map(|c| c.name.clone()).collect(),
                )
            })
            .collect();
        let pair = vec!["合成 青".to_string(), "合成 赤".to_string()];
        assert_eq!(unresolved, [(L + 2, pair.clone()), (L + 3, pair)]);
        let first = commit_file(
            &mut conn,
            sales.clone(),
            vec![choose(L + 2, "L3S-BLUE"), undecidable(L + 3)],
            &today,
        );
        assert_eq!(first.status, CsvImportStatus::CompletedPartial);
        assert_eq!(
            stocks(&conn, ["L3S-BLUE", "L3S-RED", "L3S-OWN", "L3S-SOLO"]),
            [9, 10, 9, 9]
        );
        let errors: Vec<(CsvImportErrorType, String)> =
            get_csv_import_record(&conn, first.csv_import_id)
                .unwrap()
                .error_rows
                .into_iter()
                .map(|row| (row.error_type, row.error_message))
                .collect();
        assert_eq!(errors[0].0, CsvImportErrorType::Undecidable);
        assert_eq!(errors[1].0, CsvImportErrorType::AssignmentMismatch);
        assert!(
            errors[1].1.contains("合成 割当の合わない品"),
            "{}",
            errors[1].1
        );
        rollback_csv_import(&mut conn, first.csv_import_id).unwrap();
        assert_eq!(
            stocks(&conn, ["L3S-BLUE", "L3S-RED", "L3S-OWN", "L3S-SOLO"]),
            [10; 4]
        );
        commit_file(
            &mut conn,
            sales,
            vec![choose(L + 2, "L3S-BLUE"), choose(L + 3, "L3S-RED")],
            &today,
        );
        assert_eq!(table_stocks(&conn), [9, 9, 9, 9, 10, 10, 10, 10, 12]);

        // SD の一括取込み: 同じ精算日の 2 本の選ぶ行が SD の中の相対パスで分かれ、日報 → Z004 → EJ の順で入る
        let mut conn = open_copy(out, work.path(), "sd");
        let scan = scan_register_sd_daily_reports(
            &conn,
            DailyReportSdSelection::Selected(out.join("sales-sd")),
            day,
            None,
        )
        .unwrap();
        let files: Vec<(&str, &str)> = scan
            .scan
            .z004_unresolved
            .iter()
            .map(|f| (f.settlement_date.as_str(), f.sd_relative_path.as_str()))
            .collect();
        let on = date(day, 1);
        let (sd_date, folder, dd) = (
            on.format("%Y-%m-%d").to_string(),
            on.format("XZ\\%Y\\%m").to_string(),
            on.format("%d").to_string(),
        );
        assert_eq!(
            files,
            [
                (
                    sd_date.as_str(),
                    format!("{folder}\\Z004_{dd} .CSV").as_str()
                ),
                (
                    sd_date.as_str(),
                    format!("{folder}\\Z004_{dd}A.CSV").as_str()
                ),
            ]
        );
        let answers: Vec<FileAnswers> = scan
            .scan
            .z004_unresolved
            .iter()
            .map(|file| FileAnswers {
                file_hash: file.file_hash.clone(),
                answers: vec![choose(L, "L3S-RED")],
            })
            .collect();
        let bulk = commit_register_sd_bulk_import(
            &mut conn,
            &scan.snapshot,
            &answers,
            &work.path().join("app"),
            day,
        )
        .unwrap();
        let kinds: Vec<&str> = bulk
            .items
            .iter()
            .map(|item| match item.outcome {
                RegisterSdBulkOutcome::ImportedDailyReport(_) => "daily",
                RegisterSdBulkOutcome::ImportedZ004(_) => "z004",
                RegisterSdBulkOutcome::ImportedEj(_) => "ej",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, ["daily", "z004", "z004", "ej"]);
        assert_eq!(table_stocks(&conn), [8, 10, 10, 8, 10, 10, 10, 10, 12]);

        // 棚卸し: 固有の番号は明細、共有の元JAN は赤と青の候補、割当の合わない番号は理由
        let mut conn = open_copy(out, work.path(), "stocktake");
        let instore = |code: &str| {
            crate::db::product_repo::find_by_product_code(&conn, code)
                .unwrap()
                .unwrap()
                .product
                .instore_code
                .unwrap_or_default()
        };
        // 上の doc comment の表の店内コード（L3 で検索欄へ入れる 13 桁）
        assert_eq!(
            ["L3S-RED", "L3S-BLUE", "L3S-OWN", "L3S-MIS", "L3S-MEM-A"].map(instore),
            [
                "2401091010011",
                "2401091010028",
                "2401091020010",
                "2401091030019",
                "2401091040018"
            ]
        );
        let codes = Codes {
            red: String::new(),
            own: instore("L3S-OWN"),
            mis: instore("L3S-MIS"),
        };
        let st = start_stocktake(&mut conn).unwrap().stocktake_id;
        let find = |number: &str| {
            find_stocktake_item(
                &conn,
                st,
                &StocktakeItemQuery::Number {
                    number: number.into(),
                },
            )
            .unwrap()
        };
        assert!(
            matches!(find(&codes.own), StocktakeItemLookup::Item { item } if item.product_code == "L3S-OWN")
        );
        assert!(
            matches!(find(SHARED), StocktakeItemLookup::Candidates { candidates } if candidates.len() == 2)
        );
        assert!(
            matches!(find(&codes.mis), StocktakeItemLookup::Refused { issue } if issue.cause == AllocationCause::ReservationMissing)
        );

        // 返品・交換: 赤は保存では 10 個のまま、Z004 の取込みで 11 個。連動しない品は保存で動く
        let mut conn = open_copy(out, work.path(), "returns");
        let result = create_return(
            &mut conn,
            ReturnCreateRequest {
                idempotency_key: "l3s-return".into(),
                return_type: ReturnExchangeType::Return,
                return_date: today.clone(),
                receipt_image_path: None,
                note: None,
                items: ["L3S-RED", "L3S-NOSYNC"]
                    .map(|code| ReturnItemInput {
                        product_code: code.into(),
                        direction: ReturnDirection::In,
                        quantity: 1,
                        register_processed: true,
                    })
                    .to_vec(),
            },
        )
        .unwrap();
        assert_eq!(result.stock_applied_lines.len(), 1);
        assert_eq!(table_stocks(&conn), [10, 10, 10, 10, 10, 11, 10, 10, 12]);
        let returned = std::fs::read(out.join("sales-returns-z004/Z004_L3S_0304.CSV")).unwrap();
        commit_file(&mut conn, returned, Vec::new(), &today);
        assert_eq!(table_stocks(&conn), [11, 10, 10, 10, 10, 11, 10, 10, 12]);

        // 整合性チェック: 正しい共有の群は出さず、店内コードの無い仲間と割当の合わない品を出す。写しのずれは差異の一覧
        let conn = open_copy(out, work.path(), "integrity");
        let result = run_integrity_check(&conn).unwrap();
        let issues: Vec<(&str, AllocationCause)> = result
            .allocation_issues
            .iter()
            .map(|issue| (issue.product_code.as_str(), issue.cause))
            .collect();
        assert!(issues.contains(&("L3S-MEM-B", AllocationCause::InstoreCodeMissing)));
        assert!(issues.contains(&("L3S-MIS", AllocationCause::ReservationMissing)));
        assert!(!issues
            .iter()
            .any(|(code, _)| ["L3S-RED", "L3S-BLUE", "L3S-SOLO"].contains(code)));
        assert_eq!(
            result
                .mismatches
                .iter()
                .map(|m| m.product_code.as_str())
                .collect::<Vec<_>>(),
            ["L3S-STOCK"]
        );
    }

    #[test]
    fn test_l3_fixtures_req401_instore_sales_inputs_read_back() {
        // REQ-401・REQ-202・REQ-205・REQ-904 / packet 2026-12-16-instore-code-sales の `## L3` と S11: 固定の T で作り、
        // 選ぶ行・付く品・在庫の数の前後・行エラーの種別が L3 の表の期待と合うことを読み戻して確かめる
        let day = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();
        // 合成の元JAN は検査数字が合う（L3 で手で入れても JAN の検証を通る）
        for jan in [
            SHARED,
            SOLO,
            "4900000091038",
            "4900000091045",
            "4900000091052",
        ] {
            assert!(
                crate::biz::instore_code::is_valid_sales_number(jan),
                "{jan}"
            );
        }
        let dir = tempfile::tempdir().unwrap();
        write_sales_files(dir.path(), day);
        assert_sales_flow(dir.path(), day);
    }

    #[test]
    #[ignore = "INVENTORY_L3_DAY（YYYY-MM-DD）と INVENTORY_L3_OUT（出力の folder）を与えて手元で実行する"]
    fn write_instore_sales_l3_fixtures() {
        let day = std::env::var("INVENTORY_L3_DAY").expect("INVENTORY_L3_DAY が未設定です");
        let day = NaiveDate::parse_from_str(&day, "%Y-%m-%d")
            .ok()
            .filter(|parsed| parsed.format("%Y-%m-%d").to_string() == day)
            .expect("INVENTORY_L3_DAY は YYYY-MM-DD で与えてください");
        let out = PathBuf::from(
            std::env::var_os("INVENTORY_L3_OUT").expect("INVENTORY_L3_OUT が未設定です"),
        );
        write_sales_files(&out, day);
        let check = tempfile::tempdir().unwrap();
        write_sales_files(check.path(), day);
        assert_sales_flow(check.path(), day);
        println!(
            "③ の L3 の入力物を {} に書きました（T = {day}。sales-db・sales-z004・sales-sd・sales-returns-z004）",
            out.display()
        );
    }
}
