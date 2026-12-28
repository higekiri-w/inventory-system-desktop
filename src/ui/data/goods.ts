// 商品の記録。中身は、店の版では load.ts が、検査では check/sample が詰める
import {
  commands,
  type ProductStockUnit,
  type ProductUpdateRequest_Deserialize,
  type ProductWithRelations,
} from "../../lib/bindings";
import { R2, plain, today } from "../shared";
import { on } from "../state";
import type { Job, Reply } from "./send";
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
/** 探す字を、語に分ける */
export const wordsOf = (v: string) => plain(v).split(/\s+/).filter(Boolean);
/** 全部の語が、名・番号・品番・備考のどれかに入っている */
export const hasWords = (i: Item, words: string[]) =>
  words.every((x) =>
    plain(`${i.name} ${i.no} ${i.inst ?? ""} ${i.code ?? ""} ${i.note ?? ""}`).includes(x),
  );
/** 番号 no と全部が同じ商品（UI-READ-D7 の 1）。廃番は、ほかに無いときだけ。番号でない言葉なら undefined */
export function same(no: string, list = all()) {
  const hit = list.filter((i) => no && (i.no === no || i.inst === no));
  if (!hit.length && !/^(\d{8}|\d{13})$/.test(no)) return undefined;
  const live = hit.filter((i) => !i.gone);
  return live.length ? live : hit;
}
/** 打った字に合う商品（UI-HIST-D2）。番号の全部が合えば、その商品だけ */
export const hits = (v: string) => {
  const words = wordsOf(v);
  const m = same(words.join(" "));
  return m?.length ? m : all().filter((i) => hasWords(i, words));
};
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
  const again = () => {
    window.location.reload();
    return new Promise<never>(() => undefined);
  };
  return askItem(i).then((p) => (p.status === "error" ? again() : p), again);
};
/** 書けた後に読んだ商品。読めなければ null。履歴の画面は、入れ直せる面を残すために、窓を読み直さない（UI-HIST-D6） */
export const peek = (i: Item): Promise<Reply<Partial<Item> | null>> =>
  askItem(i).then(
    (p) => (p.status === "error" ? { status: "ok", data: null } : p),
    () => ({ status: "ok", data: null }),
  );
export interface Wrote<T, N = Partial<Item>> {
  v: T;
  now: N;
}
type Read<N> = (i: Item) => Promise<Reply<N>>;
const then = <T, N = Partial<Item>>(
  i: Item,
  wrote: Promise<Reply<T>>,
  read = askNow as unknown as Read<N>,
) =>
  wrote.then((r): Reply<Wrote<T, N>> | Promise<Reply<Wrote<T, N>>> =>
    r.status === "error"
      ? r
      : read(i).then((p) =>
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
export const askUncount = <N = Partial<Item>>(i: Item, id: number, read?: Read<N>) =>
  then(i, commands.cancelStockCount(id), read);
/** 廃棄の 1 件。cost は 1/100円、whole は裏側の整数 */
export interface Lost {
  date: string;
  cost: number;
  whole: number;
}
/** 送り直しで 2 回引かないように、鍵は押した時に 1 つ決める。入れ直すときは、元の日付と原価のまま */
export const askLoss = <N = Partial<Item>>(
  i: Item,
  { whole, date = today(), cost = Math.round(i.cost * 100) }: Partial<Lost> & Pick<Lost, "whole">,
  read?: Read<N>,
) => {
  const req = {
    idempotency_key: crypto.randomUUID(),
    disposal_date: date,
    items: [{ product_code: key(i), quantity: whole, cost_price_centi: cost }],
  };
  return () => then(i, commands.createDisposal(req), read);
};
export const askUnloss = (i: Item, id: number) =>
  then(i, commands.cancelInventoryRecord("disposal_record", id));
type Undone = Wrote<Lost, Partial<Item> | null>;
/** 履歴から廃棄を取り消す（UI-HIST-D6）。入れ直すときの中身を、先に読んで持つ。読めなければ取り消さない。
 *  取り消したかは、いつも記録の canceled_at で決める。もう取り消してあれば、書けたときと同じに答える */
export const unlossJob = (i: Item, id: number): Pick<Job<Undone>, "ask" | "look"> => {
  let v: Lost;
  const wrote = () =>
    peek(i).then(
      (p): Reply<Undone> => (p.status === "error" ? p : { status: "ok", data: { v, now: p.data } }),
    );
  const look = () =>
    commands.getDisposalRecord(id).then((r): Reply<Undone | null> | Promise<Reply<Undone>> => {
      if (r.status === "error") return r;
      const [x] = r.data.items; // 廃棄の 1 件は、いつも 1 商品
      v = { date: r.data.disposal_date, cost: x.cost_price_centi, whole: x.quantity };
      return r.data.canceled_at === null ? { status: "ok", data: null } : wrote();
    });
  const ask = () =>
    look().then((r): Reply<Undone> | Promise<Reply<Undone>> => {
      if (r.status === "error") return r;
      if (r.data) return { status: "ok", data: r.data };
      return commands
        .cancelInventoryRecord("disposal_record", id)
        .then((c): Reply<Undone> | Promise<Reply<Undone>> => {
          if (c.status === "ok") return wrote();
          if (typeof c.error === "string" || c.error.kind === "internal") return c;
          return look().then(
            (x): Reply<Undone> =>
              x.status === "error" ? x : x.data ? { status: "ok", data: x.data } : c,
          );
        });
    });
  return { ask, look };
};
