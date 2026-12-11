//! L1: レイヤー依存ルール
//!
//! ARCHITECTURE.md のレイヤー間呼び出し原則を自動検証する。
//! UI → CMD → BIZ → IO の一方向のみ。各層が禁止された層に依存していないことを保証する。
//!
//! rust_arkitect は target/ 内の自動生成ファイルで panic するため不採用。
//! syn で use の各参照先と完全修飾パスを読み、依存関係を検査する。

use std::fs;
use std::path::{Path, PathBuf};

/// レイヤーごとの依存ルール定義
struct LayerRule {
    /// 検査対象のディレクトリ名（例: "db"）
    layer: &'static str,
    /// 依存を禁止するモジュール名のリスト
    forbidden: &'static [&'static str],
}

/// レイヤー依存ルールの例外
const LAYER_EXCEPTIONS: &[(&str, &str)] = &[];

/// ARCHITECTURE.md に基づくレイヤー依存ルール
///
/// IO層は db/ と io/ の2モジュールで構成:
///   db/ = IO-01（SQLiteデータアクセス層）
///   io/ = IO-02（Z004パーサー）, IO-04（PLUフォーマッター）等の純関数群
///
/// 許可方向: UI → CMD → BIZ → IO（db/ + io/）
///
/// db/  → biz, cmd, io への依存禁止
/// biz/ → cmd への依存禁止（db, io は IO層なので許可）
/// cmd/ → db, io への直接依存禁止（biz のみ許可）
/// io/  → biz, cmd, db への依存禁止（純関数層）
/// mnt/ → biz, cmd への依存禁止（CMD が MNT を呼ぶ。BIZ の決まりが要るときは CMD が関数を渡す。71 §71.7）
const LAYER_RULES: &[LayerRule] = &[
    LayerRule {
        layer: "db",
        forbidden: &["biz", "cmd", "io"],
    },
    LayerRule {
        layer: "biz",
        forbidden: &["cmd"],
    },
    LayerRule {
        layer: "cmd",
        forbidden: &["db", "io"],
    },
    LayerRule {
        layer: "io",
        forbidden: &["biz", "cmd", "db"],
    },
    LayerRule {
        layer: "mnt",
        forbidden: &["biz", "cmd"],
    },
];

/// 指定ディレクトリ配下の .rs ファイルを再帰的に列挙
fn collect_rs_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if !dir.exists() {
        return files;
    }
    for entry in fs::read_dir(dir).expect("ディレクトリ読み込み失敗") {
        let entry = entry.expect("エントリ読み込み失敗");
        let path = entry.path();
        if path.is_dir() {
            files.extend(collect_rs_files(&path));
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
    files
}

/// グループの各末端を（公開名、参照先）に展開する。層の検査と直接再公開の検査で共用する。
fn use_paths(tree: &syn::UseTree, prefix: &str, paths: &mut Vec<(String, String)>) {
    use syn::UseTree;
    match tree {
        UseTree::Group(group) => {
            for item in &group.items {
                use_paths(item, prefix, paths);
            }
        }
        UseTree::Path(path) => use_paths(&path.tree, &format!("{prefix}{}::", path.ident), paths),
        UseTree::Name(name) => {
            paths.push((name.ident.to_string(), format!("{prefix}{}", name.ident)))
        }
        UseTree::Rename(rename) => paths.push((
            rename.rename.to_string(),
            format!("{prefix}{}", rename.ident),
        )),
        UseTree::Glob(_) => paths.push(("*".into(), format!("{prefix}*"))),
    }
}

fn find_forbidden_imports(file_path: &Path, forbidden: &[&str]) -> Vec<(String, String)> {
    use syn::visit::{self, Visit};
    struct Imports<'a> {
        forbidden: &'a [&'a str],
        violations: Vec<(String, String)>,
    }
    impl Imports<'_> {
        fn record(&mut self, path: String) {
            if let Some(module) = path
                .strip_prefix("crate::")
                .and_then(|p| p.split("::").next())
            {
                if self.forbidden.contains(&module) {
                    self.violations.push((module.to_string(), path));
                }
            }
        }
    }
    fn test_only(attrs: &[syn::Attribute]) -> bool {
        attrs.iter().any(|a| {
            a.path().is_ident("cfg") && a.parse_args::<syn::Ident>().is_ok_and(|arg| arg == "test")
        })
    }
    impl<'ast> Visit<'ast> for Imports<'_> {
        fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
            if !test_only(&item.attrs) {
                visit::visit_item_mod(self, item);
            }
        }
        fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
            if !test_only(&item.attrs) {
                visit::visit_item_fn(self, item);
            }
        }
        fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
            if test_only(&item.attrs) {
                return;
            }
            let mut paths = Vec::new();
            use_paths(&item.tree, "", &mut paths);
            for (_, path) in paths {
                self.record(path);
            }
        }
        fn visit_path(&mut self, path: &'ast syn::Path) {
            if path.segments.first().is_some_and(|s| s.ident == "crate") {
                self.record(
                    path.segments
                        .iter()
                        .map(|s| s.ident.to_string())
                        .collect::<Vec<_>>()
                        .join("::"),
                );
            }
            visit::visit_path(self, path);
        }
        fn visit_macro(&mut self, mac: &'ast syn::Macro) {
            // マクロの引数は syn の Path にならない。入れ子の引数の直接参照も拾う。
            fn scan(imports: &mut Imports<'_>, mut cursor: syn::buffer::Cursor<'_>) {
                while let Some((_, next)) = cursor.token_tree() {
                    if let Some((inside, _, _, _)) = cursor.any_group() {
                        scan(imports, inside);
                    }
                    if let Some((ident, rest)) = cursor.ident() {
                        if ident == "crate" {
                            if let Some((module, _)) = rest
                                .punct()
                                .filter(|(p, _)| p.as_char() == ':')
                                .and_then(|(_, r)| r.punct())
                                .filter(|(p, _)| p.as_char() == ':')
                                .and_then(|(_, r)| r.ident())
                            {
                                imports.record(format!("crate::{module}"));
                            }
                        }
                    }
                    cursor = next;
                }
            }
            scan(
                self,
                syn::buffer::TokenBuffer::new2(mac.tokens.clone()).begin(),
            );
            visit::visit_macro(self, mac);
        }
    }
    let source = fs::read_to_string(file_path).expect("read Rust source");
    let file = syn::parse_file(&source).unwrap_or_else(|e| panic!("{}: {e}", file_path.display()));
    let mut imports = Imports {
        forbidden,
        violations: Vec::new(),
    };
    if !test_only(&file.attrs) {
        imports.visit_file(&file);
    }
    imports.violations
}

#[test]
fn mnt_rejects_direct_and_grouped_biz_imports() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("restore.rs");
    for source in [
        "fn f() { let v = vec![crate::biz::x()]; }",
        "fn f() { let _rule = crate::biz::instore_code::allows_pair; }",
        "fn f() { use crate::{db::DbError, biz::{instore_code::allows_pair as rule}}; }",
    ] {
        fs::write(&file, source).unwrap();
        assert_eq!(find_forbidden_imports(&file, &["biz"]).len(), 1, "{source}");
    }
}

#[test]
fn layer_dependency_rules() {
    let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut all_violations: Vec<String> = Vec::new();

    for rule in LAYER_RULES {
        let layer_dir = src_dir.join(rule.layer);
        let rs_files = collect_rs_files(&layer_dir);

        for file_path in &rs_files {
            let violations = find_forbidden_imports(file_path, rule.forbidden);
            for (forbidden_mod, reference) in &violations {
                let relative = file_path.strip_prefix(&src_dir).unwrap_or(file_path);
                let relative_str = relative.display().to_string().replace('\\', "/");

                // 例外チェック
                let is_exception = LAYER_EXCEPTIONS
                    .iter()
                    .any(|(file, module)| relative_str == *file && forbidden_mod == module);
                if is_exception {
                    continue;
                }

                all_violations.push(format!(
                    "  {} — {}/が{}に依存: {}",
                    relative_str, rule.layer, forbidden_mod, reference
                ));
            }
        }
    }

    if !all_violations.is_empty() {
        panic!(
            "レイヤー依存ルール違反が {}件 見つかりました:\n{}",
            all_violations.len(),
            all_violations.join("\n")
        );
    }
}

// SPEC-HYG3-REX-1..3: oracle は production allow list から導出しない。
#[test]
fn direct_reexport_fixtures() {
    let dir = tempfile::tempdir().expect("fixture directory");
    fs::create_dir(dir.path().join("biz")).unwrap();
    fs::create_dir(dir.path().join("mnt")).unwrap();
    let file = dir.path().join("biz/mod.rs");
    let allowed = [
        ("biz/mod.rs", "DbConnection", "crate::db::DbConnection"),
        (
            "biz/mod.rs",
            "Department",
            "crate::db::product_repo::Department",
        ),
        (
            "biz/mod.rs",
            "PaginatedResult",
            "crate::db::PaginatedResult",
        ),
    ];
    let baseline = "\n// 行番号は assertion key に含めない\npub use crate::db::DbConnection;\npub(crate) use crate::db::product_repo::{\n Department,\n};\npub use crate::db::PaginatedResult;\n";
    fs::write(&file, baseline).unwrap();
    assert!(reexport_differences(dir.path(), &allowed).is_empty());

    for addition in [
        "pub use crate::db::Row;",
        "pub(crate) use crate::db::Row2;",
        "pub use crate::db::product_repo::{Department, Row3};",
        "// comment\npub use crate::db::Row4;",
        "pub use crate::db::other_repo::PaginatedResult;",
        // SC-REX-1 変種 6・7: group 展開前の prefix 判定で読み飛ばさない。
        "pub use crate::{db::NewOperationLog, io::image_manager};",
        "pub use {crate::db::NewOperationLog, crate::io::image_manager};",
    ] {
        fs::write(&file, format!("{baseline}{addition}\n")).unwrap();
        let differences = reexport_differences(dir.path(), &allowed);
        assert!(!differences.is_empty(), "missed addition: {addition}");
        assert!(differences.iter().any(|diff| diff.contains("unexpected")));
        if addition.contains("image_manager") {
            for path in ["crate::db::NewOperationLog", "crate::io::image_manager"] {
                assert!(differences
                    .iter()
                    .any(|diff| diff.contains("unexpected") && diff.contains(path)));
            }
        }
    }

    // SC-REX-1 変種 8: 同一行 block comment 後の直接再公開も検出する。
    fs::write(
        &file,
        format!("{baseline}/* new public API */ pub use crate::db::open_database;\n"),
    )
    .unwrap();
    assert!(reexport_differences(dir.path(), &allowed)
        .iter()
        .any(|diff| diff.contains("unexpected") && diff.contains("crate::db::open_database")));

    fs::write(&file, format!("{baseline}/* comment only */\n")).unwrap();
    assert!(reexport_differences(dir.path(), &allowed).is_empty());

    fs::write(
        &file,
        format!("{baseline}/* multiline comment\n * pub use crate::db::x;\n */\n"),
    )
    .unwrap();
    assert!(reexport_differences(dir.path(), &allowed).is_empty());

    fs::write(
        &file,
        baseline.replace("pub use crate::db::DbConnection;", ""),
    )
    .unwrap();
    let differences = reexport_differences(dir.path(), &allowed);
    assert!(differences
        .iter()
        .any(|diff| diff.contains("missing") && diff.contains("DbConnection")));

    // IO 側と mnt 側も同じ公開境界として検査する。
    fs::write(&file, baseline).unwrap();
    fs::write(dir.path().join("mnt/mod.rs"), "pub use crate::io::Row;").unwrap();
    assert!(reexport_differences(dir.path(), &allowed)
        .iter()
        .any(|diff| diff.contains("crate::io::Row")));
}

// D-083: 既存の直接公開面を凍結する。key に行番号を含めない。
const DB_IO_REEXPORT_ALLOWLIST: &[(&str, &str, &str)] = &[
    (
        "biz/mod.rs",
        "Department",
        "crate::db::product_repo::Department",
    ), // :19
    (
        "biz/mod.rs",
        "Supplier",
        "crate::db::product_repo::Supplier",
    ), // :19
    (
        "biz/mod.rs",
        "Wholesaler",
        "crate::db::product_repo::Wholesaler",
    ), // 問屋マスタの行（Supplier と同じく CMD の応答の型。40、D-178）
    (
        "biz/mod.rs",
        "ProductSearchQuery",
        "crate::db::product_repo::ProductSearchQuery",
    ), // :21
    (
        "biz/mod.rs",
        "ProductWithRelations",
        "crate::db::product_repo::ProductWithRelations",
    ), // :21
    (
        "biz/mod.rs",
        "ProductStockUnit",
        "crate::db::product_repo::ProductStockUnit",
    ), // :21（SPEC-UNIT-D11: CMD の ProductResponse.stock_unit）
    (
        "biz/mod.rs",
        "CsvImport",
        "crate::db::sales_repo::CsvImport",
    ), // :23
    (
        "biz/mod.rs",
        "EjNumberGap",
        "crate::db::ej_repo::EjNumberGap",
    ), // EJ の記録の repo の型（24 §14.25、D-121）
    (
        "biz/mod.rs",
        "EjRecordKindCode",
        "crate::db::ej_repo::EjRecordKindCode",
    ), // EJ の記録の repo の型（24 §14.25、D-121）
    (
        "biz/mod.rs",
        "EjRecordModeCode",
        "crate::db::ej_repo::EjRecordModeCode",
    ), // EJ の記録の repo の型（24 §14.25、D-121）
    (
        "biz/mod.rs",
        "NewEjRecord",
        "crate::db::ej_repo::NewEjRecord",
    ), // EJ の記録の repo の型（24 §14.25、D-121）
    (
        "biz/mod.rs",
        "EjRecordDetail",
        "crate::db::ej_repo::EjRecordDetail",
    ), // EJ の控えの閲覧の repo の型（24 §14.25、UI-09c の CMD-12 の応答。D-121）
    (
        "biz/mod.rs",
        "EjRecordRef",
        "crate::db::ej_repo::EjRecordRef",
    ), // EJ の控えの閲覧の repo の型（24 §14.25、UI-09c の CMD-12 の応答。D-121）
    (
        "biz/mod.rs",
        "EjRecordSummary",
        "crate::db::ej_repo::EjRecordSummary",
    ), // EJ の控えの閲覧の repo の型（24 §14.25、UI-09c の CMD-12 の応答。D-121）
    (
        "biz/mod.rs",
        "LastStocktakeSummary",
        "crate::db::stocktake_repo::LastStocktakeSummary",
    ), // :25
    (
        "biz/mod.rs",
        "Stocktake",
        "crate::db::stocktake_repo::Stocktake",
    ), // :25
    (
        "biz/mod.rs",
        "StocktakeProgress",
        "crate::db::stocktake_repo::StocktakeProgress",
    ), // :25
    (
        "biz/mod.rs",
        "AppSetting",
        "crate::db::system_repo::AppSetting",
    ), // :29
    (
        "biz/mod.rs",
        "OperationLog",
        "crate::db::system_repo::OperationLog",
    ), // :29
    ("biz/mod.rs", "DbConnection", "crate::db::DbConnection"), // :31
    ("biz/mod.rs", "DbError", "crate::db::DbError"),           // :33
    (
        "biz/mod.rs",
        "PaginatedResult",
        "crate::db::PaginatedResult",
    ), // :35
    (
        "biz/mod.rs",
        "DisposalRecordDetail",
        "crate::db::disposal_repo::DisposalRecordDetail",
    ), // :37
    (
        "biz/mod.rs",
        "DisposalRecordSummary",
        "crate::db::disposal_repo::DisposalRecordSummary",
    ), // :37
    (
        "biz/mod.rs",
        "InventoryRecordQuery",
        "crate::db::disposal_repo::InventoryRecordQuery",
    ), // :37
    (
        "biz/mod.rs",
        "InventoryRecordSummary",
        "crate::db::disposal_repo::InventoryRecordSummary",
    ), // :37
    (
        "biz/mod.rs",
        "ListQuery",
        "crate::db::inventory_common::ListQuery",
    ), // :40
    (
        "biz/mod.rs",
        "ManualSaleRecordDetail",
        "crate::db::manual_sale_repo::ManualSaleRecordDetail",
    ), // :41
    (
        "biz/mod.rs",
        "ReceivingRecordDetail",
        "crate::db::receiving_repo::ReceivingRecordDetail",
    ), // :42
    (
        "biz/mod.rs",
        "ReceivingRecordWithSupplier",
        "crate::db::receiving_repo::ReceivingRecordWithSupplier",
    ), // :42
    (
        "biz/mod.rs",
        "ReturnRecordDetail",
        "crate::db::return_repo::ReturnRecordDetail",
    ), // :43
    (
        "biz/mod.rs",
        "ReturnRecordSummary",
        "crate::db::return_repo::ReturnRecordSummary",
    ), // :43
    (
        "biz/mod.rs",
        "MovementQuery",
        "crate::db::inventory_repo::MovementQuery",
    ), // :45
    (
        "biz/mod.rs",
        "MovementRecord",
        "crate::db::inventory_repo::MovementRecord",
    ), // :45
    (
        "biz/mod.rs",
        "StockDetail",
        "crate::db::product_repo::StockDetail",
    ), // :46
    (
        "biz/inventory_service/mod.rs",
        "TransferRecordDetail",
        "crate::db::transfer_repo::TransferRecordDetail",
    ), // 振替の記録の詳細（D-143、44 §23.7a の出力型は IO の型）
    (
        "biz/inventory_service/mod.rs",
        "ReferenceType",
        "crate::db::inventory_repo::ReferenceType",
    ), // 記録の取消の入力の種類（D-163、44 §23.7b の入力型は IO の enum）
    (
        "biz/product_service.rs",
        "PriceHistoryEntry",
        "crate::db::product_repo::PriceHistoryEntry",
    ), // :17
    (
        "mnt/backup.rs",
        "open_existing_database",
        "crate::db::open_existing_database",
    ), // :10
];

/// 公開された db / io の参照先を列挙する（D-083）。
fn direct_db_io_reexports(file: &Path) -> Vec<(String, String)> {
    use syn::visit::{self, Visit};
    #[derive(Default)]
    struct Exports(Vec<(String, String)>);
    impl<'ast> Visit<'ast> for Exports {
        fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
            if !matches!(item.vis, syn::Visibility::Inherited) {
                use_paths(&item.tree, "", &mut self.0);
            }
            visit::visit_item_use(self, item);
        }
    }
    let source = fs::read_to_string(file).expect("re-export source");
    let syntax = syn::parse_file(&source).expect("Rust re-export source");
    let mut exports = Exports::default();
    exports.visit_file(&syntax);
    exports
        .0
        .retain(|(_, p)| p.starts_with("crate::db::") || p.starts_with("crate::io::"));
    exports.0
}

/// 両方向の差分にすることで、例外表だけが残る削除も検出する。
fn reexport_differences(src_dir: &Path, allowed: &[(&str, &str, &str)]) -> Vec<String> {
    use std::collections::BTreeSet;
    let expected: BTreeSet<_> = allowed
        .iter()
        .map(|(file, symbol, path)| (file.to_string(), symbol.to_string(), path.to_string()))
        .collect();
    let mut actual = BTreeSet::new();
    for layer in ["biz", "mnt"] {
        assert!(
            src_dir.join(layer).is_dir(),
            "D-083: missing {layer} directory"
        );
        for file in collect_rs_files(&src_dir.join(layer)) {
            let relative = file
                .strip_prefix(src_dir)
                .unwrap()
                .display()
                .to_string()
                .replace('\\', "/");
            for (symbol, path) in direct_db_io_reexports(&file) {
                actual.insert((relative.clone(), symbol, path));
            }
        }
    }
    actual
        .difference(&expected)
        .map(|entry| format!("unexpected {entry:?}"))
        .chain(
            expected
                .difference(&actual)
                .map(|entry| format!("missing {entry:?}")),
        )
        .collect()
}

#[test]
fn biz_mnt_direct_db_io_reexport_allowlist() {
    let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let differences = reexport_differences(&src_dir, DB_IO_REEXPORT_ALLOWLIST);
    assert!(
        differences.is_empty(),
        "D-083 (docs/decision-log.md): DB/IO re-export allow list drift:\n{}",
        differences.join("\n")
    );
}
