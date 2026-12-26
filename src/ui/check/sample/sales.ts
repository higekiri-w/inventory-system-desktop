import { bills, days, past } from "../../data/sales";
import type { Bill, SaleLine } from "../../data/types";
import { SCENE } from "../../state";

const line = (name: string, n: number, yen: number): SaleLine => ({ name, n, yen });
const bill = (
  when: string,
  no: number,
  pay: string,
  lines: SaleLine[],
  o?: Partial<Bill>,
): Bill => ({
  when,
  no,
  pay,
  lines,
  ask: null,
  answer: null,
  item: null,
  ...o,
});
const list0: Bill[] =
  SCENE === "empty"
    ? []
    : [
        bill("14時05分", 1049, "現金", [line("はさみ", 1, 1250)]),
        bill("13時41分", 1048, "PayPay", [line("ウール毛糸 紺", 10, 7500)]),
        bill("13時20分", 1047, "現金", [line("ファスナー 30cm 紺", 1, 180)], { ask: "short" }),
        bill("12時48分", 1046, "PayPay", [line("丸ゴム 黒", 4, 440)]),
        bill("11時32分", 1045, "現金", [
          line("かぎ針 3号", 1, 650),
          line("ファスナー 20cm 白", 2, 300),
        ]),
        bill("11時05分", 1044, "現金", [line("", 1, 500)], { ask: "unknown" }),
        bill("10時40分", 1043, "PayPay", [line("綿テープ 2cm 生成り", 3, 660)]),
        bill("10時12分", 1042, "現金", [line("コットン糸 白", 2, 1000)]),
        bill(
          "9時55分",
          1041,
          "支払いなし",
          [line("ファスナー 20cm 紺", -1, -150), line("ファスナー 20cm 白", 1, 150)],
          { kind: "swap", from: "12月19日" },
        ),
      ];
bills.push(...list0);

// 前の日の見本。2025年1月からの金額を、日付から決まる数で作る。日曜は休み
const fixed: Partial<Record<number, number>> = {
  21: 18350,
  19: 22140,
  18: 9870,
  17: 14260,
  16: 11050,
  15: 16480,
  14: 8930,
  12: 24710,
  11: 12300,
  10: 9640,
  9: 13870,
  8: 10220,
  7: 15390,
  5: 21060,
  4: 11780,
  3: 9350,
  2: 12640,
  1: 14900,
};
type Good = [name: string, price: number, n: number];
const ours: Good[] = [
  ["綿テープ 2cm 生成り", 220, 2],
  ["コットン糸 赤", 500, 2],
  ["丸ゴム 黒", 110, 3],
  ["かぎ針 4号", 650, 1],
  ["コットン糸 黒", 500, 2],
  ["ファスナー 30cm 紺", 180, 1],
  ["コットン糸 白", 500, 1],
];
const rest: Good[] = [
  ["ウール毛糸 紺", 750, 4],
  ["はぎれ", 380, 3],
  ["はさみ", 1250, 1],
  ["はぎれ", 300, 2],
  ["ウール毛糸 紺", 750, 2],
];
for (
  const t = new Date(2026, 11, 21);
  SCENE !== "empty" && t.getFullYear() >= 2025;
  t.setDate(t.getDate() - 1)
) {
  if (t.getDay() === 0) continue;
  const [k, y, m, d] = [past.length, t.getFullYear(), t.getMonth() + 1, t.getDate()];
  const now = y === 2026 && m === 12;
  const sum = (now ? fixed[d] : null) ?? 8000 + ((y * 7 + m * 131 + d * 977) % 1700) * 10;
  const back = now && d === 21 ? line("かぎ針 3号", -1, -650) : null; // 返品の見本
  const list: SaleLine[] = [];
  let left = sum - (back?.yen ?? 0);
  const sell = ([name, price, n]: Good) => {
    if (price * n < left) {
      list.push(line(name, n, price * n));
      left -= price * n;
    }
  };
  sell(ours[(k * 2) % ours.length]);
  sell(ours[(k * 2 + 1) % ours.length]);
  for (let n = 0; left > 1500 && n < 18; n++) sell(rest[(n + k) % rest.length]);
  list.push(line("はぎれ", 1, left));
  past.push({
    y,
    m,
    d,
    printed: now && d === 19 ? null : { at: "17時32分", body: null },
    bills: [
      ...(back
        ? [bill("16時50分", 100099, "現金", [back], { kind: "back", from: "12月17日" })]
        : []),
      ...list.map((l, n) =>
        bill(
          `${10 + (n % 8)}時${String((n * 7) % 60).padStart(2, "0")}分`,
          100000 + k * 100 + n,
          n % 3 ? "現金" : "PayPay",
          [l],
        ),
      ),
    ],
  });
}
const mins = (b: Bill) => {
  const [h, m] = (b.when.match(/\d+/g) ?? []).map(Number);
  return h * 60 + m;
};
for (const x of past) x.bills.sort((a, b) => mins(b) - mins(a));
days.push(...past);
for (const x of days) for (const b of x.bills) b.day = x;
