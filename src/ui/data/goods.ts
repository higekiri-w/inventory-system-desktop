// 商品の記録。中身は、店の版では load.ts が、検査では check/sample が詰める
import {
  commands,
  type ProductStockUnit,
  type ProductUpdateRequest_Deserialize,
  type ProductWithRelations,
} from "../../lib/bindings";
import { R2, today } from "../shared";
import { on } from "../state";
import { tell } from "./fail";
import type { Reply } from "./send";
import type { Item, Move } from "./types";

export { MAX_SELLING_PRICE } from "../../lib/bindings";

export const UNIT: Record<ProductStockUnit, string> = {
  pcs: "個",
  sheet: "枚",
  hon: "本",
  bag: "袋",
  box: "箱",
  kumi: "組",
  set: "セット",
  ball: "玉",
  cho: "丁",
  m: "m",
};
export function toItem(p: ProductWithRelations): Item {
  // m の商品は、裏側が cm の整数で持つ
  const n = (v: number) => (p.stock_unit === "m" ? v / 100 : v);
  const { stock_range_low: low, stock_range_high: high } = p;
  return {
    key: p.product_code,
    // 大きさと色に分けるのは、商品の一覧の計画。それまでは、品名の全部を name に出す
    name: p.name,
    group: p.name,
    kind: "",
    size: "",
    color: "",
    unit: UNIT[p.stock_unit],
    no: p.jan_code ?? p.instore_code ?? "",
    inst: p.jan_code ? (p.instore_code ?? undefined) : undefined,
    code: p.maker_code ?? "",
    supplier: p.supplier_name ?? "",
    dept: p.department_name,
    base: n(p.stock_quantity),
    range: low === null || high === null ? undefined : [n(low), n(high)],
    price: p.selling_price,
    reg: p.selling_price, // レジとつなぐまで、違いは無いものとする
    cost: p.cost_price_centi / 100,
    gone: p.is_discontinued,
    moves: [],
    prev: null,
    count: null,
    app: null,
    day: "",
    again: "",
  };
}

/** 「20cm 紺」を、数のある言葉（大きさ）と、ほか（色・柄）に分ける */
export function part(k: string) {
  const t = k.split(" ").filter(Boolean);
  const n = t.filter((x) => /[0-9]/.test(x));
  return { size: n.join(" "), color: t.filter((x) => !n.includes(x)).join(" ") };
}
type Seed = Pick<Item, "group" | "kind" | "unit" | "base" | "price" | "cost"> & Partial<Item>;
export const items: Item[] = [];
export const more: Item[] = [];

/** 品目ごとの部門 */
export const depts: Partial<Record<string, string>> = {};
export const saveDept = (group: string, dept: string) => {
  depts[group.split(" ")[0]] = dept;
};

/** 登録しかけの商品も含む全部 */
export function everything() {
  return [...items, ...more];
}
export const all = () => everything().filter((i) => !i.draft);
export function prod(name: string) {
  return everything().find((i) => i.name === name);
}
/** 必ずあるはずの商品を名前で引く */
export function product(name: string): Item {
  const i = prod(name);
  if (!i) throw new Error(`商品が無い: ${name}`);
  return i;
}
export const newItem = (o: Seed & Pick<Item, "name" | "size" | "color" | "no" | "supplier">) => ({
  moves: o.base ? [{ w: "今日 登録したときの数", n: o.base }] : [],
  prev: null,
  count: null,
  app: null,
  day: "",
  again: "",
  ...o,
});
export const addItem = (i: Item) => {
  more.push(i);
};
export const removeItem = (i: Item) => {
  more.splice(more.indexOf(i), 1);
};
/** 商品の 1 件を直す。画面は商品へ直接書かず、いつもここを通す */
export const saveItem = (i: Item, v: Partial<Item>) => {
  if (v.tagWait && !i.tagWait) i.tag = i.price;
  Object.assign(i, v);
};
/** 在庫を m.n だけ動かし、動きを残す */
export const moveStock = (i: Item, m: Move) => {
  i.base = R2(i.base + m.n);
  i.moves = [m, ...i.moves];
};
/** 動きを取り消す。1 回の操作で動いた分は、一緒に渡す */
export const unmove = (ms: [Item, Move][]) => {
  for (const [i, m] of ms) {
    i.base = R2(i.base - m.n);
    i.moves = i.moves.filter((x) => x !== m);
  }
};
/** 今回だけ安い原価を、いつもの原価へ戻す。取り消すときに戻す値を返す */
export const onceReset = (i: Item) => {
  const was = { cost: i.cost, once: i.once };
  if (i.once) saveItem(i, { cost: i.once.cost ?? i.cost, once: null });
  return was;
};

export const untagged = () => all().filter((i) => i.tagWait);
export const clashes = () => all().filter((i) => i.clash);
export const partsOf = (i: Item) => (i.parts ?? []).filter((x) => !x.gone && x !== i);
/** 1 回の操作で動いた分は ms にまとめて持ち、取り消すときも一緒に戻す */
export const msOf = (i: Item, m: Move): [Item, Move][] => m.ms ?? [[i, m]];
export const deptName = (i: Item) => i.dept ?? depts[i.group.split(" ")[0]] ?? "";
/** そのメーカーで多い部門 */
export function topDept(maker: string) {
  const n = new Map<string, number>();
  for (const i of all()) {
    const d = i.supplier === maker && deptName(i);
    if (d) n.set(d, (n.get(d) ?? 0) + 1);
  }
  return [...n].sort((a, b) => b[1] - a[1]).at(0)?.[0] ?? "";
}
export const serName = (i: Item) => (i.color && i.size ? `${i.group} ${i.size}` : i.group);
export const serKey = (i: Item) => `${i.supplier}|${serName(i)}|${i.color ? "c" : "s"}|${i.unit}`;
export const mates = (i: Item) =>
  all().filter((x) => serKey(x) === serKey(i) && (!x.gone || x === i));

// ---- 1 商品を直す要求（52）。裏側へはキーを送る
// 見本の商品は、初めて送る時にキーが付く
export const key = (i: Item) => (i.key ??= crypto.randomUUID());
/** その商品の、今の在庫・売価・廃番 */
export const askItem = (i: Item): Promise<Reply<Partial<Item>>> =>
  commands.getProduct(key(i)).then((p) => {
    if (p.status === "error") return p;
    const { base, range, price, gone } = toItem(p.data);
    // レジとつなぐまで、売価の違いは無いものとする
    return {
      status: "ok",
      data: { base, range, price, gone, ...(on("link") ? {} : { reg: price }) },
    };
  });
/** 書けた後に、その商品を読む。画面では計算しない（UI-WRITE-D7）。読めなければ、窓を読み直して、初めの読取りからやり直す */
export const askNow = (i: Item): Promise<Reply<Partial<Item>>> => {
  const again = (e: unknown) => {
    void tell("reread", e);
    window.location.reload();
    return new Promise<never>(() => undefined);
  };
  return askItem(i).then((p) => (p.status === "error" ? again(p.error) : p), again);
};
export interface Wrote<T> {
  v: T;
  now: Partial<Item>;
}
const then = <T>(i: Item, wrote: Promise<Reply<T>>) =>
  wrote.then((r): Reply<Wrote<T>> | Promise<Reply<Wrote<T>>> =>
    r.status === "error"
      ? r
      : askNow(i).then((p) =>
          p.status === "error" ? p : { status: "ok", data: { v: r.data, now: p.data } },
        ),
  );
export const askPrice = (i: Item, price: number) => {
  const req: ProductUpdateRequest_Deserialize = { selling_price: price };
  return then(i, commands.updateProduct(key(i), req));
};
export const askGone = (i: Item, gone: boolean) => then(i, commands.setDiscontinued(key(i), gone));
/** 日付は、打った時の物。日をまたいで送り直すと、裏側が断る。whole は、m の商品なら cm */
export const askCount = (i: Item, whole: number) => {
  const req = { product_code: key(i), count_value: whole, business_date: today() };
  return () => then(i, commands.saveStockCount(req));
};
export const askUncount = (i: Item, id: number) => then(i, commands.cancelStockCount(id));
/** 送り直しで 2 回引かないように、鍵は押した時に 1 つ決める */
export const askLoss = (i: Item, whole: number) => {
  const req = {
    idempotency_key: crypto.randomUUID(),
    disposal_date: today(),
    items: [{ product_code: key(i), quantity: whole, cost_price_centi: Math.round(i.cost * 100) }],
  };
  return () => then(i, commands.createDisposal(req));
};
export const askUnloss = (i: Item, id: number) =>
  then(i, commands.cancelInventoryRecord("disposal_record", id));
