// @vitest-environment happy-dom
// 在庫の履歴（REQ-303・REQ-208、56 の UI-HIST-D1〜D7）。店の版を開き、裏側だけを作り物にする。
// 送った command は、いつも名と引数の列を丸ごと比べる。hold に入れた command は、free() まで返事をしない
import { mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { StockHistoryGroup, StockHistoryQuery, StockHistoryRow } from "../../lib/bindings";
import { poke } from "./mouse";

const good = (key: string, name: string, o: object = {}) => ({
  ...{ product_code: key, name, jan_code: null as string | null },
  ...{ department_name: "糸", supplier_name: "甲社", selling_price: 500, cost_price_centi: 31050 },
  ...{ instore_code: null as string | null, maker_code: null as string | null },
  ...{ stock_quantity: 9, stock_unit: "ball", is_discontinued: false },
  ...{ stock_range_low: null as number | null, stock_range_high: null as number | null },
  ...o,
});
type Good = ReturnType<typeof good>;
interface Opt {
  date?: string;
  /** 書いた時 */
  saved?: string;
  /** 元の記録の番号。null は、元の記録が分からない行 */
  ref?: number | null;
}
/** ct の by は、直した幅。null は、保存する直前の在庫が範囲だった数 */
const TODAY = "2026-12-28";
const NEXT = "2026-12-29";
/** 時計の今日 */
const day = () => (new Date().getDate() === 28 ? TODAY : NEXT);
const LATE = "日付が変わりました。棚を見て、もう一度数を打ってください";
/** 動き。n と after は、裏側の整数 */
const mv = (
  group: StockHistoryGroup,
  key: string,
  id: number,
  n: number,
  after: number,
  { date = TODAY, saved = `${date}T13:05:00`, ref = null }: Opt = {},
): StockHistoryRow => ({
  ...{ group, product_code: key, product_name: "", stock_unit: "ball" },
  item: {
    ...{ kind: "movement", business_date: date, saved_at: saved, count: null },
    movement: {
      ...{ id, product_code: key, movement_type: "receiving", quantity: n, stock_after: after },
      reference_type:
        ref === null ? null : group === "received" ? "receiving_record" : "disposal_record",
      ...{ reference_id: ref, source: null, note: null, created_at: saved },
    },
  },
});
/** 数えた記録 */
const ct = (
  group: "adjusted" | "stocktaken",
  key: string,
  id: number,
  value: number,
  { date = TODAY, saved = `${date}T09:55:00`, by = null }: Opt & { by?: number | null } = {},
): StockHistoryRow => ({
  ...{ group, product_code: key, product_name: "", stock_unit: "ball" },
  item: {
    ...{ kind: "count", business_date: date, saved_at: saved, movement: null },
    count: {
      ...{ id, count_value: value, change: by, stock_unit: "ball" as const },
      ...{ stocktake_id: null, source: null },
    },
  },
});
interface Disposal {
  key: string;
  date: string;
  cost: number;
  n: number;
  gone?: boolean;
}
/** 裏側。stock は、次に書いた後の在庫（範囲は 2 つ組）。無ければ、増減のとおり */
let world: {
  goods: Good[];
  rows: StockHistoryRow[];
  total?: number;
  lost: Record<number, Disposal>;
  stock: (number | [number, number])[];
};
let sent: [string, unknown][] = [];
let checked = 0;
/** 次の 1 回だけの返事。wrote は、書けたのに返事だけを失う。ok は、いつもの返事（後の回だけを替えるとき） */
type How = "broken" | "denied" | "gone" | "wrote" | "ok";
let next: [string, How][] = [];
let hold: string[] = [];
let waiting: (() => void)[] = [];
let reload = vi.fn();
const err = (kind: string) => ({
  ...{ kind, message: kind === "internal" ? "裏側の文" : "断る訳", field: null },
  error_id: kind === "internal" ? "E-1" : null,
});
const fail = (kind: string): never => {
  // eslint-disable-next-line @typescript-eslint/only-throw-error -- 裏側は CmdError をそのまま投げる
  throw err(kind);
};
const goodOf = (key: string) => {
  const p = world.goods.find((x) => x.product_code === key);
  if (!p) throw new Error(`無い商品 ${key}`);
  return p;
};
/** 書いた後の在庫 */
const put = (key: string, n: number) => {
  const to = world.stock.shift();
  const [low, high] = Array.isArray(to) ? to : [null, null];
  const p = goodOf(key);
  p.stock_quantity = Array.isArray(to) ? to[1] : (to ?? p.stock_quantity + n);
  Object.assign(p, { stock_range_low: low, stock_range_high: high });
};
/** 取り消した後の在庫。書く時の put と同じ数を、書かずに返す */
const peek = (key: string, n: number) => {
  const p = goodOf(key);
  const to = world.stock.at(0) ?? p.stock_quantity + n;
  const [low, high] = Array.isArray(to) ? to : [null, null];
  const { stock_quantity, stock_range_low, stock_range_high } = p;
  return {
    product_code: key,
    before: { stock_quantity, stock_range_low, stock_range_high },
    after: {
      stock_quantity: Array.isArray(to) ? to[1] : to,
      ...{ stock_range_low: low, stock_range_high: high },
    },
  };
};
const refOf = (r: StockHistoryRow) => r.item.movement?.reference_id;
let made = 500;
const back: Record<string, (a: never) => unknown> = {
  list_stock_history: ({ query: q }: { query: StockHistoryQuery }) => {
    if (!q.product_codes && !q.date_from) fail("validation");
    const v = world.rows.filter(
      (r) =>
        (!q.product_codes || q.product_codes.includes(r.product_code)) &&
        (!q.group || r.group === q.group) &&
        r.item.business_date >= (q.date_from ?? ""),
    );
    const items = v.slice(0, q.per_page).map((r) => {
      const { name, stock_unit } = goodOf(r.product_code);
      return { ...r, product_name: name, stock_unit };
    });
    return { items, total_count: world.total ?? v.length, page: 1, per_page: q.per_page };
  },
  get_product: ({ productCode }: { productCode: string }) => goodOf(productCode),
  get_disposal_record: ({ recordId }: { recordId: number }) => {
    const d = world.lost[recordId];
    return {
      ...{
        id: recordId,
        disposal_date: d.date,
        canceled_at: d.gone ? "2026-12-28T14:05:00" : null,
      },
      items: [{ product_code: d.key, quantity: d.n, cost_price_centi: d.cost }],
    };
  },
  preview_record_cancel: ({ recordId: id }: { recordId: number }) => {
    const d = world.lost[id];
    if (d.gone) fail("validation");
    return { stock_warnings: [], stocks: [peek(d.key, d.n)] };
  },
  preview_stock_count_cancel: ({ countId }: { countId: number }) => {
    const r = world.rows.find((x) => x.item.count?.id === countId);
    return r ? peek(r.product_code, 0) : fail("validation");
  },
  cancel_inventory_record: ({ recordId: id }: { recordId: number }) => {
    const d = world.lost[id];
    if (d.gone) fail("validation");
    d.gone = true;
    world.rows = world.rows.filter((r) => r.group !== "disposed" || refOf(r) !== id);
    put(d.key, d.n);
    return { stock_warnings: [] };
  },
  cancel_stock_count: ({ countId }: { countId: number }) => {
    const r = world.rows.find((x) => x.item.count?.id === countId);
    world.rows = world.rows.filter((x) => x !== r);
    if (r) put(r.product_code, 0);
    return null;
  },
  create_disposal: ({ req }: { req: { disposal_date: string; items: [Disposal & Req] } }) => {
    const [x] = req.items;
    const id = ++made;
    const [key, n] = [x.product_code, x.quantity];
    world.lost[id] = { key, n, date: req.disposal_date, cost: x.cost_price_centi };
    put(key, -n);
    const after = goodOf(key).stock_quantity;
    world.rows.unshift(
      mv("disposed", key, id + 1000, -n, after, { ref: id, date: req.disposal_date }),
    );
    return { record_id: id, created: true, idempotent_replay: false, stock_warnings: [] };
  },
  save_stock_count: ({
    request: r,
  }: {
    request: { product_code: string; count_value: number; business_date: string };
  }) => {
    // 裏側は、この PC の今日でない数を断る（35 の「計数の保存」）
    // eslint-disable-next-line @typescript-eslint/only-throw-error -- 裏側は CmdError をそのまま投げる
    if (r.business_date !== day()) throw { ...err("validation"), message: LATE };
    const id = ++made;
    const p = goodOf(r.product_code);
    const by = p.stock_range_low === null ? r.count_value - p.stock_quantity : null;
    world.rows.unshift(
      ct("adjusted", r.product_code, id, r.count_value, { date: r.business_date, by }),
    );
    p.stock_quantity = r.count_value;
    return { id, stock: r.count_value };
  },
  update_product: () => ({ warnings: [] }),
  set_discontinued: () => ({ warnings: [] }),
  get_receiving_record: ({ recordId }: { recordId: number }) => ({
    ...{ id: recordId, receiving_date: "2026-03-02", wholesaler_name: "東問屋", supplier_id: null },
    ...{ supplier_name: null, note: null, status: "active", canceled_at: null, created_at: "" },
    ...{ total_cost: 620, movements: [] },
    items: [
      {
        ...{ id: 1, product_code: "K-1", product_name: "糸1", stock_unit: "ball", quantity: 2 },
        ...{ cost_price_centi: 31000, stock_before: 7, stock_after: 9 },
      },
    ],
  }),
};
interface Req {
  product_code: string;
  quantity: number;
  cost_price_centi: number;
}

const took = () => {
  const v = sent.slice(checked);
  checked = sent.length;
  return v;
};
const names = () => took().map(([c]) => c);
const settle = async () => {
  for (let k = 0; k < 40; k++) await Promise.resolve();
};
/** 止めてある返事を、頼まれた順に n 個だけ返す */
const free = async (n = waiting.length) => {
  for (const f of waiting.splice(0, n)) f();
  await settle();
};
const $ = (id: string) => document.getElementById(id) as HTMLInputElement;
const text = (e?: Element | null) => e?.textContent?.replace(/\s+/g, " ").trim() ?? "";
const live = (e: Element) => !e.closest("[hidden], [inert], dialog:not([open]), :disabled");
/** 前の押しから after ミリ秒後に押す。時計だけを進め、待ちの 0.5 秒は later が進める */
const click = async (e?: Element | null, after = 1000) => {
  if (!e) throw new Error("押す所が無い");
  vi.setSystemTime(Date.now() + after);
  if (live(e)) e.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 }));
  await settle();
};
const later = async (ms: number) => {
  vi.advanceTimersByTime(ms);
  await settle();
};
const buttons = (id: string) => [...$(id).querySelectorAll("button")].map(text);
const press = async (id: string, t: string, after?: number) => {
  const b = [...$(id).querySelectorAll("button")].find((x) => text(x) === t);
  if (!b) throw new Error(`「${t}」が無い: ${text($(id))}`);
  await click(b, after);
};
const CANCEL = "この記録を取り消す";
const small = () => document.getElementById("adlg") as HTMLDialogElement;
/** 小さいダイアログ（UI-WRITE-D12）の「取り消す」を押す */
const yes = async (after?: number) => {
  expect(small().open).toBe(true);
  await click($("ago"), after);
};
/** 履歴の右の面から取り消す。ダイアログの「取り消す」まで */
const drop = async (after?: number) => {
  await press("wpane", CANCEL, after);
  await yes();
};
const AGAIN = "入れ直す";
const nav = async (t: string) => {
  await click([...document.querySelectorAll("nav button")].find((b) => text(b) === t));
};
const type = async (e: HTMLInputElement | null, v: string) => {
  if (!e) throw new Error("打つ欄が無い");
  e.value = v;
  e.dispatchEvent(new Event("input", { bubbles: true }));
  await settle();
};
const enter = (e?: Element | null) =>
  e?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
const find = (v: string) => type($("wq"), v);
const set = async (id: string, v: string) => {
  $(id).value = v;
  $(id).dispatchEvent(new Event("change", { bubbles: true }));
  await settle();
};
const trs = () => [...$("wlist").querySelectorAll("tr")];
const list = () => trs().map((r) => [...r.children].map(text));
const pick = (k: number, after?: number) => click(trs()[k].querySelector(".pick"), after);
const pane = () => text($("wpane"));
const redoBox = () => $("wpane").querySelector<HTMLInputElement>("input");
const will = () => text($("wwill"));
const lostBar = () => (live($("lost")) ? text($("lost")) : "");
const goodsRow = async (k: number) => {
  await click($("list").querySelectorAll("tr")[k].querySelector(".pick"));
};
const query = (o: Partial<StockHistoryQuery> = {}) => [
  "list_stock_history",
  {
    query: {
      ...{ product_codes: null, date_from: "2026-11-29", date_to: null, group: null },
      ...{ page: 1, per_page: 200, ...o },
    },
  },
];
const RECENT = (key: string) => query({ product_codes: [key], date_from: null, per_page: 2 });

const heard: Parameters<typeof document.addEventListener>[] = [];
const hear = document.addEventListener.bind(document);
beforeEach(() => {
  vi.resetModules();
  document.addEventListener = (...a: (typeof heard)[number]) => {
    heard.push(a);
    hear(...a);
  };
  window.matchMedia = () => ({ matches: false }) as MediaQueryList;
  Element.prototype.animate = () => ({}) as Animation;
  world = {
    goods: [
      good("K-1", "糸1", { jan_code: "4900000000017" }),
      good("K-2", "ゴム2", { stock_unit: "m", stock_quantity: 1250 }),
      good("K-3", "糸3", { stock_quantity: 4 }),
    ],
    ...{ rows: [], lost: {}, stock: [] },
  };
  [sent, checked, next, hold, waiting] = [[], 0, [], [], []];
  reload = vi.fn();
  vi.spyOn(window.location, "reload").mockImplementation(reload);
  document.body.innerHTML = '<div id="root"></div>';
  mockIPC((cmd, a) => {
    if (cmd === "search_products")
      return { items: structuredClone(world.goods), total_count: 1, page: 1, per_page: 200 };
    if (cmd === "list_suppliers_with_usage" || cmd === "list_wholesalers") return [];
    if (!(cmd in back)) throw new Error(`作り物の裏側に無い: ${cmd}`);
    sent.push([cmd, a]);
    const k = next.findIndex(([c]) => c === cmd);
    const how = k < 0 ? undefined : next.splice(k, 1)[0][1];
    const run = () => structuredClone(back[cmd](a as never));
    const go = () => {
      if (how === "broken") return fail("internal");
      if (how === "denied") return fail("validation");
      const v = how === "gone" ? null : run();
      if (how && how !== "ok") throw new Error("返事なし");
      return v;
    };
    const done = Promise.resolve().then(go); // 中身は、頼まれた時の物
    if (!hold.includes(cmd)) return done;
    done.catch(() => undefined);
    return new Promise((yes, no) => {
      waiting.push(() => {
        done.then(yes, no);
      });
    });
  });
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  for (const a of heard.splice(0)) document.removeEventListener(...a);
  expect([next, waiting.length]).toEqual([[], 0]);
});
/** 開いて、商品の画面から */
async function open() {
  await import("../../main");
  await vi.waitFor(
    () => {
      if (!document.querySelector("#list tr")) throw new Error(text(document.body));
    },
    { timeout: 20_000 },
  );
  vi.useFakeTimers({
    now: new Date(2026, 11, 28, 14, 5),
    toFake: ["Date", "setTimeout", "clearTimeout"],
  });
  await settle();
  took();
}
/** 開いて、目次から履歴へ */
async function openHist() {
  await open();
  await nav("在庫の履歴");
}

/** m の商品と、去年の日、業務日と違う日に書いた行、番号が同じ動きと数 */
const SIX = [
  ct("adjusted", "K-2", 7, 1250),
  mv("disposed", "K-1", 7, -1, 12, { ref: 5 }),
  mv("received", "K-2", 8, 550, 1800, {
    date: "2026-12-20",
    saved: "2026-12-22T09:00:00",
    ref: 71,
  }),
  mv("transferred", "K-1", 9, -1, 4, { date: "2026-12-05" }),
  ct("stocktaken", "K-1", 9, 5, { date: "2026-12-01" }),
  mv("registered", "K-1", 1, 3, 3, { date: "2025-12-21" }),
];
it("REQ-303 / UI-HIST-D1・D4: 6 つの種類の行を、書いてある値のまま出す", async () => {
  world.rows = SIX;
  for (const p of world.goods) Object.assign(p, { maker_code: "見本" });
  await openHist();
  await find("見本"); // 字が在れば、すべての期間を選べる
  await set("wspan", "all");
  expect(list()).toEqual([
    ["12月28日", "9時55分", "ゴム2", "数を直した", "—", "12.5"],
    ["", "13時05分", "糸1", "廃棄・破損", "−1", "12"],
    ["12月20日", "", "ゴム2", "仕入れた", "＋5.5", "18"],
    ["12月5日", "13時05分", "糸1", "ばらした", "−1", "4"],
    ["12月1日", "9時55分", "糸1", "棚卸しで数えた", "—", "5"],
    ["2025年12月21日", "13時05分", "糸1", "登録したときの数", "＋3", "3"],
  ]);
  expect(will()).toBe("6件");
  const seen: string[] = [];
  for (const k of [0, 1, 2, 3, 4, 5]) {
    await pick(k);
    expect(trs().map((r) => r.classList.contains("cur"))).toEqual(trs().map((_, n) => n === k));
    seen.push(pane());
  }
  const [JAN, CODE] = ["JAN4900000000017品番見本", "品番見本"];
  const fix = "在庫数が違うときは、商品の「在庫数を直す」で入力してください。";
  expect(seen).toEqual([
    `ゴム212月28日 9時55分 数を直したその後の在庫12.5m今の在庫12.5m${CODE}この商品を見る${CANCEL}`,
    `糸112月28日 13時05分 廃棄・破損その後の在庫12玉今の在庫9玉増減−1玉${JAN}この商品を見る${CANCEL}`,
    `ゴム212月20日 仕入れた12月22日に入力しましたその後の在庫18m今の在庫12.5m増減＋5.5m${CODE}この仕入れを見るこの商品を見る`,
    `糸112月5日 13時05分 ばらしたその後の在庫4玉今の在庫9玉増減−1玉${JAN}この商品を見る`,
    `糸112月1日 9時55分 棚卸しで数えたその後の在庫5玉今の在庫9玉${JAN}確定した棚卸しの数のため、取り消せません。${fix}この商品を見る`,
    `糸12025年12月21日 13時05分 登録したときの数その後の在庫3玉今の在庫9玉増減＋3玉${JAN}登録したときの数は、取り消せません。${fix}この商品を見る`,
  ]);
  // 番号が同じ、数を直した記録に替わらない
  await pick(1);
  await set("wspan", "30");
  expect(pane()).toBe(seen[1]);
  took();
  for (const [t, group, n] of [
    ["仕入れた", "received", 1],
    ["廃棄・破損", "disposed", 1],
    ["ばらした", "transferred", 1],
    ["数を直した", "adjusted", 1],
    ["棚卸しで数えた", "stocktaken", 1],
    ["etc", "registered", 1],
  ] as const) {
    await set("wkind", t);
    await set("wspan", t === "etc" ? "all" : "30");
    expect([
      t,
      trs().length,
      (took().at(-1)?.[1] as { query: StockHistoryQuery }).query.group,
    ]).toEqual([t, n, group]);
  }
});

it("REQ-303 / UI-HIST-D1・D2: 打った字に合う商品のキーを送る", async () => {
  world.goods = [
    good("SH-4A", "合太 毛糸 赤"),
    good("SH-4B", "合太 毛糸 青", {
      ...{ maker_code: "MK-77", jan_code: "4900000000017", instore_code: "2400000000014" },
    }),
    good("SH-4C", "赤いボタン"),
    good("SH-4D", "番号の写し", { maker_code: "4900000000017" }),
    good("SH-4E", "アンゴラ ＡＢ"),
    good("SH-4F", "廃番の綿", { is_discontinued: true }),
    good("SH-4G", "同じ名の糸", { jan_code: "49012347" }),
    good("SH-4H", "同じ名の糸", { selling_price: 510 }),
  ];
  await openHist();
  expect(took()).toEqual([RECENT("SH-4E"), query()].slice(1));
  expect($("wspan").querySelector<HTMLOptionElement>("[value=all]")?.disabled).toBe(true);
  // 裏側の LIKE の試験（消した物）の語の表と、字のそろえ方・番号・廃番
  for (const [v, keys] of [
    ["赤 毛糸", ["SH-4A"]],
    ["　赤　毛糸 ", ["SH-4A"]],
    ["毛糸 MK-77", ["SH-4B"]],
    ["青 49000", ["SH-4B"]],
    ["24000000 青", ["SH-4B"]],
    ["あんごら ab", ["SH-4E"]],
    ["ＭＫ-７７", ["SH-4B"]],
    ["4900000000017", ["SH-4B"]], // 番号の全部が合えば、一部が合う SH-4D は混ぜない
    ["２４０００００００００１４", ["SH-4B"]],
    ["490000000001", ["SH-4B", "SH-4D"]],
    ["廃番", ["SH-4F"]],
    ["同じ名", ["SH-4G", "SH-4H"]],
  ] as const) {
    await find(v);
    const asked = took().map(([c, a]) => {
      const { query: q } = a as { query: StockHistoryQuery };
      return [
        c,
        { query: { ...q, product_codes: q.product_codes && [...q.product_codes].sort() } },
      ];
    });
    expect([v, asked]).toEqual([v, [query({ product_codes: [...keys] })]]);
  }
  // 丸付きの数字と、数字で終わらない字は、番号とみなさない。空白とハイフンは外す（UI-READ-D7 の 1）
  for (const v of ["④9012347", "49012347-"]) {
    await find(v);
    expect([took(), list()]).toEqual([[], [[`「${v}」に合う商品はありません。`]]]);
  }
  await find("４９０１－２３ ４７");
  expect(took()).toEqual([query({ product_codes: ["SH-4G"] })]);
  // 合う商品が無ければ、裏側へ聞かない。中のキーには当たらない
  for (const v of ["SH-4B", "赤 青"]) {
    await find(v);
    expect([took(), list(), will(), pane()]).toEqual([
      [],
      [[`「${v}」に合う商品はありません。`]],
      "0件",
      "記録がありません",
    ]);
  }
  await find("赤");
  took();
  for (const [v, date_from] of [
    ["7", "2026-12-22"],
    ["1", "2026-12-28"],
    ["all", null],
  ] as const) {
    await set("wspan", v);
    expect([v, took()]).toEqual([v, [query({ product_codes: ["SH-4A", "SH-4C"], date_from })]]);
  }
  // 字を消したら、すべての期間は 30日に戻る
  await find("");
  expect([took(), $("wspan").value]).toEqual([[query()], "30"]);
  // 商品の画面からは、押した商品のキー 1 つと、すべての期間
  await nav("商品");
  const k = [...$("list").querySelectorAll("tr")].findIndex((r) => text(r).includes("510円"));
  await goodsRow(k);
  took();
  await press("gpane", "在庫の履歴を見る");
  expect([$("wq").value, $("wspan").value]).toEqual(["同じ名の糸", "all"]);
  expect(took()).toEqual([query({ product_codes: ["SH-4H"], date_from: null })]);
  await find("同じ名の糸 "); // 打ち直したら、上の表に戻る
  expect(took()).toEqual([query({ product_codes: ["SH-4G", "SH-4H"], date_from: null })]);
});

it("REQ-303 / UI-HIST-D2: 番号を続けて読むと、前の字につながらず、置き換わる", async () => {
  Object.assign(goodOf("K-3"), { jan_code: "4900000000024" });
  world.rows = [mv("disposed", "K-1", 1, -1, 9), mv("disposed", "K-3", 2, -1, 4)];
  await open();
  await goodsRow(1);
  await press("gpane", "在庫の履歴を見る");
  const q = $("wq");
  const chosen = () => [document.activeElement === q, q.selectionStart, q.selectionEnd];
  /** 番号を読む。選んである字だけが、置き換わる */
  const scan = async (no: string) => {
    q.setRangeText(no, q.selectionStart ?? 0, q.selectionEnd ?? 0, "end");
    await type(q, q.value);
    enter(q);
    await settle();
  };
  // 商品の画面から来た時の名も、次に読む番号で置き換わる
  expect([q.value, chosen()]).toEqual(["糸1", [true, 0, 2]]);
  for (const [no, name] of [
    ["4900000000024", "糸3"],
    ["4900000000017", "糸1"],
  ]) {
    await scan(no);
    expect([q.value, chosen()]).toEqual([no, [true, 0, 13]]);
    expect(list().map((r) => r[2])).toEqual([name]);
  }
  // 変換を決める Enter では、選ばない
  await type(q, "糸");
  q.setSelectionRange(1, 1);
  q.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, isComposing: true }));
  expect(chosen()).toEqual([true, 1, 1]);
});
it("REQ-303 / UI-HIST-D3: 遅れて来た返事は、今の条件の物だけを出し、その間は取り消せない", async () => {
  world.rows = [
    mv("disposed", "K-1", 11, -1, 9, { ref: 1 }),
    mv("disposed", "K-3", 12, -1, 4, { ref: 2 }),
    mv("disposed", "K-2", 13, -100, 1250, { ref: 3 }),
    mv("disposed", "K-1", 14, -2, 10, { ref: 4 }),
  ];
  for (const [n, key] of ["K-1", "K-3", "K-2", "K-1"].entries())
    world.lost[n + 1] = { key, date: TODAY, cost: 31050, n: 1 };
  await openHist();
  took();
  const titles = () => trs().map((r) => text(r.querySelector(".pick")) || text(r));
  expect([titles(), will()]).toEqual([["糸1", "糸3", "ゴム2", "糸1"], "4件"]);
  hold = ["list_stock_history"];
  await find("ゴム");
  // 新しい返事までは、件数を言わず、取り消しを受けない。行は選べる
  expect([titles().length, will(), names()]).toEqual([4, "", ["list_stock_history"]]);
  await press("wpane", CANCEL);
  await pick(3);
  expect(pane()).toContain("増減−2玉");
  await press("wpane", CANCEL);
  expect([names(), small().open]).toEqual([[], false]);
  // 読んでいる間に条件が替わっても、同時には読まない
  await find("糸1");
  await find("糸");
  expect(names()).toEqual([]);
  await later(499);
  expect(titles()).toHaveLength(4);
  await later(1);
  expect([titles(), pane(), will()]).toEqual([["読み込み中です"], "", ""]);
  await free(); // ゴムの返事は出さない
  expect([titles(), took()]).toEqual([
    ["読み込み中です"],
    [query({ product_codes: ["K-1", "K-3"] })],
  ]);
  await free();
  // 選んだ行は、上から何番目かでなく、その記録のまま
  expect([titles(), will()]).toEqual([["糸1", "糸3", "糸1"], "3件"]);
  expect(pane()).toContain("増減−2玉");
  // 返事で記録が替わったら、0.5 秒は押しを受けない
  await find("糸3");
  await free();
  expect(pane()).toContain("糸3");
  took();
  await press("wpane", CANCEL, 499);
  expect(names()).toEqual([]);
  await drop(1);
  expect(names()).toEqual([
    ...["preview_record_cancel", "get_disposal_record", "cancel_inventory_record"],
    ...["get_product", "list_stock_history"],
  ]);
  expect(world.lost[2].gone).toBe(true);
  await free();
  // 離れて、同じ条件で戻る。前の返事は、離れた画面にも、戻った画面にも出さない
  hold = [];
  await nav("在庫の履歴");
  const was = ["糸1", "ゴム2", "糸1"];
  expect(titles()).toEqual(was);
  const ask = async (v: string, rows: StockHistoryRow[]) => {
    hold = ["list_stock_history"];
    world.rows = rows;
    await set("wspan", v);
    hold = [];
  };
  await ask("7", world.rows.slice(1, 2));
  await nav("商品");
  hold = ["list_stock_history"];
  took();
  await nav("在庫の履歴");
  expect(names()).toEqual([]);
  world.rows = [mv("disposed", "K-3", 15, -1, 4)];
  await free();
  expect([titles(), names()]).toEqual([[], ["list_stock_history"]]);
  await free();
  expect(titles()).toEqual(["糸3"]);
  await ask("7", []);
  await nav("商品");
  await free();
  expect(titles()).toEqual([]);
});

it("REQ-303 / UI-HIST-D3: 読む間・読めない・0 件を、別に見せる", async () => {
  world.rows = [
    mv("disposed", "K-1", 11, -1, 9),
    mv("received", "K-3", 12, 4, 4, { date: "2026-10-01" }),
  ];
  await openHist();
  took();
  next = [["list_stock_history", "broken"]];
  await find("ゴム");
  expect([list(), pane(), will()]).toEqual([
    [["履歴を読み込めませんでした。裏側の文（E-1）もう一度試す"]],
    "",
    "",
  ]);
  next = [["list_stock_history", "gone"]];
  await find("糸");
  expect(list()).toEqual([["履歴を読み込めませんでした。もう一度試す"]]);
  took();
  await press("wlist", "もう一度試す");
  expect(took()).toEqual([query({ product_codes: ["K-1", "K-3"] })]);
  expect([trs().length, will()]).toEqual([1, "1件"]);
  // 0 件は、期間を言う。行が増えない条件は勧めない
  await find("糸3");
  expect([list(), pane(), will()]).toEqual([
    [["この30日の記録はありません。すべての期間で見る"]],
    "記録がありません",
    "0件",
  ]);
  took();
  await press("wlist", "すべての期間で見る");
  expect(took()).toEqual([query({ product_codes: ["K-3"], date_from: null })]);
  expect([$("wspan").value, trs().length]).toEqual(["all", 1]);
  await set("wkind", "廃棄・破損");
  expect(list()).toEqual([["記録はありません。"]]);
  await find("");
  world.rows = [];
  for (const [v, says] of [
    ["30", "この30日の記録はありません。"],
    ["7", "この7日の記録はありません。"],
    ["1", "今日の記録はありません。"],
  ]) {
    await set("wspan", v);
    expect(list()).toEqual([[says]]);
  }
});

/** 同じ窓で、もう一度開く */
async function reopen() {
  vi.useRealTimers();
  vi.resetModules();
  document.body.innerHTML = '<div id="root"></div>';
  await Promise.resolve();
}

/** 廃棄 1 件の行を選んだ所まで */
async function disposed(d: Partial<Disposal>, stock: (typeof world)["stock"], p: object = {}) {
  const lost = { key: "K-1", date: TODAY, cost: 31050, n: 1, ...d };
  world.lost = { 5: lost };
  Object.assign(goodOf(lost.key), p);
  world.rows = [
    mv("disposed", lost.key, 70, -lost.n, 9, { ref: 5, date: lost.date }),
    mv("disposed", "K-3", 71, -1, 4, { ref: 6 }),
  ];
  world.lost[6] = { key: "K-3", date: TODAY, cost: 1, n: 1 };
  world.stock = stock;
  await openHist();
  took();
}
const LOSS = ["cancel_inventory_record", { recordType: "disposal_record", recordId: 5 }];
/** 取り消す前に、今と後の在庫を読む */
const SEE = ["preview_record_cancel", LOSS[1]];
const DETAIL = ["get_disposal_record", { recordId: 5 }];
const PRODUCT = (productCode: string) => ["get_product", { productCode }];
const redo = (key: string, quantity: number, o: Partial<Disposal> = {}) => {
  const { date = TODAY, cost = 31050 } = o;
  const items = [{ product_code: key, quantity, cost_price_centi: cost }];
  return ["create_disposal", { req: { idempotency_key: "", disposal_date: date, items } }];
};
/** 再送の鍵を抜いた要求と、鍵 */
const keyless = (v: [string, unknown][]) => {
  const keys: string[] = [];
  const all = v.map((x) => {
    const [c, a] = structuredClone(x); // 1 件ずつ写す。送り直しは、同じ物を送っている
    const { req } = a as { req?: { idempotency_key: string } };
    if (req) {
      keys.push(req.idempotency_key);
      req.idempotency_key = "";
    }
    return [c, a];
  });
  return { all, keys };
};
const RANGE = "棚の数を「在庫数を直す」で入力してください。";
const BOX = "廃棄・破損数−＋入れ直す";

it("REQ-208 / UI-HIST-D6: 廃棄を取り消すと、その 1 件だけが無くなり、入れ直せる", async () => {
  await disposed({ n: 5, date: "2026-12-21" }, [7, 4]); // 待つ間に 7玉売れていても、読んだ値
  await drop();
  await press("wpane", AGAIN, 100); // 続けて押した 2 回目
  expect(took()).toEqual([SEE, DETAIL, LOSS, PRODUCT("K-1"), query()]);
  expect([pane(), redoBox()?.value]).toEqual([
    `廃棄・破損の5玉を取り消しました糸1JAN4900000000017店の在庫7玉${BOX}`,
    "5",
  ]);
  expect(document.activeElement).toBe($("wpane").querySelector("h2"));
  // 次の記録は選ばない
  expect([trs().length, $("wlist").querySelector(".cur"), text(trs()[0])]).toEqual([
    1,
    null,
    "12月28日13時05分糸3廃棄・破損−14",
  ]);
  // 5玉を 3玉に直す。読めない字は、訳を出して送らない
  for (const [v, why] of [
    ["1.5", "0から9の数字だけで打つ"],
    ["4900000000017", "数が大きすぎる"],
    ["", "数を入力してください"],
    ["0", "数を入力してください"],
  ]) {
    await type(redoBox(), v);
    await press("wpane", AGAIN);
    expect([v, text($("wpane").querySelector("[role=alert]")), took()]).toEqual([v, why, []]);
    // 欄に居たままでも、中の字を残して全部選ぶ（UI-WRITE-D7）
    const b = redoBox();
    expect([document.activeElement === b, b?.value]).toEqual([true, v]);
    expect([v, b?.selectionStart, b?.selectionEnd]).toEqual([v, 0, v.length]);
  }
  await type(redoBox(), "3");
  enter(redoBox());
  expect([text(document.activeElement), names()]).toEqual([AGAIN, []]);
  await press("wpane", AGAIN);
  expect(keyless(took()).all).toEqual([
    redo("K-1", 3, { date: "2026-12-21" }),
    PRODUCT("K-1"),
    query(),
  ]);
  expect(pane()).toBe("廃棄・破損の3玉を入れ直しました糸1JAN4900000000017店の在庫4玉");
  expect(list()[0]).toEqual(["12月21日", "13時05分", "糸1", "廃棄・破損", "−3", "4"]);
  // 書けて 0.5 秒過ぎた後に、同じ所を押しても、2 つ入らない
  await click($("wpane").querySelector("[data-act]") ?? $("wpane"), 600);
  expect([buttons("wpane"), names()]).toEqual([[], []]);
});
it.each<[string, Partial<Disposal>, (typeof world)["stock"], object, string, string, string]>([
  // 名、廃棄、取り消した後と入れ直した後の在庫、今の商品、取り消した後の字、送る数、入れ直した後の字
  [
    "m の商品",
    { key: "K-2", n: 150 },
    [1400, 1250],
    {},
    `1.5mを取り消しましたゴム2店の在庫14m${BOX}`,
    "1.5",
    "1.5mを入れ直しましたゴム2店の在庫12.5m",
  ],
  [
    "後で数えてあって、在庫が同じ",
    { date: "2026-12-20" },
    [9, 9],
    {},
    `1玉を取り消しました糸1JAN4900000000017店の在庫9玉この後に数えた記録があるため、在庫は変わりません。${BOX}`,
    "1",
    "1玉を入れ直しました糸1JAN4900000000017店の在庫9玉",
  ],
  [
    "後で 0 と数えた。先月の、今と原価の違う廃棄",
    { date: "2026-11-30", cost: 20000, n: 2 },
    [0, 0],
    { stock_quantity: 0 },
    `2玉を取り消しました糸1JAN4900000000017店の在庫0玉この後に数えた記録があるため、在庫は変わりません。${BOX}`,
    "2",
    "2玉を入れ直しました糸1JAN4900000000017店の在庫0玉",
  ],
  [
    "範囲になる在庫",
    { n: 5 },
    [7, [4, 7]],
    { stock_range_low: 2, stock_range_high: 7 },
    `5玉を取り消しました糸1JAN4900000000017店の在庫7玉${BOX}`,
    "5",
    `5玉を入れ直しました糸1JAN4900000000017店の在庫4〜7玉${RANGE}`,
  ],
])("REQ-208 / UI-HIST-D6: 取り消して、そのまま入れ直す。%s", async (_, d, stock, p, a, n, b) => {
  await disposed(d, stock, p);
  if (d.date === "2026-11-30") expect(list()[0][0]).toBe("11月30日");
  await pick(trs().findIndex((r) => !text(r).includes("糸3")));
  await drop();
  expect(names()).toHaveLength(5);
  expect([pane(), redoBox()?.value]).toEqual([`廃棄・破損の${a}`, n]);
  await press("wpane", AGAIN);
  const { key = "K-1", n: whole = 1 } = d;
  expect(keyless(took()).all[0]).toEqual(redo(key, whole, d));
  expect(pane()).toBe(`廃棄・破損の${b}`);
});
it("REQ-208 / UI-HIST-D6: 入れ直す中身を読めなければ取り消さない。入れ直しの返事を失ったら、同じ鍵で送り直す", async () => {
  await disposed({}, [10, 9]);
  next = [["get_disposal_record", "broken"]];
  await drop();
  expect(took()).toEqual([SEE, DETAIL]);
  expect(lostBar()).toContain("糸1を保存できませんでした。");
  expect(pane()).toContain(CANCEL);
  await click($("lostdo"));
  expect(names()).toHaveLength(4);
  next = [
    ["create_disposal", "gone"],
    ["create_disposal", "gone"],
  ];
  await press("wpane", AGAIN);
  await click($("lostdo"));
  expect(lostBar()).toContain("糸1を保存できたか分かりません。");
  expect(redoBox()?.value).toBe("1");
  await click($("lostdo"));
  const { all, keys } = keyless(took());
  const once = redo("K-1", 1);
  expect(all).toEqual([once, once, once, PRODUCT("K-1"), query()]);
  expect([new Set(keys).size, keys[0].length]).toEqual([1, 36]);
  expect(pane()).toBe("廃棄・破損の1玉を入れ直しました糸1JAN4900000000017店の在庫9玉");
});
it("REQ-208 / UI-HIST-D6・UI-WRITE-D1: 元の記録を読む間と、入れ直しを書く間に続けて押しても、送るのは 1 回ずつ", async () => {
  await disposed({}, [10, 9]);
  hold = ["get_disposal_record", "create_disposal"];
  const twice = async (t: string) => {
    await press("wpane", t);
    await press("wpane", t);
    await free();
    return names();
  };
  const read = ["get_product", "list_stock_history"];
  await press("wpane", CANCEL);
  expect(names()).toEqual(["preview_record_cancel"]);
  await click($("ago"));
  expect(await twice(CANCEL)).toEqual(["get_disposal_record", "cancel_inventory_record", ...read]);
  expect(await twice(AGAIN)).toEqual(["create_disposal", ...read]);
  expect(pane()).toBe("廃棄・破損の1玉を入れ直しました糸1JAN4900000000017店の在庫9玉");
});
const tries = (v: string[]) => v.filter((c) => c.startsWith("cancel_")).length;
it.each<[How, How]>([
  ["denied", "gone"],
  ["denied", "broken"],
  ["broken", "gone"],
  ["broken", "broken"],
])(
  "REQ-208 / UI-HIST-D6・UI-WRITE-D11 の 5: 取り消しの返事が %s で、後の確かめも %s なら、取り消しを自動では送り直さず、初めの返事を出す",
  async (how, then) => {
    for (const times of [1, 2]) {
      await disposed({}, [10]);
      next = [
        ["get_disposal_record", "ok"],
        ["cancel_inventory_record", how],
        ...Array<(typeof next)[0]>(times).fill(["get_disposal_record", then]),
      ];
      await drop();
      const all = names();
      if (times > 1) {
        expect(lostBar()).toContain("糸1を保存できたか分かりません。");
        await click($("lostdo")); // 続きを読むだけ
        all.push(...names());
      }
      expect([tries(all), world.lost[5].gone]).toEqual([1, undefined]);
      expect([
        pane().startsWith("糸1断る訳"),
        lostBar().includes("保存できませんでした。"),
      ]).toEqual([how === "denied", how === "broken"]);
      // 押し直せば、送り直す。帯の「もう一度保存」も同じ
      if (how === "denied") await drop();
      else await click($("lostdo"));
      expect([tries(names()), world.lost[5].gone, lostBar()]).toEqual([1, true, ""]);
      expect(pane()).toBe(`廃棄・破損の1玉を取り消しました糸1JAN4900000000017店の在庫10玉${BOX}`);
      goodOf("K-1").stock_quantity = 9;
      if (times < 2) await reopen();
    }
  },
);
it("REQ-208 / UI-HIST-D3・D6: 書けた後は、一覧を残したまま読み直す。読み終えるまで行の押しを受けず、入れ直す所は消えない", async () => {
  await disposed({}, [10, 9]);
  hold = ["list_stock_history"];
  for (const [act, says] of [
    [CANCEL, `廃棄・破損の1玉を取り消しました糸1JAN4900000000017店の在庫10玉${BOX}`],
    [AGAIN, "廃棄・破損の1玉を入れ直しました糸1JAN4900000000017店の在庫9玉"],
  ]) {
    const [was, rows] = [list(), trs()];
    await press("wpane", act);
    if (act === CANCEL) await yes();
    // 描いた行はそのまま。空にすると、送った所が上へ戻る
    expect([act, list(), trs().every((r, k) => r === rows[k])]).toEqual([act, was, true]);
    for (const k of rows.keys()) await pick(k, 120);
    expect([pane(), list()]).toEqual([says, was]);
    await free();
    expect([act, pane(), trs().length]).toEqual([act, says, act === CANCEL ? 1 : 2]);
  }
  // 条件を替えて待つ間の行は、同じ面が出ていても選べる
  await set("wspan", "7");
  await pick(1);
  expect(pane()).toContain("その後の在庫");
  await free();
});
it("REQ-208 / UI-HIST-D6: 入れ直しを断られたら、訳を題の下に出し、欄とボタンは残す。続けて押しても、次の鍵で送り直せる", async () => {
  await disposed({}, [10, 9]);
  await drop();
  took();
  next = [["create_disposal", "denied"]];
  await press("wpane", AGAIN);
  expect(pane()).toBe(`廃棄・破損の1玉を取り消しました断る訳糸1JAN4900000000017店の在庫10玉${BOX}`);
  await press("wpane", AGAIN, 499);
  expect(names()).toEqual(["create_disposal"]);
  await press("wpane", AGAIN, 1);
  expect(names()).toEqual(["create_disposal", "get_product", "list_stock_history"]);
  expect(pane()).toBe("廃棄・破損の1玉を入れ直しました糸1JAN4900000000017店の在庫9玉");
});

/** 同じ名「糸」の 2 商品。K-1 は 8玉、K-3 は 4玉 */
const twins = () => {
  Object.assign(goodOf("K-1"), { name: "糸", stock_quantity: 8 });
  Object.assign(goodOf("K-3"), { name: "糸", jan_code: null, instore_code: "2400000000024" });
};
it("REQ-208 / UI-HIST-D4・D6: 取り消した後に、同じ名の別の商品を探し直しても、入れ直す商品の番号が見えている", async () => {
  twins();
  const [A, B] = ["JAN4900000000017", "店内コード2400000000024"];
  await disposed({}, [9, 7]);
  await find("4900000000017");
  await drop();
  const undone = `廃棄・破損の1玉を取り消しました糸${A}店の在庫9玉${BOX}`;
  expect(pane()).toBe(undone);
  await find("2400000000024");
  expect([list().map((r) => r[2]), pane()]).toEqual([["糸"], undone]);
  await type(redoBox(), "2");
  took();
  await press("wpane", AGAIN);
  expect(keyless(took()).all[0]).toEqual(redo("K-1", 2));
  expect(pane()).toBe(`廃棄・破損の2玉を入れ直しました糸${A}店の在庫7玉`);
  // 店内コードだけの商品も同じ
  await pick(0);
  await drop();
  expect(pane()).toBe(`廃棄・破損の1玉を取り消しました糸${B}店の在庫5玉${BOX}`);
});
it("REQ-208 / UI-HIST-D6: 数は取り消せて、ほかの種類には、取り消すボタンが無い", async () => {
  // 商品の画面で、2 つの商品を 5 と打つ
  await open();
  for (const k of [1, 2]) {
    await goodsRow(k);
    await press("gpane", "在庫数を直す");
    await type($("gpane").querySelector("[data-job]"), "5");
    await click($("ggo"));
  }
  const marks = () =>
    [...$("list").querySelectorAll("tr")].map((r) => !!r.querySelector(".stock .ex"));
  expect(marks()).toEqual([false, true, true]);
  const mine = world.rows.find((r) => r.product_code === "K-1")?.item.count?.id ?? 0;
  world.rows.push(
    ct("adjusted", "K-1", 40, 5), // 番号の違う 5
    ct("stocktaken", "K-1", 41, 5),
    mv("disposed", "K-1", 42, -1, 5),
    mv("received", "K-1", 43, 2, 6, { date: "2026-12-02", ref: 71 }),
    mv("received", "K-1", 44, 2, 4),
    mv("registered", "K-1", 45, 2, 2),
  );
  await nav("在庫の履歴");
  await find("糸1");
  const at = (id: number) =>
    world.rows
      .filter((r) => r.product_code === "K-1")
      .findIndex((r) => (r.item.count ?? r.item.movement)?.id === id);
  const have: Record<number, string[]> = {};
  for (const id of [mine, 40, 41, 42, 43, 44, 45]) {
    await pick(at(id));
    have[id] = buttons("wpane");
  }
  const LOOK = "この商品を見る";
  expect(have).toEqual({
    ...{
      [mine]: [LOOK, CANCEL],
      40: [LOOK, CANCEL],
      41: [LOOK],
      42: [LOOK],
      44: [LOOK],
      45: [LOOK],
    },
    43: ["この仕入れを見る", LOOK],
  });
  // 仕入れは、番号だけで 1 件を開く。一覧は読まない
  await pick(at(43));
  took();
  await press("wpane", "この仕入れを見る");
  expect(took()).toEqual([["get_receiving_record", { recordId: 71 }]]);
  expect(text($("trail"))).toBe("在庫の履歴東問屋 3月2日");
  expect($("rows").querySelectorAll("tr")).toHaveLength(1);
  await click($("trail").querySelector("button"));
  // 商品の画面で打った分だけを取り消す。在庫は 5 のまま
  await pick(at(mine));
  took();
  world.stock = [5];
  await drop();
  expect(names()).toEqual([
    ...["preview_stock_count_cancel", "cancel_stock_count", "get_product", "list_stock_history"],
  ]);
  expect(sent.find(([c]) => c === "cancel_stock_count")?.[1]).toEqual({ countId: mine });
  expect(pane()).toBe(
    "数を直した記録（5玉）を取り消しました糸1JAN4900000000017店の在庫5玉在庫は変わりません。",
  );
  await nav("商品");
  expect(marks()).toEqual([false, false, true]);
});

it("REQ-208 / UI-HIST-D6: 断られた・返事を失った取り消し", async () => {
  await disposed({}, [10]);
  // 断られた。まだ取り消していない
  next = [["cancel_inventory_record", "denied"]];
  await drop();
  expect(took()).toEqual([SEE, DETAIL, LOSS, DETAIL, PRODUCT("K-1"), query()]);
  expect(pane()).toMatch(/^糸1断る訳12月28日.*この記録を取り消す$/);
  expect(document.activeElement).toBe($("wpane").querySelector("h2"));
  await press("wpane", CANCEL, 499);
  expect(names()).toEqual([]);
  // もう取り消してあって断られた。書けたときと同じに進む
  world.lost[5].gone = false;
  next = [["cancel_inventory_record", "wrote"]];
  await drop(1);
  expect(took()).toEqual([SEE, DETAIL, LOSS, DETAIL, PRODUCT("K-1"), query()]);
  expect([pane(), lostBar()]).toEqual([
    `廃棄・破損の1玉を取り消しました糸1JAN4900000000017店の在庫10玉${BOX}`,
    "",
  ]);
  // ほかの行を押すと、入れ直す所は消える。断られた訳も、ほかの行には出ない
  await pick(0);
  expect(pane()).toMatch(/^糸312月28日/);
  world.stock = [5];
  const [, six] = [world.lost[5], world.lost[6]];
  back.cancel_inventory_record = ((was) => (a: never) => {
    was(a); // 書けたのに、2 度目の要求が断られた
    back.cancel_inventory_record = was;
    fail("validation");
  })(back.cancel_inventory_record);
  await drop();
  expect([six.gone, pane()]).toEqual([true, `廃棄・破損の1玉を取り消しました糸3店の在庫5玉${BOX}`]);
});
it("REQ-208 / UI-HIST-D6: 数の取り消しは、返事を失ったら同じ物を送り直す。断られたら、商品と一覧を読み直す", async () => {
  world.rows = [ct("adjusted", "K-1", 31, 9), ct("adjusted", "K-3", 32, 4)];
  world.stock = [3];
  await openHist();
  took();
  const CUT = ["cancel_stock_count", { countId: 31 }];
  const PEEK = ["preview_stock_count_cancel", { countId: 31 }];
  next = [["cancel_stock_count", "denied"]];
  hold = ["get_product"];
  await drop();
  await later(500);
  expect(text($("lost"))).toBe("読んでいます"); // 書く物ではないので、× も待たせない
  hold = [];
  await free();
  expect(took()).toEqual([PEEK, CUT, PRODUCT("K-1"), query()]);
  expect(pane()).toContain("断る訳");
  await pick(1);
  expect(pane()).not.toContain("断る訳");
  await pick(0);
  took();
  next = [["cancel_stock_count", "gone"]];
  await drop();
  expect(lostBar()).toContain("保存できたか分かりません。");
  await click($("lostdo"));
  expect(took()).toEqual([PEEK, CUT, CUT, PRODUCT("K-1"), query()]);
  expect(pane()).toBe("数を直した記録（9玉）を取り消しました糸1JAN4900000000017店の在庫3玉");
});
it("REQ-208 / UI-HIST-D3・D6: 書けた後の一覧が遅れても、読めなくても、取り消した後の面と打った数は残る", async () => {
  await disposed({}, [10, 8]);
  hold = ["list_stock_history"];
  await drop();
  await type(redoBox(), "2");
  const now = [pane(), redoBox()?.value];
  expect(now).toEqual([
    `廃棄・破損の1玉を取り消しました糸1JAN4900000000017店の在庫10玉${BOX}`,
    "2",
  ]);
  await later(500);
  expect([list(), pane(), redoBox()?.value, lostBar()]).toEqual([[["読み込み中です"]], ...now, ""]);
  await free();
  hold = [];
  next = [["list_stock_history", "broken"]];
  await set("wspan", "7");
  expect(list()[0][0]).toContain("履歴を読み込めませんでした。");
  expect([pane(), redoBox()?.value]).toEqual(now);
  took();
  await press("wpane", AGAIN);
  expect(keyless(took()).all[0]).toEqual(redo("K-1", 2));
  expect(pane()).toBe("廃棄・破損の2玉を入れ直しました糸1JAN4900000000017店の在庫8玉");
});
const UNREAD = "店の在庫今の在庫を読み込めませんでしたもう一度試す";
it.each<[string, How]>([
  ["失敗", "broken"],
  ["返事なし", "gone"],
])(
  "REQ-208 / UI-HIST-D6: 書けた後に商品だけを読めなくても、窓を読み直さず、失敗とも言わない（%s）",
  async (_, how) => {
    await disposed({}, [10]);
    next = [["get_product", how]];
    await drop();
    expect([pane(), lostBar()]).toEqual([
      `廃棄・破損の1玉を取り消しました糸1JAN4900000000017${UNREAD}${BOX}`,
      "",
    ]);
    expect(reload).not.toHaveBeenCalled();
    await type(redoBox(), "4");
    took();
    await press("wpane", "もう一度試す");
    expect(took()).toEqual([PRODUCT("K-1")]);
    expect([pane(), redoBox()?.value]).toEqual([
      `廃棄・破損の1玉を取り消しました糸1JAN4900000000017店の在庫10玉${BOX}`,
      "4",
    ]);
    await nav("商品");
    expect(reload).not.toHaveBeenCalled();
  },
);
it("REQ-208 / UI-HIST-D6: 商品を読めないまま、ほかの画面へ移るか、ほかの行を押すと、窓を読み直す", async () => {
  await disposed({}, [10, 5]);
  next = [["get_product", "broken"]];
  await drop();
  await pick(0);
  expect(reload).toHaveBeenCalledTimes(1);
  await nav("商品");
  expect(reload).toHaveBeenCalledTimes(2);
  // 読めていれば、どちらも読み直さない
  await nav("在庫の履歴");
  await drop();
  await pick(0).catch(() => undefined);
  await nav("商品");
  expect(reload).toHaveBeenCalledTimes(2);
});
it("REQ-208 / UI-HIST-D6: 商品を読めないまま入れ直したら、前の数を出さず、読めた今の在庫だけを出す", async () => {
  await disposed({}, [10, 7]);
  next = [["get_product", "broken"]];
  await drop();
  await type(redoBox(), "3");
  await press("wpane", AGAIN);
  // 前の数は、取り消す前の 9 でもない
  expect(pane()).toBe("廃棄・破損の3玉を入れ直しました糸1JAN4900000000017店の在庫7玉");
  await nav("商品");
  expect(reload).not.toHaveBeenCalled();
});
it("REQ-208 / UI-HIST-D6: 廃棄か入れ直しの返事を失って「保存しない」を押すと、窓を読み直す。別の鍵で 2 つ目を送れない", async () => {
  await disposed({}, [10, 9, 8]);
  await drop();
  next = [["create_disposal", "wrote"]];
  await press("wpane", AGAIN);
  took();
  await click($("lostgo"));
  await press("wpane", AGAIN);
  expect([reload.mock.calls.length, names()]).toEqual([1, []]);
});
it("REQ-204 / UI-WRITE-D11: 商品の画面の廃棄も同じ", async () => {
  await open();
  await goodsRow(1);
  await press("gpane", "廃棄・破損");
  await type(job(), "1");
  next = [["create_disposal", "wrote"]];
  await click($("ggo"));
  took();
  await click($("lostgo"));
  await click($("ggo"));
  expect([reload.mock.calls.length, names()]).toEqual([1, []]);
});
it("UI-WRITE-D1: 「この商品を見る」の 2 回目は、移った先の商品のボタンに届かない", async () => {
  await disposed({ n: 5 }, [14]);
  await press("wpane", "この商品を見る");
  expect(document.querySelector("main:not([hidden])")?.id).toBe("goods");
  const open = () => !!$("gpane").querySelector("[data-job]");
  await press("gpane", "在庫数を直す", 100);
  expect(open()).toBe(false);
  await press("gpane", "在庫数を直す", 500);
  expect(open()).toBe(true);
});
it("UI-WRITE-D7・UI-HIST-D6: 入れ直す数の欄は、入った時も、マウスで押した時も、中の数を全部選ぶ。もう 1 度押せば、字の間に入る", async () => {
  await disposed({ n: 5 }, [14]);
  await drop();
  const b = redoBox();
  if (!b) throw new Error("数の欄が無い");
  const range = () => [b.selectionStart, b.selectionEnd];
  // code から入った後に押した時と、ほかの所から押して入った時
  for (const code of [true, false]) {
    b.blur();
    if (code) {
      b.focus();
      expect(range()).toEqual([0, 1]);
    }
    await poke(b, click);
    expect(range()).toEqual([0, 1]);
    await poke(b, click);
    expect(range()).toEqual([1, 1]);
  }
});
it("UI-WRITE-D7・UI-HIST-D6: 入れ直す数は、0 から減らしても動かない。＋ で動かした数は選んであり、一覧の返事をはさんでも、続けて打てば置き換わる", async () => {
  await disposed({}, [10, 8]);
  hold = ["list_stock_history"];
  await drop();
  // browser は、押したボタンへ焦点を移す
  const step = async (n: number) => {
    const b = $("wpane").querySelector<HTMLElement>(`[data-step="${n}"]`);
    b?.focus();
    await click(b);
    return redoBox()?.value;
  };
  const none = () => pane().includes("数を入力してください");
  expect(await step(-1)).toBe("0");
  await press("wpane", AGAIN);
  // 数が動かなければ、断った訳も残る
  expect([await step(-1), none(), await step(1), none()]).toEqual(["0", true, "1", false]);
  expect(await step(1)).toBe("2");
  await free();
  const b = redoBox();
  b?.focus();
  b?.setRangeText("12", b.selectionStart ?? 0, b.selectionEnd ?? 0, "end");
  await type(b, b?.value ?? "");
  took();
  await press("wpane", AGAIN);
  expect(keyless(took()).all[0]).toEqual(redo("K-1", 12));
  hold = [];
  await free();
});
it("REQ-208 / UI-WRITE-D1: 取り消した押しの 2 回目は、入れ直す数の −＋ にも当たらない", async () => {
  await disposed({ n: 5 }, [14]);
  await drop();
  const minus = $("wpane").querySelector('[data-step="-1"]');
  await click(minus, 100);
  expect(redoBox()?.value).toBe("5");
  await click(minus, 400);
  expect(redoBox()?.value).toBe("4");
});

/** 最近の動きの行 */
const recent = () => {
  const e = $("gpane").querySelector(".mv")?.nextElementSibling;
  return e?.tagName === "P" ? text(e) : [...(e?.children ?? [])].map(text);
};
/** 最近の動きの k 行目の、押せる所。押せない行なら null */
const own = (k: number) =>
  $("gpane").querySelectorAll(".mv + dl > div")[k].querySelector<HTMLElement>("[data-un]");
/** k 行目を押し、ダイアログの「取り消す」を押す */
const undo = async (k: number) => {
  await click(own(k));
  await yes();
};
const said = () => text($("gwill"));
/** 商品の画面で、糸1 を捨てる */
async function lose(n = 1) {
  await goodsRow(1);
  await press("gpane", "廃棄・破損");
  await type(job(), String(n));
  await click($("ggo"));
}
it("REQ-208 / UI-HIST-D6: 履歴で取り消して道筋で戻ると、商品の画面に、前の結果の文が残らない", async () => {
  await open();
  await lose();
  expect(said()).toBe("糸1は、8玉になりました。");
  await press("gpane", "在庫の履歴を見る");
  await drop();
  await click($("trail").querySelector("button"));
  expect([text($("gpane").querySelector(".big")), said()]).toEqual(["9玉", "3商品"]);
});
it("REQ-303 / UI-HIST-D3: 履歴を離れたら、一覧も右の面も消える。入り直した直後に、取り消した行と前の在庫を見せない", async () => {
  await open();
  await lose();
  await press("gpane", "在庫の履歴を見る");
  await press("wpane", "この商品を見る");
  await undo(0);
  hold = ["list_stock_history"];
  await press("gpane", "在庫の履歴を見る");
  await later(450);
  expect([list(), pane(), will()]).toEqual([[], "", ""]);
  hold = [];
  await free();
  expect(list()).toEqual([["記録はありません。"]]);
});
it("REQ-208 / UI-HIST-D6: 入れ直す面を残して離れ、戻った直後に、前の面と打った数が見えない。選んだ条件は残る", async () => {
  await disposed({}, [10]);
  await set("wspan", "7");
  await drop();
  await type(redoBox(), "7");
  await click(document.querySelector("nav [data-go=goods]"));
  expect([list(), pane(), will()]).toEqual([[], "", ""]);
  hold = ["list_stock_history"];
  await nav("在庫の履歴");
  expect([list(), pane(), redoBox()]).toEqual([[], "", null]);
  hold = [];
  await free();
  expect(pane()).toContain("糸3");
});
it("REQ-303 / UI-HIST-D3: 長く待つ間に条件を替えても、読み込み中ですと出す", async () => {
  await openHist();
  hold = ["list_stock_history"];
  await find("糸1");
  await later(600);
  expect(list()).toEqual([["読み込み中です"]]);
  await find("糸3");
  await later(600);
  expect(list()).toEqual([["読み込み中です"]]);
  await free();
  await later(600);
  expect(list()).toEqual([["読み込み中です"]]);
  hold = [];
  await free();
  expect(list()).toEqual([["この30日の記録はありません。すべての期間で見る"]]);
});
it("REQ-208 / UI-WRITE-D1: 左の行を押して選んだら、返事から 0.5 秒たたなくても、取り消しを受ける", async () => {
  await disposed({}, []);
  await pick(1, 200);
  await drop(100);
  expect(took()[2]).toEqual([LOSS[0], { recordType: "disposal_record", recordId: 6 }]);
});
it("REQ-303 / UI-HIST-D3・D7: 商品の画面を離れた後の返事は描かない。数を打ちかけて戻ると、すぐ決められる", async () => {
  world.rows = [ct("adjusted", "K-1", 1, 9), mv("received", "K-1", 2, 4, 13)];
  await open();
  hold = ["list_stock_history"];
  await goodsRow(1);
  hold = [];
  await nav("在庫の履歴");
  await free();
  expect(recent()).toEqual([]);
  // 打ちかけた数を残して、仕入れから道筋で戻る道は無いので、道筋の描き直しだけを呼ぶ
  await nav("商品");
  await goodsRow(1);
  await press("gpane", "在庫数を直す");
  await type(job(), "12");
  took();
  const { routes } = await import("../Frame");
  routes.goods.leave?.();
  routes.goods.back?.();
  await settle();
  expect([job()?.value, ggo(), took()]).toEqual(["12", true, []]);
});

it("REQ-303 / UI-HIST-D5: 戻った時に、選んだ記録が無ければ、そう言う", async () => {
  world.rows = [
    mv("disposed", "K-3", 11, -1, 4),
    mv("received", "K-1", 12, 2, 9, { ref: 71 }),
    mv("disposed", "K-1", 13, -1, 7),
  ];
  await openHist();
  await pick(1);
  await press("wpane", "この仕入れを見る");
  world.rows = world.rows.filter((r) => r.item.movement?.id !== 12); // 仕入れの画面で取り消した
  await click($("trail").querySelector("button"));
  const GONE = "この記録は、今の一覧にありません。";
  expect([pane(), $("wlist").querySelector(".cur")]).toEqual([`糸1JAN4900000000017${GONE}`, null]);
  await pick(1);
  expect(pane()).toContain("その後の在庫7玉");
  // 200 件から押し出された
  await press("wpane", "この商品を見る");
  const more = Array.from({ length: 200 }, (_, k) => mv("disposed", "K-3", 100 + k, -1, 4));
  world.rows.unshift(...more);
  await click($("trail").querySelector("button"));
  expect([pane(), trs().length]).toEqual([`糸1JAN4900000000017${GONE}`, 200]);
  // 条件を変えたら、初めの記録
  await find("糸1");
  expect(pane()).toContain("その後の在庫7玉");
  // 焦点は、同じ記録の行へ。無くなっていれば、右の題へ
  await find("");
  await pick(5);
  trs()[5].querySelector<HTMLElement>(".pick")?.focus();
  world.rows.unshift(mv("disposed", "K-2", 90, -100, 1250));
  await set("wspan", "7");
  expect(document.activeElement).toBe(trs()[6].querySelector(".pick"));
  world.rows = world.rows.slice(0, 3);
  await set("wspan", "30");
  expect(document.activeElement).toBe($("wpane").querySelector("h2"));
});

it("REQ-303 / UI-HIST-D7: 最近の動きは、選んでいる商品の新しい 2 件", async () => {
  world.rows = [
    ct("adjusted", "K-1", 1, 9),
    mv("received", "K-1", 2, 4, 13, { date: "2026-12-20" }),
    mv("received", "K-1", 3, 4, 9, { date: "2026-12-19" }),
    mv("disposed", "K-3", 4, -2, 4, { date: "2025-12-19" }),
  ];
  await open();
  hold = ["list_stock_history"];
  const arrow = async (key: string) => {
    $("q").dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    await settle();
  };
  // 並びは、ゴム2・糸1・糸3。素早く移ると、終わりの商品だけを読む
  await goodsRow(0);
  await arrow("ArrowDown");
  await arrow("ArrowDown");
  await arrow("ArrowUp");
  expect(took()).toEqual([RECENT("K-2")]);
  expect(recent()).toEqual([]);
  await free();
  expect([took(), recent()]).toEqual([[RECENT("K-1")], []]);
  await free();
  expect(recent()).toEqual([`今日 数を直した9玉`, "12月20日 仕入れた＋4"]);
  // 面のいちばん下。ボタンの並びは、「廃番」のスイッチ、「在庫の履歴を見る」、押せる行
  expect(buttons("gpane").slice(-3)).toEqual(["廃番", "在庫の履歴を見る", "9玉"]);
  // 読んでいる間に廃棄を書く。書く前に読み始めた返事は出さない
  await goodsRow(1);
  hold = [];
  world.lost = {};
  await press("gpane", "廃棄・破損");
  await type($("gpane").querySelector("[data-job]"), "1");
  hold = ["list_stock_history"];
  await click($("ggo"));
  expect(names()).toEqual(["list_stock_history", "create_disposal", "get_product"]);
  await free();
  expect([names(), recent()]).toEqual([["list_stock_history"], []]);
  await free();
  expect(recent()).toEqual([`今日 廃棄・破損−1`, `今日 数を直した9玉`]);
  hold = [];
  // 履歴で取り消して戻る
  await press("gpane", "在庫の履歴を見る");
  await drop();
  await click($("trail").querySelector("button"));
  expect(recent()).toEqual([`今日 数を直した9玉`, "12月20日 仕入れた＋4"]);
  await goodsRow(2);
  expect(recent()).toEqual(["2025年12月19日 廃棄・破損−2"]);
  await goodsRow(0); // 動きが無い
  expect(recent()).toEqual([]);
  next = [["list_stock_history", "broken"]];
  await goodsRow(1);
  expect(recent()).toEqual("最近の動きを読み込めませんでした");
  expect(buttons("gpane")).toContain("売価を変える");
});
const DAY = 86_400_000;
const PAST =
  "日付が変わったため、取り消しませんでした。「在庫の履歴を見る」から取り消してください。";
const alert = () => text($("gpane").querySelector("[role=alert]"));
/** 糸1 の数を打って決める */
async function recount(n: number) {
  await press("gpane", "在庫数を直す");
  await type(job(), String(n));
  await click($("ggo"));
}
/** 数の記録がまだ在るかを、その日の動きで見る */
const THAT_DAY = query({ product_codes: ["K-1"], date_from: TODAY, date_to: TODAY });
/** 最近の動きの行ごとに、押せるか */
const marks = () => [recent()].flat().map((_, k) => !!own(k));
/** 一覧に、前の在庫が残っている行の数 */
const olds = () => $("list").querySelectorAll(".stock .ex").length;
const CUT = (recordId: number, cmd = "cancel_inventory_record") => [
  cmd,
  { recordType: "disposal_record", recordId },
];
const PEEK = (recordId: number) => CUT(recordId, "preview_record_cancel");
it("REQ-208 / UI-HIST-D7: 最近の動きの今日の廃棄と数だけが、押せる行になる", async () => {
  await open();
  await lose(1);
  await lose(2);
  const [two, one] = world.rows.map(refOf);
  expect(recent()).toEqual([`今日 廃棄・破損−2`, `今日 廃棄・破損−1`]);
  // 2 行目だけを取り消す。残った行と、売価などのほかの操作は、そのまま
  took();
  expect(marks()).toEqual([true, true]);
  await undo(1);
  expect(took()).toEqual([PEEK(one ?? 0), CUT(one ?? 0), PRODUCT("K-1"), RECENT("K-1")]);
  expect(recent()).toEqual([`今日 廃棄・破損−2`]);
  expect([text($("gpane").querySelector(".big")), said()]).toEqual([
    "7玉",
    "糸1の記録を取り消しました。今の在庫は7玉です。",
  ]);
  expect(document.activeElement).toBe($("gpane").querySelector("h2"));
  // 断られたら、訳を出し、商品と動きを読み直す
  next = [["cancel_inventory_record", "denied"]];
  await undo(0);
  expect(took()).toEqual([PEEK(two ?? 0), CUT(two ?? 0), PRODUCT("K-1"), RECENT("K-1")]);
  expect([alert(), recent(), said()]).toEqual(["断る訳", [`今日 廃棄・破損−2`], "3商品"]);
  // 出したまま日が替わったら、在庫も読まず、聞きもせずに、読み直す
  await click(own(0), DAY);
  expect([took(), small().open]).toEqual([[PRODUCT("K-1"), RECENT("K-1")], false]);
  expect([alert(), recent(), marks()]).toEqual([PAST, ["12月28日 廃棄・破損−2"], [false]]);
  expect(document.activeElement).toBe($("gpane").querySelector("h2"));
  expect(world.lost[two ?? 0].gone).toBeUndefined();
});
it("REQ-208 / UI-HIST-D7・UI-WRITE-D8: 結果の文は、別の商品へ移っても残る。同じ名の商品が在る時だけ、どちらの物かを番号で言う", async () => {
  twins();
  await open();
  const A = "糸（JAN 4900000000017）";
  const price = async (to: number, act: () => Promise<unknown>) => {
    goodOf("K-1").selling_price = to;
    await act();
  };
  const gone = (v: boolean) => {
    goodOf("K-1").is_discontinued = v;
    return press("gpane", "廃番");
  };
  const reprice = async () => {
    await press("gpane", "売価を変える");
    await type(job(), "700");
    await click($("ggo"));
  };
  const steps: [() => Promise<unknown>, string][] = [
    [() => price(700, reprice), "を700円にしました。"],
    [
      () =>
        price(500, async () => {
          await click($("gpane").querySelector("[data-un=price]"));
          await yes();
        }),
      "を500円に戻しました。",
    ],
    [() => gone(true), "を廃番にしました。"],
    [() => gone(false), "の廃番をやめました。"],
    [() => lose(1), "は、7玉になりました。"],
    [() => undo(0), "の記録を取り消しました。今の在庫は8玉です。"],
  ];
  // 並びは、ゴム2・K-1・K-3
  for (const [act, says] of steps) {
    await goodsRow(1);
    await act();
    expect(said()).toBe(A + says);
    await goodsRow(2);
    expect([text($("gpane").querySelector(".big")), said()]).toEqual(["4玉", A + says]);
  }
});
const J = "4900000000017";
it.each<[string, Partial<Good>[], string, string]>([
  ["品番だけが違う", [{}, {}], `JAN${J}品番R-01`, "品番 R-01"],
  [
    "店内コードも違う",
    [{ instore_code: "2402000000017" }, { instore_code: "2402000000024" }],
    `JAN${J}店内コード2402000000017品番R-01`,
    "店内コード 2402000000017",
  ],
  ["番号が無い", [{ jan_code: null }, { jan_code: null }], "品番R-01", "品番 R-01"],
  ["どの番号も同じ", [{}, { maker_code: "R-01" }], `JAN${J}品番R-01`, ""],
])(
  "REQ-208 / UI-HIST-D4〜D7・UI-WRITE-D8: 同じ名・同じ JAN の別の商品へ移っても、どちらの物かが見えている。%s",
  async (_, [a, b], ids, id) => {
    const same = { name: "糸", jan_code: J };
    Object.assign(goodOf("K-1"), { ...same, stock_quantity: 8, maker_code: "R-01", ...a });
    Object.assign(goodOf("K-3"), { ...same, maker_code: "B-02", ...b });
    const other = goodOf("K-3").maker_code ?? "";
    await open();
    // 下の帯
    const A = id ? `糸（${id}）` : "糸";
    await lose(1);
    expect(said()).toBe(`${A}は、7玉になりました。`);
    await undo(0);
    await goodsRow(2);
    expect([text($("gpane").querySelector(".big")), said()]).toEqual([
      "4玉",
      `${A}の記録を取り消しました。今の在庫は8玉です。`,
    ]);
    // 履歴の右の面。ふつうの記録・取り消した後・入れ直した後・一覧に無い記録
    world.lost[1] = { key: "K-1", date: TODAY, cost: 31050, n: 1 };
    world.rows = [
      mv("disposed", "K-3", 2, -1, 4, { ref: 2 }),
      mv("disposed", "K-1", 1, -1, 8, { ref: 1 }),
    ];
    await nav("在庫の履歴");
    await pick(1);
    expect(pane()).toBe(
      `糸12月28日 13時05分 廃棄・破損その後の在庫8玉今の在庫8玉増減−1玉${ids}この商品を見る${CANCEL}`,
    );
    await drop();
    const undone = `廃棄・破損の1玉を取り消しました糸${ids}店の在庫9玉${BOX}`;
    await find(other);
    expect([list().length, pane()]).toEqual([1, undone]);
    await type(redoBox(), "2");
    took();
    await press("wpane", AGAIN);
    expect(keyless(took()).all[0]).toEqual(redo("K-1", 2));
    expect(pane()).toBe(`廃棄・破損の2玉を入れ直しました糸${ids}店の在庫7玉`);
    await find("");
    await pick(0);
    world.rows.shift();
    await set("wspan", "30");
    expect(pane()).toBe(`糸${ids}この記録は、今の一覧にありません。`);
  },
);
it("REQ-208 / UI-HIST-D7: 後で数えた商品の廃棄を取り消したら、動いていない在庫を「戻りました」と言わない", async () => {
  await open();
  await lose(3);
  await recount(5);
  world.stock = [5];
  await undo(1);
  expect([text($("gpane").querySelector(".big")), said()]).toEqual([
    "5玉",
    "糸1の記録を取り消しました。今の在庫は5玉です。",
  ]);
});
it.each([0, 1])(
  "REQ-208 / UI-HIST-D7・UI-WRITE-D11 の 5: 最近の動きの %i 行目を取り消した返事を失っても、書けていれば送り直さず、前の在庫も消す",
  async (k) => {
    await open();
    for (const how of ["", "読めない", "保存しない"]) {
      goodOf("K-1").stock_quantity = 9;
      world.rows = [];
      await lose(3);
      await recount(5);
      expect([marks(), olds()]).toEqual([[true, true], 1]);
      const row = world.rows[k];
      const id = row.item.count?.id ?? refOf(row) ?? 0;
      const [cut, look, see] = k
        ? [CUT(id), ["get_disposal_record", { recordId: id }], PEEK(id)]
        : [
            ["cancel_stock_count", { countId: id }],
            THAT_DAY,
            ["preview_stock_count_cancel", { countId: id }],
          ];
      took();
      world.stock = [5]; // どちらを取り消しても、在庫は 5 のまま
      next = [[cut[0] as string, "wrote"]];
      if (how) next.push([look[0] as string, "gone"]);
      await undo(k);
      if (how) {
        expect(took()).toEqual([see, cut, look]);
        expect(lostBar()).toContain("糸1を保存できたか分かりません。");
        await click($(how === "読めない" ? "lostdo" : "lostgo"));
        expect(took()).toEqual([look, PRODUCT("K-1"), RECENT("K-1")]);
      } else expect(took()).toEqual([see, cut, look, PRODUCT("K-1"), RECENT("K-1")]);
      expect([how, olds(), said(), lostBar()]).toEqual([
        how,
        0,
        "糸1の記録を取り消しました。今の在庫は5玉です。",
        "",
      ]);
      expect(recent()).toHaveLength(1);
    }
  },
);
it.each([0, 1])(
  "REQ-208 / UI-HIST-D7: %i 行目の取り消しが失敗して、日が替わってから「もう一度保存」を押しても、前の日の記録を取り消さない",
  async (k) => {
    await open();
    await lose(3);
    await recount(5);
    const was = world.rows;
    const [cmd, look] = k
      ? ["cancel_inventory_record", "get_disposal_record"]
      : ["cancel_stock_count", "list_stock_history"];
    // 失敗と、書けたか分からない時
    for (const how of ["broken", "gone"] as const) {
      vi.setSystemTime(new Date(2026, 11, 28, 14, 5));
      await goodsRow(0);
      await goodsRow(1);
      took();
      next = [[cmd, how]];
      if (how === "gone") next.push([look, "gone"]);
      await undo(k);
      expect([tries(names()), !!lostBar()]).toEqual([1, true]);
      await click($("lostdo"), DAY);
      const again = how === "gone" ? [look] : [];
      expect(names()).toEqual([...again, "get_product", "list_stock_history"]);
      expect([alert(), lostBar(), world.rows]).toEqual([PAST, "", was]);
      expect(marks()).toEqual([false, false]);
    }
  },
);
it("REQ-208 / UI-HIST-D7: 今日の廃棄と数を直した行のほかは、押せない", async () => {
  await open();
  for (const [r, un] of [
    [mv("disposed", "K-1", 1, -1, 8, { ref: 5 }), true],
    [ct("adjusted", "K-1", 2, 8), true],
    [mv("disposed", "K-1", 3, -1, 8, { ref: 5, date: "2026-12-27" }), false],
    // 書いたのは今日でも、業務日が前の日
    [
      mv("disposed", "K-1", 3, -1, 8, { ref: 5, date: "2026-12-27", saved: `${TODAY}T09:00:00` }),
      false,
    ],
    [ct("adjusted", "K-1", 4, 8, { date: "2026-12-27" }), false],
    [mv("disposed", "K-1", 5, -1, 8), false], // 元の記録が分からない
    [mv("received", "K-1", 6, 1, 8, { ref: 71 }), false],
    [ct("stocktaken", "K-1", 7, 8), false],
    [mv("registered", "K-1", 8, 8, 8), false],
    [mv("transferred", "K-1", 9, -1, 8), false],
  ] as const) {
    world.rows = [r];
    await goodsRow(1);
    expect([r.group, marks()]).toEqual([r.group, [un]]);
  }
});
it("UI-WRITE-D12 / UI-HIST-D7: 1 行目を取り消した後に上がってきた行は、押しても聞くだけ。読み取り機の Enter でも決まらない", async () => {
  await open();
  await lose(1);
  await lose(2);
  const [two, one] = world.rows.map(refOf);
  hold = ["list_stock_history"];
  took();
  await undo(0);
  expect(names()).toEqual([
    ...["preview_record_cancel", "cancel_inventory_record", "get_product", "list_stock_history"],
  ]);
  expect(world.lost[two ?? 0].gone).toBe(true);
  // 面の 0.5 秒が過ぎてから、残った行が届く
  vi.setSystemTime(Date.now() + 600);
  await free();
  expect([recent(), marks()]).toEqual([["今日 廃棄・破損−1"], [true]]);
  await click(own(0), 0);
  // 番号と Enter は、焦点の在る題へ届く。開いた直後も、0.5 秒たった後も同じ
  for (const after of [0, 500]) {
    vi.setSystemTime(Date.now() + after);
    expect([small().open, document.activeElement === $("adlgt")]).toEqual([true, true]);
    const at = document.activeElement;
    // browser は、焦点の在る物がボタンの時だけ、Enter を click にする
    for (const key of [...Array.from("4900000000017"), "Enter"]) {
      const init = { key, bubbles: true, cancelable: true };
      if (at?.dispatchEvent(new KeyboardEvent("keydown", init)) && key === "Enter")
        if (at instanceof HTMLButtonElement) at.click();
    }
    await settle();
  }
  expect([names(), world.lost[one ?? 0].gone]).toEqual([["preview_record_cancel"], undefined]);
  hold = [];
});

/** 押し始めてから、離した所へ click が届く。b は離した所 */
const push = async (a: Element | null, b = a, after?: number) => {
  if (after) vi.setSystemTime(Date.now() + after);
  const init = { bubbles: true, cancelable: true, detail: 1 };
  a?.dispatchEvent(new MouseEvent("mousedown", init));
  await click(b, 0);
};
const inHist = async () => {
  await nav("在庫の履歴");
  await pick(1);
};
const cancelBtn = () => $("wpane").querySelector<HTMLElement>("[data-act=wcancel]");
const COUNT = (countId: number, cmd = "cancel_stock_count") => [cmd, { countId }];
const LOST_SAYS = "記録今日 廃棄・破損 1玉在庫今 5玉→後 6玉在庫の履歴この記録が消えます";
const COUNT_SAYS = "記録今日 数を直した 5玉（−3玉）在庫今 4玉→後 7玉在庫の履歴この記録が消えます";
/** 入口。どれも、上から 2 つ目の記録を取り消す。of は押す所、says は「商品」の後の字、see は読む物、run は取り消す物 */
const WAYS: Record<
  string,
  {
    go: () => Promise<unknown>;
    of: () => HTMLElement | null;
    title: string;
    says: string;
    sent: () => { see: unknown[]; run: unknown[] };
  }
> = {};
const second = () => world.rows[1];
for (const [at, go, of] of [
  ["最近の動き", () => Promise.resolve(), () => own(1)],
  ["履歴", inHist, cancelBtn],
] as const) {
  WAYS[`${at}の廃棄`] = {
    go: async () => {
      await lose(1);
      await lose(2);
      await go();
    },
    ...{ of, title: "廃棄・破損を取り消しますか", says: LOST_SAYS },
    sent: () => {
      const id = refOf(second()) ?? 0;
      const read = at === "履歴" ? [["get_disposal_record", { recordId: id }]] : [];
      return { see: [PEEK(id)], run: [...read, CUT(id)] };
    },
  };
  WAYS[`${at}の数`] = {
    go: async () => {
      await goodsRow(1);
      await recount(5);
      await lose(1);
      world.stock = [7]; // 前の数へ戻る
      await go();
    },
    ...{ of, title: "数を直した記録を取り消しますか", says: COUNT_SAYS },
    sent: () => {
      const id = second().item.count?.id ?? 0;
      return { see: [COUNT(id, "preview_stock_count_cancel")], run: [COUNT(id)] };
    },
  };
}
WAYS.売価の行 = {
  go: async () => {
    await goodsRow(1);
    await press("gpane", "売価を変える");
    await type(job(), "620");
    goodOf("K-1").selling_price = 620;
    await click($("ggo"));
  },
  of: () => $("gpane").querySelector<HTMLElement>("[data-un=price]"),
  title: "売価の変更を取り消しますか",
  says: "記録売価の変更 500 → 620円売価今 620円→後 500円", // 日は出さない
  sent: () => ({
    see: [],
    run: [["update_product", { productCode: "K-1", req: { selling_price: 500 } }]],
  }),
};
it.each(Object.keys(WAYS))(
  "REQ-208 / UI-WRITE-D12・D8、UI-HIST-D6・D7: 取り消す前に、その記録だけを見せて聞く。%s",
  async (way) => {
    twins(); // 同じ名の 2 商品。K-1 は 8玉
    await open();
    const { go, of, title, says, sent: wants } = WAYS[way];
    await go();
    const { see, run } = wants();
    took();
    const b = of();
    const ago = $("ago");
    const shown = () => [small().open, text(small())];
    const asks = [true, `${title}商品糸（JAN 4900000000017）${says}閉じる取り消す`];
    const was = [world.rows.length, pane(), recent(), list()];
    // やめ方 3 つ。どれも、読む 1 つのほかは送らず、押した所へ戻る
    const quits: Record<string, () => unknown> = {
      閉じる: () => click($("astop"), 0),
      Esc: () => small().dispatchEvent(new Event("cancel", { cancelable: true })),
      外: () => push(small()),
    };
    for (const [how, quit] of Object.entries(quits)) {
      // 続けて押した 2 回目は、読む間は止まり、出た後は、出てすぐの窓に当たる
      hold = ["preview_record_cancel", "preview_stock_count_cancel"];
      await click(b);
      if (see.length) await click(b, 50);
      expect([how, small().open, took()]).toEqual([how, !see.length, see]);
      hold = [];
      await free();
      for (const e of [ago, small()]) await push(e, e, 100);
      expect([how, shown(), took()]).toEqual([how, asks, []]);
      expect(document.activeElement).toBe($("adlgt"));
      vi.setSystemTime(Date.now() + 299);
      for (const e of [ago, small()]) await push(e);
      expect([how, small().open, took()]).toEqual([how, true, []]);
      vi.setSystemTime(Date.now() + 1);
      await push(ago, small()); // 中で押し始めて、外で離した
      expect([how, small().open]).toEqual([how, true]);
      await quit();
      expect([how, small().open, took()]).toEqual([how, false, []]);
      expect(document.activeElement).toBe(b);
      expect([world.rows.length, pane(), recent(), list()]).toEqual(was);
    }
    await click(b);
    took();
    await push(ago, ago, 500);
    await click(ago, 50); // 2 回目
    const all = took();
    expect([small().open, all.slice(0, run.length)]).toEqual([false, run]);
    expect(all.slice(run.length).every(([c]) => /^(get|list)_/.test(c))).toBe(true);
    expect(world.rows).toHaveLength(run.length && see.length ? 1 : 0);
  },
);
it.each<[string, string, object, (typeof world)["stock"], string]>([
  ["後で数えてあって、同じまま", "K-1", {}, [9], "在庫変わりません"],
  ["範囲になる", "K-1", {}, [[7, 8]], "在庫今 9玉→後 7〜8玉"],
  [
    "範囲から 1 つに決まる",
    "K-1",
    { stock_range_low: 2, stock_range_high: 7 },
    [7],
    "在庫今 2〜7玉→後 7玉",
  ],
  ["マイナスになる", "K-1", {}, [-2], "在庫今 9玉→後 -2玉"],
  ["m の商品", "K-2", {}, [1400], "在庫今 12.5m→後 14m"],
])(
  "REQ-208 / UI-WRITE-D12 の 1: 後の在庫は、裏側の答えをそのまま出す。%s",
  async (_, key, p, stock, says) => {
    await disposed({ key, n: 150 }, stock, p);
    await press("wpane", CANCEL);
    expect(text($("arows"))).toContain(`${says}在庫の履歴`);
    const [low, high] = [stock[0]].flat();
    await yes();
    const now = `${high ? `${low}〜${high}` : key === "K-2" ? low / 100 : low}`;
    expect(pane()).toContain(`店の在庫${now}${key === "K-2" ? "m" : "玉"}`);
  },
);
it.each(["最近の動きの廃棄", "最近の動きの数", "履歴の廃棄", "履歴の数"])(
  "REQ-208 / UI-WRITE-D12 の 1: 後の在庫が分からなければ、聞かない。%s",
  async (way) => {
    twins();
    await open();
    const { go, of, sent: wants } = WAYS[way];
    await go();
    const { see } = wants();
    const [cmd] = see[0] as [string];
    const again = [PRODUCT("K-1"), way.startsWith("履歴") ? query() : RECENT("K-1")];
    const says = () => (way.startsWith("履歴") ? pane() : alert());
    // 断られたら、訳を出し、商品と動きを読み直す
    took();
    next = [[cmd, "denied"]];
    await click(of());
    expect([small().open, took(), says()]).toEqual([
      false,
      [...see, ...again],
      expect.stringContaining("断る訳"),
    ]);
    // 失敗と、返事なし。「やめる」か、もう一度読む
    for (const how of ["broken", "gone"] as const)
      for (const id of ["lostgo", "lostdo"]) {
        next = [[cmd, how]];
        await click(of());
        expect([small().open, took(), lostBar()]).toEqual([
          false,
          see,
          expect.stringMatching(/読めませんでした。.*やめる.*もう一度読む/),
        ]);
        await click($(id));
        expect([small().open, took()]).toEqual(id === "lostdo" ? [true, see] : [false, []]);
        if (small().open) await click($("astop"));
      }
    if (way.startsWith("履歴")) return;
    // 開いたまま日が替わったら、送らない
    await click(of());
    took();
    await click($("ago"), DAY);
    expect([small().open, took(), alert()]).toEqual([false, again, PAST]);
    expect(world.rows).toHaveLength(2);
  },
);
it("UI-HIST-D7・D4、UI-WRITE-D12: 数を直した行に、いくつ動いたかを括弧で出す", async () => {
  await open();
  for (const group of ["adjusted", "stocktaken"] as const)
    for (const [k, value, by, says] of [
      [1, 5, 4, "5玉（＋4玉）"],
      [1, 5, -4, "5玉（−4玉）"],
      [1, 5, 0, "5玉（0玉）"],
      [1, 5, null, "5玉"], // 直前の在庫が範囲だった
      [0, 1250, -199875, "12.5m（−1998.75m）"],
    ] as const) {
      const [key, what] = [
        k ? "K-1" : "K-2",
        { adjusted: "数を直した", stocktaken: "棚卸しで数えた" }[group],
      ];
      world.rows = [ct(group, key, 3, value, { by })];
      await goodsRow(k);
      expect(recent()).toEqual([`今日 ${what}${says}`]);
      if (group === "adjusted") {
        await click(own(0));
        expect(text($("arows"))).toContain(`記録今日 ${what} ${says}在庫`);
        await click($("astop"));
      }
      // 履歴の一覧の増減は、数えた記録では「—」のまま
      await nav("在庫の履歴");
      expect(list()[0].slice(3)).toEqual([what, "—", k ? "5" : "12.5"]);
      await nav("商品");
    }
});

const ggo = () => !$("ggo").hidden;
const job = () => $("gpane").querySelector<HTMLInputElement>("[data-job]");
/** 数の欄のまとまりの字の全部 */
const asked = () => text($("gpane").querySelector(".ask"));
const ASKED = "棚で数えた数−＋やめる";
it("UI-HIST-D7: 「在庫数を直す」は、開いてすぐ決められる。今日の出入りは、読みも見せもしない。最近の動きの返事も待たない", async () => {
  world.rows = [
    mv("disposed", "K-1", 2, -1, 9, { ref: 1 }),
    mv("received", "K-1", 3, 2, 10, { ref: 71 }),
  ];
  await open();
  hold = ["list_stock_history"];
  await goodsRow(1);
  took();
  await press("gpane", "在庫数を直す");
  await type(job(), "12");
  expect([asked(), ggo(), took()]).toEqual([ASKED, true, []]);
  await free(); // 開く前に頼んだ、最近の動き
  await later(600);
  expect([asked(), ggo(), took()]).toEqual([ASKED, true, []]);
  hold = [];
  enter(job());
  expect(document.activeElement).toBe($("ggo"));
  await click($("ggo"));
  expect(took()).toEqual([COUNTED(12, TODAY), PRODUCT("K-1"), RECENT("K-1")]);
});
const COUNTED = (n: number, date: string) => [
  "save_stock_count",
  { request: { product_code: "K-1", count_value: n, business_date: date } },
];
it.each<[string, How | ""]>([
  ["決める", ""],
  ["離れて戻ってから決める", ""],
  ["失敗した後の「もう一度保存」", "broken"],
  ["書けずに返事を失った後の「もう一度保存」", "gone"],
  ["書けたのに返事を失った後の「もう一度保存」", "wrote"],
])(
  "REQ-205・SPEC-STK-CNT-D5 / UI-HIST-D7: 日をまたいだ打ちかけの数は、今日の数にしない。商品を読み直し、打ち直せば決められる（%s）",
  async (way, how) => {
    world.rows = [mv("disposed", "K-1", 2, -1, 9, { ref: 1 })];
    await open();
    await goodsRow(1);
    await press("gpane", "在庫数を直す");
    await type(job(), "5");
    expect(ggo()).toBe(true);
    if (how) {
      next = [["save_stock_count", how]];
      await click($("ggo"));
    }
    if (way.startsWith("離れて")) {
      const { routes } = await import("../Frame");
      routes.goods.leave?.();
      vi.setSystemTime(Date.now() + DAY);
      routes.goods.back?.();
      await settle();
      expect([job()?.value, alert()]).toEqual(["5", ""]);
    }
    took();
    await click($(how ? "lostdo" : "ggo"), way.startsWith("離れて") ? 0 : DAY);
    // 打った日のまま送るので、裏側が断る。前の日に書けていたかもしれないので、商品も読む
    expect(took()).toEqual([COUNTED(5, TODAY), PRODUCT("K-1")]);
    expect([alert(), job()?.value, ggo()]).toEqual([LATE, "5", false]);
    // 打ち直すまでは決められない
    enter(job());
    await click($("ggo"));
    expect([alert(), ggo(), names()]).toEqual([LATE, false, []]);
    // 書けていたら、棚に在る 9 へ直す。今の数と同じとは言わない
    const [was, n] = how === "wrote" ? [5, 9] : [9, 4];
    await type(job(), String(n));
    expect([alert(), ggo()]).toEqual(["", true]);
    await click($("ggo"));
    expect(took()[0]).toEqual(COUNTED(n, NEXT));
    expect(text($("gpane").querySelector(".big"))).toBe(`${n}玉`);
    expect(text($("list"))).toContain(`${was}玉→${n}玉`);
    expect(goodOf("K-1").stock_quantity).toBe(n);
    expect([recent()[0], marks()]).toEqual([
      `今日 数を直した${n}玉（${n > was ? "＋" : "−"}${Math.abs(n - was)}玉）`,
      [true, false],
    ]);
  },
);
/** 「在庫：0」で絞り込んだ一覧の、商品の名 */
const zero = async () => {
  await set("nstock", "zero");
  return () => [...$("list").querySelectorAll("tr")].map((r) => text(r.querySelector(".pick")));
};
it.each([2, 0])(
  "UI-HIST-D7・SPEC-STK-CNT-D5 / UI-WRITE-D8: 「在庫：0」で絞り込んだまま日が替わり、書けていた数を読み直しても、商品は一覧に残り、%i へ直せる",
  async (n) => {
    for (const k of ["K-1", "K-3"]) goodOf(k).stock_quantity = 0;
    await open();
    const shown = await zero();
    await goodsRow(0);
    await press("gpane", "在庫数を直す");
    await type(job(), "5");
    next = [["save_stock_count", "wrote"]];
    await click($("ggo"));
    await click($("lostdo"), DAY);
    expect([alert(), goodOf("K-1").stock_quantity, shown()]).toEqual([LATE, 5, ["糸1", "糸3"]]);
    await type(job(), String(n));
    expect([alert(), ggo()]).toEqual(["", true]);
    await click($("ggo"));
    expect([goodOf("K-1").stock_quantity, shown()]).toEqual([n, ["糸1", "糸3"]]);
    // 探し直すと、合わなくなった商品は消える
    await set("nstock", "zero");
    expect(shown()).toEqual(n ? ["糸3"] : ["糸1", "糸3"]);
  },
);
it("UI-HIST-D7 / UI-WRITE-D8: もう取り消してあって断られ、読み直した在庫が絞り込みに合わなくなっても、商品は一覧に残り、続けて直せる", async () => {
  goodOf("K-1").stock_quantity = 1;
  goodOf("K-3").stock_quantity = 0;
  await open();
  await lose(1);
  const shown = await zero();
  await goodsRow(0);
  const id = refOf(world.rows[0]) ?? 0;
  world.lost[id].gone = true;
  world.rows = [];
  goodOf("K-1").stock_quantity = 1;
  await click(own(0)); // 在庫を読む所で断られ、聞かない
  expect([alert(), text($("gpane").querySelector(".big"))]).toEqual(["断る訳", "1玉"]);
  expect([shown(), buttons("gpane").includes("在庫数を直す")]).toEqual([["糸1", "糸3"], true]);
});
it.each(
  ["断られて読み直した数", "もう取り消してあった廃棄", "書けた数"].flatMap((way) => [
    [way, "甲社", ["甲社（問屋なし） 1商品"]],
    [way, "乙社", ["乙社（問屋なし） 0商品", "甲社（問屋なし） 1商品"]],
  ]),
)(
  "UI-HIST-D7 / UI-WRITE-D8: 問屋ごとの見出しの件数に、絞り込みに合わなくなって残した商品を数えない（%s、%s の商品）",
  async (way, house, heads) => {
    const lost = way === "もう取り消してあった廃棄";
    for (const k of ["K-1", "K-3"]) goodOf(k).stock_quantity = 0;
    Object.assign(goodOf("K-1"), { supplier_name: house, stock_quantity: lost ? 1 : 0 });
    await open();
    if (lost) await lose(1);
    const shown = await zero();
    await set("gsort", "house");
    const parts = () => [...$("list").querySelectorAll(".part")].map(text);
    expect(parts()).toEqual(
      house === "甲社"
        ? ["甲社（問屋なし） 2商品"]
        : ["乙社（問屋なし） 1商品", "甲社（問屋なし） 1商品"],
    );
    await press("list", "糸1");
    if (lost) {
      world.lost[refOf(world.rows[0]) ?? 0].gone = true;
      world.rows = [];
      goodOf("K-1").stock_quantity = 5;
      await click(own(0));
    } else {
      if (way !== "書けた数") next = [["save_stock_count", "wrote"]];
      await recount(5);
      if (way !== "書けた数") await click($("lostdo"), DAY);
    }
    // 下の帯は、書けた後だけ、直した結果の文
    expect([alert(), said()]).toEqual(
      { 断: [LATE, "1商品"], も: ["断る訳", "1商品"], 書: ["", expect.stringContaining("糸1")] }[
        way[0]
      ],
    );
    expect(parts()).toEqual(heads);
    expect(shown().filter(Boolean).sort()).toEqual(["糸1", "糸3"]);
    // 絞り直すと、残した商品も、その問屋の見出しも消える
    await set("nstock", "zero");
    expect([parts(), shown().filter(Boolean)]).toEqual([["甲社（問屋なし） 1商品"], ["糸3"]]);
  },
);
it("REQ-205・SPEC-STK-CNT-D5 / UI-HIST-D7: 開いたまま日が替わり、替わった後に打った数は、今日の数として、すぐ決められる", async () => {
  world.rows = [mv("disposed", "K-1", 2, -1, 9, { ref: 1 })];
  await open();
  await goodsRow(1);
  await press("gpane", "在庫数を直す");
  vi.setSystemTime(Date.now() + DAY);
  took();
  const box = job();
  box?.focus();
  await type(box, "5");
  expect([names(), ggo(), alert()]).toEqual([[], true, ""]);
  await type(box, "6");
  expect([job() === box, document.activeElement === box]).toEqual([true, true]);
  await click($("ggo"));
  expect(took()[0]).toEqual(COUNTED(6, NEXT));
});
it("REQ-303 / UI-READ-D4: キーを出さず、会計・ばらした・紙の所を出さない", async () => {
  world.rows = SIX;
  world.lost = { 5: { key: "K-1", date: TODAY, cost: 31050, n: 1 } };
  await openHist();
  const html = () => document.body.innerHTML;
  for (const k of trs().keys()) {
    await pick(k);
    expect(html()).not.toMatch(/K-\d/);
    if (list()[k][3] === "ばらした") expect(buttons("wpane")).toEqual(["この商品を見る"]);
  }
  await pick(1);
  await drop();
  expect(html()).not.toMatch(/K-\d/);
  await nav("商品");
  expect(html()).not.toMatch(/K-\d/);
  await nav("在庫の履歴");
  expect([...$("wkind").children].map(text)).toEqual([
    ...["すべて", "仕入れた", "廃棄・破損", "ばらした", "数を直した", "棚卸しで数えた", "そのほか"],
  ]);
  expect(document.getElementById("wpaper")).toBeNull();
});

it("REQ-303 / UI-HIST-D1: 200 件を越えたら、全部の件数と、新しい 200 件だと言う", async () => {
  world.rows = Array.from({ length: 201 }, (_, k) => mv("disposed", "K-1", k, -1, 9));
  await openHist();
  expect([trs().length, will()]).toEqual([200, "201件（新しい200件を表示しています）"]);
  world.total = 3120;
  await find("糸");
  expect([trs().length, will()]).toEqual([200, "3,120件（新しい200件を表示しています）"]);
  world.rows = world.rows.slice(1);
  world.total = undefined;
  await find("糸1");
  expect(will()).toBe("200件");
});
