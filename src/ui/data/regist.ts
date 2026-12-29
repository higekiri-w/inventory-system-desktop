// メーカーと問屋の記録と、登録で出す番号
import { commands } from "../../lib/bindings";
import type { Brand, House } from "./types";

export const houses: House[] = [];
export const brands: Brand[] = [];
export const houseOf = (brand: string) => brands.find((b) => b.name === brand)?.house ?? "";
/** 問屋を通さない仕入れ先を見せる字。同じ名の問屋も在りうるので、値には使わない。結び先が無いことは "" で持つ */
export const DIRECT = "問屋なし";
/** 商品を、結び先の問屋で絞るときの値。名の頭に「=」を付け、結び先なしの「-」と分ける */
export const houseKey = (brand: string) => {
  const h = houseOf(brand);
  return h ? `=${h}` : brand && "-";
};
/** 商品の仕入れ先を言う言葉。メーカーの無い商品は空 */
export const dealer = (brand: string) => houseOf(brand) || (brand && DIRECT);
/** 締め日の言葉と、年内の境（D-209） */
export const CLOSE: Record<string, string | null> = {
  "20日": "12-20",
  月末: "12-31",
  "12月分は翌年": "11-30",
  締め日なし: null,
};
export const closeOf = (cut: string | null) =>
  Object.keys(CLOSE).find((k) => CLOSE[k] === cut) ??
  String(cut).replace(/^0?(\d+)-0?(\d+)$/, "$1月$2日");
/** 年内に払う分の境の日。無ければ 31 */
export const lateCut = (house: string) =>
  ({ "12-20": 20, "11-30": 0 })[houses.find((x) => x.name === house)?.cut ?? ""] ?? 31;
/** id は、裏側へ送った画面だけが渡す */
export const addBrand = (name: string, house = "", id = 0) => {
  const b: Brand = { id, name, house, got: 0 };
  brands.push(b);
  return b;
};
export const addHouse = (name: string, id: number) => {
  const h: House = { id, name, cut: CLOSE.月末 };
  houses.push(h);
  return h;
};
/** 名の比べ方。取り込んだ名には、全角の英数字が在りうる */
export const nameKey = (v: string) => v.normalize("NFKC").trim();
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

// ---- 裏側へ書く要求。送るのは send.ts。画面の入れ物は、返事が来てから上の関数で直す
export const askBrand = (name: string) => commands.createSupplier(name, null);
export const askHouse = (name: string) => commands.createWholesaler(name, CLOSE.月末);
export const askBrandName = (b: Brand, name: string) => commands.renameSupplier(b.id, name);
export const askBrandHouse = (b: Brand, house: string) =>
  commands.setSupplierDefaultWholesaler(b.id, houses.find((h) => h.name === house)?.id ?? null);
/** 名前と境を一緒に書くので、変えないほうも今の値を送る */
export const askHouseSave = (h: House, v: Partial<House>) => {
  const { id, name, cut } = { ...h, ...v };
  return commands.updateWholesaler(id, name, cut);
};
export const askMerge = (from: Brand | House, to: Brand | House) =>
  commands.mergePartners("cut" in from ? "wholesaler" : "supplier", from.id, to.id);
export const askUnmerge = () => commands.undoPartnerMerge();
/** まとめる前に見せる、仕入れの件数を読み直す（UI-WRITE-D4） */
export const askCounts = () =>
  commands.listSuppliersWithUsage().then((r) => {
    if (r.status === "ok")
      for (const x of r.data) {
        const b = brands.find((y) => y.id === x.id);
        if (b) b.got = x.receiving_record_count;
      }
    return r;
  });

let count = 0;
/** 見本の店内コードを 1 つ出す。取り込むファイルの商品は、行の番号で決まる */
export const newNo = (row?: number) =>
  `2400000000${row === undefined ? "2" : "1"}${String(row ?? ++count).padStart(2, "0")}`;
