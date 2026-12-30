// @vitest-environment happy-dom
// 仕入れ（UI-02）。店の版の入口を開き、裏側だけを作り物にする（UI-RCV-D1〜D6）。
// 作り物の裏側は、下書き・記録・在庫を持ち、版と再送の鍵を本物と同じに断る。1 回ずつ、失敗・断り・返事なし・待たせるを選べる。
// 送った物は、いつも列を丸ごと比べる。列そのものの動きは send.test.ts が見る
import { mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { DraftCommit, DraftInput, DraftSave } from "../../lib/bindings";
import * as mouse from "./mouse";

type Unit = "ball" | "m" | "pcs";
const item = (
  key: string,
  name: string,
  no: string,
  stock: number,
  cost: number,
  o: { unit?: Unit; range?: [number, number]; gone?: boolean; price?: number } = {},
) => ({
  product_code: `KEY-${key}`,
  jan_code: no,
  instore_code: null as string | null,
  name,
  department_name: "糸",
  supplier_name: "甲社",
  selling_price: o.price ?? 9000,
  cost_price_centi: cost,
  maker_code: null,
  stock_quantity: stock,
  stock_unit: o.unit ?? "ball",
  is_discontinued: o.gone ?? false,
  stock_range_low: o.range?.[0] ?? null,
  stock_range_high: o.range?.[1] ?? null,
});
const NO = {
  red: "2900000000011",
  blue: "2900000000028",
  twin: "4900000000013",
  gone: "4900000000020",
  tape: "4900000000037",
  range: "4900000000044",
};
interface Row {
  code: string;
  qty: number;
  cost: number;
  before: number;
  after: number;
}
interface Rec {
  id: number;
  date: string;
  house: string | null;
  maker: number | null;
  gone: boolean;
  rows: Row[];
}
interface Draft {
  rev: number;
  state: string;
  input: DraftInput;
  rec?: number;
  key?: string;
}
const HOUSES = [
  { id: 11, name: "東問屋", year_end_cutoff: "12-20" },
  { id: 12, name: "西問屋", year_end_cutoff: null },
];
const first = () => ({
  goods: [
    item("red", "毛糸 赤", NO.red, 2, 30000),
    item("blue", "毛糸 青", NO.blue, 0, 30000),
    item("white", "刺しゅう糸 白", NO.twin, 1, 10000),
    item("black", "刺しゅう糸 黒", NO.twin, 1, 10000),
    item("gone", "古い糸", NO.gone, 1, 10000, { gone: true }),
    item("tape", "ゴムひも", NO.tape, 1250, 12330, { unit: "m" }),
    item("range", "毛糸 藤", NO.range, 7, 10000, { range: [7, 8] }),
    ...[8002, 8007, 8041].map((c, k) => item(`c${k}`, `針${k}`, `490000000010${k}`, 0, c)),
  ],
  drafts: new Map<string, Draft>(),
  recs: [] as Rec[],
  /** 読めない下書き */
  broken: new Set<string>(),
  /** 前に読んだ番号の相手が替わった行。null は、調べられなかった */
  review: [] as string[] | null,
  cut: null as string | null,
  /** 計数の番号。キーは商品 */
  counted: {} as Record<string, number>,
  got: 0,
});
let world = first();
const product = (code: string | null) => {
  const p = world.goods.find((x) => x.product_code === code);
  if (!p) throw new Error(`作り物の裏側に無い商品: ${code}`);
  return p;
};
const refuse = (kind: string, message = "断る訳") =>
  Object.assign({ kind, message, field: null, error_id: null }) as unknown as Error;
const qtyOf = (code: string | null, t: string) =>
  Math.round(Number(t) * (product(code).stock_unit === "m" ? 100 : 1));
const draft = (id: string) => {
  const d = world.drafts.get(id);
  if (!d) throw refuse("not_found", "入庫の下書きが見つかりません");
  return d;
};
const record = (id: number) => {
  const r = world.recs.find((x) => x.id === id);
  if (!r) throw refuse("not_found");
  return r;
};
const back: Record<string, (a: never) => unknown> = {
  list_receiving_drafts: () =>
    [...world.drafts]
      .filter(([, d]) => d.state === "editing")
      .map(([draft_id]) => ({ draft_id }))
      .reverse(),
  get_receiving_draft: ({ id }: { id: string }) => {
    const d = draft(id);
    if (world.broken.has(id)) throw refuse("validation", "この形式は読めません");
    return {
      ...{ draft_id: id, revision: d.rev, state: d.state, input: d.input },
      result: d.rec ? { receipt: { record_id: d.rec } } : null,
      review_row_ids: world.review,
    };
  },
  save_receiving_draft: ({ req }: { req: DraftSave }) => {
    const d = world.drafts.get(req.draft_id);
    const same = JSON.stringify(d?.input) === JSON.stringify(req.input);
    if (d && d.rev !== req.revision && !(d.rev === req.revision + 1 && same))
      throw refuse("idempotency_conflict", "入庫の状態が変わりました");
    world.drafts.set(req.draft_id, { ...req, state: "editing", rev: req.revision + 1 });
    return req.revision + 1;
  },
  set_receiving_draft_deleted: (a: { id: string; revision: number; deleted: boolean }) => {
    const d = draft(a.id);
    if (d.rev !== a.revision || (d.state === "deleted") === a.deleted)
      throw refuse("idempotency_conflict", "入庫の状態が変わりました");
    Object.assign(d, { rev: d.rev + 1, state: a.deleted ? "deleted" : "editing" });
    return d.rev;
  },
  read_receiving_questions: ({ productCodes }: { productCodes: string[] }) => ({
    year_end_cutoff: world.cut,
    counted: productCodes
      .filter((k) => world.counted[k])
      .map((k) => ({ product_code: k, count_id: world.counted[k] })),
  }),
  commit_receiving_draft: ({ req }: { req: DraftCommit }) => {
    const d = draft(req.draft_id);
    if (d.rec && d.key === req.idempotency_key) return { receipt: { record_id: d.rec } };
    if (d.state !== "editing" || d.rev !== req.revision)
      throw refuse("idempotency_conflict", "入庫の状態が変わりました");
    const id = 70 + world.recs.length;
    const counted = (code: string) =>
      req.count_answers.some((c) => c.included && c.count_id === world.counted[code]);
    const rows = d.input.rows.map((r) => {
      const p = product(r.product_code);
      const qty = qtyOf(r.product_code, r.quantity);
      const before = p.stock_quantity;
      if (!counted(p.product_code)) p.stock_quantity += qty;
      const cost = Math.round(Number(r.cost_price) * 100);
      return { code: p.product_code, qty, cost, before, after: p.stock_quantity };
    });
    world.recs.unshift({
      ...{ id, gone: false, rows, date: d.input.receiving_date, maker: d.input.supplier_id },
      house: HOUSES.find((h) => h.id === d.input.wholesaler_id)?.name ?? null,
    });
    Object.assign(d, { state: "committed", rec: id, key: req.idempotency_key, rev: d.rev + 1 });
    return { receipt: { record_id: id } };
  },
  list_receivings: () => ({
    ...{ total_count: world.recs.length, page: 1, per_page: 200 },
    items: world.recs.map((r) => ({
      ...{ id: r.id, receiving_date: r.date, wholesaler_name: r.house },
      supplier_name: r.maker === null ? null : "乙社",
      canceled_at: r.gone ? "2026-12-27T10:00:00" : null,
      item_count: r.rows.length,
      piece_total: 123,
      length_total_cm: 150,
    })),
  }),
  get_receiving_record: ({ recordId }: { recordId: number }) => {
    const r = record(recordId);
    return {
      ...{ id: r.id, receiving_date: r.date, wholesaler_name: r.house, supplier_id: r.maker },
      ...{ note: null, canceled_at: r.gone ? "2026-12-27T10:00:00" : null, total_cost: 4321 },
      items: r.rows.map((x) => ({
        ...{ product_code: x.code, product_name: product(x.code).name },
        ...{ stock_unit: product(x.code).stock_unit, quantity: x.qty, cost_price_centi: x.cost },
        ...{ stock_before: x.before, stock_after: x.after },
      })),
    };
  },
  cancel_inventory_record: ({ recordId }: { recordId: number }) => {
    const r = record(recordId);
    if (r.gone) throw refuse("validation", "この記録は取り消し済みです");
    r.gone = true;
    for (const x of r.rows) product(x.code).stock_quantity -= x.after - x.before;
    return { stock_warnings: [] };
  },
  get_product: ({ productCode }: { productCode: string }) => ({ ...product(productCode) }),
};
/** 次の 1 回の返し方。lost 届かない / wrote 書けたのに返事が無い / broken 失敗 / denied 断り / hold 待たせる */
type How = "lost" | "wrote" | "broken" | "denied" | "hold";
let next: [cmd: string, how: How][] = [];
let release: (() => void)[] = [];
let sent: [cmd: string, args: unknown][] = [];
let checked = 0;
/** 前に見た後に送った物の全部 */
const took = () => {
  const v = sent.slice(checked);
  checked = sent.length;
  return v;
};
/** 下書きを書く要求を、見やすい形に */
const lines = (d: DraftInput) =>
  d.rows.map((r) =>
    [
      `${r.product_name} ${r.quantity || "—"} ${r.stock_unit} ${r.cost_price}円`,
      ...r.auto_numbers,
    ].join(" "),
  );
const brief = () =>
  took().map(([cmd, a]) => {
    if (cmd !== "save_receiving_draft") return cmd;
    const { revision, input } = (a as { req: DraftSave }).req;
    return [revision, ...lines(input)];
  });
const cmds = () => took().map(([cmd]) => cmd);
const settle = async () => {
  for (let k = 0; k < 400; k++) await Promise.resolve();
};

const $ = (id: string) => document.getElementById(id) as HTMLInputElement;
const text = (e?: Element | null) => e?.textContent?.replace(/\s+/g, " ").trim() ?? "";
const live = (e: Element) => !e.closest("[hidden], [inert], :disabled");
const seen = (e: Element) => {
  const win = document.querySelector("dialog[open]");
  return live(e) && (win ? win.contains(e) : !e.closest("dialog"));
};
/** 1 秒あけて押す。押せない所には届かない */
const click = async (e?: Element | null, after = 1000, detail = 1) => {
  if (!e) throw new Error("押す所が無い");
  vi.setSystemTime(Date.now() + after);
  if (seen(e))
    e.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail }));
  await settle();
};
const find = (box: string, t: string) =>
  [...(document.querySelector(box)?.querySelectorAll("button") ?? [])].find(
    (x) => text(x).startsWith(t) && !x.closest("[hidden]"),
  );
const press = async (box: string, t: string, after?: number, detail?: number) => {
  const b = find(box, t);
  if (!b) throw new Error(`「${t}」が無い: ${text(document.querySelector(box))}`);
  await click(b, after, detail);
};
const nav = (t: string) => press("nav", t);
const input = async (e: HTMLInputElement, v: string) => {
  e.value = v;
  e.dispatchEvent(new Event("input", { bubbles: true }));
  await settle();
};
/** 上の欄に打って Enter */
const scan = async (v: string) => {
  $("bq").focus();
  await input($("bq"), v);
  $("bq").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  await settle();
};
const tr = (name: string) => {
  const r = [...$("rows").children].find((x) => text(x.firstElementChild) === name);
  if (!r) throw new Error(`行が無い: ${name}`);
  return r;
};
const box = (name: string) => {
  const b = tr(name).querySelector("input");
  if (!b) throw new Error(`数の欄が無い: ${name}`);
  return b;
};
const poke = (e: HTMLInputElement, at?: number) => mouse.poke(e, click, at);
/** 焦点の在る欄に打つ。選んである字は置き換わり、選んでいなければ、カーソルの所に入る */
const type = async (v: string) => {
  const e = document.activeElement as HTMLInputElement;
  e.setRangeText(v, e.selectionStart ?? 0, e.selectionEnd ?? 0, "end");
  e.dispatchEvent(new Event("input", { bubbles: true }));
  await settle();
  return e.value;
};
/** 数の欄に打つ。leave なら、上の欄へ移る */
const qty = async (name: string, v: string, leave = true) => {
  box(name).focus();
  await input(box(name), v);
  if (leave) $("bq").focus();
  await settle();
};
/** 1 行の字。名・入荷前・打った数・入荷後・状態 */
const row = (name: string) => {
  const c = tr(name).children;
  return [text(c[3]), box(name).value, text(c[5]), text(c[6])];
};
const list = () =>
  [...$("blist").querySelectorAll("tr[data-d]")].map((r) => [...r.children].map(text).join(" "));
const openRow = (t: string) =>
  click(
    [...$("blist").querySelectorAll("tr[data-d]")]
      .find((r) => text(r).includes(t))
      ?.querySelector("button"),
  );
const pane = () => text($("pane"));
const at = () => document.activeElement;
/** 右の面の、原価の欄に打つ */
const typeCost = (v: string) => {
  const b = $("pane").querySelector<HTMLInputElement>("[data-cost]");
  if (!b) throw new Error("原価の欄が無い");
  return input(b, v);
};
const newBox = async (house = "東問屋") => {
  await nav("仕入れ");
  await click($("bnewbox"));
  await press("#dlist", house);
  took();
};
const win = () =>
  [...$("crows").querySelectorAll("tr:not(.part)")].map((r) =>
    [...r.children].map(text).join(" ").trim(),
  );
const sums = () => [...$("csum").children].map(text);
const say = (q: string, v: string) =>
  click($("cdlg").querySelector(`[data-q="${q}"][data-v="${v}"]`));
const enterAll = async () => {
  await click($("go"));
  await click($("cgo"));
};
const face = () => document.querySelector("main:not([hidden])")?.id;
const missed = () => ($("bmiss").hidden ? "" : text($("bmiss")));
const band = () => ($("lost").hidden ? "" : text($("lost")));

/** 読み直しのキー。止めれば false */
const reload = async (key = "F5", more = {}) => {
  const init = { key, bubbles: true, cancelable: true, ...more };
  const ok = (at() ?? document.body).dispatchEvent(new KeyboardEvent("keydown", init));
  await settle();
  return ok;
};
const heard: Parameters<typeof document.addEventListener>[] = [];
const hear = document.addEventListener.bind(document);
let reloads = 0;
async function open() {
  for (const a of heard.splice(0)) document.removeEventListener(...a);
  vi.useRealTimers();
  vi.resetModules();
  document.body.innerHTML = '<div id="root"></div>';
  mockIPC((cmd, args) => {
    const page = { total_count: 1, page: 1, per_page: 200 };
    if (cmd === "search_products") return { items: structuredClone(world.goods), ...page };
    if (cmd === "list_wholesalers") return HOUSES;
    if (cmd === "list_stock_history") return { items: [], ...page, total_count: 0 }; // hist.test.ts が見る
    if (cmd === "list_suppliers_with_usage") {
      sent.push([cmd, args]);
      return [
        [1, "甲社", 11],
        [2, "乙社", null],
      ].map(([id, name, default_wholesaler_id]) => ({
        ...{ id, name, default_wholesaler_id, product_count: 0 },
        receiving_record_count: world.got,
      }));
    }
    if (!(cmd in back)) throw new Error(`作り物の裏側に無い: ${cmd}`);
    const a = structuredClone(args) as never;
    sent.push([cmd, a]);
    const k = next.findIndex(([c]) => c === cmd);
    const how = k < 0 ? undefined : next.splice(k, 1)[0][1];
    const run = () => structuredClone(back[cmd](a));
    const go = () => Promise.resolve().then(run);
    if (!how) return go();
    if (how === "hold")
      return new Promise((yes, no) => {
        release.push(() => {
          go().then(yes, no);
        });
      });
    if (how === "wrote") run();
    if (how === "broken") throw refuse("internal");
    if (how === "denied") throw refuse("validation");
    throw new Error("返事なし");
  });
  await import("../../main");
  await vi.waitFor(
    () => {
      if (!document.querySelector("nav")) throw new Error(text(document.body));
    },
    { timeout: 20_000 },
  );
  vi.useFakeTimers({ toFake: ["Date"], now: new Date(2026, 11, 27, 14, 5) });
  sent = [];
  checked = 0;
}
const free = async () => {
  for (const f of release.splice(0)) f();
  await settle();
};
beforeEach(async () => {
  world = first();
  [next, release, reloads] = [[], [], 0];
  document.addEventListener = (...a: (typeof heard)[number]) => {
    heard.push(a);
    hear(...a);
  };
  vi.spyOn(console, "error").mockImplementation(() => undefined); // 窓の × の受け口は、この裏側に無い
  vi.spyOn(window.location, "reload").mockImplementation(() => {
    reloads++;
  });
  await open();
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  expect([next, release]).toEqual([[], []]);
});
/** 裏側に、途中の仕入れを直に置く */
const put = (
  id: string,
  rows: Partial<DraftInput["rows"][number]>[],
  o: Partial<DraftInput> = {},
) =>
  world.drafts.set(id, {
    ...{ rev: 3, state: "editing" },
    input: {
      ...{ receiving_date: "2026-12-26", wholesaler_id: 11, supplier_id: null, note: "" },
      ...o,
      rows: rows.map((r, k) => ({
        ...{ row_id: `ROW-${id}-${k}`, product_code: "KEY-red", product_name: "毛糸 赤" },
        ...{ stock_unit: "ball" as const, quantity: "3", cost_price: "300" },
        ...{ new_product: null, auto_numbers: [], ...r },
      })),
    },
  });
/** 裏側に、済みの仕入れを直に置く */
const did = (id: number, date: string, rows: Row[]) =>
  world.recs.unshift({ id, date, house: "東問屋", maker: null, gone: false, rows });
const RED: Row = { code: "KEY-red", qty: 3, cost: 8333, before: 0, after: 3 };

it("REQ-201・UI-RCV-D1: 入るたびに読み直し、読めない 1 件だけを「開けません」にする。画面に、キーと ID を出さない", async () => {
  put("DRAFT-a", [
    {},
    {
      product_code: "KEY-tape",
      product_name: "ゴムひも",
      stock_unit: "m",
      quantity: "0.15",
      cost_price: "123.3",
    },
  ]);
  put("DRAFT-b", [{}], { wholesaler_id: null, supplier_id: 2 });
  put("DRAFT-c", []);
  put("DRAFT-d", [{}]);
  world.broken.add("DRAFT-d");
  did(71, "2026-12-20", [RED]);
  did(72, "2025-12-31", [RED]);
  world.recs[0].gone = true;
  await nav("仕入れ");
  const get = ["DRAFT-d", "DRAFT-c", "DRAFT-b", "DRAFT-a"].map((id) => [
    "get_receiving_draft",
    { id },
  ]);
  expect(took()).toEqual([
    ["list_receiving_drafts", { view: "active", page: 1 }],
    ...get,
    ["list_receivings", { page: 1, perPage: 200, dateFrom: null, dateTo: null }],
  ]);
  expect(list()).toEqual(
    [
      " 開けません",
      "乙社 12月26日 1 3 入れていない",
      "東問屋 12月26日 2 3、0.15m 入れていない",
      "東問屋 2025年12月31日 1 123、1.5m 取り消し済み",
      "東問屋 12月20日 1 123、1.5m 済み",
    ].map((x) => x.replace(/^ /, "    ")),
  );
  expect(text($("bwill"))).toBe("途中の仕入れが3つあります。");
  const html = $("boxes").innerHTML;
  // 1 件は、押した時の版を読む。まとめた後の、新しい相手と版で書く
  Object.assign(world.drafts.get("DRAFT-a") ?? {}, { rev: 8 });
  const a = world.drafts.get("DRAFT-a");
  if (a) a.input.wholesaler_id = 12;
  await openRow("0.15m");
  expect(took()).toEqual([["get_receiving_draft", { id: "DRAFT-a" }]]);
  expect(text($("trail"))).toBe("仕入れ西問屋 12月26日");
  expect([row("毛糸 赤"), row("ゴムひも")]).toEqual([
    ["2", "3", "5", ""],
    ["12.5", "0.15", "12.65", ""],
  ]);
  for (const x of ["KEY-", "DRAFT-", "ROW-"]) expect(html + $("box").innerHTML).not.toContain(x);
  await qty("毛糸 赤", "4");
  expect(took()).toEqual([
    [
      "save_receiving_draft",
      {
        req: {
          draft_id: "DRAFT-a",
          revision: 8,
          input: {
            ...{ receiving_date: "2026-12-26", wholesaler_id: 12, supplier_id: null, note: "" },
            rows: [
              {
                ...{ row_id: "ROW-DRAFT-a-0", product_code: "KEY-red", product_name: "毛糸 赤" },
                ...{ stock_unit: "ball", quantity: "4", cost_price: "300" },
                ...{ new_product: null, auto_numbers: [] },
              },
              {
                ...{ row_id: "ROW-DRAFT-a-1", product_code: "KEY-tape", product_name: "ゴムひも" },
                ...{ stock_unit: "m", quantity: "0.15", cost_price: "123.3" },
                ...{ new_product: null, auto_numbers: [] },
              },
            ],
          },
        },
      },
    ],
  ]);
  // 済みは、記録の値で開き、直せない。金額も記録の値
  await nav("仕入れ");
  took();
  await openRow("12月20日");
  expect(took()).toEqual([["get_receiving_record", { recordId: 71 }]]);
  expect([row("毛糸 赤"), box("毛糸 赤").readOnly, text($("will"))]).toEqual([
    ["0", "3", "3", "入れた"],
    true,
    "仕入れの金額 4,321円",
  ]);
  expect(pane()).toContain("原価（税抜）83.33円");
  await input(box("毛糸 赤"), "9");
  expect([took(), row("毛糸 赤")[2], $("bfind").hidden, $("go").hidden]).toEqual([
    [],
    "3",
    true,
    true,
  ]);
});
it("REQ-201・UI-RCV-D1: 一覧を読めなければ、途中が無いとは言わない。もう一度読める", async () => {
  next = [["list_receivings", "broken"]];
  await nav("仕入れ");
  expect(band()).toBe("仕入れを読めませんでした。打った内容は残っています。やめるもう一度読む");
  await click($("lostgo"));
  expect([text($("bwill")), text($("blist"))]).toEqual(["", ""]);
  await nav("仕入れ");
  expect(text($("bwill"))).toBe("途中の仕入れはありません。");
  // 前に読んだ一覧も、読み直せなければ出さない
  await newBox();
  await scan(NO.red);
  await enterAll();
  await nav("仕入れ");
  expect(list()).toEqual(["東問屋 12月27日 1 123、1.5m 済み"]);
  await openRow("東問屋");
  await click($("bdel"));
  next = [["list_receivings", "broken"]];
  await nav("仕入れ");
  expect(list()).toEqual([]);
  await click($("lostgo"));
  expect([list(), text($("bwill"))]).toEqual([[], ""]);
  await nav("仕入れ");
  expect(list()).toEqual([
    "東問屋 12月27日 1 1 入れていない",
    "東問屋 12月27日 1 123、1.5m 取り消し済み",
  ]);
});
it("REQ-201・UI-RCV-D2・D-220 の 5: 「問屋なし」の相手を選ぶと、そのメーカーから届いた仕入れを残す", async () => {
  await nav("仕入れ");
  await click($("bnewbox"));
  expect(text($("dlist"))).toContain("問屋なし乙社");
  await press("#dlist", "乙社");
  took();
  await scan(NO.red);
  expect(
    [...world.drafts.values()].map(({ input: v }) => [v.wholesaler_id, v.supplier_id]),
  ).toEqual([[null, 2]]);
});

it("REQ-201・UI-RCV-D2: 積むのは、その時の仕入れの全部。版は、前の返事の値。待つ間も打てる", async () => {
  await newBox();
  await scan(NO.red);
  expect(brief()).toEqual([[0, `毛糸 赤 1 ball 300円 ${NO.red}`]]);
  next = [["save_receiving_draft", "hold"]];
  await scan(NO.blue);
  await qty("毛糸 赤", "3", false);
  expect(brief()).toEqual([
    [1, `毛糸 赤 1 ball 300円 ${NO.red}`, `毛糸 青 1 ball 300円 ${NO.blue}`],
  ]); // 1 字ごとには積まない
  $("bq").focus();
  await qty("毛糸 青", "５");
  expect(brief()).toEqual([]);
  await free();
  const red = (n: string) => `毛糸 赤 ${n} ball 300円 ${NO.red}`;
  const blue = (n: string) => `毛糸 青 ${n} ball 300円 ${NO.blue}`;
  expect(brief()).toEqual([
    [2, red("3"), blue("1")],
    [3, red("3"), blue("5")],
  ]);
  // 字を打っていなければ、欄を出ても積まない。同じ数を打ち直せば積む
  box("毛糸 赤").focus();
  $("bq").focus();
  await settle();
  expect(brief()).toEqual([]);
  // 「保存しない」で捨てた数を、もう一度打つ
  next = [["save_receiving_draft", "broken"]];
  await qty("毛糸 赤", "7");
  expect([brief(), band()]).toEqual([
    [[4, red("7"), blue("5")]],
    "東問屋の仕入れを保存できませんでした。打った内容は残っています。保存しないもう一度保存",
  ]);
  await click($("lostgo"));
  expect([brief(), row("毛糸 赤")[1], band()]).toEqual([["get_receiving_draft"], "3", ""]);
  await qty("毛糸 赤", "7");
  expect(brief()).toEqual([[4, red("7"), blue("5")]]);
  // 初めの保存を失っても、まだ無い下書きを、読み直しの失敗とは読まない
  await newBox("西問屋");
  next = [["save_receiving_draft", "lost"]];
  await scan(NO.red);
  expect([brief(), band()]).toEqual([[[0, red("1")], "get_receiving_draft", [0, red("1")]], ""]);
});
it("UI-WRITE-D1・UI-RCV-D2: 「保存しない」の返事で右の面が替わった直後の押しは、受けない", async () => {
  await newBox();
  await scan(NO.red);
  next = [["save_receiving_draft", "broken"]];
  await scan(NO.blue);
  next = [["get_receiving_draft", "hold"]];
  await click($("lostgo"));
  await free();
  took();
  expect($("rows").children.length).toBe(1);
  await press("#pane", "この商品を消す", 100);
  expect([took(), $("rows").children.length]).toEqual([[], 1]);
  await press("#pane", "この商品を消す", 600);
  expect($("rows").children.length).toBe(0);
});
it("UI-WRITE-D1・UI-RCV-D1: 読んで開いた仕入れの、消す・取り消すボタンは、開いた直後の押しを受けない", async () => {
  put("DRAFT-a", [{}]);
  did(70, "2026-12-26", [RED]);
  await nav("仕入れ");
  await openRow("入れていない");
  took();
  await press("#pane", "この商品を消す", 100);
  expect([took(), $("rows").children.length]).toEqual([[], 1]);
  await nav("仕入れ");
  await openRow("済み");
  took();
  await click($("bdel"), 100);
  expect([took(), text($("bdel"))]).toEqual([[], "この仕入れを取り消す"]);
  await click($("bdel"), 600);
  expect(cmds()).toContain("cancel_inventory_record");
});
it("REQ-201・UI-RCV-D2: 初めの保存を待つ間に最後の行を消したら、消したことも書く。一覧に戻らない", async () => {
  await newBox();
  next = [["save_receiving_draft", "hold"]];
  await scan(NO.red);
  await press("#pane", "この商品を消す");
  await free();
  expect(brief()).toEqual([[0, `毛糸 赤 1 ball 300円 ${NO.red}`], [1]]);
  await nav("仕入れ");
  expect([list(), text($("bwill"))]).toEqual([[], "途中の仕入れはありません。"]);
  // 相手を選んだだけなら、日を替えても書かない
  await newBox();
  await input($("bday"), "2026-12-26");
  expect(took()).toEqual([]);
});
it("REQ-201・UI-RCV-D2・D6: 初めの保存を捨てたら、空の新しい仕入れに戻る。無い下書きを、入れも、消しも、元に戻しもしない", async () => {
  await newBox();
  await input($("bday"), "2026-12-26");
  next = [["save_receiving_draft", "broken"]];
  await scan(NO.red);
  const lost = (took()[0][1] as { req: DraftSave }).req.draft_id;
  await click($("lostgo"));
  expect([cmds(), $("rows").children.length, text($("now")), $("go").hidden]).toEqual([
    ["get_receiving_draft"],
    0,
    "まだ商品がありません。",
    true,
  ]);
  expect([$("bdel").hidden, $("bday").value, band()]).toEqual([true, "2026-12-26", ""]);
  // 次に打った物は、新しい ID で書く
  await scan(NO.blue);
  const [[, a]] = took() as [string, { req: DraftSave }][];
  expect([a.req.draft_id === lost, a.req.revision, lines(a.req.input)]).toEqual([
    false,
    0,
    [`毛糸 青 1 ball 300円 ${NO.blue}`],
  ]);
  // 入れる・消すを待つ間に捨てる
  for (const b of ["go", "bdel"]) {
    await newBox("西問屋");
    next = [["save_receiving_draft", "broken"]];
    await scan(NO.red);
    await click($(b));
    took();
    await click($("lostgo"));
    await click($("cgo"));
    const read = b === "go" ? [] : ["list_receiving_drafts", "get_receiving_draft"];
    expect([b, cmds()]).toEqual([
      b,
      ["get_receiving_draft", ...read, ...(b === "go" ? [] : ["list_receivings"])],
    ]);
    expect([face(), $("bundo").hidden, band()]).toEqual([b === "go" ? "box" : "boxes", true, ""]);
  }
  expect(list()).toEqual(["東問屋 12月26日 1 1 入れていない"]);
});
it("REQ-201・UI-RCV-D2: 打ちかけの原価は、ほかの行・探す・数を打つ・移る・帯の「保存しない」で決まる。読めなければ、その欄へ戻る", async () => {
  await newBox();
  await scan(NO.red);
  await scan(NO.blue);
  took();
  const cost = () => $("pane").querySelector<HTMLInputElement>("[data-cost]");
  const start = async (v: string) => {
    await click(tr("毛糸 青").firstElementChild);
    await press("#pane", "原価が違う");
    await typeCost(v);
  };
  const costs = () =>
    took().flatMap(([cmd, a]) =>
      cmd === "save_receiving_draft"
        ? [(a as { req: DraftSave }).req.input.rows.map((r) => r.cost_price).join()]
        : [cmd],
    );
  await start("83.33");
  await click(tr("毛糸 赤").firstElementChild);
  expect([costs(), cost()]).toEqual([["300,83.33"], null]);
  await start("84");
  await input($("bq"), "毛糸");
  expect(costs()).toEqual(["300,84"]);
  await start("85");
  await qty("毛糸 青", "2");
  expect(costs()).toEqual(["300,85", "300,85"]);
  await start("86");
  await nav("商品");
  expect([costs(), face()]).toEqual([["300,86"], "goods"]);
  await nav("仕入れ");
  await openRow("東問屋");
  took();
  await start("0.001");
  for (const go of [
    () => nav("商品"),
    () => click(tr("毛糸 赤").firstElementChild),
    () => click($("go")),
    () => click($("bdel")),
  ]) {
    await go();
    expect([costs(), face(), at() === cost(), $("cdlg").hasAttribute("open")]).toEqual([
      [],
      "box",
      true,
      false,
    ]);
  }
  expect(pane()).toContain("0.01円までの数で打つ");
  await press("#pane", "やめる");
  // 帯の「保存しない」の前にも積む。後ろに在る物の値は、読んだ値で替えない
  next = [["save_receiving_draft", "broken"]];
  await qty("毛糸 赤", "3");
  await start("87");
  expect(costs()).toEqual(["300,86"]);
  await click($("lostgo"));
  expect([costs(), pane().includes("原価（税抜）87円"), row("毛糸 赤")[1]]).toEqual([
    ["get_receiving_draft", "300,87"],
    true,
    "3",
  ]);
  // 商品の原価は変わらない
  await nav("商品");
  await click(
    [...$("list").querySelectorAll("tr")].find((r) => text(r).includes("青"))?.querySelector("td"),
  );
  expect(text($("gpane"))).toContain("原価（税抜）300円");
});
it("REQ-201・UI-RCV-D2: 失敗した原価と同じ額でも、打ち直せば積む。「保存しない」で先の 1 件を捨てても、打ち直した原価が残る", async () => {
  await newBox();
  await scan(NO.red);
  took();
  const cost = async (v?: string) => {
    await press("#pane", "原価が違う");
    if (v) await typeCost(v);
    await press("#pane", "決める");
  };
  await cost(); // 打っていなければ積まない
  expect(took()).toEqual([]);
  next = [["save_receiving_draft", "broken"]];
  await cost("83.33");
  await cost("83.33");
  const want = `毛糸 赤 1 ball 83.33円 ${NO.red}`;
  expect(brief()).toEqual([[1, want]]);
  await click($("lostgo"));
  expect([brief(), pane().includes("原価（税抜）83.33円")]).toEqual([
    ["get_receiving_draft", [1, want]],
    true,
  ]);
});
it.each([
  ["F5", {}],
  ["r", { ctrlKey: true }],
])(
  "REQ-201・UI-RCV-D2・UI-WRITE-D11 の 4: 欄に居るまま読み直しのキー（%s）を押したら、打った数と原価を書く。読めない字なら、その欄に留まる",
  async (key, more) => {
    await newBox();
    await scan(NO.red);
    took();
    await qty("毛糸 赤", "6", false);
    expect([await reload(key, more), brief()]).toEqual([
      false,
      [[1, `毛糸 赤 6 ball 300円 ${NO.red}`]],
    ]);
    expect([await reload(key, more), took()]).toEqual([true, []]); // 書き終えた後は、読み直せる
    await press("#pane", "原価が違う");
    await typeCost("83.33");
    expect([await reload(key, more), brief()]).toEqual([
      false,
      [[2, `毛糸 赤 6 ball 83.33円 ${NO.red}`]],
    ]);
    await qty("毛糸 赤", "6x", false);
    await reload(key, more);
    expect([await reload(key, more), at() === box("毛糸 赤"), box("毛糸 赤").value]).toEqual([
      false,
      true,
      "6x",
    ]);
  },
);
it("REQ-201・UI-RCV-D2・UI-WRITE-D11 の 4: 数の欄に居るまま × を押したら、打った数を書いてから閉じる", async () => {
  const { shut } = await import("../start");
  const bye = vi.fn();
  await newBox();
  await scan(NO.red);
  took();
  await qty("毛糸 赤", "6", false);
  shut(bye);
  expect(bye).not.toHaveBeenCalled();
  await settle();
  expect([brief(), bye.mock.calls.length]).toEqual([[[1, `毛糸 赤 6 ball 300円 ${NO.red}`]], 1]);
});
it("REQ-201・UI-RCV-D3: 番号の全部が合う 1 商品だけに足す。足せなかった番号は、読み続けても残る", async () => {
  await newBox();
  // 2 商品に合えば、並べて選ぶ。選んだ行に、番号は残さない
  await scan(NO.twin);
  expect([took(), $("rows").children.length, missed()]).toEqual([
    [],
    0,
    `足せなかった番号: ${NO.twin}`,
  ]);
  expect([$("bq").selectionStart, $("bq").selectionEnd]).toEqual([0, 13]);
  expect(pane()).toBe(
    "届いた商品を選ぶ刺しゅう糸 黒甲社、店の在庫 1玉刺しゅう糸 白甲社、店の在庫 1玉",
  );
  // 選んだ分も、読んだ 1 つ。もう 1 度読んで選べば 2 つになり、次の番号を読める
  for (const n of [1, 2]) {
    if (n > 1) await scan(NO.twin);
    await press("#pane", "刺しゅう糸 白");
    expect([brief(), missed(), $("bq").value]).toEqual([
      [[n - 1, `刺しゅう糸 白 ${n} ball 100円`]],
      "",
      "",
    ]);
    expect(at() === $("bq")).toBe(true);
  }
  // 足せない数なら増えず、番号は足せなかったまま残る
  await qty("刺しゅう糸 白", "9999");
  took();
  await scan(NO.twin);
  find("#pane", "刺しゅう糸 白")?.focus(); // 本物の窓では、押すとボタンに焦点が移る
  await press("#pane", "刺しゅう糸 白");
  expect([took(), row("刺しゅう糸 白"), missed(), at() === $("bq")]).toEqual([
    [],
    ["1", "9999", "10000", "数が大きすぎる"],
    `足せなかった番号: ${NO.twin}`,
    true,
  ]);
  await qty("刺しゅう糸 白", "1");
  await scan(NO.twin);
  await press("#pane", "刺しゅう糸 白");
  took();
  // 番号の一部だけ、廃番、無い番号
  for (const [no, title] of [
    [NO.red.slice(0, 12), "届いた商品を選ぶ"],
    [NO.red.slice(0, 8), "店にない商品です"],
    [NO.gone, "廃番の商品です"],
    ["4999999999999", "店にない商品です"],
  ]) {
    await scan(no);
    expect([took(), pane().startsWith(title), $("rows").children.length]).toEqual([[], true, 1]);
  }
  expect(pane()).toBe("店にない商品です4999999999999");
  const all = [NO.red.slice(0, 12), NO.red.slice(0, 8), NO.gone, "4999999999999"].join("、");
  expect(missed()).toBe(`足せなかった番号: ${all}`);
  // 全角でも、2 回読んでも、番号は 1 つ
  await scan(NO.red.replace(/\d/g, (c) => String.fromCharCode(c.charCodeAt(0) + 0xfee0)));
  await scan(NO.red);
  const white = "刺しゅう糸 白 2 ball 100円";
  expect(brief()).toEqual([
    [5, white, `毛糸 赤 1 ball 300円 ${NO.red}`],
    [6, white, `毛糸 赤 2 ball 300円 ${NO.red}`],
  ]);
  // 読めない数と、これ以上足せない数の行には足さない。打った字は残り、裏側にも残る
  await qty("毛糸 赤", "1.5");
  expect([brief(), row("毛糸 赤")]).toEqual([
    [[7, white, `毛糸 赤 1.5 ball 300円 ${NO.red}`]],
    ["2", "1.5", "—", "数を確かめる"],
  ]);
  await scan(NO.red);
  expect([took(), box("毛糸 赤").value, missed()]).toEqual([
    [],
    "1.5",
    `足せなかった番号: ${all}、${NO.red}`,
  ]);
  await qty("毛糸 赤", "9999");
  took();
  await scan(NO.red);
  expect([took(), row("毛糸 赤")]).toEqual([[], ["2", "9999", "10001", "数が大きすぎる"]]);
  await qty("毛糸 赤", "10000");
  expect(row("毛糸 赤")).toEqual(["2", "10000", "—", "数が大きすぎる"]);
  await qty("毛糸 赤", "4");
  await scan(NO.red);
  expect([row("毛糸 赤")[1], missed()]).toEqual(["5", `足せなかった番号: ${all}`]);
  // 名前は、1 つに決まれば足して、数の欄へ
  await scan("毛糸 青");
  expect([row("毛糸 青")[1], at() === box("毛糸 青")]).toEqual(["", true]);
  // 番号の一部で並んだ物を選んだら、数を打ってもらう。その番号は、足せなかった物から消える
  await scan(NO.tape.slice(0, 12));
  expect(missed()).toBe(`足せなかった番号: ${all}、${NO.tape.slice(0, 12)}`);
  await press("#pane", "ゴムひも");
  expect([row("ゴムひも")[1], at() === box("ゴムひも"), missed()]).toEqual([
    "",
    true,
    `足せなかった番号: ${all}`,
  ]);
  // 仕入れを離れると消える
  await nav("仕入れ");
  await openRow("東問屋");
  expect(missed()).toBe("");
});
it("REQ-201・UI-RCV-D3: 番号の全部が合う商品は、9 つ在っても全部から選べる。名前の候補は 8 つまで", async () => {
  const no = "4900000000990";
  for (let k = 1; k <= 9; k++) world.goods.push(item(`dye${k}`, `染め糸 ${k}`, no, 1, 10000));
  await open();
  await newBox();
  const shown = () => $("pane").querySelectorAll("[data-act=addhit]").length;
  await input($("bq"), "染め糸");
  expect([shown(), pane().endsWith("ほか1商品")]).toEqual([8, true]);
  await scan(no);
  expect([shown(), pane().includes("ほか")]).toEqual([9, false]);
  await press("#pane", "染め糸 9");
  expect(brief()).toEqual([[0, "染め糸 9 1 ball 100円"]]);
});
it("REQ-201・UI-RCV-D3: 番号を調べ直しても、足せなかった番号は残る。仕入れを離れると消える", async () => {
  put("DRAFT-a", [{}]);
  did(71, "2026-12-20", [RED]);
  world.review = null;
  await nav("仕入れ");
  await openRow("東問屋");
  await scan("4999999999999");
  const want = "足せなかった番号: 4999999999999";
  expect(missed()).toBe(want);
  for (const review of [null, []]) {
    world.review = review;
    took();
    await click($("bagain"));
    expect([cmds(), missed()]).toEqual([["get_receiving_draft"], want]);
  }
  await nav("仕入れ");
  await openRow("東問屋");
  expect(missed()).toBe("");
  // 済みの別の仕入れを開いても消える
  await scan("4999999999999");
  expect(missed()).toBe(want);
  await nav("仕入れ");
  await openRow("12月20日");
  expect([$("bfind").hidden, missed()]).toEqual([true, ""]);
});
it("REQ-201・UI-RCV-D3: 丸付きの数字を含む字は、番号とみなさない。全角の数字・空白・ハイフンは、番号のまま", async () => {
  world.goods.push(item("eight", "紐", "49012347", 1, 10000));
  await open();
  await newBox();
  const bad = "④9012347";
  await scan(bad);
  expect([took(), $("rows").children.length, pane()]).toEqual([[], 0, `店にない商品です${bad}`]);
  expect($("bmiss").hidden).toBe(true);
  // 番号の一部でも、読み替えて並べない
  await scan("④901234");
  expect(pane()).toBe("店にない商品です④901234");
  // 数字で終わらない字は、品名の始まり。番号の商品には足さない
  await scan("49012347-");
  expect([took(), pane()]).toEqual([[], "店にない商品です49012347-"]);
  let n = 0;
  for (const v of ["４９０１２３４７", "4901-2347", "４９０１　２３４７", "４９０１－２３４７"]) {
    await scan(v);
    expect([v, brief()]).toEqual([v, [[n, `紐 ${++n} ball 100円 49012347`]]]);
  }
});
it("REQ-201・UI-RCV-D3: 丸付きの数字の名の商品は、名前で足す。同じ数字の番号の商品には足さない", async () => {
  world.goods.push(item("eight", "紐", "49012347", 1, 10000));
  world.goods.push(item("name", "④9012347", NO.gone.replace("20", "51"), 1, 10000));
  await open();
  await newBox();
  await scan("④9012347");
  expect(brief()).toEqual([[0, "④9012347 — ball 100円"]]);
  expect(at() === box("④9012347")).toBe(true);
});
it("REQ-201・UI-WRITE-D7: 届いた数と原価の欄は、移った時も、マウスで押した時も、中の数を全部選ぶ", async () => {
  await newBox();
  for (const v of [NO.red, NO.red, NO.blue]) await scan(v);
  // 行の名を押して移る
  await click(tr("毛糸 赤").firstElementChild);
  expect(await type("12")).toBe("12");
  // 書いた後の欄へ、もう 1 度移る
  await click(tr("毛糸 青").firstElementChild);
  await click(tr("毛糸 赤").firstElementChild);
  expect(await type("8")).toBe("8");
  // 欄そのものを押す。もう 1 度押せば、字の間に入れる
  await poke(box("毛糸 青"));
  expect(await type("30")).toBe("30");
  await poke(box("毛糸 赤"));
  await poke(box("毛糸 赤"), 0);
  expect(await type("1")).toBe("18");
  // 読めない字へ戻った時も、字は残り、全部選んである。続けて打てば置き換わる
  await type("x");
  await nav("商品");
  expect([face(), box("毛糸 赤").value.length, await type("7y")]).toEqual(["box", 3, "7y"]);
  // 行の名を押して戻っても同じ。押すと、欄の焦点は先に外れる
  $("bq").focus();
  await click(tr("毛糸 赤").firstElementChild);
  expect([box("毛糸 赤").value, await type("z")]).toEqual(["7y", "z"]);
  await qty("毛糸 赤", "18");
  await click(tr("毛糸 赤").firstElementChild);
  await press("#pane", "原価が違う");
  expect(await type("250")).toBe("250");
  await poke(at() as HTMLInputElement, 1);
  expect(await type("3")).toBe("2350");
});
/** 欄に居るまま、ほかの窓へ移って戻る。browser は、activeElement を欄のままにして、event だけを起こす */
const away = async () => {
  for (const t of ["blur", "focusout", "focus", "focusin"])
    at()?.dispatchEvent(new FocusEvent(t, { bubbles: t.startsWith("focus") && t.length > 5 }));
  await settle();
};
it("REQ-201・UI-WRITE-D7・UI-RCV-D2: 打っている途中にほかの窓へ移っても、欄の字を作り直さない。保存はする。欄を離れれば、いつもの形になる", async () => {
  await newBox();
  await scan(NO.tape);
  took();
  await click(tr("ゴムひも").firstElementChild);
  await type("1.0");
  await away();
  expect(brief()).toEqual([[1, `ゴムひも 1 m 123.3円 ${NO.tape}`]]);
  expect(await type("5")).toBe("1.05");
  $("bq").focus();
  await settle();
  expect(brief()).toEqual([[2, `ゴムひも 1.05 m 123.3円 ${NO.tape}`]]);
  await click(tr("ゴムひも").firstElementChild);
  await type("1.10");
  await away();
  $("bq").focus();
  expect(box("ゴムひも").value).toBe("1.1");
});
/** 今の欄の、選ばれ方。ほかの所に居れば「戻らない」 */
const picked = (e: HTMLInputElement) => {
  if (at() !== e) return "戻らない";
  return e.selectionStart === 0 && e.selectionEnd === e.value.length ? "全部" : "途中";
};
/** 欄に入る道ごとに、空・読める数・読めない字の順で、入った後の選ばれ方。null は、その道が無い所 */
type Ways = Record<string, [go: () => unknown, want: [string | null, string | null, string]]>;
const ALL: [string, string, string] = ["全部", "全部", "全部"];
const BAD: [null, null, string] = [null, null, "全部"]; // 読めない字の時だけ、アプリが欄へ戻す
it("REQ-201・UI-WRITE-D7・UI-RCV-D4: 届いた数の欄は、どの道で入っても、読めない字でも、全部選ぶ。ほかの窓から戻った時だけ、選び直さない", async () => {
  const red = () => box("毛糸 赤");
  const leave = () => {
    $("bq").focus();
  };
  const ways: Ways = {
    Tab: [
      () => {
        leave();
        red().focus();
      },
      ALL,
    ],
    押す: [() => (leave(), poke(red(), 1)), ALL],
    行の名: [() => (leave(), click(tr("毛糸 赤").firstElementChild)), ALL],
    名前で選ぶ: [() => scan("毛糸 赤"), ALL],
    作り直してTab: [
      async () => {
        await scan(NO.blue);
        red().focus();
      },
      ALL,
    ],
    作り直して行の名: [
      async () => (await scan(NO.blue), click(tr("毛糸 赤").firstElementChild)),
      ALL,
    ],
    居るままF5: [() => reload(), BAD],
    ほかの欄からF5: [() => (leave(), reload()), BAD],
    作り直してF5: [async () => (await scan(NO.blue), reload()), BAD],
    押して離れてF5: [async () => (await poke(red()), leave(), reload()), BAD],
    移る: [() => (leave(), nav("商品")), BAD],
    消す: [() => (leave(), click($("bdel"))), BAD],
    閉じる: [
      async () => {
        leave();
        (await import("../start")).shut(vi.fn());
      },
      BAD,
    ],
    帯の保存しない: [
      async () => {
        next = [["save_receiving_draft", "broken"]];
        leave();
        await settle();
        await click($("lostgo"));
        await click($("lostdo"));
      },
      BAD,
    ],
    保存の失敗で前の字に戻る: [
      async () => {
        leave();
        await settle();
        next = [["save_receiving_draft", "broken"]];
        await qty("毛糸 赤", "5");
        await click($("go"));
        await click($("lostgo"));
      },
      ["全部", null, "全部"],
    ],
    ほかの窓: [() => away(), ["全部", "途中", "途中"]],
  };
  const got: Record<string, (string | null)[]> = {};
  for (const [way, [go, want]] of Object.entries(ways)) {
    got[way] = [];
    for (const [k, v] of ["", "7", "7x"].entries()) {
      if (want[k] === null) {
        got[way].push(null);
        continue;
      }
      await newBox();
      await scan(NO.red);
      await qty("毛糸 赤", v, false);
      red().setSelectionRange(v.length, v.length);
      await go();
      await settle();
      got[way].push(red().value === v ? picked(red()) : `字が ${red().value} に替わった`);
      await qty("毛糸 赤", "1"); // 片づける
    }
  }
  expect(got).toEqual(
    Object.fromEntries(Object.entries(ways).map(([way, [, want]]) => [way, want])),
  );
});
it("REQ-201・UI-WRITE-D7・UI-RCV-D3: 選び直した行の、読めない数も、全部選ぶ", async () => {
  world.goods.push(item("tape2", "ゴムひも 白", NO.tape, 100, 12330, { unit: "m" }));
  await open();
  put("DRAFT-a", [
    { product_code: "KEY-tape", stock_unit: "m", quantity: "1.", auto_numbers: [NO.tape] },
  ]);
  world.review = ["ROW-DRAFT-a-0"];
  await nav("仕入れ");
  await openRow("東問屋");
  await press("#pane", "ゴムひも甲社");
  expect([box("ゴムひも").value, picked(box("ゴムひも"))]).toEqual(["1.", "全部"]);
});
it("REQ-201・UI-WRITE-D7・UI-RCV-D4: 原価の欄も、どの道で入っても、読めない字でも、全部選ぶ。ほかの窓から戻った時だけ、選び直さない", async () => {
  await newBox();
  await scan(NO.red);
  await scan(NO.blue);
  const cost = () => {
    const e = $("pane").querySelector<HTMLInputElement>("[data-cost]");
    if (!e) throw new Error("原価の欄が無い");
    return e;
  };
  await press("#pane", "原価が違う");
  // まだ打っていない欄で、字の間にカーソルを置いてから、ほかの窓へ移って戻る
  cost().setSelectionRange(1, 1);
  await away();
  expect([at() === cost(), cost().selectionStart, cost().selectionEnd]).toEqual([true, 1, 1]);
  const ways: Ways = {
    決める: [() => press("#pane", "決める"), ["全部", null, "全部"]],
    居るままF5: [() => reload(), ["全部", null, "全部"]],
    ほかの行: [() => click(tr("毛糸 赤").firstElementChild), ["全部", null, "全部"]],
    移る: [() => nav("商品"), ["全部", null, "全部"]],
    入れる: [() => click($("go")), ["全部", null, "全部"]],
    Tab: [
      () => {
        cost().blur();
        cost().focus();
      },
      ALL,
    ],
    押す: [() => (cost().blur(), poke(cost(), 1)), ALL],
    ほかの窓: [() => away(), ["全部", "途中", "途中"]],
  };
  for (const [way, [go, want]] of Object.entries(ways))
    for (const [k, v] of ["", "83", "0.001"].entries()) {
      if (want[k] === null) continue;
      cost().focus();
      await typeCost(v);
      cost().setSelectionRange(v.length, v.length);
      await go();
      expect([way, cost().value, picked(cost())]).toEqual([way, v, want[k]]);
    }
});
it("REQ-201・UI-WRITE-D7: 打ちかけの原価の横の「円」を押しても、続けて打った数が後ろにつながらない。ボタンは、欄の下の行に置く", async () => {
  await newBox();
  await scan(NO.red);
  await press("#pane", "原価が違う");
  expect(await type("7")).toBe("7");
  await mouse.pokeText(document.querySelector("#pane .ask"), "円", click);
  const cost = $("pane").querySelector<HTMLInputElement>("[data-cost]");
  if (at() === cost) await type("800"); // 欄に焦点が無ければ、打った字はどこにも入らない
  expect(cost?.value).toBe("7");
  // 欄そのものを押せば、置き換わる
  if (cost) await poke(cost);
  expect(await type("800")).toBe("800");
  expect(find("#pane", "決める")?.previousElementSibling?.tagName).toBe("DIV");
});
it("REQ-201・UI-RCV-D3: 番号の相手か数え方が替わった行は、選び直すまで入れられない。名だけが替わった行は、今の名で積む", async () => {
  const twin = {
    product_code: "KEY-white",
    product_name: "刺しゅう糸 白",
    auto_numbers: [NO.twin],
  };
  put("DRAFT-a", [
    { ...twin, cost_price: "100" },
    { product_code: "KEY-tape", product_name: "ゴムひも", quantity: "3", cost_price: "123.3" },
    { product_name: "毛糸 前の名" },
  ]);
  world.review = ["ROW-DRAFT-a-0"];
  await nav("仕入れ");
  took();
  await openRow("東問屋");
  const old = `刺しゅう糸 白 3 ball 100円 ${NO.twin}`;
  // 数え方が替わった行は、選び直すまで、前の数え方のまま残す（3玉を 3m にしない）
  expect(brief()).toEqual([
    "get_receiving_draft",
    [3, old, "ゴムひも 3 ball 123.3円", "毛糸 赤 3 ball 300円"],
  ]);
  expect([row("刺しゅう糸 白")[3], row("ゴムひも")[3], row("毛糸 赤")[3]]).toEqual([
    "商品を選び直す",
    "商品を選び直す",
    "",
  ]);
  expect([text($("will")), $("go").disabled]).toEqual(["選び直す商品が2つあります。", true]);
  await qty("ゴムひも", "1.5"); // 選び直すまでは、前の数え方で読む
  expect(row("ゴムひも")[3]).toBe("商品を選び直す");
  expect(brief()).toEqual([[4, old, "ゴムひも 1.5 ball 123.3円", "毛糸 赤 3 ball 300円"]]);
  await qty("ゴムひも", "3");
  took();
  await click(tr("刺しゅう糸 白").firstElementChild);
  await press("#pane", "刺しゅう糸 黒");
  expect(brief()).toEqual([
    [6, "刺しゅう糸 黒 3 ball 100円", "ゴムひも 3 ball 123.3円", "毛糸 赤 3 ball 300円"],
  ]);
  await click(tr("ゴムひも").firstElementChild);
  await press("#pane", "ゴムひも");
  expect(brief()).toEqual([
    [7, "刺しゅう糸 黒 3 ball 100円", "ゴムひも — m 123.3円", "毛糸 赤 3 ball 300円"],
  ]);
  expect(text($("will"))).toBe("数がまだの商品が1つあります。");
  await qty("ゴムひも", "0.15");
  expect([$("go").disabled, brief().length]).toEqual([false, 1]);
  // 調べられなかったら、中身は見せ、入れるのを止めて、もう一度読む
  world.review = null;
  await nav("仕入れ");
  await openRow("東問屋");
  took();
  expect([$("go").disabled, row("毛糸 赤")[1], text($("will"))]).toEqual([
    true,
    "3",
    "読んだ番号の商品を、確かめられませんでした。",
  ]);
  world.review = [];
  await click($("bagain"));
  expect([cmds(), $("go").disabled, $("bagain").hidden]).toEqual([
    ["get_receiving_draft"],
    false,
    true,
  ]);
});
it("REQ-201・UI-RCV-D3: 数え方が替わった行を選び直すと、読めなかった字も消える。開き直しても、新しい単位で戻らない", async () => {
  put("DRAFT-a", [{ product_code: "KEY-tape", product_name: "ゴムひも", quantity: "1.5" }]);
  await nav("仕入れ");
  await openRow("東問屋");
  expect(row("ゴムひも")).toEqual(["12.5", "1.5", "—", "商品を選び直す"]);
  took();
  await press("#pane", "ゴムひも");
  expect([brief(), row("ゴムひも")]).toEqual([
    [[3, "ゴムひも — m 300円"]],
    ["12.5", "", "—", "数がまだ"],
  ]);
  await nav("仕入れ");
  await openRow("東問屋");
  expect([row("ゴムひも")[1], $("go").disabled]).toEqual(["", true]);
});
it("REQ-201・UI-RCV-D4: 開いた途中の仕入れの日が、もう選べない日なら、選び直すまで入れられない。移ることはできる", async () => {
  put("DRAFT-a", [{}], { receiving_date: "2025-12-26" });
  put("DRAFT-b", [{}], { receiving_date: "2026-12-28", wholesaler_id: 12 });
  for (const house of ["東問屋", "西問屋"]) {
    await nav("仕入れ");
    await openRow(house);
    const why = "1年前から今日までの日を選ぶ";
    expect([text($("bdate")), text($("will")), $("go").disabled]).toEqual([
      `届いた日${why}`,
      why,
      true,
    ]);
    await nav("商品");
    expect(face()).toBe("goods");
  }
  await nav("仕入れ");
  await openRow("東問屋");
  await input($("bday"), "2025-12-27");
  expect([text($("bdate")), $("go").disabled]).toEqual(["届いた日", false]);
  await enterAll();
  expect(world.recs.map((r) => r.date)).toEqual(["2025-12-27"]);
});
it("REQ-201・UI-RCV-D1・D3: 番号を調べ直しても、同じ仕入れは 1 つ。後から足した行と日を、古い中身で消せない", async () => {
  put("DRAFT-a", [{}]);
  world.review = null;
  await nav("仕入れ");
  await openRow("東問屋");
  for (const review of [null, []]) {
    world.review = review;
    await click($("bagain"));
    expect(text($("trail"))).toBe("仕入れ東問屋 12月26日");
  }
  await input($("bday"), "2026-12-25");
  await scan(NO.blue);
  await qty("毛糸 青", "5");
  // 一覧と道筋から戻っても、調べ直した後の中身
  await press("#trail", "仕入れ");
  expect(list()).toEqual(["東問屋 12月25日 2 8 入れていない"]);
  await openRow("東問屋");
  expect(text($("trail"))).toBe("仕入れ東問屋 12月25日");
  await qty("毛糸 赤", "7");
  const [d] = world.drafts.values();
  expect([d.input.receiving_date, d.input.rows.map((r) => r.quantity)]).toEqual([
    "2026-12-25",
    ["7", "5"],
  ]);
});
it("REQ-201・UI-RCV-D3・D5: 番号を調べ直しても、年の答えは残る。計数の答えは、読み直した行ごと消える", async () => {
  world.cut = "12-20";
  world.counted = { "KEY-red": 9 };
  await newBox();
  await scan(NO.red);
  await click($("go"));
  await say("0", "no");
  await say("year", "no");
  expect($("cgo").disabled).toBe(false);
  await click($("cstop"));
  next = [["save_receiving_draft", "broken"]];
  await qty("毛糸 赤", "3");
  world.review = null;
  await click($("lostgo"));
  world.review = [];
  await click($("bagain"));
  await click($("go"));
  expect([win()[0].includes("＋1玉"), $("cgo").disabled]).toEqual([true, true]);
  await say("0", "no");
  expect($("cgo").disabled).toBe(false); // 計数だけに答え直せば進める
  took();
  await click($("cgo"));
  const { year_answer, count_answers } = (took()[0][1] as { req: DraftCommit }).req;
  expect([year_answer, count_answers]).toEqual([
    { cutoff: "12-20", next_year: true },
    [{ count_id: 9, included: false }],
  ]);
});
it("REQ-201・UI-RCV-D1・D6: 消して戻す、入れて取り消す、ほかの画面から戻る、のどれでも、道筋に同じ仕入れは 1 つ", async () => {
  const trail = () => text($("trail"));
  const one = "仕入れ東問屋 12月27日";
  await newBox();
  await scan(NO.red);
  await nav("商品");
  await nav("仕入れ");
  await openRow("東問屋");
  expect(trail()).toBe(one);
  await click($("bdel"));
  await click($("bundo"));
  expect([trail(), list().length]).toEqual(["仕入れ", 1]);
  await openRow("東問屋");
  expect(trail()).toBe(one);
  await enterAll();
  expect(trail()).toBe(one);
  await press("#pane", "この仕入れを取り消す");
  expect([trail(), $("bfind").hidden]).toEqual([one, false]);
  await qty("毛糸 赤", "4");
  await press("#trail", "仕入れ");
  expect(list()).toEqual([
    "東問屋 12月27日 1 4 入れていない",
    "東問屋 12月27日 1 123、1.5m 取り消し済み",
  ]);
});
it("REQ-201・UI-RCV-D4: 選べない日を打ったら、ほかの行を押しても、読んでも、原価を決めても、日を選び直すまで入れられない", async () => {
  await newBox();
  await scan(NO.red);
  const why = "届いた日1年前から今日までの日を選ぶ";
  const bad = "2026-12-28";
  await input($("bday"), bad);
  const day = () => [text($("bdate")), $("bday").value];
  await click(tr("毛糸 赤").firstElementChild);
  expect(day()).toEqual([why, bad]);
  await scan(NO.blue);
  expect(day()).toEqual([why, bad]);
  await press("#pane", "原価が違う");
  await typeCost("84");
  took();
  await click($("go"));
  await click($("cgo")); // 窓が出ていれば、入ってしまう
  expect([day(), at() === $("bday"), cmds(), world.recs.length]).toEqual([
    [why, bad],
    true,
    ["save_receiving_draft"],
    0,
  ]);
  await input($("bday"), "2026-12-26");
  expect(day()).toEqual(["届いた日", "2026-12-26"]);
  await enterAll();
  expect(world.recs.map((r) => r.date)).toEqual(["2026-12-26"]);
  // 次に開いた仕入れは、その仕入れの日
  await newBox();
  expect(day()).toEqual(["届いた日", "2026-12-27"]);
});
it("REQ-201・UI-RCV-D2・D4: 日の保存を「保存しない」で捨てたら、欄も、書いてある日に戻る", async () => {
  await newBox();
  await scan(NO.red);
  next = [["save_receiving_draft", "broken"]];
  await input($("bday"), "2026-12-26");
  await click($("lostgo"));
  expect([$("bday").value, text($("trail"))]).toEqual(["2026-12-27", "仕入れ東問屋 12月27日"]);
});
it("REQ-201・UI-RCV-D4: 数・原価・届いた日は、裏側が読める字で下書きへ入る", async () => {
  await newBox();
  await scan(NO.red);
  const last = () => {
    const [cmd, a] = took().at(-1) ?? ["", null];
    if (cmd !== "save_receiving_draft") return cmd;
    const { receiving_date, rows } = (a as { req: DraftSave }).req.input;
    return [receiving_date, rows[0].quantity, rows[0].cost_price].join(" ");
  };
  expect([$("bday").value, last()]).toEqual(["2026-12-27", "2026-12-27 1 300"]);
  for (const [v, want] of [
    ["１２００", "1200"],
    [" 3 ", "3"],
    ["1,200", "1,200"],
    ["", ""],
    ["0", "0"],
    [NO.blue, NO.blue],
  ]) {
    await qty("毛糸 赤", v);
    expect(last()).toBe(`2026-12-27 ${want} 300`);
  }
  expect([box("毛糸 赤").value, text($("will")), $("go").disabled]).toEqual([
    NO.blue,
    "数がまだの商品が1つあります。",
    true,
  ]);
  await qty("毛糸 赤", "0");
  expect([row("毛糸 赤")[3], $("go").disabled]).toEqual(["数を確かめる", true]);
  await qty("毛糸 赤", "2");
  const cost = async (v: string) => {
    await press("#pane", "原価が違う");
    await typeCost(v);
    await press("#pane", "決める");
  };
  took();
  for (const [v, want] of [
    ["83.33", "83.33"],
    ["８３．５", "83.5"],
    ["0", "0"],
    ["999999.99", "999999.99"],
  ]) {
    await click(tr("毛糸 赤").firstElementChild);
    await cost(v);
    expect(last()).toBe(`2026-12-27 2 ${want}`);
  }
  for (const [v, why] of [
    ["1000000", "数が大きすぎる"],
    ["8,333", "0.01円までの数で打つ"],
    ["", "数を打つ"],
  ]) {
    await cost(v);
    expect([took(), text($("pane").querySelector(".err"))]).toEqual([[], why]);
    await press("#pane", "やめる");
  }
  // 届いた日
  await input($("bday"), "2026-12-26");
  expect([last(), text($("trail"))]).toEqual(["2026-12-26 2 999999.99", "仕入れ東問屋 12月26日"]);
  await input($("bday"), "2025-12-27");
  expect([last(), text($("trail"))]).toEqual([
    "2025-12-27 2 999999.99",
    "仕入れ東問屋 2025年12月27日",
  ]);
  for (const v of ["2026-12-28", "2025-12-26", ""]) {
    await input($("bday"), v);
    expect([took(), text($("bdate"))]).toEqual([[], "届いた日1年前から今日までの日を選ぶ"]);
    await nav("商品");
    expect([face(), at() === $("bday")]).toEqual(["box", true]);
  }
});
it("REQ-201・D-204・UI-RCV-D5: 聞くことを読んでから窓を出し、決めた一覧と答えを送る。結果は窓と同じ順で、在庫を読み直す", async () => {
  world.cut = "12-20";
  await newBox();
  await scan(NO.red);
  await qty("毛糸 赤", "3");
  await scan(NO.range);
  await qty("毛糸 藤", "2");
  world.counted = { "KEY-range": 41 };
  took();
  await click($("go"));
  expect(took()).toEqual([
    [
      "read_receiving_questions",
      { wholesalerId: 11, receivingDate: "2026-12-27", productCodes: ["KEY-red", "KEY-range"] },
    ],
  ]);
  expect(win()).toEqual([
    "毛糸 藤 ＋2玉 7〜8 9〜10 200円 この2玉は、もう数えましたかはいまだ",
    "毛糸 赤 ＋3玉 2 5 900円",
  ]);
  expect(text($("cyr"))).toBe("伝票の日付は、12月20日までですかはいいいえ");
  expect([$("cgo").disabled, text($("cfrom"))]).toEqual([true, "東問屋から、12月27日に届いた分"]);
  await say("1", "yes");
  expect(win()[0]).toContain("7〜8 7〜8");
  await say("year", "no");
  expect($("cgo").disabled).toBe(false);
  // 計数と境が同じまま、数だけを直すと、その数を聞き直す
  await click($("cstop"));
  await qty("毛糸 藤", "3");
  took();
  await click($("go"));
  expect($("cgo").disabled).toBe(true);
  await say("1", "yes");
  world.goods[0].stock_quantity = 4; // 開いている間に売り買いが動いた。読み直した値を出す
  await click($("cgo"));
  const [ask, commit, ...rest] = took();
  expect(ask[0]).toBe("read_receiving_questions");
  const [id] = world.drafts.keys();
  const key = (commit[1] as { req: DraftCommit }).req.idempotency_key;
  expect(key).not.toBe("");
  expect(commit).toEqual([
    "commit_receiving_draft",
    {
      req: {
        ...{ draft_id: id, revision: 5, idempotency_key: key, confirmations: [] },
        year_answer: { cutoff: "12-20", next_year: true },
        count_answers: [{ count_id: 41, included: true }],
      },
    },
  ]);
  expect(rest).toEqual([
    ["get_product", { productCode: "KEY-red" }],
    ["get_product", { productCode: "KEY-range" }],
  ]);
  expect(pane()).toBe(
    "在庫に入れました14時05分に6点を入れました。この仕入れを取り消す店の在庫入荷前入荷後毛糸 藤7〜87〜8毛糸 赤25",
  );
  expect(at() === $("pane").querySelector("h2")).toBe(true);
  expect([box("毛糸 赤").readOnly, $("go").hidden, $("bye").hidden]).toEqual([true, true, false]);
  // 取引先の、メーカーごとの件数を読み直す
  world.got = 6;
  await nav("取引先");
  expect(cmds()).toEqual(["list_suppliers_with_usage"]);
  await click([...$("vlist").querySelectorAll("td")].find((c) => text(c) === "乙社"));
  await press("#vpane", "ほかのメーカーをここへ統合する");
  await click($("vpane").querySelector('[data-name="甲社"]'));
  expect(text($("vpane"))).toContain("と仕入れ6件が移る");
  await nav("商品");
  const stock = [...$("list").querySelectorAll("tr")].find((r) => text(r).includes("毛糸 赤"));
  expect(text(stock?.querySelector(".stock"))).toBe("7玉");
});
it("REQ-201・UI-RCV-D5: 「まだ」と「はい」（今年）は、足す・今年と送る。問いが無ければ、答えを送らない", async () => {
  world.cut = "12-20";
  world.counted = { "KEY-red": 9 };
  await newBox();
  await scan(NO.red);
  await click($("go"));
  await say("0", "no");
  await say("year", "yes");
  expect(win()[0]).toContain("＋1玉 2 3");
  took();
  await click($("cgo"));
  const req = (took()[0][1] as { req: DraftCommit }).req;
  expect([req.year_answer, req.count_answers]).toEqual([
    { cutoff: "12-20", next_year: false },
    [{ count_id: 9, included: false }],
  ]);
  world.cut = null;
  world.counted = {};
  await newBox("乙社");
  await scan(NO.red);
  took();
  await click($("go"));
  expect($("cyr").hidden).toBe(true);
  await click($("cgo"));
  const [ask, commit] = took();
  expect(ask[1]).toEqual({
    wholesalerId: null,
    receivingDate: "2026-12-27",
    productCodes: ["KEY-red"],
  });
  const plain = (commit[1] as { req: DraftCommit }).req;
  expect([plain.year_answer, plain.count_answers]).toEqual([null, []]);
});
it.each([
  ["数が大きすぎる", "10000", [], "数がまだの商品が1つあります。", "数"],
  ["数が空", "", [], "数がまだの商品が1つあります。", "数"],
  ["選び直す行", "5", ["ROW"], "選び直す商品が1つあります。", "数"],
  ["調べられない", "5", null, "読んだ番号の商品を、確かめられませんでした。", "bagain"],
] as [string, string, string[] | null, string, string][])(
  "REQ-201・UI-RCV-D5: 保存を待つ間に「保存しない」で前の中身（%s）へ戻ったら、窓を出さず、直す所へ戻す",
  async (_, was, review, why, to) => {
    await newBox("西問屋");
    await scan(NO.red);
    await scan(NO.blue);
    await qty("毛糸 赤", was);
    next = [["save_receiving_draft", "broken"]];
    await qty("毛糸 赤", "3");
    const [d] = world.drafts.values();
    world.review = review?.map(() => d.input.rows[0].row_id) ?? null;
    took();
    await click($("go"));
    await click($("lostgo"));
    await click($("cgo")); // 窓が出ていれば、入ってしまう
    expect([cmds(), world.recs.length, $("cdlg").hasAttribute("open")]).toEqual([
      ["get_receiving_draft"],
      0,
      false,
    ]);
    expect([row("毛糸 赤")[1], text($("will")), $("go").disabled]).toEqual([was, why, true]);
    expect(at() === (to === "数" ? box("毛糸 赤") : $(to))).toBe(true);
  },
);
it("REQ-201・UI-RCV-D5: 窓を出している間に日付が変わり、届いた日が 1 年より前になったら、入れない", async () => {
  await newBox();
  await scan(NO.red);
  await input($("bday"), "2025-12-27");
  await click($("go"));
  expect([$("cdlg").hasAttribute("open"), $("cgo").disabled]).toEqual([true, false]);
  took();
  await click($("cgo"), 10 * 3600 * 1000);
  expect([took(), world.recs.length, $("go").disabled]).toEqual([[], 0, true]);
  expect(pane().startsWith("毛糸 赤1年前から今日までの日を選ぶ")).toBe(true);
});
it("REQ-201・UI-RCV-D5: 送る版は、窓を出した時の版。後から替わった中身を入れない", async () => {
  await newBox();
  await scan(NO.red);
  await click($("go"));
  const { S } = await import("../state");
  S.dv.rev = 9;
  took();
  await click($("cgo"));
  expect((took()[0][1] as { req: DraftCommit }).req.revision).toBe(1);
});
it("REQ-201・D-204・UI-RCV-D5: 締めの日がどの日でも、答えの後の文は、締めの前か後かだけを言う", async () => {
  const told = () => text($("cyr").lastElementChild);
  for (const [cut, day] of [
    ["11-20", "11月20日"],
    ["11-30", "11月30日"],
    ["12-20", "12月20日"],
  ]) {
    world.cut = cut;
    await newBox();
    await scan(NO.red);
    await click($("go"));
    expect(text($("cyq"))).toBe(`伝票の日付は、${day}までですか`);
    await say("year", "yes");
    expect(told()).toBe("問屋の締めまでなので、年内払いです。年末の棚卸しの金額に入れます。");
    await say("year", "no");
    expect(told()).toBe("問屋の締めの後なので、翌年払いです。年末の棚卸しの金額には入れません。");
    await click($("cstop"));
  }
});
it("SPEC-UNIT-D5・UI-RCV-D4: 原価は 0円でも入れられ、開き直しても 0円のまま", async () => {
  await newBox();
  await scan(NO.red);
  await press("#pane", "原価が違う");
  expect(text($("pane").querySelector("strong"))).toBe("原価（税抜）");
  await typeCost("0");
  await press("#pane", "決める");
  await nav("仕入れ");
  await openRow("東問屋");
  expect(pane()).toContain("原価（税抜）0円");
  await enterAll();
  expect(world.recs[0].rows[0].cost).toBe(0);
});
it("SPEC-UNIT-D6・D9・UI-RCV-D5: 行は 1/100円に丸め、合計は足してから円に丸める", async () => {
  await newBox();
  await scan(NO.tape);
  await qty("ゴムひも", "0.15");
  await click($("go"));
  expect([win(), sums()]).toEqual([
    ["ゴムひも ＋0.15m 12.5 12.65 18.50円"],
    ["商品1商品", "入れる数0.15m", "仕入れの金額19円"],
  ]);
  await click($("cstop"));
  await newBox();
  for (const k of [0, 1, 2]) await scan(`490000000010${k}`);
  await click($("go"));
  expect(sums()[2]).toBe("仕入れの金額241円"); // 小数で足すと 240円
  await click($("cstop"));
  await newBox();
  await scan(NO.red);
  await press("#pane", "原価が違う");
  await typeCost("83.33");
  await scan(NO.blue);
  await press("#pane", "原価が違う");
  await typeCost("83.33");
  await click($("go")); // 「決める」を押さなくても、打った原価に決まる
  expect([win().map((x) => x.split(" ").at(-1)), sums()[2]]).toEqual([
    ["83.33円", "83.33円"],
    "仕入れの金額167円",
  ]);
});
it.each([
  [
    "失敗",
    "broken",
    "東問屋の仕入れを保存できませんでした。打った内容は残っています。保存しないもう一度保存",
  ],
  ["断り", "denied", ""],
] as const)(
  "REQ-201・D-205・UI-WRITE-D10: 入れるときの%s。答えと「合っている」が残り、入っていない。次に押すと 1 回だけ入る",
  async (_, how, lost) => {
    world.goods[0].selling_price = 100; // 原価より安い
    await open();
    world.counted = { "KEY-red": 9 };
    await newBox();
    await scan(NO.red);
    await click($("go"));
    await say("0", "no");
    await click($("cdlg").querySelector("[data-ok]"));
    next = [["commit_receiving_draft", how]];
    took();
    await click($("cgo"));
    expect([cmds(), band(), world.recs.length, face()]).toEqual([
      ["commit_receiving_draft"],
      lost,
      0,
      "box",
    ]);
    if (how === "denied") {
      expect(pane().startsWith("毛糸 赤断る訳")).toBe(true);
      expect(at() === $("pane").querySelector("h2")).toBe(true);
      await click($("go"));
      expect([$("cgo").disabled, cmds()]).toEqual([false, ["read_receiving_questions"]]); // 聞き直さない
      await click($("cgo"));
      expect(world.recs.length).toBe(1);
      return;
    }
    const key = () => (took()[0][1] as { req: DraftCommit }).req.idempotency_key;
    next = [["commit_receiving_draft", "broken"]];
    await click($("lostdo"));
    const a = key();
    await click($("lostdo")); // 同じ物を、同じ鍵で送る。窓は出さない
    expect([key(), world.recs.length, pane().startsWith("在庫に入れました")]).toEqual([a, 1, true]);
  },
);
it.each(["read_receiving_questions", "commit_receiving_draft"])(
  "REQ-201・UI-RCV-D5: 商品を選ぶ面を出したまま断られたら（%s）、仕入れの行の面に戻して、訳を出す",
  async (cmd) => {
    await newBox();
    await scan(NO.red);
    await scan(NO.twin);
    expect(pane().startsWith("届いた商品を選ぶ")).toBe(true);
    next = [[cmd, "denied"]];
    await enterAll();
    expect([pane().startsWith("毛糸 赤断る訳"), tr("毛糸 赤").className]).toEqual([
      true,
      "end cur",
    ]);
    expect(at() === $("pane").querySelector("h2")).toBe(true);
    expect([world.recs.length, missed()]).toEqual([0, `足せなかった番号: ${NO.twin}`]);
  },
);
it("REQ-201・D-205・UI-RCV-D5: 返事を失ったら下書きを読む。入っていれば結果を出し、いなければ同じ鍵で 1 回だけ送る", async () => {
  await newBox();
  await scan(NO.red);
  await click($("go"));
  next = [["commit_receiving_draft", "wrote"]];
  took();
  await click($("cgo"));
  expect([cmds(), world.recs.length, pane().startsWith("在庫に入れました"), band()]).toEqual([
    ["commit_receiving_draft", "get_receiving_draft", "get_product"],
    1,
    true,
    "",
  ]);
  await newBox();
  await scan(NO.blue);
  await click($("go"));
  next = [["commit_receiving_draft", "lost"]];
  took();
  await click($("cgo"));
  const [a, look, b] = took();
  expect([look[0], b]).toEqual(["get_receiving_draft", a]);
  expect(world.recs.length).toBe(2);
  // 読み直せなければ、窓を読み直す。在庫は画面で計算しない
  await newBox();
  await scan(NO.blue);
  next = [["get_product", "broken"]];
  await enterAll();
  expect([reloads, world.recs.length]).toEqual([1, 3]);
});
it("UI-WRITE-D1: 入れた後に続けて押した 2 回目は「取り消す」に、取り消した後の 2 回目は「消す」に当たらない", async () => {
  await newBox();
  await scan(NO.red);
  await enterAll();
  took();
  await press("#pane", "この仕入れを取り消す", 100);
  await click(find("#pane", "この仕入れを取り消す") ?? $("pane"), 100, 2);
  expect([took(), world.recs[0].gone]).toEqual([[], false]);
  await press("#pane", "この仕入れを取り消す");
  expect([world.recs[0].gone, text($("bdel"))]).toEqual([true, "この仕入れを消す"]);
  took();
  await click($("bdel"), 100, 2);
  expect([took(), face()]).toEqual([[], "box"]);
});
it("REQ-201・UI-RCV-D6: 消して、取引先をまとめて、ほかの画面を見ても、元に戻せる。戻すのは、今の版で", async () => {
  await newBox();
  await scan(NO.red);
  await press("#pane", "原価が違う");
  await typeCost("83.33");
  await click($("bdel"));
  const [id] = world.drafts.keys();
  expect(took().slice(2, 3)).toEqual([
    ["set_receiving_draft_deleted", { id, revision: 2, deleted: true }],
  ]);
  expect([face(), list(), text($("bwill")), at() === $("bundo")]).toEqual([
    "boxes",
    [],
    "東問屋 12月27日の仕入れを消しました。",
    true,
  ]);
  const d = world.drafts.get(id);
  if (d) d.rev = 8; // まとめると、版が進む
  await nav("商品");
  await nav("仕入れ");
  took();
  await click($("bundo"));
  expect(took().slice(0, 2)).toEqual([
    ["get_receiving_draft", { id }],
    ["set_receiving_draft_deleted", { id, revision: 8, deleted: false }],
  ]);
  expect([list(), $("bundo").hidden]).toEqual([["東問屋 12月27日 1 1 入れていない"], true]);
  await openRow("東問屋");
  expect([row("毛糸 赤"), pane().includes("原価（税抜）83.33円")]).toEqual([
    ["2", "1", "3", ""],
    true,
  ]);
  // 断られたら、訳を出して、消さない
  next = [["set_receiving_draft_deleted", "denied"]];
  await click($("bdel"));
  expect([face(), pane().startsWith("毛糸 赤断る訳")]).toEqual(["box", true]);
});
const cancelCmds = [
  "cancel_inventory_record",
  "get_receiving_record",
  "save_receiving_draft",
  "get_product",
];
it.each([
  ["書けた", [], cancelCmds],
  [
    "失敗",
    [["cancel_inventory_record", "broken"]],
    [...cancelCmds.slice(0, 2), "get_product", ...cancelCmds],
  ],
  [
    "書けたのに返事なし",
    [["cancel_inventory_record", "wrote"]],
    [cancelCmds[0], ...cancelCmds.slice(1)],
  ],
  [
    "届かず返事なし",
    [["cancel_inventory_record", "lost"]],
    [...cancelCmds.slice(0, 2), "get_product", ...cancelCmds],
  ],
  [
    "下書きの返事なし",
    [["save_receiving_draft", "wrote"]],
    [...cancelCmds.slice(0, 3), ...cancelCmds.slice(1)],
  ],
  [
    "下書きが失敗",
    [["save_receiving_draft", "broken"]],
    [...cancelCmds.slice(0, 3), ...cancelCmds.slice(1)],
  ],
  [
    "取り消した後の記録が読めない",
    [["get_receiving_record", "broken"]],
    [...cancelCmds.slice(0, 2), ...cancelCmds.slice(1)],
  ],
  [
    "取り消した後の商品が読めない",
    [["get_product", "broken"]],
    [...cancelCmds, ...cancelCmds.slice(1)],
  ],
] as [string, typeof next, string[]][])(
  "REQ-208・D-163・UI-RCV-D6: 取り消し（%s）。記録と商品を読み直し、同じ中身の途中が 1 つできる",
  async (_, how, want) => {
    did(71, "2026-12-20", [RED]);
    world.goods[0].stock_quantity = 1; // 入れた後に 2 玉売れた
    await nav("仕入れ");
    await openRow("12月20日");
    took();
    next = structuredClone(how);
    await click($("bdel"));
    if (band()) await click($("lostdo"));
    const all = took();
    expect(all.map(([c]) => c)).toEqual(want);
    const saves = all.filter(([c]) => c === "save_receiving_draft").map(([, a]) => a);
    expect(new Set(saves.map((x) => JSON.stringify(x))).size).toBe(1); // いつも同じ ID・版・中身
    expect(lines((saves[0] as { req: DraftSave }).req.input)).toEqual(["毛糸 赤 3 ball 83.33円"]);
    expect([world.drafts.size, world.recs[0].gone]).toEqual([1, true]);
    expect([text($("trail")), row("毛糸 赤"), box("毛糸 赤").readOnly]).toEqual([
      "仕入れ東問屋 12月20日",
      ["-2", "3", "1", ""],
      false,
    ]);
    expect(pane().startsWith("毛糸 赤毛糸 赤の在庫が−2玉です。")).toBe(true);
    // 直して、もう一度入れられる。取り消した記録は残る
    await qty("毛糸 赤", "1");
    await enterAll();
    expect(world.goods[0].stock_quantity).toBe(-1);
    await nav("仕入れ");
    expect(list()).toEqual([
      "東問屋 12月20日 1 123、1.5m 済み",
      "東問屋 12月20日 1 123、1.5m 取り消し済み",
    ]);
  },
);
it.each([
  ["get_receiving_record", "broken", "lostdo", 0],
  ["get_receiving_record", "denied", "lostgo", 0],
  ["save_receiving_draft", "broken", "lostgo", 0],
  ["get_product", "broken", "lostdo", 1],
] as const)(
  "REQ-208・UI-RCV-D6・UI-WRITE-D11 の 5: 取り消した後の %s が続けて%s でも、取り消せなかったとは言わない。%s で続きだけをする",
  async (cmd, how, go, drafts) => {
    did(71, "2026-12-20", [RED]);
    await nav("仕入れ");
    await openRow("12月20日");
    next = [
      [cmd, how],
      [cmd, how],
    ];
    await click($("bdel"));
    expect([band(), world.recs[0].gone, world.drafts.size]).toEqual([
      "東問屋の仕入れの取り消しを保存できたか分かりません。打った内容は残っています。保存しないもう一度保存",
      true,
      drafts,
    ]);
    took();
    await click($(go));
    expect([cmds(), band(), world.drafts.size]).toEqual([cancelCmds.slice(1), "", 1]);
    expect([row("毛糸 赤")[1], box("毛糸 赤").readOnly]).toEqual(["3", false]);
  },
);
it.each([
  ["denied", "get_product", "broken"],
  ["denied", "get_receiving_record", "broken"],
  ["broken", "get_product", "broken"],
  ["broken", "get_receiving_record", "broken"],
  ["denied", "get_product", "lost"],
  ["denied", "get_receiving_record", "lost"],
  ["broken", "get_product", "lost"],
  ["broken", "get_receiving_record", "lost"],
] as const)(
  "REQ-208・UI-RCV-D6・UI-WRITE-D11 の 5: 取り消しの返事が %s で、後の %s も %s なら、取り消しを自動では送り直さず、初めの返事を出す",
  async (how, cmd, then) => {
    const tries = (v: string[]) => v.filter((c) => c === "cancel_inventory_record").length;
    const broken = "東問屋の仕入れの取り消しを保存できませんでした。打った内容は残っています。";
    did(71, "2026-12-20", [RED]);
    for (const times of [1, 2]) {
      await nav("仕入れ");
      await openRow("12月20日");
      took();
      next = [
        ["cancel_inventory_record", how],
        ...Array<(typeof next)[0]>(times).fill([cmd, then]),
      ];
      await click($("bdel"));
      let all = cmds();
      if (times > 1) {
        expect(band()).toContain("取り消しを保存できたか分かりません。");
        await click($("lostdo")); // 続きを読むだけ
        all = [...all, ...cmds()];
      }
      expect([tries(all), world.recs[0].gone, world.drafts.size]).toEqual([1, false, 0]);
      expect([pane().startsWith("毛糸 赤断る訳"), band().startsWith(broken)]).toEqual([
        how === "denied",
        how === "broken",
      ]);
      if (how === "broken" && times < 2) await click($("lostgo"));
    }
    // 押し直せば、送り直す。帯の「もう一度保存」も同じ
    took();
    await click($(how === "broken" ? "lostdo" : "bdel"));
    expect([tries(cmds()), world.recs[0].gone, world.drafts.size]).toEqual([1, true, 1]);
  },
);
it("REQ-208・UI-RCV-D6: 2 商品の仕入れを取り消すと、2 つとも読み直した在庫になる", async () => {
  did(71, "2026-12-20", [RED, { ...RED, code: "KEY-blue" }]);
  await nav("仕入れ");
  await openRow("12月20日");
  took();
  Object.assign(world.goods[0], { stock_quantity: 9 });
  Object.assign(world.goods[1], { stock_quantity: 8 });
  await click($("bdel"));
  expect(took().filter(([c]) => c === "get_product")).toEqual([
    ["get_product", { productCode: "KEY-red" }],
    ["get_product", { productCode: "KEY-blue" }],
  ]);
  expect([row("毛糸 赤"), row("毛糸 青")]).toEqual([
    ["6", "3", "9", ""],
    ["5", "3", "8", ""],
  ]);
});
it("REQ-208・UI-RCV-D6: 取り消しが断られ、記録も取り消していなければ、訳を出し、下書きは書かない。「保存しない」の後も、記録と商品を読む", async () => {
  did(71, "2026-12-20", [RED]);
  await nav("仕入れ");
  await openRow("12月20日");
  took();
  next = [["cancel_inventory_record", "denied"]];
  await click($("bdel"));
  expect([cmds(), pane().startsWith("毛糸 赤断る訳"), world.drafts.size]).toEqual([
    ["cancel_inventory_record", "get_receiving_record", "get_product"],
    true,
    0,
  ]);
  next = [["cancel_inventory_record", "broken"]];
  await click($("bdel"));
  took();
  world.goods[0].stock_quantity = 6;
  await click($("lostgo"));
  expect([cmds(), world.drafts.size, band()]).toEqual([
    ["get_receiving_record", "get_product"],
    0,
    "",
  ]);
  await nav("商品");
  const r = [...$("list").querySelectorAll("tr")].find((x) => text(x).includes("毛糸 赤"));
  expect(text(r?.querySelector(".stock"))).toBe("6玉");
});
it("REQ-208・UI-WRITE-D11 の 4: 取り消しの途中の × は、下書きを書いてから閉じる", async () => {
  const { shut } = await import("../start");
  const bye = vi.fn();
  did(71, "2026-12-20", [RED]);
  await nav("仕入れ");
  await openRow("12月20日");
  // 記録を読む間に、初めて × を押す
  next = [["get_receiving_record", "hold"]];
  await click($("bdel"));
  shut(bye);
  expect([world.drafts.size, bye.mock.calls.length]).toEqual([0, 0]);
  await free();
  expect([world.drafts.size, bye.mock.calls.length]).toEqual([1, 1]);
  // 返事を失い、読み直しも読めず、× の後に「保存しない」
  world = first();
  did(71, "2026-12-20", [RED]);
  await open();
  const again = await import("../start");
  await nav("仕入れ");
  await openRow("12月20日");
  next = [
    ["cancel_inventory_record", "wrote"],
    ["get_receiving_record", "lost"],
  ];
  await click($("bdel"));
  again.shut(bye);
  expect([world.drafts.size, bye.mock.calls.length]).toEqual([0, 1]);
  await click($("lostgo"));
  expect([world.drafts.size, bye.mock.calls.length]).toEqual([1, 2]);
});
it("REQ-208・UI-RCV-D6: 1 年より前の仕入れと、取り消した仕入れには、「取り消す」を出さない", async () => {
  did(71, "2025-12-26", [RED]);
  did(72, "2025-12-27", [RED]);
  did(73, "2026-12-01", [RED]);
  world.recs[0].gone = true;
  await nav("仕入れ");
  for (const [day, hidden] of [
    ["2025年12月26日", true],
    ["2025年12月27日", false],
    ["12月1日", true],
  ] as const) {
    await openRow(day);
    expect([day, $("bdel").hidden, $("bdate").hidden]).toEqual([day, hidden, true]);
    await nav("仕入れ");
  }
});
