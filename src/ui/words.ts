// 画面に出す文（D-253 の 1）。画面からは名で呼ぶ。今は、取り消す前のダイアログの分だけ。前から在る文は、整理の PR が移す
import type { StockHistoryGroup } from "./data/hist";

/** 取り消す前の小さいダイアログ（UI-WRITE-D12） */
export const UNDO = {
  /** 題。ばらした記録は、見本だけ */
  record: {
    disposed: "廃棄・破損を取り消しますか",
    adjusted: "数を直した記録を取り消しますか",
    transferred: "ばらした記録を取り消しますか",
  } as Partial<Record<StockHistoryGroup, string>>,
  repriced: "売価の変更を取り消しますか",
  /** 行の見出し */
  item: "商品",
  what: "記録",
  stock: "在庫",
  hist: "在庫の履歴",
  price: "売価",
  /** 「記録」の行 */
  line: (day: string, what: string, n: string) => `${day}　${what}　${n}`,
  change: (a: string, b: string) => `売価の変更　${a} → ${b}`,
  /** 今と後の値の頭に付ける、読み上げにだけ出す字 */
  now: "今 ",
  after: "後 ",
  same: "変わりません",
  gone: "この記録が消えます",
  close: "閉じる",
  go: "取り消す",
};
