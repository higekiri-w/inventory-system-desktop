//! 合成の会計 13 件と、D-194 の ADR の「決まりから出る結果」の例

use super::*;

/// 店の答え
pub(super) enum Step {
    Line(&'static str, Vec<(&'static str, i64)>),
    Day(&'static str, &'static str),
    Withdraw(&'static str),
}
use Step::{Day, Line, Withdraw};

/// 届いた記録と店の答え、手で計算した結果。期間ごとの和は `Shop::totals` の文
pub(super) struct Story {
    pub name: &'static str,
    pub docs: Vec<RegisterDocument>,
    pub steps: Vec<Step>,
    pub sums: Vec<(&'static str, &'static str)>,
    pub effects: &'static str,
    pub open: &'static str,
}

impl Story {
    pub(super) fn assert(&self, shop: &Shop, when: &str) {
        let name = self.name;
        for (period, want) in &self.sums {
            assert_eq!(shop.totals(period), *want, "{name} {period} {when}");
        }
        assert_eq!(shop.effects(), self.effects, "{name} 在庫 {when}");
        assert_eq!(shop.open(), self.open, "{name} 未決 {when}");
    }
}

impl Shop {
    pub(super) fn step(&mut self, step: &Step) {
        match step {
            Line(target, moves) => self.answer(target, moves),
            Day(sale, day) => self.moved_on(sale, day),
            Withdraw(target) => self.withdraw(target),
        }
    }
}

/// 1 回の読取りで届けて答え、結果を見る。もう一度読んでも同じ
fn tell(story: &Story) -> Shop {
    let mut shop = Shop::with(story.docs.clone());
    for step in &story.steps {
        shop.step(step);
    }
    story.assert(&shop, "");
    shop.read(story.docs.clone());
    story.assert(&shop, "読み直した後");
    shop
}

fn story(name: &'static str, docs: Vec<RegisterDocument>) -> Story {
    Story {
        name,
        docs: paid(docs),
        steps: Vec::new(),
        sums: Vec::new(),
        effects: "",
        open: "",
    }
}

/// 端末の時刻（UTC）を持つオフラインの支払い
fn offline(id: &str, sale: &str, yen: i64, day: &str, device_at: &str) -> RegisterDocument {
    pay(id, sale, yen, day).offline(some(device_at))
}

pub(super) fn synthetic() -> Vec<Story> {
    let exchange = |zero: Option<RegisterDocument>| {
        let mut docs = vec![
            sale("S", "2026-12-22", vec![out("s1", "RED", 500)]),
            pay("P1", "S", 500, "2026-12-22"),
            sale(
                "X",
                "2026-12-23",
                vec![out("x1", "BLUE", 500), back("r1", "RED", 500, "S/s1")],
            ),
        ];
        docs.extend(zero);
        Story {
            sums: vec![
                (
                    "2026-12-22",
                    "計500 / 現金+500 / 赤 500円 1個 / 部1 500円 1個",
                ),
                (
                    "2026-12-23",
                    "計0 / 赤 -500円 -1個 / 青 500円 1個 / 部1 -500円 -1個 / 部2 500円 1個",
                ),
            ],
            effects: "S 赤-1 12-22 [s1] / X 赤+1 12-23 [r1] / X 青-1 12-23 [x1]",
            ..story("支払いの行が無いか 0 円の、同額の交換", docs)
        }
    };
    vec![
        Story {
            sums: vec![
                (
                    "2026-12-31",
                    "計100 / 現金+100 / 赤 100円 1個 / 部1 100円 1個 / 仮1件",
                ),
                ("2027-01", "計0"),
            ],
            effects: "O1 赤-1 12-29~01-01 [a]",
            ..story(
                "オフラインの現金が年をまたいで届く",
                vec![
                    sale("O1", "2027-01-01", vec![out("a", "RED", 100)])
                        .with_sale(|sale| sale.completed_at = some("2026-12-31T15:01:00Z")),
                    offline("P1", "O1", 100, "2027-01-01", "2026-12-31T14:50:00Z"),
                ],
            )
        },
        Story {
            sums: vec![
                (
                    "2026-12-22",
                    "計300 / 現金+300 / 赤 300円 3個 / 部1 300円 3個 / 仮1件",
                ),
                ("2027-12", "計0"),
            ],
            effects: "O1 赤-3 12-19~12-22 [a]",
            ..story(
                "端末の時計が 1 年進んでいる",
                vec![
                    sale("O1", "2026-12-22", vec![out("a", "RED", 300).count("3")]),
                    offline("P1", "O1", 300, "2026-12-22", "2027-12-22T02:00:00Z"),
                ],
            )
        },
        Story {
            sums: vec![
                (
                    "2026-12-22",
                    "計200 / 現金+120 / 商品券+80 / 赤 200円 2個 / 部1 200円 2個 / 仮1件",
                ),
                ("2026-12-23", "計0"),
            ],
            effects: "O1 赤-2 12-20~12-23 [a]",
            ..story(
                "オフラインで支払い 2 つ、日をまたぐ",
                vec![
                    sale("O1", "2026-12-23", vec![out("a", "RED", 200).count("2")]),
                    offline("P1", "O1", 120, "2026-12-23", "2026-12-22T14:59:50Z"),
                    offline("P2", "O1", 80, "2026-12-23", "2026-12-22T15:00:05Z")
                        .method(Some(PaymentMethod::Voucher)),
                ],
            )
        },
        Story {
            sums: vec![
                (
                    "2026-12-22",
                    "計200 / 現金+200 / 赤 200円 2個 / 部1 200円 2個 / 仮1件",
                ),
                ("2026-12-23", "計0"),
            ],
            effects: "O1 赤-2 12-20~12-23 [a]",
            ..story(
                "オフラインで支払い 2 つ、片方に端末の時刻が無い",
                vec![
                    sale("O1", "2026-12-23", vec![out("a", "RED", 200).count("2")]),
                    offline("P1", "O1", 120, "2026-12-23", "2026-12-22T09:00:00Z"),
                    offline("P2", "O1", 80, "2026-12-23", ""),
                ],
            )
        },
        exchange(None),
        exchange(Some(pay("P0", "X", 0, "2026-12-23"))),
        Story {
            sums: vec![
                ("2026-12-30", "計700 / 現金+700 / 赤 700円 1個 / 部1 700円 1個"),
                (
                    "2026-12-31",
                    "計-200 / 不明-200 / 赤 -700円 -1個 / 青 500円 1個 / 部1 -700円 -1個 / 部2 500円 1個",
                ),
                ("2027-01", "計0"),
            ],
            effects: "S 赤-1 12-30 [s1] / X 赤+1 12-31 [r1] / X 青-1 12-31 [x1]",
            ..story(
                "安い品へ交換し、年内に作った差額の返金が翌年に成立",
                vec![
                    sale("S", "2026-12-30", vec![out("s1", "RED", 700)]),
                    pay("P1", "S", 700, "2026-12-30"),
                    sale(
                        "X",
                        "2026-12-31",
                        vec![out("x1", "BLUE", 500), back("r1", "RED", 700, "S/s1")],
                    ),
                    refund("F1", "X", 200, "2026-12-31").pending(),
                    refund("F1", "X", 200, "2026-12-31").updated("2027-01-01", 13),
                    refund("F1", "X", 200, "2026-12-31").updated("2027-01-03", 13),
                ],
            )
        },
        Story {
            sums: vec![
                ("2026-12-22", "計500 / 現金+500 / 赤 500円 1個 / 部1 500円 1個"),
                (
                    "2026-12-23",
                    "計200 / 現金+200 / 赤 -500円 -1個 / 青 700円 1個 / 部1 -500円 -1個 / 部2 700円 1個",
                ),
            ],
            effects: "S 赤-1 12-22 [s1] / X 赤+1 12-23 [r1] / X 青-1 12-23 [x1]",
            ..story(
                "高い品へ交換し、差額だけ受け取る",
                vec![
                    sale("S", "2026-12-22", vec![out("s1", "RED", 500)]),
                    pay("P1", "S", 500, "2026-12-22"),
                    sale(
                        "X",
                        "2026-12-23",
                        vec![out("x1", "BLUE", 700), back("r1", "RED", 500, "S/s1")],
                    ),
                    pay("P2", "X", 200, "2026-12-23"),
                ],
            )
        },
        Story {
            sums: vec![(
                "2026-12-22",
                "計60 / 不明-40 / 現金+100 / ? -40円 / 赤 100円 1個 / 部? -40円 / 部1 100円 1個",
            )],
            effects: "S 赤-1 12-22 [s1]",
            ..story(
                "金額だけの部分返金 2 件と、処理中の 1 件",
                vec![
                    sale("S", D, vec![out("s1", "RED", 100)]),
                    pay("P1", "S", 100, D),
                    sale("B1", D, vec![back("b1", "", 20, "S")]),
                    sale("B2", D, vec![back("b2", "", 20, "S")]),
                    sale("B3", D, vec![back("b3", "", 20, "S")]),
                    refund("F1", "B1", 20, D),
                    refund("F2", "B2", 20, D),
                    refund("F3", "B3", 20, D).pending(),
                ],
            )
        },
        Story {
            sums: vec![
                ("2026-12-22", "計300 / 現金+300 / 赤 300円 3個 / 部1 300円 3個"),
                ("2026-12-23", "計-100 / 不明-100 / 赤 -100円 -1個 / 部1 -100円 -1個"),
            ],
            effects: "B 赤+1 12-23 [b1] / S 赤-3 12-22 [s1]",
            ..story(
                "3 個のうち 1 個だけ返品",
                vec![
                    sale("S", "2026-12-22", vec![out("s1", "RED", 300).count("3")]),
                    pay("P1", "S", 300, "2026-12-22"),
                    sale("B", "2026-12-23", vec![back("b1", "RED", 100, "S/s1")]),
                    refund("F1", "B", 100, "2026-12-23"),
                ],
            )
        },
        Story {
            sums: vec![("2026-12-22", "計0 / 不明-200 / 現金+200")],
            effects: "B 赤+2 12-22 [b1] / B2 赤+1 12-22 [b2] / S 赤-2 12-22 [s1]",
            ..story(
                "返品の合計が売った数を超える",
                vec![
                    sale("S", D, vec![out("s1", "RED", 200).count("2")]),
                    pay("P1", "S", 200, D),
                    sale("B", D, vec![back("b1", "RED", 200, "S/s1").count("2")]),
                    sale("B2", D, vec![back("b2", "RED", 100, "S/s1")]),
                    refund("F1", "B", 200, D),
                ],
            )
        },
        Story {
            sums: vec![
                (
                    "2026-12",
                    "計180 / 現金+180 / 赤 108円 1個 / 青 72円 1個 / 部1 108円 1個 / 部2 72円 1個 / 割引20",
                ),
                ("2027-01", "計100 / 現金+100 / 赤 100円 1個 / 部1 100円 1個"),
            ],
            effects: "A 赤-1 01-01 [a1] / D 赤-1 12-31 [d1] / D 青-1 12-31 [d2]",
            ..story(
                "登録済みの割引と、値段の調整",
                vec![
                    sale(
                        "D",
                        "2026-12-31",
                        vec![
                            out("d1", "RED", 108).discount(12),
                            out("d2", "BLUE", 72).discount(8),
                        ],
                    )
                    .with_sale(|sale| sale.completed_at = some("2026-12-31T14:30:00Z")),
                    pay("P1", "D", 180, "2026-12-31"),
                    sale("A", "2027-01-01", vec![out("a1", "RED", 100)])
                        .with_sale(|sale| sale.completed_at = some("2026-12-31T15:30:00Z")),
                    pay("P2", "A", 100, "2027-01-01"),
                ],
            )
        },
        Story {
            sums: vec![(
                "2026-12-22",
                "計1154 / 不明-150 / 現金+1304 / 生地 1154円 129cm 不明2 / 部3 1154円 129cm 不明2",
            )],
            effects: "S 生地-179 12-22 [s1,s2] / X 生地+50 12-22 [r1,x1]",
            open: "S/s3 QuantityMismatch 12-22 / S/s4 QuantityMismatch 12-22",
            ..story(
                "長さの数量の書き方",
                vec![
                    sale(
                        "S",
                        D,
                        vec![
                            out("s1", "CLOTH", 450).meter("1.5"),
                            out("s2", "CLOTH", 87).meter("0.29"),
                            out("s3", "CLOTH", 467).meter("1.555"),
                            out("s4", "CLOTH", 300),
                        ],
                    ),
                    pay("P1", "S", 1304, D),
                    sale(
                        "X",
                        D,
                        vec![
                            out("x1", "CLOTH", 300).meter("1.0"),
                            back("r1", "CLOTH", 450, "S/s1").meter("1.5"),
                        ],
                    ),
                    refund("F1", "X", 150, D),
                ],
            )
        },
    ]
}

#[test]
fn test_register_sales_req401_synthetic_cases() {
    // REQ-401 / SPEC-REG-D1〜D6: 会計の種類ごとの、額・内訳・動いた数・決まらない行・日の幅
    let stories = synthetic();
    assert_eq!(stories.len(), 13);
    for story in &stories {
        tell(story);
    }
    // 後から届いた会計も、店が日を答えれば、その日に決まる
    for (index, methods) in [(2, "現金+120 / 商品券+80"), (3, "現金+200")] {
        let mut shop = tell(&stories[index]);
        shop.moved_on("O1", "2026-12-21");
        let want = format!("計200 / {methods} / 赤 200円 2個 / 部1 200円 2個");
        assert_eq!(shop.totals("2026-12-21"), want);
        assert_eq!(shop.totals("2026-12-22"), "計0");
        assert_eq!(shop.effects(), "O1 赤-2 12-21 [a]");
    }
}

// ---- ADR の例。番号は ADR の X の番号

fn x10() -> Story {
    Story {
        sums: vec![(
            "2026-12-22",
            "計100 / 現金+100 / 赤 100円 1個 / 部1 100円 1個",
        )],
        effects: "A 赤-1 12-22 [a]",
        ..story(
            "X10",
            vec![
                sale("A", D, vec![out("a", "RED", 100)]),
                pay("P", "A", 100, D),
            ],
        )
    }
}

#[test]
fn test_register_sales_req401_x10() {
    // REQ-401 / SPEC-SQ-D4: 完了額がその日に 1 回入り、対応する品が 1 個だけ減る
    tell(&x10());
}

fn x14() -> Story {
    Story {
        sums: vec![(
            "2026-12-22",
            "計200 / 不明+200 / 赤 200円 2個 / 部1 200円 2個",
        )],
        effects: "A 赤-2 12-22 [a]",
        ..story(
            "X14",
            vec![
                sale("A", D, vec![out("a", "RED", 100)]).open(),
                sale("B", D, vec![out("b", "BLUE", 80)]).open(),
                sale("A", D, vec![out("a", "RED", 200).count("2")]).updated(D, 14),
                sale("B", D, vec![out("b", "BLUE", 80)])
                    .canceled()
                    .updated(D, 14),
            ],
        )
    }
}

#[test]
fn test_register_sales_req401_x14() {
    // REQ-401 / SPEC-SQ-D4: 保留と取消では金額も数量も動かず、完了だけが一度効く
    let story = x14();
    let mut shop = Shop::with(story.docs[..2].to_vec());
    assert_eq!(shop.state(), ["計0", "", ""]);
    shop.read(story.docs[2..].to_vec());
    story.assert(&shop, "保留の後の完了と取消");
    // 完了だけ見える場合
    story.assert(&Shop::with(vec![story.docs[2].clone()]), "完了だけ");
    tell(&story);
}

fn x15() -> Story {
    Story {
        sums: vec![
            (
                "2026-12-22",
                "計100 / 不明+100 / 赤 100円 1個 / 部1 100円 1個",
            ),
            (
                "2026-12-23",
                "計-100 / 不明-100 / 赤 -100円 -1個 / 部1 -100円 -1個",
            ),
        ],
        effects: "A 赤-1 12-22 [a] / B 赤+1 12-23 [r]",
        ..story(
            "X15",
            vec![
                sale("A", D, vec![out("a", "RED", 100)]),
                sale("B", "2026-12-23", vec![back("r", "RED", 100, "A/a")]),
                refund("R", "B", 100, "2026-12-23"),
                sale("A", D, vec![out("a", "RED", 100)]).updated("2026-12-23", 15),
                sale("A", D, vec![out("a", "RED", 100)]).updated("2026-12-23", 16),
            ],
        )
    }
}

#[test]
fn test_register_sales_req401_x15() {
    // REQ-401・REQ-202 / SPEC-SQ-D4・D8: 受取と返金は各 1 回。元の会計の更新が 2 回届いても重ねない
    let story = x15();
    let mut shop = Shop::new();
    for doc in &story.docs {
        shop.read(vec![doc.clone()]);
    }
    story.assert(&shop, "1 件ずつ");
    tell(&story);
}

fn x16_amount_only() -> Story {
    Story {
        sums: vec![(
            "2026-12-22",
            "計80 / 不明+100-20 / ? -20円 / 赤 100円 1個 / 部? -20円 / 部1 100円 1個",
        )],
        effects: "A 赤-1 12-22 [a]",
        ..story(
            "X16 金額だけの返金",
            vec![
                sale("A", D, vec![out("a", "RED", 100)]),
                sale("B", D, vec![back("r", "", 20, "A")]),
                refund("R", "B", 20, D).pending(),
                refund("R", "B", 20, D).updated(D, 14),
            ],
        )
    }
}

fn x16_next_year() -> Story {
    Story {
        sums: vec![
            (
                "2026-12-30",
                "計100 / 不明+100 / 赤 100円 1個 / 部1 100円 1個",
            ),
            ("2026-12-31", "計0"),
            (
                "2027-01-01",
                "計-100 / 不明-100 / 赤 -100円 -1個 / 部1 -100円 -1個",
            ),
        ],
        effects: "A 赤-1 12-30 [a] / B 赤+1 12-31 [r]",
        ..story(
            "X16 品の返品と、翌年の返金",
            vec![
                sale("A", "2026-12-30", vec![out("a", "RED", 100)]),
                sale("B", "2026-12-31", vec![back("r", "RED", 100, "A/a")]),
                refund("R", "B", 100, "2027-01-01"),
            ],
        )
    }
}

#[test]
fn test_register_sales_req401_x16() {
    // REQ-401・REQ-202 / SPEC-SQ-D4・D8: 返金は成立したときだけ引き、古い状態に戻さない
    let story = x16_amount_only();
    let kept = "計100 / 不明+100 / 赤 100円 1個 / 部1 100円 1個";
    let settled = refund("R", "B", 20, D).updated(D, 14);
    for (end, want) in [(settled.clone(), story.sums[0].1), (settled.failed(), kept)] {
        let mut shop = Shop::with(story.docs[..3].to_vec());
        assert_eq!(shop.state(), [kept, "A 赤-1 12-22 [a]", ""]);
        shop.read(vec![end]);
        shop.read(vec![story.docs[2].clone()]); // 古い応答
        assert_eq!(shop.state(), [want, "A 赤-1 12-22 [a]", ""]);
    }
    tell(&story);
    tell(&x16_next_year());
}

fn x19() -> Story {
    let gift = |method| pay("P2", "A", 100, D).method(method);
    Story {
        sums: vec![(
            "2026-12-22",
            "計200 / 現金+100 / 商品券+100 / 赤 200円 1個 / 部1 200円 1個",
        )],
        effects: "A 赤-1 12-22 [a]",
        ..story(
            "X19",
            vec![
                sale("A", D, vec![out("a", "RED", 200)]),
                pay("P1", "A", 100, D),
                gift(None),
                gift(Some(PaymentMethod::Voucher)),
            ],
        )
    }
}

#[test]
fn test_register_sales_req401_x19() {
    // REQ-401 / SPEC-SQ-D4: 同じ版の再取得で支払方法が分かれば、支払別だけが替わる。品を重ねて引かない
    let story = x19();
    let products = "赤 200円 1個 / 部1 200円 1個";
    let mut shop = Shop::with(story.docs[..2].to_vec());
    assert_eq!(
        shop.totals(D),
        format!("計200 / 不明+100 / 現金+100 / {products} / 仮1件")
    );
    shop.read(vec![story.docs[2].clone()]);
    assert_eq!(
        shop.totals(D),
        format!("計200 / 不明+100 / 現金+100 / {products}")
    );
    shop.read(vec![story.docs[3].clone()]);
    story.assert(&shop, "商品券と判明");
    tell(&story);
}

fn x20() -> Story {
    Story {
        sums: vec![(
            "2026-12-22",
            "計198 / 不明+218-20 / ? -20円 / 赤 110円 1個 / 青 108円 1個 / 部? -20円 / 部1 110円 1個 / 部2 108円 1個",
        )],
        effects: "A 赤-1 12-22 [a] / A 青-1 12-22 [b]",
        ..story(
            "X20",
            vec![
                sale("A", D, vec![out("a", "RED", 110), out("b", "BLUE", 108)]),
                sale("B", D, vec![back("r", "", 20, "A")]),
                refund("R", "B", 20, D),
            ],
        )
    }
}

#[test]
fn test_register_sales_req401_x20() {
    // REQ-401 / SPEC-SQ-D4: 税込の 218 円から 20 円だけを引く。内税を足し直さず、品も増えない
    tell(&x20());
}

fn x21() -> Story {
    Story {
        sums: vec![(
            "2026-12-22",
            "計900 / 不明+900 / 生地 900円 150cm / 部3 900円 150cm",
        )],
        effects: "A 生地-150 12-22 [a]",
        ..story(
            "X21",
            vec![sale("A", D, vec![out("a", "CLOTH", 900).meter("1.5")])],
        )
    }
}

#[test]
fn test_register_sales_req401_x21() {
    // REQ-401 / SPEC-SQ-D5・SPEC-UNIT-D3: 1.5 m の販売で 150 cm 減る
    tell(&x21());
}

fn x22() -> Story {
    Story {
        steps: vec![
            Line("A/a", vec![("生地", -155)]),
            Line("A/b", vec![("赤", -1)]),
            Line("A/c", vec![("赤", -1)]),
            Line("A/d", vec![("生地", -100)]),
        ],
        sums: vec![(
            "2026-12-22",
            "計1000 / 不明+1000 / 生地 500円 255cm / 赤 500円 2個 / 部1 500円 2個 / 部3 500円 255cm",
        )],
        effects: "A 生地-255 12-22 [a,d] / A 赤-2 12-22 [b,c]",
        ..story(
            "X22",
            vec![sale(
                "A",
                D,
                vec![
                    out("a", "CLOTH", 100).meter("1.555"),
                    out("b", "RED", 200).count("1.5"),
                    out("c", "RED", 300).meter("1"),
                    out("d", "CLOTH", 400),
                ],
            )],
        )
    }
}

#[test]
fn test_register_sales_req401_x22() {
    // REQ-401 / SPEC-SQ-D5・SPEC-UNIT-D2: 端数も、整数 1 の単位違いも丸めずに保留し、店が元の行で確かめる
    let story = x22();
    let mut shop = Shop::with(story.docs.clone());
    assert_eq!(
        shop.state(),
        [
            "計1000 / 不明+1000 / 生地 500円 不明2 / 赤 500円 不明2 / 部1 500円 不明2 / 部3 500円 不明2",
            "",
            "A/a QuantityMismatch 12-22 / A/b QuantityMismatch 12-22 / A/c QuantityMismatch 12-22 / A/d QuantityMismatch 12-22"
        ]
    );
    for step in &story.steps {
        shop.step(step);
    }
    story.assert(&shop, "店の答え");
    // 売った後に商品の単位を替えても、確かめた行の結論は変わらない
    shop.conn
        .execute(
            "UPDATE products SET stock_unit = 'hon' WHERE product_code = '赤'",
            [],
        )
        .unwrap();
    shop.read(vec![story.docs[0].clone().updated(D, 15)]);
    story.assert(&shop, "単位を替えた後");
}

fn x31() -> Story {
    Story {
        steps: vec![Day("A", "2026-12-31")],
        sums: vec![
            (
                "2026-12-31",
                "計100 / 現金+100 / 赤 100円 1個 / 部1 100円 1個",
            ),
            ("2027-01", "計0"),
        ],
        effects: "A 赤-1 12-31 [a]",
        ..story(
            "X31",
            vec![
                sale("A", "2027-01-01", vec![out("a", "RED", 100)]),
                offline("P", "A", 100, "2027-01-01", "2026-12-31T15:05:00Z"),
            ],
        )
    }
}

#[test]
fn test_register_sales_req401_x31() {
    // REQ-401・REQ-205 / SPEC-REG-D5: 端末の時計では年末を確定しない。幅は 12/29〜1/1 で、店の答えでその日だけになる
    let story = x31();
    let sold = "計100 / 現金+100 / 赤 100円 1個 / 部1 100円 1個";
    let late = "計100 / 現金+100 / 赤 100円 1個 / 部1 100円 1個 / 仮1件";
    let none = "計0";
    for (device_at, december, january) in [
        ("", none, late),                     // 時刻なし
        ("2026-12-31T15:05:00Z", none, late), // 23 時 55 分の会計を 0 時 5 分と記した
        ("2026-12-31T14:55:00Z", late, none),
    ] {
        let payment = offline("P", "A", 100, "2027-01-01", device_at);
        let mut shop = Shop::with(vec![story.docs[0].clone(), payment.clone()]);
        assert_eq!(shop.effects(), "A 赤-1 12-29~01-01 [a]", "{device_at}");
        assert_eq!(shop.totals("2026-12"), december, "{device_at}");
        assert_eq!(shop.totals("2027-01"), january, "{device_at}");
        for (day, effect, december, january) in [
            ("2026-12-31", "A 赤-1 12-31 [a]", sold, none),
            ("2027-01-01", "A 赤-1 01-01 [a]", none, sold),
        ] {
            shop.moved_on("A", day);
            shop.read(vec![payment.clone()]); // 再取得でも訂正を保つ
            assert_eq!(shop.effects(), effect, "{device_at}");
            assert_eq!(shop.totals("2026-12"), december, "{device_at} {day}");
            assert_eq!(shop.totals("2027-01"), january, "{device_at} {day}");
        }
    }
    tell(&story);
    // つながったままの会計は、初めから 1 日
    let online = Shop::with(vec![story.docs[0].clone()]);
    assert_eq!(online.effects(), "A 赤-1 01-01 [a]");
}

fn x40() -> Story {
    Story {
        steps: vec![
            Line("A/a", vec![("赤", -1)]),
            Line("A/a", vec![("青", -1)]),
            Withdraw("A/a"),
        ],
        sums: vec![(
            "2026-12-22",
            "計100 / 不明+100 / 赤 100円 1個 / 部1 100円 1個",
        )],
        effects: "A 赤-1 12-22 [a]",
        ..story("X40", vec![sale("A", D, vec![out("a", "", 100)])])
    }
}

#[test]
fn test_register_sales_req203_x40() {
    // REQ-203 / SPEC-SQ-D5・SPEC-REG-D7: 結ぶ、替える、取り消すで、額は変わらず品だけが元に戻る
    let story = x40();
    let mut shop = Shop::with(story.docs.clone());
    let untied = [
        "計100 / 不明+100 / ? 100円 不明1 / 部? 100円 不明1",
        "",
        "A/a UnknownItem 12-22",
    ];
    assert_eq!(shop.state(), untied);
    shop.step(&story.steps[0]);
    story.assert(&shop, "赤");
    shop.step(&story.steps[1]);
    assert_eq!(
        shop.state(),
        [
            "計100 / 不明+100 / 青 100円 1個 / 部2 100円 1個",
            "A 青-1 12-22 [a]",
            ""
        ]
    );
    shop.step(&story.steps[2]);
    story.assert(&shop, "青を取り消した後");
    shop.withdraw("A/a");
    assert_eq!(shop.state(), untied);
}

fn x42() -> Story {
    Story {
        steps: vec![Line("A/a", vec![("赤", -1)])],
        sums: vec![(
            "2026-12-22",
            "計80 / 不明+100-20 / ? -20円 / 赤 100円 1個 / 部? -20円 / 部1 100円 1個",
        )],
        effects: "A 赤-1 12-22 [a]",
        ..story(
            "X42",
            vec![
                sale("A", D, vec![out("a", "", 100)]),
                sale("B", D, vec![back("r", "", 20, "A")]),
                refund("R", "B", 20, D),
                sale("A", D, vec![out("a", "", 100)]).updated(D, 15),
            ],
        )
    }
}

#[test]
fn test_register_sales_req203_x42() {
    // REQ-203 / SPEC-SQ-D5: 結んだ後に返金があり、元の会計を読み直しても、対応は残り品は戻らない
    let story = x42();
    let mut shop = Shop::with(story.docs[..1].to_vec());
    shop.step(&story.steps[0]);
    shop.read(story.docs[1..].to_vec());
    story.assert(&shop, "答えた後の返金と読み直し");
}

fn x43() -> Story {
    Story {
        sums: vec![(
            "2026-12-22",
            "計60 / 不明+100-40 / ? -40円 / 赤 100円 1個 / 部? -40円 / 部1 100円 1個",
        )],
        effects: "A 赤-1 12-22 [a]",
        ..story(
            "X43",
            vec![
                sale("A", D, vec![out("a", "RED", 100)]),
                sale("B", D, vec![back("r", "", 20, "A")]),
                refund("R", "B", 20, D),
                sale("C", D, vec![back("r", "", 20, "A")]),
                refund("S", "C", 20, D),
            ],
        )
    }
}

#[test]
fn test_register_sales_req401_x43() {
    // REQ-401 / SPEC-SQ-D4・D8: 別の返金 2 件で 40 円。金額だけの行の 1 を個数にしない
    tell(&x43());
}

fn x44() -> Story {
    Story {
        steps: vec![Line("A/a", vec![])],
        sums: vec![(
            "2026-12-22",
            "計3000 / 不明+3000 / ? 2000円 不明1 / 赤 1000円 1個 / 部? 2000円 不明1 / 部1 1000円 1個",
        )],
        effects: "B 赤-1 12-22 [b]",
        open: "C/c UnknownItem 12-22",
        ..story(
            "X44",
            vec![
                sale("A", D, vec![out("a", "RED", 1000)]),
                sale("B", D, vec![out("b", "RED", 1000)]),
                sale("C", D, vec![out("c", "", 1000)]),
                sale("A", D, vec![out("a", "RED", 1000)]).updated(D, 18),
            ],
        )
    }
}

#[test]
fn test_register_sales_req203_x44() {
    // REQ-203 / SPEC-SQ-D5: 先払いは品を動かさず、不明な行だけを示す。どちら向きにも直せ、再取得で誤りに戻らない
    let mut shop = tell(&x44());
    shop.answer("A/a", &[("赤", -1)]);
    assert_eq!(shop.effects(), "A 赤-1 12-22 [a] / B 赤-1 12-22 [b]");
    assert_eq!(shop.open(), "C/c UnknownItem 12-22");
    shop.answer("C/c", &[]);
    assert_eq!(
        shop.state(),
        [
            "計3000 / 不明+3000 / ? 1000円 / 赤 2000円 2個 / 部? 1000円 / 部1 2000円 2個",
            "A 赤-1 12-22 [a] / B 赤-1 12-22 [b]",
            ""
        ]
    );
}

fn x45() -> Story {
    Story {
        steps: vec![Line("A/a", vec![])],
        sums: vec![
            ("2026-12-20", "計1000 / 不明+1000 / ? 1000円 / 部? 1000円"),
            ("2026-12-28", "計80 / 不明+80 / 青 80円 1個 / 部2 80円 1個"),
        ],
        effects: "B 青-1 12-28 [b]",
        ..story(
            "X45",
            vec![
                sale("A", "2026-12-20", vec![out("a", "RED", 1000)]),
                sale("B", "2026-12-28", vec![out("b", "BLUE", 80)]),
            ],
        )
    }
}

#[test]
fn test_register_sales_req401_x45() {
    // REQ-401 / SPEC-SQ-D5: 先払いは受けた日に額だけが入る。店の在庫から売って預かる品は、会計の日に 1 回だけ引く
    tell(&x45());
}

fn x49() -> Story {
    Story {
        steps: vec![Line("A/a", vec![("青", -1)])],
        sums: vec![(
            "2026-12-22",
            "計100 / 不明+100 / 青 100円 1個 / 部2 100円 1個",
        )],
        effects: "A 青-1 12-22 [a]",
        ..story("X49", vec![sale("A", D, vec![out("a", "RED", 100)])])
    }
}

#[test]
fn test_register_sales_req203_x49() {
    // REQ-203 / SPEC-SQ-D5: 赤と打って青を渡した行を付け替えると、額は同じで青だけが減る
    tell(&x49());
}

fn x50() -> Story {
    Story {
        steps: vec![Line("A/a", vec![("青", -1)])],
        sums: vec![
            (
                "2026-12-22",
                "計100 / 不明+100 / 青 100円 1個 / 部2 100円 1個",
            ),
            ("2026-12-23", "計0"),
        ],
        effects: "A 青-1 12-22 [a]",
        ..story(
            "X50",
            vec![
                sale("A", D, vec![out("a", "RED", 100)]),
                sale(
                    "X",
                    "2026-12-23",
                    vec![out("b", "BLUE", 100), back("r", "RED", 100, "A/a")],
                ),
            ],
        )
    }
}

#[test]
fn test_register_sales_req203_x50() {
    // REQ-203・REQ-202 / SPEC-SQ-D8: アプリとレジの両方で直しても、渡した青 1 個だけが効く
    let story = x50();
    let mut answered_first = Shop::with(story.docs[..1].to_vec());
    answered_first.step(&story.steps[0]);
    answered_first.read(story.docs[1..].to_vec());
    story.assert(&answered_first, "答えが先");
    tell(&story);
}

fn x51() -> Story {
    Story {
        steps: vec![Line("A/a", vec![("青", -1)])],
        sums: vec![
            (
                "2026-12-22",
                "計100 / 不明+100 / 青 100円 1個 / 部2 100円 1個",
            ),
            (
                "2026-12-23",
                "計-100 / 不明-100 / 青 -100円 -1個 / 部2 -100円 -1個",
            ),
        ],
        effects: "A 青-1 12-22 [a] / B 青+1 12-23 [r]",
        ..story(
            "X51",
            vec![
                sale("A", D, vec![out("a", "RED", 100)]),
                sale("B", "2026-12-23", vec![back("r", "RED", 100, "A/a")]),
                refund("R", "B", 100, "2026-12-23"),
            ],
        )
    }
}

#[test]
fn test_register_sales_req202_x51() {
    // REQ-202 / SPEC-SQ-D8: 元の行を直せば、その行の返品も同じ品で戻る。先払いへ直せば、戻りも無くなる
    let story = x51();
    let mut shop = Shop::with(story.docs[..1].to_vec());
    shop.step(&story.steps[0]);
    shop.read(story.docs[1..].to_vec());
    story.assert(&shop, "答えが先");
    let mut shop = tell(&story);
    shop.answer("A/a", &[]);
    assert_eq!(
        shop.state(),
        ["計0 / 不明+100-100", "", ""],
        "先払いへ直した行の返品"
    );
}

fn x52() -> Story {
    Story {
        sums: vec![
            (
                "2026-12-22",
                "計900 / 不明+900 / 生地 900円 150cm / 部3 900円 150cm",
            ),
            (
                "2026-12-23",
                "計-300 / 不明-300 / 生地 -300円 -50cm / 部3 -300円 -50cm",
            ),
        ],
        effects: "A 生地-150 12-22 [a] / B 生地+50 12-23 [r,s]",
        ..story(
            "X52",
            vec![
                sale("A", D, vec![out("a", "CLOTH", 900).meter("1.5")]),
                sale(
                    "B",
                    "2026-12-23",
                    vec![
                        out("s", "CLOTH", 600).meter("1"),
                        back("r", "CLOTH", 900, "A/a").meter("1.5"),
                    ],
                ),
                refund("R", "B", 300, "2026-12-23"),
            ],
        )
    }
}

#[test]
fn test_register_sales_req202_x52() {
    // REQ-202 / SPEC-SQ-D8: 長さの一部は交換で戻し、差引き 50 cm だけ戻る。行全体の返品は、実際の戻りを店が直せる
    let story = x52();
    let shop = tell(&story);
    assert_eq!(repo::list_moves(&shop.conn, None).unwrap().len(), 3);
    let mut whole = Shop::with(vec![
        story.docs[0].clone(),
        sale(
            "C",
            "2026-12-23",
            vec![back("r", "CLOTH", 900, "A/a").meter("1.5")],
        ),
    ]);
    assert_eq!(whole.stock(), "");
    whole.answer("C/r", &[("生地", 50)]);
    assert_eq!(whole.stock(), "生地-100");
}

fn x53(zero_payment: bool) -> Story {
    let mut docs = vec![
        sale("A", "2026-12-30", vec![out("a", "RED", 500)]),
        sale(
            "B",
            "2026-12-31",
            vec![out("b", "BLUE", 500), back("r", "RED", 500, "A/a")],
        ),
    ];
    docs.extend(zero_payment.then(|| pay("P", "B", 0, "2026-12-31")));
    Story {
        sums: vec![
            (
                "2026-12-30",
                "計500 / 不明+500 / 赤 500円 1個 / 部1 500円 1個",
            ),
            (
                "2026-12-31",
                "計0 / 赤 -500円 -1個 / 青 500円 1個 / 部1 -500円 -1個 / 部2 500円 1個",
            ),
            ("2026-12", "計500 / 不明+500 / 青 500円 1個 / 部2 500円 1個"),
        ],
        effects: "A 赤-1 12-30 [a] / B 赤+1 12-31 [r] / B 青-1 12-31 [b]",
        ..story("X53", docs)
    }
}

#[test]
fn test_register_sales_req202_x53() {
    // REQ-202・REQ-501 / SPEC-SQ-D4・D8: 同額の交換は、元の日を変えず、交換の日の内訳だけを動かす
    tell(&x53(false));
    tell(&x53(true));
}

fn x54_more() -> Story {
    Story {
        sums: vec![
            ("2026-12-22", "計500 / 不明+500 / 赤 500円 1個 / 部1 500円 1個"),
            (
                "2026-12-23",
                "計200 / 不明+200 / 赤 -500円 -1個 / 青 700円 1個 / 部1 -500円 -1個 / 部2 700円 1個",
            ),
        ],
        effects: "A 赤-1 12-22 [a] / B 赤+1 12-23 [r] / B 青-1 12-23 [b]",
        ..story(
            "X54 高い品へ",
            vec![
                sale("A", D, vec![out("a", "RED", 500)]),
                sale(
                    "B",
                    "2026-12-23",
                    vec![out("b", "BLUE", 700), back("r", "RED", 500, "A/a")],
                ),
            ],
        )
    }
}

fn x54_less() -> Story {
    Story {
        sums: vec![
            (
                "2026-12-30",
                "計700 / 不明+700 / 赤 700円 1個 / 部1 700円 1個",
            ),
            (
                "2026-12-31",
                "計0 / 赤 -700円 -1個 / 青 500円 1個 / 部1 -700円 -1個 / 部2 500円 1個 / 差200",
            ),
            ("2027-01-01", "計-200 / 不明-200 / 差-200"),
        ],
        effects: "A 赤-1 12-30 [a] / B 赤+1 12-31 [r] / B 青-1 12-31 [b]",
        ..story(
            "X54 安い品へ",
            vec![
                sale("A", "2026-12-30", vec![out("a", "RED", 700)]),
                sale(
                    "B",
                    "2026-12-31",
                    vec![out("b", "BLUE", 500), back("r", "RED", 700, "A/a")],
                ),
                refund("R", "B", 200, "2027-01-01"),
            ],
        )
    }
}

#[test]
fn test_register_sales_req202_x54() {
    // REQ-202・REQ-501 / SPEC-SQ-D4・D8: 差額だけを受け取る。後日の返金は、返した日の差としてだけ出る
    tell(&x54_more());
    let story = x54_less();
    tell(&story);
    let mut docs = story.docs.clone();
    docs[2] = docs[2].clone().failed();
    let shop = Shop::with(docs);
    assert_eq!(shop.totals("2026-12-31"), story.sums[1].1);
    assert_eq!(shop.totals("2027-01-01"), "計0");
}

fn x55() -> Story {
    Story {
        sums: vec![
            (
                "2026-12-22",
                "計200 / 不明+200 / 赤 200円 2個 / 部1 200円 2個",
            ),
            (
                "2026-12-23",
                "計-100 / 不明-100 / 赤 -100円 -1個 / 部1 -100円 -1個",
            ),
        ],
        effects: "A 赤-2 12-22 [a] / B 赤+1 12-23 [r]",
        ..story(
            "X55",
            vec![
                sale("A", D, vec![out("a", "RED", 200).count("2")]),
                sale("B", "2026-12-23", vec![back("r", "RED", 100, "A/a")]),
                refund("R", "B", 100, "2026-12-23"),
            ],
        )
    }
}

#[test]
fn test_register_sales_req202_x55() {
    // REQ-202 / SPEC-SQ-D8: 品・数・単位が元の行と合う返品は、問わずに 1 回だけ足す
    tell(&x55());
}

fn x58(resumed_yen: i64) -> Story {
    Story {
        sums: vec![(
            "2026-12-22",
            "計120 / 不明+120 / 赤 120円 1個 / 部1 120円 1個",
        )],
        effects: "A 赤-1 12-22 [a]",
        ..story(
            "X58",
            vec![
                sale("A", D, vec![out("a", "RED", 120)]).open(),
                sale("A", D, vec![out("a", "RED", resumed_yen)])
                    .open()
                    .updated(D, 13),
                sale("A", D, vec![out("a", "RED", 120)]).updated(D, 14),
            ],
        )
    }
}

#[test]
fn test_register_sales_req401_x58() {
    // REQ-401 / SPEC-SQ-D4: 保留の値段は効かず、完了した 120 円だけが入る。値札どおりの直しは割引に入らない
    for resumed_yen in [100, 120] {
        tell(&x58(resumed_yen));
    }
}

/// AC2 の例のうち、届く順で結果が変わらないもの。X17 は、全部の順を自分の試験で見る。
/// X19 は新旧が同じ 2 つを後から読んだほうで置き換えるので、順で変わる
pub(super) fn adr_examples() -> Vec<Story> {
    vec![
        x10(),
        x14(),
        x15(),
        x16_amount_only(),
        x16_next_year(),
        x20(),
        x21(),
        x22(),
        x31(),
        x40(),
        x42(),
        x43(),
        x44(),
        x45(),
        x49(),
        x50(),
        x51(),
        x52(),
        x53(false),
        x53(true),
        x54_more(),
        x54_less(),
        x55(),
        x58(100),
        x58(120),
    ]
}
