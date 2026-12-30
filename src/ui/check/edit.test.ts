// @vitest-environment happy-dom
// 商品を直す所。店の版を開き、裏側の返事だけを偽の物にして、好きな時に返す（D-217、UI-WRITE-D1〜D3）。
// 送った物は、いつも列を丸ごと比べる。件数だけを見ると、相手や値を誤っても通る
import { mockIPC } from "@tauri-apps/api/mocks";
import { createElement as h } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import * as mouse from "./mouse";

const item = (key: string, name: string, o: object = {}) => ({
  product_code: key,
  jan_code: null as string | null,
  instore_code: null,
  name,
  department_name: "糸",
  supplier_name: "甲社",
  selling_price: 500,
  cost_price_centi: 31050,
  maker_code: null,
  stock_quantity: 3,
  stock_unit: "ball",
  is_discontinued: false,
  stock_range_low: null as number | null,
  stock_range_high: null as number | null,
  ...o,
});
/** 裏側の商品。書いた後の値は、試験が返事の前に入れる */
let db: ReturnType<typeof item>[] = [];
const set = (key: string, o: object) => {
  Object.assign(db.find((x) => x.product_code === key) ?? {}, o);
};
let unread: unknown; // 書けた後の読み直しだけが失敗する
let sent: { cmd: string; args: unknown; ok: (v: unknown) => void; no: (e: unknown) => void }[] = [];
let checked = 0;
const took = () => {
  const v = sent.slice(checked).map(({ cmd, args }) => [cmd, args]);
  checked = sent.length;
  return v;
};
const settle = async () => {
  for (let k = 0; k < 20; k++) await Promise.resolve();
};
const reply = async (how: "ok" | "no", v: unknown) => {
  const last = sent.at(-1);
  if (!last) throw new Error("送った物が無い");
  last[how](v);
  await settle();
};
const ok = (v: unknown = null) => reply("ok", v);
const no = (e: unknown) => reply("no", e);
const broken = { kind: "internal", message: "裏側の文", field: null, error_id: "E-1" };
const denied = { kind: "validation", message: "断る訳", field: null, error_id: null };

const $ = (id: string) => document.getElementById(id) as HTMLInputElement;
const text = (e?: Element | null) => e?.textContent?.replace(/\s+/g, " ").trim() ?? "";
const live = (e: Element) => !e.closest("[hidden], [inert], dialog:not([open]), :disabled");
const click = (e?: Element | null, after = 1000, detail = 1) => {
  if (!e) throw new Error("押す所が無い");
  vi.setSystemTime(Date.now() + after);
  if (live(e))
    e.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail }));
};
const button = (root: Element, t: string) => {
  const b = [...root.querySelectorAll("button")].find((x) => text(x) === t);
  if (!b) throw new Error(`「${t}」が無い: ${text(root)}`);
  return b;
};
const press = (t: string, after?: number) => {
  click(button($("gpane"), t), after);
};
const rows = () => [...$("list").querySelectorAll("tr")];
const pick = (k: number) => {
  click(rows()[k].querySelector(".pick"));
};
const poke = (e: HTMLInputElement, at?: number, button?: number) =>
  mouse.poke(e, click, at, button);
/** 欄に打つ。選んである字は置き換わり、選んでいなければ、カーソルの所に入る。焦点が無い欄は、終わりの字の後ろを押して入る */
const type = (e: HTMLInputElement | null, v: string) => {
  if (!e) throw new Error("打つ欄が無い");
  if (document.activeElement !== e) poke(e);
  e.setRangeText(v, e.selectionStart ?? 0, e.selectionEnd ?? 0, "end");
  e.dispatchEvent(new Event("input", { bubbles: true }));
};
/** 打った字を全部選んで、打ち直す */
const retype = (e: HTMLInputElement | null, v: string) => {
  e?.focus();
  e?.select();
  type(e, v);
};
const box = () => $("gpane").querySelector<HTMLInputElement>("[data-job]");
const job = (what: string, v: string) => {
  press(what);
  type(box(), v);
  click($("ggo"));
};
/** その行の、在庫・売価・状態。無い行なら "" */
const row = (k: number) => [...(rows().at(k)?.querySelectorAll("td") ?? [])].slice(-3).map(text);
const names = () => rows().map((r) => text(r.querySelector(".pick")));
const head = () => text($("gpane").querySelector("h2"));
const big = () => text($("gpane").querySelector(".big"));
const did = () => text($("gpane").querySelector(".un1"));
const why = () => text($("gpane").querySelector("[role=alert]"));
const said = () => text($("gwill"));
const undos = () =>
  rows()
    .map((r, k) => (r.querySelector("[data-un]") ? k : -1))
    .filter((k) => k >= 0);
const back = (k: number, after?: number) => {
  click(rows()[k].querySelector("[data-un]"), after);
};

const heard: Parameters<typeof document.addEventListener>[] = [];
const hear = document.addEventListener.bind(document);
beforeEach(() => {
  document.addEventListener = (...a: (typeof heard)[number]) => {
    heard.push(a);
    hear(...a);
  };
  vi.resetModules();
  window.matchMedia = () => ({ matches: false }) as MediaQueryList;
  Element.prototype.animate = () => ({}) as Animation;
  db = [
    item("K-1", "糸1"),
    item("K-2", "糸1", { selling_price: 510, stock_quantity: 8 }), // 同じ名
    item("K-3", "糸3", { stock_quantity: 5, stock_range_low: 3, stock_range_high: 5 }),
    item("K-4", "紐4", { stock_unit: "m", stock_quantity: 1250 }),
    ...[5, 6, 7].map((n) => item(`K-${n}`, `紐${n}`)),
  ];
  sent = [];
  checked = 0;
  unread = undefined;
  document.body.innerHTML = "";
  mockIPC((cmd, a) => {
    if (cmd === "record_ui_failure") return null; // 失敗を残す口（70 の MNT-04-D4）。送った物の数に入れない
    if (cmd === "search_products")
      return { items: db, total_count: db.length, page: 1, per_page: 200 };
    if (cmd === "list_suppliers_with_usage" || cmd === "list_wholesalers") return [];
    if (cmd === "get_product") {
      if (unread === "hold") return new Promise(() => undefined);
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- 裏側は CmdError をそのまま投げる
      if (unread) throw unread;
      return db.find((x) => x.product_code === (a as { productCode: string }).productCode);
    }
    return new Promise((done, fail) => {
      sent.push({ cmd, args: a, ok: done, no: fail });
    });
  });
});
afterEach(() => {
  vi.restoreAllMocks();
  for (const a of heard.splice(0)) document.removeEventListener(...a);
  vi.useRealTimers();
  expect(took(), "見ていない要求").toEqual([]);
});
async function open() {
  const root = document.createElement("div");
  root.id = "root";
  document.body.append(root);
  await import("../../main");
  await vi.waitFor(
    () => {
      if (!document.querySelector("#list tr")) throw new Error("まだ開いていない");
    },
    { timeout: 20_000 },
  );
  // 朝の 8 時。UTC の日付は、まだ前の日
  vi.useFakeTimers({ now: new Date(2026, 11, 26, 8), toFake: ["Date"] });
}
const price = (key: string, v: number) => [
  "update_product",
  { productCode: key, req: { selling_price: v } },
];

it("UI-WRITE-D7・REQ-102: 売価。変えた値だけを送り、行と右の面に前の値と取り消すが残る。取り消すと前の売価を送る", async () => {
  await open();
  pick(1); // 同じ名の 2 行目
  job("売価を変える", "700");
  expect(took()).toEqual([price("K-2", 700)]);
  expect(row(1)).toEqual(["8玉", "510円", ""]);
  set("K-2", { selling_price: 700, stock_quantity: 9 });
  await ok({ warnings: [] });
  expect([row(0), row(1)]).toEqual([
    ["3玉", "500円", ""],
    ["9玉", "510円→700円", "✓ 取り消す"],
  ]);
  expect([big(), did(), said()]).toEqual(["前510→後700円", "✓取り消す", "糸1を700円にしました。"]);
  expect(document.body.innerHTML).not.toContain("K-2");
  press("取り消す");
  expect(took()).toEqual([price("K-2", 510)]);
  set("K-2", { selling_price: 510 });
  await ok({ warnings: [] });
  expect([row(1), did(), big()]).toEqual([["9玉", "510円", ""], "", "9玉"]);
});
it("UI-WRITE-D7・REQ-205: 在庫数を直す。今日の数を送り、取り消すのは数でなく記録。範囲の在庫も元へ戻る", async () => {
  await open();
  pick(2);
  expect(row(2)[0]).toBe("3〜5玉");
  press("在庫数を直す");
  expect(box()?.value).toBe("");
  type(box(), "5");
  expect(said()).toBe("糸3");
  click($("ggo"));
  expect(took()).toEqual([
    [
      "save_stock_count",
      { request: { product_code: "K-3", count_value: 5, business_date: "2026-12-26" } },
    ],
  ]);
  set("K-3", { stock_range_low: null, stock_range_high: null });
  await ok({ id: 31, stock: 5 });
  expect([row(2), big()]).toEqual([["3〜5玉→5玉", "500円", "✓ 取り消す"], "前3〜5→後5玉"]);
  back(2);
  expect(took()).toEqual([["cancel_stock_count", { countId: 31 }]]);
  set("K-3", { stock_range_low: 3, stock_range_high: 5 });
  await ok();
  expect(row(2)).toEqual(["3〜5玉", "500円", ""]);
});
it("UI-WRITE-D3・D7、REQ-204・REQ-208: 廃棄。m は cm で送る。もう一度保存は同じ鍵。範囲で返れば、数え直しを頼む", async () => {
  await open();
  pick(3);
  job("廃棄・破損", "1.5");
  const [[cmd, a]] = took() as [string, { req: { idempotency_key: string } }][];
  const key = a.req.idempotency_key;
  const req = {
    idempotency_key: key,
    disposal_date: "2026-12-26",
    items: [{ product_code: "K-4", quantity: 150, cost_price_centi: 31050 }],
  };
  expect([cmd, a, key.length]).toEqual(["create_disposal", { req }, 36]);
  await no(broken);
  expect([row(3)[0], big()]).toEqual(["12.5m", "今の在庫12.5→引いた後11m"]);
  click($("lostdo"));
  expect(took()).toEqual([["create_disposal", { req }]]);
  set("K-4", { stock_quantity: 1100, stock_range_low: 1100, stock_range_high: 1250 });
  await ok({ record_id: 9 });
  expect(row(3)[0]).toBe("12.5m→11〜12.5m");
  expect(said()).toBe("紐4は、11〜12.5mになりました。棚の数を「在庫数を直す」で打ってください。");
  press("取り消す");
  expect(took()).toEqual([
    ["cancel_inventory_record", { recordType: "disposal_record", recordId: 9 }],
  ]);
  set("K-4", { stock_quantity: 1250, stock_range_low: null, stock_range_high: null });
  await ok({ stock_warnings: [] });
  expect(row(3)).toEqual(["12.5m", "500円", ""]);
});
it("UI-WRITE-D8・REQ-102: 廃番。反転でなく、決めた値を送る。一覧から消えた行は先頭に残り、数に入れない。探し直すと消える", async () => {
  await open();
  pick(5);
  press("廃番");
  expect(took()).toEqual([["set_discontinued", { productCode: "K-6", discontinued: true }]]);
  set("K-6", { is_discontinued: true });
  await ok();
  expect(names()).toEqual(["紐6", "糸1", "糸1", "糸3", "紐4", "紐5", "紐7"]);
  expect([row(0)[2], did(), head()]).toEqual([
    "廃番✓ 取り消す",
    "✓ 廃番 しない → する取り消す",
    "紐6廃番",
  ]);
  pick(2);
  expect(row(2)[1]).toBe("510円"); // 先頭の 1 行の分だけ、ずれない
  expect(big()).toBe("8玉");
  back(0);
  expect(took()).toEqual([["set_discontinued", { productCode: "K-6", discontinued: false }]]);
  set("K-6", { is_discontinued: false });
  await ok();
  expect([names()[0], undos()]).toEqual(["糸1", []]);
  pick(5);
  press("廃番");
  took();
  set("K-6", { is_discontinued: true });
  await ok();
  type($("q"), "紐");
  expect(names()).toEqual(["紐4", "紐5", "紐7"]);
});
it("UI-WRITE-D8: 新しい 5 商品だけに残り、同じ商品は後の 1 つだけ", async () => {
  await open();
  for (const [k, key] of ["K-1", "K-2", "K-3", "K-4", "K-5", "K-6"].entries()) {
    pick(k);
    job("売価を変える", "900");
    expect(took()).toEqual([price(key, 900)]);
    set(key, { selling_price: 900 });
    await ok({ warnings: [] });
  }
  expect(undos()).toEqual([1, 2, 3, 4, 5]);
  job("売価を変える", "950");
  expect(took()).toEqual([price("K-6", 950)]);
  set("K-6", { selling_price: 950 });
  await ok({ warnings: [] });
  press("取り消す");
  expect(took()).toEqual([price("K-6", 900)]);
  set("K-6", { selling_price: 900 });
  await ok({ warnings: [] });
  expect(undos()).toEqual([1, 2, 3, 4]);
});
it("UI-WRITE-D1・D7・D8: 取り消すを続けて押しても、ほかの商品は戻らない。打っている途中の字は残り、全部選ばれる", async () => {
  await open();
  for (const [k, key] of [
    [0, "K-1"],
    [1, "K-2"],
  ] as const) {
    pick(k);
    job("売価を変える", "900");
    took();
    set(key, { selling_price: 900 });
    await ok({ warnings: [] });
  }
  pick(3);
  press("廃棄・破損");
  type(box(), "2");
  back(0);
  expect(took()).toEqual([price("K-1", 500)]);
  back(1, 100); // 待つ間は届かない
  set("K-1", { selling_price: 500 });
  await ok({ warnings: [] });
  back(1, 100);
  expect(took()).toEqual([]);
  expect([box()?.value, said(), undos()]).toEqual(["2", "−2m紐4", [1]]);
  expect(document.activeElement).toBe(box());
  // 焦点が「取り消す」へ移ってから欄へ戻る。続けて打てば置き換わる
  rows()[1].querySelector<HTMLElement>("[data-un]")?.focus();
  back(1);
  took();
  set("K-2", { selling_price: 510 });
  await ok({ warnings: [] });
  expect(box()?.value).toBe("2");
  type(box(), "5");
  expect([box()?.value, undos()]).toEqual(["5", []]);
});
it("UI-WRITE-D3・D8: 断られたら欄の下に訳。取り消しが断られたら、その商品の面に訳を出し、値も取り消すも残る", async () => {
  await open();
  pick(0);
  job("在庫数を直す", "9");
  took();
  await no(denied);
  expect([why(), box()?.value, row(0)[0]]).toEqual(["断る訳", "9", "3玉"]);
  click($("ggo"));
  took();
  set("K-1", { stock_quantity: 9 });
  await ok({ id: 1, stock: 9 });
  pick(3);
  back(0);
  took();
  await no(denied);
  expect([head(), why(), row(0)[0], undos()]).toEqual(["糸1", "断る訳", "3玉→9玉", [0]]);
});
it("UI-WRITE-D7・REQ-205: 日をまたいで、もう一度保存しても、打った日のまま送る", async () => {
  await open();
  pick(0);
  job("在庫数を直す", "9");
  const first = took();
  await no(broken);
  vi.setSystemTime(new Date(2026, 11, 27, 9));
  click($("lostdo"));
  expect(took()).toEqual(first);
  await no(denied);
  expect([why(), box()?.value]).toEqual(["断る訳", "9"]);
});
it("UI-WRITE-D7・REQ-204: 廃棄も、日をまたいで、もう一度保存しても、打った日のまま送る", async () => {
  await open();
  pick(0);
  job("廃棄・破損", "1");
  const first = took();
  await no(broken);
  vi.setSystemTime(new Date(2026, 11, 27, 9));
  click($("lostdo"));
  expect(took()).toEqual(first);
  await no(broken);
});
it("UI-WRITE-D8: ほかから値が替わると、取り消すが消える。範囲の在庫は、多いほうまで廃棄できる", async () => {
  await open();
  pick(0);
  job("売価を変える", "700");
  took();
  set("K-1", { selling_price: 700 });
  await ok({ warnings: [] });
  const { items, saveItem } = await import("../data/goods");
  saveItem(items[0], { price: 800 });
  pick(2);
  expect(undos()).toEqual([]);
  press("廃棄・破損");
  type(box(), "6");
  expect(why()).toBe("在庫より多い");
  retype(box(), "5");
  expect(why()).toBe("");
});
it("UI-WRITE-D1・D8: 右の面のボタンの 2 回目は、替わった中身に当たらない。目次へ移って戻っても、取り消すは残る", async () => {
  await open();
  pick(0);
  press("廃番");
  took();
  set("K-1", { is_discontinued: true });
  await ok();
  press("廃番", 100);
  press("廃棄・破損", 100);
  expect([took(), box()]).toEqual([[], null]);
  press("取り消す", 600);
  expect(took()).toEqual([["set_discontinued", { productCode: "K-1", discontinued: false }]]);
  set("K-1", { is_discontinued: false });
  await ok();
  job("売価を変える", "700");
  took();
  set("K-1", { selling_price: 700 });
  await ok({ warnings: [] });
  const nav = (t: string) => {
    click([...document.querySelectorAll("nav button")].find((b) => text(b) === t));
  };
  press("廃番");
  took();
  set("K-1", { is_discontinued: true });
  await ok();
  expect(names()).toHaveLength(7);
  nav("取引先");
  await settle(); // 仕入れの件数を読み直す
  nav("商品");
  expect([names().length, undos()]).toEqual([6, []]); // 先頭の 1 行は、入り直すと消える
  $("ngone").value = "all";
  $("ngone").dispatchEvent(new Event("change", { bubbles: true }));
  expect(undos()).toEqual([0]);
});
it.each([broken, new Error("届かない")])(
  "UI-WRITE-D7: 書けた後に読めなければ、画面で計算せず、窓を読み直す: %o",
  async (e) => {
    await open();
    const reload = vi.spyOn(window.location, "reload").mockImplementation(() => undefined);
    unread = e;
    pick(3);
    job("廃棄・破損", "1");
    took();
    expect(reload).not.toHaveBeenCalled();
    await ok({ record_id: 1 });
    // 読み直すまで、前の値のまま、何も受けない。失敗とも書けたとも言わない
    expect(reload).toHaveBeenCalledTimes(1);
    expect([row(3)[0], $("lost").hidden, said()]).toEqual(["12.5m", true, "−1m紐4"]);
    click($("ggo"));
    expect(took()).toEqual([]);
  },
);
it("UI-WRITE-D7・D8: 書けた後の在庫は、画面の引き算でなく、裏側の値。取り消した後も同じ", async () => {
  await open();
  pick(0);
  job("在庫数を直す", "9");
  took();
  set("K-1", { stock_quantity: 8 }); // 待つ間に 1 玉売れた
  await ok({ id: 1, stock: 9 });
  expect([row(0)[0], big(), said()]).toEqual(["3玉→8玉", "前3→後8玉", "糸1は、8玉になりました。"]);
  press("取り消す");
  took();
  set("K-1", { stock_quantity: 2 });
  await ok();
  expect([row(0), big(), said()]).toEqual([
    ["2玉", "500円", ""],
    "2玉",
    "糸1は、2玉に戻りました。",
  ]);
  job("廃棄・破損", "1");
  took();
  set("K-1", { stock_quantity: 1 });
  await ok({ record_id: 5 });
  press("取り消す");
  took();
  set("K-1", { stock_quantity: 7 });
  await ok({ stock_warnings: [] });
  expect([row(0)[0], big(), said()]).toEqual(["7玉", "7玉", "糸1は、7玉に戻りました。"]);
});
it("UI-WRITE-D8: もう取り消してあって断られたら、訳を出し、今の値にする", async () => {
  await open();
  pick(0);
  job("廃棄・破損", "1");
  took();
  set("K-1", { stock_quantity: 2 });
  await ok({ record_id: 5 });
  press("取り消す");
  took();
  set("K-1", { stock_quantity: 3 }); // 取り消しは済んでいて、返事だけが届いていなかった
  await no(broken);
  click($("lostdo"));
  took();
  await no(denied);
  const now = ["断る訳", ["3玉", "500円", ""], "3玉", true, "7商品"];
  expect([why(), row(0), big(), $("lost").hidden, said()]).toEqual(now);
});
/** 数の欄が受ける字と、断る字（SPEC-UNIT-D3、UI-WRITE-D7）。送る整数か、断る訳 */
const INT = "0から9の数字だけで打つ";
const DEC = "0.01mまでの数で打つ";
const BIG = "数が大きすぎる";
const READS: [typed: string, whole: number | string, m: number | string, yen: number | string][] = [
  // 打つ字、玉、m（送るのは cm）、売価
  ["17", 17, 1700, 17],
  [" １７ ", 17, 1700, 17],
  ["007", 7, 700, 7],
  ["９．５", INT, 950, INT],
  ["1.5", INT, 150, INT],
  ["0.29", INT, 29, INT],
  ["1.234", INT, DEC, INT],
  ["1.", INT, DEC, INT],
  [".5", INT, DEC, INT],
  ["1e2", INT, DEC, INT],
  ["-1", INT, DEC, INT],
  ["1,000", INT, DEC, INT],
  ["1²", INT, DEC, INT],
  ["①", INT, DEC, INT],
  ["2玉", INT, DEC, INT],
  ["9999", 9999, 999900, 9999],
  ["9999.01", INT, BIG, INT],
  ["10000", BIG, BIG, 10000],
  ["999999", BIG, BIG, 999999],
  ["1000000", BIG, BIG, BIG],
  ["9999999", BIG, BIG, BIG],
  ["00000017", BIG, BIG, BIG],
  ["49012347", BIG, BIG, BIG],
  ["4901234567894", BIG, BIG, BIG],
  ["", "", "", ""],
];
it("UI-WRITE-D7・SPEC-UNIT-D3: 数の欄は、受ける字だけを数にし、ほかは訳を出して送らない", async () => {
  await open();
  const { items, saveItem } = await import("../data/goods");
  for (const k of [0, 3]) saveItem(items[k], { base: 60_000_000 }); // 在庫より多い、では断らない
  const sends = {
    save_stock_count: "count_value",
    create_disposal: "quantity",
    update_product: "selling_price",
  };
  for (const [v, whole, m, yen] of READS)
    for (const [k, what, want] of [
      [0, "在庫数を直す", whole],
      [0, "廃棄・破損", whole],
      [3, "在庫数を直す", m],
      [3, "廃棄・破損", m],
      [0, "売価を変える", yen],
    ] as const) {
      pick(k);
      press(what);
      type(box(), v);
      if (!v) expect([k, what, why()]).toEqual([k, what, ""]); // 空にした直後は、訳を出さない
      // 読取り機は、番号の後に Enter を打つ
      box()?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      const refused = typeof want === "string";
      expect([v, k, what, why(), $("ggo").hidden]).toEqual([
        v,
        k,
        what,
        refused ? want || "数を打つ" : "",
        refused,
      ]);
      click($("ggo"));
      const got = took().map(([cmd, a]) =>
        Number(
          new RegExp(`"${sends[cmd as keyof typeof sends]}":(\\d+)`).exec(JSON.stringify(a))?.[1],
        ),
      );
      expect([v, k, what, got]).toEqual([v, k, what, refused ? [] : [want]]);
      if (!refused) await no(denied);
    }
});
it("UI-WRITE-D7: −＋ と上下の矢印も、同じ読み方。受けない字は、動かさない", async () => {
  await open();
  const { items, saveItem } = await import("../data/goods");
  for (const k of [0, 3]) saveItem(items[k], { base: 60_000_000 });
  const ways: Record<string, (n: number) => void> = {
    矢印: (n) =>
      box()?.dispatchEvent(
        new KeyboardEvent("keydown", { key: n > 0 ? "ArrowUp" : "ArrowDown", bubbles: true }),
      ),
    ボタン: (n) => {
      click($("gpane").querySelector(`[data-step="${n}"]`));
    },
  };
  for (const [way, step] of Object.entries(ways)) {
    for (const [v, whole, m] of READS)
      for (const [k, unit, want] of [
        [0, 1, whole],
        [3, 0.1, m],
      ] as const)
        for (const n of [1, -1]) {
          pick(k);
          press("在庫数を直す");
          type(box(), v);
          step(n);
          const now = typeof want === "number" ? (k ? want / 100 : want) : 0;
          const after =
            want && typeof want === "string"
              ? v
              : String(Math.max(0, +(now + n * unit).toFixed(2)));
          expect([way, k, v, n, box()?.value]).toEqual([way, k, v, n, after]);
          if (want && typeof want === "string")
            expect([why(), $("ggo").hidden]).toEqual([want, true]);
        }
    // 上限を越えたら、そこで訳が出る。打ち直すまで動かない
    pick(0);
    press("在庫数を直す");
    type(box(), "9998");
    for (const [v, says] of [
      ["9999", ""],
      ["10000", BIG],
      ["10000", BIG],
    ]) {
      step(1);
      expect([way, box()?.value, why()]).toEqual([way, v, says]);
    }
  }
});
it("UI-WRITE-D11 の 4: 取り消しを断られた後の、商品の読取りだけが残っていれば、× は待たずに閉じる", async () => {
  await open();
  const { shut } = await import("../start");
  pick(0);
  job("廃棄・破損", "1");
  took();
  await ok({ record_id: 5 });
  press("取り消す");
  took();
  unread = "hold";
  await no(denied);
  const bye = vi.fn();
  shut(bye);
  expect(bye).toHaveBeenCalledTimes(1);
});
it("UI-WRITE-D8: 同じ商品を取り消して在庫が減ったら、残した字の下に訳を出す", async () => {
  await open();
  pick(0);
  job("在庫数を直す", "20");
  took();
  set("K-1", { stock_quantity: 20 });
  await ok({ id: 1, stock: 20 });
  press("廃棄・破損");
  type(box(), "15");
  expect(did()).toBe(""); // 打っている間は、右の面に出さない
  back(0);
  took();
  set("K-1", { stock_quantity: 3 });
  await ok();
  expect([box()?.value, why(), $("ggo").hidden]).toEqual(["15", "在庫より多い", true]);
  // 開いた時と同じ数でも、打ち直して断られたら、残す
  press("やめる");
  job("在庫数を直す", "9");
  took();
  set("K-1", { stock_quantity: 9 });
  await ok({ id: 2, stock: 9 });
  press("在庫数を直す");
  type(box(), "7");
  back(0);
  took();
  set("K-1", { stock_quantity: 3 });
  await ok();
  expect([box()?.value, big()]).toEqual(["7", "今の在庫3→直した後7玉"]);
  retype(box(), "9");
  click($("ggo"));
  took();
  await no(denied);
  expect([box()?.value, why(), $("ggo").hidden]).toEqual(["9", "断る訳", false]);
});
it("UI-WRITE-D7: 絞り込みを開いて閉じても、打った字と訳は残り、見えない数は決められない", async () => {
  await open();
  pick(0);
  for (const [what, v, says] of [
    ["売価を変える", "700", ""],
    ["在庫数を直す", "9", ""],
    ["在庫数を直す", "", ""],
    ["廃棄・破損", "4", "在庫より多い"],
  ]) {
    press(what);
    type(box(), v);
    const was = [v, why(), $("ggo").hidden, said()];
    expect([was[1], was[2]]).toEqual([says, !v || !!says]);
    click($("nopen"));
    click($("nclose"));
    expect([box()?.value, why(), $("ggo").hidden, said()]).toEqual(was);
    // 絞り直しても、同じ商品を見ている間は同じ
    $("gsort").value = "low";
    $("gsort").dispatchEvent(new Event("change", { bubbles: true }));
    expect([box()?.value, why(), $("ggo").hidden]).toEqual(was.slice(0, 3));
    press("やめる");
  }
  press("売価を変える");
  expect([box()?.value, $("ggo").hidden]).toEqual(["", true]); // やめたら、前の字は残らない
});
const arrow = (k: "ArrowDown" | "ArrowUp") => {
  $("q").dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true }));
};
it("UI-READ-D7・UI-WRITE-D8: 上下の矢印は、先頭に出した 1 行も飛ばさない", async () => {
  await open();
  pick(5);
  press("廃番");
  took();
  set("K-6", { is_discontinued: true });
  await ok();
  pick(1);
  arrow("ArrowUp");
  expect([names()[0], head()]).toEqual(["紐6", "紐6廃番"]);
  arrow("ArrowUp");
  expect(head()).toBe("紐6廃番");
  for (const at of ["3玉", "8玉"]) {
    arrow("ArrowDown");
    expect([head(), big()]).toEqual(["糸1", at]);
  }
});
it("UI-WRITE-D1・UI-READ-D7: 絞り込みで外れた商品を続けて押しても、2 回目は、替わった中身のボタンに当たらない", async () => {
  set("K-6", { jan_code: "49012347" });
  await open();
  $("nstock").value = "zero";
  $("nstock").dispatchEvent(new Event("change", { bubbles: true }));
  type($("q"), "49012347");
  expect(head()).toBe("絞り込みで外れています");
  click($("gpane").querySelector("[data-act=unhide]"));
  expect(head()).toBe("紐6");
  press("廃番", 100);
  press("売価を変える", 100);
  expect([took(), box()]).toEqual([[], null]);
  press("廃番", 600);
  expect(took()).toEqual([["set_discontinued", { productCode: "K-6", discontinued: true }]]);
});
it("UI-READ-D7・UI-WRITE-D7: 打ちかけの数が残っている間は、絞り込みを開いていても、矢印で動かない。行を押せば移る", async () => {
  await open();
  for (const [what, v] of [
    ["売価を変える", "700"],
    ["在庫数を直す", "1.5"], // 数にならない字も、打ちかけ
    ["在庫数を直す", ""], // 消したのも、打ちかけ
    ["廃棄・破損", "4"],
  ]) {
    pick(1);
    press(what);
    // まだ打っていなければ、欄が隠れると動く
    click($("nopen"));
    arrow("ArrowDown");
    expect([what, head(), box()]).toEqual([what, "糸3", null]);
    pick(1);
    press(what);
    type(box(), v);
    click($("nopen"));
    for (const k of ["ArrowDown", "ArrowUp"] as const) arrow(k);
    click($("nclose"));
    expect([what, head(), box()?.value]).toEqual([what, "糸1", v]);
    click($("nopen"));
    pick(2);
    expect([what, head(), box()]).toEqual([what, "糸3", null]);
  }
});
it("UI-WRITE-D8: 取り消して一覧から外れた商品の代わりに、ほかの行を青くしない", async () => {
  await open();
  pick(4);
  job("在庫数を直す", "0");
  took();
  set("K-5", { stock_quantity: 0 });
  await ok({ id: 1, stock: 0 });
  const { items, saveItem } = await import("../data/goods");
  saveItem(items[6], { base: 0 });
  $("nstock").value = "zero";
  $("nstock").dispatchEvent(new Event("change", { bubbles: true }));
  expect(names()).toEqual(["紐5", "紐7"]);
  const lit: string[] = [];
  Element.prototype.animate = function (this: Element) {
    if (this.closest("#list")) lit.push(text(this));
    return {} as Animation;
  };
  back(0);
  took();
  set("K-5", { stock_quantity: 3 });
  await ok();
  expect([names(), lit]).toEqual([["紐7"], []]);
});
const filter = () => {
  click($("nopen"));
};
it("UI-WRITE-D7・D8: 打っていない欄は、取り消した後の在庫で開き直す。前の数を、打たずに決められない", async () => {
  await open();
  for (const [hide, typed] of [
    [false, false],
    [true, false],
    [true, true],
  ]) {
    pick(0);
    job("在庫数を直す", "9");
    took();
    set("K-1", { stock_quantity: 9 });
    await ok({ id: 1, stock: 9 });
    press("在庫数を直す");
    expect(box()?.value).toBe("9");
    if (typed) for (const v of ["7", "9"]) retype(box(), v);
    if (hide) filter();
    back(0);
    took();
    set("K-1", { stock_quantity: 3 });
    await ok();
    if (hide) filter();
    if (typed) {
      // 打って、開いた時の数に戻したのは、打った数。残って、決められる（c2664）
      expect([box()?.value, big(), $("ggo").hidden, why()]).toEqual([
        "9",
        "今の在庫3→直した後9玉",
        false,
        "",
      ]);
      click($("gpane").querySelector('[data-step="1"]'));
      expect([box()?.value, big()]).toEqual(["10", "今の在庫3→直した後10玉"]);
      press("やめる");
      continue;
    }
    expect([hide, box()?.value, big(), $("ggo").hidden, why()]).toEqual([
      hide,
      "3",
      "3玉",
      true,
      "",
    ]);
    // −＋ も、今の在庫から動く
    click($("gpane").querySelector('[data-step="1"]'));
    expect([box()?.value, big(), $("ggo").hidden]).toEqual(["4", "今の在庫3→直した後4玉", false]);
    press("やめる");
  }
});
it("UI-WRITE-D7: 絞り込みを開いている間は、見えない売価や数を決めるボタンを出さない。閉じれば決められる", async () => {
  await open();
  for (const [k, what, v] of [
    [0, "売価を変える", "700"],
    [2, "売価を変える", "750"], // 在庫が範囲の商品
    [2, "在庫数を直す", "12"],
    [0, "廃棄・破損", "1"],
  ] as const) {
    pick(k);
    press(what);
    type(box(), v);
    filter();
    expect([what, $("ggo").hidden, said()]).toEqual([what, true, "7商品"]);
    click($("ggo"));
    expect(took()).toEqual([]);
    filter();
    expect([what, $("ggo").hidden, box()?.value]).toEqual([what, false, v]);
  }
});
it("UI-WRITE-D1・D8: 絞り込みの間に取り消しを断られたら、絞り込みを閉じて訳を見せる。続けて押しても、替わった面のボタンに当たらない", async () => {
  await open();
  pick(0);
  job("廃棄・破損", "1");
  took();
  set("K-1", { stock_quantity: 2 });
  await ok({ record_id: 5 });
  for (const hide of [true, false]) {
    pick(3);
    press("在庫数を直す"); // 別の商品を打っている途中
    type(box(), "2");
    if (hide) filter();
    back(0);
    took();
    await no(denied);
    expect([hide, $("gpane").hidden, $("npane").hidden, head(), why(), box()]).toEqual([
      hide,
      false,
      true,
      "糸1",
      "断る訳",
      null,
    ]);
    press("廃番", 100);
    expect([took(), why()]).toEqual([[], "断る訳"]);
  }
  press("廃番", 600);
  expect(took()).toEqual([["set_discontinued", { productCode: "K-1", discontinued: true }]]);
  await no(denied);
});
it("UI-WRITE-D1・D3: 打った数を断られた後も、続けて押した 1 回は受けない。打った字と訳は残る", async () => {
  await open();
  pick(0);
  job("在庫数を直す", "9");
  took();
  await no(denied);
  press("やめる", 100);
  expect([box()?.value, why(), $("ggo").hidden]).toEqual(["9", "断る訳", false]);
  press("やめる", 600);
  expect(box()).toBeNull();
});
it("UI-WRITE-D1: 右の面が替わった直後の続け押しは、−＋ にも届かない", async () => {
  await open();
  pick(0);
  press("在庫数を直す");
  const plus = () => $("gpane").querySelector('[data-step="1"]');
  click(plus(), 100);
  expect([box()?.value, $("ggo").hidden]).toEqual(["3", true]);
  click(plus(), 100, 0); // キーボードは待たせない
  expect(box()?.value).toBe("4");
  click(plus(), 600);
  expect(box()?.value).toBe("5");
});
it("UI-WRITE-D7・REQ-204: 範囲の在庫の廃棄は、引いた後を 1 つの数で言わない。今の範囲と、捨てる数だけを出す", async () => {
  await open();
  pick(2);
  press("廃棄・破損");
  type(box(), "5");
  expect([big(), said(), $("ggo").hidden]).toEqual(["3〜5玉", "−5点糸3", false]);
  press("やめる");
  // 数え直しは、差が決まらないので出さない。売価の差は決まる
  press("在庫数を直す");
  type(box(), "5");
  expect([big(), said()]).toEqual(["今の在庫3〜5→直した後5玉", "糸3"]);
  press("やめる");
  press("売価を変える");
  type(box(), "700");
  expect(said()).toBe("＋200円糸3");
});
it("UI-WRITE-D7: 廃棄に 0 を打ったら、在庫より多いとは言わない", async () => {
  await open();
  pick(0);
  press("廃棄・破損");
  for (const [v, says] of [
    ["0", "数を打つ"],
    ["4", "在庫より多い"],
    ["3", ""],
  ]) {
    retype(box(), v);
    expect([v, why(), $("ggo").hidden]).toEqual([v, says, !!says]);
  }
});
it("UI-WRITE-D1・UI-READ-D7: 同じ番号の 2 つが絞り込みで外れているとき、片方を素早く 2 回押しても、押した商品が出るだけ", async () => {
  for (const k of ["K-5", "K-6"]) set(k, { jan_code: "49012347" });
  await open();
  $("nstock").value = "zero";
  $("nstock").dispatchEvent(new Event("change", { bubbles: true }));
  type($("q"), "49012347");
  const at = $("gpane").querySelectorAll("[data-act=unhide]")[1];
  click(at);
  const now = [...$("gpane").querySelectorAll("button")];
  expect([head(), now.length > 0, now.includes(at as HTMLButtonElement)]).toEqual([
    "紐6",
    true,
    false,
  ]);
  // 2 回目が、替わった面のどのボタンに当たっても、何も起きない
  for (const b of now) click(b, 10, 2);
  expect([head(), took(), box(), undos()]).toEqual(["紐6", [], null, []]);
});

// 直しの確かめ（c2648）
it("UI-WRITE-D7・REQ-205: 「在庫数を直す」の欄は、今の数を選んで開く。打った数が、前の数の後ろにつながらない", async () => {
  await open();
  const sentAs = (n: number) => [
    "save_stock_count",
    { request: { product_code: "K-2", count_value: n, business_date: "2026-12-26" } },
  ];
  pick(1);
  job("在庫数を直す", "12");
  expect(took()).toEqual([sentAs(12)]);
  set("K-2", { stock_quantity: 12 });
  await ok({ id: 1, stock: 12 });
  // 打たないまま取り消すと、戻った数で開き直す。その数も選んである
  press("在庫数を直す");
  back(1);
  took();
  set("K-2", { stock_quantity: 8 });
  await ok();
  expect(box()?.value).toBe("8");
  type(box(), "12");
  expect([box()?.value, big()]).toEqual(["12", "今の在庫8→直した後12玉"]);
  // 続けて打つ字は、後ろに入る。打ちかけは、選び直さない
  type(box(), "0");
  expect(box()?.value).toBe("120");
  press("やめる");
  // 焦点が外れている間に開き直した欄も、押して入れば、選んである
  const reopen: Record<string, () => void> = {
    閉じる: () => {
      filter();
      click($("nclose"));
    },
    探す: () => {
      type($("q"), "糸");
    },
  };
  for (const [how, go] of Object.entries(reopen)) {
    press("在庫数を直す");
    go();
    type(box(), "12");
    expect([how, box()?.value]).toEqual([how, "12"]);
    press("やめる");
  }
});
it("UI-WRITE-D7: 数の欄をマウスで押すと、中の数を全部選ぶ。もう 1 度押すか、打った後に押せば、字の間に入る", async () => {
  await open();
  pick(1);
  for (const [what, was] of [
    ["在庫数を直す", "8"],
    ["廃棄・破損", ""],
    ["売価を変える", ""],
  ]) {
    press(what);
    const e = box();
    if (!e) throw new Error("打つ欄が無い");
    expect([what, e.value]).toEqual([what, was]);
    poke(e); // 開いた欄を、そのまま押す
    type(e, "12");
    expect([what, e.value]).toEqual([what, "12"]);
    poke(e, 1); // 打っている途中に押せば、字の間に入る
    type(e, "3");
    expect([what, e.value]).toEqual([what, "132"]);
    // ほかの所から戻って押すと、また全部選ぶ
    $("q").focus();
    poke(e, 0);
    type(e, "45");
    expect([what, e.value]).toEqual([what, "45"]);
    $("q").focus();
    for (const at of [0, 1]) poke(e, at);
    type(e, "6");
    expect([what, e.value]).toEqual([what, "465"]);
    press("やめる");
    // 開いてすぐ打った字を押しても、選び直さない
    press(what);
    type(box(), "12");
    poke(box() ?? e, 1);
    type(box(), "3");
    expect([what, box()?.value]).toEqual([what, "132"]);
    press("やめる");
  }
});
it("UI-WRITE-D7・D8、UI-READ-D2: 取り消して一覧から外れた商品には、同じ名の商品だけが見えている間、書かせない", async () => {
  set("K-2", { stock_quantity: 3 }); // K-1 と、名もメーカーも在庫も同じ
  await open();
  pick(0);
  job("売価を変える", "600");
  took();
  set("K-1", { selling_price: 600 });
  await ok({ warnings: [] });
  type($("nmin"), "510");
  expect(names().slice(0, 2)).toEqual(["糸1", "糸1"]);
  press("在庫数を直す");
  type(box(), "7");
  filter();
  back(0);
  took();
  set("K-1", { selling_price: 500 });
  await ok({ warnings: [] });
  filter();
  expect([names(), row(0)[1], rows().filter((r) => r.matches(".cur")).length]).toEqual([
    ["糸1"],
    "510円",
    0,
  ]);
  // 打った字は残すが、決めるボタンは出さない。やめても、変えるボタンが無い
  expect([box()?.value, $("ggo").hidden, said()]).toEqual(["7", true, "糸1を500円に戻しました。"]);
  box()?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  click($("ggo"));
  expect(took()).toEqual([]);
  press("やめる");
  const buttons = () => [...$("gpane").querySelectorAll("button")].map(text);
  expect([head(), buttons()]).toEqual(["糸1", []]);
  // 一覧に戻れば、また書ける
  retype($("nmin"), "");
  expect([buttons().includes("売価を変える"), rows()[0].matches(".cur")]).toEqual([true, true]);
});
it("UI-WRITE-D8: 先頭に残した商品が、別の商品の取り消しで一覧から消えたら、その商品には書かせない。打ちかけは残る", async () => {
  await open();
  pick(4);
  job("売価を変える", "700");
  took();
  set("K-5", { selling_price: 700 });
  await ok({ warnings: [] });
  pick(0);
  press("廃番");
  took();
  set("K-1", { is_discontinued: true });
  await ok();
  expect([names()[0], did()]).toEqual(["糸1", "✓ 廃番 しない → する取り消す"]);
  press("廃棄・破損");
  type(box(), "1");
  back(4);
  took();
  set("K-5", { selling_price: 500 });
  await ok({ warnings: [] });
  expect([names().length, head(), box()?.value, $("ggo").hidden]).toEqual([
    6,
    "糸1廃番",
    "1",
    true,
  ]);
  press("やめる");
  expect([did(), $("gpane").querySelectorAll("button").length]).toEqual(["", 0]);
  // 廃番も出せば、また書ける
  const gone = (v: string) => {
    $("ngone").value = v;
    $("ngone").dispatchEvent(new Event("change", { bubbles: true }));
  };
  gone("all");
  expect(did()).toBe("✓ 廃番 しない → する取り消す");
  // 取り消して一覧から外れたまま Enter を押せば、一覧から選び直す
  gone("only");
  press("取り消す");
  took();
  set("K-1", { is_discontinued: false });
  await ok();
  expect([head(), $("gpane").querySelectorAll("button").length]).toEqual(["糸1", 0]);
  $("q").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  expect(head()).toBe("合う商品はありません");
});
it("UI-WRITE-D7: 日本語の変換中の上下の矢印では、数が動かない", async () => {
  await open();
  pick(0);
  press("在庫数を直す");
  type(box(), "７");
  for (const isComposing of [true, false]) {
    const e = new KeyboardEvent("keydown", {
      key: "ArrowDown",
      bubbles: true,
      cancelable: true,
      isComposing,
    });
    box()?.dispatchEvent(e);
    expect([box()?.value, e.defaultPrevented]).toEqual(isComposing ? ["７", false] : ["6", true]);
  }
});
it("UI-READ-D7: 丸付きの数字を含む品名は、番号とみなさない。全角の数字・空白・ハイフンは、番号のまま", async () => {
  set("K-5", { name: "④9012347" });
  set("K-6", { jan_code: "49012347" });
  await open();
  const enter = () =>
    $("q").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  for (const [v, name] of [
    ["④9012347", "④9012347"],
    ["４９０１２３４７", "紐6"],
    ["4901-2347", "紐6"],
    ["４９０１　２３４７", "紐6"],
    ["４９０１－２３４７", "紐6"],
    ["紐49012347", "合う商品はありません"],
    ["4901-2348", "この番号の商品は、登録されていません"],
  ]) {
    pick(names().indexOf("紐6")); // 同じ数字の番号の商品を、先に選んである
    retype($("q"), v);
    enter();
    expect([v, head(), names().includes(name)]).toEqual([v, name, /紐6|④/.test(name)]);
    if (v.startsWith("④")) expect(names()).toEqual([v]);
    retype($("q"), "");
  }
});
it("UI-READ-D7: 数字で終わらない字は、番号とみなさない。品名の始まりを打っても、別の商品に決まらない", async () => {
  set("K-5", { name: "49012347-白" });
  set("K-6", { jan_code: "49012347" });
  await open();
  for (const v of ["49012347-", "49012347"]) {
    retype($("q"), v);
    $("q").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect([v, head()]).toEqual([v, v.endsWith("-") ? "49012347-白" : "紐6"]);
  }
});
it("UI-WRITE-D1: 絞り込みの「閉じる」を続けて押しても、2 回目は、現れた面のボタンに当たらない", async () => {
  await open();
  pick(1);
  press("在庫数を直す");
  type(box(), "12");
  filter();
  click($("nclose"));
  click($("gpane").querySelector('[data-step="1"]'), 100, 2);
  expect(box()?.value).toBe("12");
  press("やめる", 600);
  filter();
  click($("nclose"));
  press("廃番", 100);
  expect(took()).toEqual([]);
  // 左の「絞り込み・並び」で閉じたら、すぐ受ける
  filter();
  filter();
  press("廃番", 100);
  expect(took()).toHaveLength(1);
  await no(denied);
});
it("UI-WRITE-D7・UI-READ-D7: 探す欄の Enter で絞り込みを閉じても、同じ商品なら、打った字と訳が残る", async () => {
  set("K-1", { jan_code: "49012347" });
  await open();
  const enter = () =>
    $("q").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  for (const [q, what, v, says] of [
    ["", "在庫数を直す", "7", ""],
    ["49012347", "廃棄・破損", "4", "在庫より多い"],
  ]) {
    retype($("q"), q);
    pick(0);
    press(what);
    type(box(), v);
    filter();
    enter();
    expect([$("npane").hidden, head(), box()?.value, why()]).toEqual([true, "糸1", v, says]);
  }
  // 直して先頭に出した商品も、選んだまま
  retype($("q"), "");
  pick(5);
  press("廃番");
  took();
  set("K-6", { is_discontinued: true });
  await ok();
  expect(text($("gpane"))).toContain("売価を変える"); // 先頭の 1 行も、一覧に在る
  press("売価を変える");
  type(box(), "700");
  enter();
  expect([head(), box()?.value]).toEqual(["紐6廃番", "700"]);
  // 商品が替わるときは、残さない
  retype($("q"), "49012347");
  enter();
  expect([head(), box()]).toEqual(["糸1", null]);
});
it("UI-WRITE-D8: 同じ商品の取り消しを断られても、打ちかけた字は残る。打っていない欄は、今の在庫で開き直す", async () => {
  await open();
  pick(0);
  job("在庫数を直す", "9");
  took();
  set("K-1", { stock_quantity: 9 });
  await ok({ id: 1, stock: 9 });
  press("売価を変える");
  type(box(), "780");
  back(0);
  took();
  await no(denied);
  expect([head(), box()?.value, why(), $("ggo").hidden, undos()]).toEqual([
    "糸1",
    "780",
    "断る訳",
    false,
    [0],
  ]);
  expect(document.activeElement === box()).toBe(true);
  // 残した字に、今の在庫に合わない訳が在れば、それも出る
  press("やめる");
  press("廃棄・破損");
  type(box(), "5");
  back(0);
  took();
  set("K-1", { stock_quantity: 3 });
  await no(denied);
  const says = () => [...$("gpane").querySelectorAll("[role=alert]")].map(text);
  expect([box()?.value, says(), undos()]).toEqual(["5", ["断る訳", "在庫より多い"], []]);
  // 次に、ほかの商品を取り消せたら、前の訳は残らない
  pick(4);
  job("売価を変える", "700");
  took();
  set("K-5", { selling_price: 700 });
  await ok({ warnings: [] });
  pick(0);
  job("在庫数を直す", "9");
  took();
  set("K-1", { stock_quantity: 9 });
  await ok({ id: 2, stock: 9 });
  press("在庫数を直す");
  back(0);
  took();
  set("K-1", { stock_quantity: 3 });
  await no(denied);
  expect([box()?.value, big(), says(), $("ggo").hidden]).toEqual(["3", "3玉", ["断る訳"], true]);
  type(box(), "7");
  back(4);
  took();
  set("K-5", { selling_price: 500 });
  await ok({ warnings: [] });
  expect([box()?.value, why(), $("ggo").hidden]).toEqual(["7", "", false]);
});
it("UI-WRITE-D7: 在庫が範囲の商品は、売価・廃番を書いた後と取り消した後にも、数え直しを頼む", async () => {
  await open();
  pick(2);
  const ask = "棚の数を「在庫数を直す」で打ってください。";
  for (const [what, o, first, was, second] of [
    [
      "売価",
      { selling_price: 700 },
      "700円にしました。",
      { selling_price: 500 },
      "500円に戻しました。",
    ],
    [
      "廃番",
      { is_discontinued: true },
      "廃番にしました。",
      { is_discontinued: false },
      "の廃番をやめました。",
    ],
  ] as const) {
    if (what === "売価") job("売価を変える", "700");
    else press("廃番");
    took();
    set("K-3", o);
    await ok({ warnings: [] });
    expect(said()).toBe(`糸3を${first}${ask}`);
    press("取り消す");
    took();
    set("K-3", was);
    await ok({ warnings: [] });
    expect(said()).toBe(`糸3${what === "売価" ? "を" : ""}${second}${ask}`);
  }
});
it("UI-WRITE-D7: 在庫がマイナスの商品は、空の欄で開く。−＋ でも、打っても決められる", async () => {
  set("K-1", { stock_quantity: -4 });
  await open();
  pick(0);
  press("在庫数を直す");
  expect([box()?.value, big()]).toEqual(["", "-4玉"]);
  click($("gpane").querySelector('[data-step="1"]'));
  expect([box()?.value, big(), $("ggo").hidden]).toEqual(["1", "今の在庫-4→直した後1玉", false]);
  retype(box(), "0");
  click($("ggo"));
  expect(took()).toEqual([
    [
      "save_stock_count",
      { request: { product_code: "K-1", count_value: 0, business_date: "2026-12-26" } },
    ],
  ]);
  await no(denied);
});
it("UI-WRITE-D8: 一覧の「取り消す」を続けて押しても、2 回目が行に当たって、打ちかけた数を消さない", async () => {
  await open();
  pick(0);
  job("売価を変える", "700");
  took();
  set("K-1", { selling_price: 700 });
  await ok({ warnings: [] });
  pick(4);
  press("廃棄・破損");
  type(box(), "3");
  back(0);
  took();
  set("K-1", { selling_price: 500 });
  await ok({ warnings: [] });
  const cell = () => rows()[0].querySelector(".word");
  click(cell(), 150, 2);
  expect([head(), box()?.value]).toEqual(["紐5", "3"]);
  click(cell(), 600);
  expect([head(), box()]).toEqual(["糸1", null]);
  // 打っていなければ、行はすぐ選べる
  press("売価を変える");
  press("やめる");
  click(rows()[4].querySelector(".pick"), 100);
  expect(head()).toBe("紐5");
});

// 直しの確かめ（c2664）
const count = (key: string, n: number) => [
  "save_stock_count",
  { request: { product_code: key, count_value: n, business_date: "2026-12-26" } },
];
it("UI-WRITE-D7・REQ-205: 開いた時と同じ数を打ち直しても、打った数。欄を押しても選び直さず、続きの字が入る", async () => {
  set("K-1", { stock_quantity: 12 });
  await open();
  for (const [k, key, same, more, n] of [
    [1, "K-2", "8", "0", 80],
    [0, "K-1", "12", "3", 132],
  ] as const) {
    pick(k);
    press("在庫数を直す");
    type(box(), same);
    poke(box() ?? $("q"), 1);
    type(box(), more);
    click($("ggo"));
    expect(took()).toEqual([count(key, n)]);
    await no(denied);
  }
});
it("UI-WRITE-D7・D8、REQ-205: 取り消しを 2 回はさんでも、打ちかけは残る。1 回目の前の在庫と同じ数でも消えない", async () => {
  await open();
  for (const v of ["9", "8"]) {
    pick(1);
    job("売価を変える", "700");
    took();
    set("K-2", { selling_price: 700 });
    await ok({ warnings: [] });
    pick(0);
    job("在庫数を直す", "9");
    took();
    set("K-1", { stock_quantity: 9 });
    await ok({ id: 1, stock: 9 });
    press("在庫数を直す");
    type(box(), "7");
    back(0);
    took();
    set("K-1", { stock_quantity: 3 });
    await ok();
    retype(box(), v);
    expect(big()).toBe(`今の在庫3→直した後${v}玉`);
    back(1);
    took();
    set("K-2", { selling_price: 510 });
    await ok({ warnings: [] });
    expect([v, box()?.value]).toEqual([v, v]);
    click($("ggo"));
    expect(took()).toEqual([count("K-1", Number(v))]);
    await no(denied);
  }
});
it("UI-WRITE-D7・REQ-205: 上下の矢印で動かした数は、選んである。続けて打った数が、後ろにつながらない", async () => {
  await open();
  pick(1);
  press("在庫数を直す");
  box()?.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
  expect(box()?.value).toBe("9");
  type(box(), "12");
  click($("ggo"));
  expect(took()).toEqual([count("K-2", 12)]);
  await no(denied);
});

// 直しの確かめ（c2673）
/** −＋ を押す。browser は、押したボタンへ焦点を移す */
const bump = (n: number) => {
  const b = $("gpane").querySelector<HTMLElement>(`[data-step="${n}"]`);
  b?.focus();
  click(b);
};
it("UI-WRITE-D7・D8、REQ-205: 0 から減らしても数は動かず、打ったことにならない。取り消すと、今の在庫で開き直す", async () => {
  await open();
  const ways = {
    ボタン: () => {
      bump(-1);
    },
    矢印: () =>
      box()?.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true })),
  };
  for (const [way, down] of Object.entries(ways)) {
    pick(0);
    job("在庫数を直す", "0");
    took();
    set("K-1", { stock_quantity: 0 });
    await ok({ id: 1, stock: 0 });
    press("在庫数を直す");
    down();
    expect([way, box()?.value]).toEqual([way, "0"]);
    back(0);
    took();
    set("K-1", { stock_quantity: 3 });
    await ok();
    bump(1);
    click($("ggo"));
    expect([way, took()]).toEqual([way, [count("K-1", 4)]]);
    await no(denied);
  }
});
it("UI-WRITE-D7・D8、REQ-205: −＋ で動かした後に取り消しをはさんでも、続けて打った数が、後ろにつながらない", async () => {
  await open();
  for (const same of [true, false])
    for (const n of [1, -1]) {
      pick(same ? 1 : 0);
      job(same ? "在庫数を直す" : "売価を変える", same ? "9" : "700");
      took();
      set(same ? "K-2" : "K-1", same ? { stock_quantity: 9 } : { selling_price: 700 });
      await ok({ id: 1, stock: 9 });
      pick(1);
      press("在庫数を直す");
      bump(n);
      expect(document.activeElement === box()).toBe(false); // 焦点は奪わない
      back(same ? 1 : 0);
      took();
      set(same ? "K-2" : "K-1", same ? { stock_quantity: 8 } : { selling_price: 500 });
      await ok({ warnings: [] });
      type(box(), "12");
      click($("ggo"));
      expect([same, n, took()]).toEqual([same, n, [count("K-2", 12)]]);
      await no(denied);
    }
});

// 直しの確かめ（c2683）
it("UI-WRITE-D7・REQ-205: 開いた欄を 1 度押して打つと置き換わる。間をあけてもう 1 度押せば、字の間に入る。右の押しは数えない", async () => {
  set("K-1", { stock_quantity: 45 });
  await open();
  pick(0);
  for (const [says, before, v, n] of [
    ["1 度", [[2, 0]], "12", 12],
    [
      "2 度",
      [
        [2, 0],
        [1, 0],
      ],
      "3",
      435,
    ],
    [
      "右の後に 1 度",
      [
        [2, 2],
        [2, 0],
      ],
      "12",
      12,
    ],
  ] as const) {
    press("在庫数を直す");
    const e = box() ?? $("q");
    for (const [at, button] of before) poke(e, at, button);
    type(e, v);
    click($("ggo"));
    expect([says, took()]).toEqual([says, [count("K-1", n)]]);
    await no(denied);
    press("やめる");
  }
});
it("UI-WRITE-D7: 変換の途中の欄を押しても、browser の動きを止めない。変換中の字は、選び直しで消えない", async () => {
  await open();
  pick(1);
  press("在庫数を直す");
  const e = box() ?? $("q");
  e.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  e.setRangeText("１２", 0, 1, "end");
  e.dispatchEvent(new InputEvent("input", { bubbles: true, isComposing: true }));
  const down = new MouseEvent("mousedown", { bubbles: true, cancelable: true, detail: 1 });
  e.dispatchEvent(down);
  expect([down.defaultPrevented, e.value, e.selectionStart, e.selectionEnd]).toEqual([
    false,
    "１２",
    2,
    2,
  ]);
});

// 直しの確かめ（c2686）
it("UI-WRITE-D7・D8、REQ-205: 打ちかけの売価の横の「円」を押しても、続けて打った数が後ろにつながらない", async () => {
  await open();
  pick(1);
  job("在庫数を直す", "9");
  took();
  set("K-2", { stock_quantity: 9 });
  await ok({ id: 1, stock: 9 });
  pick(0);
  press("売価を変える");
  type(box(), "7");
  back(1);
  took();
  set("K-2", { stock_quantity: 8 });
  await ok();
  expect(document.activeElement === box()).toBe(true); // 取り消した後は、アプリが焦点を戻す
  mouse.pokeText($("gpane").querySelector(".ask"), "円", click);
  if (document.activeElement === box()) type(box(), "800"); // 欄に焦点が無ければ、打った字はどこにも入らない
  expect(box()?.value).toBe("7");
  // 欄そのものを押せば、置き換わる
  poke(box() ?? $("q"));
  type(box(), "800");
  click($("ggo"));
  expect(took()).toEqual([price("K-1", 800)]);
  await no(denied);
});

// 題（label）で囲んだ数の欄。この版の画面には無いので、小さい合成の欄で見る（登録の画面が使う形）
const labelled = async () => {
  const { pickAll } = await import("../shared");
  document.body.innerHTML = "<div id=root></div><input id=other>";
  flushSync(() => {
    createRoot($("root")).render(
      h("label", null, "原価（税抜）", h("input", { ...pickAll, id: "n", defaultValue: "310" })),
    );
  });
  return $("n");
};
it("UI-WRITE-D7: 打った数の欄へ、題の字を押しても、Tab でも、code でも、戻れば中の数を全部選ぶ。続けて打った数が後ろにつながらない", async () => {
  await open();
  const e = await labelled();
  const ways = {
    題: () => {
      mouse.pokeText($("root"), "原価（税抜）", click);
    },
    Tab: () => {
      e.focus();
    },
  };
  for (const [way, go] of Object.entries(ways))
    for (const v of ["", "7", "7x"]) {
      e.focus();
      e.value = v;
      e.dispatchEvent(new Event("input", { bubbles: true }));
      $("other").focus();
      go();
      expect([way, document.activeElement === e, e.value]).toEqual([way, true, v]);
      type(e, "800");
      expect([way, v, e.value]).toEqual([way, v, "800"]);
      type(e, "5"); // 打っている途中は、選び直さない
      expect([way, v, e.value]).toEqual([way, v, "8005"]);
      $("other").focus();
    }
  // 直に押した時は今までどおり。1 度目で全部選び、2 度目で字の間に入る
  poke(e, 1);
  expect([e.selectionStart, e.selectionEnd]).toEqual([0, 4]);
  poke(e, 1);
  expect([e.selectionStart, e.selectionEnd]).toEqual([1, 1]);
});
it("UI-WRITE-D7: 打っている途中に、ほかの窓へ移って戻っても、選び直さない", async () => {
  await open();
  const e = await labelled();
  poke(e);
  type(e, "12");
  // 窓が替わる時、browser は、activeElement を欄のままにして、focus の event だけを起こす
  for (const t of ["blur", "focusout", "focus", "focusin"])
    e.dispatchEvent(new FocusEvent(t, { bubbles: t.startsWith("focus") && t.length > 5 }));
  type(e, "3");
  expect(e.value).toBe("123");
});
it.each(
  (
    [
      ["売価を変える", "900"],
      ["在庫数を直す", "7"],
      ["廃棄・破損", "2"],
    ] as const
  ).flatMap(([what, n]) => ["", n, "7x"].map((v) => [what, v, v === n] as const)),
)(
  "UI-WRITE-D7・D8、REQ-205: 「%s」の欄に「%s」と打ってあれば、アプリが戻した時も全部選ぶ。ほかの窓から戻った時だけ、選び直さない",
  async (what, v, good) => {
    await open();
    for (const [k, key] of [
      [1, "K-2"],
      [4, "K-5"],
    ] as const) {
      pick(k);
      job("売価を変える", "800");
      set(key, { selling_price: 800 });
      await ok({ warnings: [] });
    }
    pick(0);
    press(what);
    const e = box() ?? $("q");
    const undo = async (k: number, key: string) => {
      back(k);
      set(key, { selling_price: 500 });
      await ok({ warnings: [] });
    };
    const ways: [way: string, go: () => unknown][] = [
      [
        "ほかの窓",
        () => {
          for (const t of ["blur", "focusout", "focus", "focusin"])
            e.dispatchEvent(new FocusEvent(t, { bubbles: t.startsWith("focus") && t.length > 5 }));
        },
      ],
      [
        "Tab",
        () => {
          $("q").focus();
          e.focus();
        },
      ],
      [
        "押す",
        () => {
          $("q").focus();
          poke(e, 0);
        },
      ],
      [
        "取り消しの後",
        () => {
          rows()[1].querySelector<HTMLElement>("[data-un]")?.focus();
          return undo(1, "K-2");
        },
      ],
      ["取り消しの後（焦点は欄のまま）", () => undo(4, "K-5")],
    ];
    // 決められるのは、読める数の時だけ
    if (good)
      ways.push([
        "断られた後",
        async () => {
          click($("ggo"));
          await no(denied);
        },
      ]);
    for (const [way, go] of ways) {
      e.focus();
      e.value = v;
      e.dispatchEvent(new Event("input", { bubbles: true }));
      e.setSelectionRange(v.length, v.length);
      await go();
      const all = way === "ほかの窓" ? v.length : 0;
      expect([way, box() === document.activeElement, e.value]).toEqual([way, true, v]);
      expect([way, e.selectionStart, e.selectionEnd]).toEqual([way, all, v.length]);
    }
    took();
  },
);
it("UI-WRITE-D7: 読めない字を打って訳が出ても、打っている途中は選び直さない", async () => {
  await open();
  for (const what of ["売価を変える", "在庫数を直す", "廃棄・破損"]) {
    pick(0);
    press(what);
    for (const v of ["7", "x", "1"]) type(box(), v);
    expect([what, box()?.value, why()]).toEqual([what, "7x1", "0から9の数字だけで打つ"]);
    press("やめる");
  }
});
