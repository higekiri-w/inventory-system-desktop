// 設定とバックアップ、レジとのつながり
import { SCENE } from "../state";
import type { Backup, Item } from "./types";

export const DEPTS = [
  "毛糸",
  "糸",
  "布",
  "手芸等材料",
  "ゴム",
  "ヘア雑貨",
  "バッグ",
  "エプロン",
  "雑貨",
  "その他小物",
  "宅急便",
];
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
export const deptLimit: Partial<Record<string, number | "pace" | null>> = { 宅急便: null };
export const saveLimit = (dept: string, v: number | "pace" | null) => {
  deptLimit[dept] = v;
};

/** レジの売上は自動で受け取る。at はいつの分までか。
 *  state: on つながっている / off 通信できない / expired 期限切れ / new まだつないでいない / check どの店かを確かめている */
export const reg = {
  state: SCENE === "empty" ? "new" : "on",
  from: "new",
  at: "14時05分",
  get ok() {
    return this.state === "on";
  },
};
export const saveReg = (v: Partial<Pick<typeof reg, "state" | "from" | "at">>) => {
  Object.assign(reg, v);
};

export const baks: Backup[] =
  SCENE === "empty"
    ? []
    : ["12月21日", "12月20日", "12月19日"].map((day) => ({
        day,
        at: "16時00分",
        why: "毎日の自動",
      }));
export const addBackup = (at: string, why: string) => {
  baks.unshift({ day: "12月22日", at, why });
};
export const sentText = (one?: Item) =>
  reg.ok
    ? `レジも${one ? `${one.price}円に` : ""}変わりました。`
    : "レジには、つながると届きます。";
