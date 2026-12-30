// 在庫の履歴の見本の返事。前の動き・会計・仕入れを、裏側の行の形にして返す。会計の行は、本物の group にまだ無いので、
// 言葉と会計を sample に持つ。会計から在庫を動かす PR が、本物の group に替えて消す
import type {
  ProductStockUnit,
  StockHistoryGroup,
  StockHistoryQuery,
  StockHistoryRow,
} from "../../../lib/bindings";
import { deliveries } from "../../data/box";
import { UNIT, all, everything, key, msOf, prod } from "../../data/goods";
import { WHAT } from "../../data/hist";
import { days } from "../../data/sales";
import type { Happened, Item, Move } from "../../data/types";
import { BNAME, R2, dkey, have, lword, today, ymd } from "../../shared";
import { SCENE } from "../../state";
import { commands, gone, idOf, reply } from "./back";

type Seed = Pick<Happened, "i" | "day" | "at" | "what" | "b" | "d"> & {
  n: number;
  m?: Move;
  of: object;
};
const oldMoves: Seed[] = deliveries
  .filter((d) => d.day !== "12月22日")
  .flatMap((d) =>
    d.lines.map((l) => ({ i: l.i, day: d.day, at: "", what: "仕入れた", n: l.put, d, of: l })),
  );
/** 新しい順。今の在庫から 1 つずつさかのぼって、その後の在庫を出す */
function events() {
  const out: Seed[] = [];
  for (const i of all())
    for (const m of i.moves) {
      const [day, ...t] = m.w.split(" ");
      if (/^(今日|12月(19|2[0-2])日)$/.test(day))
        out.push({
          ...{ i, day: day === "今日" ? "12月22日" : day, at: "", what: t.join(" ") },
          ...{ n: m.got ?? m.n, m, of: m },
        });
    }
  for (const x of days.filter((y) => y.y === 2026 && y.m * 100 + y.d >= 1123))
    for (const b of x.bills.filter((y) => !y.ask).reverse())
      for (const l of b.lines) {
        const i = prod(l.name);
        const what = b.kind ? `${BNAME[b.kind]}で${lword(b, l)}` : "売れた";
        if (i) out.push({ i, day: `${x.m}月${x.d}日`, at: b.when, what, n: -l.n, b, of: l });
      }
  out.push(...oldMoves.filter((o) => o.d && deliveries.includes(o.d)));
  const now = new Map(all().map((i) => [i, have(i)]));
  return out
    .map((e, k) => ({ ...e, k }))
    .sort(
      (a, b) =>
        dkey(b.day) - dkey(a.day) ||
        Number(b.at === "") - Number(a.at === "") ||
        (b.at > a.at ? 1 : b.at < a.at ? -1 : a.k - b.k),
    )
    .map((e) => {
      const after = now.get(e.i) ?? NaN;
      now.set(e.i, R2(after - (e.m?.n ?? e.n)));
      return row(e, after);
    });
}
type Row = StockHistoryRow & { sample?: Partial<Happened> };
const GROUPS = Object.keys(WHAT) as StockHistoryGroup[];
const unitOf = (i: Item) =>
  (Object.keys(UNIT) as ProductStockUnit[]).find((k) => UNIT[k] === i.unit) ?? "pcs";
function row({ i, day, at, what, n, m, b, d, of }: Seed, after: number): Row {
  const id = idOf(of, m && msOf(i, m));
  const size = i.unit === "m" ? 100 : 1;
  const group = GROUPS.find((g) => WHAT[g] === what);
  const count = group === "adjusted" || group === "stocktaken";
  const stock_unit = unitOf(i);
  const k = dkey(day);
  const date = ymd(2026, Math.floor(k / 100), k % 100);
  const [h = "", min = ""] = at.match(/\d+/g) ?? [];
  const n2 = Math.round(after * size);
  return {
    ...{ group: group ?? ("" as StockHistoryGroup), stock_unit },
    ...{ product_code: key(i), product_name: i.name },
    item: {
      ...{ kind: count ? "count" : "movement", business_date: date },
      saved_at: at ? `${date}T${h.padStart(2, "0")}:${min}:00` : "",
      movement: count ? null : movement(id, Math.round(n * size), n2, group),
      count: count
        ? {
            ...{ id, count_value: n2, change: Math.round(n * size) },
            ...{ stock_unit, stocktake_id: null, source: null },
          }
        : null,
    },
    sample: { what, b, d, ms: m?.ms, ...(group === "transferred" ? { record: id } : {}) },
  };
}
const movement = (
  id: number,
  quantity: number,
  stock_after: number,
  group?: StockHistoryGroup,
) => ({
  ...{ id, product_code: "", movement_type: "receiving" as const, quantity, stock_after },
  reference_type: group === "disposed" ? ("disposal_record" as const) : null,
  ...{ reference_id: id, source: null, note: null, created_at: "" },
});

/** store の場面の、店の記録。去年の日・別の日に書いた行・m の商品・取り消せない記録 */
const lost: Move = { w: "今日 廃棄・破損", n: -9999 };
const fixed: Move = { w: "今日 数を直した", n: 0 };
function store(): Row[] {
  const line = (
    [k, group, n, after]: [number, StockHistoryGroup, number, number],
    date = today(),
    saved = `${date}T14:05:00`,
  ): Row => {
    const i = everything()[k];
    i.key ??= `見本${k}`;
    const m = group === "disposed" ? lost : group === "adjusted" ? fixed : null;
    const id = m ? idOf(m, [[i, m]]) : 900 + k;
    const count = group === "adjusted" || group === "stocktaken";
    const got = movement(id, n, after, group);
    return {
      ...{ group, product_code: i.key, product_name: i.name, stock_unit: unitOf(i) },
      item: {
        ...{ kind: count ? "count" : "movement", business_date: date, saved_at: saved },
        movement: count
          ? null
          : group === "received"
            ? { ...got, reference_type: "receiving_record", reference_id: 1 }
            : got,
        count: count
          ? {
              ...{ id, count_value: after, change: n },
              ...{ stock_unit: unitOf(i), stocktake_id: null, source: null },
            }
          : null,
      },
    };
  };
  const y = +today().slice(0, 4) - 1;
  return [
    line([0, "disposed", -9999, 9999]),
    line([1, "adjusted", 0, 9999]),
    line([14, "stocktaken", 0, 999999]),
    line([14, "received", 999999, 999999], `${y}-12-21`, `${y}-12-22T09:00:00`),
    line([5, "registered", 9999, 9999], `${y}-11-10`),
  ].filter((r) => !gone.has(r.item.movement?.id ?? r.item.count?.id ?? 0));
}
const KINDS = ["売れた", ...GROUPS.filter((g) => g !== "registered").map((g) => WHAT[g])];
const back = (what: string) => /^(返品|交換)/.test(what);
const fits = (group: string | null, r: Row) => {
  const what = r.sample?.what ?? WHAT[r.group];
  if (group === "back") return back(what);
  if (group === "registered") return !back(what) && !KINDS.includes(what);
  return !group || r.group === group || what === group;
};
Object.assign(commands, {
  listStockHistory: (q: StockHistoryQuery) => {
    if (SCENE === "store" && q.group === "transferred") return reply("失敗の見本");
    const v = (SCENE === "store" ? store() : events()).filter(
      (r) =>
        r.item.business_date >= (q.date_from ?? "") &&
        (!q.product_codes || q.product_codes.includes(r.product_code)) &&
        fits(q.group, r),
    );
    return reply("", { items: v.slice(0, q.per_page), total_count: v.length });
  },
});
