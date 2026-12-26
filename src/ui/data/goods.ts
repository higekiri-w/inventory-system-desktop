// 商品の記録。中身は、店の版では load.ts が、検査では check/sample が詰める
import { R2 } from "../shared";
import type { Item, Move } from "./types";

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
