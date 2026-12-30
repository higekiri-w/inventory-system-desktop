// 検査の見本の裏側。build.mjs が src/lib/bindings と、アプリの窓を閉じる所を差し替える。その場で返事をする。
// 名に「失敗の見本」を入れると失敗する（上の帯を見るため。tour.mjs）
import { everything, moveStock, saveItem, unmove } from "../../data/goods";
import { brands, houses, lateCut } from "../../data/regist";
import type { Item, Move } from "../../data/types";
import { R2, dkey, have, today, ymd } from "../../shared";
import { S, SCENE } from "../../state";
export { MAX_COST_PRICE_CENTI, MAX_SELLING_PRICE } from "../../../lib/bindings.ts"; // 数字は写さない。.ts を付けると、差し替わらない

let last = 100;
interface Now {
  then: (done: (r: unknown) => unknown) => Now;
}
/** その場で済む Promise。then をつなげる */
const at = (r: unknown): Now => ({
  then: (done) => {
    const next = done(r);
    return next && typeof next === "object" && "then" in next ? (next as Now) : at(next);
  },
});
const error = { kind: "internal", message: "", error_id: "E-20261226-120000-abcd" };
export const reply = (name = "", data: object | number | string | null = null) =>
  at(name.includes("失敗の見本") ? { status: "error", error } : { status: "ok", data });
const named = (id: number, name: string) => reply(name, { id, name });
const refuse = (kind: string) =>
  at({ status: "error", error: { kind, message: "", error_id: null } });
const baks = (where: string) =>
  ["2026-12-21", "2026-12-20", "2026-12-19"].map((day) => {
    const name = `inventory_backup_${day.replaceAll("-", "")}_160000.db`;
    return { file_name: name, file_path: where + name, created_at: `${day} 16:00:00` };
  });
let time = "16:00";
let unreadOnce = false;
/** 戻した後の場面。自動でとれず、もう一度戻すと、結果が分からない */
const restored = SCENE === "restored";
// 商品は、画面と同じ物を直す。見本では、ほかの画面が、その動き（moves）と値札の印を読む
const of = (key: string) => {
  const i = everything().find((x) => x.key === key);
  if (!i) throw new Error(`見本に無い商品: ${key}`);
  return i;
};
const size = (i: Item) => (i.unit === "m" ? 100 : 1);
/** 番号を付けた動き。1 回の操作で動いた分は、一緒に戻す。gone は取り消した番号 */
export const moved = new Map<number, [Item, Move][]>();
export const gone = new Set<number>();
const ids = new Map<object, number>();
/** 履歴の行の番号。of は、行の元の物 */
export const idOf = (of: object, ms: [Item, Move][] = []) => {
  let id = ids.get(of);
  if (id === undefined) {
    ids.set(of, (id = ++last));
    if (ms.length) moved.set(id, ms);
  }
  return id;
};
const stock = (key: string, w: string, by: (i: Item) => number) => {
  const i = of(key);
  const m = { w, n: R2(by(i)) };
  moveStock(i, m);
  const id = idOf(m, [[i, m]]);
  return reply("", { id, record_id: id });
};
const back = (id: number) => {
  const ms = moved.get(id);
  if (ms) {
    unmove(ms);
    gone.add(id);
  }
  return reply();
};
const stocks = (id: number) =>
  (moved.get(id) ?? []).map(([i, m]) => {
    const [before, after] = [i.base, R2(i.base - m.n)].map((n) => ({
      stock_quantity: Math.round(n * size(i)),
      ...{ stock_range_low: null, stock_range_high: null },
    }));
    // store の場面では、後の在庫が決まらない
    const [low, high] = [i.base, i.base - m.n].map((n) => Math.round(n * size(i)));
    const range = SCENE === "store" ? { stock_range_low: low, stock_range_high: high } : {};
    return { product_code: i.key, before, after: { ...after, ...range } };
  });
/** 見本の今日。画面が送るのは、この PC の今日 */
const dayOf = (date: string) => {
  const [, m, d] = date.split("-");
  return date === today() ? "今日" : `${+m}月${+d}日`;
};
// store の場面の、店の仕入れ。途中は、選び直す行の在る物・番号を調べられなかった物・読めない物。済みは、入れた物と取り消した物
let unboxed = false;
const rowOf = (k: number, quantity: string) => {
  const i = everything()[k];
  i.key ??= `見本${k}`;
  return {
    ...{ row_id: `${k}`, product_code: i.key, product_name: i.name, quantity },
    ...{ stock_unit: i.unit === "本" ? "hon" : "ball", cost_price: "99999.99" },
    ...{ new_product: null, auto_numbers: [i.no] },
  };
};
const drafts = ["選び直す", "調べられない", "読めない"];
const recs = [1, 2].map((id) => ({
  ...{ id, receiving_date: today(), wholesaler_name: houses.at(0)?.name, supplier_name: null },
  ...{ canceled_at: id === 2 ? "" : null, item_count: 2, piece_total: 19998, length_total_cm: 0 },
}));
export const commands = {
  createSupplier: (name: string) => named(++last, name),
  createWholesaler: (name: string) => named(++last, name),
  renameSupplier: named,
  updateWholesaler: named,
  setSupplierDefaultWholesaler: () => reply(),
  mergePartners: () => reply(),
  undoPartnerMerge: () => reply(),
  listSuppliersWithUsage: () => reply("", []),
  // 仕入れ。中身は画面の中の見本が持つ。問いは、開いている仕入れの締め日と、棚卸しの見本から
  // 数が 9998 の行が在れば、失敗する
  saveReceivingDraft: (r: { revision: number; input: { rows: { quantity: string }[] } }) => {
    const bad = r.input.rows.some((x) => x.quantity === "9998");
    return reply(bad ? "失敗の見本" : "", r.revision + 1);
  },
  listReceivingDrafts: () =>
    reply(
      "",
      drafts.map((draft_id) => ({ draft_id })),
    ),
  getReceivingDraft: (draft_id: string) =>
    draft_id === drafts[2]
      ? refuse("validation")
      : reply("", {
          ...{ draft_id, revision: 1, state: "editing", result: null },
          input: {
            ...{ receiving_date: today(), wholesaler_id: null, supplier_id: brands.at(0)?.id },
            ...{ note: "", rows: [rowOf(0, "9999"), rowOf(5, "9999")] },
          },
          review_row_ids: draft_id === drafts[1] ? null : ["0"],
        }),
  listReceivings: () => reply("", { items: recs, total_count: 2, page: 1, per_page: 200 }),
  getReceivingRecord: () =>
    reply("", {
      ...{ ...recs[0], note: null, supplier_id: null, total_cost: 1999800, items: [] },
      canceled_at: unboxed ? "" : null,
      items: [rowOf(0, ""), rowOf(5, "")].map((r) => ({
        ...{ product_code: r.product_code, product_name: r.product_name, stock_unit: r.stock_unit },
        ...{ quantity: 9999, cost_price_centi: 9999999, stock_before: 9999, stock_after: 19998 },
      })),
    }),
  readReceivingQuestions: (_: unknown, _date: string, keys: string[]) => {
    const { house, day } = S.dv;
    const cut = lateCut(house);
    const late = cut < 31 && dkey(day) > 1200 + cut;
    const counted = keys.map(of).filter((i) => {
      const at = dkey(i.day.replace("今日", "12月22日"));
      return i.count !== null && at >= dkey(day);
    });
    return reply("", {
      year_end_cutoff: late ? (cut ? `12-${cut}` : "11-30") : null,
      counted: counted.map((i) => ({ product_code: i.key, count_id: i.countId ?? 0 })),
    });
  },
  commitReceivingDraft: () => reply("", { receipt: { record_id: ++last } }),
  setReceivingDraftDeleted: (_: string, revision: number) => reply("", revision + 1),
  listBackups: () => reply("", SCENE === "empty" ? [] : baks("このパソコン")),
  listMediumBackups: () => reply("", SCENE === "empty" ? [] : baks("USBメモリ")),
  inspectBackup: () =>
    reply("", {
      quick_check_ok: true,
      product_count: 13,
      last_operation_at: "2026-12-20T15:58:00",
    }),
  getBackupScreenState: () =>
    reply("", {
      last_operation_at: "2026-12-20T18:00:00",
      restored_backup: restored ? "" : null,
      auto_backup: true,
      backup_time: time,
    }),
  getEffectiveBackupDir: () =>
    reply("", "C:\\Users\\mise\\AppData\\Roaming\\com.inventory-system.desktop\\backups"),
  updateSetting: ({ value }: { value: string }) => {
    time = value;
    return reply();
  },
  getAutoBackupFailure: () =>
    reply("", restored ? { message: "自動のバックアップをとれませんでした" } : null),
  // 「見本：次の保存に失敗する」の後は、残せない
  createBackup: () => {
    const bad = S.failNext;
    S.failNext = false;
    return reply(bad ? "失敗の見本" : "", { file_path: "" });
  },
  restoreBackup: ({ backup_path }: { backup_path: string }) =>
    restored
      ? refuse("restore_durability_unknown")
      : reply("", {
          backup_created_at: baks("").find((b) => backup_path.endsWith(b.file_name))?.created_at,
          missing_products: [],
        }),
  updateProduct: (key: string, { selling_price: price }: { selling_price: number }) => {
    const i = of(key);
    // 37 の SPEC-RITEM-D3 の表。見本に、範囲の在庫は無い
    const tag = i.tagWait ? i.tag : i.price;
    saveItem(i, { price, tagWait: !!tag && tag !== price && have(i) > 0 });
    return reply();
  },
  setDiscontinued: (key: string, gone: boolean) => {
    saveItem(of(key), { gone });
    return reply();
  },
  saveStockCount: (r: { product_code: string; count_value: number }) =>
    stock(r.product_code, "今日 数を直した", (i) => r.count_value / size(i) - have(i)),
  createDisposal: ({
    disposal_date: date,
    items: [r],
  }: {
    disposal_date: string;
    items: { product_code: string; quantity: number }[];
  }) => stock(r.product_code, `${dayOf(date)} 廃棄・破損`, (i) => -r.quantity / size(i)),
  getDisposalRecord: (id: number) => {
    const [[i, m]] = moved.get(id) ?? [];
    const [, month, d] = /(\d+)月(\d+)日/.exec(m.w) ?? [];
    return reply("", {
      canceled_at: gone.has(id) ? "" : null,
      disposal_date: month ? ymd(2026, +month, +d) : today(),
      items: [{ quantity: Math.round(-m.n * size(i)), cost_price_centi: Math.round(i.cost * 100) }],
    });
  },
  // 取り消す前のダイアログに出す、今と後の在庫
  previewStockCountCancel: (id: number) => reply("", stocks(id)[0]),
  previewRecordCancel: (_kind: string, id: number) =>
    reply("", { stock_warnings: [], stocks: stocks(id) }),
  cancelStockCount: (id: number) => back(id),
  cancelInventoryRecord: (kind: string, id: number) => {
    unboxed ||= kind === "receiving_record";
    return back(id);
  },
  getProduct: (key: string) => {
    const i = of(key);
    // store の場面の 2 つ目の商品は、1 度目だけ読めない（取り消した後の「もう一度読む」を見るため）
    if (SCENE === "store" && i === everything()[1] && !unreadOnce) {
      unreadOnce = true;
      return reply("失敗の見本");
    }
    return reply("", {
      stock_quantity: Math.round(i.base * size(i)),
      stock_unit: i.unit === "m" ? "m" : "pcs",
      stock_range_low: null,
      stock_range_high: null,
      selling_price: i.price,
      is_discontinued: !!i.gone,
    });
  },
};
export const getCurrentWindow = () => ({ destroy: () => undefined });
