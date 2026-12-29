// 在庫の履歴を読む所と、行の形（UI-HIST-D1〜D7）
import {
  commands,
  type StockHistoryGroup,
  type StockHistoryKind,
  type StockHistoryQuery,
  type StockHistoryRow,
} from "../../lib/bindings";
import { dayName, ymd } from "../shared";
import { itemOf, now } from "./box";
import { UNIT } from "./goods";
import { whyOf } from "./load";
import type { Happened } from "./types";

export type { StockHistoryGroup, StockHistoryKind };

/** 裏側の整数を、画面の数に。m の商品は cm で来る */
const shownIn = (unit: StockHistoryRow["stock_unit"], n: number) => (unit === "m" ? n / 100 : n);

/** 1 商品の、今日の `list_stock_history` の行を受けて「今日、2玉届いて、1玉捨てました。」を返す。届いた分も捨てた分も無ければ空の字（UI-HIST-D7） */
export function todayText(rows: StockHistoryRow[]): string {
  const sum = (group: StockHistoryRow["group"]) => {
    const v = rows.filter((r) => r.group === group);
    const n = v.reduce((a, r) => a + Math.abs(r.item.movement?.quantity ?? 0), 0);
    return n ? `${shownIn(v[0].stock_unit, n)}${UNIT[v[0].stock_unit]}` : "";
  };
  const [got, lost] = [sum("received"), sum("disposed")];
  if (!got && !lost) return "";
  return `今日、${got && `${got}届${lost ? "いて、" : "きました。"}`}${lost && `${lost}捨てました。`}`;
}

/** 何があったか。裏側の group だけから決める（UI-HIST-D4） */
export const WHAT: Record<StockHistoryGroup, string> = {
  received: "仕入れた",
  disposed: "廃棄・破損",
  transferred: "ばらした",
  adjusted: "数を直した",
  stocktaken: "棚卸しで数えた",
  registered: "登録したときの数",
};
/** 元の記録。種類と番号がそろっていなければ null */
const recordOf = ({ group, item: { movement: m, count } }: StockHistoryRow) => {
  const kind = { received: "receiving_record", disposed: "disposal_record" }[group as string];
  return count ? count.id : kind && m?.reference_type === kind ? m.reference_id : null;
};
/** sample は、検査の見本（check/sample/hist.ts）だけが付ける。会計から在庫を動かす PR が消す */
export function toRow(r: StockHistoryRow & { sample?: Partial<Happened> }): Happened {
  const { kind, business_date: date, saved_at, movement: m, count } = r.item;
  const [saved, time = ""] = saved_at.split("T");
  const n = (v: number) => shownIn(r.stock_unit, v);
  return {
    i: itemOf(r.product_code, r.product_name, r.stock_unit),
    ...{ kind, group: r.group, record: recordOf(r), what: WHAT[r.group] },
    id: m?.id ?? count?.id ?? 0,
    ...{ date, day: dayName(date, now()) },
    at: saved === date ? `${+time.slice(0, 2)}時${time.slice(3, 5)}分` : "",
    late: saved && saved !== date ? `${dayName(saved, now())}に入力しました` : "",
    n: m && n(m.quantity),
    after: n(m?.stock_after ?? count?.count_value ?? 0),
    ...r.sample,
  };
}
/** 記録の番号で取り消せる行。廃棄と、終えた棚卸しに使っていない数だけ（UI-HIST-D6） */
export const undoable = (e: Happened) =>
  e.record !== null && (e.group === "disposed" || e.group === "adjusted");
export const sameRow = (a: Happened, b: Happened | null) => a.kind === b?.kind && a.id === b.id;

/** 今日を入れた n 日の、初めの日 */
export const since = (n: number) => {
  const [y, m, d] = now().split("-").map(Number);
  const t = new Date(y, m - 1, d - n + 1);
  return ymd(t.getFullYear(), t.getMonth() + 1, t.getDate());
};
type Query = Pick<StockHistoryQuery, "product_codes" | "date_from" | "group" | "per_page">;
/** 読めた物か、読めなかった訳 */
export type Answer = { items: StockHistoryRow[]; total_count: number } | { why: string };
/** 1 つずつ読む口（UI-HIST-D3）。読んでいる間に頼まれたら、終わってから、いちばん新しい頼みで 1 回だけ読み、前の返事は渡さない。
 *  slow は、頼んでから 0.5 秒たっても渡せないとき。await にしないのは、検査の見本が、その場で返事をするため */
export function reader(slow?: () => void) {
  let want: { q: Query; got: (a: Answer) => void } | null = null;
  let busy = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const stop = () => {
    want = null;
    clearTimeout(timer);
    timer = undefined;
  };
  const start = () => {
    if (busy || !want) return;
    const me = want;
    busy = true;
    const end = (a: Answer) => {
      busy = false;
      if (want !== me) {
        start();
        return;
      }
      stop();
      me.got(a);
    };
    commands.listStockHistory({ ...me.q, date_to: null, page: 1 }).then(
      (r) => {
        end(r.status === "ok" ? r.data : { why: whyOf(r.error) });
      },
      () => {
        end({ why: "" });
      },
    );
  };
  return {
    /** もう要らない。読みかけの返事も渡さない */
    stop,
    ask: (q: Query, got: (a: Answer) => void) => {
      want = { q, got };
      if (slow)
        timer ??= setTimeout(() => {
          timer = undefined; // 次に頼まれた時に、また計る
          slow();
        }, 500);
      start();
    },
  };
}
