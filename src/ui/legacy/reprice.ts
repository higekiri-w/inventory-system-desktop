// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import { all, saveItem } from "../data/goods";
import { digits, dlgopen, have, plain } from "../shared";
import { S } from "../state";
import { $, btn, deptName, serKey, serName, table, words1 } from "./base";
import { narrow } from "./goods";
import { summary } from "./home";

// ここから「売価の一括変更」の画面。右で選んだ商品を左のリストに入れ、リストの値段を変える。
export let xrows = [];
S.xres = null;
S.xback = null;
export let xold = null;
export const xsplit = (v) => {
  const g = new Map();
  v.forEach((i) => {
    const k = `${serKey(i)}|${i.size}|${i.price}|${i.cost}`;
    g.set(k, [...(g.get(k) ?? []), i]);
  });
  return [...g.values()];
};
export function xcands(q = $("xq").value, maker = "", dept = "") {
  const w = plain(q).split(/\s+/).filter(Boolean),
    m = plain(maker.trim()),
    used = new Set(xrows.flatMap((x) => x.v));
  return xsplit(
    all().filter(
      (i) =>
        !i.gone &&
        !i.sale &&
        !used.has(i) &&
        plain(i.supplier).includes(m) &&
        (!dept || deptName(i) === dept) &&
        w.every((x) => plain(`${i.name} ${i.no} ${i.code}`).includes(x)),
    ),
  ).sort((a, b) => a[0].name.localeCompare(b[0].name, "ja", { numeric: true }));
}
export const xname = (v) => (v.length > 1 ? serName(v[0]) : v[0].name);
export const xsum = (f) => f.reduce((n, x) => n + x.v.length, 0);
// 新しい原価は連絡に載らないので、今の掛け率のまま見込む（円の下は切り捨て）
export const xcost = (x) =>
  x.cost ?? (x.price ? Math.floor((x.price * x.v[0].cost) / x.v[0].price) : x.v[0].cost);
export const xok = (x) => x.price > 0 && x.price < 1e6 && x.price !== x.v[0].price;
export const xready = () => xrows.filter(xok);
export const xopen = () =>
  xrows.length
    ? `<li><div class="what"><b>売価の一括変更</b><p>リストの${xsum(xrows)}商品を、まだ変えていません。</p></div><button class="plain" data-go="reprice" aria-label="売価の一括変更を続ける">続ける</button></li>`
    : "";
export function xdraw() {
  $("xlist").innerHTML =
    xrows
      .map((x, k) => {
        const i = x.v[0],
          n = xname(x.v);
        return `<tr data-k="${k}" class="end"><td>${i.group}</td><td>${words1(i.size)}</td><td>${x.v.length > 1 ? `${x.v.length}${i.color ? "色" : "つ"} <button type="button" class="split" data-split="${k}" aria-label="${n}を1つずつにする">分ける</button>` : i.color}</td><td class="num">${i.price}円</td><td class="num arrived"><input data-f="price" inputmode="numeric" autocomplete="off" value="${x.price ?? ""}" aria-label="${n}の新しい売価"></td><td class="num arrived"><input class="c" data-f="cost" inputmode="numeric" autocomplete="off" aria-label="${n}の新しい原価"></td><td class="word quiet"></td><td><button type="button" class="del" data-del="${k}" aria-label="${n}をリストから外す">×</button></td></tr>`;
      })
      .join("") ||
    `<tr><td colspan="8" style="font-weight:400">右で足した商品が、ここに並びます。</td></tr>`;
  xfoot();
}
export function xfoot() {
  xrows.forEach((x, k) => {
    const tr = $("xlist").children[k],
      c = tr.querySelector("[data-f=cost]");
    if (document.activeElement !== c) c.value = xcost(x);
    tr.querySelector("[data-f=price]").classList.toggle("blank", !x.price);
    tr.querySelector(".word").innerHTML = !x.price
      ? ""
      : x.price >= 1e6
        ? `<span class="ng">大きすぎる</span>`
        : x.price === x.v[0].price
          ? `<span class="ng">今と同じ</span>`
          : x.price < x.v[0].price
            ? "下がる"
            : "";
  });
  const f = xready(),
    rest = xrows.length - f.length;
  $("xgo").hidden = !f.length;
  $("xnow").innerHTML = xrows.length
    ? `変えるのは<em>${xsum(xrows)}</em>商品です。`
    : "変える商品を足します。";
  $("xclear").hidden = !xrows.length && !xold;
  $("xclear").textContent = xold ? "元に戻す" : "リストを空にする";
  $("xwill").innerHTML = f.length
    ? `<b>${xsum(f)}商品</b>の売価を変えます${rest ? `（まだの行が${rest}つ残ります）` : ""}`
    : "";
  summary();
}
// 右の候補は、打った言葉で絞れたときだけ 8 行まで。それより多いときは一覧へ
export const xmeta = (v) =>
  `${v.length > 1 ? `${v.length}${v[0].color ? "色" : "つ"}、` : ""}${v[0].price}円`;
export function xhits() {
  const q = $("xq").value.trim(),
    g = q ? xcands() : [],
    no = digits(q),
    old = no && all().find((i) => i.no === no && (i.gone || i.sale)),
    inn = no && xrows.some((x) => x.v.some((i) => i.no === no));
  $("xhits").innerHTML =
    g
      .slice(0, 8)
      .map(
        (v) =>
          `<button type="button" class="pick2" data-act="xadd" data-name="${v[0].name}"><span>${xname(v)}<small>${xmeta(v)}</small></span><b aria-hidden="true">＋</b></button>`,
      )
      .join("") +
    (g.length > 8
      ? `<p class="quiet" style="margin-top:10px">ほか${g.length - 8}行は、一覧で選べます。</p>`
      : "") +
    (g.length || !q
      ? ""
      : `<p style="margin-top:14px">${old ? `${old.name}は、${old.gone ? "廃番" : "処分価格"}の商品です。` : inn ? "もうリストにあります。" : "見つかりません。"}</p>`);
}
// 一覧から選ぶ: 絞り直しても、選んだものは残る
export let pset = new Map();
export const pkey = (v) => v.map((i) => i.name).join("|");
export const pview = () => xcands($("pq").value, $("pmaker").value, $("pdept").value);
export function pdraw() {
  const g = pview(),
    v = g.slice(0, 200),
    allon = v.length > 0 && v.every((x) => pset.has(pkey(x)));
  $("pgrid").innerHTML =
    v
      .map((x, k) => {
        const on = pset.has(pkey(x));
        return `<button type="button" data-k="${k}" aria-pressed="${on}"><i aria-hidden="true">${on ? "✓" : ""}</i><span>${xname(x)}</span><small>${xmeta(x)}</small></button>`;
      })
      .join("") || "<p>見つかりません。</p>";
  $("pcount").textContent = `${g.length}行${g.length > 200 ? "（先の200行を出しています）" : ""}`;
  $("pall").hidden = !v.length || g.length > 200;
  $("pall").textContent = allon ? "この選択を外す" : `この${v.length}行を全部選ぶ`;
  const n = [...pset.values()].reduce((a, x) => a + x.length, 0);
  $("pgo").disabled = !n;
  $("pgo").textContent = n ? `${n}商品をリストに入れる` : "選んでください";
}
export const xpaint = () => {
  $("xdone").hidden = !S.xres;
  $("xpick").hidden = !!S.xres;
  if (S.xres)
    $("xdone").innerHTML =
      `<h2 tabindex="-1">売価を変えました</h2>${table(["売価", "前", "新しい"], S.xres)}<div class="ask">${btn("xmore", "続けて変える", "main")}${S.xback ? btn("xundo", "取り消す", "undo") : ""}</div>`;
  xdraw();
  xhits();
};
export const xput = (v) => {
  xold = null;
  xrows.push(...v.map((x) => ({ v: x, price: null })));
  $("xq").value = "";
  xdraw();
  xhits();
};
export const xbox = (k) => {
  const b = $("xlist").children[k].querySelector("[data-f=price]");
  b.focus();
  b.select();
  b.scrollIntoView?.({ block: "nearest" });
};

/** この画面へ移ってきたとき */
export function arrive(t) {
  narrow();
  S.xres = S.xback = null;
  xpaint();
  $("xq").focus();
}

export function init() {
  $("xopenlist").addEventListener("click", () => {
    pset = new Map();
    $("pq").value = $("xq").value;
    $("pmaker").value = "";
    $("pdept").innerHTML =
      `<option value="">部門</option>` +
      [...new Set(all().map(deptName))]
        .filter(Boolean)
        .map((n) => `<option>${n}</option>`)
        .join("");
    pdraw();
    dlgopen("pickdlg", true);
    $("pmaker").focus();
  });
  for (const id of ["pq", "pmaker"]) $(id).addEventListener("input", pdraw);
  $("pdept").addEventListener("change", pdraw);
  $("pgrid").addEventListener("click", (e) => {
    const k = e.target.closest("button")?.dataset.k;
    if (k === undefined) return;
    const x = pview()[+k],
      n = pkey(x);
    pset.has(n) ? pset.delete(n) : pset.set(n, x);
    pdraw();
    $("pgrid").children[+k].focus();
  });
  $("pall").addEventListener("click", () => {
    const v = pview(),
      on = v.every((x) => pset.has(pkey(x)));
    v.forEach((x) => (on ? pset.delete(pkey(x)) : pset.set(pkey(x), x)));
    pdraw();
  });
  $("pstop").addEventListener("click", () => dlgopen("pickdlg", false));
  $("pgo").addEventListener("click", () => {
    const at = xrows.length;
    dlgopen("pickdlg", false);
    xput([...pset.values()]);
    xbox(at);
  });
  // 空にしても、次に何かを足すまでは元に戻せる
  $("xclear").addEventListener("click", () => {
    if (xold) {
      xrows = xold;
      xold = null;
    } else {
      xold = xrows;
      xrows = [];
    }
    xdraw();
    xhits();
    $("xq").focus();
  });
  $("xq").addEventListener("input", xhits);
  // 読む（スキャナーは最後に Enter を送る）と、リストに入って売価の欄へ移る
  $("xq").addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing) return;
    e.preventDefault();
    const q = digits(e.target.value),
      has = (i) => i.no === q,
      k = q ? xrows.findIndex((x) => x.v.some(has)) : -1;
    if (k >= 0) {
      $("xq").value = "";
      xhits();
      xbox(k);
      return;
    }
    const v = (q && xcands("").find((x) => x.some(has))) || (xcands().length === 1 && xcands()[0]);
    if (v) {
      xput([v]);
      xbox(xrows.length - 1);
    }
  });
  $("xlist").addEventListener("input", (e) => {
    const x = xrows[+e.target.closest("tr").dataset.k],
      v = digits(e.target.value);
    if (e.target.dataset.f === "price") {
      x.price = v ? +v : null;
      x.cost = undefined;
    } else x.cost = v ? +v : undefined;
    xfoot();
  });
  $("xlist").addEventListener("focusout", (e) => {
    if (e.target.dataset.f === "cost")
      e.target.value = xcost(xrows[+e.target.closest("tr").dataset.k] ?? { cost: "" });
  });
  $("xlist").addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing || e.target.tagName !== "INPUT") return;
    e.preventDefault();
    const at = +e.target.closest("tr").dataset.k,
      k = [...xrows.keys()]
        .sort((a, b) => (a <= at) - (b <= at) || a - b)
        .find((n) => !xrows[n].price);
    k === undefined ? $("xq").focus() : xbox(k);
  });
  $("xlist").addEventListener("click", (e) => {
    const { split, del } = e.target.dataset;
    if (split !== undefined) {
      const x = xrows[+split];
      xrows.splice(+split, 1, ...x.v.map((i) => ({ ...x, v: [i] })));
      xdraw();
      xbox(+split);
    }
    if (del !== undefined) {
      xrows.splice(+del, 1);
      xdraw();
      xhits();
      $("xq").focus();
    }
  });
  $("xpane").addEventListener("click", (e) => {
    const act = e.target.dataset.act;
    if (!act) return;
    if (act === "xadd") {
      xput([xcands().find((v) => v[0].name === e.target.dataset.name)]);
      $("xq").focus();
      return;
    }
    if (act === "xundo") S.xback();
    S.xres = S.xback = null;
    xpaint();
    $("xq").focus();
  });
  $("xgo").addEventListener("click", () => {
    const f = xready(),
      keep = xrows,
      was = f.flatMap((x) => {
        const c = xcost(x);
        return x.v.map((i) => [
          i,
          { price: i.price, cost: i.cost, tagWait: i.tagWait, once: i.once },
          x.price,
          c,
        ]);
      });
    S.xres = was.map(([i, o, p]) => [i.name, `${o.price}円`, `${p}円`]);
    was.forEach(([i, , p, c]) =>
      saveItem(i, { price: p, cost: c, tagWait: have(i) > 0, once: null }),
    ); // 在庫がなければ、替える値札もない
    xold = null;
    xrows = xrows.filter((x) => !f.includes(x));
    S.xback = () => {
      was.forEach(([i, o]) => saveItem(i, o));
      xrows = keep;
    };
    S.back = null;
    xpaint();
    $("xdone").querySelector("h2").focus();
  });
}
