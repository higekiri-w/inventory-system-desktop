// 設定とバックアップ、レジとのつながり
import type { Backup } from "./types";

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
export const addBackup = (at: string, why: string) => {
  baks.unshift({ day: "12月22日", at, why });
};
