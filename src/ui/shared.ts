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

export function R2(x: number) {
  return Math.round(x * 100) / 100;
}
export function digits(v: string) {
  return v.normalize("NFKC").replace(/[^0-9]/g, "");
}
/** 全角の数字と「．」「－」だけを半角にする。丸付きの数字などは替えない。別の数になるため */
export const half = (v: string) =>
  v.replace(/[０-９．－]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0xfee0));
/** 探す欄に打った番号（UI-READ-D7 の 1）。数字で始まり数字で終わり、間も数字・空白・ハイフンだけの時に、数字だけを返す。違えば ""。
 *  plain を通すと「④9012347」が、終わりのハイフンを捨てると「49012347-」が、別の商品の番号 49012347 になる */
export const noOf = (v: string) => {
  const t = half(v).trim();
  return /^\d([\d\s-]*\d)?$/.test(t) ? t.replace(/[\s-]/g, "") : "";
};
/** 探す字の全部の語が、名など（text）か番号（nos）に入っているかを見る。番号と比べる語は、丸付きの数字を読み替えない */
export const seek = (v: string) => {
  const words = v.split(/\s+/).map((x) => ({ word: plain(x), part: half(x) }));
  return (text: string, nos: string) =>
    words.every(({ word, part }) => plain(text).includes(word) || nos.includes(part));
};
/** 数の欄の字を読む（SPEC-UNIT-D3、UI-WRITE-D7）。n は画面の数、whole は裏側へ送る整数（m は cm、単位「原価」は 1/100円）、why は受けない訳。空なら n だけが無い。max を渡せば、それを越える数と、読んだ番号とみなす 8 桁から上（頭が 0 でも）を断る */
export function amount(v: string, unit?: string, max?: number) {
  const t = half(v.trim());
  const m = unit === "m" || unit === "原価";
  const [, a, b = ""] = (m ? /^(\d+)(?:\.(\d{1,2}))?$/ : /^(\d+)$/).exec(t) ?? [];
  if (!a)
    return {
      n: null,
      whole: 0,
      why: t && (m ? `0.01${unit === "m" ? "m" : "円"}までの数で打つ` : "0から9の数字だけで打つ"),
    };
  const whole = m ? +a * 100 + +b.padEnd(2, "0") : +a;
  const n = m ? whole / 100 : whole;
  const big = max !== undefined && (a.length >= 8 || n > max);
  return { n, whole, why: big ? "数が大きすぎる" : "" };
}
/** 欄に書いてある単位（data-u）と上限（data-max）で読む。打ったときも、−＋ と矢印も、ここを通る */
export const typedIn = ({ value, dataset: { u, max } }: HTMLInputElement) =>
  amount(value, u, max === undefined ? undefined : +max);
/** 打った数の欄。同じ字を打ち直しても、−＋ と矢印で動かしても、ここに入る。欄を作り直せば、また打っていない欄になる */
export const touched = new WeakSet<HTMLInputElement>();
/** 数の欄に入ってから、まだ打っても押してもいない */
let entered = false;
/** 次に焦点が入っても、打ちかけなら選び直さない欄。居るままほかの窓へ移った欄と、resume で戻す欄 */
let going: HTMLInputElement | null = null;
/** 数の欄に渡す。題・Tab・押す・code のどれで入っても、中の数を全部選ぶ。選ばないと、8 の後ろに 12 を打って 812 になる（UI-WRITE-D7）。
 *  打っている途中にほかの窓から戻った時は、選び直さない。打ちかけへ code で戻す時は resume を使う。
 *  1 度目に押した時は、browser の動きを止めて、自分で焦点を置いて選ぶ。
 *  止めないと、もう選んである字の上を押した時に、browser が click の後で外すため。もう 1 度押せば、字の間に入れる */
export const pickAll = {
  onFocus: ({ currentTarget: box }: { currentTarget: HTMLInputElement }) => {
    entered = true;
    if (going !== box || !touched.has(box)) box.select();
    going = null;
  },
  // 窓が替わる時だけ、activeElement が欄のまま残る
  onBlur: ({ currentTarget: box }: { currentTarget: HTMLInputElement }) => {
    if (document.activeElement === box) going = box;
  },
  onInput: ({ currentTarget: box }: { currentTarget: HTMLInputElement }) => {
    entered = false;
    touched.add(box);
  },
  onMouseDown: (e: {
    currentTarget: HTMLInputElement;
    button: number;
    preventDefault: () => void;
  }) => {
    const box = e.currentTarget;
    if (e.button) return; // 右の押し
    box.focus(); // 外から入ったなら、onFocus が entered を立てる
    if (!entered) return;
    e.preventDefault();
    box.select();
    entered = false;
  },
};
/** 打ちかけの欄へ、カーソルの所のまま戻す。続きを打てる。打っていない欄なら、中の数を全部選ぶ */
export const resume = (box?: HTMLInputElement | null) => {
  going = box ?? null;
  box?.focus();
  going = null; // もう焦点が在れば、onFocus は来ない
};
/** 数の欄へ code で移り、中の字を全部選ぶ。もう焦点が在っても選ぶ */
export const into = (box?: HTMLInputElement | null) => {
  box?.focus();
  box?.select();
  return !!box;
};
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
/** 変わった所を 1 回だけ青くする。動きを減らす設定では、残る印だけ */
export const flash = (...v: (Element | null | undefined)[]) => {
  if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  for (const e of v.flatMap((x) => (x ? [x, ...x.querySelectorAll("*")] : [])))
    e.animate([{ offset: 0, backgroundColor: "#0067c0", color: "#fff" }], 900);
};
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
/** 右の面が at に替わってから 0.5 秒の押し。替わった中身のボタンに当たらないように捨てる（UI-WRITE-D1）。
 *  −＋ と、ほかの画面へ移るボタンは document が受けるので、そこへも伝えない。detail が 0 なのは、キーボードと検査 */
export function soon(e: Pick<MouseEvent, "detail" | "stopPropagation">, at: number) {
  const hit = e.detail > 0 && Date.now() - at < 500;
  if (hit) e.stopPropagation();
  return hit;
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
/** この PC の今日。裏側が「今日」を決めるのと同じ時計 */
export const today = () => {
  const t = new Date();
  return ymd(t.getFullYear(), t.getMonth() + 1, t.getDate());
};
/** 「2026-12-27」を「12月27日」に。now と同じ年でなければ、年も付ける */
export const dayName = (date: string, now: string) => {
  const [y, m, d] = date.split("-");
  return `${y === now.slice(0, 4) ? "" : `${y}年`}${+m}月${+d}日`;
};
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
