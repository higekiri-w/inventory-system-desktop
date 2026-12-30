import { depts, items, more, part, product } from "../../data/goods";
import type { Item } from "../../data/types";
import { SCENE } from "../../state";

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

items.push(
  ...seed([
    { group: "コットン糸", kind: "赤", unit: "玉", base: 1, price: 500, cost: 310 },
    { group: "コットン糸", kind: "青", unit: "玉", base: 0, price: 500, cost: 310 },
    { group: "コットン糸", kind: "白", unit: "玉", base: 5, price: 500, cost: 310 },
    { group: "コットン糸", kind: "黒", unit: "玉", base: 2, price: 500, cost: 310 },
    { group: "コットン糸", kind: "生成り", unit: "玉", base: 1, price: 500, cost: 310 },
    { group: "かぎ針", kind: "5号", unit: "本", base: 2, price: 680, cost: 420 },
    { group: "ファスナー", kind: "20cm 紺", unit: "本", base: 3, price: 150, cost: 98 },
  ]),
);
more.push(
  ...seed([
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
  ]),
);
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
// 店の版に、番号が 3 つとも在る商品と、名も JAN も同じ別の商品を置く（履歴の右の面と、下の帯の測り）
if (SCENE === "store") {
  items[0].inst = "2400000000109";
  Object.assign(items[3], { name: items[0].name, no: items[0].no });
}
if (SCENE === "empty") items.length = more.length = 0;

Object.assign(depts, {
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
});
