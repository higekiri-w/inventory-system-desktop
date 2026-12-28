// 画面の状態。1 つの file だけが使う物も入っている。描くときに読むだけの入れ物で、欄の中身は持たない
import type { Kept } from "./confirm";
import type { Bill, Delivery, Item, Link, Move } from "./data/types";
import type { Go } from "./screens/shell";

/** 見本の場面。empty 使い始めの日 / store 店の版のまま / loading 開いている途中 / broken 開けないとき */
export const SCENE = window.location.hash.replace("#", "");

/** 店のデータにつないだ所。画面の名と、1 つの画面の中の分け目。見本（check/sample）は all で全部を出す。
 *  つなぐ PR が 1 つずつ足し、全部つないだら on ごと消す。
 *  goodsEdit 備考・処分価格・知らせる数を直す / list 商品の一覧の計画で増える欄 /
 *  boxRest 伝票の数・足りない・余り・一部だけ入れる・商品の原価と売価を替える・廃番をやめて足す */
export const live = new Set<Go | "goodsEdit" | "list" | "boxRest" | "all">([
  "goods",
  "vendor",
  "backup",
  "boxes",
  "box",
]);
export const on = (part: Parameters<typeof live.has>[0]) => live.has("all") || live.has(part);

export interface State {
  /** 取り消せる直前の操作 */
  back: { item?: Item; run: () => void } | null;

  // 仕入れ
  /** 開いている仕入れ */
  dv: Delivery;
  /** 右に大きく出している商品 */
  cur: number;
  /** 在庫に入れた直後だけ、右に出す結果 */
  result: Kept["rows"] | null;
  /** 最後に消した仕入れと、元の場所。次の 1 件を消すまで、画面を移っても残る */
  bgone: [Delivery, number] | null;

  // 商品
  pick: Item;
  adding: boolean;
  /** 絞り込みを開いている */
  nshow: boolean;
  /** 選んでいるまとまり */
  ser: string | null;
  /** whole は、裏側へ送る整数（m は cm） */
  job: { type: string; v: number | null; whole: number } | null;
  split: {
    n: number | null;
    to: { i: Item; n: number | null; per?: number; bad?: boolean }[];
  } | null;
  said: string;
  onceBack: { i: Item; was: Partial<Item> } | null;

  // 1 つずつ登録・まとめて登録・CSV
  redit: Item | null;
  rdone: Item | null;
  rnone: boolean;
  rpick: boolean;
  rparton: boolean;
  keepForm: boolean;
  /** 「まとめて登録」を開いた仕入れ */
  kfrom: Delivery | null;
  started: boolean;
  iresult: string[][] | null;

  // 取引先
  vnew: boolean;
  vmerge: string | null;
  vundo: (() => void) | null;

  // 棚卸しと紙
  tpick: Item;
  draft: number | null;
  scanned: boolean;
  onlyLeft: boolean;
  tsaid: string;
  closing: boolean;
  takeDone: boolean;
  tzero: boolean;
  tset: Set<Item>;
  /** 終えたときの一覧と合計 */
  tfix: {
    rows: {
      name: string;
      no: string;
      maker: string;
      unit: string;
      price: number | null;
      cost: number;
      n: number;
    }[];
    sum: number;
    gross: number;
    late: { house: string; day: string; name: string; n: number; unit: string }[];
  } | null;
  tprinted: boolean;

  // 履歴・売価・レジ
  /** 選んでいる履歴 */
  wpick: { i: Item; m?: Move; b?: Bill; d?: Delivery } | null;
  xres: string[][] | null;
  xback: (() => void) | null;
  links: Link[];
  lpick: number;
  lback: (() => void) | null;

  // 設定とバックアップ
  cpick: string;
  cdept: string;
  csaid: string;

  // 保存の失敗
  failNext: boolean;
  lostBy: (() => void) | null;
  leaving: HTMLElement | null;
}
/** 始めの値は、使う組の file が入れる */
export const S = {} as State;
