// 取り込むファイル（商品一覧.csv）の見本
import { all, everything, prod } from "./goods";
import type { FileRow } from "./types";

const known = (name: string) => {
  const { no, supplier, code } = prod(name) ?? { no: "", supplier: "", code: "" };
  return { no, supplier, code };
};
type Row = Pick<FileRow, "group" | "kind" | "price" | "cost" | "unit" | "no" | "supplier" | "code">;
const rows: Row[] = [
  { group: "コットン糸", kind: "赤", price: 500, cost: 310, unit: "玉", supplier: "みどり糸" },
  { group: "かぎ針", kind: "", price: 650, cost: 400, unit: "本", supplier: "竹針工房" },
  {
    group: "ファスナー",
    kind: "20cm 白",
    price: 160,
    cost: 104,
    unit: "本",
    ...known("ファスナー 20cm 白"),
  },
  {
    group: "ファスナー",
    kind: "30cm 紺",
    price: 190,
    cost: 121,
    unit: "本",
    ...known("ファスナー 30cm 紺"),
  },
  { group: "コットン糸", kind: "白", price: 500, cost: 310, unit: "玉", ...known("コットン糸 白") },
  { group: "丸ゴム", kind: "黒", price: 110, cost: 60, unit: "本", ...known("丸ゴム 黒") },
  {
    group: "綿テープ",
    kind: "2cm 生成り",
    price: 220,
    cost: 130,
    unit: "本",
    ...known("綿テープ 2cm 生成り"),
  },
  {
    group: "丸ゴム",
    kind: "白",
    price: null,
    cost: 60,
    unit: "本",
    no: "2900000000101",
    supplier: "はな服飾",
    code: "MG-14",
  },
  {
    group: "コットン糸",
    kind: "水色",
    price: 500,
    cost: 310,
    unit: "玉",
    no: "2900000000102",
    supplier: "みどり糸",
    code: "CT-15",
  },
  {
    group: "コットン糸",
    kind: "灰",
    price: 500,
    cost: 310,
    unit: "玉",
    supplier: "みどり糸",
    code: "CT-16",
  },
  {
    group: "かぎ針",
    kind: "6号",
    price: 680,
    cost: 420,
    unit: "本",
    no: "2900000000104",
    supplier: "竹針工房",
    code: "KH-17",
  },
  {
    group: "綿テープ",
    kind: "3cm 生成り",
    price: 260,
    cost: 150,
    unit: "本",
    no: "2900000000105",
    supplier: "はな服飾",
    code: "MT-18",
  },
];
/** JAN が同じなら店の商品と同じ。JAN が無く名前が近い商品だけ、店の商品と並べて聞く */
export const file = rows.map((f): FileRow => {
  const same = f.no ? everything().find((i) => i.no === f.no) : undefined;
  const near = f.no
    ? []
    : all().filter((i) => i.group === f.group && (!f.kind || i.kind === f.kind));
  const type = same ? (same.price === f.price ? "have" : "price") : near.length ? "ask" : "new";
  return { ...f, same, near, type, choice: null, done: false, blankKind: !f.kind };
});
export const saveRow = (f: FileRow, v: Partial<FileRow>) => {
  Object.assign(f, v);
};
