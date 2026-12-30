// 記録の型。どの組も使う。組ごとの読む・書く関数は、同じ folder の <組>.ts が持つ
import type { StockHistoryGroup, StockHistoryKind } from "./hist";

/** 保存する 1 商品。窓で見せる・止める・保存する・もう一度保存で比べる、の 4 つがこれを見る。つなぐ PR は、これを要求に写す */
export interface Change<W extends object = object, V = object> {
  /** 書く相手。比べるときは見ない */
  who: W;
  no: string;
  was: object;
  to: V;
}
/** 間違いらしい所。at は確かめた値で、変わると「合っている」が外れる */
export interface Stop {
  why: string;
  at: unknown[];
}
export type Answer = "yes" | "no";
export interface Item {
  /** 商品のキー。裏側へ送り返すだけで、画面に出さない */
  key?: string;
  name: string;
  group: string;
  /** 大きさと色を続けたもの */
  kind: string;
  size: string;
  color: string;
  unit: string;
  no: string;
  /** JAN もある商品の、店内コード */
  inst?: string;
  code?: string;
  supplier: string;
  dept?: string;
  base: number;
  /** 数え直すまで決まらない在庫の、少ないときと多いとき */
  range?: [low: number, high: number];
  price: number | null;
  cost: number;
  /** レジにある売価 */
  reg?: number | null;
  /** アプリと食い違ったレジの売価 */
  clash?: number | null;
  gone?: boolean;
  /** 仕入れを在庫に入れるまでの、登録しかけの商品 */
  draft?: boolean;
  sale?: boolean;
  note?: string;
  tagWait?: boolean;
  /** 「値札がまだ」の間、まだ貼ってある前の額。レジの額（reg）とは別 */
  tag?: number | null;
  /** 知らせる数。"pace" は売れ方から、null は知らせない、無ければ部門の決まり */
  limit?: number | "pace" | null;
  /** ばらすと増える商品 */
  parts?: Item[];
  /** 今回だけ安い原価で仕入れた分。cost はいつもの原価、n は数（まだ在庫に入れていなければ l の数） */
  once?: { cost: number | null; day: string; l?: Line; n?: number } | null;
  moves: Move[];
  /** 棚卸し: 前の数、数えた数、数えた時のアプリの数、数えた日、数え直す理由 */
  prev: number | null;
  count: number | null;
  app: number | null;
  day: string;
  again: string;
  /** 数え直すたびに変わる番号 */
  countId?: number;
}
/** 在庫の動き。ms は、1 回の操作で一緒に動いた分 */
export interface Move {
  w: string;
  n: number;
  /** 仕入れで届いた数。もう数えた分なら、在庫の動き n は 0 */
  got?: number;
  d?: Delivery;
  l?: Line;
  ms?: [Item, Move][];
}
/** 見せる在庫。範囲なら「7〜8」 */
export type Qty = number | string;
export interface Line {
  i: Item;
  /** 届いた数。読めない字を打った間は null */
  arrived: number | null;
  /** 数の欄に打った、読めない字 */
  typed?: string;
  /** 伝票の原価。無ければ、商品の今の原価 */
  cost?: number;
  /** 下書きの行の ID */
  row?: string;
  /** この行に足すために読んだ番号 */
  auto?: string[];
  /** 選び直すまで入れられない。番号の相手が替わったか、数え方が替わった */
  pick?: boolean;
  /** 数え方が替わった行の、打った時の単位 */
  unit?: string;
  slip: number | null;
  /** 入れた数と、そのうち在庫に足した数 */
  put: number;
  added: number;
  choice: string | null;
  settled: boolean;
  oldCost: number | null;
  priceChoice: string | null;
  /** 打った売価。値札を替えるまで、商品の売価は変えない */
  price?: number | null;
  /** 値札を替えたとき、決めた売価と、レジも変わったか */
  tagged: { price: number | null; reg: boolean } | null;
  log: [Qty, Qty] | null;
  /** もう数えた分か。聞いた数と計数、答え */
  counted?: [at: string, v: Answer];
  /** 翌年に払う分を、今年の棚卸しに入れる */
  inYear?: boolean;
}
export interface Delivery {
  house: string;
  day: string;
  /** 届いた日（YYYY-MM-DD）。day は、これを見せる形 */
  date?: string;
  old?: boolean;
  /** 下書きの ID と版。画面に出さない */
  id?: string;
  rev?: number;
  /** 問屋か、直接届いたメーカーの番号 */
  from?: { wholesaler: number | null; maker: number | null };
  note?: string;
  /** 中身を読めない途中の仕入れ */
  bad?: boolean;
  /** 番号の相手が替わったかを、調べられなかった */
  blind?: boolean;
  /** 在庫に入れる前に聞くこと。裏側が決める */
  asked?: { cut: string | null; counted: Map<string | undefined, number> };
  /** 在庫に入れた記録。gone は取り消した */
  rec?: { id: number; gone: boolean; lines: number; pieces: number; metres: number; yen?: number };
  /** 伝票の日付が年内の境までか。聞いた境と、答え */
  year?: [cut: string, v: Answer];
  lines: Line[];
}
export interface House {
  id: number;
  name: string;
  /** 年内の境（MM-DD）。null は締め日なし */
  cut: string | null;
}
export interface Brand {
  id: number;
  name: string;
  house: string;
  /** 仕入れの記録の数。店の版だけが読む */
  got?: number;
}
export interface SaleLine {
  name: string;
  n: number;
  yen: number;
}
export interface Bill {
  when: string;
  no: number;
  pay: string;
  lines: SaleLine[];
  ask: string | null;
  kind?: string;
  from?: string;
  answer: string | null;
  item: Item | null;
  day?: Day;
  /** 答えで動かした在庫 */
  moved?: { i: Item; n: number; ms: Move[] } | null;
  shelf?: number;
  spoil?: { i: Item; m: Move } | null;
}
export interface Day {
  y: number;
  m: number;
  d: number;
  bills: Bill[];
  /** body は刷った中身。見本の前の日は null */
  printed: { at: string; body?: string | null } | null;
}
/** 在庫の履歴の 1 行。見分けるのは、種類と番号の組（UI-HIST-D5） */
export interface Happened {
  i: Item;
  /** 動きか、数えた記録か。2 つの表が、別々に番号を振る */
  kind: StockHistoryKind;
  id: number;
  group: StockHistoryGroup;
  /** 取り消すか開く記録の番号。元の記録が分からなければ null */
  record: number | null;
  /** 何があったか */
  what: string;
  /** 業務日（YYYY-MM-DD）。day は、これを見せる形。時刻は、その日に書いたときだけ */
  date: string;
  day: string;
  at: string;
  /** 別の日に書いたとき */
  late: string;
  /** 増減。数えた記録は持たない */
  n: number | null;
  /** 数を直した幅。保存した時に、在庫が動いた数。直前の在庫が範囲だったか、数えた記録でなければ null */
  by: number | null;
  after: number;
  /** 見本だけ。会計、仕入れ、一緒に動いた分 */
  b?: Bill;
  d?: Delivery;
  ms?: [Item, Move][];
}
export interface Backup {
  day: string;
  at: string;
  why: string;
}
/** レジの商品と、店の商品の組 */
export interface Link {
  q: { name: string; no: string; price: number };
  i: Item | null;
  was?: Item | null;
  done: string;
}
/** 取り込むファイルの 1 行 */
export interface FileRow {
  group: string;
  kind: string;
  price: number | null;
  cost: number;
  unit: string;
  no?: string;
  supplier?: string;
  code?: string;
  same?: Item;
  near: Item[];
  nearPick?: number;
  type: "have" | "price" | "ask" | "new";
  choice: string | null;
  done: boolean;
  typed?: boolean;
  given?: string;
  blankKind: boolean;
}
