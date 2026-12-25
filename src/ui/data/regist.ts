// メーカーと問屋の記録と、登録で出す番号
import { SCENE } from "../state";
import type { Brand, House } from "./types";

export const houses: House[] = [
  { name: "みどり糸店", close: "20日" },
  { name: "さくら手芸", close: "月末" },
];
export const brands: Brand[] = [
  { name: "みどり糸", house: "みどり糸店" },
  { name: "竹針工房", house: "みどり糸店" },
  { name: "あさひ金具", house: "みどり糸店" },
  { name: "はな服飾", house: "さくら手芸" },
  { name: "ひかり産業", house: "" },
];
if (SCENE === "empty") houses.length = brands.length = 0;
export const houseOf = (brand: string) => brands.find((b) => b.name === brand)?.house ?? "";
/** 年内に払う分の境の日。無ければ 31 */
export const lateCut = (house: string) =>
  ({ "20日": 20, "12月分は翌年": 0 })[houses.find((x) => x.name === house)?.close ?? ""] ?? 31;
export const addBrand = (name: string, house = "") => {
  brands.push({ name, house });
};
export const addHouse = (name: string) => {
  houses.push({ name, close: "月末" });
};
export const saveBrand = (b: Brand, v: Partial<Brand>) => {
  Object.assign(b, v);
};
export const saveHouse = (h: House, v: Partial<House>) => {
  Object.assign(h, v);
};
/** 一覧から外し、元の場所へ戻す関数を返す */
export const removeFrom = <T>(list: T[], x: T) => {
  const k = list.indexOf(x);
  list.splice(k, 1);
  return () => {
    list.splice(k, 0, x);
  };
};

let count = 0;
/** 見本の店内コードを 1 つ出す。取り込むファイルの商品は、行の番号で決まる */
export const newNo = (row?: number) =>
  `2400000000${row === undefined ? "2" : "1"}${String(row ?? ++count).padStart(2, "0")}`;
