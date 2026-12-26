// 組をまたぐ関数。記録（data/）も使うので、画面の code を読み込まない
import type { Bill, Day, Item, SaleLine } from "./data/types";

/** 欄を id で引く。ある所だけで使う */
export const $ = (id: string) => document.getElementById(id) as HTMLInputElement;
export const focusIn = (id: string, css: string) => {
  $(id).querySelector<HTMLElement>(css)?.focus();
};

/** 棚卸しの一覧の、その商品の行 */
export const row = (i?: Item) =>
  i && [...$("tlist").querySelectorAll<HTMLElement>("tr")].find((r) => r.dataset.name === i.name);
/** 登録の画面で打った字 */
export const rval = (id: string) => $(id).value.normalize("NFKC").trim();
export const rtitle = () =>
  [rval("rname"), rval("rsize"), rval("rcolor")].filter(Boolean).join(" ");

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
/** 見せる在庫。数え直すまで決まらなければ「3〜5」 */
export const stock = (i: Item) => i.range?.join("〜") ?? have(i);
/** 数と単位の組を足す。m だけは混ぜずに、後ろへ分けて出す */
export function both(v: [n: number, unit: string][], suffix = "") {
  const sum = (m: boolean) => R2(v.reduce((n, [x, unit]) => n + ((unit === "m") === m ? x : 0), 0));
  const [a, b] = [sum(false), sum(true)];
  const t = (n: number) => n.toLocaleString("ja-JP");
  return [a || !b ? `${t(a)}${suffix}` : "", b ? `${t(b)}m` : ""].filter(Boolean).join("、");
}
/** 探すときに比べる形。全角と半角、大文字と小文字、ひらがなとカタカナを同じに見る */
export function plain(v: string) {
  return v
    .normalize("NFKC")
    .toLowerCase()
    .replace(/[ぁ-ゖ]/g, (c) => String.fromCharCode(c.charCodeAt(0) + 96));
}
/** 名前の順。数は数として比べる。localeCompare に渡す形は、比べるたびに並べ方を作り直すので、20 倍ほど遅い */
export const byText = new Intl.Collator("ja", { numeric: true }).compare;
export function dlgopen(id: string, on: boolean) {
  const d = document.getElementById(id) as HTMLDialogElement;
  if (on) d.showModal();
  else {
    d.close();
    shut = true;
  }
}
/** 窓を閉じた押しが、続けて 2 回目以降を数えている間 */
let shut = false;
/** 窓を閉じた押しの 2 回目は、窓の下に在った物へ届くので捨てる。code から押した分（detail が 0）は通す */
export function afterShut(e: MouseEvent) {
  if (e.detail === 1) shut = false;
  if (!shut || e.detail < 2) return;
  e.preventDefault();
  e.stopImmediatePropagation();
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

export const yen = (n: number) => `${n < 0 ? "−" : ""}${Math.abs(n).toLocaleString("ja-JP")}円`;
/** まだ空の値段は「—」 */
export const yenOr = (v?: number | null) => ((v ?? null) === null ? "—" : yen(v ?? 0));
export const sign = (n: number) => `${n > 0 ? "＋" : n < 0 ? "−" : ""}${Math.abs(n)}`;
export const neg = (n: number) => `${n}`.replace("-", "−");
/** 店内コード */
export const inst = (no?: string) => !!no && no.startsWith("24");
export const ymd = (y: number, m: number, d: number) =>
  `${y}-${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
export const dname = (x: Pick<Day, "y" | "m" | "d">) =>
  `${x.y === 2026 ? "" : `${x.y}年`}${x.m}月${x.d}日（${"日月火水木金土"[new Date(x.y, x.m - 1, x.d).getDay()]}）`;
export const clock = () => {
  const t = new Date();
  return `${t.getHours()}時${String(t.getMinutes()).padStart(2, "0")}分`;
};
/** 決まった名を先に並べ、無いものは 0 にする */
export const withZero = (names: string[], rows: [string, number][]): [string, number][] => [
  ...names.map((n): [string, number] => rows.find((r) => r[0] === n) ?? [n, 0]),
  ...rows.filter((r) => !names.includes(r[0])),
];
export const UNITS = ["個", "枚", "本", "m", "袋", "箱", "組", "セット", "玉", "丁"];
export const JANS: Partial<Record<string, string>> = {
  ウール毛糸: "2900000000201",
  はさみ: "2900000000202",
};
export const BNAME: Partial<Record<string, string>> = { swap: "交換", back: "返品" };
export const lword = (b: Bill, l: SaleLine) => (!b.kind ? "" : l.n < 0 ? "戻った" : "渡した");
