// 会計と日報の記録
import { SCENE } from "../state";
import { have } from "../shared";
import { all, moveStock, unmove } from "./goods";
import type { Bill, Day, Item, Move, SaleLine } from "./types";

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
export const bills =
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
export const today: Day = { y: 2026, m: 12, d: 22, bills, printed: null };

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
export const past: Day[] = [];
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
          100000 + k * 10 + n,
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
export const days = [today, ...past];
for (const x of days) for (const b of x.bills) b.day = x;

/** 会計の 1 件を直す。画面は会計へ直接書かず、いつもここを通す */
export const saveBill = (b: Bill, v: Partial<Bill>) => {
  Object.assign(b, v);
};
/** 会計の確かめに答える。答えを替えたら、前の答えで動かした在庫を戻してから動かす */
export function settle(b: Bill, answer: string | null, item?: Item) {
  if (b.moved) {
    const { i, n, ms } = b.moved;
    i.base += n;
    i.moves = i.moves.filter((m) => !ms.includes(m));
  }
  const hit = answer === "item" ? (item ?? null) : null;
  saveBill(b, { moved: null, answer, item: hit, shelf: undefined });
  const i =
    hit ??
    (b.ask === "short" && answer === "shop" ? all().find((x) => x.name === b.lines[0].name) : null);
  if (!i) return;
  const n = b.lines[0].n;
  const m: Move = { w: "今日 売れた", n: -n };
  moveStock(i, m);
  saveBill(b, { moved: { i, n, ms: [m] } });
}
/** 売れた事実は動かさず、棚で見た数に在庫を合わせる */
export function shelve(b: Bill, shelf: number) {
  if (!b.moved) return;
  const { i, n, ms } = b.moved;
  const m: Move = { w: "今日 棚の数に合わせた", n: shelf - have(i) };
  if (m.n) moveStock(i, m);
  saveBill(b, { moved: { i, n: n - m.n, ms: [...ms, m] }, shelf });
}
/** 戻った商品を、売り物にしない */
export function spoil(b: Bill, i: Item, n: number) {
  const m: Move = { w: "今日 廃棄・破損", n };
  moveStock(i, m);
  saveBill(b, { spoil: { i, m } });
}
export function unspoil(b: Bill) {
  if (b.spoil) unmove([[b.spoil.i, b.spoil.m]]);
  saveBill(b, { spoil: null });
}
/** 商品の名を直したら、前の会計の行も同じ商品のまま続ける */
export const renameSold = (was: string, name: string) => {
  for (const x of days)
    for (const b of x.bills) for (const l of b.lines) if (l.name === was) l.name = name;
};

/** 日報を刷った時刻と、刷った中身。月の紙は「年-月」で持つ */
export const monthPrinted: Partial<Record<string, Day["printed"]>> = {};
export const savePrinted = (at: string, x: Day, body: string) => {
  x.printed = { at, body };
};
export const saveMonthPrinted = (at: string, month: string) => {
  monthPrinted[month] = { at };
};

/** 売れ方: この 3 か月に売れた数。知らせる数のおすすめは、2 週間ぶん */
export const paceMemo = new Map<string, number>();
export const pace = (i: Item) => {
  const known = paceMemo.get(i.name);
  if (known !== undefined) return known;
  const from = new Date(2026, 8, 23);
  const n = days
    .filter((x) => new Date(x.y, x.m - 1, x.d) >= from)
    .flatMap((x) => x.bills)
    .flatMap((b) => b.lines)
    .reduce((sum, l) => sum + (l.name === i.name ? l.n : 0), 0);
  paceMemo.set(i.name, n);
  return n;
};
export const daysLeft = (i: Item) => (pace(i) ? Math.floor((have(i) / pace(i)) * 90) : Infinity);
/** 店主が会計で確かめること */
export const sneed = (b: Bill) =>
  b.ask === "unknown" && !(b.answer === "order" || b.answer === "other" || b.item)
    ? "商品が不明"
    : b.ask === "short" && !b.answer
      ? "在庫と合わない"
      : b.ask === "short" && b.answer === "shop" && b.shelf === undefined
        ? "棚の数を見る"
        : "";
