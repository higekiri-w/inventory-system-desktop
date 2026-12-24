// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import type { Item } from "../data/types";
import { DEPTS } from "../data/config";
import { addItem, all, depts, newItem, saveDept, saveItem } from "../data/goods";
import { addBrand, brands, houseOf, houses, newNo } from "../data/regist";
import { renameSold } from "../data/sales";
import { amount, digits, have, NAV, plain } from "../shared";
import { S } from "../state";
import {
  $,
  ask,
  btn,
  deptName,
  err,
  inst,
  mates,
  mk,
  paceMemo,
  partsOf,
  rtitle,
  rval,
  slim2,
  UNITS,
  versusNew,
} from "./base";
import { taxOf } from "./config";
import { choose, gfoot, setFind, shown, wide } from "./goods";
import { summary } from "./home";
import { enter, goTo } from "./shell";

export let rpartl = [];
S.rparton = false;
S.redit = null;
S.keepForm = false;
export let rmaker = "";
S.rpick = false;
export let radd = "";
S.rnone = false;
S.rdone = null;
export let rsame = false;
export const brandList = (q) => brands.filter((b) => plain(b.name).includes(plain(q)));
export const rdigits = (id) => digits($(id).value);
export function rmatch() {
  const j = rdigits("rjan");
  const v = all().filter((i) => i !== S.redit);
  return (
    (j.length >= 8 && v.find((i) => i.no === j)) ||
    (rval("rname") && v.find((i) => i.name === rtitle())) ||
    null
  );
}
export function rlike() {
  const n = plain(rval("rname"));
  if (n.length < 2) return [];
  const seen = new Set();
  return all()
    .filter((i) => plain(i.group).includes(n) && !seen.has(i.group) && seen.add(i.group))
    .slice(0, 3);
}
export function rpane() {
  $("rmk").textContent = rmaker || "選ぶ";
  $("rmk").setAttribute("aria-label", `メーカー ${rmaker || "まだ選んでいません"}`);
  $("rmk").classList.toggle("on", S.rpick);
  const names = rpartl.map((i) => i.name).join("、");
  $("rparts").textContent = names || "なし";
  $("rparts").setAttribute("aria-label", `ばらすと増える商品 ${names || "なし"}`);
  $("rparts").classList.toggle("on", S.rparton);
  if (S.rparton) {
    $("rpane").innerHTML =
      `<h2 tabindex="-1">ばらすと増える商品</h2>${rpartl.map((i, k) => `<p class="got"><b>${i.name}</b><button type="button" class="tlink2" data-act="rpdel" data-k="${k}" aria-label="${i.name}を外す">外す</button></p>`).join("")}<input class="search" data-pf autocomplete="off" placeholder="読む、名前を打つ" aria-label="ばらすと増える商品を探す"><div id="rphits"></div><div class="ask">${btn("rpdone", "決める", "main")}</div>`;
    return;
  }
  if (S.rpick) {
    if (radd) {
      $("rpane").innerHTML =
        `<h2 tabindex="-1">${radd}</h2><p style="margin-top:8px">どの問屋から仕入れますか</p>${[...houses.map((h) => h.name), "メーカーから直接"].map((n) => `<button type="button" class="like" data-act="rhouse" data-name="${n}">${n}</button>`).join("")}<p class="bare">${btn("rnoadd", "やめる", "undo")}</p>`;
      return;
    }
    $("rpane").innerHTML =
      `<h2 tabindex="-1">メーカーを選ぶ</h2><input class="search" data-mq autocomplete="off" placeholder="名前で探す" aria-label="メーカーを探す"><div id="mhits"></div>`;
    mhits();
    return;
  }
  if (S.rdone) {
    const i = S.rdone;
    $("rpane").innerHTML = `<h2 tabindex="-1">登録しました</h2>${slim2([
      ["商品", i.name],
      ["売価", `${i.price}円`],
      ["店の在庫", `${have(i)}${i.unit}`],
      [inst(i.no) ? "店内コード" : "JAN", `<span class="jan">${i.no}</span>`],
    ])}<div class="ask">${btn("rnext", "色違いを続けて登録", "main")}${btn("ragain", "別の商品を登録", "sub2")}${btn("rview", "この商品を見る", "undo")}</div>`;
    return;
  }
  const hit = rsame ? null : rmatch(),
    like = hit || S.redit ? [] : rlike().filter((i) => !$("rprice").value || !$("rcost").value);
  $("rpane").innerHTML =
    `<h2 tabindex="-1">${rtitle() || "新しい商品"}</h2><p class="label">売価</p><p class="big" style="font-size:calc(60px * var(--k))">${rdigits("rprice") ? `${(+rdigits("rprice")).toLocaleString("ja-JP")}<small>円</small>` : "—"}</p>` +
    (S.rnone && !(S.redit && inst(S.redit.no))
      ? `<p class="quiet">店内コードは、${S.redit ? "直す" : "登録する"}と付きます。</p>`
      : "") +
    (S.redit
      ? slim2([
          ["店の在庫", `${have(S.redit)}${S.redit.unit}`],
          ...(+rdigits("rprice") !== S.redit.price ? [["前の売価", `${S.redit.price}円`]] : []),
        ])
      : "") +
    ($("rdept").value ? `<p class="quiet">消費税 ${taxOf($("rdept").value)}%</p>` : "") +
    (rmaker ? `<p class="quiet">問屋 ${houseOf(rmaker) || "なし（直接）"}</p>` : "") +
    (hit
      ? ask(
          "もう店にあります",
          versusNew(hit),
          `<div class="two">${btn("rview", "その商品を見る")}${btn("rsame", "別の商品")}</div>`,
        ).replace("<strong>もう店にあります</strong>", `<strong>${mk("もう店にあります")}</strong>`)
      : "") +
    (like.length
      ? `<div class="ask"><strong style="font-size:20px">似た商品から写す</strong>${like.map((i) => `<button type="button" class="like" data-act="rcopy" data-name="${i.name}">${i.group}<small>売価 ${i.price}円、原価 ${i.cost}円、${i.supplier}</small></button>`).join("")}</div>`
      : "");
}
export const rpfound = (q) => {
  const w = plain(q).split(/\s+/).filter(Boolean);
  return w.length
    ? all().filter(
        (i) =>
          !i.gone &&
          i !== S.redit &&
          !rpartl.includes(i) &&
          w.every((x) => plain(`${i.name} ${i.no}`).includes(x)),
      )
    : [];
};
export function rphits() {
  const q = $("rpane").querySelector("[data-pf]").value.trim(),
    f = rpfound(q);
  $("rphits").innerHTML =
    f
      .slice(0, 6)
      .map(
        (i) =>
          `<button type="button" class="like" data-act="rpadd" data-name="${i.name}">${i.name}<small>${i.supplier}、店の在庫 ${have(i)}${i.unit}</small></button>`,
      )
      .join("") +
    (f.length > 6
      ? `<p class="quiet">ほか${f.length - 6}商品</p>`
      : !f.length && q
        ? `<p style="margin-top:10px">見つかりません。店にない商品は、先に登録します。</p>`
        : "");
}
export const rpadd = (i) => {
  rpartl.push(i);
  rpaint();
  $("rpane").querySelector("[data-pf]").focus();
};
export function mhits() {
  const q = $("rpane").querySelector("[data-mq]").value.normalize("NFKC").trim(),
    f = brandList(q).slice(0, 6),
    n = (b) => all().filter((i) => i.supplier === b.name).length;
  $("mhits").innerHTML =
    f
      .map(
        (b) =>
          `<button type="button" class="like" data-act="rbrand" data-name="${b.name}">${b.name}<small>${b.house ? `問屋 ${b.house}` : "直接"}、商品 ${n(b)}</small></button>`,
      )
      .join("") +
    (q && !brands.some((b) => b.name === q)
      ? `<div class="ask">${btn("rnew", `「${q}」を新しく足す`, "sub2")}</div>`
      : "");
}
// メーカーを選んだら、そのメーカーで多い部門を入れておく。
export function setBrand(n) {
  rmaker = n;
  S.rpick = false;
  radd = "";
  if (!$("rdept").value) {
    const c = {};
    all()
      .filter((i) => i.supplier === n)
      .forEach((i) => {
        const d = depts[i.group.split(" ")[0]];
        if (d) c[d] = (c[d] ?? 0) + 1;
      });
    const top = Object.entries(c).sort((a, b) => b[1] - a[1])[0];
    if (top) {
      $("rdept").value = top[0];
      err($("rdept"), "");
    }
  }
  rpaint();
  $("rmk").focus();
}
export const svg = (p) => `<svg viewBox="0 0 24 24" aria-hidden="true">${p}</svg>`;
export const ICO = {
  price: svg('<path d="M3 12V4h8l10 10-8 8z"/><circle cx="7.5" cy="8.5" r="1.3"/>'),
  count: svg('<path d="M4 20h4L19 9l-4-4L4 16zM13 7l4 4"/>'),
  loss: svg('<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/>'),
  go: svg('<path d="M9 5l7 7-7 7"/>'),
};
export const more1 = (act, t) => `<button type="button" data-act="${act}">${t}${ICO.go}</button>`;
// 足りないところを、欄の順に返す。
export function rcheck() {
  const j = rdigits("rjan"),
    out = [];
  if (!S.rnone && !j) out.push(["rjan", "JANを読むか「JANがない」"]);
  else if (!S.rnone && j.length !== 8 && j.length !== 13) out.push(["rjan", "8桁か13桁です"]);
  if (!rval("rname")) out.push(["rname", "商品名を打つ"]);
  if (!$("rdept").value) out.push(["rdept", "部門を選ぶ"]);
  if (!(+rdigits("rcost") > 0)) out.push(["rcost", "原価を打つ"]);
  if (!(+rdigits("rprice") > 0)) out.push(["rprice", "売価を打つ"]);
  const q = amount(rval("rqty"), $("runit").value);
  if (!S.redit && (q === null || q >= 1e4))
    out.push(["rqty", q === null ? "数を打つ" : "数が大きすぎる"]);
  if (rdigits("rlow").length > 4) out.push(["rlow", "数が大きすぎる"]);
  return out;
}
export const rfoot = () => {
  const n = S.rdone ? 0 : rcheck().length;
  $("rwill").textContent = S.rdone
    ? `${S.rdone.name}を登録しました。`
    : n
      ? `あと${n}か所です。`
      : rsame || !rmatch()
        ? "そろいました。"
        : "";
  $("rgo").hidden = !!S.rdone;
};
export const rpaint = (): void => {
  $("rqtycell").hidden = !!S.redit;
  $("runit").disabled = !!S.redit;
  $("rqty").dataset.u = $("runit").value;
  $("rgo").textContent = S.redit ? "この内容に直す" : "登録する";
  $("rnojan").setAttribute("aria-pressed", S.rnone);
  $("rjan").disabled = S.rnone;
  rpane();
  rfoot();
  summary();
};
// 色違い: JAN・色・数だけを空にし、ほかは残す。
export const rclear = (series: boolean): void => {
  for (const id of [
    "rjan",
    "rcolor",
    "rcode",
    "rnote",
    ...(series ? [] : ["rname", "rsize", "rcost", "rprice", "rlow"]),
  ]) {
    $(id).value = "";
    err($(id), "");
  }
  $("rqty").value = "0";
  if (!series) {
    $("rdept").value = "";
    rmaker = "";
  }
  S.rnone = S.rnone && series;
  rsame = false;
  S.rpick = S.rparton = false;
  rpartl = [];
  radd = "";
};
export function openEdit(i: Item): void {
  rclear(false);
  S.redit = i;
  S.rdone = null;
  S.rnone = inst(i.no);
  S.keepForm = false;
  for (const [id, v] of [
    ["rjan", S.rnone ? "" : i.no],
    ["rname", i.group],
    ["rsize", i.size],
    ["rcolor", i.color],
    ["rcode", i.code],
    ["rcost", i.cost],
    ["rprice", i.price],
    ["rlow", typeof i.limit === "number" ? i.limit : ""],
    ["rnote", i.note],
  ])
    $(id).value = v ?? "";
  rpartl = [...partsOf(i)];
  rmaker = i.supplier;
  $("rdept").value = deptName(i);
  $("runit").value = i.unit;
  enter({ go: "regist" }, "in", NAV("goods"));
  rpaint();
  $("rname").focus();
}
// 名前を直しても、前の売上と履歴はその商品のまま続く。売価を替えたら、在庫がある分だけ値札がまだになる
export function saveEdit() {
  const i = S.redit,
    was = i.name,
    j = rdigits("rjan"),
    size = rval("rsize"),
    color = rval("rcolor"),
    price = +rdigits("rprice"),
    name = rtitle();
  if (price !== i.price && have(i) > 0) saveItem(i, { tagWait: true });
  if (+rdigits("rcost") !== i.cost) saveItem(i, { once: null });
  saveItem(i, {
    group: rval("rname"),
    size,
    color,
    kind: [size, color].filter(Boolean).join(" "),
    name,
    price,
    cost: +rdigits("rcost"),
    supplier: rmaker,
    code: rval("rcode"),
    note: rval("rnote"),
    parts: rpartl,
    no: S.rnone ? (inst(i.no) ? i.no : newNo()) : j,
  });
  if (rdigits("rlow")) saveItem(i, { limit: +rdigits("rlow") });
  else if (typeof i.limit === "number") saveItem(i, { limit: undefined });
  saveDept(i.group, $("rdept").value);
  renameSold(was, name);
  paceMemo.clear();
  S.redit = null;
  S.back = null;
  rclear(false);
  enter({ go: "goods" }, "in");
  if (!shown().includes(i)) wide();
  choose(i);
  S.said = `${name}を直しました。`;
  gfoot();
  summary();
  $("gpane").querySelector("h2").focus();
}

/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement): void {
  if (S.redit) {
    S.redit = null;
    rclear(false);
    S.rnone = false;
  }
  if (S.keepForm) {
    rclear(false);
    S.keepForm = false;
  }
  S.rdone = null;
  S.rpick = S.rparton = false;
  rpaint();
  (rval("rjan") || S.rnone ? $("rname") : $("rjan")).focus();
}

/** 部門の選択肢を入れ直す。設定で部門を変えたときにも呼ぶ */
export const deptOptions = (): void => {
  const v = $("rdept").value;
  $("rdept").innerHTML =
    `<option value="">選ぶ</option>` + DEPTS.map((d) => `<option>${d}</option>`).join("");
  $("rdept").value = DEPTS.includes(v) ? v : "";
};

/** ほかの画面から、分かっている値を入れて開く */
export const prefill = (v: Record<string, string | number>): void => {
  for (const [id, x] of Object.entries(v)) $(id).value = x;
};

export function init() {
  deptOptions();
  $("runit").innerHTML = UNITS.map((u) => `<option>${u}</option>`).join("");
  $("rnojan").addEventListener("click", () => {
    S.rnone = !S.rnone;
    rsame = false;
    if (S.rnone) $("rjan").value = "";
    err($("rjan"), "");
    rpaint();
    (S.rnone ? $("rname") : $("rjan")).focus();
  });
  $("form").addEventListener("input", (e) => {
    S.keepForm = false;
    err(e.target, "");
    if (["rjan", "rname", "rsize", "rcolor"].includes(e.target.id)) rsame = false;
    S.rdone = null;
    rpaint();
  });
  $("form").addEventListener("change", (e) => {
    if (e.target.tagName === "SELECT") {
      err(e.target, "");
      rpaint();
    }
  });
  $("form").addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing || e.target.tagName === "BUTTON") return;
    e.preventDefault();
    const f = ["rjan", "rname", "rsize", "rcolor", "rcost", "rprice", "rqty", "rlow", "rnote"],
      k = f.indexOf(e.target.id);
    (k >= 0 && k < f.length - 1 ? $(f[k + 1]) : $("rgo")).focus();
  });
  $("rparts").addEventListener("click", () => {
    S.rparton = !S.rparton;
    S.rpick = false;
    S.rdone = null;
    rpaint();
    (S.rparton ? $("rpane").querySelector("[data-pf]") : $("rparts")).focus();
  });
  $("rmk").addEventListener("click", () => {
    S.rparton = false;
    S.rpick = !S.rpick;
    radd = "";
    S.rdone = null;
    rpaint();
    (S.rpick ? $("rpane").querySelector("[data-mq]") : $("rmk")).focus();
  });
  $("rpane").addEventListener("input", (e) => {
    if ("mq" in e.target.dataset) mhits();
    if ("pf" in e.target.dataset) rphits();
  });
  $("rpane").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing && "pf" in e.target.dataset) {
      e.preventDefault();
      const f = rpfound(e.target.value),
        hit = f.find((i) => i.no === digits(e.target.value)) ?? (f.length === 1 ? f[0] : null);
      if (hit) rpadd(hit);
    }
  });
  $("rpane").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing && "mq" in e.target.dataset) {
      e.preventDefault();
      const f = $("mhits").querySelectorAll("[data-act=rbrand]");
      if (f.length === 1) f[0].click();
    }
  });
  $("rpane").addEventListener("click", (e) => {
    const act = e.target.dataset.act;
    if (!act) return;
    if (act === "rpadd") {
      rpadd(all().find((i) => i.name === e.target.dataset.name));
      return;
    }
    if (act === "rpdel") {
      rpartl.splice(+e.target.dataset.k, 1);
      rpaint();
      $("rpane").querySelector("[data-pf]").focus();
      return;
    }
    if (act === "rpdone") {
      S.rparton = false;
      rpaint();
      $("rparts").focus();
      return;
    }
    if (act === "rbrand") {
      setBrand(e.target.dataset.name);
      return;
    }
    if (act === "rnew") {
      radd = $("rpane").querySelector("[data-mq]").value.normalize("NFKC").trim();
      rpaint();
      $("rpane").querySelector("h2").focus();
      return;
    }
    if (act === "rnoadd") {
      radd = "";
      rpaint();
      return;
    }
    if (act === "rhouse") {
      addBrand(
        radd,
        houses.some((h) => h.name === e.target.dataset.name) ? e.target.dataset.name : "",
      );
      setBrand(radd);
      return;
    }

    if (act === "rnext") {
      S.rdone = null;
      rclear(true);
      rpaint();
      (S.rnone ? $("rcolor") : $("rjan")).focus();
      return;
    }
    if (act === "rcopy") {
      const i = all().find((x) => x.name === e.target.dataset.name);
      $("rname").value = i.group;
      $("rcost").value = i.cost;
      $("rprice").value = i.price;
      $("rlow").value = typeof i.limit === "number" ? i.limit : "";
      $("rsize").value = i.color ? i.size : "";
      rmaker = i.supplier;
      $("runit").value = i.unit;
      $("rdept").value = depts[i.group.split(" ")[0]] ?? "";
      for (const id of ["rname", "rdept", "rcost", "rprice"]) err($(id), "");
      rpaint();
      (i.color ? $("rcolor") : $("rsize")).focus();
      return;
    }
    if (act === "rsame") {
      rsame = true;
      rpaint();
      $("rname").focus();
      return;
    }
    if (act === "ragain") {
      S.rdone = null;
      rclear(false);
      rpaint();
      $("rjan").focus();
      return;
    }
    if (act === "rview") {
      const i = S.rdone ?? rmatch();
      if (S.rdone) {
        rclear(false);
        S.keepForm = false;
      }
      S.rdone = null;
      setFind("");
      goTo(NAV("goods"), "in");
      choose(i);
    }
  });
  $("rgo").addEventListener("click", () => {
    if (S.rdone) return;
    const bad = rcheck();
    for (const id of ["rjan", "rname", "rdept", "rcost", "rprice", "rqty", "rlow"]) err($(id), "");
    if (bad.length) {
      bad
        .slice()
        .reverse()
        .forEach(([id, t]) => err($(id), t));
      return;
    }
    if (!rsame && rmatch()) {
      rpaint();
      $("rpane").querySelector("[data-act=rview]").focus();
      return;
    }
    if (S.redit) {
      saveEdit();
      return;
    }
    const name = rval("rname"),
      size = rval("rsize"),
      color = rval("rcolor"),
      kind = [size, color].filter(Boolean).join(" "),
      j = rdigits("rjan"),
      taken = j && all().some((x) => x.no === j);
    const i = newItem({
      group: name,
      kind,
      size,
      color,
      name: rtitle(),
      unit: $("runit").value,
      base: amount(rval("rqty"), $("runit").value),
      price: +rdigits("rprice"),
      cost: +rdigits("rcost"),
      supplier: rmaker,
      code: rval("rcode"),
      no: !j || taken ? newNo() : j,
      note: rval("rnote"),
      parts: rpartl,
      limit: undefined,
    });
    if (depts[name.split(" ")[0]] === undefined) saveDept(name, $("rdept").value);
    saveItem(i, { limit: rdigits("rlow") ? +rdigits("rlow") : mates(i)[0]?.limit }); // 色違いは、仲間の知らせ方を引き継ぐ
    addItem(i);
    S.rdone = i;
    S.rparton = false;
    S.keepForm = true;
    rpaint();
    $("rpane").querySelector("h2").focus();
  });
}
