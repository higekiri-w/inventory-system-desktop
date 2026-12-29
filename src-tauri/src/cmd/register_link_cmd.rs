//! CMD-14: レジとの接続（45 §45.5）
//!
//! 通信を待つので、4 つとも `off_runtime` を通す。`#[tauri::command(async)]` の同期の関数は async の runtime の
//! 上で走り、そこで待つと `reqwest` が panic する（45 §45.4 の 4）。

use crate::biz::register_link::{self, LinkError, LinkProblem, LinkState, LinkView};
use crate::biz::{BizError, DbConnection};
use crate::cmd::{AppState, CmdError};
use std::sync::Mutex;
use tauri::Manager;

#[derive(serde::Deserialize, specta::Type)]
pub struct CheckRegisterKeyRequest {
    pub key: String,
}

#[derive(serde::Deserialize, specta::Type)]
pub struct ConnectRegisterRequest {
    pub key: String,
    pub shop_id: String,
}

// 鍵を出さない（SPEC-LINK-D2）
impl std::fmt::Debug for CheckRegisterKeyRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CheckRegisterKeyRequest")
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for ConnectRegisterRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ConnectRegisterRequest")
            .field("shop_id", &self.shop_id)
            .finish_non_exhaustive()
    }
}

/// 貼った鍵で選べる店舗
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct RegisterKeyShops {
    /// 前につないだ店舗だけを返している
    pub connected_before: bool,
    pub shops: Vec<RegisterShop>,
}

#[derive(Debug, serde::Serialize, specta::Type)]
pub struct RegisterShop {
    pub id: String,
    /// 事業者の名
    pub seller: String,
    pub name: String,
}

#[derive(Debug, serde::Serialize, specta::Type)]
pub struct ConnectRegisterResult {
    /// 真なら、別の文字をコピーするよう案内する
    pub key_left_in_clipboard: bool,
}

#[derive(Debug, serde::Serialize, specta::Type)]
pub struct RegisterLinkView {
    /// 事業者の名
    pub seller: String,
    pub shop: String,
    pub problem: Option<LinkProblem>,
}

impl From<LinkView> for RegisterLinkView {
    fn from(link: LinkView) -> Self {
        Self {
            seller: link.seller,
            shop: link.shop,
            problem: link.problem,
        }
    }
}

impl From<LinkError> for CmdError {
    fn from(error: LinkError) -> Self {
        let refused = |message: &str| BizError::ValidationFailed(message.to_string()).into();
        match error {
            LinkError::KeyUnreadable => refused(
                "アクセストークンを読み取れませんでした。Squareの画面で、もう一度コピーして貼り付けてください。",
            ),
            LinkError::NeedsReconnect => refused(
                "このアクセストークンでは接続できません。Squareの画面で「Production」のアクセストークンをコピーしてください。",
            ),
            LinkError::AnotherShop => {
                refused("前回接続した店舗を確認できません。Squareで店舗と営業状態を確認してください。")
            }
            // NotConnected は `open` だけが返し、ここの command からは来ない
            LinkError::NoShop | LinkError::NotConnected => {
                refused("接続できる店舗が見つかりません。もう一度「確認」を押してください。")
            }
            LinkError::Unreachable => CmdError::internal(
                "Squareに接続できません。インターネット接続を確認して、もう一度お試しください。",
                "レジにつながらない",
            ),
            LinkError::KeyNotSaved(error) => {
                CmdError::internal("アクセストークンをこのパソコンに保存できませんでした。もう一度お試しください。", error)
            }
            LinkError::Db(error) => BizError::from(error).into(),
        }
    }
}

fn check(
    db: &Mutex<DbConnection>,
    state: &LinkState,
    request: &CheckRegisterKeyRequest,
) -> Result<RegisterKeyShops, CmdError> {
    let found = register_link::check_key(db, state, &request.key)?;
    Ok(RegisterKeyShops {
        connected_before: found.connected_before,
        shops: found
            .shops
            .into_iter()
            .map(|shop| RegisterShop {
                id: shop.id,
                seller: shop.seller,
                name: shop.name,
            })
            .collect(),
    })
}

fn connect(
    db: &Mutex<DbConnection>,
    state: &LinkState,
    request: &ConnectRegisterRequest,
) -> Result<ConnectRegisterResult, CmdError> {
    Ok(ConnectRegisterResult {
        key_left_in_clipboard: register_link::connect(db, state, &request.key, &request.shop_id)?,
    })
}

fn current(
    db: &Mutex<DbConnection>,
    state: &LinkState,
) -> Result<Option<RegisterLinkView>, CmdError> {
    Ok(register_link::current(db, state)?.map(Into::into))
}

fn recheck(
    db: &Mutex<DbConnection>,
    state: &LinkState,
) -> Result<Option<RegisterLinkView>, CmdError> {
    Ok(register_link::recheck(db, state)?.map(Into::into))
}

/// 通信を待つ仕事を、async の runtime の外の thread で流す
pub(super) async fn off_runtime<R: tauri::Runtime, T: Send + 'static>(
    app: tauri::AppHandle<R>,
    work: impl FnOnce(&Mutex<DbConnection>, &LinkState) -> Result<T, CmdError> + Send + 'static,
) -> Result<T, CmdError> {
    tauri::async_runtime::spawn_blocking(move || {
        work(&app.state::<AppState>().db, &app.state::<LinkState>())
    })
    .await
    .unwrap_or_else(|error| {
        Err(CmdError::internal(
            "レジとの接続処理を完了できませんでした。もう一度お試しください。",
            error,
        ))
    })
}

/// 貼られた鍵を確かめ、つなげる店舗を返す。何も保存しない
#[tauri::command]
#[specta::specta]
pub async fn check_register_key(
    app: tauri::AppHandle,
    request: CheckRegisterKeyRequest,
) -> Result<RegisterKeyShops, CmdError> {
    off_runtime(app, move |db, state| check(db, state, &request)).await
}

/// 選んだ店舗につなぎ、鍵と店舗を保存する
#[tauri::command]
#[specta::specta]
pub async fn connect_register(
    app: tauri::AppHandle,
    request: ConnectRegisterRequest,
) -> Result<ConnectRegisterResult, CmdError> {
    off_runtime(app, move |db, state| connect(db, state, &request)).await
}

/// 今の接続を返す。まだつないでいなければ null
#[tauri::command]
#[specta::specta]
pub async fn get_register_link(
    app: tauri::AppHandle,
) -> Result<Option<RegisterLinkView>, CmdError> {
    off_runtime(app, current).await
}

/// 今の接続を、Square に 1 回確かめて返す。まだつないでいなければ null
#[tauri::command]
#[specta::specta]
pub async fn check_register_link(
    app: tauri::AppHandle,
) -> Result<Option<RegisterLinkView>, CmdError> {
    off_runtime(app, recheck).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biz::register_link::test_support::Pc;
    use crate::cmd::CmdErrorKind;
    use crate::db::DbError;
    use crate::io::clipboard;
    use crate::io::square_api::fake::{error, shops, FakeSquare};
    use serial_test::serial;
    use tauri::test::MockRuntime;

    const KEY: &str = "synthetic-key-never-written";
    const NEXT_KEY: &str = "synthetic-key-replaced";

    fn paste(key: &str) -> CheckRegisterKeyRequest {
        CheckRegisterKeyRequest { key: key.into() }
    }

    fn choose(key: &str) -> ConnectRegisterRequest {
        ConnectRegisterRequest {
            key: key.into(),
            shop_id: "L1".into(),
        }
    }

    fn json(reply: impl serde::Serialize) -> String {
        serde_json::to_string(&reply).unwrap()
    }

    /// folder の中の全部の file。DB を開いたまま読む
    fn files(dir: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .flat_map(|path| {
                if path.is_dir() {
                    files(&path)
                } else {
                    let bytes = std::fs::read(&path).unwrap();
                    vec![(path, bytes)]
                }
            })
            .collect()
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_key_never_reaches_files_or_replies() {
        // REQ-905 / 45 SPEC-LINK-D2・X85: つなぐ → 断られる → 貼り直す → バックアップを作る、の後に鍵が残らない
        let pc = Pc::new();
        let seen = || shops(&[("L1", "ACTIVE")]);
        let square = FakeSquare::start(vec![
            seen(),
            seen(),
            error(401, "UNAUTHORIZED"),
            error(503, "DOWN"),
            seen(),
            seen(),
            error(401, "UNAUTHORIZED"),
        ]);
        let state = pc.start(&square);
        let mut said = Vec::new();
        let ((), log) = crate::test_tracing::capture(|| {
            let mut say = |reply: Result<String, CmdError>| {
                said.push(match reply {
                    Ok(reply) => reply,
                    Err(error) => {
                        format!("{error:?} {}", serde_json::to_string(&error).unwrap())
                    }
                });
            };
            say(check(&pc.db, &state, &paste(KEY)).map(json));
            say(connect(&pc.db, &state, &choose(KEY)).map(json));
            say(connect(&pc.db, &state, &choose(KEY)).map(json));
            say(connect(&pc.db, &state, &choose(KEY)).map(json));
            say(check(&pc.db, &state, &paste(&format!("{KEY} {KEY}"))).map(json));
            say(connect(&pc.db, &state, &choose(NEXT_KEY)).map(json));
            say(current(&pc.db, &state).map(json));
            say(recheck(&pc.db, &state).map(json));
            say(recheck(&pc.db, &state).map(json));
            pc.db
                .lock()
                .unwrap()
                .execute(
                    "UPDATE app_settings SET value = '{}' WHERE key = 'register_link'",
                    [],
                )
                .unwrap();
            say(recheck(&pc.db, &state).map(json));
            let conn = pc.db.lock().unwrap();
            crate::mnt::backup::create_backup(&conn, &pc.dir.path().join("backups")).unwrap();
        });
        assert_eq!(pc.key().as_deref(), Some(NEXT_KEY));
        assert_eq!(square.received().len(), 7);

        // 断られた回の行を捕まえていること。捕まえていなければ、下の「無い」は何も言っていない
        assert!(
            log.lines()
                .any(|line| line.contains("/v2/locations") && line.contains("status=401")),
            "{log}"
        );
        assert_eq!(said.len(), 10);
        assert!(
            said[2].contains("このアクセストークンでは接続できません"),
            "{said:?}"
        );
        assert!(said[8].contains("needs_reconnect"), "{said:?}");
        assert!(said[9].contains("データベースエラー"), "{said:?}");
        let files = files(pc.dir.path());
        let named = |end: &str| {
            files
                .iter()
                .any(|(path, _)| path.to_string_lossy().ends_with(end))
        };
        assert!(named("test.db") && named("test.db-wal"), "{files:?}");
        assert!(files
            .iter()
            .any(|(path, _)| path.starts_with(pc.dir.path().join("backups"))));

        for key in [KEY, NEXT_KEY] {
            assert!(!log.contains(key), "{log}");
            assert!(!said.iter().any(|reply| reply.contains(key)), "{said:?}");
            for (path, bytes) in &files {
                let found = bytes
                    .windows(key.len())
                    .any(|window| window == key.as_bytes());
                assert!(!found, "{}", path.display());
            }
        }
    }

    #[test]
    fn test_req905_secret_debug_is_masked() {
        // REQ-905 / 45 SPEC-LINK-D2: `{:?}` で鍵が出ない。鍵を受け取る command の型も同じ
        use crate::io::secret_store::parse;
        let key = "synthetic-key-debug";
        let shown = [
            format!("{:?}", parse(key).unwrap()),
            format!("{:?}", CheckRegisterKeyRequest { key: key.into() }),
            format!(
                "{:?}",
                ConnectRegisterRequest {
                    key: key.into(),
                    shop_id: "L0EXAMPLE".into(),
                }
            ),
        ];
        assert_eq!(shown[0], "***");
        assert!(!shown.iter().any(|text| text.contains(key)), "{shown:?}");
    }

    #[test]
    fn test_req905_link_errors_become_fixed_messages() {
        // REQ-905 / 45 §45.5: 失敗ごとの kind と文
        let cases = [
            (
                LinkError::KeyUnreadable,
                CmdErrorKind::Validation,
                "アクセストークンを読み取れませんでした。Squareの画面で、もう一度コピーして貼り付けてください。",
            ),
            (
                LinkError::NeedsReconnect,
                CmdErrorKind::Validation,
                "このアクセストークンでは接続できません。Squareの画面で「Production」のアクセストークンをコピーしてください。",
            ),
            (
                LinkError::AnotherShop,
                CmdErrorKind::Validation,
                "前回接続した店舗を確認できません。Squareで店舗と営業状態を確認してください。",
            ),
            (
                LinkError::NoShop,
                CmdErrorKind::Validation,
                "接続できる店舗が見つかりません。もう一度「確認」を押してください。",
            ),
            (
                LinkError::Unreachable,
                CmdErrorKind::Internal,
                "Squareに接続できません。インターネット接続を確認して、もう一度お試しください。",
            ),
            (
                LinkError::KeyNotSaved(std::io::Error::other("合成の失敗")),
                CmdErrorKind::Internal,
                "アクセストークンをこのパソコンに保存できませんでした。もう一度お試しください。",
            ),
            (
                LinkError::Db(DbError::QueryFailed("合成の失敗".into())),
                CmdErrorKind::Internal,
                "データベースエラーが発生しました。もう一度お試しください",
            ),
        ];
        for (error, kind, message) in cases {
            let shown = CmdError::from(error);
            assert_eq!((shown.kind, shown.message.as_str()), (kind, message));
        }
    }

    // 製品の command は Wry の AppHandle を取るので、偽の runtime では同じ中身をここで包む
    #[tauri::command]
    async fn mock_check(
        app: tauri::AppHandle<MockRuntime>,
        request: CheckRegisterKeyRequest,
    ) -> Result<RegisterKeyShops, CmdError> {
        off_runtime(app, move |db, state| check(db, state, &request)).await
    }

    #[tauri::command]
    async fn mock_connect(
        app: tauri::AppHandle<MockRuntime>,
        request: ConnectRegisterRequest,
    ) -> Result<ConnectRegisterResult, CmdError> {
        off_runtime(app, move |db, state| connect(db, state, &request)).await
    }

    #[tauri::command]
    async fn mock_current(
        app: tauri::AppHandle<MockRuntime>,
    ) -> Result<Option<RegisterLinkView>, CmdError> {
        off_runtime(app, current).await
    }

    #[tauri::command]
    async fn mock_recheck(
        app: tauri::AppHandle<MockRuntime>,
    ) -> Result<Option<RegisterLinkView>, CmdError> {
        off_runtime(app, recheck).await
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_commands_run_over_ipc() {
        // REQ-905 / 45 §45.5: 画面から呼んだ道で通信まで届く。async の runtime の上で待つと panic する
        let pc = Pc::new();
        let square = FakeSquare::start(vec![
            shops(&[("L1", "ACTIVE")]),
            shops(&[("L1", "ACTIVE")]),
            error(401, "UNAUTHORIZED"),
            error(401, "UNAUTHORIZED"),
        ]);
        let path = pc.dir.path().join("test.db");
        let app = tauri::test::mock_builder()
            .manage(AppState {
                db: Mutex::new(crate::db::init_database(path.to_str().unwrap()).unwrap()),
            })
            .manage(pc.start(&square))
            .invoke_handler(tauri::generate_handler![
                mock_check,
                mock_connect,
                mock_current,
                mock_recheck
            ])
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let invoke = |cmd: &str, args: serde_json::Value| {
            let origin = if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            };
            tauri::test::get_ipc_response(
                &webview,
                tauri::webview::InvokeRequest {
                    cmd: cmd.into(),
                    callback: tauri::ipc::CallbackFn(0),
                    error: tauri::ipc::CallbackFn(1),
                    url: origin.parse().unwrap(),
                    body: tauri::ipc::InvokeBody::Json(args),
                    headers: Default::default(),
                    invoke_key: tauri::test::INVOKE_KEY.to_string(),
                },
            )
            .map(|body| body.deserialize::<serde_json::Value>().unwrap())
        };

        assert_eq!(
            invoke("mock_current", serde_json::json!({})),
            Ok(serde_json::Value::Null)
        );
        assert_eq!(
            invoke(
                "mock_check",
                serde_json::json!({ "request": { "key": KEY } })
            ),
            Ok(serde_json::json!({
                "connected_before": false,
                "shops": [{ "id": "L1", "seller": "L1 の事業者", "name": "L1 の店" }],
            }))
        );
        let request = serde_json::json!({ "request": { "key": KEY, "shop_id": "L1" } });
        clipboard::put(KEY);
        assert_eq!(
            invoke("mock_connect", request.clone()),
            Ok(serde_json::json!({ "key_left_in_clipboard": false }))
        );
        assert_eq!(clipboard::text(), "");
        assert_eq!(
            invoke("mock_current", serde_json::json!({})),
            Ok(serde_json::json!({
                "seller": "L1 の事業者", "shop": "L1 の店", "problem": null,
            }))
        );
        let refused = invoke("mock_connect", request).unwrap_err();
        assert_eq!(refused["kind"], "validation");
        // 断られた鍵を確かめ直した結果は、command の失敗ではなく、今の状態として返る
        assert_eq!(
            invoke("mock_recheck", serde_json::json!({})),
            Ok(serde_json::json!({
                "seller": "L1 の事業者", "shop": "L1 の店", "problem": "needs_reconnect",
            }))
        );
    }
}
