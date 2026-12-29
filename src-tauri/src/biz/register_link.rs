//! BIZ-11: レジとの接続（45、D-216。D-194 の L1）
//!
//! つなぐ店舗を 1 つに決めて記録し、鍵と店舗を使うたびに確かめて、確かめ済みの通信の口を渡す。
//! DB の Mutex は、記録を読む間と書く間だけ取り、通信の間は放す。

use super::BizError;
use crate::db::{system_repo, DbConnection, DbError};
use crate::io::clipboard;
use crate::io::secret_store::{self, Secret};
use crate::io::square_api::{self, CallError, Client, Request, Shop, Waits};
use chrono::{DateTime, Utc};
use std::ops::RangeInclusive;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// つないだ店舗を持つ app_settings の key（SPEC-LINK-D3）
pub(crate) const LINK_KEY: &str = "register_link";

/// つないだ店舗。鍵は入れない
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Record {
    location_id: String,
    seller: String,
    shop: String,
}

/// 続いている問題。画面が、つなぎ直しか待つかを案内する
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LinkProblem {
    NeedsReconnect,
    Unreachable,
}

#[derive(Debug)]
pub(crate) enum LinkError {
    /// 貼られた文字が鍵の形をしていない
    KeyUnreadable,
    /// まだつないでいない（`open` だけ）
    NotConnected,
    /// 鍵が無い、断られた、記録の店舗が営業中でない
    NeedsReconnect,
    /// 前につないだ店舗が、貼られた鍵で見えない
    AnotherShop,
    /// 名の在る営業中の店舗が無い、選んだ店舗が無い、確かめている間に記録が替わった
    NoShop,
    Unreachable,
    KeyNotSaved(std::io::Error),
    Db(DbError),
}

impl From<DbError> for LinkError {
    fn from(error: DbError) -> Self {
        Self::Db(error)
    }
}

impl From<CallError> for LinkError {
    fn from(error: CallError) -> Self {
        match error {
            CallError::NeedsReconnect | CallError::Refused { status: 403, .. } => {
                Self::NeedsReconnect
            }
            CallError::Refused { .. } | CallError::NotSent | CallError::Unanswered => {
                Self::Unreachable
            }
        }
    }
}

/// 宛先・鍵の名前・待ち時間と、最後の問題。managed state に 1 つ置く。製品が置くのは `default()` だけ
pub(crate) struct LinkState {
    host: String,
    key_name: String,
    waits: Waits,
    /// memory だけに置く。書くのは `check_shop`（`open` と `recheck`）と `connect` だけ
    problem: Mutex<Option<LinkProblem>>,
}

impl Default for LinkState {
    fn default() -> Self {
        Self::new(!cfg!(debug_assertions))
    }
}

impl LinkState {
    pub(crate) fn new(release: bool) -> Self {
        let build = if release { "production" } else { "sandbox" };
        Self {
            host: square_api::host(release).to_string(),
            key_name: format!("InventorySystem/Square/{build}"),
            waits: square_api::WAITS,
            problem: Mutex::new(None),
        }
    }

    fn problem(&self) -> MutexGuard<'_, Option<LinkProblem>> {
        self.problem.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// 貼った鍵で選べる店舗
#[derive(Debug, PartialEq)]
pub(crate) struct KeyShops {
    /// 前につないだ記録が在り、その店舗だけを返している
    pub connected_before: bool,
    pub shops: Vec<Shop>,
}

/// 今の接続
#[derive(Debug, PartialEq)]
pub(crate) struct LinkView {
    pub seller: String,
    pub shop: String,
    pub problem: Option<LinkProblem>,
}

fn lock(db: &Mutex<DbConnection>) -> Result<MutexGuard<'_, DbConnection>, DbError> {
    db.lock()
        .map_err(|error| DbError::ConnectionFailed(error.to_string()))
}

/// 記録が在るのに読めなければ、「まだつないでいない」とみなさず失敗にする
fn read_record(conn: &DbConnection) -> Result<Option<Record>, DbError> {
    system_repo::get_setting(conn, LINK_KEY)?
        .map(|json| {
            serde_json::from_str(&json).map_err(|_| {
                DbError::QueryFailed("保存したレジの店舗の記録を読めません".to_string())
            })
        })
        .transpose()
}

/// 貼られた鍵と、その時の記録と、つないでよい店舗
fn verify(
    db: &Mutex<DbConnection>,
    state: &LinkState,
    key: &str,
) -> Result<(Secret, Option<Record>, Vec<Shop>), LinkError> {
    let secret = secret_store::parse(key).ok_or(LinkError::KeyUnreadable)?;
    let record = read_record(&*lock(db)?)?;
    let mut shops = Client::new(&state.host, &state.waits, &secret)?.open_shops()?;
    if let Some(record) = &record {
        shops.retain(|shop| shop.id == record.location_id);
        if shops.is_empty() {
            return Err(LinkError::AnotherShop);
        }
    } else {
        // 名が無いと自分の店か確かめられず、つなぐと後から替えられない
        shops.retain(|shop| !(shop.seller.trim().is_empty() && shop.name.trim().is_empty()));
    }
    if shops.is_empty() {
        return Err(LinkError::NoShop);
    }
    Ok((secret, record, shops))
}

/// 貼られた鍵でつなげる店舗を返す。何も保存しない
pub(crate) fn check_key(
    db: &Mutex<DbConnection>,
    state: &LinkState,
    key: &str,
) -> Result<KeyShops, LinkError> {
    let (_, record, shops) = verify(db, state, key)?;
    Ok(KeyShops {
        connected_before: record.is_some(),
        shops,
    })
}

/// もう一度確かめてから、鍵と店舗を保存する。コピーの中身に鍵が残ったかもしれなければ `true`
pub(crate) fn connect(
    db: &Mutex<DbConnection>,
    state: &LinkState,
    key: &str,
    shop_id: &str,
) -> Result<bool, LinkError> {
    let (secret, before, shops) = verify(db, state, key)?;
    let shop = shops
        .into_iter()
        .find(|shop| shop.id == shop_id)
        .ok_or(LinkError::NoShop)?;
    let record = serde_json::to_string(&Record {
        location_id: shop.id,
        seller: shop.seller,
        shop: shop.name,
    })
    .expect("文字だけの記録は JSON になる");
    {
        // 確かめている間にバックアップを戻すと、記録が替わる。同じ lock の中で読み直し、続けて書く（SPEC-LINK-D3）
        let conn = lock(db)?;
        if read_record(&conn)? != before {
            return Err(LinkError::NoShop);
        }
        // 鍵が先。書けなければ、記録は前のまま残る
        secret_store::save(&state.key_name, &secret).map_err(LinkError::KeyNotSaved)?;
        system_repo::upsert_setting(&conn, LINK_KEY, &record)?;
    }
    *state.problem() = None;
    Ok(clipboard::clear_if_same(&secret)
        .inspect_err(|error| tracing::warn!(%error, "コピーの中身を空にできません"))
        .is_err())
}

/// 今の接続を、通信せずに返す。まだつないでいなければ `None`
pub(crate) fn current(
    db: &Mutex<DbConnection>,
    state: &LinkState,
) -> Result<Option<LinkView>, LinkError> {
    let Some(record) = read_record(&*lock(db)?)? else {
        return Ok(None);
    };
    let problem = match read_key(state) {
        Ok(_) => *state.problem(),
        Err(LinkError::NeedsReconnect) => Some(LinkProblem::NeedsReconnect),
        Err(_) => Some(LinkProblem::Unreachable),
    };
    Ok(Some(LinkView {
        seller: record.seller,
        shop: record.shop,
        problem,
    }))
}

/// 今の接続を、Square に 1 回確かめてから返す。記録か鍵が無ければ通信しない。
/// `open` と `current` を続けて呼ばないのは、前だけが DB で失敗すると、確かめずに「問題なし」と返すため（45 §45.3）
pub(crate) fn recheck(
    db: &Mutex<DbConnection>,
    state: &LinkState,
) -> Result<Option<LinkView>, LinkError> {
    let Some(record) = read_record(&*lock(db)?)? else {
        return Ok(None);
    };
    let (_, problem) = check_shop(state, record.location_id);
    Ok(Some(LinkView {
        seller: record.seller,
        shop: record.shop,
        problem,
    }))
}

fn read_key(state: &LinkState) -> Result<Secret, LinkError> {
    secret_store::load(&state.key_name)
        .map_err(|error| {
            tracing::warn!(%error, "レジの鍵を読めません");
            LinkError::Unreachable
        })?
        .ok_or(LinkError::NeedsReconnect)
}

/// 仕事のひとまとまりごとに呼び、鍵と店舗を確かめてから通信の口を渡す
pub(crate) fn open(db: &Mutex<DbConnection>, state: &LinkState) -> Result<Link, LinkError> {
    let record = read_record(&*lock(db)?)?.ok_or(LinkError::NotConnected)?;
    check_shop(state, record.location_id).0
}

/// 記録の店舗を確かめ、その回の結果を `problem` にも置く
fn check_shop(
    state: &LinkState,
    location_id: String,
) -> (Result<Link, LinkError>, Option<LinkProblem>) {
    let opened = open_shop(state, location_id);
    let problem = match &opened {
        Ok(_) => None,
        Err(LinkError::NeedsReconnect) => Some(LinkProblem::NeedsReconnect),
        Err(_) => Some(LinkProblem::Unreachable),
    };
    *state.problem() = problem;
    (opened, problem)
}

fn open_shop(state: &LinkState, location_id: String) -> Result<Link, LinkError> {
    let client = Client::new(&state.host, &state.waits, &read_key(state)?)?;
    if !client
        .open_shops()?
        .iter()
        .any(|shop| shop.id == location_id)
    {
        return Err(LinkError::NeedsReconnect);
    }
    Ok(Link {
        client,
        location_id,
    })
}

/// 確かめ済みの店舗と話す口。仕事のひとまとまりが終わったら捨てる（45 §45.4）
pub(crate) struct Link {
    client: Client,
    location_id: String,
}

impl Link {
    /// 要求に入れる店舗
    pub(crate) fn location_id(&self) -> &str {
        &self.location_id
    }

    /// 2xx の本文を返す。`within` を渡すと、初めの回も送り直しも、`now` がその間だけ出す
    pub(crate) fn call(
        &self,
        request: &Request,
        within: Option<RangeInclusive<DateTime<Utc>>>,
        now: &dyn Fn() -> DateTime<Utc>,
    ) -> Result<serde_json::Value, CallError> {
        self.client.call(request, within, now)
    }

    /// この DB の店舗が、つないだ時と同じか。送る物を選ぶ時と結果を保存する時に、同じ lock の中で見る
    pub(crate) fn is_current(&self, conn: &DbConnection) -> Result<bool, DbError> {
        Ok(read_record(conn)?.is_some_and(|record| record.location_id == self.location_id))
    }
}

/// DB を持つ間だけの仕事。通信をしない。DB の店舗がつないだ時と違えば、何もせずに None（45 §45.4 の 3）
pub(crate) fn with_db<T>(
    db: &Mutex<DbConnection>,
    link: &Link,
    work: impl FnOnce(&mut DbConnection) -> Result<T, BizError>,
) -> Result<Option<T>, LinkError> {
    let mut conn = lock(db)?;
    // lock の内側で受ける。外で受けると Mutex が poison になり、DB を使う画面が全部止まる（71 の MNT-01-D16）
    catch_unwind(AssertUnwindSafe(|| {
        if !link.is_current(&conn)? {
            return Ok(None);
        }
        work(&mut conn).map(Some).map_err(db_error)
    }))
    .unwrap_or_else(|_| {
        let error = "レジの処理が途中で止まりました".to_string();
        Err(DbError::QueryFailed(error).into())
    })
}

fn db_error(error: BizError) -> LinkError {
    LinkError::Db(match error {
        BizError::DatabaseError(error) => error,
        error => DbError::QueryFailed(error.to_string()),
    })
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use crate::io::square_api::fake::{FakeSquare, QUICK};
    use std::sync::Arc;

    /// 店の PC 1 台分の DB と鍵の置き場。終わりに鍵を消す
    pub(crate) struct Pc {
        pub dir: tempfile::TempDir,
        pub db: Arc<Mutex<DbConnection>>,
        pub key_name: String,
    }

    impl Pc {
        pub(crate) fn new() -> Self {
            let (dir, conn) = crate::db::test_support::setup_test_db();
            Self {
                dir,
                db: Arc::new(Mutex::new(conn)),
                key_name: format!("InventorySystem/Test/{}", uuid::Uuid::new_v4()),
            }
        }

        /// 起動したばかりのアプリの状態
        pub(crate) fn start(&self, square: &FakeSquare) -> LinkState {
            LinkState {
                host: square.host.clone(),
                key_name: self.key_name.clone(),
                waits: QUICK,
                problem: Mutex::new(None),
            }
        }

        pub(crate) fn record(&self) -> Option<String> {
            system_repo::get_setting(&self.db.lock().unwrap(), LINK_KEY).unwrap()
        }

        pub(crate) fn key(&self) -> Option<String> {
            secret_store::load(&self.key_name)
                .unwrap()
                .map(|secret| secret.reveal().to_string())
        }
    }

    impl Drop for Pc {
        fn drop(&mut self) {
            secret_store::forget(&self.key_name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::Pc;
    use super::*;
    use crate::io::square_api::fake::{error, shops, status, FakeSquare, Reply};
    use serial_test::serial;
    use std::sync::{mpsc, Arc};

    const KEY: &str = "synthetic-key-first";
    const NEXT_KEY: &str = "synthetic-key-next";
    const L1: &str = r#"{"location_id":"L1","seller":"L1 の事業者","shop":"L1 の店"}"#;
    const L2: &str = r#"{"location_id":"L2","seller":"L2 の事業者","shop":"L2 の店"}"#;

    fn active(id: &str) -> Reply {
        shops(&[(id, "ACTIVE")])
    }

    /// 答える前に `before` をする
    fn after(before: impl FnOnce() + Send + 'static, reply: Reply) -> Reply {
        Box::new(move |stream| {
            before();
            reply(stream);
        })
    }

    fn set_record(db: &Mutex<DbConnection>, record: Option<&str>) {
        let conn = db.lock().unwrap();
        match record {
            Some(record) => system_repo::upsert_setting(&conn, LINK_KEY, record).unwrap(),
            None => {
                conn.execute("DELETE FROM app_settings WHERE key = ?1", [LINK_KEY])
                    .unwrap();
            }
        }
    }

    /// L1 につないだ PC
    fn connected() -> Pc {
        let pc = Pc::new();
        let square = FakeSquare::start(vec![active("L1")]);
        connect(&pc.db, &pc.start(&square), KEY, "L1").unwrap();
        assert_eq!(pc.record().as_deref(), Some(L1));
        pc
    }

    /// `open` が返す失敗
    fn open_error(pc: &Pc, state: &LinkState) -> LinkError {
        match open(&pc.db, state) {
            Ok(_) => panic!("開けた"),
            Err(error) => error,
        }
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_connects_then_opens_without_pasting_again() {
        // REQ-905 / 45 SPEC-LINK-D1: 1 回貼れば、起動し直しても同じ店舗へつながる。確かめるだけでは何も残らない
        let pc = Pc::new();
        let square = FakeSquare::start(vec![
            shops(&[("L1", "ACTIVE"), ("L0", "INACTIVE"), ("L2", "ACTIVE")]),
            shops(&[("L1", "ACTIVE"), ("L0", "INACTIVE"), ("L2", "ACTIVE")]),
            active("L1"),
            active("L1"),
        ]);
        let state = pc.start(&square);
        assert_eq!(current(&pc.db, &state).unwrap(), None);
        assert!(matches!(open_error(&pc, &state), LinkError::NotConnected));

        let found = check_key(&pc.db, &state, KEY).unwrap();
        assert!(!found.connected_before);
        let ids: Vec<_> = found.shops.iter().map(|shop| shop.id.as_str()).collect();
        assert_eq!(ids, ["L1", "L2"]);
        assert_eq!(
            (found.shops[0].seller.as_str(), found.shops[0].name.as_str()),
            ("L1 の事業者", "L1 の店")
        );
        assert_eq!((pc.record(), pc.key()), (None, None));

        assert!(!connect(&pc.db, &state, KEY, "L1").unwrap());
        assert_eq!(pc.record().as_deref(), Some(L1));
        assert_eq!(pc.key().as_deref(), Some(KEY));

        let state = pc.start(&square);
        let path = pc.dir.path().join("test.db");
        let db = Mutex::new(crate::db::init_database(path.to_str().unwrap()).unwrap());
        assert_eq!(
            current(&db, &state).unwrap(),
            Some(LinkView {
                seller: "L1 の事業者".to_string(),
                shop: "L1 の店".to_string(),
                problem: None,
            })
        );
        let link = open(&db, &state).unwrap();
        assert_eq!(link.location_id(), "L1");
        let request = Request {
            path: "/v2/locations",
            query: Vec::new(),
            body: None,
        };
        let past = DateTime::<Utc>::UNIX_EPOCH;
        assert_eq!(
            link.call(&request, Some(past..=past), &Utc::now),
            Err(CallError::NotSent)
        );
        // 時刻は、渡した時計で見る
        let body = link.call(&request, Some(past..=past), &|| past).unwrap();
        assert_eq!(body["locations"][0]["id"], "L1");
        let received = square.received();
        assert_eq!(received.len(), 4);
        assert!(received
            .iter()
            .all(|request| request.contains(&format!("authorization: Bearer {KEY}\r\n"))));
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_rejects_another_shop() {
        // REQ-905 / 45 SPEC-LINK-D3: 記録の店舗が営業中で見える鍵だけを受け付ける
        let unchanged = |pc: &Pc| {
            assert_eq!(pc.record().as_deref(), Some(L1));
            assert_eq!(pc.key().as_deref(), Some(KEY));
        };
        for seen in [
            vec![("L2", "ACTIVE")],
            vec![("L1", "INACTIVE")],
            vec![("L1", "INACTIVE"), ("L2", "ACTIVE")],
            vec![],
        ] {
            let pc = connected();
            let square = FakeSquare::start((0..4).map(|_| shops(&seen)).collect());
            let state = pc.start(&square);
            let refused = check_key(&pc.db, &state, NEXT_KEY).unwrap_err();
            assert!(matches!(refused, LinkError::AnotherShop), "{seen:?}");
            for shop_id in ["L1", "L2"] {
                let refused = connect(&pc.db, &state, NEXT_KEY, shop_id).unwrap_err();
                assert!(matches!(refused, LinkError::AnotherShop), "{seen:?}");
            }
            assert!(matches!(open_error(&pc, &state), LinkError::NeedsReconnect));
            unchanged(&pc);
        }

        // 両方が見える鍵でも、記録の店舗だけを返し、別の店舗へは替えられない
        let pc = connected();
        let both = [("L2", "ACTIVE"), ("L1", "ACTIVE")];
        let square = FakeSquare::start(vec![shops(&both), shops(&both), shops(&both)]);
        let state = pc.start(&square);
        let found = check_key(&pc.db, &state, NEXT_KEY).unwrap();
        assert!(found.connected_before);
        assert_eq!(found.shops.len(), 1);
        assert_eq!(found.shops[0].id, "L1");
        let refused = connect(&pc.db, &state, NEXT_KEY, "L2").unwrap_err();
        assert!(matches!(refused, LinkError::NoShop));
        unchanged(&pc);
        connect(&pc.db, &state, NEXT_KEY, "L1").unwrap();
        assert_eq!(pc.key().as_deref(), Some(NEXT_KEY));

        // 初めてつなぐとき: 営業中の店舗が無い、選んだ店舗が無い
        let pc = Pc::new();
        for (seen, shop_id) in [
            (vec![], "L1"),
            (vec![("L1", "INACTIVE")], "L1"),
            (vec![("L1", "ACTIVE")], "L9"),
        ] {
            let square = FakeSquare::start(vec![shops(&seen)]);
            let refused = connect(&pc.db, &pc.start(&square), KEY, shop_id).unwrap_err();
            assert!(matches!(refused, LinkError::NoShop), "{seen:?}");
        }
        let square = FakeSquare::start(vec![shops(&[("L1", "INACTIVE")])]);
        let refused = check_key(&pc.db, &pc.start(&square), KEY).unwrap_err();
        assert!(matches!(refused, LinkError::NoShop));
        assert_eq!((pc.record(), pc.key()), (None, None));
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_first_time_needs_a_shop_name() {
        // REQ-905 / 45 §45.3: 初めてなら、事業者と店舗の名がどちらも空の店舗を出さず、つながない
        let seen = |shops: &[(&str, &str, &str)]| {
            let locations: Vec<_> = shops
                .iter()
                .map(|(id, seller, name)| {
                    serde_json::json!({"id": id, "business_name": seller, "name": name, "status": "ACTIVE"})
                })
                .collect();
            serde_json::json!({ "locations": locations }).to_string()
        };
        let pc = Pc::new();
        for body in [
            r#"{"locations":[{"id":"L1","status":"ACTIVE"}]}"#.to_string(),
            seen(&[("L1", " ", "\u{3000}")]),
        ] {
            let square = FakeSquare::start(vec![status(200, &body), status(200, &body)]);
            let state = pc.start(&square);
            let checked = check_key(&pc.db, &state, KEY);
            assert!(matches!(checked, Err(LinkError::NoShop)), "{checked:?}");
            let joined = connect(&pc.db, &state, KEY, "L1");
            assert!(matches!(joined, Err(LinkError::NoShop)), "{joined:?}");
            assert_eq!((pc.record(), pc.key()), (None, None));
        }

        // 片方の名が在れば選べる
        let body = seen(&[("L1", "", ""), ("L2", "事業者", ""), ("L3", "", "店")]);
        let square = FakeSquare::start(vec![status(200, &body), status(200, &body)]);
        let state = pc.start(&square);
        let found = check_key(&pc.db, &state, KEY).unwrap();
        let ids: Vec<_> = found.shops.iter().map(|shop| shop.id.as_str()).collect();
        assert_eq!(ids, ["L2", "L3"]);
        connect(&pc.db, &state, KEY, "L3").unwrap();
        assert_eq!(pc.key().as_deref(), Some(KEY));

        // つなぎ直しは、記録の店舗だけを見るので、名が空でも通る
        let pc = connected();
        let body = seen(&[("L1", "", "")]);
        let square = FakeSquare::start(vec![status(200, &body), status(200, &body)]);
        let state = pc.start(&square);
        let found = check_key(&pc.db, &state, NEXT_KEY).unwrap();
        assert!(found.connected_before);
        assert_eq!(found.shops[0].id, "L1");
        connect(&pc.db, &state, NEXT_KEY, "L1").unwrap();
        assert_eq!(pc.key().as_deref(), Some(NEXT_KEY));
    }

    #[test]
    fn test_req905_link_refuses_before_and_after_calling() {
        // REQ-905 / 45 §45.5: 鍵の形と読めない記録は、通信の前に断る。断られた鍵と、つながらないことを分ける
        let pc = Pc::new();
        let square = FakeSquare::start(vec![
            error(401, "UNAUTHORIZED"),
            error(403, "FORBIDDEN"),
            error(503, "DOWN"),
        ]);
        let state = pc.start(&square);
        let refused = || check_key(&pc.db, &state, KEY).unwrap_err();
        assert!(matches!(refused(), LinkError::NeedsReconnect));
        assert!(matches!(refused(), LinkError::NeedsReconnect));
        assert!(matches!(refused(), LinkError::Unreachable));
        assert_eq!(square.received().len(), 3);
        for key in ["", "鍵", "a b"] {
            let refused = connect(&pc.db, &state, key, "L1").unwrap_err();
            assert!(matches!(refused, LinkError::KeyUnreadable));
        }

        for unreadable in ["", "{}", "null", "L1"] {
            set_record(&pc.db, Some(unreadable));
            let errors = [
                check_key(&pc.db, &state, KEY).unwrap_err(),
                connect(&pc.db, &state, KEY, "L1").unwrap_err(),
                current(&pc.db, &state).unwrap_err(),
                open_error(&pc, &state),
            ];
            for error in errors {
                assert!(matches!(error, LinkError::Db(_)), "{unreadable}: {error:?}");
            }
            assert_eq!(pc.record().as_deref(), Some(unreadable));
        }
        assert_eq!(pc.key(), None);
        assert_eq!(square.received().len(), 3);
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_connect_stops_when_record_changed() {
        // REQ-905 / 45 §45.3: 確かめている間に戻したバックアップの記録を、書き換えない
        for (before, during) in [(false, Some(L2)), (true, Some(L2)), (true, None)] {
            let pc = if before { connected() } else { Pc::new() };
            let key = pc.key();
            let db = Arc::clone(&pc.db);
            let restore = move || set_record(&db, during);
            let square = FakeSquare::start(vec![after(restore, active("L1"))]);
            let refused = connect(&pc.db, &pc.start(&square), NEXT_KEY, "L1").unwrap_err();
            assert!(matches!(refused, LinkError::NoShop));
            assert_eq!(pc.record().as_deref(), during);
            assert_eq!(pc.key(), key);
        }
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_restored_record_without_key() {
        // REQ-905 / 45 SPEC-LINK-D3: 別の PC にバックアップを戻すと、記録が在り鍵が無い。同じ店舗だけで続けられる
        let pc = Pc::new();
        set_record(&pc.db, Some(L1));
        let square = FakeSquare::start(vec![active("L2"), active("L1"), active("L1")]);
        let state = pc.start(&square);
        let problem = || current(&pc.db, &state).unwrap().unwrap().problem;
        assert_eq!(problem(), Some(LinkProblem::NeedsReconnect));
        assert!(matches!(open_error(&pc, &state), LinkError::NeedsReconnect));
        assert_eq!(square.received().len(), 0);

        let refused = connect(&pc.db, &state, KEY, "L2").unwrap_err();
        assert!(matches!(refused, LinkError::AnotherShop));
        connect(&pc.db, &state, KEY, "L1").unwrap();
        assert_eq!(problem(), None);
        assert_eq!(open(&pc.db, &state).unwrap().location_id(), "L1");
    }

    #[cfg(not(windows))]
    #[test]
    #[serial(clipboard)]
    fn test_req905_link_key_save_failure_keeps_record() {
        // REQ-905 / 45 §45.3: 鍵を書けなければ、記録も書かない
        for pc in [Pc::new(), connected()] {
            // 名が変わった店舗。記録を先に書くと、ここが替わる
            let renamed: Reply = status(
                200,
                r#"{"locations":[{"id":"L1","name":"新しい名","business_name":"新しい名","status":"ACTIVE"}]}"#,
            );
            let (record, key) = (pc.record(), pc.key());
            let square = FakeSquare::start(vec![renamed]);
            clipboard::put(NEXT_KEY);
            secret_store::fail_next(&pc.key_name);
            let failed = connect(&pc.db, &pc.start(&square), NEXT_KEY, "L1").unwrap_err();
            assert!(matches!(failed, LinkError::KeyNotSaved(_)));
            assert_eq!((pc.record(), pc.key()), (record, key));
            assert_eq!(clipboard::text(), NEXT_KEY);
        }
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_record_save_failure_can_be_retried() {
        // REQ-905 / 45 §45.3: 店舗を書けなければ、つながったと言わず、コピーの中身も消さない。もう一度貼れば続けられる
        for pc in [Pc::new(), connected()] {
            // 名が変わった店舗。書けたら、記録がここで替わる
            let renamed = || {
                status(
                    200,
                    r#"{"locations":[{"id":"L1","name":"新しい名","business_name":"新しい名","status":"ACTIVE"}]}"#,
                )
            };
            let before = pc.record();
            let square = FakeSquare::start(vec![renamed(), renamed()]);
            let state = pc.start(&square);
            let sql = |sql: &str| pc.db.lock().unwrap().execute_batch(sql).unwrap();
            sql("CREATE TRIGGER refuse_link BEFORE INSERT ON app_settings
                 WHEN NEW.key = 'register_link' BEGIN SELECT RAISE(ABORT, '合成の失敗'); END");
            clipboard::put(NEXT_KEY);
            let failed = connect(&pc.db, &state, NEXT_KEY, "L1");
            assert!(matches!(failed, Err(LinkError::Db(_))), "{failed:?}");
            assert_eq!(pc.record(), before);
            assert_eq!(clipboard::text(), NEXT_KEY);
            if before.is_none() {
                assert_eq!(current(&pc.db, &state).unwrap(), None);
            }

            sql("DROP TRIGGER refuse_link");
            assert!(!connect(&pc.db, &state, NEXT_KEY, "L1").unwrap());
            assert!(pc.record().unwrap().contains("新しい名"));
            assert_eq!(pc.key().as_deref(), Some(NEXT_KEY));
            assert_eq!(clipboard::text(), "");
        }
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_misshaped_shops_are_unreachable() {
        // REQ-905 / 45 SPEC-LINK-D6: 読めない成功の応答を「店が無い」と取り違え、鍵が悪いと案内しない
        let pc = connected();
        for body in [
            r#"{"locations":{}}"#,
            r#"{"locations":[{"name":"店"}]}"#,
            r#"{"locations":null}"#,
            r#""店""#,
        ] {
            let square = FakeSquare::start((0..3).map(|_| status(200, body)).collect());
            let state = pc.start(&square);
            let checked = check_key(&pc.db, &state, NEXT_KEY);
            assert!(
                matches!(checked, Err(LinkError::Unreachable)),
                "{body}: {checked:?}"
            );
            let joined = connect(&pc.db, &state, NEXT_KEY, "L1");
            assert!(
                matches!(joined, Err(LinkError::Unreachable)),
                "{body}: {joined:?}"
            );
            let opened = open_error(&pc, &state);
            assert!(
                matches!(opened, LinkError::Unreachable),
                "{body}: {opened:?}"
            );
            let problem = current(&pc.db, &state).unwrap().unwrap().problem;
            assert_eq!(problem, Some(LinkProblem::Unreachable), "{body}");
            assert_eq!(pc.record().as_deref(), Some(L1));
            assert_eq!(pc.key().as_deref(), Some(KEY));
        }

        // Square は、無い欄を省く。`{}` だけは 0 件
        let pc = Pc::new();
        let square = FakeSquare::start(vec![status(200, "{}")]);
        let none = check_key(&pc.db, &pc.start(&square), KEY).unwrap_err();
        assert!(matches!(none, LinkError::NoShop), "{none:?}");
    }

    /// 次の 1 回の読取りだけを断つ
    fn interrupt_next_read(db: &Mutex<DbConnection>) {
        use std::sync::atomic::{AtomicBool, Ordering};
        static CUT: AtomicBool = AtomicBool::new(false);
        unsafe extern "C" fn cut_once(_: *mut std::ffi::c_void) -> std::ffi::c_int {
            CUT.swap(false, Ordering::SeqCst).into()
        }
        CUT.store(true, Ordering::SeqCst);
        let conn = db.lock().unwrap();
        // SAFETY: `conn` は開いている。渡す関数は 'static で、引数の pointer を使わない
        unsafe {
            rusqlite::ffi::sqlite3_progress_handler(
                conn.handle(),
                1,
                Some(cut_once),
                std::ptr::null_mut(),
            );
        }
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_recheck_asks_square() {
        // REQ-905 / 45 §45.3: 起動の直後でも、覚えている状態でなく、Square に確かめた今の結果を返す
        let pc = connected();
        let square = FakeSquare::start(vec![
            active("L1"),
            error(401, "UNAUTHORIZED"),
            error(503, "DOWN"),
        ]);
        let state = pc.start(&square);
        for problem in [
            None,
            Some(LinkProblem::NeedsReconnect),
            Some(LinkProblem::Unreachable),
        ] {
            let seen = recheck(&pc.db, &state).unwrap();
            let expected = LinkView {
                seller: "L1 の事業者".to_string(),
                shop: "L1 の店".to_string(),
                problem,
            };
            assert_eq!(seen, Some(expected));
            // `open` と同じく、続く `current` も同じ答えになる
            assert_eq!(current(&pc.db, &state).unwrap(), seen);
        }
        assert_eq!(square.received().len(), 3);

        // 鍵が在り、問題が空のまま、記録の読取りだけが失敗した。確かめていないので「問題なし」と言わない
        let square = FakeSquare::start(vec![active("L1")]);
        let state = pc.start(&square);
        interrupt_next_read(&pc.db);
        let failed = recheck(&pc.db, &state);
        assert!(matches!(failed, Err(LinkError::Db(_))), "{failed:?}");
        assert_eq!(recheck(&pc.db, &state).unwrap().unwrap().problem, None);

        // 記録か鍵が無ければ、通信しない
        let pc = Pc::new();
        let square = FakeSquare::start(vec![active("L1")]);
        let state = pc.start(&square);
        assert_eq!(recheck(&pc.db, &state).unwrap(), None);
        set_record(&pc.db, Some(L1));
        let seen = recheck(&pc.db, &state).unwrap().unwrap();
        assert_eq!(seen.problem, Some(LinkProblem::NeedsReconnect));
        assert_eq!(square.received().len(), 0);
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_problem_follows_open() {
        // REQ-905 / 45 §45.3: `problem` を書くのは、`open`・`recheck` の確かめと `connect` だけ
        let pc = connected();
        let square = FakeSquare::start(vec![
            error(401, "UNAUTHORIZED"),
            error(503, "DOWN"),
            active("L1"),
            error(403, "FORBIDDEN"),
            error(401, "UNAUTHORIZED"),
            active("L1"),
        ]);
        let state = pc.start(&square);
        let problem = || current(&pc.db, &state).unwrap().unwrap().problem;
        assert_eq!(problem(), None);
        assert!(matches!(open_error(&pc, &state), LinkError::NeedsReconnect));
        assert_eq!(problem(), Some(LinkProblem::NeedsReconnect));
        assert!(matches!(open_error(&pc, &state), LinkError::Unreachable));
        assert_eq!(problem(), Some(LinkProblem::Unreachable));
        open(&pc.db, &state).unwrap();
        assert_eq!(problem(), None);
        assert!(matches!(open_error(&pc, &state), LinkError::NeedsReconnect));

        // 貼り直しを断られても変わらず、貼り直せたら空に戻る
        assert!(connect(&pc.db, &state, NEXT_KEY, "L1").is_err());
        assert_eq!(problem(), Some(LinkProblem::NeedsReconnect));
        connect(&pc.db, &state, NEXT_KEY, "L1").unwrap();
        assert_eq!(problem(), None);

        // 記録が無い・読めないときは変えない
        *state.problem() = Some(LinkProblem::Unreachable);
        for record in [None, Some("{}")] {
            set_record(&pc.db, record);
            assert!(open(&pc.db, &state).is_err());
        }
        set_record(&pc.db, Some(L1));
        assert_eq!(problem(), Some(LinkProblem::Unreachable));

        #[cfg(not(windows))]
        {
            // 鍵の置き場を読めない
            *state.problem() = None;
            secret_store::fail_next(&pc.key_name);
            assert_eq!(problem(), Some(LinkProblem::Unreachable));
            secret_store::fail_next(&pc.key_name);
            assert!(matches!(open_error(&pc, &state), LinkError::Unreachable));
            assert_eq!(problem(), Some(LinkProblem::Unreachable));
        }
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_is_current_after_db_swap() {
        // REQ-905 / 45 §45.4: 復元で別の店舗の DB に替わったら、前の `Link` の結果を保存しない
        let pc = connected();
        let square = FakeSquare::start(vec![active("L1")]);
        let link = open(&pc.db, &pc.start(&square)).unwrap();
        let is_current = |pc: &Pc| link.is_current(&pc.db.lock().unwrap());
        assert!(is_current(&pc).unwrap());
        let other = Pc::new();
        assert!(!is_current(&other).unwrap());
        set_record(&other.db, Some(L2));
        assert!(!is_current(&other).unwrap());
        set_record(&other.db, Some("{}"));
        assert!(is_current(&other).is_err());
        set_record(&other.db, Some(L1));
        assert!(is_current(&other).unwrap());
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_clears_only_the_pasted_key() {
        // REQ-905 / 45 SPEC-LINK-D7: つながった後だけ、貼った鍵と同じ中身だけを空にする
        for (copied, left) in [
            (KEY.to_string(), ""),
            (format!("  {KEY}\r\n"), ""),
            ("買い物のメモ".to_string(), "買い物のメモ"),
            (format!("{KEY}2"), "synthetic-key-first2"),
        ] {
            let pc = Pc::new();
            let square = FakeSquare::start(vec![active("L1")]);
            clipboard::put(&copied);
            let pasted = format!(" {KEY}\n");
            assert!(!connect(&pc.db, &pc.start(&square), &pasted, "L1").unwrap());
            assert_eq!(clipboard::text(), left);
        }

        // 断られたときと、確かめただけのときは残る
        let pc = Pc::new();
        let square =
            FakeSquare::start(vec![error(401, "UNAUTHORIZED"), active("L2"), active("L1")]);
        let state = pc.start(&square);
        clipboard::put(KEY);
        assert!(connect(&pc.db, &state, KEY, "L1").is_err());
        assert!(connect(&pc.db, &state, KEY, "L1").is_err());
        check_key(&pc.db, &state, KEY).unwrap();
        assert_eq!(clipboard::text(), KEY);

        #[cfg(not(windows))]
        {
            // 空にできなくても、つながったまま、残ったかもしれないことを返す
            let square = FakeSquare::start(vec![active("L1")]);
            clipboard::fail_next();
            assert!(connect(&pc.db, &pc.start(&square), KEY, "L1").unwrap());
            assert_eq!(pc.record().as_deref(), Some(L1));
            assert_eq!(pc.key().as_deref(), Some(KEY));
            assert_eq!(clipboard::text(), KEY);
        }
    }

    #[test]
    #[serial(clipboard)]
    fn test_req905_link_releases_db_while_calling() {
        // REQ-905 / ADR SPEC-SQ-D1: 通信の間、DB の Mutex を持たない
        let pc = Pc::new();
        let (tell, told) = mpsc::channel();
        let replies = (0..4)
            .map(|_| {
                let (db, tell) = (Arc::clone(&pc.db), tell.clone());
                after(
                    move || tell.send(db.try_lock().is_ok()).unwrap(),
                    active("L1"),
                )
            })
            .collect();
        let square = FakeSquare::start(replies);
        let state = pc.start(&square);
        check_key(&pc.db, &state, KEY).unwrap();
        connect(&pc.db, &state, KEY, "L1").unwrap();
        open(&pc.db, &state).unwrap();
        recheck(&pc.db, &state).unwrap();
        drop(tell);
        let free: Vec<bool> = told.try_iter().collect();
        assert_eq!(free, [true; 4]);
    }

    #[test]
    fn test_req905_square_host_by_build() {
        // REQ-905 / 45 SPEC-LINK-D2・D4: 宛先と鍵の名前は build だけで決まる。release でもこの試験を流す
        let place = |state: LinkState| (state.host, state.key_name);
        let production = (
            "https://connect.squareup.com".to_string(),
            "InventorySystem/Square/production".to_string(),
        );
        let sandbox = (
            "https://connect.squareupsandbox.com".to_string(),
            "InventorySystem/Square/sandbox".to_string(),
        );
        assert_eq!(place(LinkState::new(true)), production);
        assert_eq!(place(LinkState::new(false)), sandbox);
        let built = if cfg!(debug_assertions) {
            sandbox
        } else {
            production
        };
        assert_eq!(place(LinkState::default()), built);
    }
}
