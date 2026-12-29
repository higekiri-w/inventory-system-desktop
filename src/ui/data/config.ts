// 設定とバックアップ、レジとの接続
import { commands, type CmdError, type RegisterShop } from "../../lib/bindings";
import { COMMON, LINK } from "../words";
import type { Backup } from "./types";
export type { RegisterLinkView, RegisterShop } from "../../lib/bindings";

// レジとの接続（58）。検査の見本はその場で返事をするので、await を使わず .then でつなぐ
type Asked<T> = Promise<{ status: "ok"; data: T } | { status: "error"; error: CmdError | string }>;
type Told<T> = { v: T; no?: undefined } | { v?: undefined; no: string };
/** 裏側が決めた文だけを通す。文字だけの返事と例外は、中に鍵が入りうるので出さない（UI-LINK-D1） */
const told = <T>(asked: Asked<T>, no = COMMON.noReply): Promise<Told<T>> => {
  const lost = { no };
  return asked.then(
    (r) => {
      if (r.status === "ok") return { v: r.data };
      if (typeof r.error === "string") return lost;
      return { no: r.error.message + (r.error.error_id ? `（${r.error.error_id}）` : "") };
    },
    () => lost,
  );
};
/** 今の接続を、Square に 1 回確かめる */
export const askNow = () => told(commands.checkRegisterLink(), LINK.noReply);
/** no 断られた訳 / shops 選べる店 / shop つないだ店 */
export type Joined =
  | { no: string; shops?: undefined; shop?: undefined }
  | { no?: undefined; shops: RegisterShop[]; shop?: undefined }
  | { no?: undefined; shops?: undefined; shop: RegisterShop; left: boolean };
const connect = (key: string, shop: RegisterShop): Promise<Joined> =>
  told(commands.connectRegister({ key, shop_id: shop.id })).then((r) =>
    r.no === undefined ? { shop, left: r.v.key_left_in_clipboard } : { no: r.no },
  );
/** shop を渡せばつなぐ。渡さなければ鍵を確かめ、前と同じ店なら、聞かずに続けてつなぐ（UI-LINK-D3） */
export const askJoin = (key: string, shop?: RegisterShop): Promise<Joined> =>
  shop
    ? connect(key, shop)
    : told(commands.checkRegisterKey({ key })).then((r): Joined | Promise<Joined> => {
        if (r.no !== undefined) return { no: r.no };
        const { connected_before, shops } = r.v;
        return connected_before && shops[0] ? connect(key, shops[0]) : { shops };
      });

export const DEPTS: string[] = [];
export const addDept = (name: string) => {
  DEPTS.push(name);
};
export const removeDept = (name: string) => {
  DEPTS.splice(DEPTS.indexOf(name), 1);
};

/** 消費税の率。[その日から, 率] を日の順に持つ */
export const TAX: [day: string, rate: number][] = [["0000-00-00", 10]];
export const removeTax = (day: string) => {
  const k = TAX.findIndex((x) => x[0] === day);
  if (k > 0) TAX.splice(k, 1);
};
export const saveTax = (day: string, rate: number) => {
  removeTax(day);
  TAX.push([day, rate]);
  TAX.sort((a, b) => (a[0] < b[0] ? -1 : 1));
};

/** 部門ごとの知らせ方。"pace" は売れ方から、数はその数以下、null は知らせない */
export const deptLimit: Partial<Record<string, number | "pace" | null>> = {};
export const saveLimit = (dept: string, v: number | "pace" | null) => {
  deptLimit[dept] = v;
};

/** レジの売上は自動で受け取る。at はいつの分までか。
 *  state: on つながっている / off 通信できない / expired 期限切れ / new まだつないでいない / check どの店かを確かめている */
export const reg = {
  state: "new",
  from: "new",
  at: "14時05分",
  get ok() {
    return this.state === "on";
  },
};
export const saveReg = (v: Partial<Pick<typeof reg, "state" | "from" | "at">>) => {
  Object.assign(reg, v);
};

export const baks: Backup[] = [];
