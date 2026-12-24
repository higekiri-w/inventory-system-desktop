// 商品の記録。見本の商品・店・数はすべて架空で、開き直すと最初に戻る
import { R2 } from "../shared";
import { SCENE } from "../state";
import type { Item, Move } from "./types";

/** 「20cm 紺」を、数のある言葉（大きさ）と、ほか（色・柄）に分ける */
export function part(k: string) {
  const t = k.split(" ").filter(Boolean);
  const n = t.filter((x) => /[0-9]/.test(x));
  return { size: n.join(" "), color: t.filter((x) => !n.includes(x)).join(" ") };
}
type Seed = Pick<Item, "group" | "kind" | "unit" | "base" | "price" | "cost"> & Partial<Item>;
const seed = (v: Seed[]): Item[] =>
  v.map((i) => ({
    name: `${i.group} ${i.kind}`,
    ...part(i.kind),
    no: "",
    supplier: "",
    moves: i.base ? [{ w: "12月18日 売れた", n: -1 }] : [],
    reg: i.price,
    prev: null,
    count: null,
    app: null,
    day: "",
    again: "",
    ...i,
  }));

export const items = seed([
  { group: "コットン糸", kind: "赤", unit: "玉", base: 1, price: 500, cost: 310 },
  { group: "コットン糸", kind: "青", unit: "玉", base: 0, price: 500, cost: 310 },
  { group: "コットン糸", kind: "白", unit: "玉", base: 5, price: 500, cost: 310 },
  { group: "コットン糸", kind: "黒", unit: "玉", base: 2, price: 500, cost: 310 },
  { group: "コットン糸", kind: "生成り", unit: "玉", base: 1, price: 500, cost: 310 },
  { group: "かぎ針", kind: "5号", unit: "本", base: 2, price: 680, cost: 420 },
  { group: "ファスナー", kind: "20cm 紺", unit: "本", base: 3, price: 150, cost: 98 },
]);
export const more = seed([
  // 綿テープは JAN がなく、店内コードで照らす見本
  { group: "かぎ針", kind: "3号", unit: "本", base: 4, price: 650, cost: 400 },
  { group: "かぎ針", kind: "4号", unit: "本", base: 1, price: 650, cost: 400 },
  { group: "ファスナー", kind: "20cm 白", unit: "本", base: 6, price: 150, cost: 98 },
  { group: "ファスナー", kind: "30cm 紺", unit: "本", base: 0, price: 180, cost: 115 },
  { group: "綿テープ", kind: "2cm 生成り", unit: "本", base: 8, price: 220, cost: 130 },
  { group: "丸ゴム", kind: "黒", unit: "本", base: 12, price: 110, cost: 60 },
  {
    group: "コットン糸",
    kind: "藤色",
    unit: "玉",
    base: 4,
    price: 300,
    cost: 310,
    gone: true,
    sale: true,
    note: "色がなくなったら終わり",
  },
  { group: "ゴムひも", kind: "5mm", unit: "m", base: 12.5, price: 80, cost: 45 },
  // 袋で仕入れて、ばらしても売る見本
  { group: "Dカン", kind: "15mm 10個入り", unit: "袋", base: 3, price: 900, cost: 550 },
  { group: "Dカン", kind: "15mm", unit: "個", base: 2, price: 100, cost: 55 },
]);
const makers: Record<string, [string, string]> = {
  コットン糸: ["みどり糸", "CT"],
  かぎ針: ["竹針工房", "KH"],
  ファスナー: ["あさひ金具", "FS"],
  綿テープ: ["はな服飾", "MT"],
  丸ゴム: ["はな服飾", "MG"],
  ゴムひも: ["はな服飾", "GH"],
  Dカン: ["あさひ金具", "DK"],
};
[...items, ...more].forEach((i, k) => {
  const [maker, code] = makers[i.group];
  i.no = `290000000${String(k + 1).padStart(4, "0")}`;
  i.supplier = maker;
  i.code = `${code}-${String(k + 1).padStart(2, "0")}`;
});
Object.assign(product("Dカン 15mm 10個入り"), { parts: [product("Dカン 15mm")] });
Object.assign(product("Dカン 15mm"), { reg: 120, clash: 120 });
Object.assign(product("綿テープ 2cm 生成り"), {
  no: "2400000000012",
  once: { cost: 150, day: "12月19日", n: 5 },
});
if (SCENE === "empty") items.length = more.length = 0;

/** 品目ごとの部門 */
export const depts: Partial<Record<string, string>> = {
  コットン糸: "糸",
  ウール毛糸: "毛糸",
  はぎれ: "布",
  かぎ針: "手芸等材料",
  はさみ: "手芸等材料",
  ファスナー: "手芸等材料",
  綿テープ: "手芸等材料",
  丸ゴム: "ゴム",
  ゴムひも: "ゴム",
  Dカン: "手芸等材料",
};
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
export const deptName = (i: Item) => depts[i.group.split(" ")[0]] ?? "";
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
