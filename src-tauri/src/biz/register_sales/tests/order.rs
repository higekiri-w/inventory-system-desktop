//! 届く順と読み直しで結果が変わらないこと（AC3）

use super::examples::{adr_examples, synthetic, Step};
use super::*;
use rand::{rngs::StdRng, seq::SliceRandom, Rng, SeedableRng};

impl Shop {
    /// 答えられるか。行への答えは、その行が届いた後だけ
    fn can_step(&self, step: &Step) -> bool {
        match step {
            Step::Line(target, _) => {
                let (sale, line) = target.split_once('/').unwrap();
                repo::find_line(&self.conn, sale, line).unwrap().is_some()
            }
            Step::Day(sale, _) => repo::find_sale(&self.conn, sale).unwrap().is_some(),
            Step::Withdraw(_) => true,
        }
    }
}

#[test]
fn test_register_sales_req401_order_and_reread() {
    // REQ-401・REQ-202 / SPEC-REG-D1〜D3: 20 通りの順で 1 件ずつ、同じものを 2 回届け、答えを途中で当てても、
    // 手で計算した結果になる。1 件ごとに、部分と全部の求め直しも比べる（`Shop::audit`）
    let mut shop = Shop::new();
    let mut random = StdRng::seed_from_u64(1752);
    for story in synthetic().iter().chain(&adr_examples()) {
        for order in 0..20 {
            shop.clear();
            let mut docs = [story.docs.clone(), story.docs.clone()].concat();
            docs.shuffle(&mut random);
            let mut steps = story.steps.iter().peekable();
            for doc in docs {
                shop.read(vec![doc]);
                while random.gen_bool(0.5) && steps.peek().is_some_and(|step| shop.can_step(step)) {
                    shop.step(steps.next().unwrap());
                }
            }
            for step in steps {
                shop.step(step);
            }
            story.assert(&shop, &format!("{order} 番目の順"));
        }
    }

    // 返品の指す行が a から b へ変わるか、返品の行か元の行が消えたら、同じ行を指すほかの返品も決め直す。
    // どちらの返品も、同じ日の返金で額が引かれる
    let two = || sale("A", D, vec![out("a", "RED", 100), out("b", "BLUE", 100)]);
    let returned = |id: &str, original: &str, hour| {
        sale(id, "2026-12-23", vec![back("r", "RED", 100, original)])
            .with_sale(|sale| sale.completed_at = Some(at("2026-12-23", hour)))
    };
    let refunds = [
        refund("R1", "B", 100, "2026-12-23"),
        refund("R2", "C", 100, "2026-12-23"),
    ];
    let sold = "計200 / 不明+200 / 赤 100円 1個 / 青 100円 1個 / 部1 100円 1個 / 部2 100円 1個";
    let cases = [
        (
            "指す行が a から b へ変わる",
            two(),
            returned("B", "A/b", 13).updated("2026-12-23", 16),
            sold,
            "計-200 / 不明-200 / 赤 -100円 -1個 / 青 -100円 -1個 / 部1 -100円 -1個 / 部2 -100円 -1個",
            "A 赤-1 12-22 [a] / A 青-1 12-22 [b] / B 青+1 12-23 [r] / C 赤+1 12-23 [r]",
            "",
        ),
        (
            "返品の行が消える",
            two(),
            sale("B", "2026-12-23", vec![]).updated("2026-12-23", 16),
            sold,
            "計-200 / 不明-200 / 赤 -100円 -1個 / 部1 -100円 -1個 / 差-100",
            "A 赤-1 12-22 [a] / A 青-1 12-22 [b] / C 赤+1 12-23 [r]",
            "",
        ),
        (
            "元の行が消える",
            two(),
            sale("A", D, vec![out("b", "BLUE", 100)]).updated(D, 16),
            "計100 / 不明+100 / 青 100円 1個 / 部2 100円 1個",
            "計-200 / 不明-200 / 赤 -200円 -2個 / 部1 -200円 -2個",
            "A 青-1 12-22 [b]",
            "B/r OriginalUndecided 12-23 / C/r OriginalUndecided 12-23",
        ),
    ];
    for (name, source, fix, sale_day, return_day, effects, open) in cases {
        println!("{name}");
        let docs = [
            source,
            returned("B", "A/a", 13),
            returned("C", "A/a", 14),
            fix,
        ];
        in_every_order(
            &mut shop,
            &|shop| {
                shop.read(refunds.to_vec());
            },
            &docs,
            &|shop| {
                let mut view = vec![shop.totals(D), shop.totals("2026-12-23")];
                view.extend([shop.effects(), shop.open()]);
                view
            },
            &[sale_day, return_day, effects, open],
        );
    }
    println!("部分と全部を見比べた回数: {}", shop.audits);
}
