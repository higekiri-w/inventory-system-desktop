// @vitest-environment happy-dom
// 書く物を順に送る列の、1 組の試験（UI-WRITE-D10・D11、D-153 の (4)）。UI-02・UI-15 ほか、書く画面の全部が通る（REQ を満たした印ではない）。
// どの画面の物でもない偽の要求を積み、返事を好きな時に返す。
// 送った物は、いつも列を丸ごと比べる。画面の試験は、その画面が渡す相手と値だけを見る
import { createElement as h, Fragment } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Job, Reply } from "../data/send";
import type { Route } from "../screens/shell";

const native = {
  fail: false,
  on: [] as ((e: { preventDefault: () => void }) => void)[],
  destroy: vi.fn(() => Promise.resolve()),
};
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    destroy: native.destroy,
    onCloseRequested: (f: (typeof native.on)[number]) => {
      if (native.fail) return Promise.reject(new Error("置けない"));
      native.on.push(f);
      return Promise.resolve();
    },
  }),
}));
const shut = vi.fn();
vi.mock("../start", () => ({ start: () => undefined, shut }));
vi.mock("../data/load", () => ({ load: () => Promise.resolve() }));

let Q: typeof import("../data/send");
let shell: typeof import("../screens/shell");
let S: (typeof import("../state"))["S"];

/** 送った物と、その返事 */
let sent: { what: string; ok: (v: unknown) => void; no: (e: unknown) => void; lose: () => void }[];
let checked = 0;
/** 前に見た後に送った物の全部 */
const took = () => {
  const v = sent.slice(checked).map((x) => x.what);
  checked = sent.length;
  return v;
};
const settle = async () => {
  for (let k = 0; k < 20; k++) await Promise.resolve();
};
const call = <T>(what: string) =>
  new Promise<Reply<T>>((yes, no) => {
    sent.push({
      what,
      ok: (data) => {
        yes({ status: "ok", data: data as T });
      },
      no: (error) => {
        yes({ status: "error", error: error as string });
      },
      lose: () => {
        no(new Error("返事なし"));
      },
    });
  });
/** 終わりに送った物へ返す */
const reply = async (how: "ok" | "no" | "lose", v?: unknown) => {
  const x = sent.at(-1);
  if (!x) throw new Error("送った物が無い");
  x[how](v);
  await settle();
};
const broken = { kind: "internal", message: "裏側の文", field: null, error_id: "E-1" };
const denied = { kind: "validation", message: "断る訳", field: null, error_id: null };

/** 画面の値と、起きたこと */
let shown: Record<string, number>;
let log: unknown[];
/** 赤の数を 3 にする、の 1 件。look は、裏側の今の数を読む */
const set = (to: string, n: number, more: Partial<Job<number>> = {}): Job<number> => ({
  to,
  what: `${to}の数`,
  ask: () => call(`${to}を${n}に`),
  look: async (reset) => {
    const r = await call<number>(`${to}を読む`);
    if (r.status === "error") return r;
    if (r.data !== n && reset) shown[to] = r.data;
    return { status: "ok", data: r.data === n ? n : null };
  },
  done: (v, last) => {
    log.push([`${to}は${v}`, last]);
  },
  ...more,
});
const inert = () => document.querySelector("main")?.hasAttribute("inert");
/** 使う人が打って、欄を離れる。窓が止まっている間は、打てない */
const type = (to: string, n: number) => {
  if (inert()) return false;
  shown[to] = n;
  Q.post(set(to, n));
  return true;
};

const $ = (id: string) => document.getElementById(id);
const visible = (box: string) =>
  [...document.querySelectorAll<HTMLElement>(`${box} button`)].filter(
    (b) => !b.closest("[hidden]"),
  );
const press = async (t: string, box = "#lost") => {
  const b = visible(box).find((x) => x.textContent === t);
  if (!b) throw new Error(`「${t}」が無い`);
  b.click();
  await settle();
};
/** 上の帯の文と、押せるボタン */
const band = () => {
  const box = $("lost");
  if (!box || box.hidden) return [];
  const say = [...box.querySelectorAll("span")].filter((x) => !x.hidden).map((x) => x.textContent);
  return [say.join(""), ...visible("#lost").map((x) => x.textContent)];
};
const ask = () => {
  const d = $("bdlg");
  return d && [d.querySelector("h2")?.textContent, ...visible("#bdlg").map((x) => x.textContent)];
};

let route: Route;
const bye = vi.fn();
/** 窓の × */
const cross = async () => {
  shell.close(bye);
  await settle();
};
const key = (k: string, more = {}) =>
  document.body.dispatchEvent(
    new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...more }),
  ); // 止めれば false

const heard: Parameters<typeof document.addEventListener>[] = [];
const hear = document.addEventListener.bind(document);
document.addEventListener = (...a: (typeof heard)[number]) => {
  heard.push(a);
  hear(...a);
};
beforeEach(async () => {
  for (const a of heard.splice(0)) document.removeEventListener(...a);
  vi.resetModules();
  vi.restoreAllMocks();
  sessionStorage.clear();
  document.body.innerHTML = `<div id="root"></div><nav id="menu"><button data-go="goods">商品</button></nav>
    <main><div class="pane"><h2 tabindex="-1">題</h2><input id="f"></div></main><main id="boot" hidden></main>`;
  Object.assign(native, { fail: false, on: [] });
  for (const f of [native.destroy, shut, bye]) f.mockReset();
  [sent, checked, shown, log] = [[], 0, {}, []];
  S = (await import("../state")).S;
  S.lostBy = null;
  Q = await import("../data/send");
  shell = await import("../screens/shell");
  const { Confirm } = await import("../confirm");
  const root = $("root");
  if (!root) throw new Error("#root がない");
  flushSync(() => {
    createRoot(root).render(h(Fragment, null, h(shell.Bar), h(shell.Bye), h(Confirm)));
  });
  route = { title: "", View: () => null, arrive: null, back: null };
  shell.init(new Proxy({}, { get: () => route }) as Parameters<typeof shell.init>[0]);
  // 初めの画面を開くと、main が隠れる。この試験の main は、どの画面でもない
  document.querySelector("main")?.removeAttribute("hidden");
  $("f")?.focus();
});
/** 返事を待ったまま終えると、「保存しています」を出す 0.5 秒の時計が、画面を捨てた後に鳴る。返した後に送られた物へも返す */
afterEach(async () => {
  for (const x of sent) {
    x.no(broken);
    await settle();
  }
});

const at = () => document.activeElement?.id;

// ---- 積む・失敗・断り・返事なし
it("UI-WRITE-D11 の 1・6: 前の返事が来てから次を送る。後ろに同じ相手の物が在る間は、値を替えてよいと言わない", async () => {
  type("赤", 3);
  type("青", 1);
  type("赤", 5);
  expect([took(), Q.bar.left, inert()]).toEqual([["赤を3に"], 3, false]);
  await reply("ok", 3);
  expect(took()).toEqual(["青を1に"]);
  await reply("ok", 1);
  expect(took()).toEqual(["赤を5に"]);
  await reply("ok", 5);
  expect([took(), Q.bar.left]).toEqual([[], 0]);
  expect(log).toEqual([
    ["赤は3", false],
    ["青は1", true],
    ["赤は5", true],
  ]);
});
it("UI-WRITE-D11 の 1: 止めない書込みの返事が来るまで、後ろの send を送らない。待つ間は窓を止める", async () => {
  type("赤", 3);
  Q.send(set("復元", 1));
  Q.send(set("続けて押した 2 回目", 1));
  expect([took(), inert()]).toEqual([["赤を3に"], true]);
  await reply("ok", 3);
  expect([took(), inert()]).toEqual([["復元を1に"], true]);
  await reply("ok", 1);
  expect([took(), inert()]).toEqual([[], false]);
});
it("UI-WRITE-D11 の 2: 止めない書込みの失敗は、窓も焦点も動かさない。帯が名指しし、後ろに積み続ける。「もう一度保存」は同じ物を送る", async () => {
  type("赤", 3);
  await reply("no", broken);
  expect([inert(), at(), band()]).toEqual([
    false,
    "f",
    ["赤の数を保存できませんでした。（E-1）", "保存しない", "もう一度保存"],
  ]);
  type("赤", 5);
  type("青", 1);
  expect([took(), Q.bar.left]).toEqual([["赤を3に"], 3]);
  await press("もう一度保存");
  expect([took(), band()]).toEqual([["赤を3に"], []]);
  await reply("ok", 3);
  expect(took()).toEqual(["赤を5に"]);
});
it("UI-WRITE-D11 の 2: 「保存しない」は、その 1 件だけを捨てて読み直す。同じ相手の物が後ろに在れば、画面の値は替えない", async () => {
  type("赤", 3);
  type("赤", 5);
  type("青", 1);
  await reply("no", broken);
  await press("保存しない");
  expect([took(), inert()]).toEqual([["赤を3に", "赤を読む"], true]);
  await reply("ok", 1);
  expect([took(), shown, log, inert()]).toEqual([["赤を5に"], { 赤: 5, 青: 1 }, [], false]);
});
it("UI-WRITE-D11 の 2: 「保存しない」の読み直しの間は打てない。読み終えたら、画面を読んだ値に戻し、その後に打った数は消えない", async () => {
  type("赤", 3);
  await reply("no", broken);
  await press("保存しない");
  expect([type("赤", 5), shown.赤]).toEqual([false, 3]);
  await reply("ok", 1);
  expect([shown.赤, type("赤", 5)]).toEqual([1, true]);
  expect(took()).toEqual(["赤を3に", "赤を読む", "赤を5に"]);
  await reply("ok", 5);
  expect(shown.赤).toBe(5);
});
it("UI-WRITE-D11 の 2: 断られた物を捨て、読み直しに失敗したら、押せるのは「もう一度読む」だけ。捨てた物は送らず、後ろは残る", async () => {
  type("赤", 3);
  type("青", 1);
  await reply("no", denied);
  expect(band()).toEqual(["赤の数を保存できませんでした。断る訳", "保存しない"]);
  await press("保存しない");
  await reply("lose");
  expect([band(), inert(), Q.bar.left]).toEqual([
    ["赤の数を読めませんでした。", "もう一度読む"],
    true,
    2,
  ]);
  await press("もう一度読む");
  await reply("no", broken);
  expect(band()).toEqual(["赤の数を読めませんでした。", "もう一度読む"]);
  await press("もう一度読む");
  await reply("ok", 1);
  expect([took(), shown, band()]).toEqual([
    ["赤を3に", "赤を読む", "赤を読む", "赤を読む", "青を1に"],
    { 赤: 1, 青: 1 },
    [],
  ]);
});
it("UI-WRITE-D11 の 2: 帯の「保存しない」も、打ちかけを積んでから受ける。読めない字なら、読み直さない", async () => {
  let ok = false;
  route.take = () => {
    if (ok && shown.赤 !== 8) type("赤", 8);
    return ok;
  };
  type("赤", 3);
  await reply("no", broken);
  await press("保存しない");
  expect([took(), inert(), band().length]).toEqual([["赤を3に"], false, 3]);
  ok = true;
  await press("保存しない");
  await reply("ok", 1);
  expect([took(), shown.赤]).toEqual([["赤を読む", "赤を8に"], 8]);
});
it("UI-WRITE-D3: send が断られたら refused を呼び、帯を出さない。refused が無ければ、帯に訳を出す", async () => {
  const refused = vi.fn();
  Q.send(set("赤", 3, { refused }));
  await reply("no", denied);
  expect([refused.mock.calls, band(), inert()]).toEqual([[["断る訳"]], [], false]);
  Q.send(set("赤", 3));
  await reply("no", denied);
  expect([band(), at()]).toEqual([
    ["赤の数を保存できませんでした。断る訳", "保存しない"],
    "lostgo",
  ]);
});
it("UI-WRITE-D11 の 5: 返事を失ったら読み直す。書けていれば結果へ進み、後ろの物も送る", async () => {
  type("赤", 3);
  type("赤", 5);
  await reply("lose");
  expect([took(), band()]).toEqual([["赤を3に", "赤を読む"], []]);
  await reply("ok", 3);
  expect([took(), log]).toEqual([["赤を5に"], [["赤は3", false]]]);
});
it("UI-WRITE-D11 の 5: 書けていなければ、同じ物を 1 度だけ自動で送り直す。また失えば、分からないと言う", async () => {
  type("赤", 3);
  await reply("lose");
  await reply("ok", 1);
  expect(took()).toEqual(["赤を3に", "赤を読む", "赤を3に"]);
  await reply("lose");
  expect([took(), band()]).toEqual([
    [],
    ["赤の数を保存できたか分かりません。打った内容は残っています。", "保存しない", "もう一度保存"],
  ]);
  // 読み直しで、書けていないと分かった後の失敗は、書けなかったと言う
  await press("もう一度保存");
  await reply("ok", 1);
  await reply("no", broken);
  expect(band()[0]).toBe("赤の数を保存できませんでした。（E-1）");
});
it.each([
  ["失敗", "no", broken],
  ["断り", "no", denied],
  ["例外", "lose", undefined],
] as const)(
  "UI-WRITE-D11 の 5: 返事を失った後の読み直しも読めない（%s）。分からないと言い、「もう一度保存」は読み直しから始める",
  async (_, how, v) => {
    type("赤", 3);
    await reply("lose");
    await reply(how, v);
    expect([took(), band()[0]]).toEqual([
      ["赤を3に", "赤を読む"],
      "赤の数を保存できたか分かりません。打った内容は残っています。",
    ]);
    await press("もう一度保存");
    expect(took()).toEqual(["赤を読む"]);
    await reply("ok", 3);
    expect([took(), log, band()]).toEqual([[], [["赤は3", true]], []]);
  },
);
it("UI-WRITE-D11 の 5: 「保存しない」を押しても、読み直して書けていれば、書けた時と同じに進む", async () => {
  Q.send(set("赤", 3));
  await reply("no", broken);
  expect(at()).toBe("lostdo");
  await press("保存しない");
  await reply("ok", 3);
  expect([took(), log, inert()]).toEqual([["赤を3に", "赤を読む"], [["赤は3", true]], false]);
});
it("UI-WRITE-D11 の 5: 返事が null の書込み（取り消し、バックアップの時刻）は、true に替えて返せば、書けたと分かる。いなければ、画面を読んだ値に戻す", async () => {
  // 今の時刻を読み、選んだ時刻なら書けている
  let field = "12:00";
  const job: Job<true> = {
    to: "時刻",
    what: "時刻",
    ask: async () => {
      const r = await call<null>("12:00にする");
      return r.status === "error" ? r : { status: "ok", data: true };
    },
    look: async (reset) => {
      const r = await call<string>("時刻を読む");
      if (r.status === "error") return r;
      if (reset) field = r.data;
      return { status: "ok", data: r.data === "12:00" || null };
    },
    done: (v) => {
      log.push(v);
    },
  };
  Q.send(job);
  await reply("ok", null);
  expect([took(), log]).toEqual([["12:00にする"], [true]]);
  Q.send(job);
  await reply("lose");
  await reply("lose");
  await press("保存しない");
  await reply("ok", "12:00"); // 書けていた
  expect([took(), log, field]).toEqual([
    ["12:00にする", "時刻を読む", "時刻を読む"],
    [true, true],
    "12:00",
  ]);
  Q.send(job);
  await reply("no", broken);
  await press("保存しない");
  await reply("ok", "16:00"); // 書けていない
  expect([log.length, field, inert()]).toEqual([2, "16:00", false]);
});
it("UI-WRITE-D11 の 5: look の無い物は、書けたか分からないまま捨てたら、窓を読み直す。書けなかったと分かっていれば、読み直さない", async () => {
  const load = vi.spyOn(window.location, "reload").mockImplementation(() => undefined);
  const job = set("赤", 3, { look: undefined });
  Q.send(job);
  await reply("no", broken);
  await press("保存しない");
  expect([load.mock.calls.length, inert(), document.activeElement?.textContent]).toEqual([
    0,
    false,
    "題",
  ]);
  Q.send(job);
  await reply("lose");
  expect([took(), band()[0]]).toEqual([
    ["赤を3に", "赤を3に"],
    "赤の数を保存できたか分かりません。打った内容は残っています。",
  ]);
  await cross(); // 閉じる印が在っても、読み直すと決めたら、閉じず、聞かない
  await press("保存しない");
  await cross();
  expect([load.mock.calls.length, bye.mock.calls.length, ask()]).toEqual([1, 0, null]);
});
it("読むだけの物の帯は「読めませんでした。」「やめる」「もう一度読む」", async () => {
  Q.send(set("問い", 1, { read: true, what: undefined }));
  await reply("no", broken);
  expect(band()).toEqual(["読めませんでした。（E-1）", "やめる", "もう一度読む"]);
});
it("UI-WRITE-D5: 0.5 秒待つと、窓を止める物だけ「保存しています」を出す", async () => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  try {
    type("赤", 3);
    vi.advanceTimersByTime(600);
    expect($("lost")?.hidden).toBe(true);
    Q.send({ done: () => undefined });
    expect($("lost")?.textContent).toBe("保存しています");
    await reply("ok", 3);
    expect($("lost")?.hidden).toBe(true);
    Q.send(set("復元", 1, { quiet: true }));
    vi.advanceTimersByTime(600);
    expect($("lost")?.hidden).toBe(true);
  } finally {
    vi.useRealTimers();
  }
});

// ---- 移る前と × の前に、列を空にする
it("UI-WRITE-D11 の 3: 画面を移る押しは、打ちかけを積み、列が空になってから 1 回だけ届く", async () => {
  const went = vi.fn();
  let typed = true;
  route.take = () => {
    if (typed) type("赤", 3);
    typed = false;
    return true;
  };
  const b = document.querySelector<HTMLElement>("nav button");
  b?.addEventListener("click", went);
  b?.click();
  expect([took(), went.mock.calls.length, inert()]).toEqual([["赤を3に"], 0, true]);
  await reply("no", broken); // 失敗したら移らず、帯へ焦点を移す
  expect([went.mock.calls.length, at()]).toEqual([0, "lostdo"]);
  await press("もう一度保存");
  await reply("ok", 3);
  expect(went).toHaveBeenCalledTimes(1);
  b?.click(); // 何も残っていなければ、待たずに届く
  expect(went).toHaveBeenCalledTimes(2);
});
it("UI-WRITE-D11 の 3: 読めない打ちかけが在れば移らない。断られた物の後に移ろうとすれば、「保存しない」へ焦点を移す", async () => {
  const went = vi.fn();
  const b = document.querySelector<HTMLElement>("nav button");
  b?.addEventListener("click", went);
  route.take = () => false;
  b?.click();
  expect([went.mock.calls.length, inert()]).toEqual([0, false]);
  route.take = undefined;
  type("赤", 3);
  await reply("no", denied);
  b?.click();
  expect([went.mock.calls.length, at()]).toEqual([0, "lostgo"]);
});
it("UI-WRITE-D11 の 4: × は、書き終えてから閉じる。待つ間に 2 回目が来たら、消える数を見せて選んでもらう", async () => {
  for (const n of [1, 2, 3]) type("赤", n);
  await cross();
  expect([ask(), inert(), bye.mock.calls.length]).toEqual([null, true, 0]);
  await cross();
  expect(ask()).toEqual(["3件が消えることがあります", "待つ", "閉じる"]);
  await cross(); // 窓が出ている間の × は、同じ窓のまま
  expect(document.querySelectorAll("#bdlg")).toHaveLength(1);
  for (const n of [1, 2, 3]) await reply("ok", n);
  // 書き終えても、答えるまで閉じず、窓も消えない
  expect([took().length, Q.bar.left, bye.mock.calls.length, ask()?.length]).toEqual([3, 0, 0, 3]);
  await press("待つ", "#bdlg");
  expect([bye.mock.calls.length, ask()]).toEqual([1, null]);
});
it("UI-WRITE-D11 の 4: 「待つ」なら、書き終えてから閉じる。「閉じる」なら、すぐ閉じる", async () => {
  type("赤", 3);
  await cross();
  await cross();
  await press("待つ", "#bdlg");
  expect([bye.mock.calls.length, inert(), ask()]).toEqual([0, true, null]);
  await cross(); // 待つと決めた後の × も、もう一度聞く
  expect(ask()?.[0]).toBe("1件が消えることがあります");
  await press("待つ", "#bdlg");
  await reply("ok", 3);
  expect(bye).toHaveBeenCalledTimes(1);
  type("赤", 5);
  await cross();
  await cross();
  await press("閉じる", "#bdlg");
  expect(bye).toHaveBeenCalledTimes(2);
});
it("UI-WRITE-D11 の 4: 読めない打ちかけは、1 回目の × で欄へ戻し、2 回目で聞く。「待つ」で、また欄へ戻る", async () => {
  route.take = () => false;
  await cross();
  expect([ask(), bye.mock.calls.length, inert()]).toEqual([null, 0, false]);
  await cross();
  expect(ask()?.[0]).toBe("1件が消えることがあります");
  await press("待つ", "#bdlg");
  expect([ask(), bye.mock.calls.length, inert()]).toEqual([null, 0, false]);
  route.take = undefined; // 直した
  await cross();
  expect(bye).toHaveBeenCalledTimes(1);
});
it("UI-WRITE-D11 の 4: 断られた post が残る × も、2 回目で聞く。「保存しない」を押せば、読み終えてから閉じる", async () => {
  type("赤", 3);
  await reply("no", denied);
  await cross();
  expect([ask(), at()]).toEqual([null, "lostgo"]);
  await cross();
  expect(ask()?.[0]).toBe("1件が消えることがあります");
  await press("待つ", "#bdlg");
  await press("保存しない");
  expect([Q.bar.left, bye.mock.calls.length]).toEqual([1, 0]); // 読み終えるまでは、まだ書けていない物に数える
  await reply("ok", 1);
  expect(bye).toHaveBeenCalledTimes(1);
});
it("UI-WRITE-D11 の 4: 返事の来ない読取りだけなら、1 回目の × で閉じる", async () => {
  Q.send(set("問い", 1, { read: true }));
  await cross();
  expect([took(), bye.mock.calls.length, ask()]).toEqual([["問いを1に"], 1, null]);
});
it("UI-WRITE-D11 の 4: 3 つを続ける書込みの途中の × は、終わりまで待つ。done から積んだ物も待つ", async () => {
  Q.send({
    ...set("赤", 3),
    ask: async () => {
      await call("取り消す");
      await call("記録を読む");
      return call<number>("下書きを書く");
    },
    done: () => {
      Q.post(set("青", 1));
    },
  });
  await reply("ok");
  await cross();
  await reply("ok");
  expect([took(), Q.bar.left, bye.mock.calls.length]).toEqual([
    ["取り消す", "記録を読む", "下書きを書く"],
    1,
    0,
  ]);
  await reply("ok", 3);
  expect([took(), bye.mock.calls.length]).toEqual([["青を1に"], 0]);
  await reply("ok", 1);
  expect(bye).toHaveBeenCalledTimes(1);
});
it("UI-WRITE-D11 の 4: 書く物が残っている間は、F5 と Ctrl+R で窓を読み直さない", async () => {
  type("赤", 3);
  const ctrl = { ctrlKey: true };
  expect([key("F5"), key("r", ctrl), key("R", { ...ctrl, shiftKey: true }), key("r")]).toEqual([
    ...[false, false, false],
    true,
  ]);
  await reply("no", broken); // 失敗して残っている間も同じ
  expect(key("F5")).toBe(false);
  await press("もう一度保存");
  await reply("ok", 3);
  expect([key("F5"), key("r", ctrl)]).toEqual([true, true]);
  Q.send(set("問い", 1, { read: true })); // 読むだけの物は、消えて困らない
  expect(key("F5")).toBe(true);
});

// ---- 確認の窓を通る書込み（UI-WRITE-D10）
it("UI-WRITE-D10: 決めた窓の一覧から要求を作る。失敗と断りの後は「合っている」が残り、書けたら忘れる", async () => {
  const { confirm } = await import("../confirm");
  const who = {};
  let n = 3;
  const of = () => ({
    list: [{ who, to: { n } }] as never[],
    ...{ title: "窓", go: "これで入れる", sums: [], heads: [["商品"]] as [string][] },
    rows: [{ who, name: "赤", no: "1", c: [], stop: { why: "多い" } as never }],
  });
  const refused = vi.fn();
  const start = () => {
    confirm(document.body, of, (w) =>
      set("赤", (w.list as { to: { n: number } }[])[0].to.n, { refused }),
    );
  };
  const go = () => $("cgo") as HTMLButtonElement;
  const now = Date.now();
  const clock = vi.spyOn(Date, "now").mockReturnValue(now);
  start();
  clock.mockReturnValue(now + 1000); // 開いて 0.5 秒は、窓が押しを受けない
  expect(go().disabled).toBe(true);
  n = 4; // 答えると、窓は作り直される。送るのは、見えていた物
  document.querySelector<HTMLElement>("[data-ok]")?.click();
  n = 5;
  go().click();
  expect([took(), document.querySelector("#cdlg[open]")]).toEqual([["赤を4に"], null]);
  await reply("no", denied);
  expect(refused.mock.calls).toEqual([["断る訳"]]);
  const again = () => {
    clock.mockReturnValue(Date.now() + 1000);
    start();
    clock.mockReturnValue(Date.now() + 1000);
    return go().disabled;
  };
  expect(again()).toBe(false); // 残っている
  go().click();
  await reply("no", broken);
  await press("もう一度保存"); // 窓を出さずに、同じ要求を送る
  expect([took(), document.querySelector("#cdlg[open]")]).toEqual([["赤を5に", "赤を5に"], null]);
  await reply("ok", 5);
  expect([log, again()]).toEqual([[["赤は5", true]], true]); // 忘れた
});

// ---- 窓の × の受け口（D-153 の (4)）
/** 読み直して、店の版の入口を開く */
const open = async () => {
  vi.resetModules();
  document.body.innerHTML = '<div id="root"></div>';
  await import("../../main");
  await vi.waitFor(() => {
    if (!native.on.length && !native.fail) throw new Error("受け口がまだ");
  });
  for (let k = 0; k < 30; k++) await new Promise((r) => setTimeout(r));
};
/** @tauri-apps/api の onCloseRequested と同じに、止めなければ destroy を呼ぶ */
const x = () => {
  const stop = vi.fn();
  native.on.at(-1)?.({ preventDefault: stop });
  if (!stop.mock.calls.length) void native.destroy();
};
it("D-153: × は、書き終えるまで閉じない。読み直した後も、受け口は 1 つずつ置く", async () => {
  await open();
  x();
  expect([shut.mock.calls.length, native.destroy.mock.calls.length]).toEqual([1, 0]);
  await open();
  expect(native.on).toHaveLength(2);
});
it("D-153: 受け口が壊れたら閉じる。処理の例外と、読み直した後に置けないとき。初めに置けないときは、そのまま閉じられるので何もしない", async () => {
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  native.fail = true;
  await open();
  expect(native.destroy).not.toHaveBeenCalled();
  native.fail = false;
  await open();
  shut.mockImplementation(() => {
    throw new Error("壊れた");
  });
  x();
  expect(native.destroy).toHaveBeenCalledTimes(1);
  native.fail = true;
  await open();
  expect(native.destroy).toHaveBeenCalledTimes(2);
});
