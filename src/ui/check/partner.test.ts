// @vitest-environment happy-dom
// 取引先に書く所。店の版を開き、裏側の返事だけを偽の物にして、好きな時に返す（UI-WRITE-D1〜D6・D9）。
// 送った物は、いつも列を丸ごと比べる。件数だけを見ると、相手や値を誤っても通る
import fs from "node:fs";
import { mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const HOUSES = [
  { id: 11, name: "東問屋", year_end_cutoff: "12-20" },
  { id: 12, name: "西問屋", year_end_cutoff: null },
  { id: 13, name: "南問屋", year_end_cutoff: "12-05" },
];
const maker = (id: number, name: string, house: number | null, got = 0) => ({
  id,
  name,
  default_wholesaler_id: house,
  product_count: 0, // 画面は、読んだ商品から数える
  receiving_record_count: got,
});
const item = (name: string, supplier_name: string | null, is_discontinued = false) => ({
  product_code: `P-${name}`,
  jan_code: null,
  instore_code: null,
  name,
  department_name: "糸",
  supplier_name,
  selling_price: 100,
  cost_price_centi: 5000,
  maker_code: null,
  stock_quantity: 1,
  stock_unit: "ball",
  is_discontinued,
  stock_range_low: null,
  stock_range_high: null,
});
const GOODS = [item("糸1", "甲社"), item("糸2", "甲社"), item("糸3", "乙社"), item("糸4", null)];
const reads = {
  goods: GOODS,
  makers: [maker(1, "甲社", 11), maker(2, "乙社", null)],
  houses: HOUSES,
};
/** 書く command は、返事をするまで待たせる */
let sent: { cmd: string; args: unknown; ok: (v: unknown) => void; no: (e: unknown) => void }[] = [];
let checked = 0;
/** 前に見た後に送った物の全部。1 度に送るのは 1 つまでで、見ないまま終われば、終わりの確かめが落とす */
const took = () => {
  const v = sent.slice(checked).map(({ cmd, args }) => [cmd, args]);
  checked = sent.length;
  return v;
};
/** 返事が画面に届くまで進める */
const settle = async () => {
  for (let k = 0; k < 40; k++) await Promise.resolve();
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
/** 今、押すか打てるか。隠れた所と inert の中には、browser は押しも焦点も届けない */
const live = (e: Element) => !e.closest("[hidden], [inert], dialog:not([open]), :disabled");
/** 名前の欄の枠と地。next.css を当てて見る */
const look = () => {
  const css = document.createElement("style");
  css.textContent = fs.readFileSync("src/ui/next.css", "utf8");
  document.head.append(css);
  const box = nameBox();
  if (!box) throw new Error("名前の欄が無い");
  const { borderTopWidth, borderTopColor, backgroundColor } = getComputedStyle(box);
  css.remove();
  return [borderTopWidth, borderTopColor, backgroundColor];
};
const HALF = ["2px", "#ffc800", "#fffbea"]; // D-220 の 7
/** 1 秒あけて押す。押せない所には届かない */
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
const press = (t: string, after?: number, detail?: number) => {
  click(button("#vpane", t), after, detail);
};
const pick = (name: string) => {
  click(button("#vlist", name));
};
/** 取引先へ入ると、仕入れの件数を読み直す */
const nav = async (t: string) => {
  click(button("nav", t));
  await settle();
};
const type = (e: HTMLInputElement | null, v: string) => {
  if (!e) throw new Error("打つ欄が無い");
  e.value = v;
  e.dispatchEvent(new Event("input", { bubbles: true }));
};
const nameBox = () => $("vpane").querySelector<HTMLInputElement>("[data-vr], [data-vn]");
const enter = (isComposing = false) =>
  nameBox()?.dispatchEvent(
    new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true, isComposing }),
  );
const rename = (v: string) => {
  type(nameBox(), v);
  enter();
};
const add = (v: string) => {
  click($("vadd"));
  type(nameBox(), v);
  press("足す");
};
/** gone をなくして、stay に移す面まで進む */
const choose = (gone: string, stay: string) => {
  pick(stay);
  press(
    `ほかの${$("vb").getAttribute("aria-pressed") === "true" ? "メーカー" : "問屋"}をここへ統合する`,
  );
  click([...$("vpane").querySelectorAll("[data-act=vto]")].find((b) => text(b).startsWith(gone)));
};
const merge = (gone: string, stay: string) => {
  choose(gone, stay);
  press("統合する");
};
/** 統合する前の確かめの字の全部。仕入れは、在るときだけ */
const moves = (gone: string, stay: string) => {
  choose(gone, stay);
  const said = text($("vpane").querySelector(".ask"));
  press("やめる");
  return said.replace("統合するやめる", "");
};
const rows = () => [...$("vlist").querySelectorAll("tr")].map(text);
const head = () => text($("vpane").querySelector("h2"));
const tie = () => text($("vpane").querySelector("[aria-pressed=true]"));
const why = () => text($("vpane").querySelector("[role=alert]"));
const has = (t: string) => text($("vpane")).includes(t);
const lost = () => {
  const box = $("lost").cloneNode(true) as HTMLElement;
  for (const e of box.querySelectorAll("[hidden]")) e.remove();
  return box.hidden ? "" : text(box);
};
const LOST = "甲社を保存できませんでした。（E-1）保存しないもう一度保存";
/** 今、押すか打てる物の全部と、焦点の在る所。待つ間は 0 個、失敗の後は 2 つだけ */
const usable = () => {
  const all = document.querySelectorAll("a[href], button, input, select, textarea, [tabindex='0']");
  const focus = [document.activeElement].find((e) => e && live(e))?.id ?? "";
  return [...[...all].filter(live).map((e) => e.id || text(e)), `焦点 ${focus}`];
};
const TWO = ["lostgo", "lostdo", "焦点 lostdo"];
const list = () => [...$("list").querySelectorAll("tr")]; // 行を押すと、一覧は描き直される
/** 商品の一覧の、メーカーと問屋 */
const goods = async () => {
  await nav("商品");
  const v = list().map((_, k) => {
    const r = list()[k];
    const name = text(r.querySelector(".wide"));
    click(r.querySelector("button"));
    const dl = [...$("gpane").querySelectorAll("dl.slim > div")];
    return `${name}/${text(dl.find((x) => text(x).startsWith("問屋")))}`;
  });
  await nav("取引先");
  return v;
};
/** 送る物 */
const house = (supplierId: number, wholesalerId: number | null) => [
  "set_supplier_default_wholesaler",
  { supplierId, wholesalerId },
];
const cut = (wholesalerId: number, name: string, yearEndCutoff: string | null) => [
  "update_wholesaler",
  { wholesalerId, name, yearEndCutoff },
];
const named = (supplierId: number, name: string) => ["rename_supplier", { supplierId, name }];
const merged = (kind: string, sourceId: number, targetId: number) => [
  "merge_partners",
  { kind, sourceId, targetId },
];
const UNDO = ["undo_partner_merge", {}];
/** 焦点の在る所 */
const at = () => document.activeElement;
const heard: Parameters<typeof document.addEventListener>[] = [];
const hear = document.addEventListener.bind(document);
async function open(o: Partial<typeof reads> = {}) {
  const now = { ...reads, ...o };
  const page = { total_count: now.goods.length, page: 1, per_page: 200 };
  const READS: Record<string, unknown> = {
    search_products: { items: now.goods, ...page },
    list_suppliers_with_usage: now.makers,
    list_wholesalers: now.houses,
    list_stock_history: { items: [], ...page, total_count: 0 }, // 商品の右の面の「最近の動き」
  };
  mockIPC((cmd, args) => {
    if (cmd in READS) return READS[cmd];
    return new Promise((yes, not) => {
      sent.push({ cmd, args, ok: yes, no: not });
    });
  });
  await import("../../main");
  await vi.waitFor(
    () => {
      if (!document.querySelector("nav")) throw new Error(text(document.body));
    },
    { timeout: 20_000 },
  );
  vi.useFakeTimers({ toFake: ["Date"], now: new Date(2026, 11, 22) });
  await nav("取引先");
}
beforeEach(() => {
  vi.resetModules();
  document.body.innerHTML = '<div id="root"></div>';
  document.addEventListener = (...a: (typeof heard)[number]) => {
    heard.push(a);
    hear(...a);
  };
  sent = [];
  checked = 0;
});
afterEach(() => {
  for (const a of heard.splice(0)) document.removeEventListener(...a);
  vi.useRealTimers();
  expect(took()).toEqual([]);
});

it("REQ-107: 問屋が、取引先と商品の両方に出る。メーカーの無い商品は、問屋なしと言わない", async () => {
  await open();
  expect(rows()).toEqual(["甲社東問屋2", "乙社問屋なし1"]);
  expect(await goods()).toEqual(["甲社/問屋東問屋", "甲社/問屋東問屋", "乙社/問屋問屋なし", "/"]);
  await nav("商品");
  $("nhouse").value = "-";
  $("nhouse").dispatchEvent(new Event("change"));
  expect(list().map((r) => r.dataset.name)).toEqual(["糸3"]);
  await nav("取引先");
  click($("vh"));
  expect(rows()).toEqual(["東問屋20日1", "西問屋締め日なし0", "南問屋12月5日0"]);
});

it("REQ-106・107: メーカー。返事が来てから、返事の値で、取引先と商品の両方が替わる", async () => {
  await open();
  enter(); // 名を変えていなければ、送らない
  expect(took()).toEqual([]);
  rename(" 甲　商会Ａ ");
  expect(took()).toEqual([["rename_supplier", { supplierId: 1, name: "甲 商会A" }]]);
  expect([rows()[0], text($("vwill"))]).toEqual(["甲社東問屋2", "メーカー 2"]);
  await ok({ id: 1, name: "甲 商会" }); // 保存された名は、裏側が決める
  expect(rows()).toEqual(["甲 商会東問屋2", "乙社問屋なし1"]);
  expect([head(), text($("vwill"))]).toEqual(["甲 商会", "甲社を甲 商会に直しました。"]);
  for (const [name, id] of [
    ["西問屋", 12],
    ["問屋なし", null],
    ["西問屋", 12],
  ] as const) {
    press(name);
    expect(took()).toEqual([house(1, id)]);
    await ok();
    expect(tie()).toBe(name);
  }
  expect(await goods()).toEqual([
    "甲 商会/問屋西問屋",
    "甲 商会/問屋西問屋",
    "乙社/問屋問屋なし",
    "/",
  ]);

  add("丙社");
  expect(took()).toEqual([["create_supplier", { name: "丙社", defaultWholesalerId: null }]]);
  await ok({ id: 7, name: "丙社" });
  expect([head(), rows()[2]]).toEqual(["丙社", "丙社問屋なし0"]);
  press("東問屋"); // 足した相手の番号は、返事の番号
  expect(took()).toEqual([house(7, 11)]);
  await ok();
  // 裏側が、もう在る相手を返したら、行を増やさずに、その相手を見せる
  add("\u0085乙社");
  expect(took()).toEqual([["create_supplier", { name: "\u0085乙社", defaultWholesalerId: null }]]);
  await ok({ id: 2, name: "乙社" });
  expect([head(), rows().length]).toEqual(["乙社", 3]);
});

it("REQ-108: 問屋。名と締め日を一緒に送り、変えないほうは今の値のまま", async () => {
  await open();
  click($("vh"));
  add("北問屋");
  expect(took()).toEqual([["create_wholesaler", { name: "北問屋", yearEndCutoff: "12-31" }]]);
  await ok({ id: 14, name: "北問屋", year_end_cutoff: "12-31" });
  expect(rows()[3]).toBe("北問屋月末0");
  for (const [t, day] of [
    ["20日", "12-20"],
    ["12月分は翌年", "11-30"],
    ["締め日なし", null],
    ["月末", "12-31"],
  ] as const) {
    press(t);
    expect(took()).toEqual([cut(14, "北問屋", day)]);
    await ok({ id: 14, name: "北問屋", year_end_cutoff: day });
    expect([tie(), rows()[3]]).toEqual([t, `北問屋${t}0`]);
  }
  // 選ぶ物に無い締め日と、締め日なしは、名だけを直しても変えない
  pick("南問屋");
  expect(tie()).toBe("12月5日");
  rename("南商店");
  expect(took()).toEqual([cut(13, "南商店", "12-05")]);
  await ok({ id: 13, name: "南 商店" }); // 保存された名は、裏側が決める
  expect(rows()[2]).toBe("南 商店12月5日0");
  pick("西問屋");
  rename("西商店");
  expect(took()).toEqual([cut(12, "西商店", null)]);
  await ok({ id: 12, name: "西商店" });
  pick("東問屋");
  rename("東商店");
  expect(took()).toEqual([cut(11, "東商店", "12-20")]);
  await ok({ id: 11, name: "東商店" });
  expect((await goods())[0]).toBe("甲社/問屋東商店");
});

it("UI-WRITE-D6: 「問屋なし」という名の問屋が前から在っても、結び先なしと取り違えない", async () => {
  await open({
    makers: [maker(1, "甲社", 14), maker(2, "乙社", null)],
    houses: [...HOUSES, { id: 14, name: "問屋なし", year_end_cutoff: null }],
  });
  const ties = () =>
    [...$("vpane").querySelectorAll("[data-act=vset]")].filter((b) => text(b) === "問屋なし");
  const pressed = () => ties().map((b) => b.getAttribute("aria-pressed"));
  expect(pressed()).toEqual(["true", "false"]);
  click(ties()[1]);
  expect(took()).toEqual([house(1, null)]);
  await ok();
  expect(pressed()).toEqual(["false", "true"]);
  click(ties()[0]);
  expect(took()).toEqual([house(1, 14)]);
  await ok();
  expect(pressed()).toEqual(["true", "false"]);
  await nav("商品");
  const only = (v: string) => {
    $("nhouse").value = v;
    $("nhouse").dispatchEvent(new Event("change"));
    return list().map((r) => r.dataset.name);
  };
  expect([only("=問屋なし"), only("-")]).toEqual([["糸1", "糸2"], ["糸3"]]);
});

it("UI-WRITE-D1: 足している途中に「＋」をもう一度押しても、打った字は残る。保存しないを押した後も同じ", async () => {
  await open();
  press("ほかのメーカーをここへ統合する");
  click($("vadd")); // 統合の途中からでも、名前の欄が出る
  expect([nameBox()?.value, at() === nameBox()]).toEqual(["", true]);
  type(nameBox(), "丙社");
  const again = () => {
    $("vq").focus();
    click($("vadd"));
    return [nameBox()?.value, at() === nameBox()];
  };
  expect(again()).toEqual(["丙社", true]);
  press("足す");
  await no(broken);
  click($("lostgo"));
  expect(again()).toEqual(["丙社", true]);
  expect(took()).toEqual([["create_supplier", { name: "丙社", defaultWholesalerId: null }]]);
});

it("UI-WRITE-D6: 空の名、もう在る名、問屋の「問屋なし」は、送る前に断る。全角と半角は、同じ名とみなす", async () => {
  await open({ makers: [maker(1, "甲社", 11), maker(2, "ＡＢ社", null)] });
  rename(" ");
  expect(why()).toBe("名前を打つ");
  rename("AB社");
  expect(why()).toBe("もうあります。1つにするなら、ＡＢ社を開いて統合する");
  add("ab社"); // 大文字と小文字は、別の名
  expect(took()).toEqual([["create_supplier", { name: "ab社", defaultWholesalerId: null }]]);
  await ok({ id: 7, name: "ab社" });
  add("ＡＢ社");
  expect(why()).toBe("もうあります");
  pick("ＡＢ社");
  enter(); // 取り込んだままの名を、Enter だけでは直さない
  rename("AB社"); // 半角へ直すことはできる
  expect(took()).toEqual([["rename_supplier", { supplierId: 2, name: "AB社" }]]);
  await ok({ id: 2, name: "AB社" });
  click($("vh"));
  add("問屋なし");
  expect(why()).toBe("この名前は使えません");
  press("やめる");
  rename("問屋なし");
  expect(why()).toBe("この名前は使えません");
});

it("UI-WRITE-D9: 名前は、Enter でだけ決まる。打っている間だけ、元へ戻すボタンが出る", async () => {
  await open();
  const undo = () => $("vpane").querySelector<HTMLElement>("[data-act=vreset]");
  const face = () => [nameBox()?.value, nameBox()?.className, undo()?.hidden, why()];
  const plain = ["甲社", "search", true, ""];
  expect(face()).toEqual(plain);
  expect(look()).not.toEqual(HALF);
  type(nameBox(), "甲商会");
  expect([face(), look()]).toEqual([["甲商会", "search half", false, ""], HALF]);
  // 欄を離れても、変換中の Enter でも、送らない
  nameBox()?.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
  enter(true);
  // 問屋を決めても、統合をやめても、ほかの相手や画面を見て戻っても、打った字は残り、送る名は今の名のまま
  press("西問屋");
  await ok();
  expect(face()).toEqual(["甲商会", "search half", false, ""]);
  moves("乙社", "甲社");
  pick("乙社");
  expect(face()).toEqual(["乙社", "search", true, ""]);
  type(nameBox(), "乙商会");
  await nav("商品");
  await nav("取引先");
  pick("甲社");
  expect([face(), rows()]).toEqual([
    ["甲商会", "search half", false, ""],
    ["甲社西問屋2", "乙社問屋なし1"],
  ]);
  expect(took()).toEqual([house(1, 12)]);
  // 断られた訳は、打ち直すか、元へ戻すと消える
  rename("乙社");
  expect(why()).toBe("もうあります。1つにするなら、乙社を開いて統合する");
  click(undo());
  expect([face(), took()]).toEqual([plain, []]);
  expect(at() === nameBox()).toBe(true);
  rename("");
  type(nameBox(), "甲社");
  expect(face()).toEqual(plain);
  // 決めた後は、打ちかけでない。もう 1 人の打ちかけは、その相手にだけ残る
  rename("甲商店");
  await ok({ id: 1, name: "甲商店" });
  expect(face()).toEqual(["甲商店", "search", true, ""]);
  pick("乙社");
  enter();
  expect(took()).toEqual([named(1, "甲商店"), named(2, "乙商会")]);
  await ok({ id: 2, name: "乙商会" });
  // 問屋は名と締め日を一緒に送る。打ちかけの名は、締め日を決めても送らない
  click($("vh"));
  type(nameBox(), "東商店");
  press("月末");
  expect(took()).toEqual([cut(11, "東問屋", "12-31")]);
  await ok({ id: 11, name: "東問屋" });
  expect(nameBox()?.value).toBe("東商店");
  // 統合の途中でも足せる。足すほうは、読んだ番号の Enter では決まらず、「足す」でだけ決まる
  press("ほかの問屋をここへ統合する");
  click($("vadd"));
  expect(at() === nameBox()).toBe(true);
  type(nameBox(), "4901234712348");
  enter();
  expect([took(), nameBox()?.value]).toEqual([[], "4901234712348"]);
  type(nameBox(), "北問屋");
  press("足す");
  expect(took()).toEqual([["create_wholesaler", { name: "北問屋", yearEndCutoff: "12-31" }]]);
});

it("UI-WRITE-D9: 名前のほかの操作を断られても、続けた Enter は、打ちかけの名を決めない", async () => {
  await open();
  pick("乙社");
  type(nameBox(), "乙商会");
  const refused = async () => {
    await no(denied);
    expect([why(), nameBox()?.value, at() === $("vpane").querySelector("h2")]).toEqual([
      "断る訳",
      "乙商会",
      true,
    ]);
    expect(look()).toEqual(HALF); // 断られても、まだ決まっていない印は残る
    // 本物の browser と同じに、Enter は焦点の在る所へ届く
    at()?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  };
  merge("甲社", "乙社");
  await refused();
  press("西問屋");
  await refused();
  expect(took()).toEqual([merged("supplier", 1, 2), house(2, 12)]);
});

it("UI-WRITE-D9: 統合してから取り消すと、残した相手の打ちかけも、なくした相手の打ちかけも、元のまま在る", async () => {
  await open();
  type(nameBox(), "甲商会");
  pick("乙社");
  type(nameBox(), "乙商会");
  merge("甲社", "乙社");
  await ok();
  expect(nameBox()?.value).toBe("乙商会");
  press("統合を取り消す");
  await ok();
  expect(nameBox()?.value).toBe("乙商会");
  pick("甲社");
  expect(nameBox()?.value).toBe("甲商会");
  expect(took()).toEqual([merged("supplier", 1, 2), UNDO]);
});

it("UI-WRITE-D1: 続けて押した 2 回目は、替わった中身のボタンを押さない。少しずれた 2 回目も同じ", async () => {
  await open();
  // 相手を選んだ押しの 2 回目が、確かめを読む前に「統合する」に当たる
  choose("甲社", "乙社");
  press("統合する", 150, 2);
  press("統合する", 300, 1);
  expect(took()).toEqual([]);
  press("統合する", 100);
  press("統合する", 0); // 返事の前
  await no(denied);
  expect(took()).toEqual([merged("supplier", 1, 2)]);
  // 断られて元の面に替わったときも、書けて替わったときも、下に在るのは別のボタン
  press("西問屋", 120, 2);
  press("西問屋", 330, 1);
  expect(took()).toEqual([]);
  press("西問屋", 100);
  await ok();
  expect(took()).toEqual([house(2, 12)]);
  press("東問屋", 450);
  expect(took()).toEqual([]);
  // 左の押しで替わったら、すぐ押せる
  click(button("#vlist", "甲社"), 0);
  press("西問屋", 0);
  expect(took()).toEqual([house(1, 12)]);
});

it("UI-WRITE-D1: Enter を続けて押しても 1 回だけ送り、焦点は題へ移る", async () => {
  await open();
  choose("甲社", "乙社");
  const b = button("#vpane", "統合する");
  b.focus();
  click(b, 0, 0);
  click(b, 0, 0);
  await ok();
  expect(took()).toEqual([merged("supplier", 1, 2)]);
  expect(at()).toBe($("vpane").querySelector("h2"));
});

it("UI-WRITE-D1: 返事が来るまで、上の帯のほかは何も受けない。返事の後は、すぐ次へ進める", async () => {
  await open();
  click($("vh"));
  press("月末");
  const shut = () =>
    ["nav", "#trail", "#menub", "#vq", "#vlist", "#vpane", "#grip", "#lost"].map(
      (css) => !!document.querySelector(css)?.closest("[inert]"),
    );
  expect(shut()).toEqual([true, true, true, true, true, true, true, false]);
  window.dispatchEvent(new Event("resize")); // 待つ間に窓の大きさを変えても、後でメニューのボタンが消えない（D-208）
  press("締め日なし");
  pick("西問屋");
  await nav("商品");
  expect([head(), rows()[0], $("goods").hidden]).toEqual(["東問屋", "東問屋20日1", true]);
  await ok({ id: 11, name: "東問屋" });
  expect(shut()).not.toContain(true);
  expect($("menub").hidden).toBe(false);
  expect([head(), rows()[0]]).toEqual(["東問屋", "東問屋月末1"]);
  pick("西問屋");
  press("20日", 0);
  expect(took()).toEqual([cut(11, "東問屋", "12-31"), cut(12, "西問屋", "12-20")]);
});

it("UI-WRITE-D2: 書けた相手が探す字に合わなければ、探す字を消して、左と右をそろえる", async () => {
  await open();
  type($("vq"), "甲");
  rename("丙社");
  await ok({ id: 1, name: "丙社" });
  expect([$("vq").value, head(), rows()]).toEqual(["", "丙社", ["丙社東問屋2", "乙社問屋なし1"]]);
  type($("vq"), "乙");
  press("東問屋");
  await ok();
  expect([$("vq").value, rows()]).toEqual(["乙", ["乙社東問屋1"]]);
  expect(took()).toEqual([named(1, "丙社"), house(2, 11)]);
});

it("UI-WRITE-D3: 保存しないを押した後に探しても、右の面が替わらなければ、打った名は残る", async () => {
  await open();
  const search = (v: string) => {
    type($("vq"), v);
    return [rows(), head(), nameBox()?.value];
  };
  rename("丙社");
  await no(broken);
  click($("lostgo"));
  expect(search("甲")).toEqual([["甲社東問屋2"], "甲社", "丙社"]);
  expect(search("乙")).toEqual([["乙社問屋なし1"], "乙社", "乙社"]); // 相手が替わったら、その相手の名
  add("丁社");
  await no(broken);
  click($("lostgo"));
  expect(search("甲")).toEqual([["甲社東問屋2"], "新しいメーカー", "丁社"]);
  press("足す");
  expect(took()).toEqual([
    named(1, "丙社"),
    ...["丁社", "丁社"].map((name) => ["create_supplier", { name, defaultWholesalerId: null }]),
  ]);
});

it("UI-WRITE-D3: 失敗したら値は前のまま。もう一度保存は同じ要求を送り、保存しないは打った字を残して捨てる", async () => {
  await open();
  rename("甲商会");
  await no(broken);
  expect([lost(), usable()]).toEqual([LOST, TWO]);
  expect([rows()[0], nameBox()?.value]).toEqual(["甲社東問屋2", "甲商会"]);
  // どちらかを押すまで、ほかは何も受けない
  press("西問屋");
  pick("乙社");
  await nav("商品");
  expect([head(), $("goods").hidden]).toEqual(["甲社", true]);
  click($("lostdo"));
  click($("lostdo"), 0);
  expect([took(), lost()]).toEqual([[named(1, "甲商会"), named(1, "甲商会")], ""]);
  expect(usable()).toEqual(["焦点 "]); // もう一度保存の間も、何も受けない
  await no(broken);
  expect([lost(), usable()]).toEqual([LOST, TWO]);
  click($("lostgo"));
  expect([lost(), nameBox()?.value, at()]).toEqual(["", "甲商会", $("vpane").querySelector("h2")]);
  // 書けていないので、打ちかけのまま。ほかの相手を見て戻っても残る
  expect(look()).toEqual(HALF);
  pick("乙社");
  pick("甲社");
  expect([look(), nameBox()?.value]).toEqual([HALF, "甲商会"]);
  // 元の名へ戻しても、捨てた要求は送られない
  rename("甲社");
  press("西問屋");
  await ok();
  rename("甲商店");
  await no(broken);
  click($("lostdo"));
  await ok({ id: 1, name: "甲商店" });
  expect(took()).toEqual([house(1, 12), named(1, "甲商店"), named(1, "甲商店")]);
  expect([rows(), lost()]).toEqual([["甲商店西問屋2", "乙社問屋なし1"], ""]);
  // 捨てた変更は、描き直しても出ない
  press("南問屋");
  await no(broken);
  click($("lostgo"));
  pick("乙社");
  expect([took(), rows()[0]]).toEqual([[house(1, 13)], "甲商店西問屋2"]);
});

it.each([
  ["例外", new Error("届かない"), "丙社を保存できたか分かりません。"],
  ["文字だけ", "引数が違う", "丙社を保存できませんでした。"],
  ["番号の無い internal", { ...broken, error_id: null }, "丙社を保存できませんでした。"],
])("UI-WRITE-D3: %s の返事も、帯で受ける。前の失敗の番号は残らない", async (_, e, say) => {
  await open();
  add("丙社");
  const ask = ["create_supplier", { name: "丙社", defaultWholesalerId: null }];
  const unnumbered = () => {
    expect(took()).toEqual([ask]);
    expect(lost()).toBe(`${say}打った内容は残っています。保存しないもう一度保存`);
    expect(usable()).toEqual(TWO);
    expect(nameBox()?.value).toBe("丙社");
  };
  await no(e); // 初めの失敗
  unnumbered();
  click($("lostdo"));
  await no(broken);
  // 1 度でも返事を失えば、書けたかは分からないまま
  expect([took(), lost()]).toEqual([[ask], `${say}（E-1）保存しないもう一度保存`]);
  click($("lostdo"));
  await no(e);
  unnumbered();
});

it("UI-WRITE-D3: 断られたら、名前の欄の下に理由を出し、打った字を残す。もう一度保存が断られたときも同じ", async () => {
  await open();
  rename("甲商会");
  await no(broken);
  click($("lostdo"));
  await no(denied);
  expect([lost(), why(), nameBox()?.value, at()]).toEqual(["", "断る訳", "甲商会", nameBox()]);
  press("西問屋"); // 失敗ではないので、次を通す
  await ok();
  expect(took()).toEqual([named(1, "甲商会"), named(1, "甲商会"), house(1, 12)]);
});

it("UI-WRITE-D4: メーカーを統合してから取り消すと、動いた物だけが戻る。廃番も一緒に動く", async () => {
  await open({
    goods: [...GOODS, item("糸5", "甲社", true)],
    makers: [maker(1, "甲社", 11, 7), maker(2, "乙社", null, 2), maker(3, "丙社", null)],
  });
  expect(moves("甲社", "乙社")).toBe(
    "なくなる甲社3商品↓3商品と仕入れ7件が移る残る乙社1商品 → 4商品",
  );
  merge("甲社", "乙社");
  expect(rows()).toHaveLength(3);
  await ok();
  expect([rows(), head()]).toEqual([["乙社問屋なし4", "丙社問屋なし0"], "乙社"]);
  press("統合を取り消す");
  await ok();
  expect(took()).toEqual([merged("supplier", 1, 2), UNDO]);
  // 元から乙社の商品は、甲社へ動かない。見ているのは、残したほうのまま
  expect([rows(), head()]).toEqual([["甲社東問屋3", "乙社問屋なし1", "丙社問屋なし0"], "乙社"]);
  expect(await goods()).toEqual(["甲社/問屋東問屋", "甲社/問屋東問屋", "乙社/問屋問屋なし", "/"]);
  expect(moves("乙社", "丙社")).toBe(
    "なくなる乙社1商品↓1商品と仕入れ2件が移る残る丙社0商品 → 1商品",
  );
  expect(moves("丙社", "乙社")).toBe("なくなる丙社0商品↓0商品が移る残る乙社1商品 → 1商品");
  // 続けて統合すると、前に移った分も数える
  merge("甲社", "乙社");
  await ok();
  // ほかの相手へ移るだけで、取り消すボタンは消え、戻っても無い
  const undo = () => has("統合を取り消す");
  expect(undo()).toBe(true);
  pick("丙社");
  expect(undo()).toBe(false);
  pick("乙社");
  expect(undo()).toBe(false);
  expect(moves("乙社", "丙社")).toContain("4商品と仕入れ9件が移る");
  expect(took()).toEqual([merged("supplier", 1, 2)]);
  expect((await goods()).sort()).toEqual(["/", ...Array<string>(3).fill("乙社/問屋問屋なし")]);
});

it("UI-WRITE-D4: 開いた後に足したメーカーへ統合して取り消しても、仕入れの数が残らない。商品が 0 でも、仕入れの数を言う", async () => {
  await open({
    goods: [],
    makers: [maker(1, "甲社", 11, 7), maker(2, "乙社", null)],
  });
  add("丙社");
  await ok({ id: 7, name: "丙社" });
  expect(moves("甲社", "丙社")).toContain("0商品と仕入れ7件が移る");
  merge("甲社", "丙社");
  await ok();
  press("統合を取り消す");
  await ok();
  expect(moves("丙社", "乙社")).toContain("↓0商品が移る");
  const made = ["create_supplier", { name: "丙社", defaultWholesalerId: null }];
  expect(took()).toEqual([made, merged("supplier", 1, 7), UNDO]);
});

it("UI-WRITE-D4: 取り消しに失敗して保存しないを押しても、もう一度取り消せる。ほかの相手か操作へ移ると、ボタンは消える", async () => {
  await open();
  const undo = "統合を取り消す";
  merge("甲社", "乙社");
  await ok();
  press(undo);
  await no(broken);
  click($("lostgo"));
  press(undo);
  await ok();
  expect(took()).toEqual([merged("supplier", 1, 2), UNDO, UNDO]);
  expect(await goods()).toEqual(["甲社/問屋東問屋", "甲社/問屋東問屋", "乙社/問屋問屋なし", "/"]);
  click($("vh"));
  const joined = async (from: number, name: string) => {
    merge(name, "西問屋");
    await ok();
    expect([took(), has(undo)]).toEqual([[merged("wholesaler", from, 12)], true]);
  };
  await joined(11, "東問屋");
  type($("vq"), "南");
  expect([head(), has(undo)]).toEqual(["南問屋", false]);
  type($("vq"), "");
  add("東問屋");
  expect(took()).toEqual([["create_wholesaler", { name: "東問屋", yearEndCutoff: "12-31" }]]);
  await ok({ id: 14, name: "東問屋" });
  await joined(14, "東問屋");
  press("ほかの問屋をここへ統合する");
  press("やめる");
  expect([head(), has(undo)]).toEqual(["西問屋", false]);
});

it("UI-WRITE-D4: 問屋を統合した直後の取り消し。引き継いだ締め日も戻る。断りや失敗では、取り消しは消えない", async () => {
  await open();
  click($("vh"));
  merge("東問屋", "西問屋");
  await no(broken);
  click($("lostgo"));
  expect(head()).toBe("問屋を統合する"); // 元の面へ戻る
  press("統合する");
  await ok();
  expect(rows()).toEqual(["西問屋20日1", "南問屋12月5日0"]);
  press("月末");
  await no({ ...denied, kind: "not_found" });
  enter(); // 名を変えていない
  press("統合を取り消す");
  await no(broken);
  expect(rows()).toHaveLength(2);
  click($("lostdo"));
  const ask = merged("wholesaler", 11, 12);
  expect(took()).toEqual([ask, ask, cut(12, "西問屋", "12-31"), UNDO, UNDO]);
  await ok();
  expect(rows()).toEqual(["東問屋20日1", "西問屋締め日なし0", "南問屋12月5日0"]);
  expect([head(), text($("vwill"))]).toEqual(["西問屋", "統合を取り消しました。"]);
  expect(has("統合を取り消す")).toBe(false);
  // 両方に締め日が在れば、残したほうのまま。取り消しても替わらない
  merge("東問屋", "南問屋");
  await ok();
  expect(rows()).toEqual(["西問屋締め日なし0", "南問屋12月5日1"]);
  press("統合を取り消す");
  await ok();
  expect(took()).toEqual([merged("wholesaler", 11, 13), UNDO]);
  expect(rows()).toEqual(["東問屋20日1", "西問屋締め日なし0", "南問屋12月5日0"]);
  expect((await goods())[0]).toBe("甲社/問屋東問屋");
});

it("UI-WRITE-D5: 長く待つときだけ「保存しています」を出す。もう一度保存でも同じ", async () => {
  await open();
  vi.useFakeTimers();
  press("西問屋");
  vi.advanceTimersByTime(400);
  expect(lost()).toBe("");
  vi.advanceTimersByTime(200);
  expect(lost()).toBe("保存しています");
  await no(broken);
  expect(lost()).toBe(LOST);
  click($("lostdo"));
  vi.advanceTimersByTime(600);
  expect([lost(), usable()]).toEqual(["保存しています", ["焦点 "]]);
  await ok();
  expect(lost()).toBe("");
  press("東問屋");
  await ok();
  vi.advanceTimersByTime(1000);
  expect([took(), lost()]).toEqual([[house(1, 12), house(1, 12), house(1, 11)], ""]);
});

it("UI-WRITE-D1: 送る口は、返事が済むまで、どこから呼ばれても次を始めない", async () => {
  await open();
  const { send } = await import("../data/send");
  const asked: string[] = [];
  const job = (what: string) => {
    send({
      ask: () => {
        asked.push(what);
        return Promise.reject(new Error());
      },
      done: () => undefined,
      refused: () => undefined,
    });
  };
  job("初め");
  job("待つ間");
  await settle();
  job("失敗の後");
  expect(asked).toEqual(["初め"]);
});
