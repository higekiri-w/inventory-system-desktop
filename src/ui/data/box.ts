// 仕入れの記録と、店のデータへ送る要求（UI-RCV-D1〜D6）
import {
  commands,
  MAX_COST_PRICE_CENTI,
  type CommittedReceipt,
  type DraftInput,
  type DraftLine,
  type ProductStockUnit,
  type ReceivingDraft,
  type ReceivingRecordDetail,
} from "../../lib/bindings";
import { R2, amount, dayName, have, today, ymd } from "../shared";
import { on } from "../state";
import type { Win } from "../confirm";
import { UNIT, all, askItem, askNow, key, moveStock, newItem, saveItem } from "./goods";
import { sends } from "./price";
import { brands, houses } from "./regist";
import type { Job, Reply } from "./send";
import type { Change, Delivery, Item, Line, Qty } from "./types";

export const ln = (i: Item, arrived: number | null, o: Partial<Line> = {}): Line => ({
  i,
  arrived,
  slip: null,
  put: 0,
  added: 0,
  choice: null,
  settled: false,
  oldCost: null,
  priceChoice: null,
  tagged: null,
  log: null,
  ...o,
});
export const deliveries: Delivery[] = [];

// ---- 数と日の決まり
/** 1 行に入れられる数。これを越える字は、読んだ番号か打ち間違い */
export const MAX_QTY = 9999;
/** 伝票の原価。小数 2 桁まで、上限は裏側と同じ */
export const readCost = (v: string) => amount(v, "原価", MAX_COST_PRICE_CENTI / 100);
/** この行の原価。打っていなければ、商品の原価 */
export const costOf = (l: Line) => l.cost ?? l.i.cost;
/** 今日。見本の日は決めてある */
export const now = () => (on("boxRest") ? "2026-12-22" : today());
/** 届いた日に選べる、いちばん前の日 */
export const oldest = () => `${+now().slice(0, 4) - 1}${now().slice(4)}`;
/** 届いた日に選べる日か */
export const dayOk = (v: string) => v >= oldest() && v <= now();
export const BAD_DAY = "1年前から今日までの日を選ぶ";
/** 届いた日。見本は「12月22日」の形だけを持つ */
export const dateOf = (d: Delivery) => {
  const [, m, n] = /(\d+)月(\d+)日/.exec(d.day) ?? [];
  return d.date ?? (m ? ymd(2026, +m, +n) : "");
};
export const short = (l: Line): number =>
  l.slip !== null && l.arrived !== null && l.arrived < l.slip ? R2(l.slip - l.arrived) : 0;
export const over = (l: Line): number =>
  l.slip !== null && l.arrived !== null && l.arrived > l.slip ? R2(l.arrived - l.slip) : 0;
/** 在庫に入れてよい数。余りは、買い取ると決めるまで入れない */
export const target = (l: Line): number =>
  l.arrived === null ? l.put : over(l) && l.choice !== "buy" ? (l.slip ?? 0) : l.arrived;
export const pending = (l: Line): number => R2(target(l) - l.put);
export const moves = (d: Delivery) => d.lines.filter((l) => pending(l) !== 0);
/** 伝票の日付が、問屋の年内の境までか。聞くかは裏側が決める。境が変わると、聞き直す */
export const yearOf = (d: Delivery) => {
  const cut = d.asked?.cut;
  return { cut, v: cut && d.year?.[0] === cut ? d.year[1] : undefined };
};
/** これから足す分を、もう数えたか。聞くかは裏側が決める。at（数えた記録と数）が変わると、聞き直す */
export const countOf = (d: Delivery, l: Line) => {
  const id = d.asked?.counted.get(l.i.key);
  const asks = pending(l) > 0 && id !== undefined;
  const at = [l.put, target(l), id, l.i.countId].join("|");
  return { asks, at, id, v: asks && l.counted?.[0] === at ? l.counted[1] : undefined };
};
/** 在庫に足す数。もう数えた分は足さず、減らすときは前に足した分までにする */
export const adds = (d: Delivery, l: Line) =>
  countOf(d, l).v === "yes" ? 0 : Math.max(pending(l), -l.added);
/** 在庫に n を足した数。範囲の在庫は、両端に足す */
export const plus = (i: Item, n: number): Qty =>
  i.range?.map((x) => R2(x + n)).join("〜") ?? R2(have(i) + n);
/** この行の売価。打っていなければ、商品の売価 */
export const priceOf = (l: Line) => (l.price === undefined ? l.i.price : l.price);
/** 値札を替えた。仕入れで、店にある商品の売価を変えるのは、ここだけ */
export const saveTag = (l: Line) => {
  const price = priceOf(l);
  saveItem(l.i, { price, tagWait: false });
  saveLine(l, { price: undefined, tagged: { price, reg: sends(l.i) } });
};
/** 前の原価。今の原価と同じなら、知らせることも、売価を決め直すことも無い */
export const costWas = (l: Line) => (l.oldCost === l.i.cost ? null : l.oldCost);
/** 売価をこれから替える行。打ち間違いは、値札を替えるときに確かめる */
export const tagLeft = (l: Line) => costWas(l) !== null && l.priceChoice === "change" && !l.tagged;
/** 在庫に入れる商品 */
export const incoming = (d: Delivery) => {
  const year = yearOf(d);
  return moves(d).map((l) => ({
    who: l,
    no: l.i.no,
    was: { have: plus(l.i, 0) },
    to: {
      n: pending(l),
      add: adds(d, l),
      counted: countOf(d, l).v,
      countId: countOf(d, l).id,
      price: l.i.price,
      cost: costOf(l),
      inYear: year.v ? year.v === "yes" : l.inYear,
    },
  })) satisfies Change<Line>[];
};

/** いま在庫に入れられない訳 why と、直しに戻る所 to（行の順か、欄の id）。入れてよければ null（UI-RCV-D5）。
 *  下の帯のボタン・窓を出す直前・確定の要求の 3 つが、これだけを見る。条件を足すなら、ここに足す */
export const blockOf = (d: Delivery): { why: string; to: number | string } | null => {
  if (on("boxRest")) return null; // 見本は、数の決まった分だけを入れられる
  if (d.old || !d.lines.length) return { why: "", to: "bq" };
  if (!dayOk(dateOf(d))) return { why: BAD_DAY, to: "bday" };
  const pick = d.lines.filter((l) => l.pick);
  if (pick.length)
    return { why: `選び直す商品が${pick.length}つあります。`, to: d.lines.indexOf(pick[0]) };
  if (d.blind) return { why: "読んだ番号の商品を、確かめられませんでした。", to: "bagain" };
  const left = d.lines.filter((l) => !l.arrived); // 読めない字の行も null
  if (!left.length) return null;
  return { why: `数がまだの商品が${left.length}つあります。`, to: d.lines.indexOf(left[0]) };
};

/** 途中の仕入れを残す。商品が 1 つも無ければ一覧から外す。相手を選んだだけの仕入れは残らない */
const keepDelivery = (d: Delivery) => {
  const k = deliveries.indexOf(d);
  if (d.lines.length && k < 0) deliveries.unshift(d);
  if (!d.lines.length && k >= 0) deliveries.splice(k, 1);
};
export const removeDelivery = (d: Delivery) => {
  const at = deliveries.indexOf(d);
  if (at >= 0) deliveries.splice(at, 1);
  return at;
};
/** 別の物に入れ替える */
const swapDelivery = (d: Delivery, to: Delivery) => {
  const at = deliveries.indexOf(d);
  if (at >= 0) deliveries.splice(at, 1, to);
};
export const restoreDelivery = (d: Delivery, at: number) => {
  deliveries.splice(Math.max(at, 0), 0, d);
};
export const saveDelivery = (d: Delivery, v: Partial<Delivery>) => {
  Object.assign(d, v);
};
/** 行を足し、足した行の番号を返す */
export const addLine = (d: Delivery, l: Line) => {
  d.lines.push(l);
  keepDelivery(d);
  return d.lines.length - 1;
};
export const dropLine = (d: Delivery, k: number) => {
  d.lines.splice(k, 1);
  keepDelivery(d);
};
/** 仕入れの 1 行を直す。画面は行へ直接書かず、いつもここを通す */
export const saveLine = (l: Line, v: Partial<Line>) => {
  Object.assign(l, v);
};
/** 見本の在庫に入れる。取り消す関数を返す */
export const receive = (d: Delivery, list: ReturnType<typeof incoming>) => {
  const was = list.map(({ who: { i, put, added, log, inYear } }) => {
    const { draft, base, moves } = i;
    return { line: { put, added, log, inYear }, item: { draft, base, moves } };
  });
  for (const { who: l, to } of list) {
    const { n, add, inYear } = to;
    const a = have(l.i);
    moveStock(l.i, { w: "今日 仕入れた", n: add, got: n, d, l });
    saveItem(l.i, { draft: false });
    const log: Line["log"] = [a, have(l.i)];
    saveLine(l, { put: R2(l.put + n), added: R2(l.added + add), log, counted: undefined, inYear });
  }
  return () => {
    list.forEach(({ who: l }, k) => {
      saveLine(l, was[k].line);
      Object.assign(l.i, was[k].item);
    });
  };
};
/** 見本の、前に入れた仕入れを取り消す。同じ中身の、途中の仕入れを返す */
export const unreceive = (d: Delivery) => {
  for (const l of d.lines) {
    const moves = l.i.moves.filter((m) => m.l !== l);
    saveItem(l.i, { base: R2(l.i.base - l.added), moves });
    saveLine(l, { put: 0, added: 0, log: null, counted: undefined });
  }
  const to: Delivery = { ...d, old: undefined, year: undefined };
  swapDelivery(d, to);
  return to;
};

// ---- 店のデータへ送る要求
const unitOf = (unit: string) =>
  (Object.keys(UNIT) as ProductStockUnit[]).find((k) => UNIT[k] === unit) ?? "pcs";
const idOf = (d: Delivery) => (d.id ??= crypto.randomUUID());
const whatOf = (d: Delivery) => `${d.house}の仕入れ`;
const byKey = (k: string | null) => all().find((i) => i.key === k);
const FROM = { wholesaler: null, maker: null };
/** その時の仕入れの全部 */
const inputOf = (d: Delivery): DraftInput => ({
  receiving_date: dateOf(d),
  wholesaler_id: d.from?.wholesaler ?? null,
  supplier_id: d.from?.maker ?? null,
  note: d.note ?? "",
  rows: d.lines.map((l) => ({
    row_id: (l.row ??= crypto.randomUUID()),
    product_code: key(l.i),
    product_name: l.i.name,
    stock_unit: unitOf(l.unit ?? l.i.unit),
    quantity: l.typed ?? String(l.arrived ?? ""),
    cost_price: String(costOf(l)),
    new_product: null,
    auto_numbers: l.auto ?? [],
  })),
});
/** 読んである商品に無い物。名だけを見せる */
const ghost = (name: string, unit: string, code: string): Item => ({
  ...newItem({
    ...{ name, unit, group: name, kind: "", size: "", color: "", no: "", supplier: "" },
    ...{ base: 0, price: null, cost: 0 },
  }),
  key: code,
  gone: true,
});
/** 裏側の行の商品。読んである商品に無ければ、名だけの物 */
export const itemOf = (code: string, name: string, unit: ProductStockUnit) =>
  byKey(code) ?? ghost(name, UNIT[unit], code);
const lineOf = (r: DraftLine, review: string[]): Line => {
  const unit = UNIT[r.stock_unit];
  const i = byKey(r.product_code);
  const n = amount(r.quantity, unit, MAX_QTY);
  const other = !!i && i.unit !== unit;
  return ln(i ?? ghost(r.product_name, unit, r.product_code ?? ""), n.why ? null : n.n, {
    typed: n.why ? r.quantity : undefined,
    cost: readCost(r.cost_price).n ?? undefined,
    row: r.row_id,
    auto: r.auto_numbers,
    pick: !i || other || review.includes(r.row_id),
    unit: other ? unit : undefined,
  });
};
/** 途中の仕入れに、読んだ中身を入れる */
const fill = (d: Delivery, r: ReceivingDraft) => {
  const { wholesaler_id: w, supplier_id: m, receiving_date: date, note, rows } = r.input;
  const house = w === null ? brands.find((b) => b.id === m) : houses.find((h) => h.id === w);
  return Object.assign(d, {
    ...{ id: r.draft_id, rev: r.revision, from: { wholesaler: w, maker: m }, note },
    ...{ house: house?.name ?? "", date, day: dayName(date, now()) },
    blind: r.review_row_ids === null,
    lines: rows.map((x) => lineOf(x, r.review_row_ids ?? [])),
  });
};
const blank = (): Delivery => ({ house: "", day: "", lines: [] });
/** 途中の 1 件を読む。renamed は、名だけが替わった行が在るか */
export const askDraft = async (id = ""): Promise<Reply<{ d: Delivery; renamed: boolean }>> => {
  const r = await commands.getReceivingDraft(id);
  if (r.status === "error") return r;
  const d = fill(blank(), r.data);
  const renamed = d.lines.some((l, k) => l.i.name !== r.data.input.rows[k].product_name);
  return { status: "ok", data: { d, renamed } };
};
const PAGE = 200; // 裏側の上限
/** 途中の全部と、済みの新しい 200 件 */
export const askBoxes = async (): Promise<Reply<Delivery[]>> => {
  const found: Delivery[] = [];
  for (let page = 1, more = true; more; page++) {
    const r = await commands.listReceivingDrafts("active", page);
    if (r.status === "error") return r;
    more = r.data.length === PAGE;
    for (const x of r.data) {
      const one = await askDraft(x.draft_id).catch(() => null);
      // 読めない 1 件で、ほかを失わない
      if (one?.status !== "ok") found.push({ ...blank(), bad: true });
      else if (one.data.d.lines.length) found.push(one.data.d);
    }
  }
  const r = await commands.listReceivings(1, PAGE, null, null);
  if (r.status === "error") return r;
  for (const x of r.data.items)
    found.push({
      ...blank(),
      house: x.wholesaler_name ?? x.supplier_name ?? "",
      ...{ date: x.receiving_date, day: dayName(x.receiving_date, now()), old: true },
      rec: {
        ...{ id: x.id, gone: x.canceled_at !== null, lines: x.item_count },
        ...{ pieces: x.piece_total, metres: x.length_total_cm / 100 },
      },
    });
  return { status: "ok", data: found };
};
const fromOf = (r: ReceivingRecordDetail) => ({
  wholesaler: houses.find((h) => h.name === r.wholesaler_name)?.id ?? null,
  maker: r.supplier_id,
});
/** 入れた 1 件を、記録の番号だけで読む。数・前後・金額は、記録の値 */
export const askRecord = async (id: number): Promise<Reply<Delivery>> => {
  const r = await commands.getReceivingRecord(id);
  if (r.status === "error") return r;
  const { receiving_date: date } = r.data;
  const lines = r.data.items.map((x) => {
    const unit = UNIT[x.stock_unit];
    const n = (v: number | null) => (unit === "m" ? (v ?? 0) / 100 : (v ?? 0));
    const i = itemOf(x.product_code, x.product_name, x.stock_unit);
    const log: Line["log"] = x.stock_after === null ? null : [n(x.stock_before), n(x.stock_after)];
    const cost = x.cost_price_centi / 100;
    return ln(i, n(x.quantity), { put: n(x.quantity), log, cost });
  });
  return {
    status: "ok",
    data: {
      house: r.data.wholesaler_name ?? r.data.supplier_name ?? "",
      ...{ date, day: dayName(date, now()), old: true, from: fromOf(r.data) },
      ...{ note: r.data.note ?? "", lines },
      rec: {
        ...{ id, gone: r.data.canceled_at !== null, lines: lines.length },
        ...{ pieces: 0, metres: 0, yen: r.data.total_cost }, // 数の合計は、一覧だけが使う
      },
    },
  };
};
/** 途中を残す。版は、前の保存の返事で進むので、送る時の値を使う。show は、読んだ中身に戻した後に描く */
export const keepJob = (d: Delivery, show: () => void): Job<number> => {
  const input = inputOf(d);
  const id = idOf(d);
  return {
    to: id,
    what: whatOf(d),
    ask: () => commands.saveReceivingDraft({ draft_id: id, revision: d.rev ?? 0, input }),
    look: async (reset) => {
      const r = await commands.getReceivingDraft(id);
      if (r.status === "error") {
        // まだ 1 度も書けていない下書き
        const none = !d.rev && typeof r.error !== "string" && r.error.kind === "not_found";
        if (!none) return r;
        if (reset) {
          // 裏側に無いので、空の新しい仕入れに戻す。次に打った物は、新しい ID で書く
          Object.assign(d, { id: undefined, lines: [] });
          keepDelivery(d);
          show();
        }
        return { status: "ok", data: null };
      }
      const wrote = r.data.revision > (d.rev ?? 0);
      if (!wrote && reset) {
        fill(d, r.data);
        show();
      }
      return { status: "ok", data: wrote ? r.data.revision : null };
    },
    done: (rev) => {
      d.rev = rev;
    },
  };
};
/** 在庫に入れる前に、聞くことを読む */
export const questionsJob = (d: Delivery, done: () => void): Job<unknown> => ({
  read: true,
  what: whatOf(d),
  ask: () =>
    commands
      .readReceivingQuestions(
        d.from?.wholesaler ?? null,
        dateOf(d),
        moves(d).map((l) => key(l.i)),
      )
      .then((r) => {
        if (r.status === "ok") {
          const counted = new Map(r.data.counted.map((c) => [c.product_code, c.count_id]));
          d.asked = { cut: r.data.year_end_cutoff, counted };
        }
        return r;
      }),
  done,
});
export type Incoming = ReturnType<typeof incoming>;
/** 窓で決めた一覧を入れる。鍵は、決めた時に 1 つ。rev は、窓に出した中身の版。後から替わっていれば、裏側が断る */
export const commitJob = (
  d: Delivery,
  rev: number,
  w: Win<Incoming>,
  done: (id: number) => void,
): Job<CommittedReceipt> => {
  const cut = yearOf(d).cut;
  const id = idOf(d);
  const no = blockOf(d);
  // 裏側へ送らずに断る。画面は、裏側が断った時と同じに出す
  const error = { field: null, error_id: null, stocktake_recovery: null };
  const req = {
    draft_id: id,
    revision: rev,
    idempotency_key: crypto.randomUUID(),
    confirmations: [],
    year_answer: cut && w.ask?.v ? { cutoff: cut, next_year: w.ask.v === "no" } : null,
    count_answers: w.list.flatMap(({ to }) =>
      to.countId !== undefined && to.counted
        ? [{ count_id: to.countId, included: to.counted === "yes" }]
        : [],
    ),
  };
  return {
    to: id,
    what: whatOf(d),
    ask: () =>
      no
        ? Promise.resolve({
            status: "error",
            error: { kind: "validation", message: no.why, ...error },
          })
        : commands.commitReceivingDraft(req),
    look: async () => {
      const r = await commands.getReceivingDraft(id);
      return r.status === "error" ? r : { status: "ok", data: r.data.result ?? null };
    },
    done: ({ receipt }) => {
      done(receipt.record_id);
    },
  };
};
/** 入れた。もう直せない */
export const committed = (d: Delivery, id: number, list: Incoming) => {
  for (const { who: l, was, to } of list)
    saveLine(l, { put: to.n, log: [was.have, plus(l.i, to.add)] });
  d.old = true;
  d.rec = { id, gone: false, lines: list.length, pieces: 0, metres: 0 };
};
/** 商品を 1 つずつ読み直し、今の値を入れる */
const refresh = async (items: Item[], ask: typeof askItem): Promise<Reply<true>> => {
  for (const i of items) {
    const r = await ask(i);
    if (r.status === "error") return r;
    saveItem(i, r.data);
  }
  return { status: "ok", data: true };
};
/** 入れた商品を読み直す。読めなければ、窓を読み直す（UI-WRITE-D7） */
export const stockJob = (list: Incoming, done: () => void): Job<true> => ({
  read: true,
  ask: () =>
    refresh(
      list.map((x) => x.who.i),
      askNow,
    ),
  done,
});
/** 消すか、元に戻す。元に戻すときは、今の版を読んでから送る。消した後にまとめると、版が進む（D-209） */
export const deleteJob = (d: Delivery, gone: boolean, done: () => void): Job<number> => {
  const id = idOf(d);
  const look = async (): Promise<Reply<number | null>> => {
    const r = await commands.getReceivingDraft(id);
    if (r.status === "error") return r;
    return { status: "ok", data: (r.data.state === "deleted") === gone ? r.data.revision : null };
  };
  return {
    to: id,
    what: whatOf(d),
    ask: gone
      ? () => commands.setReceivingDraftDeleted(id, d.rev ?? 0, true)
      : async () => {
          const r = await commands.getReceivingDraft(id);
          if (r.status === "error") return r;
          return commands.setReceivingDraftDeleted(id, r.data.revision, false);
        },
    look,
    done,
  };
};
/** 入れた仕入れを取り消し、同じ中身を、途中の仕入れ to に書く。取り消す → 記録を読む → 下書きを書く、の 3 つで 1 件（UI-RCV-D6）。
 *  下書きの ID と中身は、いつも同じなので、下書きは 1 つしかできない。書けても断られても、入っていた商品を読み直す */
export const cancelJob = (d: Delivery, to: Delivery, done: () => void): Job<number> => {
  const record = d.rec?.id ?? 0;
  const id = idOf(to);
  const input = inputOf(to);
  /** 取り消してあれば、下書きまで書いて版を返す。まだなら、何も書かずに null */
  const finish = async (): Promise<Reply<number | null>> => {
    const r = await commands.getReceivingRecord(record);
    if (r.status === "error") return r;
    const gone = r.data.canceled_at !== null;
    if (d.rec) d.rec.gone = gone;
    const wrote = gone
      ? await commands.saveReceivingDraft({ draft_id: id, revision: 0, input })
      : { status: "ok" as const, data: null };
    if (wrote.status === "error") return wrote;
    const read = await refresh(
      d.lines.map((l) => l.i),
      askItem,
    );
    return read.status === "error" ? read : wrote;
  };
  /** 取り消しの、断りか失敗の返事。まだ取り消していないと分かって、出すまで持つ */
  let no: Extract<Reply<never>, { status: "error" }> | null = null;
  return {
    to: id,
    what: `${whatOf(d)}の取り消し`,
    ask: async () => {
      // もう返事が在るのは、look で、まだ取り消していないと分かった時。送り直さずに出す
      if (!no) {
        const r = await commands.cancelInventoryRecord("receiving_record", record);
        if (r.status === "error") no = r; // 後の読取りが例外で終わっても残るように、先に持つ
        const v = await finish();
        if (v.status === "ok" && v.data !== null) return { status: "ok", data: v.data };
        // 取り消せたかも分からない。失敗とは言わず、返事を失った時と同じに look で確かめる（UI-WRITE-D11 の 5）
        if (v.status === "error" || !no) throw new Error("取り消した後を確かめられない");
      }
      const r = no;
      no = null;
      return r;
    },
    look: finish,
    done: (rev) => {
      to.rev = rev;
      done();
    },
  };
};
/** 取り消す仕入れと同じ中身の、途中の仕入れ。原価も行が持つ */
export const copyOf = (d: Delivery): Delivery => ({
  ...blank(),
  ...{ house: d.house, day: d.day, date: d.date, from: d.from, note: d.note },
  lines: d.lines.map((l) => ln(l.i, l.arrived, { cost: costOf(l) })),
});
/** 新しい仕入れ。相手は、問屋か、直接届いたメーカー */
export const newDelivery = (house: string, direct: boolean): Delivery => ({
  ...blank(),
  ...{ house, day: dayName(now(), now()), date: now() },
  from: {
    ...FROM,
    ...(direct
      ? { maker: brands.find((b) => b.name === house)?.id ?? null }
      : { wholesaler: houses.find((h) => h.name === house)?.id ?? null }),
  },
});
