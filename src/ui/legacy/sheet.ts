// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import { deliveries } from "../data/box";
import { all } from "../data/goods";
import { dkey, NAV, R2 } from "../shared";
import { S } from "../state";
import { $, clock, esc, yen } from "./base";
import { summary } from "./home";
import { enter, REPAINT } from "./shell";
import { tdata } from "./take";

// ここから「紙」の画面。棚卸しの一覧と、月ごとの仕入れ・廃棄を、日報と同じ見せ方で刷る。
export let pkind = "take";
export let pmon = 12;
export let pat = "";
export let psent = "";
export const ptable = (heads, rows, foot) =>
  `<table><thead><tr>${heads.map(([t, n]) => `<th class="${n ? "num" : ""}">${t}</th>`).join("")}</tr></thead><tbody>${rows}</tbody>${foot === undefined ? "" : `<tfoot><tr><td colspan="${heads.length - 1}">合計</td><td class="num">${yen(foot)}</td></tr></tfoot>`}</table>`;
export const tds = (v) =>
  `<tr>${v.map(([t, k = ""]) => `<td class="${k}">${t}</td>`).join("")}</tr>`;
export const ptop = (t, sum, note) =>
  `<div class="top"><h1>${t}</h1><p>12月22日 ${pat}現在</p></div><p class="sum">${yen(sum)}<small>${note}</small></p>`;
export const amt = (n, cost) => R2(n * cost);
export const total = (v) => Math.round(v.reduce((n, x) => n + amt(x.n, x.cost), 0));
export function monthMoves() {
  const inn = deliveries
    .filter((d) => Math.floor(dkey(d.day) / 100) === pmon)
    .flatMap((d) =>
      d.lines
        .filter((l) => l.put)
        .map((l) => ({
          day: d.day,
          from: d.house,
          name: l.i.name,
          unit: l.i.unit,
          n: l.put,
          cost: l.i.cost,
        })),
    );
  const out = all()
    .flatMap((i) =>
      i.moves
        .filter((m) => m.w.endsWith(" 廃棄・破損"))
        .map((m) => ({
          day: m.w.split(" ")[0].replace("今日", "12月22日"),
          name: i.name,
          unit: i.unit,
          n: -m.n,
          cost: i.cost,
        })),
    )
    .filter((x) => Math.floor(dkey(x.day) / 100) === pmon);
  return [inn, out].map((v) => v.sort((a, b) => dkey(a.day) - dkey(b.day)));
}
export function sheetDraw(): void {
  $("phead").hidden = pkind === "take";
  $("ptitle").textContent = `2026年${pmon}月`;
  $("pnext").disabled = pmon >= 12;
  $("pprev").disabled =
    pmon <= Math.min(...deliveries.map((d) => Math.floor(dkey(d.day) / 100)), 12);
  $("pprint").textContent = psent ? "もう一度刷る" : "刷る";
  if (pkind === "take") {
    const t = S.tfix ?? tdata(),
      makers = [...new Set(t.rows.map((x) => x.maker))].sort((a, b) => a.localeCompare(b, "ja"));
    $("ppaper").innerHTML =
      ptop("棚卸しの一覧　2026年", t.sum, `原価の合計（税抜）　${t.rows.length}商品`) +
      `<h2>在庫のある商品</h2>` +
      ptable(
        [["商品"], ["番号"], ["数量", 1], ["売価", 1], ["原価", 1], ["金額", 1]],
        makers
          .map(
            (k) =>
              `<tr class="grp"><td colspan="6">${esc(k || "メーカーなし")}</td></tr>` +
              t.rows
                .filter((x) => x.maker === k)
                .sort((a, b) => a.name.localeCompare(b.name, "ja", { numeric: true }))
                .map((x) =>
                  tds([
                    [x.name],
                    [x.no, "jan"],
                    [`${x.n}${x.unit}`, "num"],
                    [yen(x.price), "num"],
                    [yen(x.cost), "num"],
                    [yen(amt(x.n, x.cost)), "num"],
                  ]),
                )
                .join(""),
          )
          .join(""),
        t.sum,
      ) +
      (t.late.length
        ? `<h2>翌年に払うので、合計に入れていない仕入れ</h2>${ptable([["仕入れ先"], ["届いた日"], ["商品"], ["数量", 1]], t.late.map((x) => tds([[x.house], [x.day], [x.name], [`${x.n}${x.unit}`, "num"]])).join(""))}`
        : "");
    $("pwill").innerHTML = psent
      ? `${psent}に印刷へ送りました。`
      : `<b>${yen(t.sum)}</b>${t.rows.length}商品`;
    return;
  }
  const [inn, out] = monthMoves(),
    none = "<p>この月はありません。</p>";
  $("ppaper").innerHTML =
    ptop(`仕入れと廃棄　2026年${pmon}月`, total(inn), "仕入れた原価の合計（税抜）") +
    `<h2>仕入れ</h2>${inn.length ? ptable([["日"], ["仕入れ先"], ["商品"], ["数量", 1], ["原価", 1], ["金額", 1]], inn.map((x) => tds([[x.day], [x.from], [x.name], [`${x.n}${x.unit}`, "num"], [yen(x.cost), "num"], [yen(amt(x.n, x.cost)), "num"]])).join(""), total(inn)) : none}` +
    `<h2>廃棄・破損</h2>${out.length ? ptable([["日"], ["商品"], ["数量", 1], ["原価", 1], ["金額", 1]], out.map((x) => tds([[x.day], [x.name], [`${x.n}${x.unit}`, "num"], [yen(x.cost), "num"], [yen(amt(x.n, x.cost)), "num"]])).join(""), total(out)) : none}`;
  $("pwill").innerHTML = psent
    ? `${psent}に印刷へ送りました。`
    : `<b>${yen(total(inn))}</b>${pmon}月の仕入れ`;
}
export const openSheet = (k) => {
  pkind = k;
  pmon = 12;
  pat = clock();
  psent = "";
  enter({ go: "sheet" }, "in", NAV(k));
  sheetDraw();
  $("pdesk").scrollTop = 0;
  $("pdesk").focus();
};
export const pturn = (n) => {
  pmon += n;
  psent = "";
  sheetDraw();
  $("pdesk").scrollTop = 0;
};

export function init() {
  $("pprev").addEventListener("click", () => pturn(-1));
  $("pnext").addEventListener("click", () => pturn(1));
  $("wpaper").addEventListener("click", () => openSheet("hist"));
  $("pback").addEventListener("click", () => {
    enter({ go: pkind }, "in");
    REPAINT[pkind]();
    $(pkind === "take" ? "tpane" : "wpane")
      .querySelector("h2")
      .focus();
  });
  $("pprint").addEventListener("click", (e) => {
    if (e.detail > 1) return;
    try {
      window.print?.();
    } catch {
      /* 見本の置き場所によっては印刷の画面を開けない */
    }
    psent = clock();
    if (pkind === "take") S.tprinted = true;
    sheetDraw();
    summary();
  });
}
