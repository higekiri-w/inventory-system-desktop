//! Square との通信の部品（45 SPEC-LINK-D4〜D6）。DB を知らない
//!
//! 宛先・版・認証の header・送れる操作・送り直し・失敗の分け方を持つ。何を送るかは、使う側が決める。

use crate::io::secret_store::Secret;
use chrono::{DateTime, Utc};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use std::ops::RangeInclusive;
use std::time::Duration;

/// sandbox で試した版。全部の要求に付ける
const VERSION: &str = "2026-12-16";

const LOCATIONS: &str = "/v2/locations";

/// 送ってよい操作の全部。ここに無い組は送れない（SPEC-LINK-D5）
const ALLOWED: &[(&str, &str)] = &[
    ("GET", LOCATIONS),
    ("POST", "/v2/catalog/search"),
    ("POST", "/v2/catalog/batch-retrieve"),
    // 製品の build からは、まだ書けない。書けるようにするのは、守りをそろえる 2 本目（39 の SPEC-RSYNC-D6）
    #[cfg(test)]
    ("POST", "/v2/catalog/object"),
    // 会計は読むだけ（28）。支払いと返金は、POST なら作るので、GET だけを入れる
    ("POST", "/v2/orders/search"),
    ("POST", "/v2/orders/batch-retrieve"),
    ("GET", "/v2/payments"),
    ("GET", "/v2/refunds"),
];

/// 宛先は build で決まる（SPEC-LINK-D4）
pub(crate) fn host(release: bool) -> &'static str {
    if release {
        "https://connect.squareup.com"
    } else {
        "https://connect.squareupsandbox.com"
    }
}

/// 待ち時間
#[derive(Clone)]
pub(crate) struct Waits {
    /// つなぐまで
    pub connect: Duration,
    /// つなぎ始めてから、応答の本文を読み終えるまで
    pub whole: Duration,
    /// 送り直しの前にあける間
    pub retries: [Duration; 3],
    /// `retries` に足すずれの上限
    pub spread: Duration,
}

pub(crate) const WAITS: Waits = Waits {
    connect: Duration::from_secs(5),
    whole: Duration::from_secs(30),
    retries: [
        Duration::from_secs(1),
        Duration::from_secs(2),
        Duration::from_secs(4),
    ],
    spread: Duration::from_secs(1),
};

/// 送る操作 1 つ。`body` があれば POST、無ければ GET
pub(crate) struct Request {
    pub path: &'static str,
    pub query: Vec<(&'static str, String)>,
    pub body: Option<serde_json::Value>,
}

impl Request {
    fn method(&self) -> &'static str {
        if self.body.is_some() {
            "POST"
        } else {
            "GET"
        }
    }
}

/// 失敗の分け方（SPEC-LINK-D6）
#[derive(Debug, PartialEq)]
pub(crate) enum CallError {
    /// 401
    NeedsReconnect,
    /// 401・429 を除く 4xx
    Refused {
        status: u16,
        errors: Vec<RefusedReason>,
    },
    /// この `call` では届いていない
    NotSent,
    /// 届いたかは分からない
    Unanswered,
}

/// 断られた訳。`detail` は持たない
#[derive(Debug, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub(crate) struct RefusedReason {
    pub category: String,
    pub code: String,
    pub field: Option<String>,
}

/// 営業中の店舗
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shop {
    pub id: String,
    /// 事業者の名
    pub seller: String,
    pub name: String,
}

/// 1 回送った結果
enum Attempt {
    Done(serde_json::Value),
    /// 断られた。送り直しても変わらない
    Refused(CallError),
    /// 届いたかもしれないが、送り直しても読めない（3xx、読めない成功の応答）
    Unreadable,
    /// 送り直してよい
    Again {
        maybe_delivered: bool,
    },
}

/// 鍵 1 つで Square と話す口
pub(crate) struct Client {
    http: reqwest::blocking::Client,
    host: String,
    waits: Waits,
}

impl Client {
    pub(crate) fn new(host: &str, waits: &Waits, secret: &Secret) -> Result<Self, CallError> {
        let mut key = HeaderValue::from_str(&format!("Bearer {}", secret.reveal()))
            .expect("Secret は ASCII の見える字だけを持つ");
        key.set_sensitive(true);
        let headers = HeaderMap::from_iter([
            (AUTHORIZATION, key),
            (
                reqwest::header::HeaderName::from_static("square-version"),
                HeaderValue::from_static(VERSION),
            ),
        ]);
        let http = reqwest::blocking::Client::builder()
            .default_headers(headers)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(waits.connect)
            .build()
            .map_err(|_| {
                tracing::warn!("レジとの通信を始められません");
                CallError::NotSent
            })?;
        Ok(Self {
            http,
            host: host.to_string(),
            waits: waits.clone(),
        })
    }

    /// 2xx の本文を返す。429・5xx・つながらない・応答が来ないときだけ、3 回まで送り直す。
    /// `within` を渡すと、`now` がその間だけ出す
    pub(crate) fn call(
        &self,
        request: &Request,
        within: Option<RangeInclusive<DateTime<Utc>>>,
        now: &dyn Fn() -> DateTime<Utc>,
    ) -> Result<serde_json::Value, CallError> {
        assert_allowed(request);
        self.send(request, within, &self.waits.retries, now)
    }

    /// この鍵で見える、営業中の店舗。人が待っているか、次の回が自分で試し直すので、送り直さない
    pub(crate) fn open_shops(&self) -> Result<Vec<Shop>, CallError> {
        #[derive(serde::Deserialize)]
        struct Locations {
            // 1 つも無いとき、Square は欄ごと省く
            #[serde(default)]
            locations: Vec<Location>,
        }
        #[derive(serde::Deserialize)]
        struct Location {
            id: String,
            #[serde(default)]
            name: String,
            #[serde(default)]
            business_name: String,
            #[serde(default)]
            status: String,
        }

        let request = Request {
            path: LOCATIONS,
            query: Vec::new(),
            body: None,
        };
        assert_allowed(&request);
        let body = self.send(&request, None, &[], Utc::now)?;
        let found: Locations = serde_json::from_value(body).map_err(|_| CallError::Unanswered)?;
        Ok(found
            .locations
            .into_iter()
            .filter(|location| location.status == "ACTIVE")
            .map(|location| Shop {
                id: location.id,
                seller: location.business_name,
                name: location.name,
            })
            .collect())
    }

    /// 一覧の判定の後の処理。`now` は、眠った PC と戻った時計を試験で作るための引数
    fn send(
        &self,
        request: &Request,
        within: Option<RangeInclusive<DateTime<Utc>>>,
        retries: &[Duration],
        now: impl Fn() -> DateTime<Utc>,
    ) -> Result<serde_json::Value, CallError> {
        let mut maybe_delivered = false;
        let mut retries = retries.iter();
        loop {
            // 組み立ての間に PC が眠ることがあるので、組み立て終えてから時刻を見る。初めの回も送り直しも同じ
            let built = self.build(request);
            if within
                .as_ref()
                .is_some_and(|within| !within.contains(&now()))
            {
                break;
            }
            match self.attempt(request, built) {
                Attempt::Done(body) => return Ok(body),
                Attempt::Refused(error) if !maybe_delivered => return Err(error),
                Attempt::Refused(_) | Attempt::Unreadable => return Err(CallError::Unanswered),
                Attempt::Again {
                    maybe_delivered: maybe,
                } => maybe_delivered |= maybe,
            }
            let Some(wait) = retries.next() else { break };
            std::thread::sleep(*wait + self.waits.spread.mul_f64(rand::random()));
        }
        Err(if maybe_delivered {
            CallError::Unanswered
        } else {
            CallError::NotSent
        })
    }

    fn build(&self, request: &Request) -> reqwest::blocking::Request {
        let mut url = reqwest::Url::parse(&format!("{}{}", self.host, request.path))
            .expect("宛先と path は決まった文字");
        if !request.query.is_empty() {
            url.query_pairs_mut().extend_pairs(&request.query);
        }
        let builder = match &request.body {
            Some(body) => self.http.post(url).json(body),
            None => self.http.get(url),
        };
        let Ok(built) = builder.timeout(self.waits.whole).build() else {
            unreachable!("決まった宛先と JSON の値からは、いつも組み立てられる")
        };
        built
    }

    fn attempt(&self, request: &Request, built: reqwest::blocking::Request) -> Attempt {
        #[derive(Default, serde::Deserialize)]
        struct Errors {
            #[serde(default)]
            errors: Vec<RefusedReason>,
        }

        let (method, path) = (request.method(), request.path);
        // reqwest の失敗の文には query が入るので、ログに書かない（SPEC-LINK-D6）
        let response = match self.http.execute(built) {
            Ok(response) => response,
            Err(error) => {
                let maybe_delivered = !error.is_connect();
                if maybe_delivered {
                    tracing::warn!(method, path, "レジの応答が来ません");
                } else {
                    tracing::warn!(method, path, "レジにつながりません");
                }
                return Attempt::Again { maybe_delivered };
            }
        };
        let status = response.status().as_u16();
        let body = response.bytes();
        if (200..300).contains(&status) {
            let Ok(body) = body else {
                tracing::warn!(method, path, status, "レジの応答が途中で止まりました");
                return Attempt::Again {
                    maybe_delivered: true,
                };
            };
            return serde_json::from_slice(&body).map_or_else(
                |_| {
                    tracing::warn!(method, path, status, "レジの応答を読めません");
                    Attempt::Unreadable
                },
                Attempt::Done,
            );
        }
        let errors = body
            .ok()
            .and_then(|body| serde_json::from_slice::<Errors>(&body).ok())
            .unwrap_or_default()
            .errors;
        let codes: Vec<&str> = errors.iter().map(|error| error.code.as_str()).collect();
        tracing::warn!(
            method,
            path,
            status,
            ?codes,
            "レジの応答が成功ではありません"
        );
        match status {
            401 => Attempt::Refused(CallError::NeedsReconnect),
            429 => Attempt::Again {
                maybe_delivered: false,
            },
            400..=499 => Attempt::Refused(CallError::Refused { status, errors }),
            500..=599 => Attempt::Again {
                maybe_delivered: true,
            },
            _ => Attempt::Unreadable,
        }
    }
}

/// 一覧に無い組は書き間違いなので、送る前に止める
fn assert_allowed(request: &Request) {
    let operation = (request.method(), request.path);
    assert!(
        ALLOWED.contains(&operation),
        "送ると決めていない操作: {operation:?}"
    );
}

/// PC の中の偽の Square。決めた応答を順に返すか、届いた要求を見て答え、届いた要求を残す
#[cfg(test)]
pub(crate) mod fake {
    use super::Waits;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    pub(crate) type Reply = Box<dyn FnOnce(&mut TcpStream) + Send>;

    /// 応答を失わない試験の待ち時間
    pub(crate) const QUICK: Waits = Waits {
        connect: Duration::from_secs(5),
        whole: Duration::from_secs(20),
        retries: [Duration::from_millis(1); 3],
        spread: Duration::from_millis(1),
    };

    pub(crate) struct FakeSquare {
        pub host: String,
        received: Arc<Mutex<Vec<String>>>,
        /// `answering` の thread を終わらせる合図と、起こす宛先
        stop: Option<(Arc<AtomicBool>, SocketAddr)>,
    }

    impl Drop for FakeSquare {
        fn drop(&mut self) {
            if let Some((stop, address)) = &self.stop {
                stop.store(true, Ordering::SeqCst);
                let _ = TcpStream::connect(address);
            }
        }
    }

    impl FakeSquare {
        /// 届いた要求の頭と中身を見て、捨てられるまで答える
        pub(crate) fn answering(mut answer: impl FnMut(&str) -> Reply + Send + 'static) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let stop = Arc::new(AtomicBool::new(false));
            let stopped = Arc::clone(&stop);
            std::thread::spawn(move || loop {
                let (mut stream, _) = listener.accept().unwrap();
                if stopped.load(Ordering::SeqCst) {
                    return;
                }
                let reply = answer(&read_request(&stream));
                reply(&mut stream);
            });
            Self {
                host: format!("http://{address}"),
                received: Arc::default(),
                stop: Some((stop, address)),
            }
        }

        /// 決めた応答を順に返す。尽きたら閉じるので、その後はつながらない
        pub(crate) fn start(replies: Vec<Reply>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let host = format!("http://{}", listener.local_addr().unwrap());
            let received = Arc::new(Mutex::new(Vec::new()));
            let stop = None;
            if replies.is_empty() {
                // 返す前に閉じる。thread に任せると、閉じる前につながることがある
                drop(listener);
                return Self {
                    host,
                    received,
                    stop,
                };
            }
            let log = Arc::clone(&received);
            std::thread::spawn(move || {
                for reply in replies {
                    let (mut stream, _) = listener.accept().unwrap();
                    let request = read_request(&stream);
                    log.lock().unwrap().push(request);
                    reply(&mut stream);
                }
            });
            Self {
                host,
                received,
                stop,
            }
        }

        /// 届いた要求の頭と中身
        pub(crate) fn received(&self) -> Vec<String> {
            self.received.lock().unwrap().clone()
        }
    }

    fn read_request(stream: &TcpStream) -> String {
        let mut reader = BufReader::new(stream);
        let mut request = String::new();
        while !request.ends_with("\r\n\r\n") {
            assert_ne!(reader.read_line(&mut request).unwrap(), 0, "{request}");
        }
        let length = request
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .map_or(0, |length| length.parse().unwrap());
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        request + std::str::from_utf8(&body).unwrap()
    }

    fn write(stream: &mut TcpStream, text: &str) {
        // 相手が先に切った回の失敗は、試験の側で見える
        let _ = stream.write_all(text.as_bytes());
    }

    pub(crate) fn status(status: u16, body: impl Into<String>) -> Reply {
        let body = body.into();
        Box::new(move |stream| {
            write(
                stream,
                &format!(
                    "HTTP/1.1 {status} X\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
                    body.len()
                ),
            );
        })
    }

    pub(crate) fn error(code: u16, name: &str) -> Reply {
        status(
            code,
            format!(
                r#"{{"errors":[{{"category":"SYNTHETIC","code":"{name}","detail":"合成の説明"}}]}}"#
            ),
        )
    }

    /// 店舗の一覧。(番号, 状態)。事業者と店の名は番号から作る
    pub(crate) fn shops(shops: &[(&str, &str)]) -> Reply {
        let locations: Vec<_> = shops
            .iter()
            .map(|(id, status)| {
                serde_json::json!({
                    "id": id,
                    "name": format!("{id} の店"),
                    "business_name": format!("{id} の事業者"),
                    "status": status,
                })
            })
            .collect();
        self::status(
            200,
            serde_json::json!({ "locations": locations }).to_string(),
        )
    }

    /// 受け取ってから、答えずに切る
    pub(crate) fn cut() -> Reply {
        Box::new(|_| {})
    }

    fn start_of_body(stream: &mut TcpStream) {
        write(stream, "HTTP/1.1 200 X\r\ncontent-length: 100\r\n\r\n{");
    }

    /// 頭と本文の初めだけを `after` の後に返し、相手が切るまで止まる
    pub(crate) fn stall(after: Duration) -> Reply {
        Box::new(move |stream| {
            std::thread::sleep(after);
            start_of_body(stream);
            let _ = stream.read(&mut [0]);
        })
    }

    /// 頭と本文の初めだけを返して切る
    pub(crate) fn cut_in_body() -> Reply {
        Box::new(start_of_body)
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{cut, cut_in_body, error, shops, stall, status, FakeSquare, Reply, QUICK};
    use super::*;
    use crate::io::secret_store;
    use chrono::TimeDelta;
    use std::cell::Cell;
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::time::Instant;

    const KEY: &str = "synthetic-key-square-api";

    fn client(host: &str, waits: &Waits) -> Client {
        Client::new(host, waits, &secret_store::parse(KEY).unwrap()).unwrap()
    }

    fn get(path: &'static str) -> Request {
        Request {
            path,
            query: Vec::new(),
            body: None,
        }
    }

    /// 一覧に無い合成の更新。一覧の判定の後の処理に渡す
    fn update() -> Request {
        Request {
            path: "/v2/synthetic",
            query: vec![("cursor", "合成 &1".to_string())],
            body: Some(serde_json::json!({ "idempotency_key": "synthetic-1", "value": 120 })),
        }
    }

    fn send(square: &FakeSquare) -> Result<serde_json::Value, CallError> {
        client(&square.host, &QUICK).send(&update(), None, &QUICK.retries, Utc::now)
    }

    #[test]
    fn test_req905_square_operations_are_listed() {
        // REQ-905 / 45 SPEC-LINK-D5: 送れる操作は、この一覧の組だけ。path が在っても、組が違えば送らない
        // 品を消す操作と、まとめて送る操作は無い（39）。1 点を書く操作は、まだ試験の build だけに在る
        let listed = [
            ("GET", "/v2/locations"),
            ("POST", "/v2/catalog/search"),
            ("POST", "/v2/catalog/batch-retrieve"),
            ("POST", "/v2/catalog/object"),
            ("POST", "/v2/orders/search"),
            ("POST", "/v2/orders/batch-retrieve"),
            ("GET", "/v2/payments"),
            ("GET", "/v2/refunds"),
        ];
        assert_eq!(ALLOWED, listed);
        let square = FakeSquare::start(vec![shops(&[])]);
        let client = client(&square.host, &QUICK);
        let post = |path| Request {
            body: Some(serde_json::json!({})),
            ..get(path)
        };
        for request in [
            post("/v2/locations"),
            // 支払いを作る、返金する
            post("/v2/payments"),
            post("/v2/refunds"),
            get("/v2/catalog/object"),
            update(),
        ] {
            let sent = catch_unwind(AssertUnwindSafe(|| client.call(&request, None, &Utc::now)));
            assert!(sent.is_err(), "{} {}", request.method(), request.path);
        }
        assert_eq!(square.received(), Vec::<String>::new());
        client.call(&get("/v2/locations"), None, &Utc::now).unwrap();
        assert!(square.received()[0].starts_with("GET /v2/locations HTTP/1.1\r\n"));
    }

    #[test]
    fn test_req905_square_retries_then_stops() {
        // REQ-905 / 45 SPEC-LINK-D5: 429・5xx・切断のときだけ、同じ中身を 3 回まで送り直す
        let square = FakeSquare::start(vec![
            error(429, "RATE_LIMITED"),
            error(503, "SERVICE_UNAVAILABLE"),
            cut(),
            status(200, r#"{"ok":1}"#),
        ]);
        assert_eq!(send(&square), Ok(serde_json::json!({ "ok": 1 })));
        let received = square.received();
        assert_eq!(received.len(), 4);
        assert!(received.iter().all(|request| *request == received[0]));
        let request = &received[0];
        assert!(
            request.starts_with("POST /v2/synthetic?cursor=%E5%90%88%E6%88%90+%261 HTTP/1.1\r\n"),
            "{request}"
        );
        for header in [
            format!("\r\nauthorization: Bearer {KEY}\r\n"),
            "\r\nsquare-version: 2026-12-16\r\n".to_string(),
            "\r\ncontent-type: application/json\r\n".to_string(),
        ] {
            assert!(request.contains(&header), "{header:?} が無い: {request}");
        }
        assert!(request.ends_with(r#"{"idempotency_key":"synthetic-1","value":120}"#));

        // 5 回目は送らない
        let square = FakeSquare::start((0..5).map(|_| error(503, "DOWN")).collect());
        assert_eq!(send(&square), Err(CallError::Unanswered));
        assert_eq!(square.received().len(), 4);

        // つながらないときも、初めの 1 回と 3 回で終える
        let tries = Cell::new(0);
        let closed = FakeSquare::start(Vec::new());
        let result = client(&closed.host, &QUICK).send(
            &update(),
            Some(Utc::now()..=Utc::now() + TimeDelta::days(1)),
            &QUICK.retries,
            || {
                tries.set(tries.get() + 1);
                Utc::now()
            },
        );
        assert_eq!((result, tries.get()), (Err(CallError::NotSent), 4));

        // 断られたら送り直さない。店舗の一覧は、混んでいても 1 回だけ
        let square = FakeSquare::start(vec![error(400, "BAD_REQUEST"), status(200, "{}")]);
        assert!(send(&square).is_err());
        assert_eq!(square.received().len(), 1);
        let square = FakeSquare::start(vec![error(429, "RATE_LIMITED"), shops(&[])]);
        let read = client(&square.host, &QUICK).open_shops();
        assert_eq!(read, Err(CallError::NotSent));
        assert_eq!(square.received().len(), 1);
    }

    #[test]
    fn test_req905_square_waits_are_as_designed() {
        // REQ-905 / 45 SPEC-LINK-D5: 製品の待ち時間
        let seconds = |wait: Duration| wait.as_secs();
        assert_eq!(seconds(WAITS.connect), 5);
        assert_eq!(seconds(WAITS.whole), 30);
        assert_eq!(WAITS.retries.map(seconds), [1, 2, 4]);
        assert_eq!(seconds(WAITS.spread), 1);
    }

    #[test]
    fn test_req905_square_errors_split_four_ways() {
        // REQ-905 / 45 SPEC-LINK-D6: 届いたかもしれない回が 1 回でもあれば、成功のほかは Unanswered
        let many = |code: u16| (0..4).map(|_| error(code, "MANY")).collect::<Vec<Reply>>();
        let refused = |status: u16, code: &str| {
            Err(CallError::Refused {
                status,
                errors: vec![RefusedReason {
                    category: "SYNTHETIC".to_string(),
                    code: code.to_string(),
                    field: None,
                }],
            })
        };
        let cases: Vec<(&str, Vec<Reply>, Result<serde_json::Value, CallError>)> = vec![
            (
                "401",
                vec![error(401, "UNAUTHORIZED")],
                Err(CallError::NeedsReconnect),
            ),
            ("400", vec![error(400, "BAD")], refused(400, "BAD")),
            (
                "403",
                vec![error(403, "FORBIDDEN")],
                refused(403, "FORBIDDEN"),
            ),
            (
                "404",
                vec![error(404, "NOT_FOUND")],
                refused(404, "NOT_FOUND"),
            ),
            (
                "429 の後の 400",
                vec![error(429, "MANY"), error(400, "BAD")],
                refused(400, "BAD"),
            ),
            (
                "本文の読めない 400",
                vec![status(400, "<html>")],
                Err(CallError::Refused {
                    status: 400,
                    errors: Vec::new(),
                }),
            ),
            ("429 だけ", many(429), Err(CallError::NotSent)),
            ("つながらない", Vec::new(), Err(CallError::NotSent)),
            ("5xx だけ", many(500), Err(CallError::Unanswered)),
            (
                "切断の後の 429",
                vec![
                    cut(),
                    error(429, "MANY"),
                    error(429, "MANY"),
                    error(429, "MANY"),
                ],
                Err(CallError::Unanswered),
            ),
            (
                "切断の後の 401",
                vec![cut(), error(401, "UNAUTHORIZED")],
                Err(CallError::Unanswered),
            ),
            (
                "切断の後の 400",
                vec![cut(), error(400, "BAD")],
                Err(CallError::Unanswered),
            ),
            (
                "切断の後につながらない",
                vec![cut()],
                Err(CallError::Unanswered),
            ),
            (
                "503 の後の 400",
                vec![error(503, "DOWN"), error(400, "BAD")],
                Err(CallError::Unanswered),
            ),
            ("3xx", vec![status(302, "")], Err(CallError::Unanswered)),
            (
                "読めない 200",
                vec![status(200, "<html>")],
                Err(CallError::Unanswered),
            ),
            (
                "切断の後の 200",
                vec![cut(), status(200, "{}")],
                Ok(serde_json::json!({})),
            ),
        ];
        for (name, replies, expected) in cases {
            let count = replies.len();
            let square = FakeSquare::start(replies);
            assert_eq!(send(&square), expected, "{name}");
            assert_eq!(square.received().len(), count, "{name}");
        }
    }

    #[test]
    fn test_req905_square_errors_keep_the_field() {
        // REQ-905 / 45 SPEC-LINK-D6: 断られた訳の `field` を渡し、`detail` は持たない
        let square = FakeSquare::start(vec![status(
            400,
            r#"{"errors":[{"category":"INVALID_REQUEST_ERROR","code":"VERSION_MISMATCH","detail":"合成の説明","field":"version"}]}"#,
        )]);
        let error = send(&square).unwrap_err();
        assert!(matches!(
            &error,
            CallError::Refused { errors, .. }
                if errors[0].code == "VERSION_MISMATCH" && errors[0].field.as_deref() == Some("version")
        ));
        assert!(!format!("{error:?}").contains("合成の説明"));
    }

    #[test]
    fn test_req905_square_whole_limit_covers_the_body() {
        // REQ-905 / 45 SPEC-LINK-D5・D6: 期限は、応答を待つ間と本文を読む間を合わせた 1 回の全体に掛かる
        let waits = Waits {
            whole: Duration::from_millis(1200),
            ..QUICK
        };
        let square = FakeSquare::start(vec![stall(Duration::from_millis(900))]);
        let started = Instant::now();
        let result = client(&square.host, &waits).send(&update(), None, &[], Utc::now);
        assert_eq!(result, Err(CallError::Unanswered));
        let took = started.elapsed();
        assert!(
            (Duration::from_millis(1100)..Duration::from_millis(1900)).contains(&took),
            "{took:?}"
        );
    }

    #[cfg(target_os = "linux")] // 待ちの列が埋まったときの動きは OS で違う
    #[test]
    fn test_req905_square_connect_limit_is_not_sent() {
        // REQ-905 / 45 SPEC-LINK-D5・D6: つなぐ期限で切れたら、まだ送っていない。全体の期限まで待たない
        use std::net::{TcpListener, TcpStream};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        // 誰も受けない接続で列を埋めると、次からは、つなぐ途中で止まる
        let mut waiting = Vec::new();
        while let Ok(stream) = TcpStream::connect_timeout(&address, Duration::from_millis(200)) {
            waiting.push(stream);
        }
        let waits = Waits {
            connect: Duration::from_millis(300),
            whole: Duration::from_millis(1500),
            ..QUICK
        };
        let host = format!("http://{address}");
        let result = client(&host, &waits).send(&update(), None, &[], Utc::now);
        assert_eq!(result, Err(CallError::NotSent));
    }

    #[test]
    fn test_req905_square_waits_before_each_retry() {
        // REQ-905 / 45 SPEC-LINK-D5: 送り直しの前に、決めた間をあける
        let retries = [Duration::from_millis(100); 3];
        let square = FakeSquare::start((0..4).map(|_| error(503, "DOWN")).collect());
        let started = Instant::now();
        let result = client(&square.host, &QUICK).send(&update(), None, &retries, Utc::now);
        assert_eq!(result, Err(CallError::Unanswered));
        assert_eq!(square.received().len(), 4);
        let took = started.elapsed();
        assert!(took >= Duration::from_millis(300), "{took:?}");
    }

    #[test]
    fn test_req905_square_retries_a_cut_body() {
        // REQ-905 / 45 SPEC-LINK-D5・D6: 途中で切れた 2xx は、届いたかもしれない回として送り直す
        let square = FakeSquare::start(vec![cut_in_body(), status(200, "{}")]);
        assert_eq!(send(&square), Ok(serde_json::json!({})));
        assert_eq!(square.received().len(), 2);
        let square = FakeSquare::start(vec![cut_in_body(), error(400, "BAD")]);
        assert_eq!(send(&square), Err(CallError::Unanswered));
        assert_eq!(square.received().len(), 2);
    }

    #[test]
    fn test_req905_square_window_is_checked_after_building() {
        // REQ-905 / 45 SPEC-LINK-D5: 要求を組み立てる間に範囲を過ぎたら出さない（途中で PC が眠った形）
        let square = FakeSquare::start(vec![status(200, "{}")]);
        let client = client(&square.host, &QUICK);
        // 組み立てに 5 ミリ秒より長くかかる中身
        let request = Request {
            body: Some(serde_json::json!(vec![120; 2_000_000])),
            ..update()
        };
        let now = Utc::now();
        let within = now..=now + TimeDelta::milliseconds(5);
        let result = client.send(&request, Some(within), &[], Utc::now);
        assert_eq!(result, Err(CallError::NotSent));
        assert_eq!(square.received().len(), 0);
    }

    #[test]
    fn test_req905_square_does_not_follow_redirect() {
        // REQ-905 / 45 SPEC-LINK-D4: 別の宛先へ移す応答に従わない。鍵を渡さない
        let other = FakeSquare::start(vec![status(200, "{}")]);
        for code in [301, 302, 307, 308] {
            let to = format!("{}/v2/locations", other.host);
            let moved: Reply = Box::new(move |stream| {
                use std::io::Write;
                write!(
                    stream,
                    "HTTP/1.1 {code} X\r\nlocation: {to}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                )
                .unwrap();
            });
            let square = FakeSquare::start(vec![moved]);
            let read = client(&square.host, &QUICK).open_shops();
            assert_eq!(read, Err(CallError::Unanswered), "{code}");
        }
        assert_eq!(other.received(), Vec::<String>::new());
    }

    #[test]
    fn test_req905_square_stops_outside_window() {
        // REQ-905 / 45 §45.4: 初めの回も送り直しも、出す直前に見る。範囲は両端を含む
        let start = "2026-12-26T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let end = start + TimeDelta::minutes(7);
        let second = TimeDelta::seconds(1);
        let sends = |clock: &[DateTime<Utc>], replies: Vec<Reply>| {
            let square = FakeSquare::start(replies);
            let mut clock = clock.iter();
            let clock = std::cell::RefCell::new(&mut clock);
            let result = client(&square.host, &QUICK).send(
                &update(),
                Some(start..=end),
                &QUICK.retries,
                || {
                    *clock
                        .borrow_mut()
                        .next()
                        .expect("範囲の外の後に、もう一度見た")
                },
            );
            (result, square.received().len())
        };
        let done = || status(200, "{}");
        let ok = Ok(serde_json::json!({}));
        // 初めの回の前に過ぎている、まだ始まっていない
        assert_eq!(
            sends(&[end + second], vec![done()]),
            (Err(CallError::NotSent), 0)
        );
        assert_eq!(
            sends(&[start - second], vec![done()]),
            (Err(CallError::NotSent), 0)
        );
        // 両端は出す
        assert_eq!(sends(&[start], vec![done()]), (ok, 1));
        let ok = Ok(serde_json::json!({}));
        assert_eq!(sends(&[end], vec![done()]), (ok, 1));
        // 送り直しの間に過ぎる、時計が範囲より前に戻る。届いたかもしれない回が在るかで分かれる
        for outside in [end + second, start - second] {
            assert_eq!(
                sends(&[start, outside], vec![error(429, "MANY"), done()]),
                (Err(CallError::NotSent), 1)
            );
            assert_eq!(
                sends(&[start, outside], vec![cut(), done()]),
                (Err(CallError::Unanswered), 1)
            );
        }
    }

    #[test]
    fn test_req905_square_log_has_only_method_path_status_code() {
        // REQ-905 / 45 SPEC-LINK-D6: 診断ログに query・本文・`detail`・鍵を書かない
        for (reply, expected) in [
            (
                error(400, "BAD_REQUEST"),
                "status=400 codes=[\"BAD_REQUEST\"]",
            ),
            (cut(), "レジの応答が来ません"),
            (status(200, "合成の本文"), "レジの応答を読めません"),
        ] {
            let square = FakeSquare::start(vec![reply]);
            let (_, log) = crate::test_tracing::capture(|| {
                client(&square.host, &QUICK).send(&update(), None, &[], Utc::now)
            });
            let ours: Vec<&str> = log
                .lines()
                .filter(|line| line.contains("square_api"))
                .collect();
            assert_eq!(ours.len(), 1, "{log}");
            for part in [expected, "method=\"POST\"", "path=\"/v2/synthetic\""] {
                assert!(ours[0].contains(part), "{part} が無い: {log}");
            }
            for part in [KEY, "cursor", "合成の説明", "合成の本文", "synthetic-1"] {
                assert!(!log.contains(part), "{part} が在る: {log}");
            }
        }
    }
}
