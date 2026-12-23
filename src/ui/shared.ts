// 組をまたぐ関数。記録（data/）も使うので、画面の code と legacy を読み込まない
import type { Item } from "./data/types";

// 数: m の商品は 0.1 刻みの小数、ほかは整数。打っていなければ null
export function R2(x: number) {
  return Math.round(x * 100) / 100;
}
export function digits(v: string) {
  return v.normalize("NFKC").replace(/[^0-9]/g, "");
}
export function amount(v: string, unit: string) {
  if (unit !== "m") return digits(v) ? +digits(v) : null;
  const t = v.normalize("NFKC").replace(/[^0-9.]/g, "");
  return /^\d*\.?\d*$/.test(t) && /\d/.test(t) ? R2(+t) : null;
}
/** 店の在庫 */
export function have(i: Item) {
  return R2(i.base);
}
/** 数と単位の組を足す。m だけは混ぜずに、後ろへ分けて出す */
export function both(v: [n: number, unit: string][], suffix = "") {
  const sum = (m: boolean) => R2(v.reduce((n, [x, unit]) => n + ((unit === "m") === m ? x : 0), 0));
  const [a, b] = [sum(false), sum(true)];
  return [a || !b ? `${a}${suffix}` : "", b ? `${b}m` : ""].filter(Boolean).join("、");
}
/** 探すときに比べる形。全角と半角、大文字と小文字、ひらがなとカタカナを同じに見る */
export function plain(v: string) {
  return v
    .normalize("NFKC")
    .toLowerCase()
    .replace(/[ぁ-ゖ]/g, (c) => String.fromCharCode(c.charCodeAt(0) + 96));
}
export function dlgopen(id: string, on: boolean) {
  const d = document.getElementById(id) as HTMLDialogElement;
  if (on) d.showModal();
  else d.close();
}
/** 左の目次のボタン */
export function NAV(go: string) {
  const b = document.querySelector<HTMLElement>(`nav [data-go="${go}"]`);
  if (!b) throw new Error(`左の目次に ${go} が無い`);
  return b;
}
/** 「12月22日」を、比べられる数（1222）に */
export function dkey(t: string) {
  const [, m, d] = /(\d+)月(\d+)日/.exec(t) ?? [];
  return +m * 100 + +d;
}
