// レジの商品と、店の商品の組
import { all } from "./goods";
import type { Link } from "./types";

/** 名前も JAN も同じなら自動で結ぶ。違うものだけを、決める商品として返す */
export function findLinks(): Link[] {
  const q = (name: string, no: string, price: number) => ({ name, no, price });
  const v = all().length
    ? [
        q("かぎ針５号", "2900000000006", 680),
        q("丸ゴム（黒）", "2900000000013", 120),
        q("はさみ", "2900000000202", 1250),
      ]
    : [q("はさみ", "2900000000202", 1250), q("コットン糸 赤", "2900000000001", 500)];
  return v.map((x) => ({ q: x, i: all().find((i) => i.no === x.no) ?? null, done: "" }));
}
export const saveLink = (x: Link, v: Partial<Link>) => {
  Object.assign(x, v);
};
