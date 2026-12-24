// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import type { FileRow } from "../data/types";
import { file, saveRow } from "../data/bulk";
import { addItem, all, items, newItem, part, removeItem, saveItem } from "../data/goods";
import { newNo } from "../data/regist";
import { digits, have } from "../shared";
import { S } from "../state";
import { $, btn, err, inst, mk, table, told } from "./base";
import { summary } from "./home";

// ここから「CSVから取り込む」の画面。JAN が同じなら同じ商品。JAN がなく名前が近い商品だけ、店の商品と並べて聞く。
export const side = (f) => (f.type === "new" ? "新しい商品" : "店にある商品");
S.started = false;
export let ipick = file[0];
S.iresult = null;
export let iundo = null;
export const isNew = (f) => f.type === "new" || (f.type === "ask" && f.choice === "add");
export const shop = (f) =>
  f.same ??
  (f.type === "ask" && f.choice !== "add"
    ? f.near[f.choice === "same" ? f.nearPick : f.blankKind ? -1 : 0]
    : undefined);
export const ikind = (f) => f.kind || (f.choice === "same" ? shop(f).kind : "");
export const fname = (f) => `${f.group} ${ikind(f)}`.trim();
// 一覧には、ファイルの何が足りないか・違うかを短く出す。
export function ineed(f) {
  if (f.done) return "";
  if (f.type === "ask" && f.blankKind && !ikind(f)) return "大きさがない";
  if (f.type === "ask" && !f.choice) return "店の商品と同じ？";
  if (f.type === "price" && !f.choice) return "売価が違う";
  if (isNew(f) && !(f.price > 0)) return "売価がない";
  return "";
}
export const ineeds = (): FileRow[] => file.filter(ineed);
export const iready = (): FileRow[] =>
  file.filter(
    (f) => !f.done && !ineed(f) && (isNew(f) || (f.type === "price" && f.choice === "change")),
  );
export const inowText = (): string =>
  ineeds().length
    ? `決めることが${ineeds().length}つあります。`
    : iready().length
      ? "全部決まりました。まだ取り込んでいません。"
      : "このファイルは終わりました。";
export function iword(f) {
  const n = ineed(f);
  return n
    ? mk(n)
    : f.done
      ? isNew(f)
        ? "登録した"
        : "変えた"
      : isNew(f)
        ? "新しく登録"
        : f.choice === "change"
          ? "売価を変える"
          : f.choice
            ? "変えない"
            : "";
}
export function ilist() {
  $("ilist").innerHTML = file
    .map((f, k) => {
      const head = !file[k - 1] || side(file[k - 1]) !== side(f),
        size = file.filter((x) => side(x) === side(f)).length;
      return `<tr data-k="${k}" class="${!file[k + 1] || side(file[k + 1]) !== side(f) ? "end" : ""} ${f === ipick && !S.iresult ? "cur" : ""}">
    ${head ? `<th scope="rowgroup" rowspan="${size}">${side(f)}</th>` : ""}
    <td class="kind"><button class="pick">${f.group}</button></td><td class="kind">${ikind(f) || "—"}</td><td class="num">${f.price ? `${f.price}円` : "—"}</td>
    <td class="word ${ineed(f) ? "" : "quiet"}">${iword(f)}</td></tr>`;
    })
    .join("");
}
// ファイルにある項目は、全部ここに出す。店の商品と違う行だけ太くする。
export function versus(f, i) {
  const y = (v) => (v ? `${v}円` : "なし");
  const rows = [
    ["色など", f.kind || "なし", i?.kind],
    ["JAN", inst(f.no) || !f.no ? "なし" : f.no, i && (inst(i.no) ? "なし" : i.no)],
    ...(inst(f.no) || inst(i?.no) || (isNew(f) && !f.no)
      ? [
          [
            "店内コード",
            f.no ?? (isNew(f) ? (f.given ?? "自動で付く") : "なし"),
            i && (inst(i.no) ? i.no : "なし"),
          ],
        ]
      : []),
    ["メーカー", f.supplier ?? "なし", i?.supplier],
    ["品番", f.code ?? "なし", i?.code],
    ["売価", y(f.price), i && y(i.price)],
    ["原価", y(f.cost), i && y(i.cost)],
    ...(i ? [["在庫", "—", `${have(i)}${i.unit}`, true]] : []),
  ];
  return (
    `<table class="vs"><colgroup><col><col>${i ? "<col>" : ""}</colgroup><thead><tr><th></th><th>ファイル</th>${i ? "<th>店の商品</th>" : ""}</tr></thead><tbody>` +
    rows
      .map(([t, a, b, plain]) => {
        const c = (v) => `<td${/^\d{13}$/.test(v) ? ' class="jan"' : ""}>${v}</td>`;
        return `<tr class="${i && a !== b && !plain ? "diff" : ""}"><th scope="row">${t}</th>${c(a)}${i ? c(b) : ""}</tr>`;
      })
      .join("") +
    "</tbody></table>"
  );
}
export function ipane() {
  if (S.iresult) {
    $("ipane").innerHTML =
      `<h2 tabindex="-1">取り込みました</h2>${table(["売価", "前", "新しい"], S.iresult)}${iundo ? `<p class="bare">${btn("iundo", "取り込みを取り消す", "undo")}</p>` : ""}`;
    return;
  }
  const f = ipick,
    need = ineed(f),
    rest = file.filter((x) => x !== f && ineed(x) === "売価が違う").length;
  // 選んだものは黒く残す。別のほうを押せば、そのまま選び直せる。
  const opt = (act, label, on, near = "") =>
    `<button type="button" data-act="${act}" data-near="${near}" aria-pressed="${on}">${label}</button>`;
  const q = (title, open, ...rest) =>
    `<div class="ask"><strong>${mk(title, open)}</strong>${rest.join("")}</div>`;
  const next = !need && ineeds().length ? btn("inext", "次の商品へ", "main") : "";
  const price =
    isNew(f) && (need === "売価がない" || f.typed)
      ? q(
          "売価を決める",
          !!need,
          `<label><input data-fprice inputmode="numeric" value="${f.price ?? ""}" aria-label="${fname(f)}の売価"> 円</label>`,
        )
      : "";
  let body = "";
  if (f.done) body = told(isNew(f) ? "登録しました。" : "売価を変えました。");
  else if (f.type === "have") body = told("店の商品と同じです。");
  else if (f.type === "price")
    body = q(
      "売価が違う",
      !!need,
      `<div class="two">${opt("change", `${f.price}円に変える`, f.choice === "change")}${opt("keep", `${f.same.price}円のまま`, f.choice === "keep")}</div>`,
      need && rest ? btn("allprice", `売価が違う${rest + 1}品とも変える`) : "",
      next,
    );
  else if (f.type === "ask" && f.blankKind)
    body = q(
      "どの大きさですか",
      !!need,
      `<div class="two">${f.near.map((n, k) => opt("same", n.kind, f.choice === "same" && f.nearPick === k, k)).join("")}${opt("add", "ほかの大きさ", f.choice === "add")}</div>`,
      f.choice === "add"
        ? `<div class="two" style="margin-top:10px"><input class="text" data-kind value="${f.kind}" aria-label="大きさ">${btn("kindok", "決める")}</div>`
        : "",
      next,
    );
  else if (f.type === "ask")
    body = q(
      "店の商品と同じですか",
      !!need,
      `<div class="two">${opt("same", "同じ商品", f.choice === "same", 0)}${opt("add", "別の商品", f.choice === "add")}</div>`,
      next,
    );
  else body = price + (next ? `<div class="ask">${next}</div>` : "");
  $("ipane").innerHTML = `<h2 tabindex="-1">${fname(f)}</h2>${versus(f, shop(f))}${body}`;
}
export function ifoot() {
  const r = iready(),
    add = r.filter(isNew).length,
    ch = r.length - add;
  $("inow").innerHTML = inowText().replace(/\d+/, "<em>$&</em>");
  $("igo").hidden = !r.length;
  $("ibye").hidden = r.length > 0 || ineeds().length > 0;
  $("iwill").innerHTML = !r.length
    ? ineeds().length
      ? "残りはホームに出しておきます。"
      : ""
    : add
      ? `<b>＋${add}品</b>${ch ? `売価も${ch}品変えます` : ""}`
      : `<b>${ch}品</b>の売価を変えます`;
}
export const ipaint = (): void => {
  ilist();
  ipane();
  ifoot();
  summary();
};
export const ichoose = (f) => {
  ipick = f;
  S.iresult = null;
  ipaint();
  $("ipane").querySelector("h2").focus();
};
export function inext() {
  const at = file.indexOf(ipick),
    f = [...file.slice(at), ...file.slice(0, at)].find(ineed);
  if (f) ichoose(f);
  else {
    ipaint();
    ($("igo").hidden ? $("ibye") : $("igo")).focus();
  }
}

/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement): void {
  S.started = true;
  S.iresult = null;
  ipaint();
  inext();
}

export function init() {
  $("ilist").addEventListener("click", (e) => {
    const k = e.target.closest("tr")?.dataset.k;
    if (k && !e.target.closest("th")) ichoose(file[+k]);
  });
  $("ipane").addEventListener("input", (e) => {
    err(e.target, "");
    if (!("fprice" in e.target.dataset)) return;
    const v = digits(e.target.value);
    saveRow(ipick, { price: v ? +v : null, typed: true });
    ilist();
    ifoot();
    summary();
  });
  $("ipane").addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing || e.target.tagName !== "INPUT") return;
    e.preventDefault();
    if ("kind" in e.target.dataset) $("ipane").querySelector("[data-act=kindok]").click();
    else if (ipick.price > 0) inext();
    else err(e.target, "売価を打つ");
  });
  $("ipane").addEventListener("click", (e) => {
    const act = e.target.dataset.act,
      f = ipick;
    if (!act) return;
    if (act === "inext") {
      inext();
      return;
    }
    if (act === "allprice")
      file
        .filter((x) => ineed(x) === "売価が違う")
        .forEach((x) => saveRow(x, { choice: "change" }));
    else if (act === "kindok") {
      const v = $("ipane").querySelector("[data-kind]").value.normalize("NFKC").trim();
      if (!v || all().some((i) => i.group === f.group && i.kind === v)) {
        err($("ipane").querySelector("[data-kind]"), v ? "もう店にあります" : "大きさを打つ");
        return;
      }
      saveRow(f, { kind: v });
    } else if (act === "iundo") {
      iundo();
      iundo = null;
      S.iresult = null;
    } else {
      saveRow(f, { choice: act });
      if (act === "same") saveRow(f, { nearPick: +e.target.dataset.near });
      if (f.blankKind) saveRow(f, { kind: "" });
    }
    ipaint();
    (
      $("ipane").querySelector("[data-act=inext]") ??
      $("ipane").querySelector("[data-kind]") ??
      $("ipane").querySelector("h2")
    ).focus();
  });
  $("igo").addEventListener("click", () => {
    const r = iready(),
      added = [],
      was = [];
    S.iresult = r.map((f) => {
      saveRow(f, { done: true });
      if (!isNew(f)) {
        const i = f.same;
        was.push([i, { price: i.price, cost: i.cost, tagWait: i.tagWait }]);
        const old = i.price;
        saveItem(i, { price: f.price, cost: f.cost, tagWait: true });
        return [i.name, `${old}円`, `${f.price}円`];
      }
      if (!f.no) saveRow(f, { given: newNo(file.indexOf(f)) });
      const i = newItem({
        group: f.group,
        kind: f.kind,
        ...part(f.kind),
        name: fname(f),
        unit: f.unit,
        price: f.price,
        cost: f.cost,
        base: 0,
        no: f.no ?? f.given,
        supplier: f.supplier ?? "",
        code: f.code ?? "",
      });
      addItem(i);
      added.push(i);
      return [i.name, "新しい商品"];
    });
    iundo = () => {
      added.forEach(removeItem);
      was.forEach(([i, o]) => saveItem(i, o));
      r.forEach((f) => saveRow(f, { done: false, given: undefined }));
      if (added.includes(S.pick)) S.pick = items[0];
      if (added.includes(S.tpick)) S.tpick = items[0];
    };
    S.back = null;
    ipaint();
    $("ipane").querySelector("h2").focus();
  });
}
