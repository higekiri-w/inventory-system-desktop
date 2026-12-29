// @vitest-environment happy-dom
// 設定の「レジとの接続」。店の版の入口を、裏側の返事だけを作り物にして開く（58）
import { mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// 鍵はどれも synthetic で始まる合成の字
const KEY = "synthetic-key-on-screen";
const link = (problem: string | null = null) => ({ seller: "見本の事業者", shop: "本店", problem });
const L1 = { id: "L1", seller: "見本の事業者", name: "本店" };
const L2 = { id: "L2", seller: "別の事業者", name: "二号店" };
let sent: { cmd: string; args: unknown; ok: (v: unknown) => void; no: (e: unknown) => void }[] = [];
let checked = 0;
let S: { lostBy: unknown };
const stored = (s: Storage) => JSON.stringify(Object.entries(s));
/** 欄の中のほかに、鍵が無い。画面の文・属性・置き場・console と、上の帯の「もう一度保存」 */
const clean = () => {
  const all = [
    document.documentElement.outerHTML,
    stored(localStorage),
    stored(sessionStorage),
    location.href,
    ...said,
  ].join();
  expect(all).not.toContain("synthetic");
  expect($("lost").hidden).toBe(true);
  expect(S.lostBy === null).toBe(true);
};
const took = () => {
  clean();
  const v = sent.slice(checked).map((s) => [s.cmd, s.args]);
  checked = sent.length;
  return v;
};
const settle = async () => {
  for (let k = 0; k < 20; k++) await Promise.resolve();
};
const answer = async (k: number, how: "ok" | "no", v: unknown) => {
  sent.at(k)?.[how](v);
  await settle();
  clean();
};
const ok = (v: unknown, k = -1) => answer(k, "ok", v);
const no = (v: unknown, k = -1) => answer(k, "no", v);
const err = (kind: string, message: string, error_id: string | null = null) => ({
  kind,
  message,
  field: null,
  error_id,
});
const $ = (id: string) => document.getElementById(id) as HTMLInputElement;
const text = (e?: Element | null) => e?.textContent?.replace(/\s+/g, " ").trim() ?? "";
const live = (e: Element) => !e.closest("[hidden], [inert], dialog:not([open]), :disabled");
const click = (e?: Element | null, after = 1000, detail = 1) => {
  if (!e) throw new Error("押す所が無い");
  vi.setSystemTime(Date.now() + after);
  if (live(e))
    e.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail }));
};
const button = (box: string, t: string) => {
  const root = document.querySelector(box);
  const b = [...(root?.querySelectorAll("button") ?? [])].find((x) => text(x) === t);
  if (!b) throw new Error(`「${t}」が無い: ${text(root)}`);
  return b;
};
const press = (t: string, after?: number) => {
  const b = button("#cpane", t);
  if (live(b)) b.focus();
  click(b, after);
};
const nav = (t: string) => {
  click(button("nav", t));
};
const box = () => $("cpane").querySelector<HTMLInputElement>("input");
const boxLive = () => {
  const b = box();
  return !!b && live(b);
};
const paste = (v: string) => {
  const b = box();
  if (!b) throw new Error("欄が無い");
  b.value = v;
  b.dispatchEvent(new Event("input", { bubbles: true }));
  clean();
};
/** 画面に出ている店の名で、その店のボタンを選ぶ */
const pick = (seller: string, shop: string) => {
  const b = [...$("cpane").querySelectorAll("[data-act=linkyes]")].filter((x) =>
    text(x.parentElement).includes(`事業者${seller}店舗${shop}`),
  );
  expect(b).toHaveLength(1);
  return b[0];
};
const alert = () => text($("cpane").querySelector("[role=alert]"));
const menu = () => {
  click($("clist").querySelector("[data-c=reg]"));
};
const pane = () => text($("cpane"));
const list = () => text($("clist").querySelector("[data-c=reg] small"));
/** 警告の部品の、赤い太字の文 */
const warned = () =>
  [...$("cpane").querySelectorAll(".nt.warn")].map((e) =>
    text(e.querySelector("[aria-label=警告] ~ p > b")),
  );
const buttons = () => [...$("cpane").querySelectorAll("button")].map(text);
const NOW = ["check_register_link", {}];
const check = (key = KEY) => ["check_register_key", { request: { key } }];
const join = (shop_id: string, key = KEY) => ["connect_register", { request: { key, shop_id } }];
const READS: Record<string, unknown> = {
  search_products: { items: [], total_count: 0, page: 1, per_page: 200 },
  list_suppliers_with_usage: [],
  list_wholesalers: [],
};
const heard: Parameters<typeof document.addEventListener>[] = [];
const hear = document.addEventListener.bind(document);
const said: string[] = [];
async function open(first: unknown) {
  mockIPC((cmd, args) => {
    if (cmd in READS) return READS[cmd];
    return new Promise((ok, no) => {
      sent.push({ cmd, args, ok, no });
    });
  });
  await import("../../main");
  ({ S } = await import("../state"));
  await vi.waitFor(
    () => {
      if (!document.querySelector("nav")) throw new Error("まだ");
    },
    { timeout: 20_000 },
  );
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
  nav("設定");
  expect(pane()).toBe("レジとの接続確認中です");
  expect(took()).toEqual([NOW]);
  expect(list()).toBe("確認中です");
  await ok(first);
}
beforeEach(() => {
  vi.resetModules();
  sent = [];
  checked = 0;
  said.length = 0;
  document.body.innerHTML = '<div id="root"></div>';
  for (const f of ["log", "warn", "error", "info", "debug"] as const)
    vi.spyOn(console, f).mockImplementation(
      (...a) => void said.push(...a.flatMap((x) => [String(x), JSON.stringify(x)])),
    );
  document.addEventListener = (...a: (typeof heard)[number]) => {
    heard.push(a);
    hear(...a);
  };
});
afterEach(() => {
  expect(took()).toEqual([]);
  for (const a of heard.splice(0)) document.removeEventListener(...a);
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it("REQ-905: 初めて: 確かめると店が出て、名を見て選んだ店につなぐ", async () => {
  await open(null);
  expect(buttons()).toEqual(["確認"]);
  expect(text($("clist"))).toBe("レジレジとの接続未接続");
  expect(pane()).toContain("手順書の「Square に接続する」に沿って");
  expect(box()?.type).toBe("password");
  paste(KEY);
  press("確認");
  expect(took()).toEqual([check()]);
  expect(pane()).toContain("確認中です");
  expect(boxLive()).toBe(false);
  nav("商品"); // 待つ間は、ほかへ移れない
  await ok({ connected_before: false, shops: [L1, L2] });
  expect(document.activeElement?.textContent).toBe("この店舗に接続しますか");
  expect(pane()).toContain(
    "接続後は、店舗を変更できません。店舗が違う場合は、アクセストークンを貼り直してください。",
  );
  expect(box()?.value).toBe(KEY);
  expect(buttons()).toEqual(["確認", "接続する", "接続する"]);
  click(pick("別の事業者", "二号店"), 400); // 続け押し
  expect(took()).toEqual([]);
  click(pick("別の事業者", "二号店"));
  expect(took()).toEqual([join("L2")]);
  expect(pane()).toContain("接続中です");
  expect(boxLive()).toBe(false);
  const old = box();
  await ok({ key_left_in_clipboard: false });
  expect(old?.value).toBe("");
  expect(pane()).toBe("接続しました事業者別の事業者店舗二号店アクセストークンを変更");
  expect(document.activeElement?.textContent).toBe("接続しました");
  expect(box()).toBe(null);
  expect(text($("clist"))).toContain("接続済みです");
}, 30_000);

it("REQ-905: 別の鍵に替えたら、前の鍵の店は消える。断られたら欄の下に出し、同じ鍵でもう一度押せる", async () => {
  await open(null);
  paste(KEY);
  press("確認");
  took();
  await ok({ connected_before: false, shops: [L1] });
  paste("synthetic-other");
  expect(buttons()).toEqual(["確認"]);
  const again = () => {
    expect(box()?.value).toBe("synthetic-other");
    expect(document.activeElement === box()).toBe(true);
    press("確認");
    expect(took()).toEqual([check("synthetic-other")]);
  };
  const lost = "応答がありません。もう一度お試しください。";
  box()?.focus();
  again();
  await no(err("internal", "Squareに接続できません。", "E-1"));
  expect(alert()).toBe("Squareに接続できません。（E-1）");
  again();
  await no("invalid args: synthetic-other"); // 文字だけの返事は、そのまま出さない
  expect(alert()).toBe(lost);
  again();
  await no(new Error("synthetic-other")); // 例外の中身も出さない
  expect(alert()).toBe(lost);
  // 店を選んだ後の、最後の要求の失敗も同じ
  for (const [why, said] of [
    [err("internal", "Squareに接続できません。", "E-2"), "Squareに接続できません。（E-2）"],
    [new Error("synthetic-other"), lost],
  ]) {
    again();
    await ok({ connected_before: false, shops: [L1] });
    press("接続する");
    expect(took()).toEqual([join("L1", "synthetic-other")]);
    await no(why);
    expect(alert()).toBe(said);
    expect(buttons()).toEqual(["確認"]);
  }
  // 初めてつなぐときも、コピーに残れば言う
  again();
  await ok({ connected_before: false, shops: [L1] });
  press("接続する");
  expect(took()).toEqual([join("L1", "synthetic-other")]);
  await ok({ key_left_in_clipboard: true });
  expect(warned()).toEqual(["アクセストークンがクリップボードに残っています。"]);
  expect(pane()).toContain("メモ帳などで、別の文字をコピーしてください。");
}, 30_000);

it("REQ-905: 鍵が古い: 前と同じ店なら、聞かずにつなぐ。コピーに残れば言う。貼り直す間は、前の状態を言わない", async () => {
  await open(link("needs_reconnect"));
  expect(warned()).toEqual(["レジとの再接続が必要です。"]);
  expect(list()).toBe("再接続が必要です");
  expect(buttons()).toEqual(["再接続する"]);
  paste(KEY);
  box()?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  expect(took()).toEqual([check()]);
  await ok({ connected_before: true, shops: [L1] });
  expect(took()).toEqual([join("L1")]);
  expect(boxLive()).toBe(false);
  await ok({ key_left_in_clipboard: true });
  expect(warned()).toEqual(["アクセストークンがクリップボードに残っています。"]);
  // 前の状態を言わない。見出しが焦点を受けた時にも、もう替わっている
  const heads: string[] = [];
  $("cpane").addEventListener("focusin", (e) => {
    heads.push(`${text(e.target as Element)}/${list()}`);
  });
  for (const go of [nav, menu]) {
    heads.length = 0;
    go("設定");
    expect(took()).toEqual([NOW]);
    expect(heads).toEqual(["レジとの接続/確認中です"]);
    expect([pane(), list()]).toEqual(["レジとの接続確認中です", "確認中です"]);
    await ok(link());
  }
  expect(pane()).toBe("レジとの接続接続済みです。事業者見本の事業者店舗本店アクセストークンを変更");
  press("アクセストークンを変更");
  expect(document.activeElement === box()).toBe(true);
  paste(KEY);
  press("再接続する", 400); // 続け押し
  expect(took()).toEqual([]);
  press("再接続する");
  expect(took()).toEqual([check()]);
  await no(err("internal", "Squareに接続できません。"));
  expect(alert()).toBe("Squareに接続できません。");
  expect(pane()).toContain("店舗本店");
  expect(pane()).not.toContain("接続済みです");
  expect(list()).toBe("アクセストークンを変更中です");
}, 30_000);

it("REQ-905: つながらない間だけ 30 秒ごとに見て、戻ったら替わる", async () => {
  await open(link("unreachable"));
  expect(warned()).toEqual(["レジに接続できません。"]);
  expect(list()).toBe("接続できません");
  expect(buttons()).toEqual(["もう一度試す"]);
  vi.advanceTimersByTime(29_000);
  expect(took()).toEqual([]);
  vi.advanceTimersByTime(1_000);
  expect(took()).toEqual([NOW]);
  await ok(link("unreachable"));
  press("もう一度試す", 100); // 面が替わっていないので、返事の直後でも押せる
  expect(took()).toEqual([NOW]);
  await ok(link("unreachable"));
  vi.advanceTimersByTime(30_000);
  expect(took()).toEqual([NOW]);
  await ok(link());
  expect(pane()).toContain("接続済みです。");
  vi.advanceTimersByTime(90_000);
  expect(took()).toEqual([]);
  // ほかの画面と、ほかの決まりを出している間は見ない
  for (const go of ["商品", "文字の大きさ"]) {
    nav("設定");
    took();
    await ok(link("unreachable"));
    nav(go);
    if (go === "文字の大きさ") {
      expect(took()).toEqual([NOW]);
      await ok(link("unreachable"));
    }
    vi.advanceTimersByTime(90_000);
    expect(took()).toEqual([]);
  }
  menu(); // 左の一覧から戻るのも、開くこと
  expect(took()).toEqual([NOW]);
  await ok(link("unreachable"));
  vi.advanceTimersByTime(30_000);
  expect(took()).toEqual([NOW]);
  await no(new Error("synthetic"));
  expect(pane()).toBe("レジとの接続応答がありません。設定を開き直してください。");
  expect(list()).toBe("接続状態を確認できません");
  expect(warned()).toEqual(["応答がありません。"]); // することは、次の行に出す
  vi.advanceTimersByTime(90_000);
  expect(took()).toEqual([]);
}, 30_000);

it("REQ-905: 「もう一度試す」は、30 秒を待たずに 1 回だけ確かめる。だめなら、同じ警告とボタンに戻る", async () => {
  await open(link("unreachable"));
  const off = pane();
  const tried = () => {
    expect(warned()).toEqual(["レジに接続できません。"]);
    expect(pane()).toBe(off.replace("もう一度試す", "確認中です"));
    expect(buttons()).toEqual([]);
    expect(document.activeElement?.textContent).toBe("レジとの接続");
  };
  vi.advanceTimersByTime(20_000);
  press("もう一度試す");
  expect(took()).toEqual([NOW]);
  tried();
  vi.advanceTimersByTime(29_000); // 待つ間に、前の 30 秒が来ても、もう 1 つ送らない
  expect(took()).toEqual([]);
  await ok(link("unreachable"));
  expect(pane()).toBe(off);
  expect(document.activeElement?.textContent).toBe("レジとの接続");
  press("もう一度試す", 400); // 続け押し
  expect(took()).toEqual([]);
  // 30 秒は、いまの返事から数え直す
  vi.advanceTimersByTime(29_000);
  expect(took()).toEqual([]);
  vi.advanceTimersByTime(1_000);
  expect(took()).toEqual([NOW]);
  // 30 秒の確かめが走っている間に押したら、その返事を待つ
  expect(buttons()).toEqual(["もう一度試す"]);
  press("もう一度試す");
  expect(took()).toEqual([]);
  tried();
  await ok(link("unreachable"));
  expect(pane()).toBe(off);
  expect(text($("cpane").querySelector(".nt.warn button"))).toBe("もう一度試す");
  press("もう一度試す");
  expect(took()).toEqual([NOW]);
  await ok(link());
  const fine = "レジとの接続接続済みです。事業者見本の事業者店舗本店アクセストークンを変更";
  expect(pane()).toBe(fine);
  expect(list()).toBe("接続済みです");
  // 30 秒の確かめが自分で面を替えた直後の押しも、替わった中身のボタンに当てない
  nav("設定");
  expect(took()).toEqual([NOW]);
  await ok(link("unreachable"));
  vi.advanceTimersByTime(30_000);
  expect(took()).toEqual([NOW]);
  await ok(link());
  press("アクセストークンを変更", 400);
  expect(pane()).toBe(fine);
  // 待つ間に離れて戻る。もう一度つないで鍵を断られ、新しい鍵を貼った後に、離れる前の返事が届く
  nav("設定");
  expect(took()).toEqual([NOW]);
  await ok(link("unreachable"));
  press("もう一度試す");
  expect(took()).toEqual([NOW]);
  nav("商品");
  nav("設定");
  expect(took()).toEqual([NOW]);
  await ok(link("unreachable"));
  press("もう一度試す");
  expect(took()).toEqual([NOW]);
  await ok(link("needs_reconnect"));
  expect(buttons()).toEqual(["再接続する"]);
  const late = () => {
    expect(warned()).toEqual(["レジとの再接続が必要です。"]);
    expect(box()?.value).toBe(KEY);
    expect(buttons()).toEqual(["再接続する"]);
  };
  paste(KEY);
  late();
  await ok(link(), -3);
  late();
  vi.advanceTimersByTime(30_000);
  expect(took()).toEqual([]);
  late();
}, 30_000);

it("REQ-905: 開き直す・離れる・探すで、欄と店を始めに戻し、前の返事は使わない", async () => {
  await open(null);
  const shops = async () => {
    paste(KEY);
    press("確認");
    expect(took()).toEqual([check()]);
    await ok({ connected_before: false, shops: [L1] });
    expect(buttons()).toEqual(["確認", "接続する"]);
    return box();
  };
  paste(KEY);
  press("確認");
  took();
  await no(err("validation", "断られた訳"));
  menu();
  took();
  await ok(null);
  expect(alert()).toBe("");
  let old = await shops();
  menu();
  expect(old?.value).toBe("");
  expect(took()).toEqual([NOW]);
  await ok(null);
  expect(box()?.value).toBe("");
  expect(buttons()).toEqual(["確認"]);
  old = await shops();
  $("cq").value = "レジ";
  $("cq").dispatchEvent(new Event("input", { bubbles: true }));
  expect(old?.value).toBe("");
  expect(box()?.value).toBe("");
  expect(buttons()).toEqual(["確認"]);
  expect(took()).toEqual([]);
  paste(KEY);
  old = box();
  nav("商品");
  expect(old?.value).toBe("");
  nav("設定");
  expect(took()).toEqual([NOW]);
  nav("商品");
  nav("設定");
  expect(took()).toEqual([NOW]);
  await ok(link(), -1);
  await ok(link("needs_reconnect"), -2);
  expect(pane()).toContain("接続済みです。");
  nav("設定");
  took();
  await no(err("internal", "DB の文", "E-2"));
  expect(pane()).toBe("レジとの接続DB の文（E-2）");
  nav("文字の大きさ");
  took();
  await ok(null);
  expect(pane()).toBe("まだ使えませんこの設定は準備中です。");
}, 30_000);
