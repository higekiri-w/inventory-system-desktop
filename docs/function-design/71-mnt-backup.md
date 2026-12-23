## MNT-01: バックアップ・リストア

### 71.1 モジュール構成

```
src-tauri/src/
  mnt/
    mod.rs        -- pub mod backup・pub mod offsite・mod restore
    backup.rs     -- バックアップ・自動チェック・控えの検査（本セクション、§71.12）。restore の入口として、`restore_backup`（restore.rs の本体を呼ぶ wrapper）と `RestoreError` を restore.rs から、`open_existing_database` を db から公開する
    restore.rs    -- リストアの本体と起動時の reconcile（§71.7、MNT-01-D1・D4・D5）
    offsite.rs    -- PC の外の控え（§71.11、MNT-01-D8・D11。D-114・D-130、runtime (b) で実装）
  db/
    system_repo.rs -- get_setting, upsert_setting, delete_setting, insert_operation_log を使用
  lib.rs          -- setup hook に check_auto_backup 呼び出しを追加
```

バックアップの対象は DB の 1 file（`VACUUM INTO`）だけで、アプリのデータ folder のレシート画像（`images/`、IO-06）と SD から読んだ原本の写し（`pos-sources/`、IO-10・BIZ-08-D5、D-111）は入らない。restore はそれらの file を変えない。PC の外の控え（§71.11）も同じ DB の backup file だけを写す。写しを backup と PC の外の控えに含めないことは owner が決めた（D-114 の owner の決定 2。D-111 の未決 B を一部置き換えた、2026-10-08、repo 外の回答台帳 TD-197）。理由と見直し契機は D-114。レシート画像を含めないことも owner が決めた（D-162 の (2)、TD-690。返品の確かめは EJ の控え画面〈D-121〉が正の道で、写真は補助）。

---

### 71.2 依存クレート

追加なし。`chrono`（既存依存）と `rusqlite`（VACUUM INTO）を使用。

---

### 71.3 型定義

#### BackupResult構造体

```
#[derive(Debug, serde::Serialize)]
struct BackupResult {
    file_path: String,      // バックアップファイルの絶対パス
    file_name: String,      // ファイル名のみ（例: inventory_backup_20260413_130000.db）
    size_bytes: u64,        // ファイルサイズ
}
```

#### BackupInfo構造体

```
#[derive(Debug, serde::Serialize)]
struct BackupInfo {
    file_name: String,      // ファイル名
    file_path: String,      // 絶対パス
    size_bytes: u64,        // ファイルサイズ
    created_at: String,     // ファイル名から抽出した日時（YYYY-MM-DD HH:MM:SS）
}
```

#### バックアップファイル名規約

`inventory_backup_{YYYYMMDD}_{HHMMSS}.db`

例: `inventory_backup_20260413_130000.db`

名前の解析（一覧・掃除・今日の判定・作業名の掃除・媒体の写しの並び、PC の中と媒体の上で同じ関数）は、規約外の名前を `None` にし、panic しない。日時の部分は ASCII の数字と `_` だけなので、長さ・`_` の位置・ASCII かの確認を文字列の slice より前に行う（`extract_datetime_from_backup`・`extract_date_from_backup` は共有の判定で、stem が 15 bytes・9 文字目が `_`・ほかの 14 文字が ASCII の数字であることを確かめてから切り、chrono で日付・時刻として解析する。`inventory_backup_あああああ.db` のような 15 bytes の多バイトの名前でも文字境界の panic にならず、chrono の解析が受ける空白・符号の入った名前〈`inventory_backup_20260101_12 100.db`・`inventory_backup_+202 1 1_120000.db`〉も規約外になる。D-114 の作業名の掃除も同じ関数を使う）

---

### 71.4 create_backup

**関数要求**: SQLiteデータベースの安全なバックアップを作成する。WALモードでもデータ整合性を保証する

**シグネチャ**:
```
fn create_backup(
    conn: &DbConnection,
    backup_dir: &Path,
) -> Result<BackupResult, DbError>
```

**処理ステップ**:
0. 書く先を固定して確かめる（MNT-01-D10）: `pin_backup_dir(backup_dir)`（下の「書く先の固定」）で実体の path を得る。固定できない・レジの SD の上なら書かずに `DbError::QueryFailed`。手順 1〜5（folder の作成・作業名の掃除・`VACUUM INTO`・検査・公開・親 directory の sync・metadata の取得）は全部この実体の path で行う。返す `BackupResult.file_path` は今までどおり `{backup_dir}/{ファイル名}`（wire の値は変えない）
1. `backup_dir` が存在しなければ `std::fs::create_dir_all` で作成
2. 現在日時からファイル名を生成: `inventory_backup_{YYYYMMDD}_{HHMMSS}.db`
3. バックアップ先パスを構築: `{backup_dir}/{ファイル名}`。書込みは作業名 `{ファイル名}.partial` へ行う（MNT-01-D7）。`backup_dir` に残った作業名（前回の中断の残り）は先に消す。消すのは `.partial` を除いた名前が §71.3 の規約に完全に合う file（`extract_datetime_from_backup` が日時を返す名前に `.partial` を付けた名前）だけで、ほかの `*.partial`（別用途の file）は消さない（失敗は `tracing::warn!` で続行）
4. `VACUUM INTO '{作業名のパス}'` を実行
   - VACUUM INTO はWAL変更を取り込んだ単一.dbファイルを生成する（SQLite 3.27+）
   - rusqlite 0.31はSQLite 3.45+をバンドルしているため利用可能
4a. 作業名の file を共有の検査（§71.12 の「使える控え」の判定: `inspect_backup` が `Ok` で、`newer_than_app = false` かつ `quick_check_ok`）にかける（MNT-01-D7）。合格しなければ作業名の file を消して `DbError::QueryFailed` を返す（成功の log を書かない）
4b. 作業名の file を `sync_all` してから、正式名 `{ファイル名}` へ**上書きしない公開**（§71.4.1）で移し、親 directory を sync する（restore の `sync_parent` と同じ扱い。MNT-01-D7）。同じ名前の正式名が既にあれば（同じ秒に 2 回作った場合）既存の file を残し、作業名の file を消して `DbError::QueryFailed` を返す
5. バックアップファイルのメタデータ（サイズ）を取得
6. `system_repo::insert_operation_log` で記録:
   - `operation_type`: `"backup_create"`
   - `summary`: `"バックアップを作成しました: {ファイル名}"`
   - `detail_json`: `Some(json!({"file_name": ..., "size_bytes": ...}))`
7. `BackupResult` を返す

**書く先の固定**（手順 0、MNT-01-D10。PC の中の保存先と媒体の root〈§71.11.3〉で同じ関数を使う）:

```
pub fn pin_to_volume(dir: &Path) -> std::io::Result<PinnedPath>
pub fn pin_backup_dir(backup_dir: &Path) -> Result<PinnedPath, BackupDirError>
```

- `pin_to_volume(dir) -> Result<PinnedPath { normalized, actual }, io::Error>`: (1) `dir` を正規化する。Windows は `GetFullPathNameW`（絶対化、`.`・`..`・`/` の解決、末尾の空白・ピリオドの扱い。`\\?\` の path は文字の解釈を止めるので、正規化を先にしないと判定した folder と作る folder が別になる。https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file の Win32 File Namespaces）。Windows 以外は絶対化と `.`・`..` の字句の解決（同じ役割）。(2) 正規化した path のうち既に在る最も近い祖先を開き、実体の path を得る。Windows は `CreateFileW`（`FILE_FLAG_BACKUP_SEMANTICS`、`FILE_FLAG_OPEN_REPARSE_POINT` なし）で開いて `GetFinalPathNameByHandleW(…, VOLUME_NAME_GUID)` で `\\?\Volume{GUID}\…` を得て、handle を閉じる（https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew 、https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getfinalpathnamebyhandlew ）。junction・symbolic link・mounted folder は辿った先の実体になる。handle は保たない（junction の target を指すので、保っても drive 文字の移動は防げない）。Windows 以外は `std::fs::canonicalize`（symbolic link を辿る）。(3) まだ無い末尾の component を、正規化した形のまま `Path::join` で付けて `actual` にする。どこかで失敗したら `Err`（固定できない）
- `pin_backup_dir(backup_dir) -> Result<PinnedPath, BackupDirError>`（`BackupDirError::{Unpinnable, RegisterSd { sd_folder: PathBuf }}`）: `pin_to_volume` が `Err` なら `Unpinnable`。`normalized` の祖先（自身から drive の root まで）と `actual` の祖先（自身から volume の root まで）の両方で、どれかの直下に `CASIO\SR500_550_4000` が directory としてあれば `RegisterSd`（junction が SD を指す・junction が SD の上にある、のどちらも拒む）。`sd_folder` は見つけた `{祖先}\CASIO\SR500_550_4000` の path（`normalized` の側で見つけたらその path、`actual` の側だけで見つけたら実体の path）で、CMD が原因の folder として名指す（43 §43.6）
- 作成・公開・掃除は `actual` で行い、返す `BackupResult.file_path`（wire・表示）は `{backup_dir}/{ファイル名}` のまま。drive 文字の割当ては抜き差しで変わり、volume GUID path は 1 つの volume しか指さない（https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-volume ）ので、判定の後に drive 文字が別の媒体（レジの SD を含む）へ移っても `actual` は元の volume しか指さず、元の volume が抜かれていれば書込みは失敗する（`DbError::QueryFailed`）
- 固定できない保存先（Mount Manager を通らない仮想 drive・RAM disk・network。`GetFinalPathNameByHandleW` の Remarks は、Mount Manager に無い volume は `VOLUME_NAME_GUID` で失敗しうるとする）には書かない。手動の backup では CMD が原因を名指す固定の文を出す（43 §43.6、68 §68.11）。network の保存先は旧い形でも `VACUUM INTO` が失敗する既知の問題（`docs/backlog.md` の UNC の保留）で、固定の追加による退行ではない
- test は Windows 以外の同じ関数を通す（symbolic link を junction の代わりにし、判定の後に link の指す先を替える注入で drive 文字の移動を模す。§71.8 の注入境界と同じ形）。`VACUUM INTO` が実体の path（`\\?\Volume{GUID}\…`）の作業名へ書けて上書きしない公開で正式名へ移せること（P7）、取外し可能な drive と NTFS の folder で `GetFinalPathNameByHandleW(VOLUME_NAME_GUID)` が成功すること（P8）、公開の後の親 directory の sync（P9）、§71.12 の URI の open（P10）は、Windows に同梱の SQLite の probe で 2026-10-23 に FAT32・NTFS、2026-10-31 に exFAT で PASS（runtime (a) の packet `docs/plans/2026-10-23-backup-offsite-runtime-a.md` の Contract Probe）。実の binary での確かめは同じ packet の L3。使う API（`GetFullPathNameW`・`CreateFileW`・`GetFinalPathNameByHandleW`・`MoveFileExW`）は既存の feature `Win32_Storage_FileSystem` にある（`windows-sys 0.61.2` の source、2026-11-01）

**エラーハンドリング**:
- ディレクトリ作成失敗 → `DbError::QueryFailed` に変換して返す
- VACUUM INTO が `Err` を返した（ディスク容量不足等）→ 作業名の file を消して（best-effort。消せなければ `tracing::warn!`）`DbError::QueryFailed` を返す。正式名の file は作られない（MNT-01-D7）
- process の中断（電源断・強制終了）と、消せなかった作業名 → 作業名の file だけが残り、次回の手順 3 が消す。一覧・掃除・今日の backup の判定は正式名だけを見るので、残りを成功の世代に数えない
- 作業名の file の検査（手順 4a）の失敗 → 作業名の file を消して `DbError::QueryFailed`（消せなければ `tracing::warn!`。次回の手順 3 が消す）
- 正式名への公開の失敗（同じ名前の正式名が既にある場合を含む）→ 既存の正式名の file は変えず、作業名の file を消して `DbError::QueryFailed`
- 公開の後の親 directory の sync の失敗 → `DbError::QueryFailed`（正式名の file は検査済みで残りうる。MNT-01-D6 の metadata の失敗と同じく、次回の一覧で観測できる）
- VACUUM INTO成功後の metadata 取得失敗 → `DbError::QueryFailed` を返し、
  `size_bytes=0` の成功結果や成功 operation log を返さない。正式名の file が
  残る可能性は許容し、次回一覧/cleanupで観測可能にする（MNT-01-D6。正式名の file は手順 4a で検査済み）
- 操作ログ記録失敗 → `tracing::warn!` で警告、バックアップ自体は成功扱い

**注意事項**:
- VACUUM INTO はパスをSQLリテラルとして渡す。パスにシングルクォートが含まれるケースを考慮し、エスケープまたはバリデーションを行う
- バックアップ先パスにシングルクォートが含まれる場合は `''` にエスケープする

**MNT-01-D7: backup は確かめてから正式名にする（作成途中・壊れた file を成功の世代に入れない、D-114）**

- 決定: `VACUUM INTO` は作業名 `{ファイル名}.partial` へ書き、共有の検査（§71.12 の「使える控え」: このアプリの backup であること・版・`PRAGMA quick_check` = `ok`）に通してから、`sync_all` → 正式名へ上書きしない公開（§71.4.1）→ 親 directory の sync の順で公開する。同じ名前の正式名が既にあれば既存を残して失敗にする。一覧（§71.6）・掃除（§71.5）・今日の backup の判定（§71.8 手順 3）・PC の外の控え（§71.11）は正式名（§71.3 の規約に完全に合う名前）だけを見る
- Why: この決定の前は `VACUUM INTO` が正式名へ直接書いていたので、途中で止まると壊れた file が正式名で残り、`check_auto_backup` が「今日の backup あり」と数えてその日の backup を作らず、一覧で復元の候補にも出ていた。「file がある」と「使える backup」を分けないと、PC の外へ写す控えも壊れた file になりうる
- Rejected alternatives: 正式名へ書いた後に検査し、だめなら消す（検査の前に中断すると壊れた file が正式名で残る）／ `std::fs::rename` で公開する（既存の同じ名前の backup を置き換える。§71.4.1）／ 公開の直前に存在を確かめてから rename する（確かめと rename の間の競合が残る）／ `PRAGMA integrity_check`（全件の検査で遅い。`quick_check` で page と構造の破損を見れば足り、索引の内容の不一致は `VACUUM INTO` が作り直すので起きにくい）／ 検査をしない（上の Why）
- Compatibility: file 名の規約・`BackupResult` / `BackupInfo` の形・操作ログの形は変えない。MNT-01-D6 の「生成済み file が残る可能性」は、未検査の残りについては作業名の file に限られる。公開の後の失敗（metadata の取得・親 directory の sync）では、検査済みの正式名が残りうる（§71.4 のエラーハンドリング）
- 見直し契機: backup の作り方を `rusqlite::backup` 等の接続 API へ替えるとき

**MNT-01-D10: backup の file をレジの SD の上に書かない（D-114）**

- 決定: backup の file を書く・消す処理（`create_backup` の手順 0、`cleanup_old_backups`〈§71.5〉、PC の外の控えの保存先の用意と写し〈§71.11〉）は、書く先の folder 自身とその祖先（volume の root まで）のどれかの直下に `CASIO\SR500_550_4000`（IO-09 がレジの SD と見なす folder 名、29 §29.7）が directory としてあれば、書かない・消さない。判定と、その後の作成・公開・掃除は、固定の関数（§71.4 の「書く先の固定」の `pin_to_volume`）で得た実体の path で行う。判定は正規化した元の path と実体の path の両方の祖先で行う（`pin_backup_dir`）。媒体の側は root の判定で足りる（書く先 `{root}\InventoryBackup` の祖先は root だけで、SD の目印は root にしかない。§71.11.2 手順 3、§71.11.3）。固定 disk の root の直下に置いた SD の写し（`C:\CASIO\SR500_550_4000` 等）でも書かない・消さない（reader が固定 disk に見える PC の SD と見分けられないため。29 §29.7.4 手順 3）。SD の写しは drive の root の直下に置かず、folder の中に置く（root の直下にあると、その drive の上の保存先への backup が全部止まる。止まった原因の folder と直し方は手動の backup の文が名指す、43 §43.6）。`create_backup` は `DbError::QueryFailed`、`cleanup_old_backups` は `io::Error`、§71.11 は `OffsiteError::RegisterSd` を返す。IO-09 と共有するのは folder 名の定数だけで、IO-09 の `resolve_register_sd_root`（選んだ path から下へ root を解決する関数、29 §29.7）は流用しない（`E:\backups` のような保存先の sub folder を SD と判定しない）
- Why: Windows の drive 文字は差した順で変わる。`backup_path` や PC の外の保存先を drive 文字で覚えると、USB メモリを抜いてレジの SD を差した日に、同じ文字の SD へ backup を書きうる。SD はレジが精算に使う媒体で、アプリが SD の上で行う書込みは、取り込んだ精算の Z を `XZ_BKUP` へ移すための、移す先の folder の作成と、既存の file を置き換えない改名だけ（D-149、29 §29.9 IO-11）。backup は SD に書かない
- Rejected alternatives: 取外し可能な drive を `backup_path` に選べなくする（既に選んだ人の設定を壊す。PC の外の控えは §71.11 の目印で別に扱う）／ volume の root の直下の判定を `DRIVE_REMOVABLE` の drive に限る（reader が固定 disk に見える PC〈29 §29.7.4 手順 3〉で SD に書く）／ 何もしない（上の Why）
- 見直し契機: レジの機種が変わり IO-09 の folder が変わるとき（同じ folder 名の定数を使い、文字列を二重に持たない）

#### 71.4.1 上書きしない公開（MNT-01-D7・D8 で共有）

正式名の backup file（PC の中の §71.4 手順 4b、媒体の §71.11.4 手順 4f）は、作業名から**既存の file を置き換えない**操作で正式名にする。`std::fs::rename` は使わない: Rust の公式資料は「`to` が既にあれば置き換える」とし、Windows では `MoveFileExW` を使う（https://doc.rust-lang.org/std/fs/fn.rename.html）ので、同じ名前の確かめ済みの backup を黙って上書きしうる。

- Windows: `MoveFileExW(作業名, 正式名, MOVEFILE_WRITE_THROUGH)`（`MOVEFILE_REPLACE_EXISTING` を付けない）。置き換えは `MOVEFILE_REPLACE_EXISTING` を付けたときだけ起き、`MoveFileW` の資料は「新しい名前は既に存在してはならない」とする（https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw 、https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefilew ）。存在の確認と移動を 1 つの呼出しで行うので、事前の存在確認と公開の間の競合が残らない。`windows-sys` の `Win32_Storage_FileSystem`（既存の feature。restore の `replace` が同じ関数を使う、`mnt/restore.rs` の `StdRestoreFileOps::replace`）
- Windows 以外（test だけ）: `std::fs::hard_link(作業名, 正式名)` の後に作業名を消す。Rust の公式資料は `link` の path が既にあれば error を返すとする（https://doc.rust-lang.org/std/fs/fn.hard_link.html）
- 正式名が既にあった（`ERROR_ALREADY_EXISTS` / `ERROR_FILE_EXISTS` / `io::ErrorKind::AlreadyExists`）: 既存の正式名の file を変えず、作業名の file を消して失敗を返す（§71.4 は `DbError::QueryFailed`、§71.11.4 は `Io`）
- 公開の後に親 directory を sync する。file 操作は restore の `RestoreFileOps` と同じ形の差し替え可能な操作（`publish_no_replace` を足す）で行い、test は失敗と呼出しの順を注入・記録する
- 目印と PC 側の状態の file（§71.11.1）は意図して置き換えるので、restore の `replace`（`MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH`）を使う。上書きしない公開は backup の正式名だけ

---

### 71.5 cleanup_old_backups

**関数要求**: 保持日数を超えた古いバックアップファイルを削除する

**シグネチャ**:
```
fn cleanup_old_backups(
    backup_dir: &Path,
    retention_days: u32,
) -> Result<u32, std::io::Error>
```

戻り値: 削除したファイル数

**処理ステップ**:
0. §71.4 手順 0 と同じ `pin_backup_dir` を通す（MNT-01-D10）。レジの SD の上・固定できないなら何も消さずに `io::Error`（`ErrorKind::Other`）。以後の一覧と削除は実体の path で行う
1. `backup_dir` 内のファイル一覧を `std::fs::read_dir` で取得
   - ディレクトリが存在しない → `Ok(0)` を返す
2. 各ファイルについて:
   a. ファイル名が `inventory_backup_YYYYMMDD_HHMMSS.db` パターンに一致するか確認
   b. パターン不一致 → スキップ
   c. ファイル名からYYYYMMDD部分を抽出し `chrono::NaiveDate` にパース
   d. パース失敗 → スキップ
   e. `chrono::Local::now().date_naive() - file_date > retention_days` → 削除対象
   f. `std::fs::remove_file` で削除
   g. 削除失敗 → `tracing::warn!` で警告。次のファイルに進む
3. 削除したファイル数を返す

---

### 71.6 list_backups

**関数要求**: バックアップディレクトリ内のバックアップファイル一覧を返す

**シグネチャ**:
```
fn list_backups(backup_dir: &Path) -> Result<Vec<BackupInfo>, std::io::Error>
```

**処理ステップ**:
1. `backup_dir` 内のファイル一覧を `std::fs::read_dir` で取得
   - ディレクトリが存在しない → `Ok(vec![])` を返す
2. 各ファイルについて:
   a. ファイル名が `inventory_backup_YYYYMMDD_HHMMSS.db` パターンに一致するか確認
   b. パターン不一致 → スキップ
   c. ファイル名からYYYYMMDD_HHMMSS部分を抽出 → `YYYY-MM-DD HH:MM:SS` 形式に変換して `created_at` に格納
   d. `std::fs::metadata` でファイルサイズを取得
      - metadata 取得失敗 → partial / inaccurate list を返さず
        `std::io::Error` を返す（MNT-01-D6）
   e. `BackupInfo` を作成してリストに追加
3. `created_at` の降順（新しい順）でソート
4. リストを返す

---

### 入庫の下書きと復元の境界（D-191）

同じ DB の控えを戻すと、下書きと結果も控えの時点に戻る。別の時点の下書きをマージしない。控えの後の入力と確定はその DB だけからは判定できない。復元後は古い画面・保存要求を引き継がず、伝票と入庫履歴を照合するよう案内する。待ち状態を含め自動で確定しない。再開時に商品と候補を引き直し、予約と発番待ちは §71.7 と 33 §16.3 を保つ。下書きから欠落商品を自動再登録しない。控えの後の操作まで再送防止を保証しない。復元処理自体の変更は範囲外。

### 71.7 restore_backup

> [D-194](../adr/2026-12-18-square-register.md) の L8 では、復元前に読めた 7 年の保存期間内の会計原本を手順 6a で復元先に保存し、店舗、注文・行・支払い・返金の ID、版、内容と参照関係を読み直す。照合後に限り `phase=committed` へ進み、その後に一時退避を片付ける。保存か照合に失敗したら巻き戻す。事前バックアップの失敗後に明示して続行するときも同じ。破損などで読めない分は欠落の恐れを示し、読める分を保って復元する。日報の印刷履歴も D11 に従って引き継ぎ、比較に使える版と結果を手順 6a で読み直す。履歴が読めないときは紙との一致を未確認とする。店の訂正は自動で戻さず、日計と在庫には D11 の差だけを反映する。

> [D-194](../adr/2026-12-18-square-register.md) で替わる。締め待ちを外し、再接続と番号の照合後に発番を再開する。消えた訂正、未反映分、USB の保護を検査する。 この節の旧機種用の条件を新しい作業の根拠にしない。

**関数要求**: バックアップファイルからDBを復元する。DB接続を新しいものに切り替える

**シグネチャ**:
```
fn restore_backup(
    current_conn: DbConnection,
    backup_path: &Path,
    db_path: &Path,
    allows_pair: NumberPairRule,
) -> Result<(DbConnection, RestoreBackupResult), RestoreError>
```

注意: `current_conn` は所有権を取得する（dropしてファイルロックを解放するため）。`allows_pair` は番号の許す組（30 §4.3）の判定で、CMD が BIZ の `instore_code::allows_pair` を渡す（ステップ 6a の 6。型 `NumberPairRule` は IO-01 の `instore_code_repo`）

**処理ステップ**:
1. バックアップファイルの存在確認。存在しなければ `RestoreError::Recovered` を返す
2. 現在の接続でWALをフラッシュ: `PRAGMA wal_checkpoint(TRUNCATE)`
   - 失敗 → `tracing::warn!` で警告して続行。**この非致命扱いの根拠は、ステップ4で旧DB一式（WAL含む）を退避することにある。したがってステップ4の退避が成功する場合に限り有効**（MNT-01-D1）
2a. 現在の接続で、復元の前の DB の PLU の記録の 1 組を読む（MNT-01-D13）: `app_settings` の 3 つの key（`plu_register_snapshot_settlement_no`・`plu_register_snapshot_at`・`plu_register_snapshot_wait_next_close`）と `plu_slots` の全行（`plu_slot_repo::list_slots`）、枠と同じ照合の結果である `plu_register_snapshot_unrecorded_codes`（観測したが記録に無い番号。手順 6a で枠と一緒に引き継ぐ）。読んだ行の番号が 217〜5000 の全件（4,784 行）と一致するかをここで確かめる（0 行も欠け）。同じ時点で採番表と発番待ち・基準回数を一組で回収する。採番表には、番号入りCSV の準備の対応（`instore_code_csv_lines`。master §1）を含める。同じPCでは店内コード付き商品の不変キー・番号と、復元の前の値の 1 組（MNT-01-D14。43 §43.9 の `RestorePreviousProduct` の欄。部門と取引先は名前で読む）を復元前の products から読み、前回の `restore_missing_products` の残りの行とともに手順6aの欠落品の照合に渡す。採番表の回収の成否はPLU記録と区別する。
   - 読むときの SQL の error と行の欠けは `tracing::warn!` を残して復元を続け、ステップ 6a で、読めた待つ印の外を引き継がない（今の DB が壊れているときの直し方が restore なので、PLU の値のために復元を止めない）
   - 商品と前回の `restore_missing_products` も同じ理由で復元を止めない。どちらも、読めないときは `tracing::warn!` を残して続ける。前回の一覧を読めないのは、値を読めない・JSON として解釈できない・行の形が違う（43 §43.9 の行の形の決まり。欄が 1 つ欠けても形が違う）ときで、その一覧は引き継がない。片方を読めなくても、もう片方から採れる 1 組は落とさない（手順 6a の 6 の拾い方）。要再確認の商品の写しが、43 §43.9 の行の形の決まりの範囲の値の並びに合わない品は、商品から作る 1 組を使わない（合わない 1 組を一覧に書くと、読む所が一覧の全体を読めなくなる。発注 1541 の Finding C4）。使わないのは 1 組だけで、読めた商品キーと店内コードの組は手順 6a の 6 の照合に渡し、1 組の拾い方でだけ、商品を読めなかった品として扱う（1 組は有効な前回の一覧の行、それも無ければ `null`。発注 1544 の Finding K1）。採用した予約の発行先は、1 組が無くても手順 6a の 6 が一覧に残す。予約の無い品は、商品キーと店内コードの組を商品からも前回の一覧からも読めなければ一覧に載らない。同じ「行の形が違う」でも手順 6a の 6 が巻き戻すのは、読む相手が復元先の DB で、元の DB へ戻れるから。ここで読む相手は復元の前の DB で、止めると壊れた DB から抜ける道が無くなる
   - 退避した file を後から開いて読まない（checkpoint が終わらないまま退避すると最後の更新は WAL にあり、退避の名前の WAL を SQLite は main に結び付けない）
3. `current_conn` をdrop（ファイルロック解放）
3.5. durable manifest `{db_path}.restore_manifest` を作成する（MNT-01-D5: attempt ID + 退避対象存在集合 + phase=active を記録し、書込み → `sync_all` → 親 directory sync の完了後にのみ次へ進む。前回の manifest / manifest 一時ファイル（`.restore_manifest.tmp`）/ `.restore_backup` 遺物が残存していれば restore を開始せず Err）
4. 現在のDBファイル一式を退避する。**main / 存在する WAL / 存在する SHM のすべてで退避（rename）成功が必須**（rename は main → WAL → SHM の順、各 rename は親 directory sync で永続化。MNT-01-D5）:
   - `{db_path}` → `{db_path}.restore_backup`
   - `{db_path}-wal` → `{db_path}-wal.restore_backup`（存在する場合）
   - `{db_path}-shm` → `{db_path}-shm.restore_backup`（存在する場合）
   - いずれかの rename が失敗 → 退避済みファイルを元の名前へ巻き戻し、**本体置換に進まず** `RestoreError::Recovered` で restore を中止する（MNT-01-D1）。巻き戻し完了後は manifest を durable 削除する（Codex 再々レビュー P3）
   - 巻き戻し自体がさらに失敗した場合 → ステップ 8e と同等の致命的エラーとして扱う（`tracing::error!` 記録、`RestoreError::Unrecoverable`、アプリ再起動が必要。manifest は残置し、次回起動の reconcile に委ねる）

**MNT-01-D1: 退避は一式成功が必須、失敗時は置換前に中止**

- 決定: 上記ステップ2/4 のとおり。checkpoint 失敗の非致命扱いは「旧 DB 一式を退避できた場合」に限定し、WAL/SHM の退避失敗を warn 継続にしない。「checkpoint 失敗」には SQL としては成功したが `PRAGMA wal_checkpoint(TRUNCATE)` の戻り行（busy / log / checkpointed の 3 列）が busy = 1 を示す不完全 checkpoint を含む — SQL 実行の成否だけで checkpoint 完了と判定しない
- Why: checkpoint が失敗し WAL の退避も失敗した状態で本体だけ置換すると、旧 WAL が元の `{db_path}-wal` に残ったまま新 snapshot の `{db_path}` へ接続が開かれ、旧 WAL の再生で選択時点より後の変更が混入するか接続が失敗し得る（監査 P3b-2）。「指定 backup へ安全に復元」の成否を warn で決めてはならない
- Rejected alternatives: WAL 退避失敗時に WAL を削除して続行（checkpoint 失敗時の WAL は退避対象のデータそのものであり、削除は旧 DB 側の復元可能性を壊す）
- 見直し契機: restore の実装を接続 API ベース（`rusqlite::backup` 等）へ置き換えるとき

**MNT-01-D4: 失敗時の復旧再接続は no-create、復旧不能は recoverable に偽装しない（PR #14 Codex P1-1）**

- 決定: restore の失敗は「**退避復元済み**（元 DB 一式を元の名前へ戻せた）」と「**状態不明/未復旧**（巻き戻し失敗・二重失敗を含む）」を区別して呼び出し元へ伝える。CMD 層の復旧再接続は次の契約に従う:
  - 「退避復元済み」の場合のみ再接続を試みる。再接続は **create 能力のない open**（`SQLITE_OPEN_CREATE` を含まない `open_with_flags`）で行い、成功時のみ recoverable（再試行可能エラー）として返す
  - 「状態不明/未復旧」の場合、または no-create 再接続が失敗した場合は、再接続を試みず unrecoverable（`アプリを再起動してください` を含む既存文言）を返す
  - 区別の伝搬は message 文字列比較に依存せず型・variant レベルで行う。**実装 PR1 確定形**: MNT 層は `RestoreError::Recovered | Unrecoverable | DurabilityUnknown`、CMD wire は `CmdError.kind` の `restore_failed_recovered | restore_failed_unrecoverable | restore_durability_unknown` を用いる（`DbError` の汎用 variant は追加しない）。**CMD → UI の伝搬も同じ構造化分類識別子で行い、frontend が文言の部分一致で分岐しない**（68 §68.7 参照。Codex 再々レビュー P2-2）
- Why: 現行 CMD パターンの `db::init_database` による復旧は create 能力を持つため、二重失敗で main が `{db_path}.restore_backup` 側に残ったまま `{db_path}` が不在の状態では**空 DB を新規作成して migration まで成功**し、復旧不能な状態が recoverable として UI（68 §68.7 の `restore_failed_recovered`）に渡る。operator は「現在のデータに戻した」と誤認して空 DB へ入力を続ける — 本設計が塞ぐべき空 DB 隠蔽経路そのもの
- Rejected alternatives: 現行の create-capable `init_database` による復旧（上記の偽装経路）/ message 文字列での分岐追加のみ（文字列は契約として脆く、監査 P3-4 = 順 8 で是正予定の分裂をさらに深める）
- 見直し契機: 順 8（error 表示 contract 統一)で CmdError に相関 ID / kind 拡張が入るとき — 順 8 は PR #25（D-053）で消化済み。kind の generated enum 化（D-061、順14）でも本契約の variant 対応・分類意味論・wire 文字列表現は不変（型のみ `CmdErrorKind` へ強化）

**MNT-01-D5: restore の中断（process/power interruption）復旧契約（PR #14 Codex P1-2、再レビュー P1×3 で manifest 方式へ改訂）**

- 決定: 逐次 rename は I/O エラーには MNT-01-D1 で巻き戻せるが、プロセス中断・電源断には原子的でない。次の durable manifest + 起動時 reconcile で「元 snapshot または新 snapshot のどちらか一方が完全な形で残り再接続可能」の不変条件を再起動をまたいで保証する:
  - **前提: single-instance 保証**。本契約は同時に 1 プロセスのみが restore / reconcile / legacy 移行を実行することを前提とする。single-instance ガード（`tauri-plugin-single-instance` 等）の導入を**実装 PR1 の前提条件**とし、ガードなしで本契約を実装してはならない — 固定名の manifest / 退避名は多重プロセスに対して防御せず、後発 attempt の退避 rename が先発 attempt の旧 main を置換し得る（Codex 再レビュー P1-3）。**実装 PR1 確定形**: `tauri-plugin-single-instance = 2.4.3` を Rust plugin として mutation を行う setup より先に登録する（npm guest bindings 不要）。plugin 初期化が失敗した場合は setup mutation へ進まず起動を fail-closed 中止する
  - restore は最初のファイル mutation より前に durable manifest `{db_path}.restore_manifest` を作成する。manifest は (a) 一意 attempt ID（診断・テスト固定用）、(b) **退避対象の存在集合**（`{db_path}` / `-wal` / `-shm` それぞれの退避開始時点での有無）、(c) **phase**（`active` = 作成時 / `committed` = 新接続確立済み）を記録する。**manifest の不在を「復元完了」の判定に使ってはならない** — 現行実装（manifest 導入前）も同じ固定退避名 `.restore_backup` を使っており、manifest なしの退避遺物は「旧形式実装の任意時点中断の残骸（唯一の実データを含み得る）」と区別できない（Codex 再々レビュー P1-2）
  - **durability 契約**（Codex 再レビュー P1-2）: (a) manifest は「内容書込み → `sync_all` → 親 directory sync」の完了後にのみファイル mutation へ進む。(b) rename（退避・巻き戻し・元名復帰とも）は親 directory sync で永続化する。(c) 本体コピー完了後、`init_database` より前に新 main の `sync_all` + 親 directory sync を行う（userspace のコピー完了・page cache 経由の open 成功を永続化の根拠にしない）。(d) 成功時は新接続確立の直後（退避ファイル削除より前）に **phase=committed を原子的に durable 更新**（canonical 一時ファイル `{db_path}.restore_manifest.tmp` への書込み + `sync_all` + canonical 名への rename + 親 directory sync）する。cleanup は「退避ファイル群の unlink → **親 directory sync** → manifest unlink → 親 directory sync」の順で段階ごとに永続化する — 退避削除の永続化前に manifest を削除すると、電源断時の unlink 永続順序逆転で「manifest なし + 退避遺物あり」（fail-closed 行き）が**正常完了後に**出現し得る（Codex 第 4 round P2-1）。失敗時は巻き戻し完了後に manifest を durable 削除する。phase=committed の永続化前に退避ファイルを削除してはならない。(e) **cleanup 段階の失敗分類**（Codex 第 5 round P2-3 で精密化）: phase=committed への更新失敗は失敗点で 2 分する。(i) canonical 名への rename **前**の失敗（temp 書込み / sync / rename 自体の Err）= manifest は active **確定**。新接続を公開せず退避も削除せず Err — 次回起動の reconcile が active 一致分岐で旧データへ復帰する（既承認の巻き戻り受容窓と同じ挙動）。(ii) rename 成功**後**の親 directory sync 失敗 = **durability 不明**（名前空間上は committed 済みだが、電断をまたぐと active / committed のどちらへ回復するか確定できない）。新接続を公開せず退避も削除せず、unrecoverable（再起動必須）として返す — 事後状態を一意に断定せず、再起動時の reconcile が**実際に回復した canonical phase に従う**（active なら旧データ復帰、committed なら新 snapshot 採用。どちらも中核不変条件内）。この分類の operator 文言は**失敗を断定しない**: 「復元が完了したか確定できませんでした。アプリを再起動してください。」とし（unrecoverable 分類内の表示専用文言差し替え — 68 §68.7 の terminal 分岐・構造化識別子契約は不変）、結果は再起動後に確定する — 「失敗しました」と断定すると committed 回復（復元成功）時に事実と矛盾する（独立検証 round P2）。phase=committed 永続化後の cleanup 失敗（退避削除・manifest 削除）は復元成功を覆さない — committed manifest を残したまま新接続を返して warn を記録し、残骸は次回起動の reconcile（committed 分岐）が冪等に再処理する。ただし manifest unlink 成功後の親 directory sync 失敗では事後状態は「committed manifest 残置 **または** absent」のいずれか — committed なら次回 reconcile が再処理、absent なら（退避削除は既に durable のため）遺物なしの正常状態であり、どちらも安全に収束する。契約・テストはこの二値性を前提とし、単一状態を断定しない
  - 退避 rename は main → WAL → SHM の順で固定する（ファイル mutation は manifest 存在下でのみ行う）
  - 起動シーケンス（lib.rs）は DB の準備より前に reconcile を実行する: canonical manifest・**manifest 一時ファイル（`.restore_manifest.tmp`）**・`.restore_backup` 遺物のいずれかが存在する場合、**DB を開かず・新規作成もせず**、次の決定論的規則で解消してから通常起動に進む（temp を起動条件に含めないと temp-only 孤児が reconcile に到達せず残り続ける — Codex 第 5 round P2-1）
    - manifest **あり（phase=active）** + 退避側の実在集合が manifest 記録集合と**一致** = 退避完了後（本体コピー / 接続確立前）の中断。元名側に存在する DB 一式（main / WAL / SHM すべて — この attempt が生成した信頼できない世代）を削除してから、退避集合を rename で元名へ戻し、manifest を durable 削除する。記録集合に無い種別の元名側残骸（例: 元 DB が clean で WAL 無しと記録したのに `init_database` が生成した新世代 WAL が残る）もこの削除で必ず除去する — **存在ビットだけでは旧世代と attempt 生成世代を区別できないため、記録集合との一致/不一致を世代判定に使う**（Codex 再レビュー P1-1）
    - manifest **あり（phase=active）** + 退避側の実在集合が記録集合の**真部分集合**（退避ゼロ = mutation 未着手を含む） = 退避 rename 途中または未着手の中断。本体コピーは退避完了後にのみ始まるため、元名側に残るファイルは**旧世代の実データ** — 削除しない。退避側に実在するファイルのみ元名へ戻し（元名に同種別が存在する場合はそれを削除してから rename）、manifest を durable 削除する
    - manifest **あり（phase=active）** + 退避側の実在集合が記録集合の**部分集合でない**（記録に無い種別が退避側に存在する superset / mixed） = 本契約下では到達不能な状態（退避 rename は記録集合のファイルのみを対象とする）。自動解消せず起動中止（fail-closed + operator 可視化）とし、遺物を変更しない（Codex 再々レビュー P2-1）
    - manifest **あり（phase=committed）** = 復元は完了済みで掃除・記録だけが未完 → `{db_path}` 一式を正とし、退避遺物を削除する（reconcile はファイル操作のみで DB を開かない原則を保つ）。**manifest はここで削除しない** — committed manifest は operation_log 記録完了まで durable な pending marker として残す（メモリ上の記録要求は DB の準備の失敗や log 書込み前中断で恒久消失する — Codex 第 6 round P2 で棄却）。起動シーケンスは reconcile 完了 → legacy 移行判定 → DB の準備の後、確立した接続で**補完処理**を実行する。補完処理の結果は 3 値で定義する（Codex 第 7 round P2-1、行分類と集約は第 8 round P2）: 対象は `operation_type = "backup_restore"` の既存記録で、**行分類**を先に定義する — `detail_json` が NULL（現行実装 backup.rs が実際に生成する旧形式 row）/ valid JSON だが `attempt_id` キーなし / 別の attempt ID、はいずれも **`NoMatch`**（エラーではない）。malformed JSON / `attempt_id` の不正な型は **parse failure**。**集約順序**: (1) exact match の行が 1 件でもあれば **`AlreadyPresent`**（malformed 行が併存していても match が勝つ）/ (2) match が無く、lookup error または parse failure が 1 件でもあれば **`Failed`**（誤 INSERT による重複より安全側） / (3) 全行 NoMatch かつ error なしなら `system_repo::insert_operation_log`（summary に起動時確定の旨・detail_json に attempt_id）を実行し、成否で **`Inserted` | `Failed`**。`AlreadyPresent` と `Inserted` はどちらも**補完成功**として manifest を durable 削除する（一致記録の検出だけで manifest を残すと毎起動の再処理が続き残骸ゼロへ収束しない）。`Failed` のみ `tracing::warn!` で記録して manifest を残置し（次回起動で再試行）、**起動は中止しない** — 監査記録 1 件の補完のために可用性を犠牲にしない（独立検証 round 第 2 P2 — 持続失敗の escape hatch は restore 開始時検査の committed 例外が担う）。(e)(ii) の不確定文言を見た operator が再起動後に結果を確認する第一手段は操作ログの復元完了記録だが、この記録は **best-effort**（Codex 第 7 round P2-2）: `Failed` が持続する障害下では operation_log に現れないことがあり、その場合の確認手段は診断ログ（tracing）と復元対象日時のデータ内容確認である。「恒久欠落は構造的に発生しない」と絶対保証しない — escape hatch（committed 例外の最終試行失敗 + 削除）と両立する条件付き保証として規定する
    - manifest **なし** + 退避遺物あり = **旧形式実装（manifest 導入前）の中断残骸、または不明の遺物**。退避側が唯一の実データである可能性がある（現行実装で退避後・コピー前に中断したケース）ため、**自動削除せず**起動中止（fail-closed + operator 可視化）とする（Codex 再々レビュー P1-2。D5 実装の成功後掃除中断は phase=committed が識別するため、この分岐に落ちるのは旧形式・不明遺物のみ）
    - manifest が存在するが**読取・パース不能**（作成途中の中断による破損） = ファイル mutation は manifest の durable 化後にのみ始まるため、退避遺物が無ければ manifest のみ削除して通常起動へ進む。退避遺物が**ある**場合は自動解消せず起動中止（fail-closed + operator 可視化）とする
    - phase 更新の canonical 一時ファイル `{db_path}.restore_manifest.tmp` は **commit 判定に使わない**（Codex 第 4 round P2-2）: canonical manifest が存在する場合の temp は未 commit の残骸として durable 削除してから当該分岐を続行する。temp 単独（canonical manifest なし）の場合も先に durable 削除し、退避遺物の有無に応じて上記「manifest なし」系の規則を適用する — temp を残したまま reconcile を完了して「遺物ゼロ」を破ること、次回 restore の原子的更新（`create_new` 等）と衝突することを禁止する
  - **分岐要約表**（索引 — normative は上記の散文規則側。branch ID は §71.10 のテストが参照する。Codex 第 8 round 提案 #1 Adopt-with-changes）:

    | Branch | 観測条件 | Normative | Safety 分類 |
    |---|---|---|---|
    | T0 | temp（`.restore_manifest.tmp`）が存在 — **全分岐に先行**して durable 削除し、canonical・退避の判定はその後 | temp 規則 | 自動解消（前処理） |
    | R1 | manifest active + 退避実在集合 = 記録集合 | 一致分岐 | 自動解消（旧 snapshot 復帰） |
    | R2 | manifest active + 実在 ⊊ 記録 | 真部分集合分岐 | 自動解消（旧世代保全復帰） |
    | R3 | manifest active + 実在 ⊄ 記録（superset/mixed） | superset 分岐 | fail-closed 起動中止 |
    | R4 | manifest committed | committed 分岐 | 自動解消 + 補完継続（pending marker） |
    | R5 | manifest なし + 退避遺物あり | 旧形式・不明遺物分岐 | fail-closed 起動中止 |
    | R6 | manifest 読取・パース不能 + 退避なし | パース不能分岐 | 自動解消（manifest 削除のみ） |
    | R7 | manifest 読取・パース不能 + 退避あり | パース不能分岐 | fail-closed 起動中止 |

  - reconcile は**冪等**に設計する: 各分岐は現在の状態のみから解消先を決め、新たな中間状態を作らない。reconcile 自身が任意の時点で再中断されても（例: 一致分岐の巻き戻し途中で退避実在集合が真部分集合に減る）、再起動後の reconcile が同じ規則で残状態を一意に解消できる
  - restore 開始時に前回の manifest（phase=active）・manifest 一時ファイル（`.restore_manifest.tmp`）・`.restore_backup` 遺物のいずれかが残存している場合、restore を開始せず Err を返す（reconcile は起動時に完了しているはずで、実行中の残存は掃除失敗の兆候。fail-closed）。**例外: phase=committed の manifest のみ** — これは「復元完了済み・監査記録の補完だけが未完」の残骸であり（補完 INSERT の持続失敗で残り得る）、fail-closed で新規 restore を永久ブロックすると DB が健全なのに復元機能が使えなくなる。新規 restore 開始時に committed manifest が残っていた場合は補完処理（`AlreadyPresent | Inserted | Failed`）を最後に一度実行し、結果が `Failed` でも `tracing::warn!` を記録して durable 削除してから restore を開始する（operator が意図した新しい復元を旧 attempt の監査補完より優先する。この経路が log 保証を best-effort にする唯一の系列 — 独立検証 round 第 2 P2 + Codex 第 7 round P2-2）
  - reconcile 自体の失敗は起動中止（MNT-03-D4 と同じ fail-closed + operator 可視化）とし、遺物を残したまま DB の準備に進んで空 DB を作ることを禁止する
  - reconcile は **legacy 移行判定（22 §12）より前に**実行する。restore 中断で `{db_path}` が不在の間に legacy 移行判定が走ると「新 DB 無し」と誤認して旧 CWD DB を publish し得るため、順序は reconcile → legacy 移行判定 → DB の準備（open と PRAGMA → 版の読み → migration の前の控え〈22 §25〉→ `migrate_database`）で固定する
- Why: 退避 rename 後・コピー完了前に中断すると `{db_path}` が不在になり、現行起動は DB の準備が空 DB を新規作成して実データ（退避側に無傷で存在）を隠蔽する。manifest の記録集合は (1) 「`{db_path}` を信頼してよいか」（manifest の有無）と (2) 「元名側のファイルが旧世代か attempt 生成世代か」（退避実在集合と記録集合の一致/不一致）の両方を決定論化し、全中断タイミングで解消先が一意に決まる。存在ビットのみの固定 marker（本 D5 の旧案）では (2) を判定できず、「巻き戻しで退避に無い元名を削除する」と退避途中中断の旧 WAL 実データを失い、「削除しない」と restore 成功後中断の新世代 WAL/SHM が旧 main と混在残存する — どちらの単純規則にも反例が成立する（Codex 再レビュー P1-1）。phase=committed を退避削除より前に永続化するのは、成功後の掃除中断を「main 優先」で解消するためであり、**manifest の不在を commit 判定に使うと旧形式実装（同じ固定退避名を使用）の中断残骸 — 唯一の実データを含み得る — を成功後残骸と誤認して削除する**アップグレード境界の反例が成立するため、不在は fail-closed に送る（Codex 再々レビュー P1-2）。なお「新接続確立直後〜phase=committed 永続化前」の中断だけは、完了していた復元が reconcile で旧データへ巻き戻る（不変条件には違反しない安全側の挙動。operator は復元を再実行すればよく、この挙動は受容して文書化する）
- Rejected alternatives: 存在ビットのみの固定 marker `{db_path}.restore_inprogress`（本 D5 の旧案。上記の世代判定不能で棄却）/ **phase なしの manifest + 「manifest なし + 退避あり = 掃除中断」規則**（本 D5 の第 2 案。アップグレード境界で旧形式残骸の唯一の実データを削除する反例で棄却 — Codex 再々レビュー P1-2）/ attempt ごとの一意 staging 名（single-instance 前提下では固定退避名 + manifest 記録集合で決定論を確保でき、staging 名の列挙・掃除の複雑さに見合わない）/ reconcile なしで「退避があれば常に戻す」（成功後の掃除中断で完了済みの復元が巻き戻り、operator の操作結果を無効化する）/ 同期巻き戻し（ステップ 8）を「存在する退避だけ戻す」軽量手順にする（部分 migration が生成した新世代 WAL/SHM を残し世代混在を作る — reconcile 一致分岐と同一手順に統合。Codex 再々レビュー P1-1）
- 見直し契機: restore を接続 API ベース（`rusqlite::backup` 等)へ置き換えるとき、または multi-instance 対応が要件化されるとき
5. バックアップファイルを `{db_path}` にコピー
6. `db::init_database(db_path)` で新しい接続を作成
   - PRAGMA再設定＋マイグレーション実行が含まれる
   - 新しすぎる版の backup は差し替え後の open で拒否され、現在の DB に戻る（MNT-03-D11、22 §3.2。ステップ8の巻き戻しで `RestoreError::Recovered`）
6a. 復元した DB の PLU の記録の 1 組（`plu_slots` の全行と、`app_settings` の 3 つの key: 最後に照合した精算回数・最後に照合した日時・次の締めを待つ印）を、ステップ 2a で読んだ復元の前の DB のものにするか、backup のまま止めるかを決めて書き、PLU の対象の商品を全部未反映に戻す（MNT-01-D13、D-176）。1 つの TX で次の順に行う。どの読み書きが失敗しても、新しい接続を公開せずに閉じ、復元全体のステップ 8「失敗の場合」に進む。巻き戻せたときに `RestoreError::Recovered` を返す。
   1. 復元した DB の key `plu_register_snapshot_settlement_no` を読み、下の表で行を決める（最後の行〈読めない・行の欠け〉は、復元の前の DB の key の値に依らず、ほかの行より先に当てる）。精算回数は `plu_slot_repo::parse_settlement_no` で整数にして比べる（文字列のまま比べない。前の 0 のある値と無い値は等しい）
   2. PLU の対象の商品（`plu_target=1`）を全部 `plu_dirty=1` にする（`product_repo::mark_all_plu_targets_dirty`。下の表のどの行でも。対象が 0 件なら何も変えずに成功）。`plu_exported_at`・`updated_at`・対象でない商品は変えない
   3. 決めた行のとおりに PLU の記録を書く
      - 引き継ぐ行: `plu_slots` の全行（`plu_slot_repo::replace_all_slots`）と 3 つの key、枠と同じ照合の結果の `plu_register_snapshot_unrecorded_codes` を、復元の前の DB と同じにする。復元の前の DB に値がある key は、その文字列をそのまま書く。値が無い key は消す（backup の照合日時・待つ印を残さない）
      - 復元の前の DB に精算回数の key が無い行: 照合日時を消し、待つ印を書く（backup に精算回数の key が無くても書く）
      - ほかの引き継がない行: 照合日時を消す。復元の前の DB に待つ印があれば（読めたとき）待つ印を書く。backup の待つ印は消さない

   4. 同じTXで書出し識別値 plu_export_id を消す。全対象を未反映に戻すため、復元直前・控えのどちらの確認も使わない。
   5. 採番表（廃番・予約・次の値・番号入りCSV の準備の対応を含む）と app_settings の instore_issue_wait・instore_issue_baseline（未設定を含む）を一組で引き継ぐ。戻し直しでも待ち・基準を保つ。復元先にある予約を落とす表、回収不能の表、一度も発番していない初期のままの表（次の仲間 1・仲間 0 件・予約 0 件。新しい PC の表と見分けられない。待ちの間の戻し直しは待ち・基準ごと引き継ぐ）は採用せず、控えの採番表から発番待ちで始める。準備と復元が共有する `instore_code_repo::insert_csv_line` は、[30 §4.3](30-biz-product-service.md) の `write_one_row` に従う。PLUの待ちは下表で別に決める。
      - 準備の対応（30 §4.8 の BIZ-01-D13）は、採番表を採る枝でも採らない枝でも、次の決まりで残すものだけを引き継ぐ（REQ-104、TD-1307）。目的は、復元の後に準備し直しても、別の品の番号を写しに入れず、別の品を上書きの候補にしないことだ。そのうえで、キーのある予約を指す対応は失わない。ここで「番号＝商品キーの予約」は、`product_code` と `instore_code` が同じ予約を指す。商品コードが空の行に発番すると、番号がそのまま商品キーになり、この形になる。ほかの予約は「キーのある予約」と呼ぶ。
        - 引き継ぐ対応の元は、採番表を採るかどうかで決まる。今の採番表を採らないときは、控えの側の対応だけだ。採るときは、今の側と控えの側（以下、両側）の対応を合わせる。
        - そこから、次の 2 つを除く。1 つ目は、番号＝商品キーの予約を指す対応で、すべての復元で、どちらの側のものも除く（owner の決定 2026-12-16、repo 外の回答台帳 TD-1512）。2 つ目は、両側を合わせるときに、同じ（内容hash、元行）が両側で別の予約を指す組で、両方除く。
        - 残る対応は、どれも採った表の、キーのある予約を指す。対応を除いても、復元は止めず、予約も変えない。採番表を採るかどうかの判定も変えない。決まりは `AllocationTables::carry_csv_lines`（`db/instore_code_repo.rs`）の 1 か所が持つ。
      - こう決めた理由は 2 つある。まず、採った側の対応だけを残す形では足りない。控えを続けて戻すと、2 回目の復元が今の側（古い控えの表）を採り、新しい控えにしか無い対応を落とすからだ。次に、両側の対応を無条件に合わせる形でも足りない。番号＝商品キーの予約は、別々の DB が同じ番号を別の品に発番すると、（仲間、枝番、不変キー、店内コード）の 4 列まで同じになり、採番表を採るかの判定も採った表も、どちらの品の予約かを見分けない。しかも、商品コードが空の行では、準備が予約から商品コードと店内コードの両方を補う。新しい発番が要らないので、発番待ちでも止まらない。その対応を残すと、ある品の CSV の準備が別の品の商品コードと店内コードを行に入れ、別の品が上書きの候補になる。キーのある予約では、行が自分の商品コードを持つので、準備が補うのは、採った表がその商品キーに予約した店内コードだけだ。除いた行は 30 §4.8 の①が埋めないので、別の品の番号は入らない。
      - 今の採番表を採らない復元でも 1 つ目を除くのは、商品と対応が同じ控えに入っていても、同じ品を指す証拠にならないからだ。番号入りの写しの取込みは、番号と商品キーが同じ予約がもうあれば、その予約を保ったまま品を登録する（30 §4.3 の `assign`）。だから、品A の CSV を準備しただけの DB に、別の DB で同じ番号を取った品B の写しを取り込むと、商品は品B、対応は品A になる。その控えを新しい PC へ戻すと、品A の CSV が品B を上書きの候補にする。
      - 採らない形は 2 つある。作成日時まで比べて予約の出自を見分ける形は、復元の後に取った控えで破れる（予約は今の側、商品は控えの側のものになる）。食い違いを見つけたら復元ごと止める形は、復元できるかどうかが変わり、店で控えを戻せなくなる。
      - 対応を失った行を準備し直すと、次のことが起きる。番号＝商品キーの予約を指す対応を失うのは、商品コードが空の要採番の行で、準備し直すと別の番号を取りうる。その品がもう登録されているときは、行によって分かれる。元JAN も空の行は、新しい番号を取ることがあり（発番待ちの間は、その案内で止まる）、そのまま確定すると同じ品名の品がもう 1 つできる。これを準備や確定で止める検査は置かず、取込みの画面の案内で知らせる（60 UI-01c-D21、owner の決定 2026-12-16、repo 外の回答台帳 TD-1519）。同じ元JAN の色の行は、登録済みの品を相手にした行エラー（30 §4.8）になり、取り込まれない。今の採番表を採らない復元では、今の DB だけにある対応も引き継がないので、その行にも同じことが起きる。
   6. 両回復経路とも発行先の不変キーと予約を検査する。同じキーで番号が空なら戻し、一致なら保つ。欠落・不一致は予約を残し、売上・計数・PLU・印刷に渡さない。戻す番号を、復元先の別の品が元JANに持つときは、その元JANを空にしてから発行先へ戻す（TD-1278。番号を発行できたのは、その時点でその品がもうその番号を持っていなかったからで、控えの元JANは古い。その番号を元JANに持つ品を全部空にする。店内コードは変えない。発行先が控えに無い品でも空にし、再登録で同じラベルを使えるようにする）。空にした品は、不変キー・品名・番号・発行先のキーと品名を、このTXで `app_settings` の `restore_jan_cleared_products` にJSON配列で保存する（控えに残っていた一覧のうち、復元先で今も元JANが空の品に足す。0件なら空配列。JANを入れ直した後に取った控えの一覧に残る品は直し終わりで、保存せず、43 §43.9の結果にも入れない。ホームの件数と一覧の残数が同じ品を数える。68 §68.4）。控えの一覧は、keyが無いときだけ空とする。ある値を読めない・JSONとして解釈できない・行の形が違う（43 §43.9 の行の形の決まり。欄が 1 つ欠けても形が違う）ときは、空の一覧で置き換えず、復元全体のステップ 8 で巻き戻す（空で保存すると、JANを直す手掛かりが消える）。番号を、復元先の別の品が不変キーか店内コードで持つときは不一致で、元JANも予約も変えない（キーは変えられない）。これは直さない残りの限界（owner の決定、repo 外の回答台帳 TD-1282）: 控えで品Aのキーが番号X、今のDBでXが品Bの店内コード、今のDBにAが居ない組でだけ起きる。空のDBで使い始めた後に古い控えを戻すときと、2台で別々に登録した控えを戻すときに限る（アプリは商品を消さず、発番は使われている番号を飛ばすので、同じDBの続きでは起きない）。起きたとき、Bへの予約を引き継いでいれば（手順5で今のDBの採番表を採用した場合）、別の品AのキーXは書き換えず、XをBへ割り当てない（予約は残る）。Bが控えに居れば、Xでの販売番号の照会（`find_products_by_sales_number`）は不一致で、商品を渡さない。Aは「復元の後に直す品」の一覧に出ない。PCを替えるときに空のDBで使い始めない運用で避ける（[msi-distribution-runbook](../msi-distribution-runbook.md) の流れ6）。戻してよいかは30 §4.3の許す組（`instore_code::allows_pair`）で決める。決まりはBIZだけが持ち、CMDの `restore_backup` がその関数を引数で渡す（MNTはBIZを呼ばず、許す組の写しも持たない。`architecture_test.rs` の layer 依存 test が検査する）。各入口で品名（欠落時はキー）・番号・原因から復元画面へ案内する。採用した予約の発行先、手順2aで読めた商品と前回の一覧を不変キーと番号の組でまとめる。復元先に商品キーがある組を除き、残る組には復元の前の値の 1 組を添える（TD-1237・TD-1240・TD-1284・TD-1285、MNT-01-D14）。1 組は、その組について、手順2aで商品を読めたら商品のもの、次に有効な前回の一覧の行のもの、どちらにも無ければ `null`（準備だけの予約、商品も前回の一覧の行も読めなかった品）で、欄ごとに出どころを混ぜない（1 組の拾い方。この文が正本で、手順 2a・MNT-01-D14・43 §43.9 は引く。発注 1541 の Finding F6）。
      - 予約の有無は手順5で採用した採番表で組ごとに判定し直す。対応する予約がない組も一覧に残し、予約は作らない（TD-1232）。CSV準備だけの予約も、商品がなければ予約ありとしてキー・番号を残す。68 §68.4で対応済みにする操作はどちらの行にも使え、採番表を変えない（TD-1261）。
      - 43 §43.9の成功結果に渡す欠落品一覧を、このTXで復元先の `app_settings` の `restore_missing_products` にJSON配列で保存する（TD-1231。行の形は 43 §43.9）。0件なら空配列で置き換える。控えのDBに残っていた同じ key の値は読まずに置き換える（控えの時点の一覧で、どんな形・値でも復元の結果に響かない）。
   7. このTXで、復元先の `app_settings` の `restore_sales_reimport_since` に、選んだ控えの作成日時（43 §43.9 の `backup_created_at` と同じ文字列。file 名から読めなければ file 名）を書く（MNT-01-D15、TD-1290）。復元のたびに書く（前の復元の後に使う人が空にしていても、戻し直せば同じ値が入る）。控えのDBに残っていた同じ key の値は読まずに置き換える。

   8. 手順 4〜7 の結果を、同じ TX を確定する直前に読み直す（TD-1557）。書込みがエラーを返さず、一部の行にだけ反映されない場合があるためだ。次のどれかが違えば、復元全体のステップ 8「失敗の場合」に進む。
      - 採番表は、手順 5 で選んだ一式と一致する。準備の対応は、手順 5 で引き継ぐと決めたものだけを含む。
      - 商品ごとの店内コードと元JAN は、控えの値に手順 6 の変更だけを加えたものと一致する。空の欄に戻す番号は予約の番号と同じで、古い元JAN は該当する品のすべてで空になる。もともと違う番号や、戻せない組の値はそのまま残す。控えに発行先が無い予約は、商品が無いままでよい。
      - 書出し識別値、発番待ちと基準、欠落品と元JAN を空にした品の一覧、売上の取込みの印は、手順 4〜7 で決めた値と一致する。消すと決めた設定は残らない。

   | 復元の前の DB | backup の key | 復元した DB の PLU の記録 | restore の後の書出し |
   |---|---|---|---|
   | 精算回数の key が無い（一度も照合していない: 新しい PC・作り直した DB。前の版から更新して最初の照合の前） | どれでも | backup のまま（照合日時は消す）。待つ印を置く | 最初に読んだ SD では照合せず、それより後の締めの SD を読むまで止まる（[33 §16.3](33-biz-plu-export-service.md) 手順 2） |
   | key が整数 | 無い・整数として読めない・復元の前の DB 以下（等しいを含む） | 復元の前の DB の 1 組 | restore の前と同じ（復元の前の DB に照合日時があれば続けられ、無ければ次の照合まで止まる） |
   | key が整数 | 復元の前の DB より大きい | backup のまま（照合日時は消す）。待つ印は、復元の前の DB か backup にあれば置く | 次の照合まで止まる |
   | key が整数として読めない文字列（空文字・`i64` を超える値を含む） | どれでも | 復元の前の DB の 1 組（key はその文字列のまま。照合は今の規則〈key が読めなければ照合しない〉で止まったまま） | restore の前と同じ |
   | 読むときに SQL の error（3 つの key・`plu_slots` のどれでも）、または `plu_slots` の番号が 217〜5000 の全件と一致しない | どれでも | backup のまま（照合日時は消す）。待つ印は、復元の前の DB か backup にあれば置く | 次の照合まで止まる |

   引き継がないもの: 商品の側の列（`plu_exported_at`・`plu_target`・売価・名称。`plu_dirty` は手順 2 で決まり、復元の前の DB の値は使わない）と操作ログ。起動時の reconcile と `cleanup_committed` には足さない（ステップ 6a は `committed` の前に済むので、中断しても元の DB か、6a を終えた DB のどちらかが残る。MNT-01-D5 の不変条件のまま）
7. 成功の場合（**committed manifest は operation_log 記録完了まで durable な pending marker として保持する** — manifest を log より先に消すと「7d INSERT 前の中断で manifest / temp / 退避が全て無く reconcile 非起動 → log 恒久欠落」の反例が成立する。Codex 第 6 round P2）:
   a. manifest の phase を `committed` へ原子的に durable 更新する（MNT-01-D5: 退避ファイル削除より前が必須。**更新失敗時は新接続を公開せず退避も削除しない** — 失敗点により「rename 前 = active 確定の Err」と「rename 後 sync 失敗 = durability 不明の unrecoverable」に分類する。D5 durability 契約 (e)）
   b. 退避ファイルを削除（`.restore_backup` ファイル群の unlink 完了後、**親 directory sync で永続化**してから次へ進む — D5 durability 契約 (d)）
   c. `system_repo::insert_operation_log` で記録:
      - `operation_type`: `"backup_restore"`
      - `summary`: `"バックアップから復元しました: {ファイル名}"`（表示用 — attempt ID を自由文字列に埋め込まない）
      - `detail_json`: `attempt_id` キーに manifest の attempt ID を構造化格納する（`operation_logs` の相関データ規約 = tracking-system-tables の detail_json 用法に従う）。冪等突合は「`operation_type = "backup_restore"` で絞った記録の `detail_json.attempt_id` と manifest の attempt ID の一致」で行う — summary の部分一致照合は契約にしない（独立検証 round P2。restore 記録は低頻度のため索引の要否は実装 PR1 で判断）
   d. manifest を durable 削除する（unlink + 親 directory sync）。**7b〜7d の失敗は復元成功を覆さない** — committed manifest を残して warn 記録、新接続を返す（次回起動の reconcile が退避掃除・log 補完・manifest 削除を冪等に再処理）。manifest unlink 成功後の親 directory sync 失敗の事後状態は「committed 残置 / absent」の二値であり、どちらも安全に収束する（D5 (e)）
   e. 新しい接続と、手順6aの割当検査を反映した43 §43.9の `RestoreBackupResult` を返す。
   - 注: 7c INSERT 前に中断しても committed manifest が durable に残るため、次回起動の reconcile → 起動シーケンスが補完処理（`AlreadyPresent | Inserted | Failed` — reconcile committed 分岐の定義参照）で回収する。中断のみでは log は欠落しない。ただし補完 `Failed` が持続する障害下では best-effort（committed 例外の escape hatch で manifest が削除され得る — 詳細と fallback は reconcile committed 分岐参照）
8. 失敗の場合（ステップ5-6aでエラー）: 巻き戻しは **MNT-01-D5 reconcile の「一致」分岐と同一手順**で行う（存在する退避だけを戻す方式は、`init_database` の部分 migration が生成した新世代 WAL/SHM を元名側に残し、旧 main と混在させるため禁止 — Codex 再々レビュー P1-1）:
   a. 元名側の DB 一式（main / WAL / SHM すべて — この attempt が生成した信頼できない世代）を削除し、親 directory sync で永続化する
   b. manifest 記録集合の退避ファイルを rename で元名へ復帰する（`{db_path}.restore_backup` → `{db_path}`、WAL / SHM も記録集合に従う）
   c. 巻き戻し完了後に manifest を durable 削除する
   d. `RestoreError::Recovered` を返す（元のDBファイルは復元済みだが、接続は呼び出し元が再確立する必要がある）
   e. 巻き戻し（8a-8b）が失敗した場合 → `RestoreError::Unrecoverable` で致命的エラー（manifest は削除しない — 次回起動の reconcile が解消する）

**MNT-01-D13: restore は PLU の記録の 1 組を古い方へ戻さず、残せないときは次の照合まで書出しを止め、対象の商品を全部未反映に戻す（D-176）**

- 決定: ステップ 2a・6a のとおり。(1) 復元の前の DB の PLU の記録の 1 組（`plu_slots` の全行・最後に照合した精算回数・最後に照合した日時・待つ印）を、ステップ 6a の表で復元した DB へ残す。1 組は混ぜず、全部を復元の前の DB のものにするか、backup のままにするかのどちらかにする。残した後に照合日時があれば書出しを止めない（owner の決定、repo 外の回答台帳 TD-979）。(2) 残さないときは照合日時を消して次の照合まで書出しを止める。復元の前の DB に精算回数の key が無い（新しい PC）ときは待つ印を置き、戻した後に最初に読んだ SD では照合しない（[33 §16.3](33-biz-plu-export-service.md) 手順 2。owner の決定、repo 外の回答台帳 TD-982）。すでにある待つ印は、残さない行でも外さない。(3) 復元した DB の PLU の対象の商品を全部未反映（`plu_dirty=1`）に戻す（owner の決定、repo 外の回答台帳 TD-976）。位置はどれも復元した DB の open の後・manifest を `committed` にする前で、復元した DB への読み書きの失敗は復元の失敗（ステップ 8 の巻き戻し）にする。復元の前の DB を読むときの失敗では復元を止めない
- Why: restore は DB を backup の時点へ戻すが、レジは戻らない。PLU の記録を backup の時点へ戻すと、レジで使われている枠を空きと見て別の商品に割り当てうる（restore の前の最後の照合より古い SD で照合が成り立つ経路と、backup の後にレジへ書いた枠が空きに戻る経路）。1 組を引き継ぐと枠の表・精算回数・照合日時が restore の直前と同じなので、書出しを止める理由が無い（[33 §16.3](33-biz-plu-export-service.md) の gate が守るのは「読む前に空きを仮定しない」）。新しい PC には引き継ぐ 1 組が無く、戻した後に最初に読んだ SD の締めは、前の PC がレジへ入れた枠より前かもしれないので、その精算回数だけを覚え、それより後の締めの SD から照合する。商品の側（値段・名称・未反映の印）は backup の時点へ戻るので、レジと違う値のまま反映済みに見える商品を残さず、次の差分でレジをアプリの値にそろえる。`committed` の後には元の DB へ戻す経路が無い（7b 以降の失敗は復元の成功を覆さない）ので、失敗を戻せる位置は `committed` の前だけ
- Rejected alternatives: 置き場と引き継ぐ形と新しい PC の待ち方の比べは D-176 の Alternatives。位置について: `committed` の後・`cleanup_committed` の中で行う（失敗しても接続を返すので、古い PLU の記録の接続を公開しうる）/ 起動時の補完（`complete_reconciled_restore`）にも足す（ステップ 6a は `committed` の前に済むので要らない。前の版の DB の照合日時は、起動と復元の open が流す migration〈[22 §24](22-mnt-migration.md) の手順 6〉が消す。owner の決定 2026-11-26、repo 外の回答台帳 TD-912）
- Guarantee range: D-176 の Guarantee range が正本。restore の側の要点: 復元の前の DB を読むときに SQL の error が出たとき・`plu_slots` の行が欠けていたときは、読めた待つ印の外を引き継がず、引き継ぎで塞いだ 2 つの経路が残る。新しい PC への restore は引き継ぐものが無い。未反映に戻すのは印だけで、レジの中身は次の差分を CV17 でレジへ入れるまで backup の後の値のまま。書出しが止まっている間、PLU 書出しの画面が止まった理由と直し方を知らせる（33 §16.8、67 §67.9）
- 見直し契機: 照合済みの記録の持ち方を変えるとき。D-176 の Revisit（新しい PC に戻した後に次の締めまで止まること・restore の直後に対象の商品が全部未反映になることが店で困るとき）

**MNT-01-D14: 控えに無い品の一覧に、復元の前の値の 1 組を残す（TD-1284・TD-1285・TD-1288・TD-1292）**

- 決定: ステップ 2a・6a の 6 のとおり（owner の決定 2026-12-11、repo 外の回答台帳 TD-1284・TD-1285）。(1) ステップ 2a で、店内コード付きの商品ごとに、登録の画面の欄に当たる値の 1 組（43 §43.9 の `RestorePreviousProduct`。在庫数を含む）を復元の前の DB から読み、ステップ 6a の 6 が控えに無い品の行に添えて、保存の一覧（`restore_missing_products`）と復元の結果（43 §43.9）に同じ形で残す。51 §7.5 の再登録がこの 1 組を欄に入れて開く（UI-01b-D27）。(2) 1 組は商品の 1 行から作り、欄ごとに出どころを混ぜない。どの出どころから採るかは、ステップ 6a の 6 の拾い方が持つ（商品と前回の一覧の片方を読めなくても、もう片方から採れる 1 組を落とさない）。(3) 部門と取引先は ID でなく名前で持つ。(4) 在庫数はその時点の値を持つだけで、復元は在庫の記録を作らない・変えない。(5) 2 つの一覧の行の形の決まり（欄を全部持つ。欄の欠けは形の違い。要再確認の範囲の値の並びが違う行も形の違い）は 43 §43.9 の 1 か所が持つ。商品の写しがこの並びに合わない品は、ステップ 2a が商品から作る 1 組を使わず、商品キーと店内コードの組は残す（発注 1544 の Finding K1）。形が違う行の扱いは、復元先を読むステップ 6a は巻き戻し、復元の前の DB を読むステップ 2a は記録を残して続ける（MNT-01-D13 の「復元の前の DB を読むときの失敗では復元を止めない」のまま）。(6) 廃番の印（`is_discontinued`）も 1 組に持つ。登録の画面の欄には入れず、68 §68.4 の一覧が「前は廃番でした」と伝えるために使う（owner の決定 2026-12-11、repo 外の回答台帳 TD-1288。68 UI-11b-D18）。(7) 在庫が要再確認だった品は、当時の範囲（`stock_range`）も 1 組に持つ。在庫数（代表の値）は今までどおり初期在庫の欄に入れ、欄の下に範囲を見せる（owner の決定 2026-12-11、repo 外の回答台帳 TD-1292。51 UI-01b-D27）
- Why: 復元するのに復元の前の情報を絞らない（TD-1284）。前は不変キー・番号・品名・元JAN だけを残し、登録し直す画面は部門・売価などを空から入れ直す形だった。名前で持つのは、控えより後に足した取引先は戻した DB に無く、戻した後に足した別の取引先が同じ ID を取りうるため（ID で引くと黙って別の取引先になる）。名前は部門・取引先とも表で一意。1 組にするのは、品名は新しく売価は古い、のように時点の違う値が 1 品に混ざらないようにするため（MNT-01-D13 の 1 組と同じ考え）。行の形の決まりを 1 か所にするのは、読む所（MNT の 2 か所と画面）が欄の集合を別々に持つと、欄を足したときに片方だけ欠けを `null` と読むため。範囲を持つのは、復元の前に確かでなかった在庫（例: 7〜12）が、登録し直す画面で確かな 1 つの数に見えないようにするため（TD-1292）
- Rejected alternatives: 品名だけを残す・今のまま（どの品かは分かっても、部門・売価・在庫数を入れ直す手掛かりが無い。TD-1284 で owner が退けた）/ 欄を行の直下に 1 つずつ足す（「品名はあるが部門は無い」行を型が許し、読む所ごとに欄の有無を見ることになる）/ 部門・取引先を ID で持つ（上の Why）/ `plu_target` を持つ（再登録では毎回選ぶ。TD-1259）/ 在庫の記録を復元が作る（在庫は登録の画面の初期在庫で入れ、作られる記録は通常の登録と同じにする。TD-1285）/ 廃番の印を持たない（登録し直すと、前は廃番だった品が黙って表示中になる。TD-1288 で owner が退けた）/ 前は廃番だった品を廃番のまま登録する（登録の要求に廃番の欄を足すことになる。廃番に戻す操作は修正の画面に既にあり、登録し直すか一覧から外すかは使う人が選ぶ）/ 要再確認と範囲を持たない（代表の値が確かな在庫に見える。計画の変更の review 3 回目〈発注 1537〉の Finding 5。TD-1292 で owner が範囲を見せる形を選んだ）/ 要再確認の印と範囲の両端を別々の欄で持つ（印が真なのに範囲が無い行を型が許し、読む所に値の検査が要る。31 の `DerivedStock` と同じく、範囲があることを印にする）/ 範囲の値の並びを、読む所で確かめない（値の出どころは CHECK に守られた products の写しだけだが、保存した JSON を読む所は信頼の境で、上下が逆の範囲は欄が全部あっても「12〜7 個」と出る。発注 1541 の Finding C4）/ 範囲の値の並びに合わない商品の写しを、商品キーと店内コードの組ごと落とす（予約も前回の一覧の行も無い品は、登録し直す品があるという手掛かりまで消える。発注 1544 の Finding K1）/ 広げる前の形の行を読み替える道を作る（下の Guarantee range）
- Guarantee range: 値は、その品が欠けた復元の直前の products の値で、控えの時点の値ではない（戻し直しで前回の一覧から引き継いだ行は、最初に欠けた復元の直前の値のまま）。在庫数もそうで、ほかの品の在庫（控えの時点へ戻る）と時点がそろわない。売上が二重に引かれうるのは、初期在庫にもう反映されている売上が、登録の後に同じ品の在庫から再び引かれる場合に限る（取り込む売上なら、その行がこの品に照合され、在庫連動で在庫に反映されたとき。復元の前に取り込み済みだった精算をもう一度取り込む場合と、下の (c) の場合がある。発注 1544 の Finding K5）。「POS販売で在庫を減らす」をオフにして登録し直した品は、Z004 から取り込んだ売上では在庫が動かないので、その売上は二重にならない（手入力の売上はオフでも在庫を減らす。下の (d)。発注 1547 の Finding R2）。登録し直す前に取り込めば、この品はまだ登録が無く、その売上はこの品の在庫から引かれないので、この品では二重にならない（32 §15.3 手順 4。行は、商品に当たらなければエラー行になり、同じ元JAN を持つ別の品が戻したデータに居れば、その品に照合されうる）。そこで、登録の画面が順を知らせ（51 UI-01b-D29）、一覧の先頭の項目が売上の取込みへ導く（MNT-01-D15、68 UI-11b-D17。owner の決定 2026-12-11、repo 外の回答台帳 TD-1286・TD-1289）。順では合わない分（計画の変更の review 3 回目〈発注 1537〉の Finding 3、組み直した計画の review〈発注 1541〉の Finding C3・F4）: (a) 復元の前にまだ取り込んでいなかった精算は、入れた在庫数に入っていない。登録し直した後に取り込めば初めて引かれて合うが、順の案内のとおり登録し直す前に取り込むと、この品はまだ登録が無いので、この品の在庫から一度も引かれない。登録の画面は、この場合に初期在庫を棚の数に合わせる案内を添える（51 UI-01b-D29）。(b) 先に取り込んだ行が、同じ元JAN を持つ別の品に照合されると、その品の在庫から引かれる。欠けた品の初期在庫を棚の数に合わせても、当たった品の在庫は直らない。登録の画面は、取り込んだ記録の「明細」（売上データ取込みの「取り込んだ記録を見る」から開く CSV取込みの詳細。55 §55.11、65 §65.5。取込みの完了の画面は集計だけで、当たった品が出ない）で、この品の売上が別の品に入っていないかを確かめるよう求め（51 UI-01b-D29。発注 1544 の Finding K3）、当たった品の在庫は使う人が合わせる。(c) 初期在庫を棚の数に合わせた品は、数えた時までに売れた分が、もうその数に入っている。数えた日の精算を登録の後に取り込むと、その日の、数える前に売れた分が二重に引かれる。(d) 手で入れた入庫・廃棄・手入力の売上を入れ直すと、その分は入れた在庫数に重ねて効く。どれも、登録の画面で初期在庫を直すか（51 UI-01b-D27）、登録の後に棚卸しの「今の数を入れる」（73）で合わせる。順に関わらず合う仕組みは次の lane（[backlog](../backlog.md#restore-stock-baseline)）。1 組が無いのは、準備だけの予約、ステップ 2a で商品を読めず前回の一覧にも行が無いとき、新しい PC（復元の前の DB に商品が無い）。前回の一覧を読めなかったときは、一覧にしか無かった行（予約の無い品）と、一覧にしか無かった 1 組（前の復元で欠け、まだ登録し直していない品の値）は引き継がれない。予約の無い品を通常の商品登録で入れても、復元はその品と一覧の前の行を結び付けない（ステップ 6a の 6 は不変キーと番号の組で照合する）。その限界は次の項に書く。持たない値は 43 §43.9。広げる前の形（行の直下に `name`・`jan_code` を持ち、`previous` が無い）の一覧は、2 つの key を入れた lane（関門 21 の ①）の途中の版だけが書き、店へ出した版は書いていないので、読み替えず、形が違う行として扱う
- 予約の無い品を通常の商品登録で入れた後の限界（TD-1291 の帰結。発注 1541 の Finding C1・C2・F1 が合成の DB で確かめた。塞ぐのは次の lane の [backlog](../backlog.md#restore-unreserved-register)）:
  - 限界 (a): 登録の後に一覧の項目が消えるかは、付いた商品キーで分かれ、登録の前には分からない。前のキーと同じになれば（合成の例: 前のキーも付いた番号も `2402000010016`）、前のキーで商品が見つかり、項目は出ない。違えば（合成の例: 前のキー `2402000010016`、付いた番号 `2402010060018`）、項目は残る。
  - 限界 (b): (a) で残った項目を外し忘れると、次に開いたときも同じ項目が出る。登録済みかを確かめずにもう一度登録すると、同じ品が 2 件になる（合成の例: 初期在庫 4 を 2 度入れて 2 品・合計 8）。
  - 限界 (c): 前の行を外す前に同じ控えを戻し直すと、登録した品と前の行の 2 項目が並ぶことがある。並ぶのは、戻した先に登録した品が無く、前と新しい〈商品キー、店内コード〉の組が違うときだ（ステップ 6a の 6 の照合）。予約の有無は、採用した採番表で組ごとに付く。店内コードが同じでも、商品キーが違えば 2 項目になる（発注 1547 の Finding R1 の合成の例、TD-1298: 店内コードはどちらも `2402010030011` で、前のキー `2900000000087`〈元JAN をキーに持ち、後から店内コードを付けた品〉が予約なし、新しいキー `2402010030011` が予約あり）。外してから戻し直せば、登録した品の 1 項目だけになる。
  - 限界 (c) で 2 項目にならない場合（発注 1544 の Finding K2・G1、発注 1547 の Finding S1）: 前と同じキー・番号が付いた品は、前の行が残っていても同じ組にまとまり、1 項目になる（戻し直しがその予約を引き継げば予約あり）。元JAN を入れて単独の品として登録した品（元JAN が商品キーになり、店内コードを発行しない。30 §4.2 手順 3）は一覧に出ないので、前の行を外していれば 0 項目、外し忘れていれば前の項目だけになる。
- 見直し契機: 店へ出した後に行の欄を変えるとき（前の形の読み方を同じ変更で決める）。登録の画面の欄（`ProductCreateRequest`）が増えたとき。次の lane（在庫の基準の時点、復元で消えた記録の入れ直し。[backlog](../backlog.md#restore-stock-baseline)）で、入れる在庫数の時点を選び直すとき

**元JANを訂正した後の復元（TD-1356、未解決）**　控えの後に赤の元JANを訂正し、以前の番号で青を登録した場合、控えには訂正前の赤だけがいる。店内コードのない青は手順 2a の店内コード付き商品の読取りに含まれず、予約にも現れない。赤のキーが残るだけでは元JANの訂正が戻ったことも分からない。復元後、[未取込の精算](32-biz-csv-import-service.md)を現在の1候補だけで赤に付けるおそれがある。前のDBを読めない場合も含め、[確認方法を決める](../Plans.md#製品の未決判断)。

**MNT-01-D15: 復元のたびに、控えを取った日時を「控えより後の売上を取り込む」の印として残す（TD-1289・TD-1290）**

- 決定: ステップ 6a の 7 のとおり（owner の決定 2026-12-11、repo 外の回答台帳 TD-1289・TD-1290）。復元は成功のたびに、復元先の `app_settings` の `restore_sales_reimport_since` に、選んだ控えの作成日時（43 §43.9 の `backup_created_at` と同じ文字列）を書く。68 §68.4 の一覧の先頭の項目（68 UI-11b-D17）の印で、使う人が一覧から外すと空文字になる。品の 2 つの一覧（`restore_missing_products`・`restore_jan_cleared_products`）とは別の key に持つ。控えの DB に残っていた値は読まずに置き換える。書込みの失敗は復元の失敗（ステップ 8 の巻き戻し）にする
- Why: 復元は全部の品の在庫と売上の記録を控えの時点へ戻すので、控えより後の売上の取込みは、復元の後にいつも要る（TD-1290）。アプリは店が開いていた日を知らず、取り込み終わったかを決められないので、印を消すのは使う人にする。復元のたびに書くのは、戻し直すと売上の記録もまた控えの時点へ戻り、前に取り込み直した分も消えるため（外していても再び出るのが正しい）。別の key にするのは、2 つの一覧が品の行（43 §43.9 の行の形の決まり、品ごとの照会、ホームと一覧の件数）で、品でない項目を混ぜると読む所の全部に例外が要るため
- Rejected alternatives: 2 つの一覧のどちらかに行として混ぜる（上の Why）/ 復元の結果（`RestoreBackupResult`）に欄を足す（ホームの案内は同じ結果の `backup_created_at` で足りる）/ 取込みの記録を見て、取り込み終わったかをアプリが決めて消す（休みの日と取り込み漏れを見分けられない）/ 登録し直した品に在庫の基準の時点を持たせ、順に関わらず二重にしない仕組みを同じ lane に入れる（次の lane。TD-1289 で owner が選んだ）
- Guarantee range: 印は知らせるだけで、売上を取り込んだかは確かめない。売上の取込みのほかの、控えより後の記録（入荷・廃棄・手入力の売上に限らない。復元で消え、復元の前の DB には残る）は印の対象でなく、洗い出して入れ直しを促す一覧は次の lane（TD-1297。[backlog](../backlog.md#restore-stock-baseline)）。控えの file 名が §71.3 の規約に合わず作成日時を読めないときは file 名が入り、画面は日付を作り出さない（68 §68.4）
- 見直し契機: 次の lane を入れるとき（印を、在庫の基準の時点と入れ直す記録の一覧に置き換えるか）。取込みの画面の案内（60 UI-01c-D21）は、控えを戻したことのある DB かを、この key（`restore_sales_reimport_since`）の有無で読む。印を置き換えるときは、その判定の材料も替える

**重要: 失敗時の契約**
- `restore_backup` は失敗時に「退避復元済み」か「状態不明/未復旧」かを区別できる `Err` を返す（MNT-01-D4）。有効なDbConnectionは返さない
- **CMD層が `?` で早期returnすると、Mutex内がdummy接続のまま残り、以降の全コマンドが失敗する**
- CMD層は必ず `match` で処理する。`Err` パスの再接続は MNT-01-D4 に従う: 「退避復元済み」の場合のみ **no-create open** で再接続し、それ以外（状態不明/未復旧、または no-create 再接続の失敗）は unrecoverable（再起動誘導文言）を返す。create 能力のある `init_database` を復旧再接続に使ってはならない

**CMD 層の呼出し**: `settings_cmd.rs` の `restore_backup` が Mutex の接続を `std::mem::replace` で dummy と入れ替えて `backup::restore_backup` に渡し、`Ok` なら新しい接続を guard に戻す。`Err` は `handle_restore_failure` が分ける: `RestoreError::Recovered` だけ `backup::open_existing_database`（`SQLITE_OPEN_CREATE` なしの open）で再接続し、成功なら `restore_failed_recovered`、失敗なら `restore_failed_unrecoverable`。`Unrecoverable`・`DurabilityUnknown` は再接続せず `terminal_restore_error` が `restore_failed_unrecoverable`・`restore_durability_unknown` にする（画面の分岐は 68 §68.7）

**エラーハンドリング**:
- バックアップファイル不在 → `RestoreError::Recovered`
- コピー失敗 → 退避から復元を試みてから `Err` を返す
- init_database失敗 → 退避から復元を試みてから `Err` を返す
- 退避からの復元も失敗 → `RestoreError::Unrecoverable`（致命的。アプリ再起動が必要）
- phase=committed 更新失敗（rename 前） → 新接続を公開せず退避も削除せず `Err`（manifest は active 確定、次回 reconcile が旧データへ復帰 — D5 (e)(i)）
- phase=committed 更新の rename 後 directory sync 失敗 → durability 不明。新接続を公開せず退避も削除せず unrecoverable（再起動必須）を返す。再起動時の reconcile は実際に回復した canonical phase に従う — D5 (e)(ii)
- committed 後の cleanup / 記録（退避削除・log INSERT・manifest 削除）失敗 → 復元成功のまま warn 記録 + 新接続を返す。committed manifest が残っていれば次回起動が退避掃除・冪等 INSERT・manifest 削除を再処理する。manifest unlink 成功後の final sync 失敗のみ事後状態は「committed 残置 / absent」の二値（log は 7c で INSERT 済みのためどちらでも記録は保全、absent なら再処理も不要）— D5 (e)
- initial manifest write失敗後の canonical temp cleanup失敗 → 元の
  `RestoreError::Recovered` を維持し、temp path / cleanup errorを
  `tracing::warn!` へ記録する。error伝搬へ変えてD1/D4/D5の復旧分類を変えない

---

### 71.8 check_auto_backup

**関数要求**: 自動バックアップの条件を判定し、必要なら実行する。setup hook（起動時）とフロントエンドタイマー（60秒間隔。共通レイアウト〈UI-12〉が mount し、画面に依らない。UI-11b-D13）から呼ばれる

**シグネチャ**:
```
fn check_auto_backup(
    conn: &DbConnection,
    backup_dir: &Path,
) -> Result<bool, DbError>
```

戻り値: `true` = バックアップ実行、`false` = スキップ

**処理ステップ**:
1. `system_repo::get_setting(conn, "backup_enabled")` を取得
   - `None` or 値 ≠ "1" → `Ok(false)` を返す
2. 今日の日付を `YYYYMMDD` 形式で取得
3. `backup_dir` 内のファイルを走査し、今日のバックアップが存在するか確認
   - ファイル名が §71.3 の規約に完全に合い（`inventory_backup_{今日のYYYYMMDD}_{HHMMSS}.db`）、日付が今日のものがあるか。判定は一覧・掃除と同じ `extract_datetime_from_backup` の完全一致で行う（`backup.rs` の `collect_today_backup_names`）。作業名 `*.db.partial` と、規約に合わない名前（例 `inventory_backup_{今日}_manual.db`）は数えない（MNT-01-D7）
   - directory iterator の個別 entry error → 「entryなし」に変換せず
     `DbError::QueryFailed` を返し、backup作成・cleanup判定へ進まない
4. 今日のバックアップが1件もない場合:
   - `create_backup(conn, backup_dir)` を実行
   - `cleanup_old_backups` を実行（保持日数は **MNT-01-D3** の確定条件を満たす場合のみ）
   - `Ok(true)` を返す
5. 今日のバックアップがある場合:
   a. `system_repo::get_setting(conn, "backup_time")` を取得
   b. `None` or 空文字 → `Ok(false)` を返す（定時バックアップ未設定）
   c. `backup_time` を `HH:MM` 形式でパース。現在時刻と比較
   d. 現在時刻 < `backup_time` → `Ok(false)` を返す（まだ時間前）
   e. `backup_time` 以降に作成されたバックアップがあるか確認
      - ファイル名の `HHMMSS` 部分を `backup_time` と比較
   f. `backup_time` 以降のバックアップなし → `create_backup` + `cleanup_old_backups` を実行 → `Ok(true)`
   g. `backup_time` 以降のバックアップあり → `Ok(false)`

**エラーハンドリング**:
- `backup_dir` の読み取り失敗 → `DbError::QueryFailed` に変換
- directory iterator の個別 entry 取得失敗 → `DbError::QueryFailed` に変換し、
  今日のbackup有無を推測しない
- `backup_time` のパース失敗 → 定時バックアップをスキップ（`tracing::warn!` で警告）
- `create_backup` 失敗 → エラーをそのまま返す
- `backup_retention_days` の読取失敗・parse 失敗 → **MNT-01-D3** に従い cleanup をスキップ

**MNT-01-D6: filesystem failure の継続 / 伝搬境界**

- 決定:
  - restore開始前のmanifest temp cleanupのように、主失敗後の補助cleanupだけが
    失敗した場合はpath/error/context付きWARNを残し、元の復旧分類を維持する
  - `check_auto_backup`のentry走査失敗は「本日のbackupなし」にせず
    `DbError::QueryFailed`を返し、create/cleanupへ進まない
  - `create_backup` / `list_backups`のmetadata失敗は`size_bytes=0`へ変換せず、
    それぞれ既存の`DbError` / `std::io::Error`境界へ返す
- Why: 個別補助cleanupは後続reconcileで回収できるが、entry/metadata errorは
  backup有無・成功result・一覧内容を変え、「余分なbackup」または
  「size 0の成功」を作る。無観測の推測より明示的な一時失敗を選ぶ
- Compatibility: MNT-01-D1/D4/D5のrestore原子性、NotFound空、
  backup filename filter、保持日数、CMD/DTO/wire shape、利用者向け文言は不変
- Rejected alternatives: `.filter_map(|e| e.ok())` /
  metadata `.unwrap_or(0)` / restore temp cleanup errorを新しいfatal variantへ昇格
- 見直し契機: backup作成をatomic publish + explicit incomplete artifact管理へ
  置換するとき、またはCMD-11 service境界を再編するとき

**auto-backup entry failure 注入境界（監査順7 Plan Review P2-1）**:

production と test は次の同一 generic helper を通す。production 専用の別 collector、
test 専用 filename 判定、`#[cfg(test)]` だけの entry 処理関数を作らない。

```rust
fn collect_today_backup_names<I>(
    backup_dir: &Path,
    today_prefix: &str,
    entries: I,
) -> Result<Vec<String>, DbError>
where
    I: IntoIterator<Item = std::io::Result<PathBuf>>;
```

production は `read_dir` の各 `DirEntry` を
`entry.map(|entry| entry.path())` で上記 item 型へ変換して渡す。test は同じ helper
へ injected `Err(io::Error)` を渡し、`DbError::QueryFailed` と
create / cleanup 副作用なしを検証する。実装レビューでは public
`check_auto_backup` と failure-injection test の双方がこの helper を呼び、
entry error / filename filter の production-only / test-only 分岐が存在しないことを
明示確認する。

**MNT-01-D3: 破壊的 cleanup は保持日数を確定できた場合のみ実行**

- 決定: `cleanup_old_backups`（ファイル削除）を駆動する保持日数は、(a) `backup_retention_days` の読取が成功しかつ数値として parse できた、または (b) 設定行が存在しない（未設定 = 初期状態、既定 3 日を適用）、のどちらかの場合のみ確定とする。**DB error での読取失敗、および設定値はあるが数値として parse できない場合は、既定値へ fallback せず cleanup 自体をスキップ**して `tracing::warn!` を記録する（バックアップ作成の成否には影響させない）
- Why: 読取失敗を既定 3 日へ潰すと、例えば 90 日保持を設定済みの利用者の設定読取だけが失敗したとき、4 日目以降のバックアップを誤って削除する（監査 P3-1 の中核経路）。cleanup の skip は「バックアップが溜まる」方向の安全な失敗であり、次回成功時に自然回復する
- Rejected alternatives: 現行の `.ok().flatten().unwrap_or(3日)`（destructive fallback そのもの）/ parse 失敗も既定適用（未設定と設定破損を区別できず、破損時に削除が走る）
- 保持日数（既定 3 日、PC の日付で消す）を今のまま使うことは owner が決めた（D-162 の (1)、TD-673）。書込みの時の検査（1 以上の整数だけ保存する）も決めた（D-162 の (3)、TD-841。実装は backlog の項目）
- 見直し契機: 設定値の書込み時 validation（数値以外を保存不能にする）が導入され、parse 失敗経路が構造的に消えたとき

---

### 71.9 lib.rs 起動シーケンスの変更

起動時も22 §30の旧DB起点検査を通す。失敗で旧行を変えない。

**追加箇所**: `src-tauri/src/lib.rs` の `run` の setup で、DB の初期化（`prepare_database`）と操作ログの自動削除（`mnt::log_manager::cleanup_old_logs`）の後、State 管理（`app.manage`）の前に `run_startup_auto_backup` を呼ぶ

**migration の前の控え**（[22](22-mnt-migration.md) §25 の MNT-03-D26）: `prepare_database` の中で、版が 1 以上でアプリの最大より小さい DB は、最初の migration の前に `create_pre_migration_backup`（`create_backup` の手順に、検査の前に作業名の中の `plu_register_snapshot_at` を消す段を足したもの）で控えを作る（保存先は下の `resolve_backup_dir`。作れないか設定を読めなければ既定の `{app_data}/backups`、既定でもだめなら起動を止める）。`backup_enabled` を見ず、`cleanup_old_backups` を呼ばない。下の起動時の自動 backup はその後で、今のまま。

```
pub fn create_pre_migration_backup(conn: &DbConnection, backup_dir: &Path) -> Result<BackupResult, DbError>
```

```
// 自動バックアップチェック（起動時。lib.rs の run_startup_auto_backup の本体）
// backup_dir は設定値を優先、未設定/空ならデフォルト（app_data/backups）
// 設定読取の DB error 時はチェックをスキップして起動継続（MNT-01-D2）
match mnt::backup::resolve_backup_dir(&conn, &app_data) {
    Ok(backup_dir) => {
        if let Err(e) = mnt::backup::check_auto_backup(&conn, &backup_dir) {
            tracing::warn!(error = %e, "自動バックアップチェックに失敗");
        }
    }
    Err(e) => tracing::warn!(error = %e, "バックアップ保存先の設定読取に失敗（自動バックアップをスキップ）"),
}
```

**resolve_backup_dir（共通ヘルパー）**:
```
pub fn resolve_backup_dir(conn: &DbConnection, app_data: &Path) -> Result<PathBuf, DbError> {
    let setting = system_repo::get_setting(conn, "backup_path")?; // DB error は握りつぶさず返す
    Ok(setting
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| app_data.join("backups")))
}
```
全てのバックアップ操作（create/list/check/restore）はこのヘルパーで統一的にbackup_dirを決定する。

**MNT-01-D2: resolve_backup_dir は DB error と未設定を区別する（Result 化）**

- 決定: `get_setting` の DB error は `Err` として呼び出し元へ返し、既定ディレクトリへの fallback は「未設定または空文字」の場合に限る。本節の旧コード例（`.ok().flatten()` で両者を潰す形）は設計自体の欠陥だったため書き換えた（監査 P3-1 補強）。呼び出し元の契約:
  - lib.rs 起動時チェック: `Err` → `tracing::warn!` を記録して自動バックアップチェックをスキップし、起動は継続する
  - lib.rs 更新の前の控え（[22](22-mnt-migration.md) §25 MNT-03-D26）: `Err` → warn して既定の `{app_data}/backups` で作る（`cleanup` を呼ばない）
  - CMD 層（settings_cmd）: `Err` → internal error として返す（既存の error 変換規約どおり）
- Why: 設定済みの外部 backup path を DB error で読めないとき、無言で app data 配下へ fallback すると、バックアップの保存先誤認と、誤ったディレクトリに対する cleanup 実行につながる。「設定が無い」と「設定を読めない」は破壊的操作の前提として同値ではない
- D-032（復元前強制バックアップ、break-glass 含む）との整合: 当該経路は `create_backup` 呼び出し時に DB error が internal error として伝搬する既存挙動のままで矛盾しない
- Rejected alternatives: 現行どおり PathBuf を直接返し内部で warn だけ残す（呼び出し元が失敗を分岐できず、cleanup skip 等の安全側判断につなげられない）
- 見直し契機: backup 設定の保存構造を app_settings 以外へ移すとき

---

### 71.10 テスト方針

| テスト名 | 検証内容 |
|---------|---------|
| `test_create_backup_req901_creates_file` | VACUUM INTO でバックアップファイルが生成される |
| `test_create_backup_req901_filename_format` | ファイル名が `inventory_backup_YYYYMMDD_HHMMSS.db` 形式 |
| `test_create_backup_req901_data_integrity` | バックアップDBに現在のデータが含まれる |
| `test_create_backup_req901_logs_operation` | operation_type='backup_create' のログが記録される |
| `test_cleanup_old_backups_req901_deletes_expired` | 保持日数超過ファイルが削除される |
| `test_cleanup_old_backups_req901_keeps_recent` | 保持日数内のファイルが保持される |
| `test_list_backups_req901_returns_sorted` | 新しい順でBackupInfoが返される |
| `test_list_backups_req901_empty_dir` | 空ディレクトリで空Vecが返される |
| `test_restore_backup_req901_replaces_data` | リストア後にバックアップ時点のデータに戻る |
| `test_restore_backup_req901_nonexistent_file` | 存在しないファイルで `RestoreError::Recovered`（元の接続を壊さない） |
| `test_restore_backup_req901_runs_migration` | 古いバックアップ復元時にマイグレーションが実行される |
| `test_check_auto_backup_req901_disabled` | backup_enabled=0 でスキップ |
| `test_check_auto_backup_req901_no_backup_today` | 今日のバックアップなしで即実行 |
| `test_check_auto_backup_req901_already_backed_up` | 今日のバックアップありでスキップ |
| `test_check_auto_backup_req901_scheduled_time` | backup_time到達で2回目のバックアップ実行 |
| `test_check_auto_backup_req901_entry_error_propagates_without_creating_backup` | 個別entry errorをQueryFailedへ返し、create/cleanup副作用なし |
| `test_create_backup_req901_metadata_error_propagates_without_success_log` | metadata errorをsize 0成功へ変換しない |
| `test_list_backups_req901_metadata_error_propagates` | metadata errorでpartial/inaccurate listを返さない |
| `test_restore_req901_manifest_temp_cleanup_failure_warns_and_preserves_recovered_error` | temp cleanup failureをwarnし、元のRecovered分類を維持 |

**失敗注入テスト（実装 PR の完了条件、監査 P8b-3 起源）**: 成功系・早期 NotFound 系だけでは MNT-01-D1〜D5 の契約を検証できない。以下を restore / cleanup / 設定読取の実装変更と同じ PR に含め、ファイル名・存在の構造検査ではなく「障害後に元 snapshot または新 snapshot のどちらか一方が完全な形で残り、再接続可能」という意味的完了条件を検証する。

**fixture / 注入の必須条件（PR #14 Codex P2-4）**: 偽陽性（旧実装でも green になるテスト）を防ぐため次を必須とする。
- 実 WAL fixture: SQLite は最後の接続の clean close で WAL を checkpoint して削除するため、「書いて閉じただけ」の DB は WAL frame を持たない。`wal_autocheckpoint=0` を設定するか作成側接続を開いたまま保持し、**テスト実行前に WAL ファイルが非自明なサイズ（frame を含む）で存在することを assert** してから対象処理を実行する
- ファイル操作の失敗注入: destination collision や権限変更は OS ごとに失敗にならない場合がある（Rust の `rename` は既存 destination を置換し得る）。rename / copy / remove の失敗は **注入可能な file-ops 抽象（failpoint）** で決定論的に起こす
- checkpoint の成否判定: `PRAGMA wal_checkpoint(TRUNCATE)` は SQL としては成功しても busy を返し得る。テストは戻り行 3 列（busy / log / checkpointed）を検査し、busy = 1 の不完全 checkpoint を明示的に作る系を含める

| テスト | 検証内容 |
|---------|---------|
| restore 退避失敗注入（MNT-01-D1） | 上記条件を満たす実 WAL fixture で、WAL/SHM の退避 rename を failpoint で失敗させ、本体置換が行われず元 DB が WAL 込みで再接続可能なことを検証 |
| restore 成功系の WAL 意味論（MNT-01-D1） | checkpoint 完了/busy 両系で、restore 後の DB がバックアップ時点のデータのみを持ち、旧 WAL の変更が混入しないことを再 open + row 検証で確認 |
| 二重失敗の unrecoverable 化（MNT-01-D4） | 巻き戻し失敗を注入して main 不在の状態を作り、CMD 復旧が空 DB を新規作成せず unrecoverable を返すことを検証（現行の create-capable 復旧では空 DB が作られ recoverable に化けることの回帰固定） |
| 中断 reconcile（MNT-01-D5 / R1・R2・R4） | 各ファイル mutation・sync・manifest 操作の直後で処理を打ち切る failpoint で中断状態（R1 = phase=active の一致 / R2 = 真部分集合（退避ゼロ含む） / R4 = phase=committed / reconcile 自身の巻き戻し途中再中断）を作り、起動時 reconcile 後に元 DB 一式（または完了済み restore 結果）が**世代混在なく**再接続可能で遺物ゼロなことを検証。元 DB の WAL/SHM 有無 × 中断点の全組合せを含み、特に「clean な元 DB（WAL 無し記録）× restore 成功後 phase=committed 前の中断」で新世代 WAL が残らないことを固定する |
| 同期巻き戻しの世代掃除（MNT-01-D5 / ステップ 8） | 退避完了後に `init_database` の部分 migration で新世代 WAL/SHM を生成させてから restore を失敗させ、同期巻き戻し後に元名側へ新世代 sidecar が残らない（旧 main + 記録集合のみ）ことを検証（Codex 再々レビュー P1-1 の回帰固定） |
| fail-closed reconcile 分岐（MNT-01-D5 / R3・R5・R7） | (a) R5 = manifest なし + 退避遺物あり（旧形式実装の中断残骸を模した fixture）、(b) R3 = 実在集合が記録集合の部分集合でない superset、(c) R7 = パース不能 manifest + 退避あり — いずれも遺物を変更せず起動中止 + operator 可視化することを検証。(a) は退避側の実データが削除されないことを必須 assert とする（Codex 再々レビュー P1-2 の回帰固定） |
| R6 単独解消（MNT-01-D5 / R6） | 読取・パース不能な manifest + 退避遺物なしの fixture で、manifest のみ durable 削除して通常起動へ継続する（fail-closed に入らない・遺物ゼロ）ことを検証（Codex 第 9 round P3 の traceability 補完） |
| 補完処理の行分類・集約（MNT-01-D5 / R4、Codex 第 8 round P2 の回帰固定） | 既存 `backup_restore` 記録の fixture 5 種 — (1) `detail_json = NULL` の旧形式 row（現行実装が実際に生成する形）、(2) valid JSON だが `attempt_id` キー欠落、(3) 別 attempt ID、(4) malformed JSON、(5) exact match + malformed row の併存 — に対し、(1)(2)(3) = NoMatch として INSERT へ進み記録がちょうど 2 件（旧 + 新）になる、(4) = Failed で manifest 残置、(5) = AlreadyPresent が勝ち INSERT なしで manifest 削除、を検証 |
| cleanup durability 順序（MNT-01-D5 (d)/(e) / T0・R1・R4） | phase=committed 更新と cleanup の**各操作直後**の failpoint 中断で「manifest なし + 退避あり」（fail-closed 誤爆）に入らないことを検証（temp 残骸の前処理 = T0、rename 前中断の復帰 = R1、committed 再開 = R4）。oracle は中断点で分割する（Codex 第 5 round P2-2）: canonical への rename **前**（temp write / sync 直後）= temp を durable 削除して active 一致分岐で旧 snapshot へ復帰。rename の dir sync **完了後** = committed 分岐で冪等に完了。rename 後〜dir sync 前 = 実際に回復した canonical phase に従い旧 / 新 snapshot の**双方を許容**（temp を commit 判定に使わないことを assert）。cleanup（退避 unlink / dir sync / manifest unlink / dir sync）各操作直後 = committed 分岐で冪等完了（manifest unlink 後の sync 中断は committed 残置 / absent の双方を許容）。temp 残骸（canonical あり / temp 単独 × 退避有無）は**実 startup dispatcher 経由**で reconcile に到達し durable 削除され遺物ゼロになることを統合テストで固定（Codex 第 5 round P2-1）。phase 更新失敗の 2 分類（rename 前 = active 確定 Err / rename 後 sync 失敗 = durability 不明 unrecoverable + 非断定文言）と cleanup 失敗時の復元成功維持 + warn を固定する。**log 補完の恒久性**（Codex 第 6 round P2 の回帰固定）: 7c INSERT 直前 / 直後・manifest 削除直前の各中断、および committed 分岐再開時の `init_database` 失敗 → 再々起動、の全系列で operation_log の `backup_restore` 記録が**ちょうど 1 件**（`detail_json.attempt_id` 冪等）存在し manifest 残骸ゼロへ収束することを assert する。補完処理の 3 値 oracle（Codex 第 7 round P2-1/P2-2 の回帰固定）: (1) 7c INSERT commit 成功 → 7d 前中断 → 次回起動で `AlreadyPresent` → manifest durable 削除、で記録ちょうど 1 件 + 残骸ゼロ（既存一致 row + committed marker の専用 fixture）。(2) committed recovery → 補完 `Failed` 持続 → 新規 restore 開始で最終補完も `Failed` → warn + durable 削除で restore がブロックされず、log は best-effort（診断ログに warn が残る）という採用方針どおりの挙動。(3) active / temp / 退避遺物では committed 例外が発火せず従来どおり fail-closed。起動が warn のみで継続すること、manifest 残置で次回再試行されることを含む |
| single-instance ガード（MNT-01-D5 前提） | 二重起動時に後発 instance が restore / reconcile / legacy 移行へ到達しないことを検証（`tauri-plugin-single-instance` 等の導入は実装 PR1 の前提条件） |
| retention 読取失敗（MNT-01-D3） | `backup_retention_days` の読取 DB error / 非数値値を注入し、cleanup が実行されず（削除 0 件）warn が記録されることを検証 |
| retention 未設定（MNT-01-D3） | 設定行なしで既定 3 日が適用されることを検証（既存挙動の固定） |
| resolve_backup_dir の DB error（MNT-01-D2） | `get_setting` の DB error 注入で `Err` が返ることを検証（未設定/空文字 → 既定 dir と区別） |

**D-114 の追加（(a) の行は runtime の (a) が、PC の外の控えの行は (b) が入れる。test 名は runtime の lane が決め、`req901` と決定 ID を含める）**:

| 対象 | 検証内容 |
|---|---|
| MNT-01-D13 restore の後の PLU の記録 | ステップ 6a の表の行ごとに、返った接続の `plu_slots` の全行・3 つの key・書出しの gate を確かめる: 引き継ぐ行（`test_restore_backup_req907_carries_plu_record_set_from_current_db`）、引き継がない行と境（`test_restore_backup_req907_keeps_backup_record_and_stops_export_when_not_carried`）、読めない key・SQL の error・行の欠け（`test_restore_backup_req907_unreadable_or_incomplete_current_state_follows_dr2`）。復元した DB への読み書きを backup の中の trigger と BLOB の値で 1 つずつ失敗させると、`RestoreError::Recovered` で元の DB に戻り、復元した DB の接続を返さない（`test_restore_backup_req907_carry_write_failure_recovers`）。対象の商品だけが未反映に戻り、ほかの列は backup のまま（`test_restore_backup_req907_marks_all_plu_target_products_dirty`）。復元の前の DB に精算回数の key が無いときに照合日時が消え、精算回数は backup の値のまま（`test_restore_backup_req907_clears_snapshot_at_keeps_settlement_no`）。fixture を前の版の DB にすると、復元の open の migration が先に key を消すか trigger に当たるので、今の版で作る。restore と照合・書出しの通しは BIZ-04 の test が持つ（`src-tauri/src/biz/plu_export_service.rs` の `test_restore_*`） |
| MNT-01-D14 控えに無い品の一覧の、復元の前の値の 1 組 | ステップ 2a・6a の 6: 保存した一覧と復元の結果の行が同じ `previous` を持ち、値が復元の直前の products と一致する（部門・取引先は名前、`m` の品は cm、負の在庫数、廃番の印、要再確認の範囲）。1 組の拾い方（商品 → 有効な前回の一覧の行 → `null`）を、片方だけが読めない両方向と戻し直しで確かめる。照合の鍵は不変キーと店内コードの組（同じ店内コードで商品キーが違う 2 組は 2 行、同じ組は 1 行）。範囲の値の並びに合わない商品の写しは、組を残して 1 組だけを使わない。復元は在庫の記録を作らない（`test_restore_missing_req907_previous_set_keeps_products_values_right_before_restore`、`test_restore_missing_req907_previous_set_comes_from_product_then_valid_previous_list_then_null`、`test_restore_missing_req907_same_number_with_different_keys_are_two_rows_and_same_pair_is_one`、`test_restore_missing_req907_product_copy_with_stock_outside_range_keeps_pair_without_its_set`） |
| 43 §43.9 の行の形の決まり（MNT-01-D14 (5)） | 正しい行を型から作り、欄を 1 つずつ（入れ子の中も）除いた行と、範囲の値の並びが違う行を、形が違う行として扱う: 控えの `restore_jan_cleared_products` は巻き戻し、復元の前の DB の `restore_missing_products` は記録を残して引き継がない。広げる前の形も同じ（`test_restore_assignment_req907_unreadable_jan_cleared_list_in_backup_rolls_restore_back`、`test_restore_missing_req907_row_shape_rule_rejects_missing_fields_and_out_of_order_range`） |
| MNT-01-D15 売上の取込みの印 | ステップ 6a の 7: 復元の成功のたびに `restore_sales_reimport_since` が結果の `backup_created_at` と同じ文字列になる（直す品が 0 件でも、空文字にした後の戻し直しでも、控えの DB に別の値が残っていても）。書込みの失敗の注入で `RestoreError::Recovered`、元の DB の値は復元の前のまま（`test_sales_reimport_req901_restore_writes_backup_created_at_every_time_and_rolls_back_on_write_failure`） |
| ステップ 6a の 8 で設定を読み直す（REQ-901、MNT-01-D5） | `test_restore_wait_req901_ignored_setting_write_recovers_current_db` は、発番待ちの追加と書出し識別値の削除を別々に無視させる。どちらも `RestoreError::Recovered` の理由に該当の設定名が出る。開き直した元の DB の設定と採番表は、すべて復元の前と一致する。 |
| ステップ 6a の 8 と発番の再開（REQ-901・REQ-907、TD-1557） | `test_restore_assignment_req901_*` は、番号の補完や一部の元JAN の消去が無視された場合と、最後の書込みで別の番号に変わった場合に、元の DB に戻ることを確かめる。`test_restore_wait_req907_ignored_write_rolls_back_reconcile_and_retries_once` は、33 §16.3 の発番の再開で、採番表が予定どおり進むことと、待ちと基準が消えることを確かめる。一部の仲間の枝番、次の仲間番号、待ち、基準のどれかの更新が無視されれば照合全体が戻り、再試行で一度だけ進む。 |
| ステップ 6a の 5 準備の対応の引継ぎ（REQ-104、TD-1307・TD-1512） | `test_restore_csv_lines_*`（`src-tauri/src/mnt/restore.rs`）: 今の採番表を採る復元の後に、訂正版を準備し直すと前と同じ番号が入る（`…_single_restore_keeps_lines_of_reused_reservations`）。控えを続けて戻しても、後の控えにしか無い対応が残る（`…_consecutive_restores_merge_lines_of_later_backup`）。番号＝商品キーの予約を指す対応は、6 つの操作列のどれでも 0 行になり、準備し直した行は新しい番号を取って、別の品を上書きの候補にしない（`…_keyless_1_*`〜`…_keyless_6_*`）。同じ組が両側で別の予約を指すと、その組だけが 0 行になる（`…_line_pointing_at_different_reservations_is_dropped`）。今の採番表を採らない復元では、控えの、キーのある予約を指す対応だけが残る（`…_backup_allocation_keeps_only_lines_of_keyed_reservations`）。対応の書込みを控えの中の trigger で失敗させると、`RestoreError::Recovered` で元の DB に戻る（`…_line_write_failure_recovers_current_db`）。書込みが error なしに 0 行で終わる trigger でも同じで、対応の書込みと、控えの採番表を採る復元の予約の書込みの 2 通りを確かめる（`…_ignored_line_write_recovers_current_db`、`…_ignored_reservation_write_recovers_current_db`）。控えを戻した後に、商品コードを書いた CSV が登録済みの品の上書きになり、番号と採番表が変わらない（60 UI-01c-D21 の直し方。`…_fixed_csv_with_product_code_overwrites_registered_item`、`…_fixed_csv_with_new_items_keeps_number_of_fixed_item`） |
| MNT-01-D7 作業名 | `VACUUM INTO` の失敗・検査の失敗を注入し、正式名の file が無く、作業名の file が消え、成功の操作ログが無い。作業名の削除の失敗も注入すると `tracing::warn!` で、次の `create_backup` の手順 3 が消す（中断の残りと同じ）。前回の作業名の掃除は規約に合う名前の `.partial` だけを消し、`notes.db.partial` 等を残す |
| MNT-01-D7 公開 | 同じ名前の正式名が既にあるとき、既存の file の bytes が前後で同じで、作業名が消え、`DbError::QueryFailed`（§71.4.1）。注入した file 操作の記録で `sync_file` → 上書きしない公開 → `sync_parent` の順。sync・公開・親 directory の sync の各点の失敗で、成功の操作ログが無い |
| MNT-01-D7 今日の判定 | 作業名 `inventory_backup_{今日}_{HHMMSS}.db.partial` だけ、または規約外の `inventory_backup_{今日}_manual.db` だけがある dir で `check_auto_backup` が backup を作る（今日の backup と数えない） |
| MNT-01-D10 | `{tmp}/CASIO/SR500_550_4000` を置き、`backup_dir = {tmp}/backups`（まだ無い sub folder）にした `create_backup`・`cleanup_old_backups` と、§71.11 の用意・写しが、何も書かず・消さずに失敗する（`backup_dir` の直下だけを見る実装と、IO-09 の `resolve_register_sd_root` を流用する実装が red）。書く先の固定（`pin_to_volume`）: 判定の後に `backup_dir` の途中の link の指す先をレジの SD を模した folder へ替える注入で、SD を模した folder の一覧と bytes が前後で同じ。別の folder への link を含む保存先は実体の folder に作る。`..`・`.` を含む保存先は判定と作成が同じ folder。固定できない保存先は何も書かない |
| MNT-01-D8 用意 | 取外し可能でない root・レジの SD の root を拒む。目印が既にある媒体は同じ `medium_id` を使い、写しの file を消さない |
| MNT-01-D8 写し | 用意していない（`NotPrepared`）・媒体が見えない（`MediumMissing`）ときは何も書かず `last_success` を変えない。写しの成功で正式名の file・`last_success`（hash を含む）が残る。同じ名前・同じ size が既にあれば写さない。写す元が共有の検査に通らない（壊れた・空の・このアプリのものでない正式名）と、媒体に何も書かず `last_failure` が `source_unverified`、`last_success` は前後で同じ |
| MNT-01-D8 中断 | 公開の前（copy・`sync_all`・公開そのもの）の失敗の注入: 正式名が無い、`last_success` が前後で同じ、`last_failure` が `io` / `storage_full`、次の呼出しで作業名が消えて写り `Copied`。公開の後（親 directory の sync）の失敗の注入: 検査済みの正式名が残り、`last_success` は前後で同じ、`last_failure` が `io`、次の呼出しは `UpToDate`（状態を変えない）、PC の中に新しい backup を置いた後の呼出しで `Copied` と `last_success` の更新 |
| MNT-01-D8 媒体の固定 | 探した後に媒体の目印の `medium_id` を別の値に替える（注入）と、その媒体に以後書かず、正式名・掃除の変化が無い。替える時点は作業名へ写す直前・公開の直前・掃除の直前の 3 つで、それぞれ「作業名への copy を呼ばない」「公開を呼ばない」「`OFFSITE_KEEP` を超える古い写しを 1 本も消さず、成功の記録を書かない」を別々に見る（後段の確かめ直しに拾わせない） |
| MNT-01-D8 reparse point | 媒体の `InventoryBackup` を別の一時 directory への symbolic link にすると、用意は `Redirected`、確認はその媒体を用意済みとしない。転送先の folder の一覧と bytes が前後で同じ。目印の作業名（`offsite-medium.json.tmp`）を媒体の外の file への link・dangling link にした用意も `Redirected` で、外の file を書き換えず・作らず、目印を書かない。掃除は規約の名前の link を写しに数えず・消さない（link と本物 30 本で、本物が 30 本残る） |
| MNT-01-D8 排他の poison | lock を持った thread を panic させた後も、確認・用意・作り直し・やめるの入口が結果を返す（test は終わりに lock の poison を外す） |
| MNT-01-D6 公開後のサイズ取得 | `test_create_backup_req901_metadata_error_propagates_without_success_log`（`src-tauri/src/mnt/backup.rs`）は `fail_metadata` で公開後の正式名だけに失敗を注入する。エラーに「サイズ」を含み、保存先に 1 ファイルが残り、成功の操作ログはない。公開前の手順 4a での失敗は MNT-01-D7 作業名の行で見る |
| MNT-01-D8 照合 | 読み戻しの bytes を注入で変え、作業名の file が消え、正式名の file が無く、`last_failure` が `verify_mismatch` |
| MNT-01-D8 保持 | 名前の日付が今日以前の正式名の写しが `OFFSITE_KEEP` を超えると古い順に消え、今写した file（今日以前の名前の新しい順で `OFFSITE_KEEP` 本目より後になる場合で確かめる）と作業名でない他の file（目印・名前の規約に合わない file）を消さない。名前の日付が今日より後の写しは MNT-01-D12 の行 |
| MNT-01-D8 状態 | 状態の file が壊れていると写さずに `StateUnreadable` を返し、状態は「控えが古い」側に倒れる（黙って `NotPrepared` にならない）。`OFFSITE_STALE_DAYS` の境界（2 日前は古くない・3 日前は古い）。`local_backup_old` は §71.11.4 手順 2 の写す元（§71.11.5）が無い・3 日以上前で `true`、2 日前で `false`、一覧の失敗で `false` |
| MNT-01-D8 やめる | 状態の file（読める・壊れた・`format: 2` の 3 つ）で `stop_offsite_backup` が、元の bytes を `offsite-backup.json.stopped-*` に残し、`offsite_status` が `prepared = false`・`stale = false`。媒体の `InventoryBackup` の一覧と bytes、PC の中の backup の一覧が前後で同じ。また用意すると同じ `medium_id` で写る。移せない注入で `StopFailed`、状態の file は元のまま。移した後の親 directory の sync の失敗の注入で `StopFailed`・`offsite_status` が `prepared = false` |
| MNT-01-D8 作り直し | 壊れた状態の file と目印のある媒体で `reset_offsite_state` が、元の bytes を `offsite-backup.json.unreadable-*` に copy し、状態の file を新しい内容に置き換え、媒体を登録し直し、写す（新しい backup があれば `Copied`）。`format` が 1 でない数の状態は `StateUnsupported`、媒体が 0 本なら `NoMediumAttached` で、どちらも状態の file の bytes と app data の一覧が前後で同じ。手順 4〜6 の置き換えまでの各点の失敗の注入で `StateResetFailed`、状態の file の bytes が元のまま、`offsite_status` が `state_unreadable`、押し直しで回復する。置き換えの後の親 directory の sync の失敗の注入で `StateResetFailed`・`offsite_status` が `prepared = true`・`last_failure_kind = None`（`state_unreadable` でない）。手順 7 の写しの失敗の注入で §71.11.4 の失敗・`offsite_status` がその `last_failure_kind`。手順 7 の中の成功の記録の置き換えの後の親 directory の sync の失敗の注入で、結果が `Copied`（成功のまま、§71.11.4 のエラーの表）・`offsite_status` が `stale = false`・`last_failure_kind = None` |
| MNT-01-D11 | `backup_dir` を媒体の `InventoryBackup` そのものにした場合と、別の一時 directory の symbolic link でそこを指した場合の両方で、用意が `BackupDirIsMediumFolder` で何も書かず（目印・状態の file ができない、媒体の一覧と bytes が前後で同じ）、用意の後に `backup_dir` をそこへ替えた確認が `BackupDirIsMediumFolder`・`last_failure.kind = backup_dir_is_medium_folder`・`last_success` と媒体の一覧と bytes が前後で同じ（判定を消すと `UpToDate`、文字列で比べると link の case が通って red）。`check_backup_dir_choice` は目印のある媒体の `InventoryBackup`（直接・link）を止め、`InventoryBackup` の中の folder・媒体の root・目印の無い媒体の `InventoryBackup` は `Ok`（判定を前方一致にすると red） |
| MNT-01-D12 | 写す元: 今日の `23:59:59` の名前の file と明日の `00:00:00` の名前の file がある dir で、今日の file が写り、明日の file は写らない（比べる先を明日にしても、今日を外しても red）。先の日付の file だけなら `NoLocalBackup` で何も書かない。成功の記録: 時計が先のときに写した記録は、時計が直った後の `offsite_status` が無いものとして返し（成功の 3 項目が `None`・`stale = true`、媒体が見えなくても同じ）、今日の backup を写すと記録の `at` が今の時刻、`file_name` が今日の file に置き換わって `stale = false` になる。時計が戻っている間も、その日付の backup が写る。`local_backup_old` は先の日付の file を数えない。写した日と控えの日付の片方だけが先の記録は、今までどおり古い方から数える。状態の file は `offsite_status` で変わらない。媒体の掃除: 媒体に先の日付の名前の写しが 30 本、今日より前の名前の写しが 5 本あるとき、今日の file を写した後に 36 本の全部が残る（名前の全部で 30 本を数えると今日より前の 5 本が消えて red）。先の日付の名前が無い媒体では、今日以前の名前が 30 本ちょうどなら消えず、31 本なら最も古い 1 本だけが消える |
| MNT-01-D9 | 新しすぎる版・`quick_check` の失敗・読めない file の 3 つを `inspect_backup` が区別し、どれも対象の file と folder を変えない（hash と folder の一覧が前後で同じ、journal の file を作らない）。空の file・`schema_versions` の無い DB・版 0 の DB・必須の表の無い DB は `Err`（読めない控え） |

---

### 71.11 PC の外の控え（MNT-01-D8、D-114）

**関数要求**: 確かめ済みの最新の backup file（§71.4、MNT-01-D7）を、利用者が用意した取外し可能な媒体（USB メモリ）へアプリが自動で写し、読み戻して同じ bytes かを確かめ、最後に PC の外へ写せた日時を画面に出せる形で残す。PC の故障・盗難・火事で PC の中の DB と backup を同時に失っても、媒体から戻せるようにする（`docs/backlog.md` の「backup に、PC の外のコピーと復元の実証が運用として設計されていない」、owner 決定 2026-10-07「外付けの保存先へ自動で書き、確かめて画面に出す」）。

アプリの仕組みは運用の型（差しっぱなし・2 本の入れ替え 等）に依らない: 用意した媒体が PC に見えている間に、まだ写していない最新の backup を写す。運用の型と脅威への耐性の比較は §71.11.6 と D-114。

#### 71.11.1 型と保存の形

```
// 媒体の目印。媒体の root の下の folder に置く: {root}\InventoryBackup\offsite-medium.json
#[derive(serde::Serialize, serde::Deserialize)]
struct OffsiteMediumMarker {
    format: u32,          // 1
    medium_id: String,    // 用意したときの uuid v4（既存の `uuid` crate）
    label: String,        // 「控え 1」「控え 2」…（PC 側の状態の札の最大の N + 1。媒体に貼る札と同じ名前）
    prepared_at: String,  // YYYY-MM-DD HH:MM:SS（ローカル時刻）
}

// PC 側の状態。DB の外に置く: {app_data_dir}\offsite-backup.json
#[derive(serde::Serialize, serde::Deserialize)]
struct OffsiteState {
    format: u32,                              // 1
    media: Vec<OffsiteMediumEntry>,           // この PC で用意した媒体
    last_success: Option<OffsiteCopyRecord>,
    last_failure: Option<OffsiteFailureRecord>,
}
struct OffsiteMediumEntry { medium_id: String, label: String, prepared_at: String }
struct OffsiteCopyRecord { at: String, file_name: String, medium_id: String, sha256: String }
struct OffsiteFailureRecord { at: String, kind: OffsiteFailureKind, medium_id: Option<String> }

enum OffsiteFailureKind {   // wire は snake_case
    RegisterSd,             // 書く先がレジの SD（MNT-01-D10）
    NotRemovable,           // 取外し可能な drive でない
    StorageFull,            // 媒体の空きが足りない（io::ErrorKind::StorageFull）
    VerifyMismatch,         // 読み戻しの bytes が元と違う
    Io,                     // その他の読み書きの失敗（写す途中の抜去・媒体の入れ替わり・同じ名前の正式名がある を含む）
    StateUnreadable,        // PC 側の状態の file が読めない・形が違う
    SourceUnverified,       // 写す元の backup が共有の検査（§71.12）に通らない
    BackupDirIsMediumFolder, // PC の中の保存先（backup_dir）が媒体の InventoryBackup と同じ実体の folder（MNT-01-D11）
}
// mnt::offsite の関数が返す失敗。上の 8 値と同じ名前の 8 つに、用意（§71.11.2）だけが返す 2 つと、記録の作り直し（§71.11.5a）だけが返す 3 つと、やめる（§71.11.5b）だけが返す 1 つを足す
enum OffsiteError {
    RegisterSd { sd_folder: PathBuf },   // 見つけた {root}\CASIO\SR500_550_4000（root は drive 文字の形。43 §43.8.2 の表の文が名指す）
    NotRemovable, StorageFull, VerifyMismatch, Io, StateUnreadable, SourceUnverified,
    BackupDirIsMediumFolder, // 用意・確認・保存先の選択の確かめ（§71.11.5c）が返す
    MarkerUnsupported,      // 用意だけ: 媒体の目印の format が 1 でない（新しい版のアプリが用意した媒体）
    Redirected,             // 用意だけ: 媒体の InventoryBackup・目印・目印の作業名が reparse point（§71.11.3 の「reparse point を追わない」）
    StateUnsupported,       // 作り直しだけ: 状態の file の format が 1 でない数（新しい版のアプリの記録）
    NoMediumAttached,       // 作り直しだけ: 用意済みの目印のある媒体が 1 本も見えない（何も変えない）
    StateResetFailed,       // 作り直しだけ: 新しい記録の作業名・原本の退避の copy・置き換え・置き換えの後の親 directory の sync の失敗（置き換わったかは offsite_status で読む、§71.11.5a）
    StopFailed,             // やめるだけ: 状態の file を退避名へ移す・親 directory の sync の失敗（移ったかは offsite_status で読む、§71.11.5b）
}
// OffsiteError::kind() -> Option<OffsiteFailureKind>: 同じ名前の 8 つは Some(同じ値)、MarkerUnsupported・Redirected・StateUnsupported・NoMediumAttached・StateResetFailed・StopFailed は None
// （用意の失敗で何も書かないので last_failure に残さない。CMD は 43 §43.8.2 の表の固定の文に写す）

const OFFSITE_DIR_NAME: &str = "InventoryBackup";
const OFFSITE_KEEP: usize = 30;        // 媒体ごとに残す写しの数（名前の日付が今日以前の写しの新しい順。§71.11.4 手順 4g）
const OFFSITE_STALE_DAYS: i64 = 3;     // これ以上前なら「控えが古い」（店主の許容〈3 日程度前まで戻れれば OK〉、repo 外の回答台帳 L-220）
```

- 写しの file 名は §71.3 の規約のまま（`inventory_backup_{YYYYMMDD}_{HHMMSS}.db`）。媒体の上の作業名は `{ファイル名}.partial`。
- 目印と状態の file は 2 つとも、作業名へ書いて `sync_all` → 置き換え（restore の `replace`。§71.4.1 の最後）→ 親 directory の sync の順で公開する（restore の manifest〈MNT-01-D5 の durability 契約 (a)・(d)、`mnt/restore.rs` の `write_manifest`〉と同じ。途中で止まっても前の内容が残り、rename の後の電源断で名前が消えない）。
- PC 側の状態の file の `format` が 1 でない・形が違うときは「読めない」（`StateUnreadable`）とし、上書きしない（新しい版のアプリの状態を古い版が壊さない）。読めない記録は、バックアップ画面の「記録を作り直す」（§71.11.5a）が元の bytes を別の名前へ写して残してから、新しい内容で置き換える。`format` が 1 でない数の記録は退避もしない（`StateUnsupported`）。媒体の目印も `format` が 1 でなければ書き換えず、その媒体に書かない（§71.11.2 手順 4、§71.11.3）。
- 状態を DB（`app_settings`）に置かない: 復元で DB が過去へ戻ると、媒体の一覧と「最後に写せた日」も戻り、用意した媒体を忘れて黙って写さなくなるため。

#### 71.11.2 prepare_offsite_medium

**関数要求**: 利用者が選んだ USB メモリを、PC の外の控えの保存先として用意する（目印を置き、PC 側の状態に登録する）。

**シグネチャ**:
```
fn prepare_offsite_medium(
    app_data_dir: &Path,
    backup_dir: &Path,      // 手順 6 の写しの元（§71.11.4 と同じ）
    selected: &Path,
) -> Result<OffsiteMediumView, OffsiteError>

struct OffsiteMediumView { label: String, drive_root: String, newest_copy: Option<String> }
// newest_copy: 媒体の InventoryBackup\ の最新の正式名（§71.3 の規約に完全に合う名前、reparse point の entry を除く）の file 名。無ければ None
```

**処理ステップ**:
1. `selected` を、見えている取外し可能な drive の root（§71.11.3 の列）のうち `selected` を含むものにする（component ごとに比べ、Windows は ASCII の大文字小文字を区別しない）。以後の手順の読み書きは、その root を `pin_to_volume`（§71.4 の「書く先の固定」）で固定した実体の path（§71.11.3 の「媒体の固定」）を通して行う
2. 無ければ `OffsiteError::NotRemovable`（固定 disk・network・PC の内蔵の drive は PC の外と言えない）
3. root に `CASIO\SR500_550_4000` があれば `OffsiteError::RegisterSd`（MNT-01-D10 の判定。書く先 `{root}\InventoryBackup` の祖先は root だけ）。判定は手順 1 の固定の後に、drive 文字の root と固定した実体の root の両方で行う（判定と固定の間に drive 文字の割当てが替わっても、書く先の volume の側で SD を見る。PC の中の保存先の `pin_backup_dir` が正規化した path と実体の path の両方で見るのと同じ）。返す `sd_folder` は drive 文字の形
3a. PC 側の状態を読む。file が無ければ空の状態として続ける。読めなければ、媒体に何も書かずに `OffsiteError::StateUnreadable`（手順 4 の目印を書く前に止める。上書きで媒体の一覧を失わない）
3b. `{root}\InventoryBackup`・目印の file・目印の作業名（`offsite-medium.json.tmp`、§71.11.1 の公開の順で手順 4 が書く名前）のどれかが reparse point（junction・symbolic link・mounted folder）なら、追わずに何も書かず `OffsiteError::Redirected`（§71.11.3 の「reparse point を追わない」。作業名への書込みは既存の entry を辿って開くので、link を残したまま書くと転送先〈媒体の外の file〉を目印の JSON で書き換える。dangling link なら転送先を作る。読める目印があって作業名を書かない場合も同じに止める）
3c. `{root}\InventoryBackup` が `backup_dir` と同じ実体の folder（§71.11.3 の「PC の中の保存先と同じ folder の判定」）なら、何も書かずに `OffsiteError::BackupDirIsMediumFolder`（MNT-01-D11。folder がまだ無くても、`backup_dir` がその名前を指していれば止める）
4. `{root}\InventoryBackup\offsite-medium.json` を読む。`format` が 1 で `medium_id` と `label` が読めればそれを使い、目印を書き換えない（別の PC での登録し直し・入れ替えの後。知らない field は問わない）。`format` が 1 でない数（新しい版のアプリが用意した媒体）なら、目印・folder・状態を変えずに `OffsiteError::MarkerUnsupported`（新しい版のアプリが置いた目印を古い版が上書きしないため。field が読めても読めなくても作り直さない）。file が無い・JSON として読めない・`format` が無い・`format` が 1 で `medium_id` か `label` が無ければ folder を作り、新しい `medium_id` と `label` で目印を書く（§71.11.1 の公開の順）。`label` は「控え N」で、N は PC 側の状態の `media` の札の最大の N + 1（`media` が空なら 1。数 + 1 にすると、ある札の媒体を失った後に登録し直した札と重なる）。目印を置き換えても folder の写しは消さない
5. 手順 3a で読んだ状態に媒体を足す（同じ `medium_id` があれば変えない）。状態の file が無ければ作る
6. 続けて §71.11.4 を 1 回行い、用意した媒体へ最新の控えを写す（用意した直後に「写せた」まで見せる）。写しの失敗は用意を取り消さず、状態の `last_failure` に残す
7. `OffsiteMediumView` を返す

**エラーハンドリング**: `NotRemovable` / `RegisterSd` / `StateUnreadable` / `Redirected` / `BackupDirIsMediumFolder` / `MarkerUnsupported` は何も書かない（どれも手順 4 の書込みより前に判定する。`last_failure` にも残さない）。媒体の folder・目印の書込みの失敗は `OffsiteError::Io`（媒体の空きなしは `StorageFull`）。PC 側の状態の file の書込みの失敗は、空き不足を含め `Io`（`StorageFull` は 43 の文が「USB メモリの空き」を名指すので媒体に限る）。

#### 71.11.3 媒体を探す（内部）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。締め待ちを外し、再接続と番号の照合後に発番を再開する。消えた訂正、未反映分、USB の保護を検査する。 この節の旧機種用の条件を新しい作業の根拠にしない。

- `GetLogicalDrives` で drive 文字を並べ、`GetDriveTypeW` が `DRIVE_REMOVABLE` の root だけを見る。root に `CASIO\SR500_550_4000` があれば見ない（MNT-01-D10。§71.11.2 手順 3 と同じく、drive 文字の root と固定した実体の root の両方で見る）。目印が `format` 1 で読めて、その `medium_id` が PC 側の状態の `media` にある root だけを「用意済みの媒体」とする（目印の無い媒体・別の PC で用意した媒体・`format` が 1 でない目印の媒体には書かない）
- 媒体の入っていない読取り機・読めない root は黙って飛ばす（探すたびに error にしない）
- **reparse point を追わない**（媒体の上の規則）: 媒体の `InventoryBackup` が reparse point なら、その媒体を「用意済みの媒体」としない（目印を読まず、何も書かない）。`InventoryBackup` の中の entry（目印・目印の作業名〈`offsite-medium.json.tmp`〉・正式名・写しの作業名〈`.partial`〉）が reparse point なら、その entry を目印・写し・作業名として数えず、開かず、消さない（目印の作業名を書くのは用意だけなので、その判定は §71.11.2 手順 3b が持つ）。判定は Windows では `GetFileAttributesW` の `FILE_ATTRIBUTE_REPARSE_POINT`。Microsoft の資料: directory が reparse point かは `GetFileAttributes` の戻り値の `FILE_ATTRIBUTE_REPARSE_POINT` で見る。symbolic link を指す path には link 自身の属性を返す。junction は同じ PC の別の local volume の directory も指せる（https://learn.microsoft.com/en-us/windows/win32/fileio/determining-whether-a-directory-is-a-volume-mount-point 、https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getfileattributesw 、https://learn.microsoft.com/en-us/windows/win32/fileio/hard-links-and-junctions ）。volume GUID path への固定は root を固定するだけで、その下の junction の転送先を制限しないので、別に要る。Windows 以外（test）は `std::fs::symlink_metadata` の `file_type().is_symlink()`。`GetFileAttributesW` は既存の feature `Win32_Storage_FileSystem`。判定は目印の読み直しと同じ時点（作業名へ写す直前・公開の直前・掃除の直前）にも行う
- PC の中の側（`backup_dir`・`app_data_dir`）の規則: `backup_dir` 自身が reparse point かは見ない（利用者が選んだ保存先で、既存の契約〈MNT-01-D10 の棄却案と同じく、選んだ設定を壊さない〉）。entry の名前は媒体と同じ完全一致の規則（§71.3、§71.4 手順 3）で扱う。消す操作（作業名の掃除・保持日数の掃除）は entry が symbolic link なら link だけを消し、指す先を消さない（Microsoft の `DeleteFileW` の資料: symbolic link を指す path では link が消え、target は消えない。https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-deletefilew ）。写す元は共有の検査（§71.12）が中身を確かめる
- **error の dialog を出さない**: 媒体を探す・読み書きする間（§71.11.2〜§71.11.5a と §71.11.5c の各関数の本体。やめる〈§71.11.5b〉は媒体を探さず・読み書きせず、drive も列挙しないので対象の外）は、その thread の error mode を `SetThreadErrorMode(SEM_FAILCRITICALERRORS, &old)` にし、終わったら `old` へ戻す。Microsoft の資料: `SEM_FAILCRITICALERRORS` は critical-error-handler の message box を出さず error を呼んだ thread へ返す。`SetThreadErrorMode` は呼んだ thread だけの設定で（thread は process の error mode を継ぎ、process 全体の `SetErrorMode` より「system の通常の振舞いを乱さない」ので Windows 7 以降は推奨される）、Windows 7 以降（https://learn.microsoft.com/en-us/windows/win32/api/errhandlingapi/nf-errhandlingapi-setthreaderrormode 、https://learn.microsoft.com/en-us/windows/win32/api/errhandlingapi/nf-errhandlingapi-seterrormode ）。空の読取り機で dialog が出るかを前提にしない（packet の Contract Probe の P3）。`windows-sys` の `Win32::System::Diagnostics::Debug::SetThreadErrorMode` で、feature `Win32_System_Diagnostics_Debug` は #172 で既存の `windows-sys` に追加済みで、そのまま使う（依存・feature の追加は不要）
- drive 文字は覚えない（入れ替えで変わる。MNT-01-D10 の Why）
- **媒体の固定**: 探して照合した媒体への 1 回の確認の中の読み書きは、drive 文字ではなく volume の識別で行う。root（`E:\`）を `pin_to_volume`（§71.4 の「書く先の固定」。PC の中の保存先と同じ関数と test の注入点）に通して実体の volume GUID path（`\\?\Volume{GUID}\`）を得て、以後その path の下の `InventoryBackup\` を使う（媒体の `InventoryBackup` の reparse point の判定は下の規則のまま別に行う）。Microsoft の資料: drive 文字の割当ては volume の抜き差しで変わり、volume GUID path は 1 つの volume しか指さない（OS が volume の導入・format のときに割り当てる）（https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-volume）。途中で抜かれれば path が無くなって `Io` になり、同じ文字に別の媒体が割り当たってもそちらへ書かない。加えて、作業名へ写す直前・公開の直前・掃除の直前に目印を読み直し、`medium_id` が照合した値と違う・読めなければその媒体の残りをやめる（`Io`。Windows 以外の test は root の path を `pin_to_volume` で固定し、この読み直しで入れ替わりを見る）
- **PC の中の保存先と同じ folder の判定**（MNT-01-D11。用意〈§71.11.2 手順 3c〉・確認〈§71.11.4 手順 3〉・保存先の選択の確かめ〈§71.11.5c〉で同じ 1 つの関数を使う）: 比べる 2 つの path を、どちらも `pin_to_volume`（§71.4 の「書く先の固定」）で固定した `actual` にしてから比べる。片方は PC の中の保存先（`backup_dir`、または保存先に選ぼうとしている folder）を固定した `actual`、もう片方は上の「媒体の固定」で得た root の実体の path に `InventoryBackup` を付けた path。component ごとに同じなら同じ実体の folder とする（Windows は ASCII の大文字・小文字を区別しない。在る component は `GetFinalPathNameByHandleW` が disk の上の名前で返し、まだ無い末尾の component は正規化した形のまま付くので、まだ無い `inventorybackup` も同じ folder と見なす）。設定の `backup_path` の文字列・drive 文字の path は比べない（junction・symbolic link・drive 文字の違いで同じ folder を見落とさないため。`pin_to_volume` は辿った先の volume GUID path を返す）。保存先を固定できない（`pin_to_volume` が `Err`）ときは同じ folder と見なさない（固定できない保存先には PC の中の backup も書かれず〈§71.4 手順 0〉、その古さは `local_backup_old` が知らせる、§71.11.5）。同じ folder だけを止め、保存先が `InventoryBackup` の中の folder や媒体の root のときは止めない（PC の中の保持日数の掃除〈§71.5〉と媒体の掃除〈§71.11.4 手順 4g〉は、どちらも自分の folder の直下の規約の名前の file だけを見るので、互いの file を消さない）。Windows 以外（test）も `pin_to_volume`（在る祖先を `std::fs::canonicalize` し、まだ無い末尾を付ける）で同じ関数を通し、symbolic link を junction の代わりにする
- Windows 以外は空の列を返す。test は root の列を受ける内部関数（`check_offsite_backup_with_roots` 等）へ一時 directory を渡す。production と test は同じ内部関数を通し、test だけの判定を作らない（§71.8 の注入境界と同じ形）

#### 71.11.4 check_offsite_backup

**関数要求**: 用意した媒体が見えていれば、まだ写していない最新の backup を写して確かめる。共通レイアウトの確認（起動直後の 1 回と 60 秒ごと、UI-11b-D16）と §71.11.2 の手順 6 から呼ばれる。

**シグネチャ**:
```
fn check_offsite_backup(
    app_data_dir: &Path,
    backup_dir: &Path,
) -> Result<OffsiteCheckResult, OffsiteError>

enum OffsiteCheckResult {
    NotPrepared,                 // 用意した媒体が無い（何もしない）
    NoLocalBackup,               // 写す backup がまだ無い
    MediumMissing,               // 用意した媒体が見えない（何も書かない）
    UpToDate,                    // 見えている媒体に最新の backup が既にある
    Copied { file_name: String, labels: Vec<String> },
}
```

**処理ステップ**:
1. PC 側の状態を読む。file が無い・`media` が空 → `NotPrepared`。読めない → `last_failure` を書けないまま `OffsiteError::StateUnreadable`
2. 写す元 = `list_backups(backup_dir)`（§71.6。正式名だけ）のうち、名前の日付（§71.3）が今日（PC のローカル日付）以前の file の先頭（MNT-01-D12。先の日付の file は写す元にしない）。無ければ `NoLocalBackup`。`list_backups` が `Err` なら、どの媒体にも書かず `last_failure = { at, kind: Io, medium_id: None }` を書いて `OffsiteError::Io`（`NoLocalBackup` に倒さない）
3. 用意済みの媒体を探す（§71.11.3）。0 → `MediumMissing`（状態を変えない）。見つけた媒体のどれかの `InventoryBackup` が `backup_dir` と同じ実体の folder（§71.11.3 の「PC の中の保存先と同じ folder の判定」、MNT-01-D11）なら、どの媒体にも書かず・消さず（手順 3a の検査もしない）、`last_failure = { at, kind: BackupDirIsMediumFolder, medium_id: その媒体 }` を書いて `OffsiteError::BackupDirIsMediumFolder`（`last_success` を変えない。同じ folder のままでは、写す元と写す先が同じ file で手順 4a が毎回 `UpToDate` になり、原因を名指さずに `stale` になるため）。保存先は 1 つなので同じ folder の媒体は多くて 1 本で、ほかの媒体へも写さない（原因と直し方を 1 つにする。店の PC の空きの USB の口は 1 つで、2 本を同時に差さない〈§71.11.6〉）
3a. 見えている媒体のどれか 1 つにでも同じ名前・同じ size の正式名が無い（写す必要がある）ときだけ、写す元を共有の検査（§71.12 の「使える控え」）にかける。合格しなければ、どの媒体にも書かず、`last_failure = { at, kind: SourceUnverified, medium_id: None }` を書いて `Err`（`last_success` を変えない。壊れた・空の・このアプリのものでない正式名の file〈旧い実装の中断の残り等〉を、hash が一致するだけで「写せた」としない）
4. 見えている媒体ごとに、その volume の識別（§71.11.3 の「媒体の固定」）の下の `InventoryBackup\` へ:
   a. 同じ名前の正式名の file（reparse point でないもの）があり size が同じなら写さない（アプリが置く正式名は手順 f でしか作らないので確かめ済み。手で置いた規約の名前の file は例外で、§71.11.7）。同じ名前の entry が reparse point なら写したことにせず、手順 f の公開が既存の名前で失敗して `Io` になる
   b. 残っている作業名を消す。消すのは `.partial` を除いた名前が §71.3 の規約に完全に合う file だけ（§71.4 手順 3 と同じ。`unrelated.partial` 等は消さない）
   c. 元の file の SHA-256 を計算する（既存の `sha2` crate）
   d. 目印を読み直して照合し、`InventoryBackup` が reparse point でないことを確かめ（§71.11.3）、`{ファイル名}.partial` を `OpenOptions::create_new` で開いて `io::copy` → `sync_all` する（§71.11.5a 手順 5 と同じ、既存なら失敗する copy）。作業名の entry が残る・直前に現れる場合は、reparse point を含め開かず・上書きせず `Io`。手順 b が除外した link を辿る `std::fs::copy` は使わない
   e. 作業名の file を開き直して全部読み、SHA-256 を c と比べる。違えば作業名の file を消し `VerifyMismatch`
   f. 目印と reparse point を確かめ直し、正式名へ上書きしない公開（§71.4.1）をして、親 directory を sync する。同じ名前の正式名が現れていれば既存を残し、作業名を消して `Io`
   g. 掃除: 目印と reparse point を確かめ直し、正式名の写し（reparse point の entry を除く）のうち、名前の日付（§71.3）が今日（手順 2 と同じ日付）以前のものを新しい順に並べ、`OFFSITE_KEEP` 本目より後を消す。名前の日付が今日より後の写しは数えず、消さない（MNT-01-D12。日付だけで比べ、今日の日付の名前は時刻が今より後でも数える）。今写した file・作業名でない他の file（目印、名前の規約に合わない file）は消さない。消せなければ `tracing::warn!` で続ける
5. 1 つ以上写せたら `last_success = { at: 今, file_name, medium_id: 最後に写した媒体, sha256 }`、`last_failure = None` を書き `Copied`。写すものが無ければ `UpToDate`（状態を変えない）
6. 手順 4 のどれかが失敗したら、その媒体の残りを止め、`last_failure = { at, kind, medium_id }` を書いて `Err`（他の媒体へ写せていれば `last_success` も書く）

**排他**: 用意（§71.11.2）と 60 秒の確認が重ならないよう、`mnt::offsite` の中の 1 つの `Mutex<()>` で直列にする（ponytail: process 全体の lock。媒体ごとの lock は複数の媒体を同時に扱う要件が出たとき）。lock は公開関数（`prepare_offsite_medium`・`check_offsite_backup`・`reset_offsite_state`・`stop_offsite_backup`）の入口で 1 回だけ取る。用意の手順 6 は lock を取らない内部関数（`check_offsite_backup` の本体）を呼ぶ（`std::sync::Mutex` は再入できず、入口の関数を呼ぶと自分を待って止まる）。守るデータの無い `Mutex<()>`（状態は file の側にあり、lock は直列にするためだけ）なので、lock を持った thread の panic による poison は `PoisonError::into_inner` で受けて続ける（止めると以後の確認・用意・作り直し・やめるが全部止まり、知らせだけが残る）。`offsite_status` は書かないので lock を取らない。DB の Mutex は持たない（CMD が設定の読取りの間だけ持ち、写す前に放す。43 §43.8.3）。60 秒の確認と競合しうる操作ごとの扱い:

| 操作 | 競合 | 扱い |
|---|---|---|
| 復元（控えの確かめの開始から終わりまで） | 媒体の掃除・PC の中の保持日数の掃除が、選んでいる控えを消す。復元の間に写す | 画面が確かめの開始の前に共通の確認を止め、実行中の回の完了を待つ。復元の card の「閉じる」（`ready` へ戻る）か復元の終わりまで止めたまま（68 UI-11b-D15・D16） |
| 用意（`prepare_offsite_medium`） | 同じ媒体へ同時に書く | 上の `Mutex<()>` |
| 記録の作り直し（`reset_offsite_state`、§71.11.5a） | 状態の file を退避・作り直す間に写す・状態を書く | 上の `Mutex<()>`（入口で 1 回。手順 7 は lock を取らない内部関数） |
| やめる（`stop_offsite_backup`、§71.11.5b） | 状態の file を移す間に写す・状態を書く | 上の `Mutex<()>`（入口で 1 回） |
| 手動の backup・事前バックアップ（`create_backup`） | 写す元の一覧に作成途中の file が見える | 作業名へ書いて検査の後にだけ正式名を公開する（MNT-01-D7）ので、写す元は正式名の確かめ済みの file だけ。PC の中の保持日数の掃除は日付で古い file だけを消し、写す元の最新（今日の file）は消さない。`checkAutoBackup` とは DB の Mutex で直列 |
| 設定の変更（`backup_path`） | 写しの途中で保存先が替わる | 確認は始めに読んだ `backup_dir` から写し終える（写す元は検査済みで、替わる前の保存先の file）。次の回から新しい保存先 |
| 控えを選んで確かめる（短い確かめ、§71.13） | 確かめている控えを媒体の掃除が消す | 復元と同じ入口（UI-11b-D15）なので、同じく止める |

**排他の test の注入境界**: 公開関数の各入口は、本番と test が共有する、上の同じ mutex を取る内部入口へ委ねる。その入口に媒体の root の列・時刻・`RestoreFileOps` を渡せるようにし、lock の取得から状態の読取り・書込み・解放までを test で通す（lock を取らない確認の本体だけの test では代えない）。手順 4d の `create_new` の copy を channel / barrier で待たせ、別 thread の用意・作り直し・停止が lock 取得を試みたことと、取得後の本体への入場を区別して記録する。取得前後の通知は test の観測点とし、mutex 自体は差し替えない。用意の手順 6・作り直しの手順 7 は lock を取らない本体へ進み、二重取得しない。停止の完了後、待機していた確認を含む全 thread を join しても状態の file が再作成されず、次の確認は `NotPrepared` であることを確かめる。

**エラーハンドリング**:

| 失敗 | 返り値 | 状態 |
|---|---|---|
| 状態の file が読めない | `StateUnreadable` | 変えない（読めないので書かない） |
| 写す元の一覧の失敗（`list_backups` の `Err`） | `Io` | `last_failure`（`medium_id: None`。どの媒体にも書かない、`last_success` は変えない） |
| 写す元が共有の検査に通らない | `SourceUnverified` | `last_failure`（どの媒体にも書かない、`last_success` は変えない） |
| 見えている媒体の `InventoryBackup` が `backup_dir` と同じ実体の folder（手順 3、MNT-01-D11） | `BackupDirIsMediumFolder` | `last_failure`（`medium_id` はその媒体。どの媒体にも書かず・消さない、`last_success` は変えない）。保存先を選び直した次の確認で直る |
| 公開の前の失敗: 媒体への copy・`sync_all`・公開そのもの（写す途中の抜去・目印や reparse point の確かめ直しの不一致・同じ名前の entry を含む） | `Io` / `StorageFull` | `last_failure`。正式名を作らず、作業名だけが残りうる（次の確認の手順 4b が消して写し直す）。`last_success` は前後で同じ |
| 公開の後の失敗: 親 directory の sync | `Io` | `last_failure`。検査済みの正式名は残し、`last_success` は書かない。次の確認は同じ名前・同じ size の正式名があるので手順 4a で写さず `UpToDate`（状態を変えない）。`last_success` は、次に新しい backup を写せた時に直る（それまでの日数は `stale` の判定に入る。安全側） |
| 読み戻しの不一致 | `VerifyMismatch` | `last_failure`、作業名の file を消す |
| 掃除の失敗 | 成功のまま | `tracing::warn!` |
| 状態の file の書込みの失敗（作業名の書込み・`sync_all`・置き換えそのもの） | `Io` | 写しは媒体に残る（次の確認で `UpToDate` になり、状態は次の成功で直る） |
| 手順 5 の成功の記録の置き換えの後の親 directory の sync の失敗 | 成功のまま（`Copied`） | `tracing::warn!`。状態の file は成功の記録の内容で読める。電源断で置き換えが戻れば前の記録に戻り、`stale` 側に倒れる（次の確認は `UpToDate` で状態を変えず、次に新しい backup を写せた時に直る。公開の後の親 directory の sync の失敗と同じ扱い） |

成功の記録の置き換えの後の sync の失敗を成功のままにする理由（runtime (b) の起票で決めた、2026-10-23）: 置き換えた後の状態の file は成功の記録を返すので、`Io` を返すと画面とホームは成功の日時を出し、同時に失敗の toast（UI-11b-D16）や作り直しの失敗の文（§71.11.5a、68 §68.4 手順 4）を出して食い違う（design の packet の closeout の申し送り (b)）。写しは照合済みで、戻りうるのは記録の永続化だけで、戻っても知らせる側に倒れる。棄却: `Io` のまま画面で文を消す（失敗の種類から画面の文を推し量らない、68 §68.4）。

#### 71.11.5 offsite_status

**関数要求**: 画面とホームが出す「PC の外の控え」の状態を返す。書込みはしない。

**シグネチャ**:
```
fn offsite_status(app_data_dir: &Path, backup_dir: &Path, today: chrono::NaiveDate) -> OffsiteBackupStatus

struct OffsiteBackupStatus {
    prepared: bool,                         // 用意した媒体が 1 つ以上ある
    last_success_at: Option<String>,        // YYYY-MM-DD HH:MM:SS
    last_success_label: Option<String>,     // 写した媒体の「控え N」
    days_since_last_success: Option<i64>,   // 下の規則の日数（写した日と写した控えの日付〈last_success.file_name の §71.3 の日付〉の古い方から今日まで。負にならない）
    stale: bool,                            // 下の規則
    attached: Vec<OffsiteMediumView>,       // 今見えている用意済みの媒体
    last_failure_kind: Option<OffsiteFailureKind>, // 最後の確認が失敗なら
    local_backup_old: bool,                 // 下の「PC の中の backup の古さ」（§71.11.4 手順 2 の写す元で決める）
}
```

**規則**: `stale = prepared && (last_success_at が無い || days_since_last_success >= OFFSITE_STALE_DAYS)`。日数は、写した日と写した控えの日付の古い方から数える（PC の中の backup が止まった後に古い控えを写しても、中身の古さで知らせる。例: 10 日前の控えを今日写せば 10 日。写した日だけで数えると、ホームが知らせずに 10 日前の中身のまま過ぎる）。知らせの文（UI-11b-D14、UI-00-D12）は原因で分ける: USB が抜けている・写せないときは USB の文、PC の中の backup が作られていないときは PC の中の backup の文（下の `local_backup_old`）。状態の file が読めないときは `prepared = true`、`stale = true`、`last_failure_kind = StateUnreadable` を返す（知らせる側に倒す）。状態の file が無いときは `prepared = false`、`stale = false`（用意は導入時の owner の作業で、用意の前にホームで知らせない）。先の日付の成功の記録（写した日と写した控えの日付の両方が `today` より後。どちらかが `today` 以前なら上の規則のまま古い方から数える）は無いものとして返す（`last_success_at`・`last_success_label`・`days_since_last_success` は `None`、`prepared` なら `stale = true`。MNT-01-D12）。`offsite_status` は状態の file を書き換えない。成功の記録の有効さは読取りの日（`today`）と記録の `min(写した日, 控えの日付)` を比べて決め（`today` がその日付になれば、記録が同じままでも上の規則で数える。古い中身の控えを写しただけでは知らせは消えない）、記録の更新は §71.11.4 手順 5・6 に従う。`days_since_last_success` は負にならない（両方が今日なら 0）。

**PC の中の backup の古さ**（`local_backup_old`）: §71.11.4 手順 2 と同じ写す元（`list_backups(backup_dir)` のうち名前の日付が `today` 以前の先頭。MNT-01-D12）が無いか、その名前の日付（§71.3）が `today` から `OFFSITE_STALE_DAYS` 日以上前なら `true`（2 日前は `false`、3 日前は `true`）。`list_backups` が `Err` なら `false`（原因を決めつけない。PC の中の一覧の失敗は画面の一覧が出す）。`stale` の判定は変えない。`stale` のとき画面とホームが原因の文を選ぶ材料で（UI-11b-D14、UI-00-D12）、`true` なら USB を差し直しても直らない（写す元が古いので、写しても `UpToDate` のまま、または古い控えを写すだけ）ため、USB の文でなく PC の中の backup の直し方を出す。読む `backup_dir` は写す元と同じ（43 §43.8.4）。書かない

#### 71.11.5a reset_offsite_state（読めない記録を作り直す）

**関数要求**: PC 側の状態の file が読めない（§71.11.1。壊れた・形が違う）とき、バックアップ画面の操作だけで、読めない file の元の bytes を別の名前へ写して残し、差してある用意済みの媒体を目印から登録し直した記録で置き換えて、写しを再開する（D-127。owner が app data の file を手で動かさない）。

**シグネチャ**:
```
fn reset_offsite_state(app_data_dir: &Path, backup_dir: &Path) -> Result<OffsiteCheckResult, OffsiteError>
```

**処理ステップ**:
1. §71.11.4 の `Mutex<()>` を取る（入口で 1 回）
2. 状態の file を読む。無い・読める → 何もせず手順 7 へ（作り直す要が無い）。JSON として読めて `format` が 1 でない数 → 何も変えず `OffsiteError::StateUnsupported`（新しい版のアプリの記録を古い版が退避・上書きしない）
3. （作り直す要がある枝だけ）見えている媒体を §71.11.3 の規則で探す（取外し可能・レジの SD でない・reparse point でない・目印が `format` 1 で読める。状態の `media` との照合だけを外す）。0 本なら何も変えず `OffsiteError::NoMediumAttached`（作り直しは登録し直す相手の媒体が要る。記録は読めないまま残り、知らせも残る。画面は「USB メモリを差して「記録を作り直す」」と「PC の外の控えをやめる」〈§71.11.5b〉の 2 つを名指す、68 UI-11b-D14）
4. 各目印の `medium_id`・`label`・`prepared_at` で `media` を作り、`last_success` と `last_failure` の無い新しい状態を、状態の file の作業名へ書いて `sync_all`（前回の中断の作業名はここで上書きする）
5. 読めない原本を `offsite-backup.json.unreadable-{YYYYMMDD_HHMMSS}` へ **copy** する（移動でなく。`OpenOptions::create_new` で開いて `io::copy` → `sync_all` → 親 directory の sync。既にある名前は上書きしない）
6. 作業名で状態の file を置き換え（§71.4.1 の最後の `replace`）、親 directory を sync する
7. §71.11.4 の本体（lock を取らない内部関数）を 1 回行い、その結果を返す

- 手順 4〜6 のどれかが失敗したら（同じ秒の再試行で退避名が既にある場合を含む）`OffsiteError::StateResetFailed`。手順 7 の失敗は §71.11.4 の失敗（`Io`・`StorageFull` 等）をそのまま返す。失敗の後の状態は 1 通りで、画面は失敗の種類でなく取り直した `offsite_status` で決める（68 §68.4 手順 4）:
  - 手順 6 の置き換えより前の失敗: 状態の file は元の読めない file のまま。`offsite_status` は `state_unreadable` を返し続け、ホームの知らせと「記録を作り直す」が残り、押し直せる
  - 手順 6 の置き換えの後の親 directory の sync の失敗: 状態は新しい内容で読め（`media` だけ、`last_success`・`last_failure` なし）、`offsite_status` は `prepared = true`・`stale = true`・`last_failure_kind = None` を返す（画面とホームは UI-11b-D14 の (1) 以外の原因の文、「記録を作り直す」は出ない）。次の確認（60 秒以内）が写して直る
  - 手順 7 の失敗: 状態は新しい内容で読め、§71.11.4 が `last_failure` を書く（状態の書込みの失敗を除く）。`offsite_status` は §71.11.5 の式どおり（一部の媒体だけ写せたときは `last_success` があり `stale = false` になりうる）。手順 7 の中で成功の記録を置き換えた後の状態の file の親 directory の sync の失敗は、失敗でなく成功のまま（`Copied`、§71.11.4 のエラーの表）。「記録を作り直す」は出ず、原因の文は `stale` のときだけ出る（UI-11b-D14）
- 呼ぶ前に新しい backup を作る（CMD、43 §43.8.6）: 媒体に最新の写しが既にあると手順 7 が `UpToDate` になり、`last_success` が空のまま「まだ写せていません」が残るため。作成に失敗したら CMD は本関数を呼ばない（記録に触れない）
- 持ち帰っていて見えていない媒体は登録されない。次に差したときに「この USB メモリを控えの保存先にする」で登録し直す（目印の `medium_id` と札を引き継ぐ、§71.11.2 手順 4）。それまで新しい USB メモリを用意しない（札が重なる、§71.13 の本番の復元と同じ）
- 退避した file は消さない（数は作り直しを試した回数だけ。owner が中身を確かめて消してよい）

#### 71.11.5b stop_offsite_backup（PC の外の控えをやめる）

**関数要求**: USB の控えは任意（owner 決定 2026-10-22、repo 外の回答台帳 TD-381。USB が無くてもアプリは動き、USB を繋ぐことを必須にしない）。用意した PC の外の控えを、バックアップ画面の操作だけでやめる。やめた後は用意の前と同じで、写さず、ホームも知らせない。

**シグネチャ**:
```
fn stop_offsite_backup(app_data_dir: &Path) -> Result<(), OffsiteError>
```

**処理ステップ**:
1. §71.11.4 の `Mutex<()>` を取る（入口で 1 回）
2. 状態の file が無ければ `Ok`（既に用意の前）
3. 状態の file を、読める・読めない・`format` に依らず、`offsite-backup.json.stopped-{YYYYMMDD_HHMMSS}` へ上書きしない操作（§71.4.1 の `publish_no_replace`）で移し、親 directory を sync する。同じ名前が既にある・移せなければ、何も変えず `OffsiteError::StopFailed`（状態の file は元の名前に残り、`offsite_status` は用意の後のまま）。移した後の親 directory の sync の失敗も `OffsiteError::StopFailed` で、そのとき `offsite_status` は用意の前（`prepared = false`）を返し、電源断で移動が戻れば状態の file が元の名前に戻って用意の後になり、「PC の外の控えをやめる」をもう一度押せる
4. `Ok`。以後 `offsite_status` は `prepared = false`・`stale = false`、`check_offsite_backup` は `NotPrepared`

- 失敗の後の画面は、失敗の種類でなく取り直した `offsite_status` で決める（68 §68.4 手順 5）

- 媒体の上の `InventoryBackup\`（目印と写し）は消さない・書かない（やめる間に媒体が差してある必要も無い。drive を列挙せず、媒体を探さない）。後でまた「この USB メモリを控えの保存先にする」で用意すれば、目印から同じ媒体（同じ `medium_id` と札）として使える（§71.11.2 手順 4）
- PC の中の backup（`backup_dir`・自動 backup・保持日数の掃除）には一切触れない
- 移した状態の file は消さない（owner が中身を確かめて消してよい）
- 読めない記録でも、作り直し（§71.11.5a）に要る媒体が無くても、やめられる

#### 71.11.5c check_backup_dir_choice（保存先に選ぼうとする folder を確かめる）

**関数要求**: バックアップ画面の「保存先を選ぶ」で選んだ folder が、差してある PC の外の控えの媒体の `InventoryBackup` と同じ実体の folder なら、保存する前に止める（MNT-01-D11。用意の後に保存先を選ぶ順でも、起きたその画面で原因と直し方を名指す、D-127）。書込みはしない。

**シグネチャ**:
```
fn check_backup_dir_choice(selected: &Path) -> Result<(), OffsiteError>
```

**処理ステップ**:
1. 見えている媒体を §71.11.5a 手順 3 と同じ規則で探す（取外し可能・レジの SD でない・`InventoryBackup` と目印が reparse point でない・目印が `format` 1 で読める。PC 側の状態の file は読まず、状態の `media` との照合を外す）。目印のある `InventoryBackup` は、この PC の控えでも別の PC の控えでも、PC の中の保持日数の掃除（§71.5）が日付で写しを消すため
2. どれかの媒体の `InventoryBackup` と `selected` が同じ実体の folder（§71.11.3 の「PC の中の保存先と同じ folder の判定」。`selected` 側は `selected` を固定した `actual`）なら `OffsiteError::BackupDirIsMediumFolder`
3. `Ok(())`

- lock を取らない（書かない。`offsite_status` と同じ）。thread の error mode の guard は §71.11.3 のとおり使う
- 媒体の探し方の失敗（読めない root）は §71.11.3 のとおり黙って飛ばし、`Ok` に倒す（保存を止めるのは同じ folder と分かったときだけ。用意した後に同じ folder になっても、次の確認〈§71.11.4 手順 3〉が止めて知らせる）
- 既に保存してある `backup_path` は書き換えない（MNT-01-D10 の棄却案と同じく、選んだ設定を壊さない。その組み合わせは確認が止めて知らせる）

#### 71.11.6 運用の型と脅威（D-114 の比較の要旨）

アプリの仕組みは同じで、店は C を採った（owner 決定 2026-10-08、repo 外の回答台帳 TD-196、D-114）。○ = 守る、△ = 条件つき、× = 守らない。

| 脅威・負担 | A 差しっぱなし（1 本、毎日自動） | B 週 1 回など手で差す（1 本） | C 2 本の入れ替え（1 本を差しっぱなし、1 本を owner が持ち帰り、訪問時に入れ替え） | C' 2 本の入れ替え（外した 1 本を店の中の PC と別の場所に置く） |
|---|---|---|---|---|
| PC の故障・DB の破損 | ○ 前日まで | △ 最大 1 週間を失う（店主の許容の 3 日を超える） | ○ 前日まで | ○ 前日まで |
| 古い時点へ戻したい（誤操作の後） | ○ 媒体に 30 世代 | △ 週ごとの世代 | ○ | ○ |
| PC の盗難 | × 差した媒体ごと持ち去られやすい | △ 媒体を別に置けば守る | ○ 持ち帰りの 1 本が残る（最後の入れ替えの時点まで） | △ 置き場所が見つからなければ守る |
| 火事・水害（店） | × | × 店の中なら | ○ 持ち帰りの 1 本（同上） | × |
| ランサムウェア | × 差している媒体も暗号化されうる | ○ 差していない間 | ○ 外した 1 本 | ○ 外した 1 本 |
| 店主の手間 | なし | 毎週差して抜く（できるか分からない、repo 外の回答台帳 TD-187） | なし（入れ替えは owner） | なし（入れ替えは owner） |
| 前提・残るもの | ノート PC を家へ持ち帰る日（TD-009）は媒体も一緒に動く | 店主の毎週の操作 | owner の訪問の間隔が、盗難・火事で失う期間になる。間隔は決まっていない（TD-199）ので、失う日数に上限が無い。店の外へ店のデータを持ち出す（「外部に保存するなら置き場所は店」TD-011 の見直しと、媒体を失くしたときの露出〈暗号化しない〉を owner が受けた、TD-196）。店の PC の空きの USB の口は 1 つ（TD-198）で差しっぱなしの 1 本が占めるので、用意と入れ替えは 1 本を抜いてから別の 1 本を差す | 店の中の別の置き場所。火事は守らない |

アプリ側の知らせは、どの型でも「差してある媒体へ写せたか」と「最後に写せた日」だけで、持ち帰った媒体の古さはアプリから見えない（C・C' の残るもの）。C で入れ替えが途絶えても、差しっぱなしの 1 本への毎日の写しとホームの知らせ（UI-00-D12）は続き、守りは A と同じに戻る（アプリの振舞いは変わらない）。

#### 71.11.7 保証の範囲

- 読み戻しの照合は、写した直後に OS が返す bytes が元と同じことを確かめる。Windows の file cache から返る可能性があり、媒体の記憶素子の故障までは保証しない。媒体を抜き差しした後の「控えを確かめる」（§71.12）は媒体から読み直す（packet の Contract Probe の P2）
- 写すのは確かめ済みの最新の backup で、その後の入力（その日の作業）は次の backup（起動時・設定時刻、§71.8）まで PC の中だけにある
- 目印の無い媒体・別の PC で用意した媒体・`format` が 1 でない目印の媒体・レジの SD・固定 disk・network には書かない（例外: 記録の作り直し〈§71.11.5a〉は状態との照合を外すので、別の PC で用意した目印の媒体も差してあれば登録して写す。owner の明示の操作）。レジの SD は、固定 disk の root の直下に置いた SD の写しも含めて書く先にしない（reader が固定 disk に見える PC と見分けられないため、MNT-01-D10）。SD の写しは root の直下に置かない。媒体の上でも `InventoryBackup\` の外には書かない。探して照合した後に抜かれ、同じ drive 文字に別の媒体が割り当たっても、その媒体には書かない（volume の識別と目印の読み直し、§71.11.3）
- 媒体の上の正式名は、共有の検査に通った写す元と同じ bytes で、既存の正式名を上書きしない（§71.4.1）。例外: 検査の後・copy の前に PC の中の写す元の file が替わった場合（同じ process の中で backup の file を書き換える経路は無く、利用者の手の操作に限る）と、利用者が `InventoryBackup\` に手で置いた規約の名前の file（下の `InventoryBackup\` の項。検査を通らないまま写しと数えられうる。復元の前の確かめ〈§71.12〉が壊れた・このアプリのものでない file を止める）。公開の後の親 directory の sync の失敗では、検査済みの正式名が媒体に残り、`last_success` は次に写せた時まで変わらない（§71.11.4 のエラーの表）
- 用意した後に状態の file が壊れたら、写さずに知らせる（黙って止まらない）。ホームとバックアップ画面は「記録を読めない」側の文と、直す操作「記録を作り直す」を出す（UI-00-D12、68 §68.11）。作り直しは読めない file を退避して差してある控えを登録し直す（§71.11.5a）。`format` が 1 でない数の記録（新しい版のアプリの記録）は作り直さず、新しい版のアプリを入れる文を出す。用意の前（状態の file が無い）は何もせず、ホームも知らせない
- 作り直しは用意済みの媒体が 1 本も見えないと止まる（`NoMediumAttached`。知らせが消える側でなく、残る側に倒した）。媒体を全部失ったとき・USB の控えを使わないときは、画面の「PC の外の控えをやめる」（§71.11.5b）で知らせを止める
- 作り直しのときに差していない媒体は登録されないまま残り、入れ替えの後はその媒体が「用意済み」にならず USB の確認の文が出る（差してあるのに未登録の目印の媒体を名指す文は範囲の外。出所: Final Review の closure〈AI の review〉が出した改善の候補で、owner の確認の前の要件にしない）
- 原因が PC の中の backup の古さ（自動 backup の無効・保存先への書込みの失敗の継続）のときは、USB を差し直しても直らないので、画面とホームは USB の文でなく PC の中の backup の直し方を出す（§71.11.5 の `local_backup_old`）。その文が導く「今すぐバックアップを作成」が失敗すれば、その文が原因を名指す（レジの SD の判定〈MNT-01-D10〉なら見つけた folder の path と直し方、43 §43.6）
- 媒体の `InventoryBackup\` はアプリが持つ。中の §71.3 の規約の名前の file は、手で置いた物も写しとして数え（同じ名前・同じ size なら写さない、§71.11.4 手順 4a）、名前の日付が今日以前のものの新しい 30 本を残して古いものを消す（同 手順 4g。今日より後の名前のものは下の MNT-01-D12 の項）。手で保つ控え（更新の前の backup 等）は `InventoryBackup\` の外に置く
- PC の中の保存先（`backup_path`）を媒体の `InventoryBackup` と同じ folder にしない（MNT-01-D11）: 保存先を選ぶとき（§71.11.5c）・用意するとき（§71.11.2 手順 3c）・確認のたび（§71.11.4 手順 3）に、固定した path で比べて止め、card とホームが「保存先を選ぶ」で選び直す直し方を名指す（43 §43.8.2〜§43.8.7 の表、68 UI-11b-D14 の (4)、53 UI-00-D12 の (4)）。例外: 保存先を選んだ時点で目印の無かった folder（手で作った `InventoryBackup` 等）が後で用意された場合と、選んだ後に drive 文字の割当てが替わって保存先の path が別の用意済みの媒体の `InventoryBackup` を指すようになった場合は、選ぶときに止まらない。前者は用意が、後者は次の確認が止めて知らせる。確認が止めている間も PC の中の保持日数の掃除（§71.5。本決定は変えない）はその folder の古い写しを日付で消すので、保存先を選び直すまで、その媒体の写しは保持日数の分に減る（data は PC の中の backup と同じ file で、失うのは媒体の上の古い世代）
- 「PC の外の控えをやめる」（§71.11.5b）は全部の媒体の登録をまとめて外す。1 本だけを外す操作は持たない（1 本だけ外したいときは、やめてから残す媒体を用意し直す。見直し契機に置く）
- PC の日付より先の日付の名前の backup の file（PC の時計が先へ進んでいた間に作った file、時計が戻っている間の本当の日付の file、手で置いた file）は、PC の中では写す元と backup の古さの判定に使わず、媒体の上では掃除の 30 本に数えない（MNT-01-D12、§71.11.4 手順 2・4g）。アプリはその file を PC の中でも媒体の上でも消さず・名前を変えない。PC の中では一覧（§71.6）に今のまま出て、保持日数の掃除（§71.5）は PC の日付がその日付 + 保持日数を過ぎるまで消さない。媒体の上では PC の日付がその日付になるまで 30 本の外に残るので、その間の媒体の写しは 30 本より多くなる（先の日付の名前の本数に上限は無い。空きが足りなくなれば写しが `StorageFull` で失敗して `last_failure` に残り〈§71.11.4 のエラーの表〉、`stale` の知らせは「USB メモリの空きが足りません」の文を続ける〈68 UI-11b-D14 の (4)〉）。PC の日付がその日付になった日には写す元と 30 本の数に戻り、同じ日の backup より名前の時刻が後なら、その日は古い中身のその file が最新として写る（それより名前の日時が後の backup ができた時に直る）。先の日付の成功の記録は無いものとして知らせる側に倒すので、写す元が既に媒体にあって確認が `UpToDate` でも「まだ写せていません」の知らせが出る（§71.11.4 のエラーの表の「公開の後の失敗」と同じ扱い）。成功の記録の有効さは読取りの日と記録の `min(写した日, 控えの日付)` を比べて決め（§71.11.5）、記録の更新は §71.11.4 手順 5・6 に従う
- 新しい PC で戻した直後は、その PC の起動時の自動 backup と復元の事前バックアップ（どちらも空の DB の控え）が今日の backup と数えられ、写す元の最新になる。アプリは空の DB の控えを区別しない（店の記録の有無を判定する業務の規則を backup に持たない）ので、§71.13 の本番の復元の手順で、媒体を登録し直す前に手動の backup を作る
- 持ち帰った媒体の古さはアプリから見えない。店の型 C では、PC と差しっぱなしの 1 本を同時に失ったとき（盗難・火事）に戻れるのは最後の入れ替えの時点までで、訪問の間隔は決まっていない（TD-199）ので失う日数に上限は無い（§71.11.6、D-114 の Guarantee range）

**MNT-01-D8: PC の外の控えは、目印を置いた取外し可能な媒体へ、確かめ済みの backup を写して読み戻しで照合する（D-114）**

- 決定: 上の §71.11.1〜§71.11.7。媒体は目印（`InventoryBackup\offsite-medium.json` の `medium_id`）と PC 側の状態の一覧の両方で見分け、drive 文字で覚えず、1 回の確認の中は volume の識別に書込み先を固定する。写すのは共有の検査（§71.12）に通った正式名の backup（MNT-01-D7）だけで、作業名へ写して SHA-256 で読み戻しを照合してから上書きしない公開で正式名にする。状態は DB の外（`offsite-backup.json`）に置く。媒体ごとに、名前の日付が今日以前の写しの新しい 30 本を残す（今日より後の名前の写しは数えず消さない、MNT-01-D12）。最後に写せた日（写した控えの日付の方が古ければその日付、§71.11.5）から 3 日以上で「控えが古い」とする
- Why: owner 決定（2026-10-07、repo 外の回答台帳 TD-190 の Q4）「外付けの保存先へ自動で書き、確かめて画面に出す」。店主が毎回手で backup を取れるかは分からない（TD-187）ので、差してあれば何もしなくても写る形にする。drive 文字は入れ替えで変わり、レジの SD と同じ文字になりうる（MNT-01-D10）。状態を DB に置くと復元で巻き戻り、用意した媒体を忘れて黙って写さなくなる。3 日は店主の許容（3 日程度前まで戻れれば OK、L-220）で、店の定休日（1 日）や連休の朝でも、起動時の確認ですぐ写るので知らせが出続けない
- Rejected alternatives: `backup_path` を USB メモリにする（照合が無く、作成途中の file が正式名で残り〈D7 の前〉、drive 文字が変わると別の drive やレジの SD へ書く）／ 固定 disk・network（UNC）も保存先にする（PC の内蔵の別 partition は PC の外でない。UNC は `VACUUM INTO` が失敗する既知の問題〈`docs/backlog.md` の保留〉）／ 写した後に照合しない（「file がある」と「使える控え」を分けない）／ 読み戻しの代わりに size だけ比べる（中身の化けを見ない）／ クラウドへ置く（外部のサービスに頼らない owner の方針、本 lane の範囲外）／ 媒体の上で日付で掃除する（入れ替えで久しぶりに差した媒体の古い写しを、今日の 1 本を除き一度に消す。数で残す方が古い時点を残す）／ 写しを暗号化する（鍵を PC と別に保つ運用が要る。持ち出すときの露出は owner が受けた〈D-114 の owner の決定 1、TD-196〉）
- Compatibility: 既存の command・DTO・`app_settings` の key・DB の schema は変えない（command と DTO を足す、43 §43.8.2〜§43.8.7）。`backup_path`（PC の中の保存先）とその一覧・掃除・復元は今のまま。DB の外に `offsite-backup.json` を足す（restore はこの file を変えない）
- 見直し契機: 媒体の容量が 30 本に足りないとき。持ち帰った媒体の古さもアプリで扱いたくなったとき（入れ替えの日を記録する等）。USB の HDD（固定 disk に見える）を使いたくなったとき。媒体を 1 本だけ登録から外す操作が要るとき。レジの機種が変わるとき（MNT-01-D10 の folder）

**MNT-01-D11: PC の中の保存先を、PC の外の控えの媒体の `InventoryBackup` と同じ folder にしない（D-130）**

- 決定: PC の中の保存先（`backup_dir`）と媒体の `{root}\InventoryBackup` を、どちらも `pin_to_volume` で固定した path で比べ（§71.11.3 の「PC の中の保存先と同じ folder の判定」）、同じ実体の folder なら書かずに `OffsiteError::BackupDirIsMediumFolder` を返す。判定の時点は 3 つで、同じ関数を使う: 保存先を選ぶとき（§71.11.5c。保存する前に止める）、用意するとき（§71.11.2 手順 3c。手順 4 の書込みの前）、確認のたび（§71.11.4 手順 3。写す元の検査と写しの前）。確認の失敗は `last_failure` に残し、card とホームは「保存先を選ぶ」で PC の中の別の folder を選び直す直し方を名指す（43 §43.8.2〜§43.8.7 の表、68 UI-11b-D14 の (4)、53 UI-00-D12 の (4)）
- Why: owner 決定（2026-10-23、repo 外の回答台帳 TD-398。同じ日の TD-396 の B〈起票の推奨〉を置き換えた）。同じ folder のままだと、PC の中の保持日数の掃除（§71.5、既定 3 日）が媒体の写しを日付で消し（`OFFSITE_KEEP` の 30 本が 3 日分になる）、写す元と写す先が同じ file なので手順 4a が毎回 `UpToDate` になって `last_success` が書かれず、3 日後に「差してあるのに写せない」の知らせ（UI-11b-D14 の (5)）が原因を名指さずに出る。回避を手順書の文に回さず、起きたその画面で原因と直し方を名指す（D-127）。保存先を選ぶ時点でも止めるのは、用意の後に保存先を選ぶ順では、確認が止めても保持日数の掃除が媒体の写しを消し続けるため（確認の失敗では掃除を止められない）
- Rejected alternatives: §71.11.7 に「PC の中の保存先にこの folder を選ばない」と 1 文足すだけ（起票の推奨の B。回避を文に回し、起きた画面で名指さない）／ backlog に残す（C）／ `backup_path` の文字列と drive 文字の path を比べる（junction・symbolic link・大文字・小文字の違いで見落とす）／ 用意と確認だけで止め、保存先の選択では止めない（上の Why の掃除）／ 保存先の選択だけで止める（用意の前に選んだ保存先と、drive 文字の割当ての変化を見落とす）／ 保存先に取外し可能な drive を選べなくする（既に選んだ人の設定を壊す。MNT-01-D10 の棄却案と同じ）／ 同じ folder のときは PC の中の保持日数の掃除を止める（§71.5 の契約を変え、PC の中の backup が無制限に溜まる）
- Compatibility: 既存の `backup_path` の値は書き換えない。用意の前の店（状態の file が無い）は、保存先の選択だけが目印のある媒体の `InventoryBackup` を止め、ほかは今のまま。`OffsiteFailureKind` に 1 値、`OffsiteError` に 1 値、command を 1 つ（43 §43.8.8）足す。`CmdErrorKind` は変えない
- 見直し契機: PC の中の保存先に USB メモリそのものを使う運用を owner が求めたとき。媒体の root や `InventoryBackup` の中の folder を保存先にした組み合わせで、互いの掃除が file を消す経路が見つかったとき

**MNT-01-D12: PC の日付より先の日付の backup は写す元と古さの判定に使わず、媒体の掃除で数えず消さず、先の日付の成功の記録は無いものとして知らせる**

- 決定: (1) 写す元（§71.11.4 手順 2）と `local_backup_old`（§71.11.5）は、`list_backups` のうち名前の日付（§71.3）が今日（PC のローカル日付）以前の file の先頭で決める（`mnt::offsite` の同じ 1 つの関数）。(2) `offsite_status` は、写した日と写した控えの日付の両方が今日より後の成功の記録を、無いものとして返す（§71.11.5）。(3) 先の日付の file と記録を、アプリは PC の中でも媒体の上でも消さず・名前を変えず・書き換えない。PC の中の掃除（§71.5、MNT-01-D3）、一覧（§71.6）、今日の backup の判定（§71.8）は変えない。(4) 媒体の掃除（§71.11.4 手順 4g）は、名前の日付が今日以前の写しだけを数えて新しい `OFFSITE_KEEP` 本を残し、今日より後の名前の写しは数えず消さない（日付の比べ方は (1) と同じ）。今写した file を消さない規則（MNT-01-D8）は変えない。D-114 の (1) の「新しい 30 本」はこの (4) で読む（D-162 の (7)）
- Why: owner の決定（2026-11-19、repo 外の回答台帳 TD-816: PC の中の先の日付の file はそのままにし、先の日付の成功の記録は記録なしの扱いで今の「まだ写せていません」の文で知らせる。TD-820: 媒体の掃除も直し、先の日付の名前の写しは 30 本に数えず消さない）。PC の時計が先へ進んでから直ると、先の日付の名前の file が `list_backups` の先頭に残り続け、写し済みなら確認が毎回 `UpToDate` になって、PC の日付がその日付になるまで新しい backup が媒体へ写らない。日数も負になって `stale` が立たず、知らせも出ない。PC の時計が戻っている間も、本当の日付の最新が先頭に残って同じになる（起票の時に 3 つの筋を一時の test で再現した。packet の「調べ」）。PC の外の控えは黙って止まらないことが要る（MNT-01-D8 の Why）。先の日付の記録は「いつ写せたか」を言えないので、読めない記録と同じく知らせる側に倒す（§71.11.5）。(4) の理由: (1) で今日の backup が写るようになると、止まっていた手順 4g が写すたびに動く。名前の全部で 30 本を数えると、先の日付の名前の写しが本当の日付の写しを押し出す（媒体に先の日付の名前 30 本と今日より前の名前 5 本があると、今日の file が写った時に今日より前の 5 本が全部消えた。packet の「調べ」の S4 (a) の実測）。(4) の規則が残す写しは、名前の全部で数える規則が残す写しを必ず含む（先の日付の名前は全部残り、今日以前の名前の順位は先の日付の名前を除いても下がらない）
- Rejected alternatives: 媒体の掃除は名前の全部で 30 本を数えるままにし、受けるリスクとして書く（TD-820 で採らなかった案。媒体に先の日付の名前の写しがあると、今日の backup が写るたびに本当の日付の写しが押し出されて消え、消えた写しは戻らない）／ 日数が負のときだけ `stale` にし、写す元は変えない（知らせは出るが写しは止まったままで、文は「USB メモリは差してありますが、写せません」になり直し方が外れる）／ 写す元だけ変え、先の日付の記録はそのまま使う（USB メモリが見えないままだと、PC の日付が記録の日付 + `OFFSITE_STALE_DAYS` 日になるまで知らせが出ない）／ 先の日付の file をアプリが消す・別の名前へ退避する（破壊的で、PC の中の掃除は今のままという owner の決定〈repo 外の回答台帳 TD-673〉と衝突する。時計が戻っているだけの間は、本当の日付の正しい backup を消すことになる）／ `list_backups` の中で除く（一覧と復元の画面から先の日付の file が消える）／ 名前でなく file の更新日時で新しさを決める（copy と媒体の file system で変わり、名前が日時の正本という §71.3 の規約を崩す）／ 時刻まで比べる（`offsite_status` は日付だけを受ける〈43 §43.8.4〉ので、写す元と古さの判定の規則が 2 つに割れる）／ 先の日付の記録のとき `UpToDate` で成功の記録を書き直す（写していない時刻を「写せた日時」に書く。§71.11.4 のエラーの表は、記録が古いままの `UpToDate` を次の写しまで知らせる側に置いている）／ 「PC の日付を確かめてください」の文を足す（画面の文と目視が要る。時計が今ずれているのか、前にずれていた跡なのかをアプリは見分けられない）
- Compatibility: command・DTO の形・状態の file の形・`app_settings`・画面の文字列は変えない。`days_since_last_success` は負の値を返さなくなる（今は負を返しうるが、画面は `stale` のときしか日数を出さない）。状態の file の先の日付の記録は読めるまま残る。成功の記録の有効さは読取りの日と記録の `min(写した日, 控えの日付)` を比べて決め（§71.11.5）、記録の更新は §71.11.4 手順 5・6 に従う。媒体の上の写しは今ある file のまま始まり（この決定の前に消えた写しは戻らない）、先の日付の名前の写しがある媒体では 30 本より多く残る
- 見直し契機: 先の日付の file（PC の中・媒体の上）があることを画面で知らせたい・アプリに片付けさせたいと owner が求めたとき。先の日付の名前の写しで媒体の空きが足りなくなったとき。PC の中の掃除の規則（MNT-01-D3）を変えるとき（同じ「先の日付の file」の扱いで決める）。同じ日の中の時刻まで比べる必要が出たとき（時計が同じ日の中で数時間先へ進んでから直ると、その日の残りの backup は写らず、翌日の backup から写る）

---

### 71.12 inspect_backup（控えを確かめる、MNT-01-D9）

控えの作成日時を復元結果へ渡す。移行停止は成功にせず、手順8の元DB復帰の結果を区別する。

**関数要求**: 選んだ backup file を変えずに開き、この版のアプリで戻せるか（版）、壊れていないか（`quick_check`）、何が入っているか（商品の数・最後の記録）を返す。復元の前の確かめ（UI-11b-D15）と、復元の予行演習の短い確かめ（§71.13）と、`create_backup` の作業名の検査（MNT-01-D7 の手順 4a）と、PC の外へ写す元の検査（§71.11.4 手順 3a）が使う。どの入口も同じ 1 つの関数と下の「使える控え」の判定を使い、別の判定を書かない。

**シグネチャ**:
```
fn inspect_backup(backup_path: &Path) -> Result<BackupInspection, DbError>

#[derive(Debug, serde::Serialize, specta::Type)]
struct BackupInspection {
    file_name: String,
    created_at: Option<String>,       // §71.3 の規約に合えば YYYY-MM-DD HH:MM:SS
    size_bytes: u64,
    schema_version: i64,
    app_max_version: i64,
    newer_than_app: bool,             // schema_version > app_max_version
    quick_check_ok: bool,
    product_count: Option<i64>,       // 版がアプリ以下で quick_check が ok のときだけ
    last_operation_at: Option<String>,// 同上。operation_logs の created_at の最大
}
```

**処理ステップ**:
1. `backup_path` を読取り専用・作成なし・`immutable=1` の URI で開く（journal・`-wal`・`-shm` を作らず、file と folder を変えない。USB の上でもそのまま開く）。URI の組み方: `backup_path` の文字列（Windows は `\` のまま。`\`→`/`・`//` の圧縮・drive 文字の前の `/` を行わない）の `%`・`?`・`#` を 1 回の走査で `%25`・`%3f`・`%23` に置き換え、前に `file:`、後ろに `?immutable=1` を付け、`SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_URI` で開く。理由: `create_backup` の手順 4a に渡る作業名は Windows では `\\?\Volume{GUID}\…`（§71.4 の「書く先の固定」）で `?` を含み、符号化しないと `?` 以降が query になる。SQLite の URI の解析は `file:` の直後が `//` のときだけ authority を見て、それ以外は `%HH` の復号と `?`・`#` の区切りだけで `\` を触らない（https://www.sqlite.org/uri.html ）。`\` を `/` に変えると `\\?\` の前置が Windows の VFS に認められず別の path に解決する。`SQLITE_OPEN_READ_ONLY` を落とすと `immutable=1` でも無い file を作る。URI を使わない読取り専用の open は WAL の header の file で `-wal`・`-shm` を作りうる（https://www.sqlite.org/wal.html ）ので、URI + `immutable=1` の形に限る
2. 版を `read_current_version_without_ddl`（22 §3.2 の手順 1。migrate と同じ関数を `pub(crate)` で共有し、同じ判定を二重に書かない）で読み、`app_max_version()` と比べる
2a. **このアプリの backup か**: 版が 0（`schema_versions` の表が無い〈空の file・別用途の SQLite の DB〉、または表が空。`read_current_version_without_ddl` はどちらも 0 を返す、`db/migration.rs` の `read_current_version_without_ddl`・`get_current_version`）なら `DbError::QueryFailed`（読めない控え）。版が `app_max_version()` 以下なら、必須の表 `products`・`operation_logs`・`app_settings`（v1 から在る表、`db/schema_v1.rs`）が `sqlite_master` に全部あることを確かめ、無ければ `DbError::QueryFailed`。新しすぎる版は表を見ない（新しい版の表の形を古い版が決めつけない）。版 0 を戻すと既存の restore の migrate が新規の DB として表を作り、店の記録の無い DB へ置き換わるため
3. `PRAGMA quick_check` の結果が 1 行の `ok` なら `quick_check_ok = true`
4. `newer_than_app = false` かつ `quick_check_ok` のときだけ `SELECT COUNT(*) FROM products` と `SELECT MAX(created_at) FROM operation_logs` を読む。失敗は `None`（検査の結果を変えない）
5. `BackupInspection` を返す

**使える控え**（共有の判定）: `inspect_backup` が `Ok` で、`newer_than_app = false` かつ `quick_check_ok = true`。復元の詳細（UI-11b-D15）はこれを満たす控えだけを確認の手順へ進め、`create_backup` の手順 4a と §71.11.4 の手順 3a は満たさない file を公開・写し・成功の記録・掃除へ進めない。

**エラーハンドリング**: 開けない・版を読めない（`schema_versions` の確認の失敗を含む）・このアプリの backup でない（手順 2a）→ `DbError`（CMD は「この控えを読めませんでした」、43 §43.8.5）。file の metadata の失敗 → `DbError::QueryFailed`（MNT-01-D6 と同じく 0 に倒さない）。

**MNT-01-D9: 復元の前に控えを確かめ、新しすぎる版と壊れた控えを、確認の手順へ進む前に固有の文言で止める（D-114）**

- 決定: 復元の詳細（UI-11b の `restore_detail`）は、選んだ控え（一覧の行・選んだ file のどちらも）に `inspect_backup` を行う。`newer_than_app` なら「この控えは、より新しい版のアプリで作られています。この版のアプリでは戻せません。新しい版のアプリを入れてから戻してください（今のデータは変わっていません）。」、`quick_check_ok = false` なら「この控えは壊れているため戻せません。別の控えを選んでください。」、`inspect_backup` が `Err`（このアプリの backup でない空の・別用途の DB を含む、§71.12 手順 2a）なら「この控えを読めませんでした。別の控えを選んでください。」を出し、復元へ進む button を出さない（事前バックアップも作らない）。差し替えの後の open の拒否（MNT-03-D11）は今のまま最後の守りとして残し、確かめた後に file が替わって新しすぎる版・開けない file になった場合などは、その経路の既存の文言（`restore_failed_recovered`）になる。確かめた後に file が替わった場合（同じ drive 文字の媒体の入れ替えを含む）、差し替えの後の open が止めるのは新しすぎる版と開けない file までで、このアプリのものでない DB は止まらない（restore の契約は変えない、Non-scope。復元の前の事前バックアップ〈D-032〉から戻せる）。作り直しの起点の migration（22 §16 の vB、§19 の v9）より前の版の開発・試験 DB の控えで、その migration の止まる検査（22 §16 の vB、§19）に当たるものも、確かめは「戻せます」になり、差し替えの後の migrate で止まって同じ文言になる（確かめは版・このアプリの backup か〈§71.12 手順 2a〉・`quick_check` を見て、migration の止まる条件は見ない）。店の初回の版はそれらの migration を含む（D-123 (4)）ので、店で作る控えはこの形にならない。作り直しの手順（22 §16）は古い控えも移す
- Why: 新しすぎる版の backup の復元は、事前バックアップ・2 段の確認・差し替えの後の open で初めて拒否され、画面は「もう一度お試しください」になる。同じ backup で何度試しても失敗するのに、版の事情が利用者に伝わらない（`docs/backlog.md` の「保存と起動の守りの follow-up」の (2)）。壊れた backup は差し替えの後の open で見つからず、壊れた DB に戻りうる。確認の手順へ進む前に止めれば、DB にも事前バックアップにも触れない
- Rejected alternatives: restore の error に新しい kind（例: 新しすぎる版）を足す（MNT-01-D4 の 3 値の wire と復旧の分類を変える。文言は事前バックアップと 2 段の確認の後にしか出ない）／ `restore_failed_recovered` の message の中身で分ける（MNT-01-D4 が禁じる文字列の判定）／ 版の判定を restore にもう 1 つ書く（MNT-03-D11 が避けた二重化。本決定は同じ関数を共有する）／ 確かめに `integrity_check` を使う（遅い。MNT-01-D7 と同じ理由で `quick_check`）
- Compatibility: `restore_backup` の command・`RestoreBackupRequest`・`RestoreError` の 3 値・`CmdErrorKind` の restore の 3 値・UI-11b-D2〜D5 の 2 段の確認と break-glass は変えない。MNT-03-D11 の「restore に版の事前検査は足さない」は「restore の中には足さず、復元の前の確かめ（本決定）が同じ関数で文言と早い停止を受け持つ」に改めた（22 §3.2）
- 見直し契機: 古い版のアプリで新しい DB を読む互換を設けるとき（MNT-03-D11 と同じ）。backup の file の形（`VACUUM INTO`）を替えるとき

---

### 71.13 復元の予行演習（D-114）

> [D-194](../adr/2026-12-18-square-register.md) の D11・X81。新しい PC でも §71.7 手順 6a の割当検査を通す。切替前は 33 §16.3 の基準より後の締めで全枠を照合する。切替後は旧レジの締めを待たず、正しい店舗に再接続し、占有と予約を照合してから新しい番号を出す。

PC の外の控えが「ある」だけでなく「戻せる」ことを、店の今のデータを変えずに確かめる手順。実施者と頻度は下の各段のとおり（owner 決定 2026-10-08、repo 外の回答台帳 TD-197、D-114）。

| 段 | いつ | だれ | 手順 | 合格 |
|---|---|---|---|---|
| 短い確かめ | 媒体を入れ替えるたび（店の型は C、§71.11.6。差しっぱなしだけの A なら月に 1 回） | owner（店主でもできる） | (1) 持ち帰っていた媒体を差した直後、アプリが今日の控えを写す前（差してから 60 秒の確認の前）に、バックアップ画面の「控えを選んで確かめる」→ 差した媒体の `InventoryBackup` の最新の file を選ぶ（持ち帰っている間の媒体の記憶を、媒体から読ませて確かめる）。確かめの間は 60 秒の確認が止まる（68 UI-11b-D15）ので、結果を見たら詳細を閉じて画面を `ready` に戻す（確認が再開する）。(2) card が「差してある控え: 控え N」と今日の日時になるのを待つ（再開から 60 秒以内）。A は (1) の代わりに、差してある媒体の最新の file を選ぶ | (1)「この控えは戻せます」と、作成日時がこの媒体を前に差していた最後の日（前回の入れ替えの日。A なら前の営業日）以降で、最後の記録がその日の作業と合う。(1) で 60 秒の写しが先に済んでいた場合は、最新が今日の控えになるので、2 番目に新しい file で (1) を見る。(2) card に今日の日時と、差した媒体の札 |
| 通しの演習 | 運用を始める前（go-live の前。関門 12 の受入とは別の日でよい）と、migration を含むアプリの更新の後 | owner | 開発用の Windows で、[initial-load-runbook.md](../initial-load-runbook.md#復元の通しの演習) の「復元の通しの演習」の手順で行う | 戻った後の画面で、商品の数（売上のある data なら最後の営業日の売上も）が、戻す前に控えた数と合う |
| 本番の復元（PC を失ったとき） | — | owner | 新しい PC にアプリを入れて起動 → バックアップ画面の「控えを選んで確かめる」→ 媒体の最新の控え → 確かめの結果を見る → 2 段の確認 → 戻る → **バックアップ画面の「今すぐバックアップを作成」を押す**（新しい PC の起動時の自動 backup と復元の事前バックアップは空の DB の控えで、今日の backup と数えられ、押さないと媒体へ写る最新が空の控えになる）。押す前に「現在の保存先」が新しい PC の中の folder かを見て、古い PC の path（戻した DB の `backup_path`）なら「保存先を選ぶ」で選び直す →「この USB メモリを控えの保存先にする」で媒体を登録し直す（目印の `medium_id` と札の名前を引き継ぐ）。残っている控えはすべて登録し直してから、新しい USB メモリを用意する（先に新しい媒体を用意すると、後で登録し直す控えと札が重なる） | 戻った後、ホームの「PC の外の控え」の知らせが消える（次の確認で写る）。登録し直した後、「控えを選んで確かめる」で媒体の最新の控えを開き、商品の数と最後の記録の日時が戻した結果と合う（空の控えが写っていない） |

- 店の PC で通しの演習（実際の復元）をしない（演習の data と PC は TD-842、D-162）: 復元は店の今のデータを控えの時点へ戻す破壊的な操作（UI-11b、D-032）で、演習のために店の記録を巻き戻さない
- 開発用の Windows に店のデータを置く間の扱い（消す時期）は owner の判断。repo に実データ・backup file を置かない（AGENTS.md の Safety）
