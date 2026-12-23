// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import { all, saveItem } from "../data/goods";
import { findLinks, saveLink } from "../data/reprice";
import { NAV } from "../shared";
import { S } from "../state";
import { $, ask, btn, clashes, LINKGO, mark, sentText, slim2, told, undo, yen } from "./base";
import { settleClash } from "./box";
import { summary } from "./home";
import { prefill, rclear, rpaint } from "./regist";
import { goTo } from "./shell";

// ここから「レジの商品と合わせる」画面。名前もJANも同じなら自動で結び、違うものと、売価の食い違いだけを聞く
S.links = [];
S.lpick = 0;
export let lsaid = "";
S.lback = null;
export function makeLinks() {
  S.links = findLinks();
  lsaid = all().length
    ? `${all().length - S.links.filter((x) => x.i).length}商品は、名前とJANが同じなので結びました。`
    : "";
}
export const ldone = (x) =>
  x.done || (!x.i && all().some((i) => i.no === x.q.no) ? "登録した" : "");
export const lrows = () => [
  ...S.links.map((x) => ({ x, i: x.i })),
  ...clashes().map((i) => ({ i })),
];
export const lopen = (y) => !y.x || !ldone(y.x);
export const lrest = () => lrows().filter(lopen).length;
export function lpaint() {
  const v = lrows(),
    n = lrest(),
    c = clashes().length;
  if (S.lpick >= v.length) S.lpick = 0;
  $("lnow").innerHTML = n ? `決める商品が<em>${n}</em>つあります。` : "全部合いました。";
  $("llist").innerHTML =
    v
      .map(
        ({ x, i }, k) =>
          `<tr data-k="${k}" class="end ${k === S.lpick ? "cur" : ""}"><td style="padding-left:10px"><button class="pick">${x ? x.q.name : i.name}</button></td><td>${i ? i.name : "—"}</td><td class="num">${yen(x ? x.q.price : i.clash)}</td><td class="num">${i ? yen(i.price) : "—"}</td><td class="word ${x && ldone(x) ? "quiet" : ""}">${x ? ldone(x) || mark(i ? "同じ商品ですか" : "店にまだ") : mark("値段が違う")}</td></tr>`,
      )
      .join("") || `<tr><td colspan="5">合わせる商品はありません。</td></tr>`;
  const y = v[S.lpick],
    P = $("lpane");
  if (!y)
    P.innerHTML = `<h2 tabindex="-1">全部合いました</h2><div class="ask">${btn("lend", "ホームへ", "main")}</div>`;
  else if (!y.x)
    P.innerHTML = `<h2 tabindex="-1">${y.i.name}</h2>${slim2([
      ["アプリの売価", `${y.i.price}円`],
      ["レジの売価", `${y.i.clash}円`],
    ])}${ask("値段が違う", btn("useapp", `アプリの${y.i.price}円にする`), btn("usereg", `レジの${y.i.clash}円にする`))}`;
  else {
    const { q, i } = y.x,
      d = ldone(y.x),
      row = (t, a, b, c = "") =>
        `<tr class="${b !== undefined && a !== b ? "diff" : ""}"><th scope="row">${t}</th><td class="${c}">${a}</td>${i ? `<td class="${c}">${b}</td>` : ""}</tr>`;
    P.innerHTML =
      `<h2 tabindex="-1">${q.name}</h2><table class="vs"><colgroup><col><col>${i ? "<col>" : ""}</colgroup><thead><tr><th></th><th>レジ</th>${i ? "<th>店の商品</th>" : ""}</tr></thead><tbody>${row("商品名", q.name, i?.name)}${row("売価", yen(q.price), i && yen(i.price))}${row("JAN", q.no, i?.no, "jan")}</tbody></table>` +
      (d
        ? told(`${d}商品です。`, y.x.done ? undo("lredo") : "")
        : i
          ? ask("同じ商品ですか", btn("lsame", "同じ商品"), btn("lother", "別の商品"))
          : ask(
              "店にまだない商品です",
              btn("lreg", "店の商品として登録"),
              btn("lskip", "レジだけに置く"),
            ));
  }
  $("lgo").hidden = c < 4;
  $("lundo").hidden = !S.lback;
  $("lwill").textContent = lsaid || (c > 3 ? `値段が違う商品が${c}つあります。` : "");
}
export const lnext = () => {
  const k = lrows().findIndex(lopen);
  if (k >= 0) S.lpick = k;
  summary();
  lpaint();
  $("lpane").querySelector("h2").focus();
};

/** この画面へ移ってきたとき */
export function arrive(t) {
  S.lpick = 0;
  S.lback = null;
  lnext();
}

export function init() {
  LINKGO.dataset.go = "link";
  $("llist").addEventListener("click", (e) => {
    const k = e.target.closest("tr")?.dataset.k;
    if (k === undefined) return;
    S.lpick = +k;
    lsaid = "";
    S.lback = null;
    lpaint();
    $("lpane").querySelector("h2").focus();
  });
  $("lpane").addEventListener("click", (e) => {
    const act = e.target.dataset.act,
      y = lrows()[S.lpick];
    if (!act) return;
    lsaid = "";
    S.lback = null;
    if (act === "lend") {
      goTo(NAV("home"), "nav");
      return;
    }
    if (act === "useapp" || act === "usereg") {
      settleClash(y.i, act === "usereg");
      lsaid = act === "usereg" ? `${y.i.name}を${y.i.price}円にしました。` : sentText(y.i);
    }
    if (act === "lsame") {
      const { q, i } = y.x;
      saveLink(y.x, { done: "結んだ" });
      if (q.price !== i.price) saveItem(i, { clash: q.price, reg: q.price });
    } // 結ぶだけでは、どちらの値段も変えない
    if (act === "lother") {
      saveLink(y.x, { was: y.x.i, i: null });
      lpaint();
      $("lpane").querySelector("h2").focus();
      return;
    }
    if (act === "lskip") saveLink(y.x, { done: "レジだけの" });
    if (act === "lredo") {
      const x = y.x;
      if (x.i?.clash) saveItem(x.i, { clash: null });
      saveLink(x, { done: "", i: x.i ?? x.was ?? null });
      lpaint();
      $("lpane").querySelector("h2").focus();
      return;
    }
    if (act === "lreg") {
      const { q } = y.x,
        b = document.createElement("button");
      b.dataset.go = "regist";
      rclear(false);
      goTo(b, "in");
      prefill({ rjan: q.no, rname: q.name, rprice: q.price });
      rpaint();
      return;
    }
    lnext();
  });
  $("lgo").addEventListener("click", () => {
    const v = clashes().map((i) => [i, i.clash]);
    v.forEach(([i]) => settleClash(i, false));
    S.lback = () => v.forEach(([i, c]) => saveItem(i, { clash: c, reg: c }));
    lsaid = `${v.length}商品をアプリの売価にしました。`;
    lnext();
  });
  $("lundo").addEventListener("click", () => {
    S.lback();
    S.lback = null;
    lsaid = "";
    lnext();
  });
}
