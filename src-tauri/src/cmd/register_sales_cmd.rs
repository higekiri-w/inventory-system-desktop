//! CMD-15: Square の会計を読む時計と、その場で読む command（28 の SPEC-SQR-D7）
//!
//! L10 まで、時計を始めず、画面からも呼ばない（SPEC-SQ-D14）。

use super::register_link_cmd::off_runtime;
use crate::biz::register_link::{LinkError, LinkProblem, LinkState};
use crate::biz::register_sales::last_read;
use crate::biz::register_sales_sync::{read_once, Part};
use crate::biz::DbConnection;
use crate::cmd::{AppState, CmdError};
use chrono::Utc;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;
use std::time::Duration;
use tauri::Manager;

/// 会計を読んだ後の状態
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct RegisterSalesRead {
    /// 最後に成功した読取りを始めた時の、PC の時刻（日本時間）。一度も無ければ null
    pub read_at: Option<String>,
    /// 読めない記録がある日
    pub unreadable: Vec<UnreadableDays>,
    /// この回が済まなかった訳
    pub problem: Option<LinkProblem>,
}

#[derive(Debug, serde::Serialize, specta::Type)]
pub struct UnreadableDays {
    /// null なら、始まりは分からない
    pub from: Option<String>,
    pub to: String,
}

/// 新しい分だけを読み、済んだ後の状態を返す。つながらないことは失敗にしない。前の数字は使えるからだ
fn read(db: &Mutex<DbConnection>, state: &LinkState) -> Result<RegisterSalesRead, CmdError> {
    let problem = match read_once(db, state, Part::New, &Utc::now) {
        Ok(()) | Err(LinkError::NotConnected) => None,
        Err(LinkError::NeedsReconnect) => Some(LinkProblem::NeedsReconnect),
        Err(error @ LinkError::Db(_)) => return Err(error.into()),
        Err(_) => Some(LinkProblem::Unreachable),
    };
    let conn = db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    let end = last_read(&conn)?;
    let (read_at, unreadable) = end.map(|end| (end.read_at, end.unreadable)).unzip();
    let unreadable = unreadable.into_iter().flatten().map(|days| UnreadableDays {
        from: days.from.map(|day| day.to_string()),
        to: days.to.to_string(),
    });
    Ok(RegisterSalesRead {
        read_at,
        unreadable: unreadable.collect(),
        problem,
    })
}

/// 今の会計を読む。画面は、前の数字を出したまま待つ
#[tauri::command]
#[specta::specta]
pub async fn read_register_sales(app: tauri::AppHandle) -> Result<RegisterSalesRead, CmdError> {
    off_runtime(app, read).await
}

/// 時計を始める。起動の直後に 1 回、その後 `interval` ごと。始めるのは L10
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) fn start_register_sales_timer<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    interval: Duration,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("register-sales".to_string())
        .spawn(move || loop {
            tick(&app);
            std::thread::sleep(interval);
        })
        .map(|_| ())
}

/// 時計の 1 回分。失敗しても panic しても戻り、次の回が同じ所から読む
fn tick<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let ran = catch_unwind(AssertUnwindSafe(|| {
        let (app_state, link) = (app.state::<AppState>(), app.state::<LinkState>());
        let read = |part| read_once(&app_state.db, &link, part, &Utc::now);
        read(Part::New).and_then(|()| read(Part::Older))
    }));
    match ran {
        // 通信の失敗は、通信の部品が書いている
        Ok(Err(LinkError::Db(error))) => tracing::error!(%error, "レジの会計を保存できません"),
        Ok(_) => {}
        Err(_) => tracing::error!("レジの会計を読む途中で panic"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biz::register_link::LINK_KEY;
    use crate::biz::register_sales_sync::tests::Till;
    use crate::db::register_sales_repo::LAST_READ_KEY;
    use crate::db::{init_database, system_repo};
    use crate::io::square_api::fake::{error, Reply};
    use crate::io::square_sales::fake::{order, payment, utc, with, List};
    use serde_json::{json, Value};
    use std::sync::MutexGuard;
    use std::time::Instant;
    use tauri::test::MockRuntime;

    const LOCATIONS: &str = "/v2/locations";
    const PAYMENTS: &str = "/v2/payments";
    /// 新しい分の 1 回と、続けて読む古い範囲の 1 回の要求
    const ROUND: [&str; 8] = [
        LOCATIONS,
        "/v2/orders/search",
        PAYMENTS,
        "/v2/refunds",
        LOCATIONS,
        "/v2/orders/search",
        PAYMENTS,
        "/v2/refunds",
    ];

    /// 会計が 1 つ在る店と、同じ DB を開いた偽の app。レジとの接続は `plug` が置く
    fn store() -> (Till, tauri::App<MockRuntime>) {
        let till = Till::new();
        till.sell("A", 500, utc("2026-12-22T02:00:00Z"));
        till.sq().now = utc("2026-12-22T03:00:00Z");
        let path = till.pc.dir.path().join("test.db");
        let app = tauri::test::mock_builder()
            .manage(AppState {
                db: Mutex::new(init_database(path.to_str().unwrap()).unwrap()),
            })
            .invoke_handler(tauri::generate_handler![mock_read])
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        (till, app)
    }

    /// レジとの接続を app に置く。置くまで、時計の回は panic する
    fn plug(till: &Till, app: &tauri::App<MockRuntime>) {
        app.manage(till.pc.start(&till.fake));
    }

    fn db(app: &tauri::App<MockRuntime>) -> MutexGuard<'_, DbConnection> {
        app.state::<AppState>().inner().db.lock().unwrap()
    }

    fn set_link(app: &tauri::App<MockRuntime>, record: Option<&str>) {
        let conn = db(app);
        match record {
            Some(record) => system_repo::upsert_setting(&conn, LINK_KEY, record).unwrap(),
            None => {
                let forget = "DELETE FROM app_settings WHERE key = ?1";
                conn.execute(forget, [LINK_KEY]).unwrap();
            }
        }
    }

    fn paths(till: &Till) -> Vec<&'static str> {
        till.sq().asked.iter().map(|(path, _)| *path).collect()
    }

    fn wait_for(what: &str, done: impl Fn() -> bool) {
        let limit = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < limit, "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn test_register_sales_cmd_req401_timer() {
        // REQ-401 / SPEC-SQR-D7: 起動の直後に新しい分を、続けて古い範囲を読む
        let (till, app) = store();
        plug(&till, &app);
        start_register_sales_timer(app.handle().clone(), Duration::from_secs(600)).unwrap();
        wait_for("起動の直後に読まない", || paths(&till).len() >= 8);
        assert_eq!(paths(&till), ROUND);
        let older = |body: &Value| body.to_string().contains("end_");
        let asked = till.asked();
        assert!(asked[..4].iter().all(|(_, body)| !older(body)), "{asked:?}");
        assert!(asked[5..].iter().all(|(_, body)| older(body)), "{asked:?}");

        // 2 回目からも動く。初めは、接続が置かれていないので panic する
        let (till, app) = store();
        let record = till.pc.record();
        set_link(&app, None);
        start_register_sales_timer(app.handle().clone(), Duration::from_millis(20)).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        // まだつないでいなければ、通信しない
        plug(&till, &app);
        std::thread::sleep(Duration::from_millis(100));
        assert!(till.asked().is_empty());
        // 初めの 1 回だけ落ちる。古い範囲には進まず、次の回が読む
        let mut down = true;
        till.hook(move |_, _, _| std::mem::take(&mut down).then(|| error(503, "DOWN")));
        set_link(&app, record.as_deref());
        wait_for("2 回目が動かない", || paths(&till).len() >= 17);
        let asked = paths(&till);
        assert_eq!(asked[..17], [&[LOCATIONS][..], &ROUND, &ROUND].concat());
        set_link(&app, None); // 時計は止められないので、通信だけを止める
        assert!(last_read(&db(&app)).unwrap().is_some());
    }

    // 製品の command は Wry の AppHandle を取るので、偽の runtime では同じ中身をここで包む
    #[tauri::command]
    async fn mock_read(app: tauri::AppHandle<MockRuntime>) -> Result<RegisterSalesRead, CmdError> {
        off_runtime(app, read).await
    }

    #[test]
    fn test_register_sales_cmd_req401_over_ipc() {
        // REQ-401 / SPEC-SQR-D7、SPEC-SQ-D9: 画面から呼んだ道で読み、済まなかった訳を返す
        let (till, app) = store();
        plug(&till, &app);
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let read = || {
            let origin = if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            };
            tauri::test::get_ipc_response(
                &webview,
                tauri::webview::InvokeRequest {
                    cmd: "mock_read".into(),
                    callback: tauri::ipc::CallbackFn(0),
                    error: tauri::ipc::CallbackFn(1),
                    url: origin.parse().unwrap(),
                    body: tauri::ipc::InvokeBody::Json(json!({})),
                    headers: Default::default(),
                    invoke_key: tauri::test::INVOKE_KEY.to_string(),
                },
            )
            .map(|body| body.deserialize::<Value>().unwrap())
        };

        // まだつないでいない
        let record = till.pc.record();
        set_link(&app, None);
        let nothing = json!({ "read_at": null, "unreadable": [], "problem": null });
        assert_eq!(read(), Ok(nothing));
        assert!(till.asked().is_empty());
        // つないだが、初めの 1 回が読めない
        set_link(&app, record.as_deref());
        till.hook(|_, _, _| Some(error(503, "DOWN")));
        let first = json!({ "read_at": null, "unreadable": [], "problem": "unreachable" });
        assert_eq!(read(), Ok(first));

        // 読めない記録が 2 件。作った時刻も読めなければ、始まりは分からない
        till.sq().hook = None;
        let at = utc("2026-12-22T02:00:00Z");
        for (id, fields) in [
            ("X", json!({ "state": null })),
            ("Y", json!({ "state": null, "created_at": "" })),
        ] {
            let made = order(id, at, vec![], vec![]);
            let mut square = till.sq();
            let version = square.put(List::Orders, made);
            version.body = with(version.body.clone(), fields);
        }
        till.sq().put(List::Payments, payment("P", "A", 1, at));
        till.asked();
        let before = Utc::now().timestamp();
        let shown = read().unwrap();
        // 新しい分だけを読む。古い範囲は、待つ人のいない時計が読む
        assert_eq!(paths(&till), ROUND[..4]);
        let read_at = shown["read_at"].as_str().unwrap().to_string();
        assert!(read_at.ends_with("+09:00"), "{read_at}");
        let instant = chrono::DateTime::parse_from_rfc3339(&read_at).unwrap();
        assert!((before..=Utc::now().timestamp()).contains(&instant.timestamp()));
        let days = json!([
            { "from": "2026-12-19", "to": "2026-12-22" },
            { "from": null, "to": "2026-12-22" },
        ]);
        let want =
            |problem: Value| json!({ "read_at": read_at, "unreadable": days, "problem": problem });
        assert_eq!(shown, want(json!(null)));

        // 済まなくても、前の時刻と日を返す。画面を開き直しても同じ
        type Answer = fn() -> Reply;
        let cases: [(&str, Answer, &str); 4] = [
            (PAYMENTS, || error(503, "DOWN"), "unreachable"),
            (PAYMENTS, || error(401, "NO"), "needs_reconnect"),
            (LOCATIONS, || error(401, "NO"), "needs_reconnect"),
            (LOCATIONS, || error(503, "DOWN"), "unreachable"),
        ];
        for (at, answer, problem) in cases {
            till.hook(move |_, path, _| (path == at).then(answer));
            for _ in 0..2 {
                assert_eq!(read(), Ok(want(json!(problem))), "{at} {problem}");
            }
        }

        // DB の失敗だけを `Err` にする
        till.sq().hook = None;
        system_repo::upsert_setting(&db(&app), LAST_READ_KEY, "壊れた印").unwrap();
        let failed = read().unwrap_err();
        assert_eq!(failed["kind"], "internal");
    }
}
