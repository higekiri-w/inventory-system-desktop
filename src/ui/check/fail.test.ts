// @vitest-environment happy-dom
// 画面の側の例外を、診断ログへ送る口（REQ-700、70 の MNT-04-D4）。店の版を開き、裏側の返事だけを偽の物にする。
// 送った字は、いつも全部を比べる
import { mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

/** 送った字に出てはいけない、見本の商品の名 */
const NAME = "SAMPLE001";
const item = (o: object = {}) => ({
  product_code: "K-1",
  jan_code: null,
  instore_code: null,
  name: NAME,
  department_name: "糸",
  supplier_name: "甲社",
  selling_price: 500,
  cost_price_centi: 31050,
  maker_code: null,
  stock_quantity: 3,
  stock_unit: "ball",
  is_discontinued: false,
  stock_range_low: null,
  stock_range_high: null,
  ...o,
});
const page = { total_count: 1, page: 1, per_page: 200 };
const READS: Record<string, () => unknown> = {
  search_products: () => ({ items: [item()], ...page }),
  get_product: () => item(),
  list_suppliers_with_usage: () => [],
  list_wholesalers: () => [],
  list_backups: () => [],
  list_medium_backups: () => [],
  get_backup_screen_state: () => ({
    last_operation_at: null,
    restored_backup: null,
    auto_backup: true,
    backup_time: "16:00",
  }),
  get_auto_backup_failure: () => null,
  get_effective_backup_dir: () => "C:\\b",
  list_receiving_drafts: () => [{ draft_id: "D-1" }],
  list_receivings: () => ({ ...page, items: [], total_count: 0 }),
};
const WRITES: Record<string, () => unknown> = {
  create_disposal: () => ({ record_id: 1 }),
  restore_backup: () => ({ backup_created_at: "2026-12-20 23:00:00", missing_products: [] }),
};
/** この試験だけで替える返事 */
let answers: Record<string, (() => unknown) | undefined> = {};
/** 送る口の返事 */
let mouth: "返す" | "例外を投げる" | "返事をしない" = "返す";
let told: string[] = [];
let wrote: string[] = [];
let reloads = 0;
let loose = 0; // 誰も受けていない Promise の失敗
const count = () => {
  loose++;
};
const native = {
  on: [] as ((e: { preventDefault: () => void }) => void)[],
  closed: 0,
};
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    destroy: () => {
      native.closed++;
      return Promise.resolve();
    },
    onCloseRequested: (f: (typeof native.on)[number]) => {
      native.on.push(f);
      return Promise.resolve();
    },
  }),
}));
/** 窓の ×。@tauri-apps/api と同じに、止めなければ閉じる */
const cross = () => {
  const stop = vi.fn();
  native.on.at(-1)?.({ preventDefault: stop });
  if (!stop.mock.calls.length) native.closed++;
};

const $ = (id: string) => document.getElementById(id);
const text = (e?: Element | null) => e?.textContent?.replace(/\s+/g, " ").trim() ?? "";
const press = (t: string, box: ParentNode | null = document) => {
  const b = [...(box?.querySelectorAll("button") ?? [])].find((x) => text(x) === t);
  if (!b) throw new Error(`「${t}」が無い: ${text(document.body)}`);
  b.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
};
/** 返事と、受けていない Promise の知らせが届くまで */
const settle = async () => {
  for (let k = 0; k < 10; k++) await new Promise((done) => setTimeout(done));
};
/** 1 個を廃棄する */
const save = async () => {
  press("廃棄・破損", $("gpane"));
  const box = $("gpane")?.querySelector<HTMLInputElement>("[data-job]");
  if (!box) throw new Error("打つ欄が無い");
  box.value = "1";
  box.dispatchEvent(new Event("input", { bubbles: true }));
  $("ggo")?.click();
  await settle();
};
/** 入れた仕入れを取り消す */
const cancel = async () => {
  const { cancelJob } = await import("../data/box");
  const { send } = await import("../data/send");
  const d = { house: "", day: "", lines: [] };
  const rec = { id: 1, gone: false, lines: 0, pieces: 0, metres: 0 };
  send(cancelJob({ ...d, rec }, { ...d }, () => undefined));
  await settle();
};
/** 残した物をとばして戻す。戻せたら、返事は無い */
const restore = async () => {
  const data = await import("../data/backup");
  void data.restore("C:\\b\\a.db", { skip: true, blank: false }, () => undefined);
  await settle();
};
const nav = async (t: string) => {
  press(t, document.querySelector("nav"));
  await settle();
};
/** 返事の代わりに、投げる */
const lose = (e: unknown) => () => {
  throw e;
};
const bad = () => new TypeError(NAME);
const REFUSED = { kind: "internal", message: NAME, field: null, error_id: "E-1" };
/** window に届く失敗。happy-dom では、押した時の例外が window に届かない */
const drop = (type: "error" | "unhandledrejection", e: unknown) => {
  window.dispatchEvent(
    Object.assign(new Event(type), type === "error" ? { error: e } : { reason: e }),
  );
};
const storage = window.sessionStorage;
/** 1 つの口だけが壊れた sessionStorage */
const spoil = (key: "getItem" | "setItem" | "removeItem") => {
  Object.defineProperty(window, "sessionStorage", {
    configurable: true,
    value: {
      getItem: (k: string) => storage.getItem(k),
      setItem: (k: string, v: string) => {
        storage.setItem(k, v);
      },
      removeItem: (k: string) => {
        storage.removeItem(k);
      },
      [key]: lose(bad()),
    },
  });
};
/** 画面の file を替える */
const swap = (more: object) => {
  vi.doMock("../start", () => ({ start: () => undefined, shut: () => undefined, ...more }));
};

const heard: (() => void)[] = [];
const hear = [document, window].map((at) => [at, at.addEventListener.bind(at)] as const);
/** 初めから。前に開いた画面が document と window に付けた受け口も外す */
const clean = () => {
  for (const off of heard.splice(0)) off();
  vi.restoreAllMocks();
  vi.doUnmock("../start");
  vi.resetModules();
  Object.defineProperty(window, "sessionStorage", { configurable: true, value: storage });
  storage.clear();
  document.body.innerHTML = '<div id="root"></div>';
  [answers, told, wrote, native.on] = [{}, [], [], []];
  reloads = loose = native.closed = 0;
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  vi.spyOn(window.location, "reload").mockImplementation(() => {
    reloads++;
  });
};
beforeEach(() => {
  for (const [at, add] of hear)
    at.addEventListener = (...a: Parameters<typeof document.addEventListener>) => {
      heard.push(() => {
        at.removeEventListener(...a);
      });
      add(...a);
    };
  mouth = "返す";
  clean();
  mockIPC(async (cmd, a) => {
    if (cmd === "record_ui_failure") {
      told.push((a as { text: string }).text);
      if (mouth === "例外を投げる") throw new Error("口が壊れた");
      return mouth === "返す" ? null : new Promise(() => undefined);
    }
    if (cmd in WRITES) wrote.push(cmd);
    await new Promise((done) => setTimeout(done)); // 読む間の画面が描かれるのを待つ
    const f = answers[cmd] ?? { ...READS, ...WRITES }[cmd];
    return f();
  });
  process.on("unhandledRejection", count);
});
afterEach(() => {
  process.off("unhandledRejection", count);
  clean();
});
/** 店の版を開く。css の物が出るまで */
const open = async (css = "nav") => {
  await import("../../main");
  await vi.waitFor(
    () => {
      if (!document.querySelector(css)) throw new Error(`まだ: ${text(document.body)}`);
    },
    { timeout: 20_000 },
  );
  await settle();
};
/** その返事だけを替える */
const answer = (more: typeof answers) => () => {
  Object.assign(answers, more);
};
/** 開く前に壊す */
const before = (broke: () => void, css?: string) => async () => {
  broke();
  await open(css);
};
/** 開いてから壊して、動かす */
const after =
  (broke: () => void, act = () => Promise.resolve()) =>
  async () => {
    await open();
    broke();
    await act();
  };
/** × を受けた後に壊れる */
const broken = async () => {
  swap({ shut: lose(bad()) });
  await open("main");
  cross();
};
/** 商品の一覧を描けない */
const undrawn = answer({
  search_products: () => ({
    ...page,
    items: [item({ supplier_name: { toString: () => NAME } })],
  }),
});
const unread = after(answer({ get_product: lose(bad()) }), save);
const unsaved = after(answer({ create_disposal: lose(bad()) }), save);
/** 保存の返事を失い、その例外の跡も読めない */
const traceless = (stack: PropertyDescriptor) =>
  after(answer({ create_disposal: lose(Object.defineProperty(bad(), "stack", stack)) }), save);
const unkept = after(() => {
  spoil("setItem");
}, restore);
/** 1 行を、受けた所・画面・種類と、場所の数に分ける */
const lines = () =>
  told.map((t) => {
    const at = t.match(/ [\w.-]+\.(?:js|tsx?):\d+:\d+/g) ?? [];
    return [t.slice(0, t.length - at.join("").length), at.length];
  });
const SOME = expect.toSatisfy((n: number) => n >= 1 && n <= 5, "場所が 1〜5 つ") as number;

it.each<[string, () => Promise<void>, string]>([
  [
    "誰も受けていない例外",
    after(() => {
      drop("error", bad());
    }),
    "error goods TypeError",
  ],
  [
    "誰も受けていない Promise の失敗",
    after(() => {
      drop("unhandledrejection", new RangeError(NAME));
    }),
    "promise goods RangeError",
  ],
  [
    "初めの読取りの例外",
    before(answer({ search_products: () => ({ ...page, items: [null] }) }), ".ng"),
    "open boot TypeError",
  ],
  [
    "起動の読取りの断り",
    before(answer({ list_wholesalers: lose(REFUSED) }), ".ng"),
    "open boot Error",
  ],
  [
    "画面の file を読み込めない",
    before(() => vi.doMock("../start", lose(bad())), "#bootbox p"),
    "import boot Error",
  ],
  [
    "初めの画面を開けない",
    before(() => {
      swap({ start: lose(bad()) });
    }, "main"),
    "start boot TypeError",
  ],
  ["× を受けた後の例外", broken, "close boot TypeError"],
  [
    "読取りの例外",
    after(answer({ get_backup_screen_state: lose(bad()) }), () => nav("バックアップ")),
    "read backup TypeError",
  ],
  ["書込みの返事を失った", unsaved, "lost goods TypeError"],
  [
    "仕入れを取り消した後の読取りの断り",
    after(
      answer({ cancel_inventory_record: () => null, get_receiving_record: lose(REFUSED) }),
      cancel,
    ),
    "lost goods Error",
  ],
  ["書けた後の読み直しの例外", unread, "reread goods TypeError"],
  [
    "途中の仕入れ 1 件を開けない",
    after(answer({ get_receiving_draft: lose(bad()) }), () => nav("仕入れ")),
    "draft boxes TypeError",
  ],
  [
    "復元の返事を失った",
    after(answer({ restore_backup: lose(bad()) }), restore),
    "restore goods TypeError",
  ],
  [
    "復元の番号を作れない",
    after(() => vi.spyOn(crypto, "randomUUID").mockImplementation(lose(bad())), restore),
    "restore goods TypeError",
  ],
  [
    "復元の前の結果を消せない",
    after(() => {
      spoil("removeItem");
    }, restore),
    "restore goods TypeError",
  ],
  ["復元の結果を置けない", unkept, "restore goods TypeError"],
  [
    "復元の結果を読めない",
    before(() => {
      spoil("getItem");
    }),
    "restore boot TypeError",
  ],
  [
    "復元の後に窓を読み直せない",
    after(() => vi.spyOn(window.location, "reload").mockImplementation(lose(bad())), restore),
    "restore goods TypeError",
  ],
])("REQ-700・MNT-04-D4: 失敗の所ごとに、1 行を送る（%s）", async (_, act, head) => {
  await act();
  await settle();
  expect(lines()).toEqual([[head, SOME]]);
});
it("REQ-700・MNT-04-D4: 描く間の例外は、描いていた部品の場所も送る", async () => {
  await before(undrawn)();
  // 描けなかった時は、見えている画面が無い。続けて、その画面を開けずに終わる
  expect(lines()).toEqual([
    ["draw  Error", 6],
    ["start goods TypeError", SOME],
  ]);
  expect(told[0]).toMatch(/( \S+\.js:\d+:\d+){5} goods\.tsx:\d+:\d+$/);
});

/** 跡の頭に、その名と文が入った例外 */
const named = (name: string, message: string) => {
  const e = Object.assign(new Error(message), { name });
  Error.captureStackTrace(e);
  return e;
};
const FAKE = `\n    at ${NAME}\n    at ${NAME}.js:1:2`;
it.each([
  ["文が複数行", named(NAME, `商品が無い: ${NAME}${FAKE}`), SOME],
  ["名が複数行で、文が空", named(`${NAME}${FAKE}\n`, ""), 0],
  ["名の中に、文と同じ字", named(`壊れた${FAKE}\n`, "壊れた"), SOME],
])("REQ-700・MNT-04-D4: 文も、文に似せた跡も、名も送らない（%s）", async (_, e, places) => {
  await open();
  drop("unhandledrejection", e);
  await settle();
  expect(told.join()).not.toContain(NAME);
  expect(lines()).toEqual([["promise goods other", places]]);
});
it.each([
  ["TypeError", () => (null as unknown as string).length],
  ["SyntaxError", () => JSON.parse(`${NAME}.js:1:2`) as unknown],
])("REQ-700・MNT-04-D4: ふつうの %s は、起きた場所を送る", async (kind, broke) => {
  await open();
  try {
    broke();
  } catch (e) {
    drop("error", e);
  }
  await settle();
  expect(told).toEqual([
    expect.stringMatching(new RegExp(`^error goods ${kind} fail\\.test\\.ts:\\d+:\\d+ `)),
  ]);
});
it.each([
  ["番号つき", REFUSED],
  ["文字", NAME],
])("REQ-700・MNT-04-D4: 裏側の断り（%s）は送らない", async (_, no) => {
  await open();
  drop("unhandledrejection", no);
  answers.get_backup_screen_state = lose(no);
  await nav("バックアップ");
  await nav("商品");
  answers.create_disposal = lose(no);
  await save();
  expect([wrote, text($("lost"))]).toEqual([
    ["create_disposal"],
    expect.stringContaining("保存できませんでした"),
  ]);
  expect(told).toEqual([]);
});

it("REQ-700・MNT-04-D4: 同じ失敗は 1 回、違う失敗も 50 件まで。窓を読み直すと、数え直す", async () => {
  await open();
  const at = (line: number) =>
    Object.assign(bad(), { stack: `TypeError: ${NAME}\n    at f (http://x/a.js:${line}:1)` });
  for (let k = 0; k < 3; k++) drop("error", at(1));
  await settle();
  expect(told).toEqual(["error goods TypeError a.js:1:1"]);
  for (let k = 1; k <= 60; k++) drop("error", at(k));
  await settle();
  expect(told).toEqual(
    Array.from({ length: 50 }, (_, k) => `error goods TypeError a.js:${k + 1}:1`),
  );
  clean();
  await open();
  drop("error", at(1));
  await settle();
  expect(told).toEqual(["error goods TypeError a.js:1:1"]);
});

/** 送れなくても、送れた時と同じになる所。[動かし方、[送る数、送った書込み、窓の読み直し、閉じた数]] */
const SAME: [string, () => Promise<void>, [number, string[], number, number]][] = [
  ["保存の失敗", unsaved, [1, ["create_disposal"], 0, 0]],
  ["跡が null の例外", traceless({ value: null }), [1, ["create_disposal"], 0, 0]],
  ["跡を読めない例外", traceless({ get: lose(bad()) }), [0, ["create_disposal"], 0, 0]],
  [
    "描けない画面。× で閉じる",
    async () => {
      await before(undrawn)();
      cross();
    },
    [2, [], 0, 1],
  ],
  ["× を受けた後の例外", broken, [1, [], 0, 1]],
  ["書けた後の読み直しの例外", unread, [1, ["create_disposal"], 1, 0]],
  ["復元の結果を置けない", unkept, [1, ["restore_backup"], 1, 0]],
];
it.each(SAME)(
  "REQ-700・MNT-04-D4、D-153: 送れなくても、何も変わらない（%s）",
  async (_, act, same) => {
    const screens: string[] = [];
    for (mouth of ["返す", "例外を投げる", "返事をしない"] as const) {
      clean();
      await act();
      await settle();
      expect([told.length, wrote, reloads, native.closed], mouth).toEqual(same);
      expect(loose, `${mouth}: 誰も受けていない Promise の失敗`).toBe(0);
      screens.push(document.body.innerHTML);
    }
    expect(screens[0]).not.toBe("");
    expect(screens[1]).toBe(screens[0]);
    expect(screens[2]).toBe(screens[0]);
  },
);
