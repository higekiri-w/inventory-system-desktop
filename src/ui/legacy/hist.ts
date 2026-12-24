// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import { deliveries } from "../data/box";
import { all, prod, unmove } from "../data/goods";
import { days } from "../data/sales";
import { dkey, have, NAV, plain, R2 } from "../shared";
import { S } from "../state";
import { $, BNAME, btn, lword, msOf, sign, slim2 } from "./base";
import { openBox, paint, pair } from "./box";
import { choose, showGone } from "./goods";
import { bchoose, openDay } from "./sales";
import { goTo } from "./shell";

// ここから「在庫の履歴」の画面。今の在庫から1つずつさかのぼって、その時の在庫を出す。
export const KINDS = [
  "売れた",
  "仕入れた",
  "廃棄・破損",
  "ばらした",
  "数を直した",
  "棚卸しで数えた",
];
export const oldMoves = deliveries
  .filter((d) => d.day !== "12月22日")
  .flatMap((d) =>
    d.lines.map((l) => ({ i: l.i, day: d.day, at: "", kind: "仕入れた", n: l.put, d })),
  );
S.wpick = null;
export function events() {
  const out = [];
  all().forEach((i) =>
    i.moves.forEach((m) => {
      const [day, ...t] = m.w.split(" ");
      if (/^(今日|12月(19|2[0-2])日)$/.test(day))
        out.push({
          i,
          day: day === "今日" ? "12月22日" : day,
          at: "",
          kind: t.join(" "),
          n: m.n,
          m,
        });
    }),
  );
  days
    .filter((x) => x.y === 2026 && x.m * 100 + x.d >= 1123)
    .forEach((x) =>
      x.bills
        .filter((b) => !b.ask)
        .slice()
        .reverse()
        .forEach((b) =>
          b.lines.forEach((l) => {
            const i = prod(l.name);
            if (i)
              out.push({
                i,
                day: `${x.m}月${x.d}日`,
                at: b.when,
                kind: b.kind ? `${BNAME[b.kind]}で${lword(b, l)}` : "売れた",
                n: -l.n,
                b,
              });
          }),
        ),
    );
  out.push(...oldMoves.filter((o) => deliveries.includes(o.d)));
  const now = new Map(all().map((i) => [i, have(i)]));
  return out
    .map((e, k) => ({ ...e, k }))
    .sort(
      (a, b) =>
        dkey(b.day) - dkey(a.day) ||
        (b.at === "") - (a.at === "") ||
        (b.at > a.at ? 1 : b.at < a.at ? -1 : a.k - b.k),
    )
    .map((e) => {
      const after = now.get(e.i),
        before = R2(after - e.n);
      now.set(e.i, before);
      return { ...e, after, before };
    });
}
export const wsame = (a, b) => a && b && a.i === b.i && a.m === b.m && a.b === b.b && a.d === b.d;
export function wfound() {
  const words = plain($("wq").value).split(/\s+/).filter(Boolean),
    k = $("wkind").value,
    from = { 1: 1222, 7: 1216, 30: 1123 }[$("wspan").value];
  return events().filter(
    (e) =>
      dkey(e.day) >= from &&
      words.every((x) => plain(`${e.i.name} ${e.i.no}`).includes(x)) &&
      (!k ||
        (k === "back"
          ? /^(返品|交換)/.test(e.kind)
          : k === "etc"
            ? !KINDS.includes(e.kind) && !/^(返品|交換)/.test(e.kind)
            : e.kind === k)),
  );
}
export function wpaint() {
  const f = wfound(),
    v = f.slice(0, 200);
  if (!v.some((e) => wsame(e, S.wpick))) S.wpick = v[0] ?? null;
  else S.wpick = v.find((e) => wsame(e, S.wpick));
  $("wlist").innerHTML =
    v
      .map(
        (e, k) =>
          `<tr data-k="${k}" class="${v[k + 1]?.day !== e.day ? "end" : ""} ${e === S.wpick ? "cur" : ""}"><td>${v[k - 1]?.day !== e.day ? e.day : ""}</td><td class="opt">${e.at}</td><td><button class="pick" style="font-size:18px">${e.i.name}</button></td><td>${e.kind}</td><td class="num"><b>${sign(e.n)}</b></td><td class="num last">${e.after}</td></tr>`,
      )
      .join("") || `<tr><td colspan="6">見つかりません。</td></tr>`;
  $("wwill").textContent = `${f.length}件${f.length > 200 ? "（新しい200件を出しています）" : ""}`;
  const e = S.wpick,
    own = e?.m && ["廃棄・破損", "ばらした", "数を直した"].includes(e.kind);
  $("wpane").innerHTML = !e
    ? `<h2 tabindex="-1">記録がありません</h2>`
    : `<h2 tabindex="-1">${e.i.name}</h2><p class="quiet">${e.day}${e.at ? ` ${e.at}` : ""}　${e.kind}</p><p class="label">店の在庫</p><p class="big">${pair(e.before, e.after, "前", "後")}<small>${e.i.unit}</small></p>` +
      (e.b
        ? slim2([
            ["会計の番号", e.b.no],
            ["支払い", e.b.pay],
          ])
        : e.d
          ? slim2([["仕入れ先", e.d.house]])
          : e.m?.ms
            ? slim2(
                e.m.ms
                  .filter(([i]) => i !== e.i)
                  .map(([i, m]) => [i.name, `${sign(m.n)}${i.unit}`]),
              )
            : "") +
      `<div class="ask">${e.b ? btn("wbill", "この会計を見る", "sub2") : e.d ? btn("wbox", "この仕入れを見る", "sub2") : ""}${btn("witem", "この商品を見る", "sub2")}${own ? btn("wcancel", "この記録を取り消す", "undo") : ""}</div>`;
}

/** バックアップから戻した後。選んでいた記録を外す */
export const forget = () => {
  S.wpick = null;
};
/** この画面へ移ってきたとき */
export function arrive(t) {
  $("wq").value = t.dataset.name ?? "";
  $("wkind").value = "";
  $("wspan").value = "30";
  S.wpick = null;
  wpaint();
  $("wq").focus();
}

export function init() {
  $("wkind").innerHTML =
    `<option value="">すべて</option>` +
    KINDS.map((k) => `<option>${k}</option>`).join("") +
    `<option value="back">返品・交換</option><option value="etc">そのほか</option>`;
  $("wq").addEventListener("input", wpaint);
  for (const id of ["wkind", "wspan"]) $(id).addEventListener("change", wpaint);
  $("wlist").addEventListener("click", (e) => {
    const k = e.target.closest("tr")?.dataset.k;
    if (k === undefined) return;
    S.wpick = wfound()[+k];
    wpaint();
    $("wpane").querySelector("h2").focus();
  });
  $("wpane").addEventListener("click", (e) => {
    const act = e.target.dataset.act,
      x = S.wpick;
    if (!act) return;
    if (act === "wbox") {
      openBox(x.d);
      return;
    }
    if (act === "witem") {
      goTo(NAV("goods"), "in");
      if (x.i.gone) showGone();
      choose(x.i);
      return;
    }
    if (act === "wbill") {
      goTo(NAV("sales"), "in");
      openDay(x.b.day);
      bchoose(x.b);
      return;
    }
    if (act === "wcancel") {
      unmove(msOf(x.i, x.m));
      S.wpick = null;
      S.back = null;
      paint();
      wpaint();
      $("wwill").textContent = `${x.i.name}の${x.kind}を取り消しました。`;
      $("wpane").querySelector("h2").focus();
    }
  });
}
