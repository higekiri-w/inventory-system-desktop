// @vitest-environment happy-dom
// 店の版を、裏側の返事だけを偽の物にして開く（D-200）
import fs from "node:fs";
import { mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ProductSearchQuery, ProductWithRelations } from "../../lib/bindings";
import { face } from "./fonts";

const product = (k: number, o: Partial<ProductWithRelations> = {}): ProductWithRelations => ({
  product_code: `P${String(k).padStart(5, "0")}`,
  jan_code: `49${String(k).padStart(11, "0")}`,
  instore_code: null,
  name: `糸 ${String(k).padStart(5, "0")}`,
  department_id: 1,
  supplier_id: 1,
  selling_price: 500 + k,
  cost_price_centi: 31050,
  tax_rate: "10",
  maker_code: null,
  stock_quantity: 3,
  stock_unit: "ball",
  is_discontinued: false,
  created_at: "",
  updated_at: "",
  department_name: "糸",
  supplier_name: "見本社",
  stock_recheck: false,
  stock_range_low: null,
  stock_range_high: null,
  ...o,
});
/** 裏側の返事。fail の番号の page か、fail の名の command だけ、断る */
function back(all: ProductWithRelations[], fail: number | string = 0) {
  const calls: string[] = [];
  const asked: ProductSearchQuery[] = []; // 商品を読む要求
  const state = { fail, waiting: "" };
  mockIPC(async (cmd, a) => {
    calls.push(cmd);
    await new Promise((done) => setTimeout(done)); // 読む間の画面が描かれるのを待つ
    state.waiting = `${text(document.body)} ${document.getElementById("bootbox")?.className ?? ""}`; // 開いた後の読取りでは、もう無い
    // eslint-disable-next-line @typescript-eslint/only-throw-error -- 引数の誤りなどは、裏側が文字で断る
    if (cmd === state.fail) throw "文字で断る";
    if (cmd === "search_products") {
      const { query } = a as { query: ProductSearchQuery };
      asked.push(query);
      const { page, per_page, is_discontinued: gone } = query;
      if (page === state.fail) {
        // eslint-disable-next-line @typescript-eslint/only-throw-error -- 裏側は CmdError をそのまま投げる
        throw { kind: "internal", message: "裏側の文", field: null, error_id: "E-1" };
      }
      const hit = all.filter((p) => gone === null || p.is_discontinued === gone);
      const items = hit.slice((page - 1) * per_page, page * per_page);
      return { items, total_count: hit.length, page, per_page };
    }
    if (cmd === "list_suppliers_with_usage")
      return [
        { id: 1, name: "見本社", default_wholesaler_id: 0 },
        { id: 2, name: "空の社", default_wholesaler_id: null },
      ];
    if (cmd === "list_wholesalers")
      return ["12-20", "11-30", null, "12-05", "12-31"].map((year_end_cutoff, id) => ({
        id,
        name: `問屋${id}`,
        year_end_cutoff,
      }));
    if (cmd === "list_backups" || cmd === "list_medium_backups") return [];
    if (cmd === "get_backup_screen_state")
      return {
        last_operation_at: null,
        restored_backup: null,
        auto_backup: true,
        backup_time: "16:00",
      };
    if (cmd === "get_auto_backup_failure") return null;
    if (cmd === "get_effective_backup_dir") return "C:\\b";
    if (cmd === "list_receiving_drafts") return [];
    if (cmd === "list_stock_history") return { items: [], total_count: 0, page: 1, per_page: 200 };
    if (cmd === "list_receivings") return { items: [], total_count: 0, page: 1, per_page: 200 };
    if (cmd === "save_receiving_draft") return 1;
    throw new Error(`呼ばないはずの command: ${cmd}`);
  });
  return { calls, asked, state };
}
const $ = (id: string) => document.getElementById(id) as HTMLInputElement;
const rows = (id: string) => [...$(id).querySelectorAll<HTMLElement>("tr")];
const click = (e?: Element | null) => {
  if (!e) throw new Error("押す所が無い");
  e.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
};
/** 入る時に読み直す画面は、読み終えるまで何も受けない */
const ready = () =>
  vi.waitFor(() => {
    if (document.querySelector("main[inert]")) throw new Error("まだ読んでいる");
  });
const nav = async (t: string) => {
  click([...document.querySelectorAll("nav button")].find((b) => b.textContent === t));
  await ready();
};
const find = (v: string) => {
  $("q").value = v;
  $("q").dispatchEvent(new Event("input", { bubbles: true }));
};
const shown = () => [...document.querySelectorAll("main")].filter((m) => !m.hidden);
const seen = (e: Element) => !e.closest("[hidden], dialog:not([open])");
const text = (e?: Element | null) => e?.textContent?.replace(/\s+/g, " ").trim() ?? "";
async function open(until = "nav") {
  await import("../../main");
  await wait(until);
}
/** 読み終えるまで。画面の file を読み込むので、混んだ所では 1 秒を超える */
const wait = (css: string) =>
  vi.waitFor(
    () => {
      if (!document.querySelector(css)) throw new Error(`まだ: ${text(document.body)}`);
    },
    { timeout: 20_000 },
  );
const key = (k: string) => {
  $("q").dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
};
/** 選んである字を、読んだ番号で置き換える（読み取り機と、貼り付けの動き） */
const paste = (v: string) => {
  const q = $("q");
  const [a, b] = [q.selectionStart ?? 0, q.selectionEnd ?? 0];
  find(q.value.slice(0, a) + v + q.value.slice(b));
  q.setSelectionRange(a + v.length, a + v.length);
};
const set = (id: string, v: string) => {
  $(id).value = v;
  $(id).dispatchEvent(new Event("change"));
};
/** 店に無い番号を読んだときの、右の面の見出し */
const UNKNOWN = "この番号の商品は、登録されていません";
/** 右の面の見出し */
const head = () => text($("gpane").querySelector("h2"));
const names = () => rows("list").map((r) => r.dataset.name);
/** 取引先の右の面。相手が居れば、名と、今の結び先か締め日 */
const partner = () => {
  const pane = $("vpane");
  const now = pane.querySelector("[aria-pressed=true]");
  return now ? `${text(pane.querySelector("h2"))}: ${text(now)}` : text(pane);
};
/** 一覧で印の付いた商品 */
const cur = () => rows("list").find((r) => r.classList.contains("cur"))?.dataset.name;
// 開き直すたびに、前の画面が document に付けた受け口を外す
const heard: Parameters<typeof document.addEventListener>[] = [];
const hear = document.addEventListener.bind(document);
beforeEach(() => {
  vi.resetModules();
  document.body.innerHTML = '<div id="root"></div>';
  document.addEventListener = (...a: (typeof heard)[number]) => {
    heard.push(a);
    hear(...a);
  };
});
afterEach(() => {
  for (const a of heard.splice(0)) document.removeEventListener(...a);
  vi.doUnmock("../start");
});

it("REQ-103: 200 を超えても全部を読み、読むだけの command しか呼ばない", async () => {
  const { calls, asked } = back(Array.from({ length: 201 }, (_, k) => product(k)));
  await open();
  expect(calls).toEqual([
    "search_products",
    "search_products",
    "list_suppliers_with_usage",
    "list_wholesalers",
    "list_stock_history", // 開いた直後の商品の「最近の動き」
  ]);
  // 並びが変わると、ページの境で商品が抜けるか重なる。廃番も読む（20 §2.3）
  const each = { keyword: null, department_id: null, is_discontinued: null, per_page: 200 };
  expect(asked).toEqual(
    [1, 2].map((page) => ({ ...each, sort_key: "Name", sort_order: "Asc", page })),
  );
  expect(text($("gwill"))).toBe("201商品");
  find("00200");
  expect(rows("list")).toHaveLength(1);
});

it.each([
  ["2 ページ目の商品", 2, "裏側の文（E-1）"],
  ["メーカー", "list_suppliers_with_usage", "文字で断る"],
  ["問屋", "list_wholesalers", "文字で断る"],
])(
  "REQ-103: %s を読めなければ 0 商品と言わず、もう一度で、重ならずに開く",
  async (_, fail, why) => {
    const { state } = back(
      Array.from({ length: 201 }, (_, k) => product(k)),
      fail,
    );
    await open(".ng");
    expect(state.waiting).toBe("開いています wait");
    expect($("bootbox").className).toBe("");
    expect(document.querySelector("main")?.id).toBe("boot"); // 窓の真ん中に出す印（D-220 の 6）
    expect(text(document.body)).toBe(`データを読めませんでした${why}もう一度読む`);
    state.fail = 0;
    state.waiting = "";
    click(document.querySelector("button"));
    await wait("nav");
    expect(state.waiting).toBe("開いています wait"); // もう一度読む間も、待つ印を付け直す
    expect(text($("gwill"))).toBe("201商品");
    await nav("取引先");
    expect(rows("vlist")).toHaveLength(2);
  },
);

it("D-200: 読み終えた後に画面の file を読み込めなければ、待たせたままにしない", async () => {
  back([product(1)]);
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  vi.doMock("../start", () => {
    throw new Error("読み込めない");
  });
  await open("#bootbox p");
  expect(text(document.body)).toBe("この画面を開けませんアプリを閉じて、開き直してください。");
});

it("REQ-103: 値の形。同じ名、m と 1/100 円、範囲の在庫、番号 2 つ、部門", async () => {
  back([
    product(1, { name: "同じ糸", selling_price: 111 }),
    product(2, {
      name: "同じ糸",
      selling_price: 222,
      instore_code: "2400000000017",
      stock_unit: "sheet",
    }),
    product(3, { name: "ゴム 黒", stock_unit: "m", stock_quantity: 1250, cost_price_centi: 8333 }),
    product(4, {
      name: "ゴム 白",
      department_name: "ゴム",
      stock_quantity: 0,
      stock_recheck: true,
      stock_range_low: 0,
      stock_range_high: 5,
    }),
    product(5, {
      name: "番号なし",
      jan_code: null,
      supplier_name: null,
      stock_quantity: 0,
      stock_unit: "pcs",
    }),
    product(6, { name: "古い糸", is_discontinued: true }),
    product(7, { name: "引きすぎの糸", stock_quantity: -2, stock_unit: "hon" }),
    product(8, {
      name: "ゴム 茶",
      stock_unit: "m",
      stock_quantity: 1250,
      stock_recheck: true,
      stock_range_low: 1250,
      stock_range_high: 1350,
    }),
    product(9, {
      name: "店内の糸",
      jan_code: null,
      instore_code: "2400000000024",
      stock_unit: "bag",
    }),
    product(10, {
      name: "数え直す糸",
      stock_unit: "box",
      stock_quantity: -1,
      stock_recheck: true,
      stock_range_low: -1,
      stock_range_high: 8,
    }),
  ]);
  await open();
  const pane = (name: string, k = 0) => {
    click(
      rows("list")
        .filter((r) => r.dataset.name === name)
        [k].querySelector("button"),
    );
    return text($("gpane"));
  };
  // 右の面の字の全部。まだ読まないレジの売価・知らせる数は出さない
  expect(pane("同じ糸", 1)).toBe(
    "同じ糸見本社店の在庫3枚最近の動き在庫の履歴を見る売価222円原価（税抜）310.5円問屋問屋0JAN4900000000002店内コード2400000000017売価を変える在庫数を直す廃棄・破損廃番",
  );
  expect(pane("同じ糸", 0)).toContain("111円");
  expect(pane("ゴム 黒")).toMatch(/店の在庫12.5m.*見る1mの売価503円原価（税抜）83.33円/);
  expect(pane("ゴム 白")).toContain("店の在庫0〜5玉");
  expect(pane("ゴム 茶")).toContain("店の在庫12.5〜13.5m");
  expect(pane("店内の糸")).toContain("310.5円問屋問屋0店内コード2400000000024");
  expect(text($("gwill"))).toBe("9商品、ほかに廃番1");
  // 一覧の在庫と状態。「少ない」は、売れ方を読むまで言わない
  const cells = (r: HTMLElement) => [...r.children].slice(-3).map(text);
  expect(rows("list").map((r) => [r.dataset.name, ...cells(r)])).toEqual([
    ["ゴム 黒", "12.5m", "503円", ""],
    ["ゴム 茶", "12.5〜13.5m", "508円", ""],
    ["ゴム 白", "0〜5玉", "504円", ""],
    ["引きすぎの糸", "-2本", "507円", "在庫なし"],
    ["数え直す糸", "-1〜8箱", "510円", ""],
    ["店内の糸", "3袋", "509円", ""],
    ["同じ糸", "3玉", "111円", ""],
    ["同じ糸", "3枚", "222円", ""],
    ["番号なし", "0個", "505円", "在庫なし"],
  ]);
  // 商品のキーは、番号の無い商品でも、画面のどこにも無い
  for (let k = 0; k < 9; k++) {
    click(rows("list")[k].querySelector("button"));
    expect(document.body.innerHTML).not.toContain("P0000");
  }
  // 「在庫：0」で絞った商品と、「在庫なし」と書いてある商品は同じ
  const none = rows("list").filter((r) => text(r).includes("在庫なし"));
  expect(none.map((r) => r.dataset.name).sort()).toEqual(["引きすぎの糸", "番号なし"].sort());
  expect([...$("nstock").children].map(text)).toEqual(["すべて", "0"]);
  $("nstock").value = "zero";
  $("nstock").dispatchEvent(new Event("change"));
  expect(names().sort()).toEqual(["引きすぎの糸", "番号なし"].sort());
  $("nstock").value = "";
  $("nstock").dispatchEvent(new Event("change"));
  find("2400000000017");
  expect(text($("gpane"))).toContain("222円");
  expect(text($("gpane"))).toContain("店内コード2400000000017");
  find("2400000000024");
  expect(head()).toBe("店内の糸");
  find("");
  $("ndept").value = "ゴム";
  $("ndept").dispatchEvent(new Event("change"));
  expect(names()).toEqual(["ゴム 白"]);
});

it("REQ-103: 番号を読むと、全部が同じ番号の商品だけを選ぶ。2 つあれば選ばず、無ければ見つからないと示す", async () => {
  back([
    product(1, { name: "甲", jan_code: "4901234712348", selling_price: 111 }),
    product(2, { name: "乙", jan_code: "49012347", selling_price: 222 }),
    product(3, { name: "丙 赤", jan_code: "4900000000993", instore_code: "2401000010019" }),
    product(4, { name: "丙 青", jan_code: "4900000000993", instore_code: "2401000010026" }),
  ]);
  await open();
  const read = (no: string) => {
    find(no);
    key("Enter");
    return text($("gpane").querySelector("h2"));
  };
  expect(read("4901234712348")).toBe("甲");
  expect(read("49012347")).toBe("乙");
  expect(names()).toHaveLength(2);
  expect(read("２４０１００００１００２６")).toBe("丙 青");
  // 前に選んだ片方が、残って見えない
  expect(read("4900000000993")).toBe("");
  expect(names()).toHaveLength(2);
  expect(text($("gpane"))).toBe("");
  click(rows("list")[1].querySelector("button"));
  const one = text($("gpane").querySelector("h2"));
  expect(one).toBe(names()[1]);
  key("Enter");
  expect(text($("gpane").querySelector("h2"))).toBe(one);
  // 前の商品の名・値段・ボタンを残さず、打った字をそのまま出す
  expect(read("9999999999994")).toBe(UNKNOWN);
  expect(text($("list"))).toBe("この番号の商品はありません。");
  expect(text($("gpane"))).toBe(`${UNKNOWN}9999999999994`);
  find("<b>甲</b>");
  expect(text($("gpane"))).toBe("合う商品はありません<b>甲</b>");
  expect(text($("list"))).toBe("「<b>甲</b>」に合う商品はありません。");
  expect($("gpane").querySelectorAll("b, button")).toHaveLength(0);
  find("");
  $("nmin").value = "99999";
  $("nmin").dispatchEvent(new Event("input", { bubbles: true }));
  expect(text($("gpane"))).toBe("合う商品はありません");
  expect(text($("list"))).toBe("合う商品はありません。");
  // 店に在る番号は、絞り込みで外れていても「登録されていません」と言わない
  find("4901234712348");
  expect(text($("gpane"))).toBe("絞り込みで外れています甲111円");
  expect(text($("list"))).toBe("この番号の商品は、絞り込みで外れています。");
  find("9999999999994");
  expect(text($("gpane"))).toBe(`${UNKNOWN}9999999999994`);
  expect(text($("list"))).toBe("この番号の商品はありません。");
  find("");
  $("nmin").value = "";
  $("nmin").dispatchEvent(new Event("input", { bubbles: true }));
  expect(text($("gpane").querySelector("h2"))).toBe(names()[0]);
});

it("REQ-103: 店に無い番号を読むと、番号の一部だけが合う商品は、一覧に在っても選ばない", async () => {
  back([
    product(1, { name: "甲", jan_code: "4901234712348", selling_price: 111 }),
    product(2, { name: "丁", maker_code: "49012347", selling_price: 333 }),
  ]);
  await open();
  const all = () => [names(), cur(), text($("gpane"))];
  find("4901234"); // 打っている途中
  expect([names(), head(), cur()]).toEqual([["甲", "丁"], "甲", "甲"]);
  find("49012347");
  key("Enter");
  expect(all()).toEqual([["甲", "丁"], undefined, `${UNKNOWN}49012347`]);
  // 並べ替えても、もう一度 Enter を押しても、値段は出ない
  set("gsort", "low");
  key("Enter");
  expect(all()[2]).toBe(`${UNKNOWN}49012347`);
  // 押せば出る。名で探すのは、今までどおり
  click(rows("list")[1].querySelector("button"));
  expect(head()).toBe(names()[1]);
  find("甲");
  key("Enter");
  expect([head(), cur()]).toEqual(["甲", "甲"]);
  expect(text($("gpane"))).toContain("111円");
});

it("REQ-103: 番号を読んだ後に矢印で隣を見ても、もう一度 Enter を押すと、番号の全部が合う商品だけが残る", async () => {
  const two = "4900000000993";
  back([
    product(1, { name: "甲", jan_code: "4901234712348", selling_price: 111 }),
    product(2, { name: "乙", jan_code: "49012347", selling_price: 222 }),
    product(3, { name: "丙 青", jan_code: two }),
    product(4, { name: "丙 赤", jan_code: two }),
    product(5, { name: "丁", maker_code: two }),
  ]);
  await open();
  const to = (name: string) => {
    for (let k = 0; k < 9; k++) key("ArrowUp");
    for (let k = 0; k < names().length && cur() !== name; k++) key("ArrowDown");
    expect(cur()).toBe(name);
  };
  const enter = () => {
    key("Enter");
    return [cur(), text($("gpane").querySelector("h2"))];
  };
  find("49012347");
  expect(enter()).toEqual(["乙", "乙"]);
  key("ArrowDown");
  expect(cur()).toBe("甲");
  expect(enter()).toEqual(["乙", "乙"]);
  expect(text($("gpane"))).toContain("222円");
  // 店に無い番号。一部だけが合う甲の値段を残さない
  find("90123471");
  expect(enter()).toEqual([undefined, UNKNOWN]);
  key("ArrowDown");
  expect(cur()).toBe("甲");
  expect(enter()).toEqual([undefined, UNKNOWN]);
  // 2 つ在れば、押したほうは残り、番号の合わない丁は残らない
  find(two);
  expect(enter()).toEqual([undefined, ""]);
  click(
    rows("list")
      .find((r) => r.dataset.name === "丙 青")
      ?.querySelector("button"),
  );
  expect(enter()).toEqual(["丙 青", "丙 青"]);
  to("丙 赤");
  expect(enter()).toEqual(["丙 赤", "丙 赤"]);
  to("丁");
  expect(enter()).toEqual([undefined, ""]);
  // 言葉なら、矢印で選んだ商品で決まる
  find("丙");
  to("丙 赤");
  expect(enter()).toEqual(["丙 赤", "丙 赤"]);
});

it("REQ-103: 絞り込みを開いたまま Enter を押すと、右の面に結果が出る。要らないときは、絞り込みの条件を外さない", async () => {
  back([
    product(1, { name: "甲", jan_code: "4901234712348", stock_quantity: 0 }),
    product(2, { name: "乙", jan_code: "49012347" }),
  ]);
  await open();
  for (const [stock, typed, name, after] of [
    ["", "49012347", "乙", ""],
    ["zero", "4901234712348", "甲", "zero"],
    ["zero", "9999999999994", UNKNOWN, "zero"],
    ["zero", "甲", "甲", "zero"],
    ["zero", "49012347", "乙", ""],
  ]) {
    set("nstock", stock);
    click($("nopen"));
    expect($("gpane").hidden).toBe(true);
    find(typed);
    key("Enter");
    expect([typed, head(), $("gpane").hidden, $("nstock").value]).toEqual([
      typed,
      name,
      false,
      after,
    ]);
  }
});

it("REQ-103: 絞り込みで外れた商品の番号を読むと、別の商品へ移らず、Enter で絞り込みを外して出す", async () => {
  back([
    product(1, { name: "甲", jan_code: "4901234712348", selling_price: 111, stock_quantity: 0 }),
    product(2, { name: "乙", jan_code: "49012347", selling_price: 222 }),
    product(3, { name: "丁", jan_code: "4905555100003", selling_price: 333 }),
    product(4, { name: "戊", jan_code: "49055551", selling_price: 444, is_discontinued: true }),
  ]);
  await open();
  click($("nopen"));
  set("nstock", "zero");
  set("ndept", "糸");
  find("49012347");
  // Enter の前は、絞り込みも一覧も変えない。番号の一部が合うだけの甲の値段は出さない
  expect([names(), $("nstock").value, text($("gpane"))]).toEqual([
    ["甲"],
    "zero",
    "絞り込みで外れています乙222円",
  ]);
  key("Enter");
  expect([head(), cur(), $("gpane").hidden]).toEqual(["乙", "乙", false]);
  expect(text($("gpane"))).toContain("222円");
  expect(names()).toEqual(["乙", "甲"]);
  expect([$("nstock").value, $("ndept").value]).toEqual(["", ""]);
  // 読んだ後に絞っても、甲へは移らない
  set("nstock", "zero");
  expect([names(), text($("gpane"))]).toEqual([["甲"], "絞り込みで外れています乙222円"]);
  // 手で絞り込みを外すと、番号の全部が合う乙を選び直す
  set("nstock", "");
  expect(head()).toBe("乙");
  set("nstock", "zero");
  // 出した商品を押しても、Enter と同じ
  click($("gpane").querySelector("button"));
  expect([head(), cur(), $("nstock").value]).toEqual(["乙", "乙", ""]);
  expect(document.activeElement === $("q")).toBe(true);
  // 廃番の商品も、印つきで出る
  find("49055551");
  expect([names(), text($("gpane"))]).toEqual([["丁"], "絞り込みで外れています戊廃番444円"]);
  key("Enter");
  expect([head(), cur()]).toEqual(["戊廃番", "戊"]);
  expect(text($("gpane"))).toContain("444円");
});

it("REQ-103: 同じ番号の廃番は、ほかに無いときだけ見る。廃番が一覧の先に並んでも、今の品を選ぶ", async () => {
  const gone = { jan_code: "4900000000993", is_discontinued: true };
  const old = { jan_code: "4900000000887", is_discontinued: true };
  back([
    product(1, { name: "己 1", ...gone }),
    product(2, { name: "己 2", jan_code: gone.jan_code }),
    product(3, { name: "庚", selling_price: 111, ...old }),
    product(4, { name: "庚", selling_price: 222, ...old }),
  ]);
  await open();
  find(gone.jan_code);
  key("Enter");
  expect([names(), head(), $("ngone").value]).toEqual([["己 2"], "己 2", ""]);
  // 2 つ在れば、押したほうを出す。名が同じでも取り違えない
  find(old.jan_code);
  click($("gpane").querySelectorAll("button")[1]);
  expect([names(), head()]).toEqual([["庚", "庚"], "庚廃番"]);
  expect(text($("gpane"))).toContain("222円");
  expect(rows("list").map((r) => r.classList.contains("cur"))).toEqual([false, true]);
  set("ngone", "");
  find("");
  find(old.jan_code);
  key("Enter");
  expect([names(), text($("gpane")), $("ngone").value]).toEqual([["庚", "庚"], "", "all"]);
  find(gone.jan_code);
  key("Enter");
  expect([names(), head()]).toEqual([["己 1", "己 2"], "己 2"]);
});

it("REQ-103: 選んだ商品は、並べ替えても絞っても、一覧に残る限りそのまま", async () => {
  const jan_code = "4900000090048";
  back([
    product(1, { name: "糸 赤", jan_code, selling_price: 333 }),
    product(2, { name: "糸 青", jan_code, selling_price: 444, stock_quantity: 0 }),
  ]);
  await open();
  find(jan_code);
  key("Enter");
  expect([names().length, head()]).toEqual([2, ""]);
  click(
    rows("list")
      .find((r) => r.dataset.name === "糸 青")
      ?.querySelector("button"),
  );
  for (const [id, v] of [
    ["gsort", "low"],
    ["nstock", "zero"],
    ["nstock", ""],
    ["gsort", "name"],
  ]) {
    set(id, v);
    expect([id, v, head(), cur()]).toEqual([id, v, "糸 青", "糸 青"]);
  }
  key("Enter");
  expect(head()).toBe("糸 青");
  // もう一度読めば、また押すまで選ばない
  paste(jan_code);
  expect([names().length, head()]).toEqual([2, ""]);
});

it("REQ-103: 見つからなかった番号の直後に読んでも、前の番号につながらない", async () => {
  back([product(1, { name: "乙", jan_code: "49012347" })]);
  await open();
  for (const [no, name] of [
    ["49012347", "乙"],
    ["9999999999994", UNKNOWN],
    ["49012347", "乙"],
  ]) {
    paste(no);
    key("Enter");
    expect([$("q").value, head()]).toEqual([no, name]);
  }
});

it.each([405, 1000])("REQ-103: %i 商品の最後で下矢印を押しても、今の行を見せる", async (n) => {
  back(Array.from({ length: n }, (_, k) => product(k)));
  await open();
  const last = `糸 ${String(n - 1).padStart(5, "0")}`;
  find(last);
  find("");
  expect([head(), cur()]).toEqual([last, undefined]);
  key("ArrowDown");
  expect([head(), cur()]).toEqual([last, last]);
});

it("REQ-103: 名前の順は、大きさを数の順に並べる", async () => {
  back(["10cm", "20cm", "8cm"].map((t, k) => product(k, { name: `ファスナー ${t}` })));
  await open();
  expect(names()).toEqual(["ファスナー 8cm", "ファスナー 10cm", "ファスナー 20cm"]);
  expect([head(), cur()]).toEqual(["ファスナー 8cm", "ファスナー 8cm"]); // 開いた直後に選んであるのは、一覧の初め
});

it("REQ-103: 3,000 商品でも、描く行は 200 ずつで、終わりまで動かすと続きが出る", async () => {
  back(Array.from({ length: 3000 }, (_, k) => product(k)));
  await open();
  expect(rows("list")).toHaveLength(200);
  expect(text($("gwill"))).toBe("3000商品");
  const sheet = $("list").closest(".sheet");
  click(rows("list")[150].querySelector("button"));
  const scroll = () => sheet?.dispatchEvent(new Event("scroll"));
  scroll();
  expect(rows("list")).toHaveLength(400);
  click(rows("list")[399].querySelector("button"));
  expect(text($("gpane"))).toContain("糸 00399");
  expect(rows("list")).toHaveLength(400);
  find("02999");
  expect(names()).toEqual(["糸 02999"]);
  // 比べるたびに並べ方を作り直すと、1 字ごとに待つ（shared.ts の byText）
  const slow = vi.spyOn(String.prototype, "localeCompare");
  find("");
  expect(slow).not.toHaveBeenCalled();
  expect(rows("list")).toHaveLength(200);
  // 描いてある行より下を選んだままでも、矢印で動いた先に印が出る。探す字を消す・並べ替える・入り直す、の後
  key("ArrowUp");
  expect([cur(), text($("gpane").querySelector("h2"))]).toEqual(["糸 02998", "糸 02998"]);
  $("gsort").value = "low";
  $("gsort").dispatchEvent(new Event("change"));
  expect(rows("list")).toHaveLength(200);
  key("ArrowUp");
  expect(cur()).toBe("糸 02997");
  await nav("取引先");
  await nav("商品");
  expect(rows("list")).toHaveLength(200);
  key("ArrowDown");
  expect(cur()).toBe("糸 02998");
  // 境の 200 と 201
  find("00199");
  find("");
  key("ArrowDown");
  expect(cur()).toBe("糸 00200");
  key("ArrowUp");
  expect(cur()).toBe("糸 00199");
});

it("REQ-103: 下まで動かした後に商品を選んでも、行を作り直さない", async () => {
  back(Array.from({ length: 1000 }, (_, k) => product(k)));
  await open();
  const sheet = $("list").closest(".sheet");
  for (let k = 0; k < 4; k++) sheet?.dispatchEvent(new Event("scroll"));
  const was = rows("list");
  expect(was).toHaveLength(1000);
  const kept = () => rows("list").filter((r, k) => r === was[k]).length;
  const marked = () => rows("list").filter((r) => r.classList.contains("cur"));
  click(was[2].querySelector("button"));
  expect([kept(), head()]).toEqual([1000, "糸 00002"]);
  expect(marked()).toEqual([was[2]]);
  for (let k = 0; k < 3; k++) key("ArrowDown");
  expect([kept(), head()]).toEqual([1000, "糸 00005"]);
  expect(marked()).toEqual([was[5]]);
});

it.each([
  [200, 0],
  [201, 200],
])("REQ-103: %i 商品の一覧で行を押すと、前の行が %i 行残る", async (n, stay) => {
  back(Array.from({ length: n }, (_, k) => product(k)));
  await open();
  const was = rows("list");
  expect(was).toHaveLength(200);
  click(was[2].querySelector("button"));
  expect(head()).toBe("糸 00002");
  expect(rows("list").filter((r, k) => r === was[k])).toHaveLength(stay);
});

it("REQ-103: メーカーの品番は、右の面に見出しを付けて出す。無ければ、その行を出さない", async () => {
  back([
    product(1, { maker_code: "L-9007", instore_code: "2400000000017" }),
    product(2),
    product(3, { maker_code: "L-9008", supplier_name: null }),
  ]);
  await open();
  const pane = (k: number) => {
    click(rows("list")[k].querySelector("button"));
    const facts = [...$("gpane").querySelectorAll("dl.slim:not(.mv2) > div")].map((r) =>
      [...r.children].map(text),
    );
    return [text($("gpane").querySelector("p.quiet")), facts.slice(2)];
  };
  expect(pane(0)).toEqual([
    "見本社",
    [
      ["問屋", "問屋0"],
      ["JAN", "4900000000001"],
      ["店内コード", "2400000000017"],
      ["品番", "L-9007"],
    ],
  ]);
  expect(pane(1)).toEqual([
    "見本社",
    [
      ["問屋", "問屋0"],
      ["JAN", "4900000000002"],
    ],
  ]);
  expect(pane(2)[1]).toContainEqual(["品番", "L-9008"]);
  expect($("gpane").querySelector("p.quiet")).toBeNull();
});

it("REQ-103: 行を押した後は、右の題から上下の矢印で隣へ移れる。描いてある行の外へも続く", async () => {
  back(Array.from({ length: 203 }, (_, k) => product(k)));
  await open();
  const press = (k: string) => {
    const at = $("gpane").querySelector("h2");
    expect([!!at, document.activeElement === at]).toEqual([true, true]);
    at?.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
    expect(head()).toBe(cur());
    return cur();
  };
  click(rows("list")[199].querySelector("button"));
  expect(["ArrowDown", "ArrowDown", "ArrowDown", "ArrowDown", "ArrowUp"].map(press)).toEqual([
    "糸 00200",
    "糸 00201",
    "糸 00202",
    "糸 00202",
    "糸 00201",
  ]);
});

it("REQ-103: 範囲の在庫は「〜」の後でだけ折れ、折った片側も、範囲でない在庫も、列に入る", async () => {
  const m = { stock_unit: "m", stock_quantity: 199875 } as const;
  const range = { stock_recheck: true, stock_range_low: 10025, stock_range_high: 12075 };
  back([
    product(1, m),
    product(2, { ...m, ...range }),
    product(3, { stock_unit: "hon", stock_quantity: 29977 }),
  ]);
  await open();
  const cells = rows("list").map((r) => r.querySelector<HTMLElement>("td.stock"));
  expect(cells.map(text)).toEqual(["1998.75m", "100.25〜120.75m", "29977本"]);
  // 折ってよい印は、範囲の「〜」の後だけ
  expect(cells.map((c) => c?.style.whiteSpace)).toEqual(["", "normal", ""]);
  expect(cells.map((c) => c?.querySelectorAll("wbr").length)).toEqual([0, 1, 0]);
  const parts = [...(cells[1]?.childNodes ?? [])] as HTMLElement[];
  expect(parts.map((e) => [e.tagName, e.className, text(e)])).toEqual([
    ["SPAN", "nw", "100.25〜"],
    ["WBR", "", ""],
    ["SPAN", "nw", "120.75m"],
  ]);
  // 字の幅（em）は、控えの BIZ UDPゴシックと、同梱の書体の太字。空きと字の大きさは next.css から読む
  const css = fs.readFileSync("src/ui/next.css", "utf8");
  const px = (re: RegExp) => Number(re.exec(css)?.[1]);
  const body = px(/\n {4}font: (\d+)px/);
  const size = px(/td\.stock \{ font-size: (\d+)px/);
  const [gap, small] = [px(/\.u \{ margin-left: (\d+)px/), px(/\.u \{ [^}]*font-size: (\d+)px/)];
  const side = px(/td\.num, thead \.num \{ padding-right: (\d+)px/);
  const BIZ: { [c: string]: number | undefined; d: number } = {
    d: 0.76,
    ".": 0.33,
    m: 0.96,
    "〜": 1,
    本: 1,
  };
  const noto = face("NotoSansJP-Bold.woff").em;
  const wide = (t: string) => {
    const [, n, unit] = /^([\d.]+〜?)(.*)$/.exec(t) ?? [];
    const all = [(c: string) => BIZ[c] ?? BIZ.d, noto].map((one) => {
      const em = (v: string) => Array.from(v, one).reduce((a, b) => a + b, 0);
      return em(n) * size + (unit ? gap + em(unit) * small : 0) + side;
    });
    return Math.max(...all);
  };
  const cols = [...($("list").closest("table")?.querySelectorAll("col") ?? [])];
  const [stock, state] = [-3, -1].map((k) => parseFloat(cols.at(k)?.style.width ?? ""));
  for (const t of [text(cells[0]), text(parts[0]), text(parts[2]), text(cells[2])])
    expect(stock).toBeGreaterThan(wide(t));
  const bold = (t: string) => Array.from(t, noto).reduce((a, b) => a + b, 0);
  expect(state).toBeGreaterThan(
    px(/\n {2}\.word \{ padding-left: (\d+)px/) + bold("在庫なし") * body,
  );
  expect(state).toBeGreaterThan(24 + bold("✓ 取り消す") * 16); // 24 は、ボタンの枠・余白と、欄の余白
  // 残りは全部、3 列に渡る品名へ。いちばん狭い一覧（640、D-208 の 3）でも、品名の場所がいちばん広い。15 は縦の scroll
  expect([cols[0].getAttribute("span"), cols[0].className, cols[0].style.width]).toEqual([
    "3",
    "",
    "",
  ]);
  const price = px(/col\.g4 \{ width: (\d+)px/);
  const pad = 2 * px(/719\.98px\) \{\n {4}\.sheet \{ padding: 0 (\d+)px/);
  expect(640 - pad - 15 - price - stock - state).toBeGreaterThan(Math.max(price, stock, state));
});

it("REQ-103: 1 商品も無い店でも開く", async () => {
  back([]);
  await open();
  expect(text($("list"))).toBe("まだ商品がありません。");
  expect(text($("gpane"))).toBe("商品を登録まだ使えません。作っている途中です。");
});

it("REQ-106・REQ-108: 取引先の一覧。問屋と締め日", async () => {
  back([product(1)]);
  await open();
  await nav("取引先");
  expect(rows("vlist").map(text)).toEqual(["見本社問屋01", "空の社問屋なし0"]);
  click($("vh"));
  expect(rows("vlist").map(text)).toEqual([
    "問屋020日1",
    "問屋112月分は翌年0",
    "問屋2締め日なし0",
    "問屋312月5日0",
    "問屋4月末0",
  ]);
  click(rows("vlist")[2].querySelector("button"));
  expect(partner()).toBe("問屋2: 締め日なし");
});

it("REQ-106・REQ-108: 取引先を探して無ければ、前の相手を右の面に残さない", async () => {
  back([product(1)]);
  await open();
  await nav("取引先");
  const search = (v: string) => {
    $("vq").value = v;
    $("vq").dispatchEvent(new Event("input", { bubbles: true }));
    return partner();
  };
  expect(search("見本")).toBe("見本社: 問屋0");
  expect(search("空")).toBe("空の社: 問屋なし"); // ほかの相手だけが見つかれば、その相手
  expect(search("無い社")).toBe("合うメーカーはありません無い社");
  expect(text($("vlist"))).toBe("「無い社」に合うメーカーはありません。");
  expect(search("")).toBe("見本社: 問屋0");
  click($("vh"));
  expect(search("無い社")).toBe("合う問屋はありません無い社");
  expect(text($("vlist"))).toBe("「無い社」に合う問屋はありません。");
  expect(search("問屋3")).toBe("問屋3: 12月5日");
});

it("D-200: つないでいない画面は「まだ使えません」で、つないだ画面のほかに、記録を変えるボタンが無い", async () => {
  const gone = product(3, { is_discontinued: true });
  const { calls } = back([product(1), product(2), gone]);
  await open();
  const n = calls.length;
  const screens: Record<string, string> = {};
  const buttons = new Set<string>();
  for (const b of document.querySelectorAll("nav button")) {
    click(b);
    await ready();
    const [m, ...rest] = shown();
    expect(rest).toEqual([]);
    if (m.id === "backup")
      await vi.waitFor(() => {
        expect(text($("unow"))).toBe("まだバックアップはありません。");
      });
    screens[text(b)] = `${text($("trail"))}: ${text(m).slice(0, 7)}`;
    for (const x of document.querySelectorAll("#bar button, main button"))
      if (seen(x)) buttons.add(text(x) || (x.getAttribute("aria-label") ?? ""));
  }
  await nav("商品");
  expect($("q").placeholder).toBe("名前、色、番号で探す"); // 備考は、まだ読まない
  click($("nopen"));
  const fields = [...$("npane").querySelectorAll("label")].filter(seen).map((x) => x.firstChild);
  expect(fields.map((x) => x?.textContent)).toEqual([
    "問屋",
    "メーカー",
    "部門",
    "在庫",
    "売価",
    "　",
    "廃番",
    "並び",
  ]);
  expect([...$("gsort").children].map(text)).toEqual(["名前の順", "在庫が少ない順", "問屋ごと"]);
  // 入る時に読むのは、仕入れ・商品（最近の動き）・履歴・取引先・バックアップだけ。書く command は呼ばない
  expect(calls.slice(n)).toEqual([
    "list_receiving_drafts",
    "list_receivings",
    "list_stock_history", // 商品
    "list_stock_history", // 在庫の履歴
    "list_suppliers_with_usage",
    "get_backup_screen_state",
    "get_auto_backup_failure",
    "get_effective_backup_dir",
    "list_backups",
    "list_medium_backups",
    "list_stock_history", // 戻った商品
  ]);
  expect(screens).toMatchObject({ ホーム: "ホーム: まだ使えません", 売上: "売上: まだ使えません" });
  expect(Object.values(screens).filter((x) => x.endsWith("まだ使えません"))).toHaveLength(6);
  expect([...buttons].sort()).toEqual(
    [
      ...[
        "メニュー",
        "×",
        "絞り込み・並び",
        "糸 00001",
        "糸 00002",
        "メーカー",
        "問屋",
        "見本社",
        "空の社",
      ],
      // 取引先は、裏側へ書ける（partner.test.ts）
      ...["問屋0", "問屋1", "問屋2", "問屋3", "問屋4", "問屋なし"],
      ...["ほかのメーカーをここへ統合する", "＋ 新しいメーカー"],
      ...["もっと前に戻す", "今すぐバックアップ"], // restore.test.ts
      "＋ 新しい仕入れ", // receive.test.ts
      // 商品を直す 4 つ（edit.test.ts）
      ...["売価を変える", "在庫数を直す", "廃棄・破損", "廃番"],
      "在庫の履歴を見る", // hist.test.ts
    ].sort(),
  );
  // 重ねたメニューは、移った先が焦点を取らなくても閉じる（D-208）。検査の窓は幅 1024
  click($("menub"));
  const menu = () => $("menub").getAttribute("aria-expanded");
  expect([menu(), document.activeElement?.textContent]).toEqual(["true", "商品"]);
  await nav("棚卸し");
  expect(text(shown()[0])).toMatch(/^まだ使えません/);
  expect([menu(), document.activeElement?.id]).toEqual(["false", "menub"]);
  // 仕入れの 1 件。伝票の数・商品の登録・廃番をやめて足すは、まだ出さない（UI-READ-D4）
  const box = () =>
    [...document.querySelectorAll("#trail button, #box button")]
      .filter((x) => seen(x) && x.closest("[hidden]") === null)
      .map((x) => text(x) || x.getAttribute("aria-label"));
  await nav("仕入れ");
  click($("bnewbox"));
  click($("dlist").querySelector("button"));
  expect(box()).toEqual(["仕入れ", "×"]);
  const scan = async (no: string) => {
    $("bq").value = no;
    $("bq").dispatchEvent(new Event("input", { bubbles: true }));
    $("bq").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await ready();
  };
  await scan(String(gone.jan_code));
  expect([text($("pane").querySelector("h2")), box()]).toEqual(["廃番の商品です", ["仕入れ", "×"]]);
  await scan("4999999999999");
  expect([text($("pane").querySelector("h2")), box()]).toEqual([
    "店にない商品です",
    ["仕入れ", "×"],
  ]);
  await scan(String(product(1).jan_code));
  expect(box()).toEqual([
    ...["仕入れ", "この仕入れを消す", "×"],
    ...["原価が違う", "この商品を消す", "在庫に入れる"],
  ]);
});

it("D-200: 描く間の例外は、その画面だけで受ける", async () => {
  const bad = { toString: () => "壊れた値" } as unknown as string;
  back([product(1, { supplier_name: bad })]);
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  await open();
  expect(text(shown()[0])).toBe("この画面を開けませんアプリを閉じて、開き直してください。");
  await nav("取引先");
  expect(text(shown()[0])).toContain("空の社");
  await nav("商品");
  expect(text(shown()[0])).toContain("この画面を開けません");
});
