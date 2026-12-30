// @vitest-environment happy-dom
// バックアップから戻す所。店の版を開き、裏側の返事だけを偽の物にして、好きな時に返す（UI-RST-D1〜D4・D6・D7）
import { mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { RestoreMissingProduct } from "../../lib/bindings";

const item = (name: string) => ({
  product_code: `P-${name}`,
  jan_code: null,
  instore_code: null,
  name,
  department_name: "糸",
  supplier_name: "甲社",
  selling_price: 100,
  cost_price_centi: 5000,
  maker_code: null,
  stock_quantity: 1,
  stock_unit: "ball",
  is_discontinued: false,
  stock_range_low: null,
  stock_range_high: null,
});
/** 「1220 160000」の形で書く */
const bak = (t: string, dir = "C:\\b") => {
  const [d, h] = t.split(" ");
  const name = `inventory_backup_2026${d}_${h}.db`;
  const at = `2026-${d.slice(0, 2)}-${d.slice(2)} ${h.slice(0, 2)}:${h.slice(2, 4)}:${h.slice(4)}`;
  return { file_name: name, file_path: `${dir}\\${name}`, size_bytes: 1, created_at: at };
};
const fine = { newer_than_app: false, quick_check_ok: true, product_count: 1 };
const broken = { ...fine, quick_check_ok: false };
const first = () => ({
  goods: [item("糸1"), item("糸2")],
  pc: [bak("1221 230000"), bak("1220 230000")],
  usb: [bak("1221 230000", "E:\\InventoryBackup"), bak("1101 230000", "E:\\InventoryBackup")],
  looks: ((): unknown => ({ ...fine, last_operation_at: "2026-12-21T17:30:00" })) as (
    path: string,
  ) => unknown,
  /** 時計が印に入れた名。戻していなければ null、まだなら空。読めなければ false */
  made: null as string | null | false,
  failure: null as object | null,
  /** 毎日の自動を切ってあれば偽 */
  auto: true,
  /** 毎日とる時刻。空か、時計が読めなければ null */
  time: "16:00" as string | null,
  dir: "C:\\b",
  /** 今の、最後の記録の時刻 */
  last: "2026-12-22T16:00:00",
  /** 返事を待たせる読取り。command の名と、済むのを待つ物 */
  slow: {} as Record<string, Promise<void> | undefined>,
  /** 送った読取り */
  asked: [] as string[],
});
let world = first();
let sent: { cmd: string; args: unknown; ok: (v: unknown) => void; no: (e: unknown) => void }[] = [];
let checked = 0;
let quit = 0;
let reloads = 0;
const HELD = ["create_backup", "restore_backup", "update_setting"];
const took = () => {
  const v = sent.slice(checked).map((x) => x.cmd);
  checked = sent.length;
  return v;
};
const settle = async () => {
  for (let k = 0; k < 40; k++) await Promise.resolve();
};
const reply = async (how: "ok" | "no", v: unknown) => {
  const x = sent.at(-1);
  if (!x) throw new Error("送った物が無い");
  x[how](v);
  await settle();
};
const kept = bak("1222 160510");
const saved = { file_path: kept.file_path, file_name: kept.file_name, size_bytes: 1 };
const err = (kind: string) =>
  ({ kind, message: "裏側の文", field: null, error_id: "E-1" }) as unknown as Error;
const gone = (
  name: string,
  instore_code: string | null,
  is_discontinued: boolean,
  jan_code: string | null = null,
): RestoreMissingProduct => ({
  product_code: `K-${name}`,
  instore_code,
  previous: {
    name,
    jan_code,
    department_name: "糸",
    supplier_name: null,
    selling_price: 100,
    cost_price_centi: 5000,
    tax_rate: "10",
    stock_unit: "ball",
    stock_quantity: 1,
    stock_range: null,
    maker_code: null,
    is_discontinued,
  },
});
// 商品の名は重なる（UI-READ-D2）
const missing = [
  gone("糸3", "2412000000012", true),
  gone("糸4", null, false),
  gone("糸4", "2412000000029", false),
  gone("布1", "2412000000036", false, "4900000000013"),
  { ...gone("", "2412000000043", false), previous: null },
];
const back = { backup_created_at: "2026-12-20 23:00:00", missing_products: missing };

const $ = (id: string) => document.getElementById(id) as HTMLInputElement;
const text = (e?: Element | null) => e?.textContent?.replace(/\s+/g, " ").trim() ?? "";
/** 本物の browser と同じく、inert の中と、窓が出ている間の窓の外には届かない */
const click = async (e?: Element | null, after = 1000, detail = 1) => {
  if (!e) throw new Error("押す所が無い");
  vi.setSystemTime(Date.now() + after);
  const win = document.querySelector("dialog[open]");
  if (!e.closest("[inert]") && (!win || win.contains(e)))
    e.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail }));
  await settle();
};
const find = (box: string, t: string) =>
  [...(document.querySelector(box)?.querySelectorAll("button") ?? [])].find((x) => text(x) === t);
const press = async (box: string, t: string, after?: number) => {
  const b = find(box, t);
  if (!b) throw new Error(`「${t}」が無い: ${text(document.querySelector(box))}`);
  await click(b, after);
};
const rows = () =>
  [...$("ulist").querySelectorAll("tr")].map((r) => [...r.children].map(text).join(" "));
/** 日と時刻は、この切れ目でだけ折れる */
const parts = (css: string) => [...document.querySelectorAll(`${css} .nw`)].map(text);
const main = () => text($("upane").querySelector("strong"));
const win = () => ($("udlg").hasAttribute("open") ? text($("udlg")) : "");
const pane = () => text($("upane"));
/** 何も選んでいない右の面 */
const RULES = "バックアップの決まり毎日とる時刻12時15時16時このパソコンの保存先C:\\b";
const LAST = "12月21日 23時00分";
const BACK = "12月20日 23時00分";

const heard: Parameters<typeof document.addEventListener>[] = [];
const hear = document.addEventListener.bind(document);
async function open() {
  for (const a of heard.splice(0)) document.removeEventListener(...a);
  vi.useRealTimers();
  vi.resetModules();
  document.body.innerHTML = '<div id="root"></div>';
  mockIPC((cmd, args) => {
    const page = { total_count: 2, page: 1, per_page: 200 };
    const READS: Record<string, () => unknown> = {
      search_products: () => ({ items: world.goods, ...page }),
      list_suppliers_with_usage: () => [
        {
          id: 1,
          name: "甲社",
          default_wholesaler_id: null,
          product_count: 0,
          receiving_record_count: 0,
        },
      ],
      list_wholesalers: () => [],
      list_backups: () => world.pc,
      list_medium_backups: () => world.usb,
      inspect_backup: () =>
        world.looks((args as { request: { backup_path: string } }).request.backup_path),
      get_backup_screen_state: () => {
        if (world.made === false) throw err("internal");
        return {
          last_operation_at: world.last,
          restored_backup: world.made,
          auto_backup: world.auto,
          backup_time: world.time,
        };
      },
      get_effective_backup_dir: () => world.dir,
      get_auto_backup_failure: () => world.failure,
      "plugin:window|destroy": () => {
        quit++;
      },
    };
    if (cmd in READS) world.asked.push(cmd);
    if (cmd in READS) return world.slow[cmd]?.then(READS[cmd]) ?? READS[cmd]();
    if (!HELD.includes(cmd)) throw new Error(`知らない command ${cmd}`);
    return new Promise((ok, no) => sent.push({ cmd, args, ok, no }));
  });
  Object.assign(window, {
    __TAURI_INTERNALS__: {
      ...(window as unknown as { __TAURI_INTERNALS__: object }).__TAURI_INTERNALS__,
      metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
    },
  });
  await import("../../main");
  await vi.waitFor(
    () => {
      if (!document.querySelector("nav")) throw new Error(text(document.body));
    },
    { timeout: 20_000 },
  );
  vi.useFakeTimers({ now: new Date(2026, 11, 22, 16, 5) });
}
const visit = async () => {
  await open();
  await press("nav", "バックアップ");
};
/** 「もっと前に戻す」から、確かめまで進む */
const choose = async (t = BACK) => {
  if (find("#backup", "もっと前に戻す")) await press("#backup", "もっと前に戻す");
  await press("#ulist", t);
  await press("#upane", "この時点に戻す");
};
beforeEach(() => {
  document.addEventListener = (...a: (typeof heard)[number]) => {
    heard.push(a);
    hear(...a);
  };
  world = first();
  sent = [];
  checked = quit = reloads = 0;
  window.sessionStorage.clear();
  vi.spyOn(window.location, "reload").mockImplementation(() => {
    reloads++;
  });
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  expect(took()).toEqual([]);
});

it("UI-RST-D1・REQ-901: 初めは最新の 1 行。押すと全部。同じ名は、このパソコンの 1 行にまとめる", async () => {
  await visit();
  expect(text($("unow"))).toBe(`最後は、${LAST}です。`);
  expect(rows()).toEqual([`${LAST} このパソコン・USBメモリ`]);
  await press("#backup", "もっと前に戻す");
  expect(rows()).toEqual([
    `${LAST} このパソコン・USBメモリ`,
    `${BACK} このパソコン`,
    "11月1日 23時00分 USBメモリ",
  ]);
  // 同じ分の物が 2 つ在れば、秒も出す
  world.pc = [bak("1222 160440"), bak("1222 160410")];
  await press("#backup", "USBメモリをもう一度見る");
  expect(rows().slice(0, 2)).toEqual([
    "12月22日 16時04分40秒 このパソコン",
    "12月22日 16時04分10秒 このパソコン",
  ]);
  // 入り直すと、1 行に戻る
  await press("nav", "取引先");
  await press("nav", "バックアップ");
  expect(rows()).toHaveLength(1);
});

const hold = (cmd: string) =>
  new Promise<{ ok: () => Promise<void>; no: () => Promise<void> }>((give) => {
    world.slow = {
      [cmd]: new Promise<void>((ok, no) => {
        const then = (f: () => void) => () => {
          f();
          world.slow = {};
          return settle();
        };
        give({
          ok: then(ok),
          no: then(() => {
            no(err("internal"));
          }),
        });
      }),
    };
  });
it.each([
  ["list_backups", `${LAST} USBメモリ`],
  ["list_medium_backups", `${LAST} このパソコン`],
  ["get_backup_screen_state", `${LAST} このパソコン・USBメモリ`],
])(
  "UI-RST-D1・REQ-901: %s が済むまで、行を出さない。読めないと分かれば、済んだとする",
  async (cmd, row) => {
    const { goods } = world;
    world.goods = [];
    const blank = await hold(cmd);
    await visit();
    expect([rows(), text($("unow"))]).toEqual([[], "読んでいます。"]);
    await blank.ok();
    expect(rows()[0]).toBe(`${LAST} USBメモリ・このパソコン`);
    world.goods = goods;
    let late = await hold(cmd);
    await visit();
    expect([rows(), text($("unow"))]).toEqual([[], "読んでいます。"]);
    await late.no();
    expect([rows(), text($("unow"))]).toEqual([[row], "裏側の文（E-1）"]);
    late = await hold(cmd);
    await press("nav", "バックアップ");
    expect([rows(), text($("unow"))]).toEqual([[], "読んでいます。"]);
    await late.ok();
    expect(text($("unow"))).toBe(`最後は、${LAST}です。`);
    await press("#ulist", LAST);
    expect(pane()).toContain("最後の記録12月22日 16時00分12月21日 17時30分");
  },
);

it("UI-RST-D1・REQ-901: 今の内容を読み終えるまで、一覧を読み始めない。その間にとれた物も、先頭に出る", async () => {
  const late = await hold("get_backup_screen_state");
  await visit();
  const wants = () => world.asked.filter((x) => /^list_(medium_)?backups$/.test(x));
  expect(wants()).toEqual([]);
  world.pc = [bak("1222 160440"), ...world.pc];
  await late.ok();
  expect(wants()).toEqual(["list_backups", "list_medium_backups"]);
  expect(rows()).toEqual(["12月22日 16時04分 このパソコン"]);
});

it("UI-RST-D1・REQ-901: 遅れて来た USB メモリの物も、最新を決めるのと、こわれた物の代わりに使う", async () => {
  world.usb = [bak("1222 090000", "E:\\InventoryBackup"), ...world.usb];
  world.looks = (path) => (path.startsWith("E:") ? fine : broken);
  const late = await hold("list_medium_backups");
  await visit();
  expect(rows()).toEqual([]);
  await late.ok();
  expect(rows()).toEqual(["12月22日 9時00分 USBメモリ"]);
  await choose(LAST);
  expect(main()).toBe("この時点に戻しますか");
});

it("UI-RST-D1・REQ-901: このパソコンの一覧が 0 件でも、USB メモリの物を出す", async () => {
  world.pc = [];
  await visit();
  expect([rows(), text($("unow"))]).toEqual([[`${LAST} USBメモリ`], `最後は、${LAST}です。`]);
});

it("UI-RST-D1・REQ-901: 商品が 1 つも無ければ、USB メモリの物を先に出す。無ければ、差すように言う", async () => {
  world.goods = [];
  world.pc = [bak("1222 160400")]; // 起動の時に出来た、空の物
  await visit();
  expect(rows()).toEqual([
    `${LAST} USBメモリ`,
    "11月1日 23時00分 USBメモリ",
    "12月22日 16時04分 このパソコン",
  ]);
  world.usb = [];
  await press("#backup", "USBメモリをもう一度見る");
  expect(text($("unow"))).toBe("USBメモリを差してください。");
});

it("UI-RST-D1・REQ-901: 今より先の名の物しか無ければ、最新と言わず、全部を出す", async () => {
  world.pc = [bak("1222 230000")];
  world.usb = [];
  await visit();
  expect(rows()).toEqual(["12月22日 23時00分 このパソコン"]);
  expect(text($("unow"))).toBe("");
});

it("UI-RST-D1・REQ-901: 読み直しを始めたら、前の一覧を消す。使うのは、最後の読取りの返事だけ", async () => {
  await visit();
  await press("#backup", "もっと前に戻す");
  await press("#ulist", "11月1日 23時00分");
  await press("#upane", "この時点に戻す");
  const late: ((v: unknown) => void)[] = [];
  const slow = () => new Promise((ok) => late.push(ok)) as never;
  [world.pc, world.usb] = [slow(), slow()];
  await press("#backup", "USBメモリをもう一度見る");
  expect([rows(), text($("unow")), pane()]).toEqual([[], "読んでいます。", "バックアップの決まり"]);
  [world.pc, world.usb] = [first().pc, []];
  await press("#backup", "USBメモリをもう一度見る");
  const now = [`${LAST} このパソコン`, `${BACK} このパソコン`];
  expect(rows()).toEqual(now);
  late[0]([bak("1001 230000")]); // 前の読取りの返事
  late[1]([]);
  await settle();
  expect([rows(), text($("unow"))]).toEqual([now, `最後は、${LAST}です。`]);
});

it("UI-RST-D1・REQ-901: 今より先の名の物は、最新として出さない。年が違えば、年も出す", async () => {
  const old = { ...bak("1231 230000"), file_name: "inventory_backup_20251231_230000.db" };
  world.pc = [bak("1222 230000"), ...world.pc, { ...old, created_at: "2025-12-31 23:00:00" }];
  world.usb = [];
  await visit();
  expect(text($("unow"))).toBe(`最後は、${LAST}です。`);
  expect(rows()).toEqual([`${LAST} このパソコン`]);
  await press("#backup", "もっと前に戻す");
  expect(rows().slice(2)).toEqual([
    "2025年12月31日 23時00分 このパソコン",
    "12月22日 23時00分 このパソコン",
  ]);
});

it("UI-RST-D1・REQ-901: 一覧を読めないか、自動でとれていなければ、理由を出す", async () => {
  world.failure = { since: "", message: "自動のバックアップをとれませんでした" };
  await visit();
  const left = () => [text($("unow")), text($("uauto"))];
  expect(left()).toEqual([`最後は、${LAST}です。`, "自動のバックアップをとれませんでした"]);
  world.pc = Promise.reject(err("internal")) as never;
  await press("nav", "バックアップ");
  expect(left()).toEqual(["裏側の文（E-1）", "自動のバックアップをとれませんでした"]);
});

it("D-208: 右の枠の境目は、開いたときも、戻して読み直した後も、右の面の前に在る", async () => {
  const next = () => $("grip").nextElementSibling?.id;
  await visit();
  expect(next()).toBe("upane");
  await restored();
  expect([$("backup").hidden, next()]).toEqual([false, "upane"]);
});

it("UI-RST-D2・REQ-901: 今と戻した後を並べる。戻せない物は理由だけ", async () => {
  await visit();
  await press("#ulist", LAST);
  expect(pane()).toContain("商品の数21");
  expect(pane()).toContain("最後の記録12月22日 16時00分12月21日 17時30分");
  expect(parts("#upane h2")).toEqual(["12月21日", "23時00分"]);
  // 秒か年が付いても入るように、項目の名を上の段に置く
  expect(parts("#upane .tall td")).toEqual(["12月22日", "16時00分", "12月21日", "17時30分"]);
  for (const [v, t] of [
    [() => broken, "こわれています"],
    [() => ({ ...fine, newer_than_app: true }), "新しい版のアプリで作った"],
    [() => Promise.reject(err("validation")), "裏側の文（E-1）"],
  ] as const) {
    world.looks = v;
    await press("#ulist", LAST);
    expect(pane()).toContain(t);
    expect(find("#upane", "この時点に戻す")).toBeUndefined();
  }
});

it("UI-RST-D2・REQ-901: 最後の記録が同じ分で違えば、両方に秒まで出す", async () => {
  world.last = "2026-12-22T16:00:55";
  world.looks = () => ({ ...fine, last_operation_at: "2026-12-22T16:00:45" });
  await visit();
  await press("#ulist", LAST);
  expect(pane()).toContain("最後の記録12月22日 16時00分55秒12月22日 16時00分45秒");
  world.looks = () => ({ ...fine, last_operation_at: world.last });
  await press("#ulist", LAST);
  expect(pane()).toContain("最後の記録12月22日 16時00分12月22日 16時00分この時点に戻す");
});

it.each([
  ["こわれていれば", () => broken],
  ["読めなければ", () => Promise.reject(err("validation"))],
])("UI-RST-D2・REQ-901: パソコンの物が%s、同じ名の USB メモリの物を使う", async (_, bad) => {
  const looked: string[] = [];
  world.looks = (path) => {
    looked.push(path);
    return path.startsWith("E:") ? fine : bad();
  };
  await visit();
  await choose(LAST);
  expect(looked.map((x) => x[0])).toEqual(["C", "E"]);
  await press("#upane", `${LAST}に戻す`);
  await reply("ok", saved);
  expect(took()).toEqual(["create_backup", "restore_backup"]);
  expect(sent.at(-1)?.args).toMatchObject({ request: { backup_path: world.usb[0].file_path } });
});

it("UI-RST-D2・REQ-901: 商品が 1 つも無ければ、同じ名の物は USB メモリから確かめる", async () => {
  world.goods = [];
  // 商品が 1 つも無い物へも戻せる
  world.looks = () => ({ ...fine, product_count: 0 });
  await visit();
  await press("#ulist", LAST);
  expect(pane()).toContain("商品の数00");
  expect(find("#upane", "この時点に戻す")).toBeDefined();
  world.looks = (path) => ({ ...fine, product_count: path.startsWith("E:") ? 77 : 0 });
  await choose(LAST);
  expect(pane()).toContain("商品の数077");
  await press("#upane", `${LAST}に戻す`);
  await reply("ok", saved);
  expect(took()).toEqual(["create_backup", "restore_backup"]);
  expect(sent.at(-1)?.args).toMatchObject({ request: { backup_path: world.usb[0].file_path } });
});

it("UI-RST-D2・REQ-901: 商品が 1 つも無く、USB メモリにも無ければ、このパソコンの物で戻せる", async () => {
  world.goods = [];
  world.usb = [];
  world.looks = () => ({ ...fine, product_count: 77 });
  await visit();
  expect(text($("unow"))).toBe("USBメモリを差してください。");
  await choose(LAST);
  expect(pane()).toContain("商品の数077");
  await press("#upane", `${LAST}に戻す`);
  await reply("ok", saved);
  expect(took()).toEqual(["create_backup", "restore_backup"]);
  expect(sent.at(-1)?.args).toMatchObject({ request: { backup_path: world.pc[0].file_path } });
});

it.each([
  ["在る", "CEF"],
  ["1 つも無い", "EF"],
])(
  "UI-RST-D2・REQ-901: USB メモリが 2 本在り、1 本目の物がこわれていれば、2 本目の物を使う（商品が%s）",
  async (_, order) => {
    if (order === "EF") world.goods = [];
    world.usb = ["E", "F"].map((d) => bak("1221 230000", `${d}:\\InventoryBackup`));
    let looked = "";
    world.looks = (path) => {
      looked += path[0];
      return path.startsWith("F:") ? fine : broken;
    };
    await visit();
    await choose(LAST);
    expect(looked).toBe(order);
    await press("#upane", `${LAST}に戻す`);
    await reply("ok", saved);
    expect(took()).toEqual(["create_backup", "restore_backup"]);
    expect(sent.at(-1)?.args).toMatchObject({ request: { backup_path: world.usb[1].file_path } });
  },
);

it.each([
  ["このパソコンの物が新しい版", "C:", { ...fine, newer_than_app: true }, "新しい版のアプリで"],
  ["商品が無く、USB メモリの物が新しい版", "E:", { ...fine, newer_than_app: true }, "新しい版の"],
  ["商品が無く、USB メモリの物がこわれている", "E:", broken, "こわれています"],
  ["商品が無く、USB メモリの物を読めない", "E:", null, "裏側の文（E-1）"],
])(
  "UI-RST-D2・REQ-901: %sなら、その理由で止め、同じ名の別の物を使わない",
  async (_, dir, v, why) => {
    if (dir === "E:") world.goods = [];
    world.looks = (path) =>
      path.startsWith(dir) ? (v ?? Promise.reject(err("validation"))) : fine;
    await visit();
    await press("#ulist", LAST);
    expect(pane()).toContain(why);
    expect(find("#upane", "この時点に戻す")).toBeUndefined();
  },
);

it("UI-RST-D2・REQ-901: 確かめは、最後に選んだ 1 回だけを使う。選び直し、読み直し、出て戻ると捨てる", async () => {
  world.usb = [bak("1101 230000", "E:\\InventoryBackup")];
  await visit();
  const late: ((v: unknown) => void)[] = [];
  world.looks = () => ({ then: (f: (v: unknown) => void) => late.push(f) });
  await press("#backup", "もっと前に戻す");
  await press("#ulist", LAST);
  await press("#ulist", BACK); // 別の行
  late[1]({ ...fine, product_count: 7, last_operation_at: null });
  late[0](broken);
  await settle();
  expect(pane()).toContain("商品の数27");
  await press("#ulist", BACK); // 同じ行をもう一度
  await press("#ulist", BACK);
  late[3](broken);
  late[2](fine);
  await settle();
  expect(pane()).toContain("こわれています");
  // 確かめまで進んだ後に、USB メモリを抜いて読み直す
  world.looks = () => fine;
  await press("#ulist", "11月1日 23時00分");
  await press("#upane", "この時点に戻す");
  world.usb = [];
  await press("#backup", "USBメモリをもう一度見る");
  expect(pane()).toBe(RULES);
  await choose();
  await press("nav", "取引先");
  await press("nav", "バックアップ");
  expect(pane()).toBe(RULES);
});

it.each(["別の行を選ぶ", "画面を出る"])(
  "UI-RST-D2・REQ-901: 確かめの途中で%sと、前の行の、次の置き場を読まない",
  async (how) => {
    const looked: string[] = [];
    let late: (v: unknown) => void = () => undefined;
    world.looks = (path) => {
      looked.push(path);
      return looked.length > 1 ? fine : new Promise((ok) => (late = ok));
    };
    await visit();
    await press("#backup", "もっと前に戻す");
    await press("#ulist", LAST);
    if (how === "画面を出る") await press("nav", "取引先");
    else await press("#ulist", BACK);
    late(broken);
    await settle();
    expect(looked).toEqual(world.pc.map((b) => b.file_path).slice(0, how === "画面を出る" ? 1 : 2));
  },
);

it("UI-RST-D3・REQ-901: 2 度押しでも 1 回ずつ送る。残して、戻して、読み直す", async () => {
  await visit();
  await press("#backup", "もっと前に戻す");
  await press("#ulist", BACK);
  await press("#upane", "この時点に戻す");
  await press("#upane", `${BACK}に戻す`, 150); // 1 回目の押しの、2 回目
  expect(took()).toEqual([]);
  const b = find("#upane", `${BACK}に戻す`);
  await click(b);
  await click(b, 0);
  expect([took(), main()]).toEqual([["create_backup"], "今の内容を残しています"]);
  vi.advanceTimersByTime(600);
  expect($("lost").hidden).toBe(true); // 上の帯に「保存しています」を出さない
  await reply("ok", saved);
  expect([took(), main()]).toEqual([["restore_backup"], "戻しています"]);
  const { request } = sent.at(-1)?.args as { request: Record<string, string> };
  expect(request.backup_path).toBe(bak("1220 230000").file_path);
  await press("nav", "取引先");
  await click($("ugo"));
  expect([$("backup").hidden, took()]).toEqual([false, []]);
  await reply("ok", back);
  expect([took(), reloads, main()]).toEqual([[], 1, "戻しています"]);
  // 読み直しが遅れても、古い画面は動かない
  await press("nav", "取引先");
  await click($("ugo"));
  expect([$("backup").hidden, took()]).toEqual([false, []]);
});

it("UI-WRITE-D1・REQ-901: 左の行を押した後は、右の面の押しをすぐ受ける", async () => {
  await visit();
  await press("#ulist", LAST);
  await press("#upane", "この時点に戻す", 200);
  expect(main()).toBe("この時点に戻しますか");
});

it.each([
  ["断り", err("validation"), "裏側の文（E-1）"],
  ["失敗", err("internal"), "裏側の文（E-1）"],
  ["例外", new Error("届かない"), ""],
])(
  "D-032・REQ-901: 今の内容を残せなければ止まる（%s）。「残さずに戻す」を押したときだけ戻す",
  async (_, e, why) => {
    await visit();
    await choose();
    await press("#upane", `${BACK}に戻す`);
    await reply("no", e);
    expect(text($("upane").querySelector(".ask"))).toBe(
      `今の内容を残せません${why}このまま戻すと、今の内容は取り返せません。残さずに戻すやめる`,
    );
    expect(document.activeElement).toBe($("upane").querySelector("h2"));
    expect($("lost").hidden).toBe(true);
    await press("#upane", "残さずに戻す", 150); // 早すぎる押し
    expect(took()).toEqual(["create_backup"]);
    await press("#upane", "やめる");
    expect([took(), pane()]).toEqual([[], RULES]);
    await choose();
    await press("#upane", `${BACK}に戻す`);
    await reply("no", e);
    await press("#upane", "残さずに戻す");
    expect(main()).toBe("戻しています");
    expect(took()).toEqual(["create_backup", "restore_backup"]);
  },
);

it.each(["internal", "restore_failed_recovered"])(
  "MNT-01-D4・REQ-901: %s は元のまま。続けられる",
  async (kind) => {
    await visit();
    await choose();
    await press("#upane", `${BACK}に戻す`);
    await reply("ok", saved);
    await reply("no", err(kind));
    expect([took().length, win(), reloads]).toEqual([2, "", 0]);
    expect(text($("uwill"))).toBe("戻せませんでした。データは、元のままです。（E-1）");
    expect($("lost").hidden).toBe(true);
    expect(pane()).toBe(RULES);
    await choose();
    expect(text($("uwill"))).toBe("");
    await press("#upane", `${BACK}に戻す`);
    expect(took()).toEqual(["create_backup"]);
  },
);

it.each([
  ["開けない", err("restore_failed_unrecoverable"), "（E-1）"],
  ["確定したか分からない", err("restore_durability_unknown"), "（E-1）"],
  ["断り", err("validation"), "（E-1）"],
  ["文字だけ", "引数が違う", ""],
  ["例外", new Error("返事を読めない"), ""],
])("MNT-01-D4・REQ-901: %s は、戻せたかが分からない。閉じるほかは押せない", async (_, e, id) => {
  await visit();
  await choose();
  await press("#upane", `${BACK}に戻す`);
  await reply("ok", saved);
  await reply("no", e);
  expect(took()).toHaveLength(2);
  expect($("udlg").getAttribute("closedby")).toBe("none");
  expect(win()).toBe(
    `アプリを開き直してください戻せたかを、確かめられませんでした。${id}開き直しても始まらないときは、出てくる案内のとおりにしてください。アプリを閉じる`,
  );
  expect([...$("udlg").querySelectorAll("button")].map(text)).toEqual(["アプリを閉じる"]);
  await press("nav", "商品");
  await click($("ugo"));
  expect([$("backup").hidden, reloads]).toEqual([false, 0]);
  await press("#udlg", "アプリを閉じる");
  expect(quit).toBe(1);
});

it("UI-RST-D4・REQ-901: 戻した後に窓を読み直せなければ、戻したと言い、閉じるほかは押せない", async () => {
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  vi.spyOn(window.location, "reload").mockImplementation(() => {
    throw new Error("読み直せない");
  });
  await visit();
  await choose();
  await press("#upane", `${BACK}に戻す`);
  await reply("ok", saved);
  await reply("ok", back);
  expect(took()).toHaveLength(2);
  expect($("lost").hidden).toBe(true); // 「もう一度保存」も「保存しない」も出さない
  expect(win()).toBe(
    "アプリを開き直してください戻しました。窓を読み直せませんでした。開き直しても始まらないときは、出てくる案内のとおりにしてください。アプリを閉じる",
  );
  await press("nav", "取引先");
  expect([$("backup").hidden, took()]).toEqual([false, []]);
  await press("#udlg", "アプリを閉じる");
  expect(quit).toBe(1);
});

/** 戻して、読み直す。読み直した後の一覧には、戻す前の物が在る */
const restored = async (v: object = back) => {
  await visit();
  await choose();
  // 本物の mouse と同じく、ボタンの中の字を押す
  expect(parts("#upane [data-act=urun]")).toEqual(["12月20日", "23時00分に戻す"]);
  await click(document.querySelector("#upane [data-act=urun] .nw"));
  await reply("ok", saved);
  await reply("ok", v);
  expect([took().length, reloads]).toEqual([2, 1]);
  world.pc = [kept, ...world.pc];
  world.made = "";
  await open();
  expect($("backup").hidden).toBe(false);
  await press("nav", "バックアップ"); // 時計を偽の物に替えたので、もう一度入る
};
const wait = () => vi.advanceTimersByTimeAsync(5000);
it("UI-RST-D4・REQ-901: 読み直した後に、結果と、新しいバックアップの今が出る。とれなくても閉じられる", async () => {
  await restored();
  expect(pane()).toMatch(new RegExp(`^戻しました${BACK}の時点`));
  expect(parts("#upane p")).toEqual(["12月20日", "23時00分の時点"]);
  // 戻す前の物も、後の名の物も、「とりました」にしない
  world.pc = [bak("1222 230000"), bak("1222 160530"), ...world.pc];
  await wait();
  expect(pane()).toContain("新しいバックアップこの後、自動でとります");
  expect(pane()).toContain(
    "消えた商品 5糸3（廃番）2412000000012糸4番号なし糸42412000000029布14900000000013名前が分からない商品2412000000043",
  );
  expect(pane()).toContain(
    "読み取っても商品が表示されないラベルは、貼り替えるか、はがしてください。",
  );
  world.failure = { since: "", message: "自動のバックアップをとれませんでした" };
  await wait();
  expect(pane()).toContain("とれません。自動で、とり直します");
  expect(pane()).toContain("自動のバックアップをとれませんでした");
  expect(find("#upane", "閉じる")).toBeDefined();
  // とったかを読めなくても、とれない理由は出す
  world.made = false;
  world.failure = { since: "", message: "別の理由" };
  world.asked = [];
  await wait();
  expect(pane()).toContain("別の理由");
  expect(lists()).toBe(0);
  // とれたら、前の理由は出さない
  world.made = bak("1222 160600").file_name;
  await wait();
  expect(pane()).toContain("新しいバックアップとりました");
  expect(pane()).not.toContain("別の理由");
  world.failure = null;
  await press("nav", "バックアップ");
  await press("#upane", "戻す前の内容に戻す");
  expect(pane()).toContain("12月22日 16時05分10秒"); // 同じ分に、後から出来た物が在っても
  // ほかの画面へ移って戻っても、閉じるまで残る
  await press("nav", "取引先");
  await press("nav", "バックアップ");
  expect(pane()).toContain("の時点新しいバックアップ");
  await press("#upane", "閉じる");
  expect(pane()).not.toContain("の時点新しいバックアップ");
  await open();
  expect($("goods").hidden).toBe(false);
});

/** 戻した後の 1 本が、16 時 6 分にできた */
const made = () => {
  vi.setSystemTime(new Date(2026, 11, 22, 16, 6, 30));
  world.made = bak("1222 160600").file_name;
  world.failure = null;
  world.pc = [bak("1222 160600"), ...world.pc];
  world.asked = [];
};
const lists = () => world.asked.filter((x) => x === "list_backups").length;
it.each([false, true])(
  "UI-RST-D4・REQ-901: とれたら、一覧も 1 回だけ読み直す（先に結果を閉じた: %s）",
  async (closed) => {
    world.failure = { since: "", message: "自動のバックアップをとれませんでした" };
    await restored();
    expect(text($("uauto"))).toBe("自動のバックアップをとれませんでした");
    if (closed) await press("#upane", "閉じる");
    made();
    await wait();
    expect([text($("unow")), text($("uauto"))]).toEqual(["最後は、12月22日 16時06分です。", ""]);
    expect(rows()).toEqual(["12月22日 16時06分 このパソコン"]);
    expect(pane()).toContain(
      closed ? "バックアップの決まり" : `戻しました${BACK}の時点新しいバックアップとりました`,
    );
    await wait();
    expect(lists()).toBe(1);
  },
);

it("UI-RST-D1・REQ-901: 画面を出るか入り直した後は、前の読取りが、次の要求を出さない", async () => {
  await restored();
  world.asked = [];
  let late = await hold("get_backup_screen_state");
  await press("nav", "バックアップ");
  await press("nav", "取引先");
  await late.ok();
  expect(lists()).toBe(0);
  late = await hold("get_backup_screen_state");
  await press("nav", "バックアップ");
  world.slow = {};
  await press("nav", "バックアップ");
  await late.ok();
  expect(lists()).toBe(1);
  // 印を見ている間に出れば、次は見ない
  await press("nav", "取引先");
  world.asked = [];
  await wait();
  expect(world.asked).toEqual([]);
});

it("UI-RST-D4・REQ-901: 行を選んだ後は、とれたかを見ない。戻し終わってから見直し、失敗の文は残す", async () => {
  await restored();
  vi.setSystemTime(new Date(2026, 11, 22, 16, 6));
  await press("#upane", "戻す前の内容に戻す");
  made();
  await wait();
  expect([world.asked, pane()]).toEqual([[], expect.stringContaining("商品の数21")]);
  await press("#upane", "この時点に戻す");
  await press("#upane", "12月22日 16時05分に戻す");
  await wait();
  expect(main()).toBe("今の内容を残しています");
  await reply("no", err("validation"));
  await wait();
  expect(main()).toBe("今の内容を残せません");
  await press("#upane", "残さずに戻す");
  await wait();
  expect([took(), main(), lists()]).toEqual([
    ["create_backup", "restore_backup"],
    "戻しています",
    0,
  ]);
  world.made = "";
  await reply("no", err("restore_failed_recovered"));
  made();
  await wait();
  expect(text($("unow"))).toBe("最後は、12月22日 16時06分です。");
  expect(text($("uwill"))).toBe("戻せませんでした。データは、元のままです。（E-1）");
});

it.each(["確かめの面", "残せない面"])(
  "UI-RST-D4・REQ-901: %sで「やめる」を押すと、選びを外し、とれたかをまた見る",
  async (where) => {
    await restored();
    await choose(LAST);
    if (where === "残せない面") {
      await press("#upane", `${LAST}に戻す`);
      await reply("no", err("internal"));
      expect(took()).toEqual(["create_backup"]);
    }
    await press("#upane", "やめる");
    expect(pane()).toContain(`戻しました${BACK}の時点`);
    made();
    await wait();
    expect([text($("unow")), lists()]).toEqual(["最後は、12月22日 16時06分です。", 1]);
  },
);

it("UI-RST-D4・REQ-901: 行を選ぶ前に見始めた返事は、選んだ後に来ても使わない", async () => {
  await restored();
  vi.setSystemTime(new Date(2026, 11, 22, 16, 6));
  const late = await hold("get_backup_screen_state");
  await wait();
  await press("#upane", "戻す前の内容に戻す");
  made();
  await late.ok();
  expect([pane(), lists()]).toEqual([expect.stringContaining("商品の数21"), 0]);
});

it("UI-RST-D4・REQ-901: 残さずに戻すと、「戻す前の内容に戻す」を出さない", async () => {
  await restored();
  await choose(LAST);
  await press("#upane", `${LAST}に戻す`);
  await reply("no", err("internal"));
  await press("#upane", "残さずに戻す");
  await reply("ok", back);
  expect(took()).toEqual(["create_backup", "restore_backup"]);
  await open();
  await press("nav", "バックアップ");
  expect(pane()).toContain("の時点新しいバックアップ");
  expect(find("#upane", "戻す前の内容に戻す")).toBeUndefined();
});

it("UI-RST-D4・REQ-901: 「戻す前の内容に戻す」は、残した物そのものを戻す。このパソコンに無ければ出さない", async () => {
  await restored();
  world.goods = [];
  world.usb = [{ ...kept, file_path: `E:\\InventoryBackup\\${kept.file_name}` }];
  await open();
  await press("nav", "バックアップ");
  await press("#upane", "戻す前の内容に戻す");
  await press("#upane", "この時点に戻す");
  await press("#upane", "12月22日 16時05分に戻す");
  await reply("ok", saved);
  expect(took()).toEqual(["create_backup", "restore_backup"]);
  expect(sent.at(-1)?.args).toMatchObject({ request: { backup_path: kept.file_path } });
  await reply("ok", back);
  world.goods = first().goods;
  await open();
  await press("nav", "バックアップ");
  // こわれていても、同じ名の USB メモリの物は使わない
  world.looks = (path) => (path.startsWith("C:") ? broken : fine);
  await press("#upane", "戻す前の内容に戻す");
  expect(pane()).toContain("こわれています");
  world.pc = [];
  await press("nav", "バックアップ");
  expect(rows()).toEqual(["12月22日 16時05分 USBメモリ"]);
  expect(pane()).toContain("の時点新しいバックアップ");
  expect(find("#upane", "戻す前の内容に戻す")).toBeUndefined();
});

it("UI-RST-D4・REQ-901: 新しいパソコンで戻した後は、分からないことを言う。残せなかったときは、戻す前の物を勧めない", async () => {
  world.goods = [];
  await visit();
  await press("#ulist", LAST);
  await press("#upane", "この時点に戻す");
  await press("#upane", `${LAST}に戻す`);
  await reply("no", err("internal"));
  await press("#upane", "残さずに戻す");
  await reply("ok", { backup_created_at: "2026-12-21 23:00:00", missing_products: [] });
  expect([took().length, reloads]).toEqual([2, 1]);
  world.made = "";
  await open();
  await press("nav", "バックアップ");
  expect(pane()).toContain(`${LAST}より後に登録した商品は、このパソコンからは分かりません。`);
  expect(pane()).not.toContain("消えた商品");
  expect(find("#upane", "戻す前の内容に戻す")).toBeUndefined();
});

it("MNT-01-D19・REQ-901: 戻すたびに、違う番号を付ける。窓を読み直しても、時計が同じでも重ならない", async () => {
  const ids: unknown[] = [];
  for (let k = 0; k < 3; k++) {
    await visit();
    for (const fails of [true, false]) {
      await choose();
      await press("#upane", `${BACK}に戻す`);
      vi.setSystemTime(new Date(2026, 11, 22, 17, 0));
      await reply("ok", saved);
      ids.push((sent.at(-1)?.args as { request: { request_id: string } }).request.request_id);
      expect(took()).toEqual(["create_backup", "restore_backup"]);
      if (fails) await reply("no", err("restore_failed_recovered"));
    }
    await reply("ok", back);
  }
  expect(ids.filter(Boolean)).toHaveLength(6);
  expect(new Set(ids).size).toBe(6);
});

const full = (f: () => Promise<void>) => async () => {
  const real = window.sessionStorage;
  const store = {
    getItem: (k: string) => real.getItem(k),
    removeItem: (k: string) => {
      real.removeItem(k);
    },
    setItem: () => {
      throw new Error("いっぱい");
    },
  };
  Object.defineProperty(window, "sessionStorage", { value: store, configurable: true });
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  await f().finally(() => {
    Object.defineProperty(window, "sessionStorage", { value: real, configurable: true });
  });
};
it("UI-RST-D4・REQ-901: 結果を置けないか、返事の形が違っても、読み直す。前の結果を、次の結果として出さない", async () => {
  await restored();
  await full(async () => {
    for (const v of [back, null]) {
      reloads = 0;
      await visit();
      await choose(LAST);
      await press("#upane", `${LAST}に戻す`);
      await reply("ok", saved);
      await reply("ok", v);
      expect([took().length, reloads]).toEqual([2, 1]);
      await press("nav", "取引先");
      expect($("backup").hidden).toBe(false);
    }
  })();
  await visit();
  expect(pane()).toBe(RULES);
});

it.each(["前の結果を消せ", "番号を作れ"])(
  "UI-RST-D3・REQ-901: %sなければ、戻さずに、選び直せる形へ戻る",
  async (what) => {
    await restored();
    await choose(LAST);
    await press("#upane", `${LAST}に戻す`);
    const real = window.sessionStorage;
    const fail = () => {
      throw new Error("できない");
    };
    const id = vi.spyOn(crypto, "randomUUID");
    if (what === "番号を作れ") id.mockImplementation(fail);
    else
      Object.defineProperty(window, "sessionStorage", {
        value: { removeItem: fail },
        configurable: true,
      });
    await reply("ok", saved);
    Object.defineProperty(window, "sessionStorage", { value: real, configurable: true });
    id.mockRestore();
    expect(took()).toEqual(["create_backup"]);
    expect([pane(), $("lost").hidden]).toEqual([RULES, true]);
    expect(text($("uwill"))).toMatch(/^戻せませんでした。データは、元のままです。/);
    await choose(LAST);
    await press("#upane", `${LAST}に戻す`);
    expect(took()).toEqual(["create_backup"]);
  },
);

it("UI-RST-D3・REQ-901: USB メモリの物から戻して元のままなら、差さっているかを見るように言う", async () => {
  await visit();
  await press("#backup", "もっと前に戻す");
  await press("#ulist", "11月1日 23時00分");
  await press("#upane", "この時点に戻す");
  await press("#upane", "11月1日 23時00分に戻す");
  await reply("ok", saved);
  await reply("no", err("restore_failed_recovered"));
  expect(took()).toHaveLength(2);
  expect(text($("uwill"))).toBe(
    "戻せませんでした。データは、元のままです。（E-1）USBメモリが差さっているか、確かめてください。",
  );
});

it("UI-RST-D7・REQ-901: 今すぐバックアップ。2 度押しでも 1 回。とった物が右の面と一覧に出る。失敗は上の帯、断りは下の帯に出る", async () => {
  await visit();
  await click($("ugo"));
  await click($("ugo"), 0);
  world.pc = [kept, ...world.pc];
  const late = await hold("list_medium_backups");
  vi.setSystemTime(new Date(2026, 11, 22, 16, 5, 10));
  await reply("ok", saved);
  await click($("ugo"), 150);
  // USB メモリの一覧が遅くても、とれたことと時刻は先に出る。下の帯には重ねない
  const DONE = "バックアップしました12月22日 16時05分閉じる";
  expect([took(), pane(), text($("uwill"))]).toEqual([["create_backup"], DONE, ""]);
  expect(onTitle()).toBe(true);
  await late.ok();
  expect(rows()).toEqual(["12月22日 16時05分 このパソコン"]);
  expect(pane()).toBe(DONE);
  await click($("ugo"));
  expect(pane()).toBe(RULES); // 次をとる間も、とれなかった後も、前の「しました」を残さない
  await reply("no", err("validation"));
  expect([took().length, text($("uwill")), pane()]).toEqual([1, "裏側の文", RULES]);
  await click($("ugo"));
  expect(text($("uwill"))).toBe(""); // 待つ間も、失敗した後も、前の文を残さない
  await reply("no", err("internal"));
  expect(took()).toHaveLength(1);
  expect(text($("lost"))).toContain("保存できませんでした。（E-1）");
  expect(pane()).toBe(RULES);
  await press("#lost", "もう一度保存"); // 送り直してとれたら、同じ結果を出す
  // このパソコンの一覧だけ読めず、同じ分の別の物が USB メモリに在る。どちらにも秒を出し、選んだ後も見分けられる
  world.usb = [bak("1222 160510", "E:\\InventoryBackup")];
  const lost = await hold("list_backups");
  await reply("ok", { ...saved, ...bak("1222 160520") });
  await lost.no();
  expect([took(), text($("unow"))]).toEqual([["create_backup"], "裏側の文（E-1）"]);
  expect(pane()).toBe("バックアップしました12月22日 16時05分20秒閉じる");
  expect(rows()).toEqual(["12月22日 16時05分10秒 USBメモリ"]);
  await press("#ulist", "12月22日 16時05分10秒");
  await press("#upane", "この時点に戻す");
  expect(parts("#upane :is(h2, [data-act=urun])")).toEqual([
    ...["12月22日", "16時05分10秒"],
    ...["12月22日", "16時05分10秒に戻す"],
  ]);
});

it("UI-RST-D7・REQ-901: とれた結果は、閉じるか、行を選ぶか、入り直すと外れる。戻した結果の上に出したら、閉じるとそれに戻る", async () => {
  const take = async (min: number) => {
    vi.setSystemTime(new Date(2026, 11, 22, 16, min, 10));
    await click($("ugo"));
    const b = bak(`1222 160${min}11`);
    world.pc = [b, ...world.pc];
    await reply("ok", { ...saved, ...b });
    expect(took()).toEqual(["create_backup"]);
    expect(pane()).toBe(`バックアップしました12月22日 16時0${min}分閉じる`);
  };
  await visit();
  await take(6);
  await press("#upane", "閉じる");
  expect([pane(), onTitle()]).toEqual([RULES, true]);
  await take(7);
  await press("#ulist", "12月22日 16時07分");
  expect(pane()).toContain("この時点に戻す");
  await press("#upane", "この時点に戻す");
  await press("#upane", "やめる");
  expect(pane()).toBe(RULES);
  await take(8);
  await press("nav", "取引先");
  await press("nav", "バックアップ");
  expect(pane()).toBe(RULES);
  world = first();
  // 戻す前に残した物（10 秒）、自分でとった物（20 秒）、自動の物（30 秒）が、同じ分に並ぶ
  await restored();
  const [mine, auto] = [bak("1222 160520"), bak("1222 160530")];
  const DONE = "バックアップしました12月22日 16時05分20秒閉じる";
  await click($("ugo"));
  world.pc = [mine, ...world.pc];
  vi.setSystemTime(new Date(2026, 11, 22, 16, 5, 21));
  await reply("ok", { ...saved, ...mine });
  expect([took().length, pane()]).toEqual([1, DONE]);
  world.pc = [auto, ...world.pc];
  world.made = auto.file_name;
  vi.setSystemTime(new Date(2026, 11, 22, 16, 5, 31));
  await wait();
  expect([rows(), pane()]).toEqual([["12月22日 16時05分30秒 このパソコン"], DONE]);
  await press("#upane", "閉じる");
  expect(pane()).toContain(`戻しました${BACK}の時点新しいバックアップとりました`);
  // 次をとれなかった文が下の帯に在っても、閉じるのは戻した結果
  await click($("ugo"));
  await reply("no", err("validation"));
  expect([took().length, text($("uwill"))]).toEqual([1, "裏側の文"]);
  await press("#upane", "閉じる");
  expect(pane()).toBe(RULES);
});

/** 今とった時刻の分 */
const AT = "12月22日 16時05分";
const got = (sec: string) => `バックアップしました${AT}${sec}閉じる`;
/** slow の一覧の返事を待たせたまま、sec 秒にとる */
const takeAt = async (sec: number, slow: string) => {
  await click($("ugo"));
  const late = await hold(slow);
  const b = bak(`1222 1605${sec}`);
  world.pc = [b, ...world.pc];
  vi.setSystemTime(new Date(2026, 11, 22, 16, 5, sec + 1));
  await reply("ok", { ...saved, ...b });
  expect(took()).toEqual(["create_backup"]);
  return late;
};
it("UI-RST-D7・REQ-901: 前から在る同じ分の物が在れば、一覧を読み直す間も秒を出す。その物が消えたら出さない", async () => {
  const again = async () => {
    await press("nav", "取引先");
    await press("nav", "バックアップ");
  };
  await restored(); // 戻す前に残した 10 秒の物が、もう一覧に在る
  const late = await takeAt(20, "list_medium_backups");
  expect(pane()).toBe(got("20秒"));
  await late.ok();
  expect(pane()).toBe(got("20秒"));
  world.pc = [kept]; // 今とった物が一覧に出なくても数える
  await again();
  expect(rows()).toEqual([`${AT}10秒 このパソコン`]);
  world.pc = [bak("1222 160520")];
  await again();
  expect(rows()).toEqual([`${AT} このパソコン`]);
});

it("UI-RST-D7・REQ-901: 結果を閉じた後に、このパソコンの一覧だけが読めなくても、USB メモリの物と見分ける", async () => {
  world.usb = [bak("1222 160510", "E:\\InventoryBackup")];
  await visit();
  const late = await takeAt(20, "list_backups");
  expect(pane()).toBe(got("20秒"));
  await press("#upane", "閉じる");
  await late.no();
  expect(rows()).toEqual([`${AT}10秒 USBメモリ`]);
});

it("UI-RST-D7・REQ-901: 同じ分の別の物が無ければ、読む間も、読めた後も、読めなかった後も、秒を出さない", async () => {
  await visit();
  const late = await takeAt(20, "list_medium_backups");
  expect(pane()).toBe(got(""));
  await late.ok();
  expect([pane(), rows()]).toEqual([got(""), [`${AT} このパソコン`]]);
  world = first();
  await visit();
  const lost = await takeAt(20, "list_backups");
  expect(pane()).toBe(got(""));
  await lost.no();
  expect(pane()).toBe(got(""));
});

it("UI-RST-D7・REQ-901: このパソコンの一覧が読めない間も、前に読めた物と、続けてとった物を数える", async () => {
  await restored();
  const late = await takeAt(20, "list_backups");
  await late.no();
  expect(pane()).toBe(got("20秒"));
  world = first();
  await visit();
  await takeAt(20, "list_backups");
  expect(pane()).toBe(got(""));
  await takeAt(30, "list_backups"); // 20 秒の物は、まだ一覧で読めていない
  expect(pane()).toBe(got("30秒"));
});

// ---- 決まり
const times = () => document.querySelector<HTMLSelectElement>("#utime");
/** 選んである時刻。欄が無ければ null。selectedOptions は、happy-dom が初めの答えを覚えたまま返す */
const time = () => {
  const s = times();
  return s && text(s.options[s.selectedIndex]);
};
/** 本物の browser と同じく、inert の中の欄は選べない */
const set = async (t: string) => {
  const s = times();
  const k = [...(s?.options ?? [])].findIndex((o) => text(o) === t);
  if (!s || k < 0) throw new Error(`「${t}」が無い: ${pane()}`);
  if (s.closest("[inert]")) return;
  s.focus();
  s.selectedIndex = k;
  s.dispatchEvent(new Event("change", { bubbles: true }));
  await settle();
};
const onTitle = () => document.activeElement === $("upane").querySelector("h2");
const READS = [
  "get_backup_screen_state",
  "get_auto_backup_failure",
  "get_effective_backup_dir",
  "list_backups",
  "list_medium_backups",
];

it.each([
  ["16:00", "16時", ["12時", "15時", "16時"]],
  ["23:00", "23時", ["23時", "12時", "15時", "16時"]],
  ["09:30", "9時30分", ["9時30分", "12時", "15時", "16時"]],
  [null, "決まった時刻にはとりません", ["決まった時刻にはとりません", "12時", "15時", "16時"]],
])("UI-RST-D6・REQ-901: 毎日とる時刻が %s なら「%s」と出す", async (saved, shown, all) => {
  world.time = saved;
  await visit();
  expect(time()).toBe(shown);
  expect([...(times()?.options ?? [])].map(text)).toEqual(all);
  expect(pane()).toContain("このパソコンの保存先C:\\b");
  expect(text($("uoff"))).toBe("");
});

it("UI-RST-D6・UI-RST-D1・REQ-901: 自動を切ってあれば、そう言い、時刻を出さない。戻した後の 1 本のことは、別に出す", async () => {
  world.auto = false;
  await restored();
  const seen = () => [text($("uoff")), text($("uauto")), time()];
  const off = "毎日の自動バックアップは切ってあります。";
  // 1 本を待つ間
  expect(seen()).toEqual([off, "", null]);
  expect(pane()).toContain("新しいバックアップこの後、自動でとります");
  // とれないとき
  world.failure = { since: "", message: "自動のバックアップをとれませんでした" };
  await wait();
  expect(seen()).toEqual([off, "自動のバックアップをとれませんでした", null]);
  expect(pane()).toContain("とれません。自動で、とり直します自動のバックアップをとれませんでした");
  // とれた後
  made();
  await wait();
  expect(seen()).toEqual([off, "", null]);
  expect(pane()).toContain("新しいバックアップとりました");
  await press("#upane", "閉じる");
  expect(pane()).toBe("バックアップの決まりこのパソコンの保存先C:\\b");
});

it("UI-RST-D6・UI-WRITE-D1・REQ-901: 選んだ時刻だけを送り、書けたら全部を読み直して見せる", async () => {
  await visit();
  world.asked = [];
  await set("12時");
  await set("15時"); // 返事を待つ間は、選べない
  expect([took(), time(), world.asked]).toEqual([["update_setting"], "16時", []]);
  expect(sent.at(-1)?.args).toEqual({ request: { key: "backup_time", value: "12:00" } });
  // 読み直した物は、どれも前と違う
  Object.assign(world, { ...first(), time: "12:00", dir: "C:\\c", pc: [bak("1222 120000")] });
  world.usb = [bak("1222 120000", "E:\\InventoryBackup")];
  world.failure = { since: "", message: "新しい理由" };
  await reply("ok", null);
  expect(world.asked).toEqual(READS);
  expect([time(), text($("uwill")), onTitle()]).toEqual(["12時", "毎日12時にとります。", true]);
  expect([text($("uauto")), rows()]).toEqual([
    "新しい理由",
    ["12月22日 12時00分 このパソコン・USBメモリ"],
  ]);
  expect(pane()).toContain("このパソコンの保存先C:\\c");
  // 返事を受けてから選んだ物は、どれも、その時刻を送る
  for (const [t, value] of [
    ["15時", "15:00"],
    ["16時", "16:00"],
  ]) {
    await set(t);
    expect(took()).toEqual(["update_setting"]);
    expect(sent.at(-1)?.args).toEqual({ request: { key: "backup_time", value } });
    world.time = value;
    await reply("ok", null);
    expect([time(), text($("uwill"))]).toEqual([t, `毎日${t}にとります。`]);
  }
  // 下の帯の文は、画面を出るまで
  await press("nav", "取引先");
  await press("nav", "バックアップ");
  expect([time(), text($("uwill"))]).toEqual(["16時", ""]);
});

it("UI-RST-D6・UI-WRITE-D3・REQ-901: 書けなければ、前の時刻のまま。もう一度保存は、同じ物を送る", async () => {
  await visit();
  const same = { request: { key: "backup_time", value: "12:00" } };
  await set("12時");
  await reply("no", err("internal"));
  expect([$("lost").hidden, time(), text($("uwill"))]).toEqual([false, "16時", ""]);
  expect(text($("lost"))).toContain("毎日とる時刻を保存できませんでした。");
  await click($("lostdo"));
  expect([took(), sent.at(-1)?.args]).toEqual([["update_setting", "update_setting"], same]);
  await reply("no", err("internal"));
  expect([$("lost").hidden, time()]).toEqual([false, "16時"]);
  await click($("lostgo"));
  expect([$("lost").hidden, time(), text($("uwill")), onTitle()]).toEqual([true, "16時", "", true]);
  // 断られたら、理由を出す
  await set("12時");
  await reply("no", err("validation"));
  expect([$("lost").hidden, time(), text($("uwill"))]).toEqual([true, "16時", "裏側の文"]);
  expect(onTitle()).toBe(true);
  expect(took()).toEqual(["update_setting"]);
});

/** 戻した結果を閉じて、時刻を選べる所。1 本は、まだとれていない */
const waiting = async () => {
  await restored();
  await press("#upane", "閉じる");
};
it("UI-RST-D6・UI-WRITE-D11・REQ-901: 返事を失ったら今の時刻を読み、書けていれば書けたと言い、いなければ送り直す", async () => {
  await waiting();
  await set("12時");
  world.time = "12:00";
  await reply("no", new Error("届かない"));
  expect(took()).toEqual(["update_setting"]);
  expect([$("lost").hidden, time(), text($("uwill"))]).toEqual([
    true,
    "12時",
    "毎日12時にとります。",
  ]);
  await set("15時");
  await reply("no", new Error("届かない"));
  expect(took()).toEqual(["update_setting", "update_setting"]);
  // 送り直した返事を待つ間も、欄は先に替わらない
  world.time = "15:00";
  await wait();
  expect(time()).toBe("12時");
  world.time = "12:00";
  await reply("no", new Error("届かない"));
  expect([$("lost").hidden, time()]).toEqual([false, "12時"]);
  // 「保存しない」の後は、読めるまで待つ。欄は、読んだ時刻になり、送り直さない
  world.made = false;
  await click($("lostgo"));
  expect(text($("lost"))).toContain("毎日とる時刻を読めませんでした。");
  made();
  world.time = "16:00";
  await click($("lostdo"));
  expect([$("lost").hidden, time(), text($("uwill")), onTitle()]).toEqual([true, "16時", "", true]);
  expect(took()).toEqual([]);
  // 止めていた、印を見る読取りが続く
  await wait();
  expect(rows()).toEqual(["12月22日 16時06分 このパソコン"]);
  // 書けていたと分かれば、「保存しない」を押した後でも、書けたと言う
  await set("12時");
  await reply("no", err("internal"));
  world.time = "12:00";
  await click($("lostgo"));
  expect([time(), text($("uwill"))]).toEqual(["12時", "毎日12時にとります。"]);
  expect(took()).toEqual(["update_setting"]);
});

it("UI-RST-D6・REQ-901: 返事を待つ間は、欄の時刻が先に替わらない。断られたら、印を見る続きに戻る", async () => {
  await waiting();
  await set("12時");
  made();
  world.time = "12:00";
  await wait();
  expect([time(), world.asked]).toEqual(["16時", []]);
  world.time = "16:00";
  await reply("no", err("validation"));
  expect([took(), time(), onTitle()]).toEqual([["update_setting"], "16時", true]);
  await wait();
  expect([time(), rows()]).toEqual(["16時", ["12月22日 16時06分 このパソコン"]]);
  expect(text($("uwill"))).toBe("裏側の文");
});

it("UI-RST-D6・UI-RST-D1・REQ-901: 読めるまで時刻を出さない。遅れて届いた前の返事は、使わない", async () => {
  let late = await hold("get_backup_screen_state");
  await visit();
  expect(pane()).toBe("バックアップの決まり");
  await late.ok();
  expect(time()).toBe("16時");
  world.made = false;
  await press("nav", "バックアップ");
  expect(pane()).toBe("バックアップの決まりこのパソコンの保存先C:\\b");
  expect([text($("unow")), text($("uoff"))]).toEqual(["裏側の文（E-1）", ""]);
  world.made = null;
  // 保存先だけを読めなければ、理由を出し、ほかは出す
  world.dir = Promise.reject(err("internal")) as never;
  await press("nav", "バックアップ");
  expect([time(), text($("unow"))]).toEqual(["16時", "裏側の文（E-1）"]);
  expect(rows()).toEqual([`${LAST} このパソコン・USBメモリ`]);
  expect(pane()).not.toContain("保存先");
  world.dir = first().dir;
  await press("nav", "バックアップ");
  // 書けた後の読取りが失敗したら、書けたと言い、時刻は出さない。次に読めたら、理由を消して時刻を出す
  await set("12時");
  world.made = false;
  await reply("ok", null);
  expect([time(), text($("unow"))]).toEqual([null, "裏側の文（E-1）"]);
  expect(text($("uwill"))).toBe("毎日12時にとります。");
  world.made = null;
  world.time = "12:00";
  await wait();
  expect([time(), text($("unow"))]).toEqual(["12時", `最後は、${LAST}です。`]);
  world.time = "16:00";
  await press("nav", "バックアップ");
  // 書けた後の読取りの間に画面を出て、戻る。前の返事は、後から来ても使わない
  for (const how of ["ok", "no"] as const) {
    await set("12時");
    late = await hold("get_backup_screen_state");
    await reply("ok", null);
    expect(pane()).toBe("バックアップの決まり");
    await press("nav", "取引先");
    world.slow = {};
    world.time = "15:00";
    await press("nav", "バックアップ");
    expect(time()).toBe("15時");
    world.time = "16:00";
    await late[how]();
    expect([time(), text($("unow"))]).toEqual(["15時", `最後は、${LAST}です。`]);
  }
  expect(took()).toHaveLength(3);
});

it.each(["印を見ている間", "1 本が出来る前"])(
  "UI-RST-D6・REQ-901: 戻した後の 1 本が出来て、（%s）に時刻を書けても、一覧と新しい時刻が出る",
  async (during) => {
    await waiting();
    const after = during === "1 本が出来る前";
    let late: Awaited<ReturnType<typeof hold>> | undefined;
    if (!after) {
      late = await hold("get_backup_screen_state");
      made();
      await wait();
    }
    await set("12時");
    world.slow = {};
    world.time = "12:00";
    await reply("ok", null);
    expect(took()).toEqual(["update_setting"]);
    if (after) {
      made();
      await wait();
    }
    const now = ["12時", ["12月22日 16時06分 このパソコン"], "最後は、12月22日 16時06分です。"];
    expect([time(), rows(), text($("unow"))]).toEqual(now);
    world.time = "16:00"; // 前の読取りは、前の時刻を持っている
    await late?.ok();
    expect([time(), rows(), text($("unow"))]).toEqual(now);
  },
);
