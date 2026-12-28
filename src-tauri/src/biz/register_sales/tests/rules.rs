//! 決まり（SPEC-REG-D1〜D7）ごとの試験

use super::*;
use crate::biz::unit_amount::StockUnitKind;

fn refused_quietly<T>(result: Result<T, BizError>, what: &str) {
    match result.map(|_| ()) {
        Err(BizError::ValidationFailed(message)) => {
            for secret in ["赤", "青", "無い品", "ひみつ", "RED"] {
                assert!(!message.contains(secret), "{what}: {message}");
            }
        }
        other => panic!("{what}: {other:?}"),
    }
}

/// 赤を売った会計 A の、額・版・更新の時
fn red(yen: i64) -> RegisterDocument {
    sale("A", D, vec![out("a", "RED", yen)])
}

/// 1 つの会計の、記録した額と結論
fn one_red(yen: i64) -> String {
    format!("計{yen} / 不明+{yen} / 赤 {yen}円 1個 / 部1 {yen}円 1個")
}

// ---- SPEC-REG-D1

#[test]
fn test_register_sales_req401_x17() {
    // REQ-401 / SPEC-REG-D1: 古い内容と、完了から未完了への逆戻りを断る。どの順で届いても同じ
    let mut shop = Shop::new();
    let canceled_later = "計0 / 不明-500 / 現金+500 / 赤 500円 1個 / 部1 500円 1個 / 差-500";
    let cases = [
        (
            "古い未完了",
            vec![red(120), red(120).open().updated(D, 11)],
            one_red(120),
        ),
        (
            "完了より新しい未完了",
            vec![red(100), red(100).open().updated(D, 14)],
            one_red(100),
        ),
        (
            "同じ時刻の未完了",
            vec![red(100), red(100).open()],
            one_red(100),
        ),
        (
            "版が先、同じなら更新日時。版の無い内容は一番古い",
            vec![
                red(100).version(1).updated(D, 14),
                red(200).version(2),
                red(300).updated(D, 15),
            ],
            one_red(200),
        ),
        (
            "同じ版なら更新日時",
            vec![red(100).version(1), red(200).version(1).updated(D, 13)],
            one_red(200),
        ),
        (
            "ミリ秒より細かい更新日時",
            vec![
                RegisterDocument {
                    updated_at: "2026-12-22T03:00:00.123001Z".to_string(),
                    ..red(100)
                },
                RegisterDocument {
                    updated_at: "2026-12-22T03:00:00.123999Z".to_string(),
                    ..red(200)
                },
            ],
            one_red(200),
        ),
        (
            "時差の書き方が違う更新日時（日本時間の 12 時 30 分と 13 時）",
            vec![
                RegisterDocument {
                    updated_at: "2026-12-22T12:30:00+09:00".to_string(),
                    ..red(100)
                },
                RegisterDocument {
                    updated_at: "2026-12-22T04:00:00Z".to_string(),
                    ..red(200)
                },
                pay("P", "A", 200, D).method(None),
            ],
            one_red(200),
        ),
        (
            "完了の後の取消。受取と返金はそれぞれ残る",
            vec![
                red(500),
                red(500).canceled().updated(D, 14),
                pay("P", "A", 500, D),
                refund("R", "A", 500, "2026-12-23"),
            ],
            canceled_later.to_string(),
        ),
        (
            "未完了より古い完了",
            vec![
                red(100).version(1),
                red(100).open().version(3).updated(D, 14),
                red(110).version(2).updated(D, 13),
            ],
            one_red(110),
        ),
    ];
    for (name, docs, totals) in &cases {
        println!("{name}");
        in_every_order(
            &mut shop,
            &|_| {},
            docs,
            &|shop| vec![shop.totals("all"), shop.effects()],
            &[totals, "A 赤-1 12-22 [a]"],
        );
    }

    // 新旧が同じ 2 つは、後から読んだほうで置き換える
    let (first, second) = (red(120).version(7), red(90).version(7));
    shop.clear();
    for (doc, yen) in [(&first, 120), (&second, 90), (&first, 120)] {
        shop.read(paid(vec![doc.clone()]));
        assert_eq!(
            shop.state(),
            [one_red(yen).as_str(), "A 赤-1 12-22 [a]", ""]
        );
    }
}

#[test]
fn test_register_sales_req401_read_is_all_or_nothing() {
    // REQ-401 / SPEC-REG-D1: 読取りの途中で失敗したら、その回の記録も印も残らない。前の回は残る
    let mut shop = Shop::new();
    let end = |mark: &str, unreadable, read_at: &str| ReadEnd {
        mark: mark.to_string(),
        unreadable,
        read_at: read_at.to_string(),
    };
    let unreadable = [(Some("2026-12-01"), "2026-12-03"), (None, "2026-11-30")];
    let unreadable = unreadable.map(|(from, to)| DaySpan {
        from: from.map(date),
        to: date(to),
    });
    let first = end("H1", unreadable.to_vec(), "2026-12-22T12:00:00+09:00");
    assert_eq!(last_read(&shop.conn).unwrap(), None);
    receive(&mut shop.conn, paid(vec![red(100)]), &first, &shop.links).unwrap();
    assert_eq!(last_read(&shop.conn).unwrap().as_ref(), Some(&first));

    // 保存する形（register-tables の「6 つの表に分ける理由」の下）
    let saved = system_repo::get_setting(&shop.conn, repo::LAST_READ_KEY).unwrap();
    let form =
        r#"["H1",[["2026-12-01","2026-12-03"],[null,"2026-11-30"]],"2026-12-22T12:00:00+09:00"]"#;
    assert_eq!(saved.as_deref(), Some(form));

    // 12/31 にオフラインで売り、1/1 につながった会計。支払いを保存する所で止まる
    let docs = vec![
        sale("O", "2027-01-01", vec![out("a", "RED", 500)]),
        refund("R", "", 100, "2027-01-01"),
        pay("F", "O", 500, "2027-01-01").offline(Some(at("2026-12-31", 12))),
    ];
    let everything = |shop: &Shop| {
        let mut rows = Shop::copies(&shop.conn);
        for table in ["app_settings", "register_documents", "store_answers"] {
            rows.push((table, dump(&shop.conn, &format!("SELECT * FROM {table}"))));
        }
        rows
    };
    let before = everything(&shop);
    shop.conn
        .execute_batch(
            "CREATE TEMP TRIGGER stop BEFORE INSERT ON register_documents
             WHEN NEW.external_id = 'F' BEGIN SELECT RAISE(ABORT, 'わざと止める'); END;",
        )
        .unwrap();
    let second = end("H2", vec![], "2027-01-01T12:00:00+09:00");
    let stopped = receive(&mut shop.conn, docs.clone(), &second, &shop.links);
    assert!(matches!(stopped, Err(BizError::DatabaseError(_))));
    assert_eq!(everything(&shop), before);
    assert_eq!(shop.totals("2027-01"), "計0");

    shop.conn.execute_batch("DROP TRIGGER stop").unwrap();
    receive(&mut shop.conn, docs, &second, &shop.links).unwrap();
    assert_eq!(last_read(&shop.conn).unwrap().as_ref(), Some(&second));
    assert_eq!(
        shop.totals("2026-12-31"),
        "計500 / 現金+500 / 赤 500円 1個 / 部1 500円 1個 / 仮1件"
    );
    assert_eq!(shop.totals("2027-01"), "計-100 / 不明-100 / 差-100");

    // 設定の更新からは、印を書き換えられない
    let key = repo::LAST_READ_KEY;
    let changed = crate::biz::system_service::upsert_setting(&shop.conn, key, r#"["H9",[],""]"#);
    refused_quietly(changed, "設定の更新");
    assert_eq!(last_read(&shop.conn).unwrap(), Some(second));
}

#[test]
fn test_register_sales_req401_links_after_reading() {
    // REQ-401 / 34 settle_open: 対応を会計より先に決めても後に決めても、同じ品が動く
    let docs = paid(vec![red(100)]);
    let sold = [
        "計100 / 不明+100 / 赤 100円 1個 / 部1 100円 1個",
        "A 赤-1 12-22 [a]",
        "",
    ];
    // 会計だけ読む → 結ぶ → 支払いも読む。会計と支払いを読む → 結ぶ → 同じものを読む
    for before in [&docs[..1], &docs[..]] {
        let mut shop = Shop::new();
        let links = std::mem::take(&mut shop.links);
        shop.read(before.to_vec());
        assert!(shop.open().starts_with("A/a UnknownItem"));
        shop.links = links;
        let tx = shop.conn.transaction().unwrap();
        settle_open(&tx, &shop.links).unwrap();
        tx.commit().unwrap();
        shop.read(docs.clone());
        assert_eq!(shop.state(), sold);
    }
}

#[test]
fn test_register_sales_req401_refund_day_is_created() {
    // REQ-401 / SPEC-REG-D6: 返金と取消の会計の受取は、作った日に入り、成立や読み直しの日に動かない
    let mut shop = Shop::new();
    let days = |shop: &Shop| {
        let days = ["2026-12-23", "2026-12-24", "2026-12-25"];
        days.map(|day| shop.totals(day)).to_vec()
    };
    let made = || refund("R", "B", 100, "2026-12-23");
    in_every_order(
        &mut shop,
        &|shop| {
            shop.read(vec![
                red(100),
                sale("B", D, vec![back("r", "RED", 100, "A/a")]),
            ]);
        },
        &[
            made().pending(),
            made().updated("2026-12-24", 13),
            made().updated("2026-12-25", 13),
        ],
        &days,
        &[
            "計-100 / 不明-100 / 赤 -100円 -1個 / 部1 -100円 -1個",
            "計0",
            "計0",
        ],
    );
    let paid = || pay("P", "A", 500, "2026-12-23");
    in_every_order(
        &mut shop,
        &|shop| shop.read(vec![red(500).canceled()]),
        &[paid(), paid().updated("2026-12-24", 12)],
        &days,
        &["計500 / 現金+500 / 差500", "計0", "計0"],
    );
}

#[test]
fn test_register_sales_req205_sale_no() {
    // REQ-205 / 34「在庫の側へ渡す型」: 番号は初めて完了した順に増え、読み直し・訂正・答えで変わらない
    let mut shop = Shop::new();
    let no = |shop: &Shop, id: &str| {
        let effects = sale_effects(&shop.conn, None).unwrap().into_iter();
        let open = open_lines(&shop.conn).unwrap().into_iter();
        let mut all = effects
            .map(|effect| (effect.sale, effect.no))
            .chain(open.map(|open| (open.line.sale, open.no)));
        all.find(|(sale, _)| sale == id).unwrap().1
    };
    let a = sale("A", D, vec![out("a", "", 100)]);
    shop.read(vec![a.clone(), sale("O", D, vec![]).open()]);
    shop.read(vec![sale("B", D, vec![out("b", "RED", 100)])]);
    let (first, second) = (no(&shop, "A"), no(&shop, "B"));
    assert!(first < second);
    // 保留だった会計は、完了して初めて番号が付く
    shop.read(vec![
        sale("A", D, vec![out("a", "", 120)]).updated(D, 15),
        sale("O", D, vec![out("o", "RED", 100)]).updated(D, 15),
    ]);
    let third = no(&shop, "O");
    assert!(second < third);
    shop.answer("A/a", &[("赤", -1)]);
    assert_eq!(no(&shop, "A"), first);
    shop.withdraw("A/a");
    shop.read(vec![a.updated(D, 16)]);
    assert_eq!(no(&shop, "A"), first);
    shop.read(vec![sale("C", D, vec![out("c", "RED", 100)])]);
    assert!(third < no(&shop, "C"));
}

#[test]
fn test_register_sales_req401_rejects_bad_input() {
    // REQ-401・REQ-203 / SPEC-REG-D1・D7: 壊れた記録と受けない答えを、中身を文に出さずに断る
    let mut shop = Shop::with(vec![
        red(100),
        sale("B", D, vec![back("r", "RED", 100, "A/a")]),
    ]);
    let line = || out("ひみつ", "RED", 1);
    let bad_sale = |lines| sale("ひみつ", D, lines);
    let bad_payment = |edit: fn(&mut PaymentBody)| pay("ひみつ", "ひみつ", 1, D).with_payment(edit);
    let with_time = |time: &str| RegisterDocument {
        updated_at: time.to_string(),
        ..bad_sale(vec![])
    };
    let negative_refund = refund("ひみつ", "", -1, D);
    let bad = [
        ("会計の番号が空", sale("", D, vec![])),
        ("支払いの番号が空", pay("", "A", 1, D)),
        ("行の番号が空", bad_sale(vec![out("", "RED", 1)])),
        (
            "商品の番号が空",
            bad_sale(vec![LineBody {
                item_id: Some(String::new()),
                ..line()
            }]),
        ),
        ("元の会計の番号が空", bad_sale(vec![back("r", "", 1, "")])),
        (
            "支払いが指す番号が空",
            bad_payment(|p| p.sale_id = Some(String::new())),
        ),
        ("更新日時が空", with_time("")),
        ("更新日時に時差が無い", with_time("2026-12-22T12:00:00")),
        (
            "完了の日時が読めない",
            bad_sale(vec![]).with_sale(|sale| sale.completed_at = some("ひみつ")),
        ),
        (
            "完了なのに完了の日時が無い",
            bad_sale(vec![]).with_sale(|sale| sale.completed_at = None),
        ),
        (
            "端末の時刻が読めない",
            bad_payment(|p| p.device_at = Some("ひみつ".to_string())),
        ),
        (
            "支払いを作った日時が読めない",
            bad_payment(|p| p.created_at = "ひみつ".to_string()),
        ),
        ("返金を作った日時が空", {
            let mut doc = refund("ひみつ", "", 1, D);
            if let DocumentBody::Refund(refund) = &mut doc.body {
                refund.created_at = String::new();
            }
            doc
        }),
        ("行の額が負", bad_sale(vec![out("a", "RED", -1)])),
        ("割引が負", bad_sale(vec![line().discount(-1)])),
        ("支払いの額が負", bad_payment(|p| p.amount_yen = -1)),
        ("返金の額が負", negative_refund),
        ("行の番号が重なる", bad_sale(vec![line(), line()])),
        (
            "渡した行に元の行",
            bad_sale(vec![LineBody {
                original: back("r", "", 1, "A/a").original,
                ..line()
            }]),
        ),
    ];
    let everything = |shop: &Shop| {
        let documents = dump(&shop.conn, "SELECT * FROM register_documents");
        (documents, Shop::copies(&shop.conn))
    };
    let before = everything(&shop);
    for (what, doc) in bad {
        // 良い記録と一緒でも、1 回の読取りを丸ごと断る
        refused_quietly(shop.try_read(vec![sale("G", D, vec![]), doc]), what);
    }

    // 受けない答え
    for (target, moves) in [
        ("A/a", vec![("無い品", -1)]),
        ("A/a", vec![("赤", 1)]),
        ("B/r", vec![("赤", -1)]),
        ("A/a", vec![("赤", 0)]),
        ("A/a", vec![("赤", -10_000_000)]),
        ("A/a", vec![("赤", i64::MIN)]),
        ("A/a", vec![("赤", -1), ("青", -1)]),
        ("A/a", vec![("赤", -1), ("赤", 1)]),
        ("A/a", vec![("赤", 0), ("青", 1)]),
        ("A/a", vec![("赤", -1), ("青", 1), ("生地", 1)]),
        ("B/r", vec![("赤", 2)]), // 売ったのは 1 個
        ("B/r", vec![("赤", 2), ("青", -1)]),
    ] {
        refused_quietly(shop.try_answer(target, &moves), &format!("{moves:?}"));
    }
    assert!(matches!(
        shop.try_answer("A/z", &[]),
        Err(BizError::NotFound(_))
    ));
    let missing = answer_day(&mut shop.conn, "Z", date(D));
    assert!(matches!(missing, Err(BizError::NotFound(_))));
    let missing = withdraw_answer(&mut shop.conn, 1, &shop.links);
    assert!(matches!(missing, Err(BizError::NotFound(_))));

    assert_eq!(everything(&shop), before);
    assert!(dump(&shop.conn, "SELECT * FROM store_answers").is_empty());
    // 2 件の答えは、渡した行でも戻った行でも受ける
    shop.answer("A/a", &[("赤", 1), ("青", -1)]);
    shop.answer("B/r", &[("青", 1), ("赤", -9_999_999)]);
    // 取り消した答えは、もう一度取り消せない
    let answer = shop.answers.last().unwrap().1;
    shop.withdraw("B/r");
    let again = withdraw_answer(&mut shop.conn, answer, &shop.links);
    assert!(matches!(again, Err(BizError::NotFound(_))));
}

// ---- SPEC-REG-D2・D3

#[test]
fn test_register_sales_req401_whole_quantity() {
    // REQ-401 / SPEC-UNIT-D2〜D4: 端数を丸めず、個数と長さを読み替えない
    use RegisterUnit::{Count as Pieces, Meter, Other};
    use StockUnitKind::{Count, Length};
    let other = || Other("kg".to_string());
    for (kind, quantity, unit, want) in [
        (Count, "1", Pieces, Some(1)),
        (Count, "1.0", Pieces, Some(1)),
        (Count, "1.000", Pieces, Some(1)),
        (Count, "10", Pieces, Some(10)),
        (Count, "001", Pieces, Some(1)),
        (Count, "1.00000000000000000000", Pieces, Some(1)),
        (Count, "1.0.0", Pieces, None),
        (Count, "1.", Pieces, None),
        (Count, "1.0.", Pieces, None),
        (Count, ".0", Pieces, None),
        (Count, "+1", Pieces, None),
        (Count, "1.5", Pieces, None),
        (Count, "0", Pieces, None),
        (Count, "0.0", Pieces, None),
        (Count, "-1", Pieces, None),
        (Count, "", Pieces, None),
        (Count, "一", Pieces, None),
        (Count, "1", Meter, None),
        (Count, "1", other(), None),
        (Length, "1", Meter, Some(100)),
        (Length, "1.0", Meter, Some(100)),
        (Length, "1.5", Meter, Some(150)),
        (Length, "1.50", Meter, Some(150)),
        (Length, "0.29", Meter, Some(29)),
        (Length, "1.555", Meter, None),
        (Length, "1.5.0", Meter, None),
        (Length, "1.5.", Meter, None),
        (Length, ".5", Meter, None),
        (Length, "-1.50", Meter, None),
        (Length, "0", Meter, None),
        (Length, "1", Pieces, None),
        (Length, "1", other(), None),
    ] {
        let line = SoldLine {
            sale_id: "A".to_string(),
            body: LineBody {
                unit: unit.clone(),
                ..out("a", "RED", 1).count(quantity)
            },
            item: Some(Item {
                code: "品".to_string(),
                kind,
            }),
            answer: None,
        };
        let outcome = outcome::of_line(&line);
        assert_eq!(outcome.quantity, want, "{quantity} {unit:?} {kind:?}");
        let moves = want.map(|count| vec![("品".to_string(), -count)]);
        assert_eq!(outcome.moves.ok(), moves, "{quantity} {unit:?} {kind:?}");
    }
}

#[test]
fn test_register_sales_req202_returns() {
    // REQ-202・REQ-203 / SPEC-REG-D2・D7: 返品は元の行だけで決める。店の答えは、元の行で売った数まで受ける
    let returned = |id: &str, original: &str| sale(id, D, vec![back("r", "RED", 100, original)]);
    let mut shop = Shop::with(vec![
        sale("A", D, vec![out("a", "RED", 200).count("2")]),
        returned("B", "A/a"),
        returned("C", "A/a"),
    ]);
    assert_eq!((shop.open().as_str(), shop.stock().as_str()), ("", ""));
    refused_quietly(shop.try_answer("B/r", &[("赤", 3)]), "売った数より多い");
    shop.answer("B/r", &[("赤", 2)]);
    assert_eq!(shop.stock(), "赤+1"); // 会計どうしは照らさない
    shop.answer("A/a", &[("赤", -3)]); // 売った数を直せば、その数まで受ける
    shop.answer("B/r", &[("赤", 3)]);
    // 売っていない品が戻ることもある。品が違えば、数を比べない
    shop.answer("B/r", &[("青", 5)]);
    assert_eq!(shop.stock(), "赤-2 青+5");

    // 元の行にできるのは、渡した行だけ
    let undecided = "OriginalUndecided 12-22";
    let mut shop = Shop::with(vec![
        red(100),
        returned("B", "A/a"),
        returned("C", "B/r"),
        returned("E", "E/r"),
        returned("F", "A/z"),
    ]);
    assert_eq!(
        (shop.open(), shop.stock().as_str()),
        (
            format!("C/r {undecided} / E/r {undecided} / F/r {undecided}"),
            ""
        )
    );
    shop.answer("C/r", &[("赤", 1)]); // 比べられない間は、店の答えを使う
    assert_eq!(shop.open(), format!("E/r {undecided} / F/r {undecided}"));
    assert_eq!(shop.stock(), "赤+1");

    // 取消の会計・未決の行（品が分かっていても）・2 品を答えた行を指す返品は、決めない
    let mut shop = Shop::with(vec![
        red(100).canceled(),
        sale("K", D, vec![out("a", "", 100)]),
        sale("M", D, vec![out("a", "RED", 100).count("1.5")]),
        returned("B", "A/a"),
        returned("C", "K/a"),
        returned("E", "M/a"),
    ]);
    let returns = format!("B/r {undecided} / C/r {undecided} / E/r {undecided}");
    let mismatch = "M/a QuantityMismatch 12-22";
    assert_eq!(
        shop.open(),
        format!("{returns} / K/a UnknownItem 12-22 / {mismatch}")
    );
    shop.answer("K/a", &[("赤", 1), ("青", -1)]);
    assert_eq!(shop.open(), format!("{returns} / {mismatch}"));

    // 対応の無い番号の返品は、品が分からない
    let shop = Shop::with(vec![sale("B", D, vec![back("r", "FEE", 100, "A")])]);
    assert_eq!(shop.open(), "B/r UnknownItem 12-22");
}

#[test]
fn test_register_sales_req202_effects_are_netted() {
    // REQ-202 / 34「在庫の側へ渡す型」: 戻りと渡しは、会計と品ごとに 1 つに差し引いて渡す
    let shop = Shop::with(vec![
        sale(
            "A",
            D,
            vec![out("a", "CLOTH", 900).meter("1.5"), out("b", "RED", 100)],
        ),
        sale(
            "B",
            D,
            vec![
                out("s", "CLOTH", 600).meter("1"),
                back("r", "CLOTH", 900, "A/a").meter("1.5"),
            ],
        ),
    ]);
    let cloth = sale_effects(&shop.conn, Some("生地")).unwrap();
    let deltas: Vec<_> = cloth.iter().map(|e| (e.sale.as_str(), e.delta)).collect();
    assert_eq!(deltas, [("A", -150), ("B", 50)]);
    assert_eq!(
        shop.effects(),
        "A 生地-150 12-22 [a] / A 赤-1 12-22 [b] / B 生地+50 12-22 [r,s]"
    );

    // 差額だけを打った交換は、戻った品と渡した品の両方を渡す（TD-225）。読み直しでも残り、取り消せば消える
    let price_gap = || paid(vec![sale("A", D, vec![out("a", "", 200)])]);
    let mut shop = Shop::with(price_gap());
    shop.answer("A/a", &[("赤", 1), ("青", -1)]);
    shop.read(price_gap());
    assert_eq!(
        (shop.stock().as_str(), shop.open().as_str()),
        ("赤+1 青-1", "")
    );
    shop.withdraw("A/a");
    assert_eq!(shop.stock(), "");
    assert_eq!(shop.open(), "A/a UnknownItem 12-22");
}

#[test]
fn test_register_sales_req501_department_is_kept() {
    // REQ-501 / SPEC-REG-D3: 売れたときの部門のまま。返品は、品が元の行と同じ間だけ、元の行の部門から引く
    let mut shop = Shop::with(vec![red(100)]);
    shop.move_product("赤", 9);
    let first = one_red(100);
    let blue = "計100 / 不明+100 / 青 100円 1個 / 部2 100円 1個";
    shop.read(vec![red(100).updated(D, 15)]);
    assert_eq!(shop.totals("all"), first);
    // 同じ品の数だけを直しても、売れたときの部門のまま
    shop.answer("A/a", &[("赤", -2)]);
    assert_eq!(
        shop.totals("all"),
        "計100 / 不明+100 / 赤 100円 2個 / 部1 100円 2個"
    );
    shop.withdraw("A/a");
    assert_eq!(shop.totals("all"), first);
    // 品を替えれば、替えた品の、その時の部門になり、後で移しても動かない
    shop.answer("A/a", &[("青", -1)]);
    shop.move_product("青", 8);
    shop.read(vec![red(100).updated(D, 16)]);
    assert_eq!(shop.totals("all"), blue);
    // 受け入れる穴: 替えている間に赤の部門を移していれば、取り消した赤は今の部門になる
    shop.withdraw("A/a");
    assert_eq!(
        shop.totals("all"),
        "計100 / 不明+100 / 赤 100円 1個 / 部9 100円 1個"
    );
    shop.answer("A/a", &[]);
    assert_eq!(shop.totals("all"), "計100 / 不明+100 / ? 100円 / 部? 100円");

    // 返品が先に着いても後に着いても、元の行の部門から引く
    let on = "2026-12-23";
    let returned = |original: &str| sale("B", on, vec![back("r", "RED", 100, original)]);
    let gone =
        |department| format!("計-100 / 不明-100 / 赤 -100円 -1個 / 部{department} -100円 -1個");
    let mut shop = Shop::with(vec![red(100)]);
    shop.move_product("赤", 9);
    shop.read(vec![returned("A/a"), refund("R", "B", 100, on)]);
    assert_eq!(shop.totals(on), gone(1));
    let mut shop = Shop::with(vec![returned("A/a"), refund("R", "B", 100, on)]);
    assert_eq!(shop.totals(on), gone(1));
    shop.move_product("赤", 9);
    shop.read(vec![red(100)]);
    assert_eq!(shop.totals(on), gone(9));

    // 元の行と違う品と答えた返品は、その品の部門から引く
    shop.answer("B/r", &[("青", 1)]);
    assert_eq!(
        shop.totals(on),
        "計-100 / 不明-100 / 青 -100円 -1個 / 部2 -100円 -1個"
    );
    shop.withdraw("B/r");
    assert_eq!(shop.totals(on), gone(9));

    // 部門 1 で売った赤を部門 9 へ移した後に、元の行の番号が無い・ある版の返品がどの順で届いても、
    // 保存した部門を書き換えない
    let moved = |shop: &mut Shop| {
        shop.read(paid(vec![red(100)]));
        shop.move_product("赤", 9);
        shop.read(vec![refund("R", "B", 100, on)]);
    };
    let days = |shop: &Shop| vec![shop.totals(D), shop.totals(on)];
    let (first, from_moved, from_original) = (one_red(100), gone(9), gone(1));
    for (last_has_original, versions, want) in [
        (false, ["A", "A/a", "A"], &from_moved),
        (true, ["A", "A", "A/a"], &from_original),
    ] {
        let docs = [1, 2, 3].map(|n| returned(versions[n - 1]).version(n as i64));
        println!("最後の版に元の行の番号がある: {last_has_original}");
        in_every_order(&mut shop, &moved, &docs, &days, &[&first, want]);
    }
}

// ---- SPEC-REG-D4

#[test]
fn test_register_sales_req401_money_that_moved() {
    // REQ-401 / SPEC-REG-D4: 動いていないお金を入れず、動いたお金を落とさない
    let rows = "赤 1000円 1個 / 部1 1000円 1個";
    for unsettled in [MoneyState::Failed, MoneyState::Pending] {
        let mut shop = Shop::with(vec![red(1000), pay("P", "A", 1000, D).state(unsettled)]);
        assert_eq!(
            shop.totals(D),
            format!("計1000 / 不明+1000 / {rows} / 仮1件")
        );
        shop.read(vec![pay("Q", "A", 1000, D)]);
        assert_eq!(shop.totals(D), format!("計1000 / 現金+1000 / {rows}"));
    }
    let shop = Shop::with(vec![red(1000), pay("P", "A", 600, D)]);
    assert_eq!(
        shop.totals(D),
        format!("計1000 / 不明+400 / 現金+600 / {rows} / 仮1件")
    );
    // 支払いの和が行の和より多ければ、支払いの額をそのまま使う
    let shop = Shop::with(vec![red(1000), pay("P", "A", 1200, D)]);
    assert_eq!(
        shop.totals(D),
        format!("計1200 / 現金+1200 / {rows} / 差200")
    );

    // 取消の会計は、受けた額と返した額を、それぞれの日に入れる。返金が何を指していても同じ
    for target in ["A", "B", ""] {
        let shop = Shop::with(vec![
            red(1000).canceled(),
            pay("P", "A", 500, "2026-12-31"),
            sale("B", "2027-01-01", vec![back("r", "", 0, "A")]),
            refund("R", target, 500, "2027-01-01"),
        ]);
        assert_eq!(
            shop.totals("2026-12"),
            "計500 / 現金+500 / 差500",
            "{target}"
        );
        assert_eq!(
            shop.totals("2027-01"),
            "計-500 / 不明-500 / 差-500",
            "{target}"
        );
    }
    let shop = Shop::with(vec![red(1000).canceled(), pay("P", "A", 500, D).failed()]);
    assert_eq!(shop.totals("all"), "計0");

    // 会計が未完了でも、未着でも、会計を指していなくても、受けた額と返した額を入れる。完了しても重ならない
    let mut shop = Shop::with(vec![
        red(500).open(),
        pay("P", "A", 300, "2026-12-21"),
        pay("Q", "Z", 70, D),
        pay("N", "", 7, D),
        refund("S", "Z", 30, D),
    ]);
    let first_part = "計300 / 現金+300 / 差300";
    assert_eq!(shop.totals("2026-12-21"), first_part);
    assert_eq!(shop.totals(D), "計47 / 不明-30 / 現金+77 / 差47");
    shop.read(vec![red(500).updated(D, 15), pay("P2", "A", 200, D)]);
    assert_eq!(shop.totals("2026-12-21"), first_part);
    assert_eq!(
        shop.totals(D),
        "計247 / 不明-30 / 現金+277 / 赤 500円 1個 / 部1 500円 1個 / 差-253"
    );

    // 年をまたいで完了した会計は、お金を受け取った日に、品を完了した日に入れる
    let (before, after) = ("2026-12-31T14:59:59.999999999Z", "2026-12-31T15:00:01Z");
    let late = |id: &str, lines| {
        sale(id, "2027-01-01", lines).with_sale(|sale| sale.completed_at = some(after))
    };
    let early = |sale: &str, yen| {
        pay("P", sale, yen, "2026-12-31").with_payment(|pay| pay.created_at = before.to_string())
    };
    let months = |shop: &Shop| vec![shop.totals("2026-12"), shop.totals("2027-01")];
    in_every_order(
        &mut shop,
        &|_| {},
        &[late("A", vec![out("a", "RED", 500)]), early("A", 500)],
        &months,
        &[
            "計500 / 現金+500 / 差500",
            "計0 / 赤 500円 1個 / 部1 500円 1個 / 差-500",
        ],
    );
    let exchange = vec![out("b", "BLUE", 700), back("r", "RED", 500, "S/a")];
    in_every_order(
        &mut shop,
        &|shop| shop.read(paid(vec![sale("S", D, vec![out("a", "RED", 500)])])),
        &[late("X", exchange), early("X", 200)],
        &months,
        &[
            "計700 / 不明+500 / 現金+200 / 赤 500円 1個 / 部1 500円 1個 / 差200",
            "計0 / 赤 -500円 -1個 / 青 700円 1個 / 部1 -500円 -1個 / 部2 700円 1個 / 差-200",
        ],
    );

    // 会計を指さない返金も、ほかの会計がある DB で落とさず、番号で直す
    let mut shop = Shop::with(vec![
        refund("F", "", 50, D),
        sale("B", "2026-12-20", vec![out("b", "BLUE", 0)]),
    ]);
    let only_refund = "計-50 / 不明-50 / 差-50";
    assert_eq!(shop.totals(D), only_refund);
    shop.read(vec![refund("F", "A", 50, D).updated(D, 14)]);
    shop.read(vec![refund("F", "", 50, D).updated(D, 15)]);
    assert_eq!(shop.totals(D), only_refund);

    // 返金の支払方法が後から分かれば、同じ番号の読み直しで直す
    let mut shop = Shop::new();
    for (method, name) in [
        (None, "不明"),
        (Some(PaymentMethod::Card), "カード"),
        (
            Some(PaymentMethod::Other("電子マネー".to_string())),
            "電子マネー",
        ),
    ] {
        shop.read(vec![refund("R", "", 70, D).method(method)]);
        assert_eq!(shop.totals(D), format!("計-70 / {name}-70 / 差-70"));
    }

    // 支払いの指す会計が A から B へ、B から A へ替わると、両方を求め直す
    let mut shop = Shop::new();
    shop.read(vec![red(100), sale("B", D, vec![out("b", "BLUE", 100)])]);
    let both = "計200 / 不明+100 / 現金+100 / 赤 100円 1個 / 青 100円 1個 / 部1 100円 1個 / 部2 100円 1個 / 仮1件";
    for (hour, to, effects) in [
        (13, "A", "A 赤-1 12-22 [a] / B 青-1 12-19~12-22 [b]"),
        (14, "B", "A 赤-1 12-19~12-22 [a] / B 青-1 12-22 [b]"),
        (15, "A", "A 赤-1 12-22 [a] / B 青-1 12-19~12-22 [b]"),
    ] {
        shop.read(vec![pay("P", to, 100, D).updated(D, hour)]);
        assert_eq!(
            (shop.totals(D).as_str(), shop.effects().as_str()),
            (both, effects)
        );
    }
}

// ---- SPEC-REG-D5・D6

#[test]
fn test_register_sales_req203_moved_day() {
    // REQ-203 / SPEC-REG-D5〜D7: 日の答えは、行と同じ日のお金に一緒に効き、後日の返金と写しは動かさない
    let paper = sale("A", "2027-01-01", vec![out("a", "RED", 120)]).paper();
    let mut shop = Shop::with(vec![paper.clone()]);
    let undated = format!("{} / 仮1件", one_red(120));
    assert_eq!(shop.effects(), "A 赤-1 ?~01-01 [a]");
    assert_eq!(shop.totals("2027-01-01"), undated);

    let copies = Shop::copies(&shop.conn);
    let links = std::mem::take(&mut shop.links); // 日の答えに、商品の対応は要らない
    let late = answer_day(&mut shop.conn, "A", date("2027-01-02"));
    refused_quietly(late, "記録した日より後");
    let answer = answer_day(&mut shop.conn, "A", date("2026-12-31")).unwrap();
    assert_eq!(Shop::copies(&shop.conn), copies);
    assert_eq!(shop.effects(), "A 赤-1 12-31 [a]");
    assert_eq!(shop.totals("2026-12-31"), one_red(120));
    assert_eq!(shop.totals("2027-01"), "計0");
    withdraw_answer(&mut shop.conn, answer, &shop.links).unwrap();
    assert_eq!(Shop::copies(&shop.conn), copies);
    assert_eq!(shop.totals("2027-01-01"), undated);
    shop.links = links;

    // 記録した日の返金は会計と一緒に動き、後日の返金は作った日のまま。会計を読み直しても答えは残る
    shop.moved_on("A", "2026-12-31");
    shop.read(vec![
        refund("R1", "A", 5, "2027-01-01"),
        refund("R2", "A", 10, "2027-01-05"),
        sale("B", "2027-01-03", vec![back("r", "", 20, "A")]),
        refund("R3", "B", 20, "2027-01-03"),
        paper.updated("2027-01-03", 12),
    ]);
    assert_eq!(
        shop.totals("2026-12-31"),
        "計115 / 不明+120-5 / 赤 120円 1個 / 部1 120円 1個 / 差-5"
    );
    assert_eq!(shop.totals("2027-01-01"), "計0");
    assert_eq!(
        shop.totals("2027-01-03"),
        "計-20 / 不明-20 / ? -20円 / 部? -20円"
    );
    assert_eq!(shop.totals("2027-01-05"), "計-10 / 不明-10 / 差-10");
    assert_eq!(shop.effects(), "A 赤-1 12-31 [a]");
    // 後から答えた日を使う
    shop.moved_on("A", "2026-12-30");
    assert_eq!(shop.effects(), "A 赤-1 12-30 [a]");
    shop.withdraw("A");
    assert_eq!(shop.effects(), "A 赤-1 12-31 [a]");
}

#[test]
fn test_register_sales_req501_tentative_sales() {
    // REQ-501・REQ-205 / SPEC-REG-D5・D6: 日が仮の会計は、端末の日か記録した日に入れ、件数で示す。
    // 在庫の側へは、疑いのある日を 1 日に決めずに渡す
    const T: &str = "2027-01-03";
    let mut shop = Shop::new();
    let j = || sale("J", T, vec![out("a", "RED", 180)]);
    let sold = "計180 / 現金+180 / 赤 180円 1個 / 部1 180円 1個";
    let half = |id: &str, device_at: Option<&str>| {
        let device_at = device_at.map(|day| at(day, 12));
        pay(id, "J", 90, T).offline(device_at)
    };
    for (first, second, span, day) in [
        (
            Some("2026-12-31"),
            Some("2027-01-01"),
            "12-31~01-03",
            "2026-12-31",
        ),
        (Some("2027-01-04"), Some("2027-01-04"), "12-31~01-03", T), // 記録した日より後
        (Some("2026-12-31"), None, "12-31~01-03", "2026-12-31"),
        (None, None, "12-31~01-03", T),
        (
            Some("2026-12-20"),
            Some("2026-12-21"),
            "12-20~01-03",
            "2026-12-20",
        ),
    ] {
        shop.clear();
        shop.read(vec![j(), half("P", first), half("Q", second)]);
        assert_eq!(shop.effects(), format!("J 赤-1 {span} [a]"));
        assert_eq!(shop.totals("all"), format!("{sold} / 仮1件"));
        assert_eq!(shop.totals(day), shop.totals("all"), "{first:?} {second:?}");
    }

    // 失敗・処理中のオフラインの支払いしか届いていなくても、端末の日を使う
    let device = |hour, day: &str| {
        let device_at = Some(at(day, 12));
        pay("P", "J", 180, T).updated(T, hour).offline(device_at)
    };
    let view = |shop: &Shop| vec![shop.effects(), shop.totals("2026-12-28"), shop.totals(T)];
    let nothing = |_: &mut Shop| {};
    for unsettled in [MoneyState::Pending, MoneyState::Failed] {
        let docs = [j(), device(14, "2026-12-28").state(unsettled)];
        let unlisted = "計180 / 不明+180 / 赤 180円 1個 / 部1 180円 1個 / 仮1件";
        let want = ["J 赤-1 12-28~01-03 [a]", unlisted, "計0"];
        in_every_order(&mut shop, &nothing, &docs, &view, &want);
    }
    // 成立の後に、それより古い処理中のオフラインが届いても、つながったままの会計
    let docs = [
        j(),
        device(9, "2026-12-28").pending(),
        pay("P", "J", 180, T),
    ];
    let want = ["J 赤-1 01-03 [a]", "計0", sold];
    in_every_order(&mut shop, &nothing, &docs, &view, &want);

    // 一部か、失敗した支払いだけが届いた間も、額を落とさず、日を仮のまま渡す。残りがオフラインで届けば、端末の日に入る
    let january = |yen, state| pay("P1", "J", yen, T).state(state);
    let rest = |yen| pay("P2", "J", yen, T).offline(Some(at("2026-12-31", 12)));
    let rows = "赤 180円 1個 / 部1 180円 1個 / 仮1件";
    for (first, waiting, last) in [
        (
            january(80, MoneyState::Settled),
            "不明+100 / 現金+80",
            rest(100),
        ),
        (january(180, MoneyState::Failed), "不明+180", rest(180)),
    ] {
        shop.clear();
        shop.read(vec![j(), first.clone()]);
        assert_eq!(shop.totals(T), format!("計180 / {waiting} / {rows}"));
        assert_eq!(shop.effects(), "J 赤-1 12-31~01-03 [a]");
        in_every_order(
            &mut shop,
            &nothing,
            &[j(), first, last],
            &|shop| {
                vec![
                    shop.totals("2026-12-31"),
                    shop.totals("2027-01"),
                    shop.effects(),
                ]
            },
            &[
                &format!("計180 / 現金+180 / {rows}"),
                "計0",
                "J 赤-1 12-31~01-03 [a]",
            ],
        );
    }

    // 支払いが 1 件も無い間も同じ。行の和まで成立した支払いが届けば、仮になるのはオフラインのときだけ
    let tentative = "計180 / 不明+180 / 赤 180円 1個 / 部1 180円 1個 / 仮1件";
    for (payment, span, day) in [
        (device(12, "2026-12-31"), "12-31~01-03", "2026-12-31"),
        (pay("P", "J", 180, T), "01-03", T),
    ] {
        shop.clear();
        shop.read(vec![j()]);
        assert_eq!(shop.effects(), "J 赤-1 12-31~01-03 [a]");
        assert_eq!(shop.totals(T), tentative);
        shop.read(vec![payment]);
        assert_eq!(shop.effects(), format!("J 赤-1 {span} [a]"));
        assert!(shop.totals(day).starts_with(sold));
        assert_eq!(shop.sum("all").tentative_sales, i64::from(day != T));
    }
    // 受け取るお金が無い同額の交換・安い品への交換・返品は、支払いが無くても仮にしない
    for blue in [Some(180), Some(100), None] {
        shop.clear();
        shop.read(vec![j(), pay("P", "J", 180, T)]);
        let mut lines = vec![back("r", "RED", 180, "J/a")];
        lines.extend(blue.map(|yen| out("b", "BLUE", yen)));
        shop.read(vec![sale("X", T, lines)]);
        assert_eq!(shop.sum("all").tentative_sales, 0, "{blue:?}");
        assert!(!shop.effects().contains('~'), "{blue:?}");
    }

    // 日が仮でも、紙から打った会計の始まりは不明
    shop.clear();
    shop.read(vec![j().paper()]);
    assert_eq!(shop.effects(), "J 赤-1 ?~01-03 [a]");

    // 0 円の交換も、件数には出る
    let exchange = sale(
        "X",
        T,
        vec![out("b", "BLUE", 500), back("r", "RED", 500, "J/a")],
    );
    for docs in [
        vec![exchange.clone().paper()],
        vec![exchange, pay("P", "X", 0, T).offline(None)],
    ] {
        shop.clear();
        shop.read(docs);
        assert!(shop.totals(T).ends_with(" / 仮1件"));
    }
}

#[test]
fn test_register_sales_req502_days_add_up() {
    // REQ-501・REQ-502 / SPEC-REG-D6: 1 か月の結果が、その月の各日の和と同じ
    for (first, second) in [("R1", "R2"), ("R2", "R1")] {
        let shop = Shop::with(vec![
            sale("S", D, vec![out("a", "RED", 100), out("b", "BLUE", 100)]),
            sale(
                "B",
                "2026-12-31",
                vec![back("r", "RED", 100, "S/a"), back("s", "BLUE", 100, "S/b")],
            ),
            refund(first, "B", 100, "2026-12-31"),
            refund(second, "B", 100, "2027-01-01"),
            sale("A", "2027-01-05", vec![out("a", "RED", 100)]),
            pay("P1", "A", 100, "2027-01-05").offline(Some(at("2026-12-31", 12))),
            sale("C", "2027-01-01", vec![out("c", "BLUE", 70)]),
            pay("P2", "C", 70, "2027-01-01").offline(None),
            refund("F", "", 50, "2027-01-01"),
            refund("G", "Z", 30, "2026-12-31"),
        ]);
        assert_eq!(
            shop.totals("2026-12"),
            "計170 / 不明+200-130 / 現金+100 / 赤 100円 1個 / 青 100円 1個 / 部1 100円 1個 / 部2 100円 1個 / 差-30 / 仮1件"
        );
        assert_eq!(
            shop.totals("2026-12-31"),
            "計-30 / 不明-130 / 現金+100 / 差-30 / 仮1件"
        );
        assert_eq!(
            shop.totals("2027-01"),
            "計-80 / 不明-150 / 現金+70 / 青 -30円 / 部2 -30円 / 差-50 / 仮1件"
        );
        assert_eq!(shop.totals("2027-01-05"), "計0");
        assert_days_add_up(&shop);
    }
    // 合成の会計と ADR の例でも同じ
    let mut shop = Shop::new();
    let synthetic = super::examples::synthetic();
    for story in synthetic.iter().chain(&super::examples::adr_examples()) {
        shop.clear();
        shop.read(story.docs.clone());
        assert_days_add_up(&shop);
    }
}

fn assert_days_add_up(shop: &Shop) {
    for month in ["2026-12", "2027-01"] {
        let mut sum = BTreeMap::new();
        for day in 1..=31 {
            for (name, value) in flat(&shop.sum(&format!("{month}-{day:02}"))) {
                *sum.entry(name).or_insert(0) += value;
            }
        }
        sum.retain(|_, value| *value != 0);
        assert_eq!(sum, flat(&shop.sum(month)), "{month}");
    }
}

/// 0 でない数を、名前を付けて 1 列に並べる
fn flat(totals: &SalesTotals) -> BTreeMap<String, i64> {
    let mut all = BTreeMap::from([
        ("計".to_string(), totals.total_yen),
        ("割引".to_string(), totals.discount_yen),
        ("差".to_string(), totals.gap_yen),
        ("仮".to_string(), totals.tentative_sales),
    ]);
    for method in &totals.methods {
        all.insert(format!("{:?}+", method.method), method.received_yen);
        all.insert(format!("{:?}-", method.method), method.refunded_yen);
    }
    fn groups<K: std::fmt::Debug>(all: &mut BTreeMap<String, i64>, groups: &[GroupTotal<K>]) {
        for group in groups {
            for (name, value) in [
                ("円", group.amount_yen),
                ("個", group.count_points),
                ("cm", group.length_cm),
                ("不明", group.unmeasured_lines),
            ] {
                all.insert(format!("{:?}{name}", group.key), value);
            }
        }
    }
    groups(&mut all, &totals.products);
    groups(&mut all, &totals.departments);
    all.retain(|_, value| *value != 0);
    all
}

#[test]
fn test_register_sales_req501_count_and_length() {
    // REQ-501 / SPEC-UNIT-D3・SPEC-REG-D3: 個数と長さを足さない。数量の分からない行は、0 とも 1 個ともしない
    let shop = Shop::with(vec![sale(
        "A",
        D,
        vec![
            out("a", "RED", 300).count("3"),
            out("b", "STRING", 450).meter("1.5"),
        ],
    )]);
    assert_eq!(
        shop.totals(D),
        "計750 / 不明+750 / 紐 450円 150cm / 赤 300円 3個 / 部1 750円 3個 150cm"
    );

    // 直せない行と、店が直した数
    let mut shop = Shop::with(vec![sale(
        "A",
        D,
        vec![out("a", "CLOTH", 900).meter("1.555")],
    )]);
    let cloth = |count: &str| format!("計900 / 不明+900 / 生地 900円 {count} / 部3 900円 {count}");
    assert_eq!(shop.totals(D), cloth("不明1"));
    shop.answer("A/a", &[("生地", -155)]);
    assert_eq!(shop.totals(D), cloth("155cm"));
    let mut shop = Shop::with(vec![red(900)]);
    shop.answer("A/a", &[("生地", -100)]);
    assert_eq!(shop.totals(D), cloth("100cm"));
    let mut shop = Shop::with(vec![
        sale("A", D, vec![out("a", "CLOTH", 900).meter("1.5")]),
        sale("B", D, vec![back("r", "CLOTH", 900, "A/a").meter("1.5")]),
        refund("R", "B", 900, D),
    ]);
    shop.answer("B/r", &[("生地", 50)]);
    assert_eq!(
        shop.totals(D),
        "計0 / 不明+900-900 / 生地 0円 100cm / 部3 0円 100cm"
    );
    // 2 品の答えは、品を決めず、数量も 0
    let mut shop = Shop::with(vec![red(20)]);
    shop.answer("A/a", &[("赤", 1), ("青", -1)]);
    assert_eq!(shop.totals(D), "計20 / 不明+20 / ? 20円 / 部? 20円");

    // 直せない返品を 2 日に分けて返金しても、初めの日に 1 行だけ数える
    let half = |day: &str| sale("B", day, vec![back("r", "RED", 100, "A/a").count("1.5")]);
    let shop = Shop::with(vec![
        red(100),
        half(D),
        refund("R", "B", 40, D),
        refund("S", "B", 60, "2026-12-23"),
    ]);
    assert_eq!(
        shop.totals(D),
        "計60 / 不明+100-40 / 赤 60円 1個 不明1 / 部1 60円 1個 不明1"
    );
    assert_eq!(
        shop.totals("2026-12-23"),
        "計-60 / 不明-60 / 赤 -60円 / 部1 -60円"
    );
    // 店が日を答えると、記録した日の返金と、初めの 1 行も一緒に動く
    let mut shop = Shop::with(vec![
        red(100),
        half("2026-12-31").paper(),
        refund("R", "B", 40, "2026-12-31"),
        refund("S", "B", 60, "2027-01-01"),
    ]);
    let january = "計-60 / 不明-60 / 赤 -60円 / 部1 -60円";
    assert_eq!(
        shop.totals("2026-12"),
        "計60 / 不明+100-40 / 赤 60円 1個 不明1 / 部1 60円 1個 不明1 / 仮1件"
    );
    assert_eq!(shop.totals("2027-01"), january);
    shop.moved_on("B", "2026-12-30");
    assert_eq!(
        shop.totals("2026-12-30"),
        "計-40 / 不明-40 / 赤 -40円 不明1 / 部1 -40円 不明1"
    );
    assert_eq!(shop.totals("2027-01"), january);

    // 元の会計が未着の返品も、品と数量は商品の番号から分かる。在庫は動かさない
    let mut shop = Shop::with(vec![
        sale("B", D, vec![back("r", "RED", 200, "A/a").count("2")]),
        refund("R", "B", 200, D),
    ]);
    assert_eq!(
        shop.state(),
        [
            "計-200 / 不明-200 / 赤 -200円 -2個 / 部1 -200円 -2個",
            "",
            "B/r OriginalUndecided 12-22"
        ]
    );
    shop.read(paid(vec![sale(
        "A",
        D,
        vec![out("a", "RED", 200).count("2")],
    )]));
    assert_eq!(
        shop.state(),
        [
            "計0 / 不明+200-200",
            "A 赤-2 12-22 [a] / B 赤+2 12-22 [r]",
            ""
        ]
    );
}

#[test]
fn test_register_sales_req401_limits() {
    // REQ-401 / SPEC-UNIT-D11: 上限は 1 行の数量だけで見る。あふれた和は返さない
    let huge = |id: &str, count: &str| sale(id, D, vec![out("a", "RED", 1).count(count)]);
    let docs = [
        huge("A", "9999999"),
        huge("B", "9999999"),
        huge("C", "10000000"),
    ];
    let mut shop = Shop::new();
    in_every_order(
        &mut shop,
        &|_| {},
        &docs,
        &|shop| shop.state().to_vec(),
        &[
            "計3 / 不明+3 / 赤 3円 29999998個 / 部1 3円 29999998個",
            "A 赤-9999999 12-22 [a] / B 赤-9999999 12-22 [a]",
            "C/a QuantityTooLarge 12-22",
        ],
    );

    let sum = |shop: &Shop| sales_between(&shop.conn, date(D), date(D));
    // 受取・返金・割引の和
    let most = |id: &str| sale(id, D, vec![out("a", "RED", i64::MAX)]);
    let off = |id: &str| {
        most(id).with_sale(|sale| {
            (sale.lines[0].amount_yen, sale.lines[0].discount_yen) = (0, i64::MAX)
        })
    };
    for (what, docs) in [
        ("受取", vec![most("A"), most("B")]),
        (
            "返金",
            vec![refund("R", "", i64::MAX, D), refund("S", "", i64::MAX, D)],
        ),
        ("割引", vec![off("A"), off("B")]),
    ] {
        shop.clear();
        shop.read(docs[..1].to_vec());
        assert!(sum(&shop).is_ok(), "{what}");
        shop.read(docs[1..].to_vec());
        refused_quietly(sum(&shop), what);
    }
    // 1 つの会計の行の和
    shop.clear();
    let two = sale("A", D, vec![out("a", "RED", i64::MAX), out("b", "RED", 1)]);
    refused_quietly(shop.try_read(vec![two]), "会計の行の和");
    assert_eq!(shop.totals("all"), "計0");
}

#[test]
fn test_register_sales_req501_returned_lines() {
    // REQ-501 / SPEC-REG-D6 の 4: 0 円の戻り行は会計の日に引く。分けた返金で、数量と割引を 2 回引かない
    let shop = Shop::with(vec![
        sale(
            "A",
            D,
            vec![out("a", "RED", 0).discount(100), out("b", "BLUE", 80)],
        ),
        sale(
            "B",
            "2026-12-23",
            vec![
                back("r", "RED", 0, "A/a").discount(100),
                back("s", "BLUE", 80, "A/b"),
            ],
        ),
        refund("R", "B", 80, "2026-12-24"),
    ]);
    assert_eq!(
        shop.totals(D),
        "計80 / 不明+80 / 赤 0円 1個 / 青 80円 1個 / 部1 0円 1個 / 部2 80円 1個 / 割引100"
    );
    assert_eq!(
        shop.totals("2026-12-23"),
        "計0 / 赤 0円 -1個 / 部1 0円 -1個 / 割引-100"
    );
    assert_eq!(
        shop.totals("2026-12-24"),
        "計-80 / 不明-80 / 青 -80円 -1個 / 部2 -80円 -1個"
    );

    let shop = Shop::with(vec![
        sale("A", D, vec![out("a", "RED", 100).discount(20)]),
        sale(
            "B",
            "2026-12-30",
            vec![back("r", "RED", 100, "A/a").discount(20)],
        ),
        refund("R", "B", 40, "2026-12-30"),
        refund("S", "B", 60, "2027-01-01"),
    ]);
    assert_eq!(
        shop.totals("2026-12-30"),
        "計-40 / 不明-40 / 赤 -40円 -1個 / 部1 -40円 -1個 / 割引-20"
    );
    assert_eq!(
        shop.totals("2027-01-01"),
        "計-60 / 不明-60 / 赤 -60円 / 部1 -60円"
    );

    // 店の日の答えで返金の順が入れ替われば、入れ替わった後の日の順に、行の番号の順で引く
    let mut shop = Shop::with(vec![
        sale(
            "A",
            D,
            vec![out("a", "RED", 100).discount(10), out("b", "BLUE", 100)],
        ),
        sale(
            "B",
            "2027-01-01",
            vec![
                back("r", "RED", 100, "A/a").discount(10),
                back("s", "BLUE", 100, "A/b"),
            ],
        )
        .paper(),
        refund("R", "B", 100, "2026-12-31"),
        refund("S", "B", 100, "2027-01-01"),
    ]);
    let red = "計-100 / 不明-100 / 赤 -100円 -1個 / 部1 -100円 -1個 / 割引-10";
    let blue = "計-100 / 不明-100 / 青 -100円 -1個 / 部2 -100円 -1個";
    assert_eq!(shop.totals("2026-12-31"), red);
    assert_eq!(shop.totals("2027-01-01"), format!("{blue} / 仮1件"));
    shop.moved_on("B", "2026-12-30");
    assert_eq!(shop.totals("2026-12-30"), red);
    assert_eq!(shop.totals("2026-12-31"), blue);
}

// ---- SPEC-REG-D7

#[test]
fn test_register_sales_req203_answer_is_all_or_nothing() {
    // REQ-203 / SPEC-REG-D7: 写しの書込みが失敗したら、答えも取消も残らない
    let mut shop = Shop::with(vec![red(100)]);
    let everything = |shop: &Shop| {
        let answers = dump(&shop.conn, "SELECT * FROM store_answers");
        (answers, Shop::copies(&shop.conn))
    };
    let stop_at = |shop: &Shop, product: &str| {
        shop.conn
            .execute_batch(&format!(
                "CREATE TEMP TRIGGER stop BEFORE INSERT ON sale_moves
                 WHEN NEW.product_code = '{product}' BEGIN SELECT RAISE(ABORT, 'わざと止める'); END;"
            ))
            .unwrap();
    };
    let go = |shop: &Shop| shop.conn.execute_batch("DROP TRIGGER stop").unwrap();

    let before = everything(&shop);
    stop_at(&shop, "青");
    assert!(matches!(
        shop.try_answer("A/a", &[("青", -1)]),
        Err(BizError::DatabaseError(_))
    ));
    assert_eq!(everything(&shop), before);
    go(&shop);
    let answer = shop.try_answer("A/a", &[("青", -1)]).unwrap();
    assert_eq!(shop.stock(), "青-1");

    let before = everything(&shop);
    stop_at(&shop, "赤");
    let stopped = withdraw_answer(&mut shop.conn, answer, &shop.links);
    assert!(matches!(stopped, Err(BizError::DatabaseError(_))));
    assert_eq!(everything(&shop), before);
    go(&shop);
    shop.withdraw("A/a");
    assert_eq!(shop.stock(), "赤-1");
}
