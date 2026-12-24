use std::fs;
use std::path::Path;

// D-190: 本体と dev-tools の両方で同じ入力を読む。
fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|dir| dir.ends_with("src-tauri"))
        .and_then(Path::parent)
        .expect("リポジトリのルートが見つからない")
}

fn sweep_dir_for_tokens(dir: &Path, tokens: &[String], hits: &mut Vec<String>) {
    // 外部 binary（rg 等）へ依存すると hosted runner に存在せず環境依存 fail する
    // （2026-08-16 hosted CI 実発生）ため、file walk + literal 検索を test 内蔵で行う。
    let entries =
        fs::read_dir(dir).unwrap_or_else(|error| panic!("read_dir failed for {dir:?}: {error}"));
    for entry in entries {
        let path = entry
            .unwrap_or_else(|error| panic!("dir entry failed under {dir:?}: {error}"))
            .path();
        if path.is_dir() {
            sweep_dir_for_tokens(&path, tokens, hits);
            continue;
        }
        // ponytail: 到達可能な既知 gitignore 対象だけを明示 skip。
        // 汎用 .gitignore parser は新規依存になるため導入しない（Plan Packet S1 参照）。
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        if file_name.ends_with(".rs.bk") {
            continue;
        }
        let bytes =
            fs::read(&path).unwrap_or_else(|error| panic!("read failed for {path:?}: {error}"));
        let text = String::from_utf8_lossy(&bytes);
        for (index, line) in text.lines().enumerate() {
            for token in tokens {
                if line.contains(token.as_str()) {
                    hits.push(format!("{}:{}:{}", path.display(), index + 1, line.trim()));
                }
            }
        }
    }
}

#[test]
fn test_active_sales_import_vocabulary_sweep_i_g1() {
    // D-201 / I-G1: 消した表・設定・処理の名を、Rust・TypeScript・生成物・試験に戻さない。
    let repo_root = repo_root();
    let removed = [
        ["plu", "_slots"].concat(),
        ["sale", "_records"].concat(),
        ["csv", "_imports"].concat(),
        ["daily", "_report_imports"].concat(),
        ["ej", "_records"].concat(),
        ["settlement", "_no"].concat(),
        ["plu", "_export_service"].concat(),
    ];
    let mut hits = Vec::new();
    // D-137: 開発用の bin は src-tauri/dev-tools/src にある（sweep の対象に残す）
    for target in [
        "src-tauri/src",
        "src-tauri/dev-tools/src",
        "src-tauri/tests",
        "src",
    ] {
        sweep_dir_for_tokens(&repo_root.join(target), &removed, &mut hits);
    }
    assert!(
        hits.is_empty(),
        "active stale vocabulary:\n{}",
        hits.join("\n")
    );
}

#[test]
fn test_sweep_dir_for_tokens_skips_known_generated_paths() {
    let tokens = ["FORBIDDEN_TOKEN".to_string()];
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("tempdir failed: {error}"));

    fs::write(dir.path().join("foo.rs.bk"), "// FORBIDDEN_TOKEN")
        .unwrap_or_else(|error| panic!("write foo.rs.bk failed: {error}"));
    fs::write(dir.path().join("foo.rs"), "// FORBIDDEN_TOKEN")
        .unwrap_or_else(|error| panic!("write foo.rs failed: {error}"));
    // 保護対象 active surface（bindings.ts 等）の除外を見逃さないため、下位ディレクトリの
    // 通常 .ts file も対にする（`.ts` 一括 skip mutant と再帰呼び出し削除 mutant の両方を kill）。
    let lib_dir = dir.path().join("lib");
    fs::create_dir(&lib_dir).unwrap_or_else(|error| panic!("mkdir lib failed: {error}"));
    fs::write(lib_dir.join("bindings.ts"), "// FORBIDDEN_TOKEN")
        .unwrap_or_else(|error| panic!("write lib/bindings.ts failed: {error}"));

    let mut hits = Vec::new();
    sweep_dir_for_tokens(dir.path(), &tokens, &mut hits);

    assert!(
        !hits.iter().any(|hit| hit.contains("foo.rs.bk")),
        "*.rs.bk must be skipped: {hits:?}"
    );
    assert!(
        hits.iter().any(|hit| hit.contains("foo.rs:")),
        "normal files must still be swept: {hits:?}"
    );
    assert!(
        hits.iter().any(|hit| hit.contains("bindings.ts:")),
        "nested .ts files (e.g. bindings.ts) must still be swept: {hits:?}"
    );
}
