// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import type { Bill, Day } from "../data/types";
import { DEPTS, reg } from "../data/config";
import { all, depts, prod } from "../data/goods";
import {
  bills,
  days,
  monthPrinted,
  saveMonthPrinted,
  savePrinted,
  settle,
  shelve,
  spoil,
  unspoil,
  today,
} from "../data/sales";
import { digits, have, NAV, plain } from "../shared";
import { S } from "../state";
import {
  $,
  BNAME,
  btn,
  clock,
  dname,
  err,
  esc,
  JANS,
  lword,
  mk,
  neg,
  sign,
  slim2,
  sneed,
  stepper,
  undo,
  withZero,
  yen,
  ymd,
} from "./base";
import { paint } from "./box";
import { rateAt, taxOf } from "./config";
import { choose, showGone } from "./goods";
import { summary } from "./home";
import { goTo, regTry } from "./shell";

export const sday = (x) => (x.y === 2026 ? `${x.m}月${x.d}日` : `${x.y}/${x.m}/${x.d}`);
export const monthOf = (y, m) => days.filter((x) => x.y === y && x.m === m);
export const monthSum = (y, m) => monthOf(y, m).reduce((n, x) => n + stotal(x), 0);
export const monthObj = () => ({
  month: true,
  bills: monthOf(cy, cm).flatMap((x) => x.bills),
  printed: monthPrinted[`${cy}-${cm}`] ?? null,
});
export let cy = 2026;
export let cm = 12;
export let syear = false;
export const dayNow = () => day0;
export let day0 = today;
export let smonth = false;
export let ssum = false;
export let sstep = 1;
export let draftAt = "";
export let bpick = bills[0];
export const bkind = (b) => BNAME[b.kind] ?? "会計";
export const byen = (b) => b.lines.reduce((n, l) => n + l.yen, 0);
export const stotal = (x: Pick<Day, "bills"> = day0): number =>
  x.bills.reduce((n, b) => n + byen(b), 0);
export const bname = (b) =>
  b.item?.name ??
  (b.lines[0].name ||
    (b.answer === "order"
      ? "取り寄せの商品"
      : b.answer === "other"
        ? "在庫にない商品"
        : "金額だけ"));
export const bnames = (b) =>
  b.lines.length > 1 ? `${bname(b)} ほか${b.lines.length - 1}品` : bname(b);
// 商品別: 同じ商品はまとめる。商品が不明の会計は、時刻をつけて1行で残す。
export function goodsSold(x = day0) {
  const m = new Map();
  x.bills.forEach((b) =>
    b.lines.forEach((l) => {
      const name = b.item?.name ?? l.name,
        i = all().find((g) => g.name === name),
        unsure = !name && !b.answer;
      const key =
        name ||
        (b.answer === "order"
          ? "取り寄せの商品"
          : b.answer === "other"
            ? "在庫にない商品"
            : `商品が不明の会計（${b.when}）`);
      const r = m.get(key) ?? {
        name: key,
        no: i?.no ?? JANS[name.split(" ")[0]] ?? "",
        unit:
          unsure || !name
            ? ""
            : (i?.unit ?? (name.startsWith("ウール") ? "玉" : name === "はぎれ" ? "枚" : "本")),
        n: 0,
        yen: 0,
        dept: dept(b, l),
      };
      r.n += l.n;
      r.yen += l.yen;
      m.set(key, r);
    }),
  );
  return [...m.values()]
    .filter((x) => x.n || x.yen)
    .sort((a, b) => a.dept.localeCompare(b.dept, "ja") || b.yen - a.yen);
}
export const dept = (b, l) =>
  b.answer === "order"
    ? "取り寄せ"
    : (depts[(b.item?.name ?? l.name).split(" ")[0]] ??
      (b.answer === "other" ? "そのほか" : "分からない"));
export const sums = (key, x = day0) => {
  const m = new Map();
  x.bills.forEach((b) =>
    b.lines.forEach((l) => {
      const k = key(b, l);
      m.set(k, (m.get(k) ?? 0) + l.yen);
    }),
  );
  return [...m].filter((x) => x[1]).sort((a, b) => b[1] - a[1]);
};
export const paperBody = (x = day0) =>
  JSON.stringify([sums((b) => b.pay, x), sums(dept, x), goodsSold(x)]);
export const stale = (x: Day = day0): boolean =>
  x.printed !== null && x.printed.body !== null && x.printed.body !== paperBody(x);
export const slim = (rows) =>
  `<dl class="slim">${rows.map(([a, b]) => `<div><dt>${a}</dt><dd>${yen(b)}</dd></div>`).join("")}</dl>`;
export let sall = false;
export const sfound = (wide = sall) => {
  const words = plain($("sq").value).split(/\s+/).filter(Boolean);
  return (wide ? days : !smonth ? [day0] : syear ? yearDays(cy) : monthOf(cy, cm))
    .flatMap((x) => x.bills)
    .filter((b) =>
      words.every((x) =>
        plain(
          `${sday(b.day)} ${b.when} ${b.no} ${b.pay} ${byen(b)} ${b.lines.map((l) => l.name).join(" ")} ${bname(b)} ${BNAME[b.kind] ?? ""}`,
        ).includes(x),
      ),
    );
};
export let sgoods = false;
export let sgpick = "";
export const yearDays = (y) => days.filter((x) => x.y === y);
export const asSet = (v) => ({ bills: v.flatMap((x) => x.bills) });
// 今見ている期間と、くらべる1つ前（月なら前の月、年なら前の年）
export function sgset() {
  if (!smonth) return { now: day0, was: null, label: "" };
  const p = new Date(cy, cm - 2, 1);
  return syear
    ? { now: asSet(yearDays(cy)), was: asSet(yearDays(cy - 1)), label: "前の年" }
    : {
        now: asSet(monthOf(cy, cm)),
        was: asSet(monthOf(p.getFullYear(), p.getMonth() + 1)),
        label: "前の月",
      };
}
export function sgrows() {
  const { now, was } = sgset(),
    w = plain($("sq").value).split(/\s+/).filter(Boolean),
    k = sorts.goods,
    old = new Map((was ? goodsSold(was) : []).map((x) => [x.name, x.n]));
  return goodsSold(now)
    .map((x) => ({ ...x, was: was ? (old.get(x.name) ?? 0) : null }))
    .filter((x) => w.every((v) => plain(`${x.name} ${x.no} ${x.dept}`).includes(v)))
    .sort((a, b) =>
      k === "name"
        ? a.name.localeCompare(b.name, "ja", { numeric: true })
        : b[k] - a[k] || b.yen - a.yen,
    );
}
export const SORTS = {
  time: [
    ["t", "新しい順"],
    ["yen", "金額が多い順"],
    ["n", "数が多い順"],
  ],
  goods: [
    ["n", "数が多い順"],
    ["yen", "金額が多い順"],
    ["name", "名前の順"],
  ],
};
export const sorts = { time: "t", goods: "n" };
export const sfind = () => !sgoods && $("sq").value.trim() !== "";
export function sglist() {
  const { label } = sgset(),
    v = sgrows();
  if (!v.some((x) => x.name === sgpick)) sgpick = v[0]?.name ?? "";
  $("scols").innerHTML =
    `<col><col class="j2 opt"><col class="j3"><col class="j4">${label ? `<col class="j5">` : ""}<col class="j6">`;
  $("shead").className = $("slist").className = "gs";
  $("shead").innerHTML =
    `<th>商品</th><th class="opt">JAN</th><th class="num">単価</th><th class="num">数</th>${label ? `<th class="num">${label}</th>` : ""}<th class="num">金額</th>`;
  $("slist").innerHTML =
    v
      .map(
        (x) =>
          `<tr data-g="${esc(x.name)}" class="end ${x.name === sgpick ? "cur" : ""}"><td class="item"><button class="pick" style="font-size:18px">${x.name}</button></td><td class="opt jan" style="font-size:16px">${x.no || "—"}</td><td class="num">${x.n ? yen(Math.round(x.yen / x.n)) : "—"}</td><td class="num"><b style="font-size:20px">${neg(x.n)}</b></td>${label ? `<td class="num quiet">${x.was || "—"}</td>` : ""}<td class="num">${yen(x.yen)}</td></tr>`,
      )
      .join("") ||
    `<tr><td colspan="6">${$("sq").value.trim() ? "見つかりません。" : "売れた商品はありません。"}</td></tr>`;
}
// 選んだ商品: 傾向が分かるよう、この6か月の数を並べる
export function sgpane() {
  const x = sgrows().find((y) => y.name === sgpick),
    P = $("spane");
  if (!x) {
    P.innerHTML = `<h2 tabindex="-1">商品がありません</h2>`;
    return;
  }
  const [y0, m0] = smonth && !syear ? [cy, cm] : smonth ? [cy, 12] : [day0.y, day0.m],
    i = prod(x.name);
  const six = Array.from({ length: 6 }, (_, k) => new Date(y0, m0 - 1 - k, 1))
    .filter((t) => t.getFullYear() >= 2025)
    .map((t) => [
      `${t.getFullYear() === y0 ? "" : `${t.getFullYear()}年`}${t.getMonth() + 1}月`,
      monthOf(t.getFullYear(), t.getMonth() + 1).reduce(
        (n, z) =>
          n +
          z.bills.reduce(
            (a, b) =>
              a + b.lines.reduce((c, l) => c + ((b.item?.name ?? l.name) === x.name ? l.n : 0), 0),
            0,
          ),
        0,
      ),
    ]);
  P.innerHTML = `<h2 tabindex="-1">${x.name}</h2><p class="quiet">${x.dept}</p><p class="big">${x.n}<small>${x.unit}</small></p><p class="quiet">${yen(x.yen)}${i ? `、店の在庫 ${have(i)}${i.unit}` : ""}</p><h3>月ごとの数</h3>${slim2(six.map(([a, n]) => [a, `${n}${x.unit}`]))}${i ? `<div class="ask">${btn("sgsee", "この商品を見る", "sub2")}</div>` : ""}`;
}
export function slist() {
  const found = sfind(),
    cal = smonth && !sgoods && !found,
    v = sgoods ? "goods" : "time";
  $("cal").hidden = !cal;
  $("stable").hidden = cal;
  $("ssort").hidden = cal;
  $("ssort").innerHTML = SORTS[v].map(([k, t]) => `<option value="${k}">${t}</option>`).join("");
  $("ssort").value = sorts[v];
  if (cal) {
    calendar();
    return;
  }
  if (sgoods) {
    sglist();
    return;
  }
  const bn = (b) => b.lines.reduce((n, l) => n + l.n, 0),
    list = (found ? sfound() : [...day0.bills])
      .sort((a, b) =>
        sorts.time === "yen" ? byen(b) - byen(a) : sorts.time === "n" ? bn(b) - bn(a) : 0,
      )
      .slice(0, 60),
    days1 = found && (sall || smonth),
    more = found && !sall ? sfound(true).length - sfound().length : 0;
  $("shead").className = $("slist").className = "";
  $("scols").innerHTML =
    `<col class="q1"><col><col class="q3"><col class="q4"><col class="q5 opt3"><col class="q6"><col class="q7">`;
  $("shead").innerHTML =
    `<th>${days1 ? "日" : "時刻"}</th><th>商品</th><th class="num">単価</th><th class="num">数</th><th class="opt3" style="padding-left:10px">支払い</th><th class="num">金額</th><th class="word quiet">状態</th>`;
  // 1つの会計で何種類か売れたら、商品ごとに行を分け、時刻と状態は先頭の行にだけ出す
  $("slist").innerHTML =
    list
      .map((b) =>
        b.lines
          .map((l, k) => {
            const name = k ? l.name : bname(b),
              known = l.name || b.item;
            return `<tr data-no="${b.no}" class="${k === b.lines.length - 1 ? "end" : ""} ${b === bpick && !ssum ? "cur" : ""}"><td>${k ? "" : days1 ? sday(b.day) : b.when}</td><td class="item"><button class="pick" style="font-size:18px">${name}</button></td><td class="num">${known ? yen(Math.round(l.yen / l.n)) : "—"}</td><td class="num"><b style="font-size:20px">${known ? neg(l.n) : "—"}</b></td><td class="opt3" style="padding-left:10px">${k ? "" : b.pay}</td><td class="num">${yen(l.yen)}</td><td class="word ${!k && sneed(b) ? "" : "quiet"}">${b.kind ? (k ? "" : `${BNAME[b.kind]}　`) + lword(b, l) : k ? "" : sneed(b) ? mk(sneed(b)) : b.answer === "order" ? "取り寄せ" : ""}</td></tr>`;
          })
          .join(""),
      )
      .join("") ||
    `<tr><td colspan="6">${found ? "見つかりません。" : "会計はまだありません。"}</td></tr>`;
  if (more)
    $("slist").insertAdjacentHTML(
      "beforeend",
      `<tr><td colspan="7">ほかの日に${more}件あります。<button type="button" class="tlink2" data-sall="1" style="margin-left:14px">全部の日から探す</button></td></tr>`,
    );
}
// カレンダー: 金額と、片付いていないことだけを出す。片付いた日には何も付けない。
export const todoOf = (x) =>
  x.bills.some(sneed)
    ? "確かめる"
    : stale(x)
      ? "紙と違う"
      : !x.printed && x !== today
        ? "紙がまだ"
        : "";
export function calendar() {
  if (syear) {
    $("cal").innerHTML = `<div class="grid yr">${Array.from({ length: 12 }, (_, k) => k + 1)
      .map((m) => {
        const v = monthSum(cy, m),
          w = monthSum(cy - 1, m),
          n = monthOf(cy, m).filter((x) => todoOf(x)).length;
        return `<button data-m="${m}" class="${m === cm ? "on" : ""}" ${v ? "" : "disabled"}><i>${m}月</i><b>${v ? v.toLocaleString("ja-JP") : "—"}</b><small>${w ? `前の年 ${w.toLocaleString("ja-JP")}` : ""}</small>${n ? mk(`残り${n}日`) : ""}</button>`;
      })
      .join("")}</div>`;
    return;
  }
  const first = new Date(cy, cm - 1, 1).getDay(),
    last = new Date(cy, cm, 0).getDate(),
    cells = [...Array(first).fill(null), ...Array.from({ length: last }, (_, k) => k + 1)];
  while (cells.length % 7) cells.push(null);
  const in0 = monthOf(cy, cm);
  $("cal").innerHTML =
    `<div class="wk">${[..."日月火水木金土"].map((w) => `<span>${w}</span>`).join("")}<span>週の計</span></div><div class="grid">` +
    cells
      .map((d, k) => {
        const x = d && in0.find((y) => y.d === d),
          end =
            k % 7 === 6
              ? ((w) => `<span class="sum">${w ? w.toLocaleString("ja-JP") : ""}</span>`)(
                  cells.slice(k - 6, k + 1).reduce((n, c) => {
                    const z = c && in0.find((y) => y.d === c);
                    return n + (z ? stotal(z) : 0);
                  }, 0),
                )
              : "";
        if (!x) return `<span class="off">${d ?? ""}</span>${end}`;
        const todo = todoOf(x);
        return `<button data-d="${d}" class="${x === day0 ? "on" : ""}" aria-label="${dname(x)} ${yen(stotal(x))} ${todo}"><i>${d}${x === today ? " 今日" : ""}</i><b>${stotal(x).toLocaleString("ja-JP")}</b>${todo ? mk(todo) : ""}</button>${end}`;
      })
      .join("") +
    "</div>";
}
// 返品と交換: 在庫はレジの会計どおりに直っている。どう動いたかを見せ、店主に打ち直させない
export const spoiled = (b) => b.spoil && b.spoil.i.moves.includes(b.spoil.m);
export function backPane(b) {
  const back = b.lines.filter((l) => l.n < 0 && prod(l.name));
  $("spane").innerHTML =
    `<h2 tabindex="-1">${b.day !== day0 ? `${sday(b.day)} ` : ""}${b.when}の${bkind(b)}</h2><p class="quiet">${b.pay}、番号 ${b.no}</p><p class="big" style="font-size:calc(52px * var(--k))">${yen(byen(b))}</p>` +
    slim2([
      ...b.lines.map((l) => [
        `${lword(b, l)}　${l.name}${l.n * l.n > 1 ? ` ×${Math.abs(l.n)}` : ""}`,
        yen(l.yen),
      ]),
      ["元の会計", b.from],
    ]) +
    `<h3>在庫（直してあります）</h3>${slim2(b.lines.filter((l) => prod(l.name)).map((l) => [l.name, `${sign(-l.n)}${prod(l.name).unit}`]))}` +
    (back.length
      ? `<div class="ask">${spoiled(b) ? `<p>戻った商品を、廃棄にしました。</p>${undo("unspoil")}` : btn("spoil", "売り物にできないので廃棄する", "sub2")}</div>`
      : "");
}
export function spane() {
  if (sgoods) {
    sgpane();
    return;
  }
  const opt = (b, a, label) =>
    `<button type="button" data-act="${a}" aria-pressed="${b.answer === a}">${label}</button>`;
  if (smonth && syear) {
    const v = Array.from({ length: 12 }, (_, k) => [monthSum(cy, k + 1), monthSum(cy - 1, k + 1)]),
      sum = (k) => v.reduce((n, x) => n + x[k], 0),
      most = v.map((x, k) => [k + 1, x[0]]).sort((a, b) => b[1] - a[1])[0];
    $("spane").innerHTML =
      `<h2 tabindex="-1">${cy}年の売上</h2><p class="big" style="font-size:calc(48px * var(--k))">${yen(sum(0))}</p>${slim([...(sum(1) ? [[`${cy - 1}年`, sum(1)]] : []), [`いちばん多い月（${most[0]}月）`, most[1]]])}<div class="ask"><p>月を押すと、その月が開きます。</p></div>`;
    return;
  }
  if (smonth) {
    const x = day0,
      n = x.bills.filter(sneed).length,
      here = x.y === cy && x.m === cm;
    $("spane").innerHTML = !here
      ? `<h2 tabindex="-1">${cy}年${cm}月</h2><div class="ask"><p>日を押すと、その日の売上が出ます。</p></div>`
      : `<h2 tabindex="-1">${dname(x)}</h2><p class="big" style="font-size:calc(52px * var(--k))">${yen(stotal(x))}</p><h3>支払い別</h3>${slim(sums((b) => b.pay, x))}<h3>部門別</h3>${slim(sums(dept, x).slice(0, 4))}` +
        `<div class="ask"><p>${n ? `確かめる会計が${n}つあります。` : stale(x) ? "刷った後に、売上が変わりました。" : x.printed ? `日報は${x.printed.at}に刷りました。` : "日報は、まだ刷っていません。"}</p>${btn("openday", "この日の会計を見る", "main")}</div>`;
    return;
  }
  if (ssum) {
    $("spane").innerHTML =
      `<h2 tabindex="-1">${dname(day0)}の内訳</h2><p class="big" style="font-size:calc(52px * var(--k))">${yen(stotal())}</p><h3>支払い別</h3>${slim(sums((b) => b.pay))}<h3>部門別</h3>${slim(sums(dept))}`;
    return;
  }
  if (!bpick) {
    $("spane").innerHTML =
      `<h2 tabindex="-1">会計はまだありません</h2><p style="margin-top:8px">レジで会計すると、ここに出ます。</p>`;
    return;
  }
  if (bpick.kind) {
    backPane(bpick);
    return;
  }
  const b = bpick,
    need = sneed(b),
    next = !need && day0.bills.some(sneed) ? btn("snext", "次の会計へ", "main") : "";
  let q = "";
  if (b.ask === "unknown")
    q =
      `<div class="ask"><strong>${mk("何が売れましたか", !!need)}</strong><div class="two three">${opt(b, "item", "店の商品")}${opt(b, "order", "取り寄せ")}${opt(b, "other", "在庫にない")}</div>` +
      (b.answer === "item"
        ? `<div style="margin-top:12px"><input class="text" data-item placeholder="商品を探す" aria-label="売れた商品を探す"><div id="hits"></div></div>`
        : "") +
      next +
      "</div>";
  if (b.ask === "short")
    q = `<div class="ask"><strong>${mk("在庫の数と合わない", b.answer === null)}</strong><div class="two">${opt(b, "order", "取り寄せの商品")}${opt(b, "shop", "店の商品")}</div>${b.answer === "shop" ? `<p style="margin-top:14px">${mk("棚に今ある数", b.shelf === undefined)}</p><div class="two" style="margin-top:8px">${stepper(`<input data-shelf inputmode="numeric" value="${b.shelf ?? ""}" aria-label="棚に今ある数">`)}${btn("shelf", "合わせる")}</div>` : ""}${next}</div>`;
  const stockOf =
    b.moved?.i ?? (b.ask === "short" ? all().find((i) => i.name === b.lines[0].name) : null);
  $("spane").innerHTML =
    `<h2 tabindex="-1">${b.day !== day0 ? `${sday(b.day)} ` : ""}${b.when}の会計</h2><p class="quiet">${b.pay}、番号 ${b.no}</p><p class="big" style="font-size:calc(52px * var(--k))">${yen(byen(b))}</p>` +
    `<dl class="slim">${b.lines.map((l, k) => `<div><dt>${k ? l.name : bname(b)}${l.name || b.item ? ` ×${l.n}` : ""}</dt><dd>${yen(l.yen)}</dd></div>`).join("")}${stockOf ? `<div><dt>店の在庫</dt><dd>${have(stockOf)}${stockOf.unit}</dd></div>` : ""}</dl>${q}`;
  if (b.answer === "item") hits();
}
// 金額が同じ商品を先に出す。金額だけで決めず、店主に選んでもらう。
export function hits() {
  const words = plain($("spane").querySelector("[data-item]").value).split(/\s+/).filter(Boolean),
    y = byen(bpick);
  const f = all()
    .filter((i) => words.every((x) => plain(`${i.name} ${i.no}`).includes(x)))
    .sort((a, b) => (b.price === y) - (a.price === y))
    .slice(0, 3);
  if (bpick.item && !words.length) f.splice(0, f.length, bpick.item);
  $("hits").innerHTML =
    f
      .map(
        (i) =>
          `<button type="button" data-act="hit" data-name="${i.name}" aria-pressed="${bpick.item === i}">${i.name}（${i.price}円）</button>`,
      )
      .join("") || `<p>見つかりません。</p>`;
}
// 税の内訳: 売った日の率で分ける。
export function taxRows(x) {
  const m = new Map([[rateAt(x.month ? ymd(cy, cm, 28) : ymd(x.y, x.m, x.d)), 0]]);
  x.bills.forEach((b) =>
    b.lines.forEach((l) => {
      const r = taxOf(dept(b, l), ymd(b.day.y, b.day.m, b.day.d));
      m.set(r, (m.get(r) ?? 0) + l.yen);
    }),
  );
  return [...m]
    .sort((a, b) => b[0] - a[0])
    .flatMap(([r, v]) => [
      [`${r}%の売上`, v],
      ["　うち消費税", Math.floor((v * r) / (100 + r))],
    ]);
}
export function paperDraw() {
  const mo = smonth ? monthObj() : null,
    day0 = mo ?? dayNow(),
    printed = day0.printed,
    stotalX = stotal(day0),
    S = (k) => sums(k, day0);
  const t2 = (title, rows) =>
    `<div><h2>${title}</h2><table><tbody>${rows.map(([a, b]) => `<tr class="${b ? "" : "zero"}"><td>${a}</td><td class="num">${yen(b)}</td></tr>`).join("")}</tbody></table></div>`;
  $("paper").innerHTML =
    `<div class="top"><h1>${mo ? `月の売上　${cy}年${cm}月` : `売上日報　${day0.y === 2026 ? "2026年" : ""}${dname(day0)}`}</h1><p>${draftAt}現在${!mo && day0 === today && !reg.ok ? `<br>レジの売上は${reg.at}まで` : ""}</p></div>` +
    (printed
      ? `<p class="again">2回目以降の紙です。${printed.at}の紙と差し替えてください。</p>`
      : "") +
    `<p class="sum">${yen(stotalX)}<small>会計 ${day0.bills.length}件</small></p>` +
    `<div class="cols">${t2(
      "支払い別",
      withZero(
        ["現金", "PayPay", "商品券"],
        S((b) => b.pay),
      ),
    )}${t2("消費税（合計に含む）", taxRows(day0))}${t2("引いてある分", [
      ["値引き", 0],
      ["返金", day0.bills.filter((b) => byen(b) < 0).reduce((n, b) => n - byen(b), 0)],
    ])}</div>` +
    `<h2>部門別</h2><ul class="depts">${withZero(DEPTS, S(dept))
      .map(
        ([a, b]) => `<li class="${b ? "" : "zero"}"><span>${a}</span><span>${yen(b)}</span></li>`,
      )
      .join("")}</ul>` +
    (mo
      ? `<h2>日ごとの売上</h2><ul class="depts">${monthOf(cy, cm)
          .slice()
          .reverse()
          .map(
            (x) =>
              `<li><span>${x.d}日（${"日月火水木金土"[new Date(x.y, x.m - 1, x.d).getDay()]}）</span><span>${yen(stotal(x))}</span></li>`,
          )
          .join("")}</ul>`
      : goodsTable(day0, stotalX) + backTable(day0));
}
export const backTable = (day0) => {
  const v = day0.bills.filter((b) => b.kind);
  return v.length
    ? `<h2>返品・交換（上の数と金額に入っています）</h2><table><thead><tr><th>時刻</th><th></th><th>商品</th><th class="num">数量</th><th class="num">金額</th></tr></thead><tbody>${v.flatMap((b) => b.lines.map((l, k) => `<tr><td>${k ? "" : b.when}</td><td>${BNAME[b.kind]}で${lword(b, l)}</td><td>${l.name}</td><td class="num">${neg(l.n)}${prod(l.name)?.unit ?? ""}</td><td class="num">${yen(l.yen)}</td></tr>`)).join("")}</tbody></table>`
    : "";
};
export const goodsTable = (day0, sum) =>
  `<h2>商品別</h2><table><thead><tr><th>商品</th><th>番号</th><th>部門</th><th class="num">数量</th><th class="num">金額</th></tr></thead><tbody>` +
  goodsSold(day0)
    .map(
      (r) =>
        `<tr><td>${r.name}</td><td class="jan">${r.no}</td><td>${r.dept}</td><td class="num">${r.unit ? neg(r.n) + r.unit : ""}</td><td class="num">${yen(r.yen)}</td></tr>`,
    )
    .join("") +
  `</tbody><tfoot><tr><td colspan="4">合計</td><td class="num">${yen(sum)}</td></tr></tfoot></table>`;
// 閉店の流れ。どこにいて、次に何が起きるかを、最初から見せる。
export function steps() {
  const now = sstep,
    names = ["会計を確かめる", "紙を見る", "刷る"];
  $("steps").innerHTML = names
    .map((n, k) => {
      const done = k + 1 < now || now === 4;
      return `<li class="${done ? "done" : ""}" ${k + 1 === now ? 'aria-current="step"' : ""}><b>${done ? "✓" : k + 1}</b>${n}</li>`;
    })
    .join("");
}
export function sfoot() {
  const found = sfind() && sall,
    part = sfind() && !sall,
    n = day0.bills.filter(sneed).length,
    desk = sstep > 1,
    p = smonth ? monthObj().printed : day0.printed,
    at = days.indexOf(day0);
  steps();
  $("steps").hidden = smonth || found;
  $("sleft").hidden = $("spane").hidden = desk;
  $("desk").hidden = !desk;
  $("stitle").textContent = found ? "全部の日の会計" : dname(day0);
  $("stitle").hidden = smonth && !found;
  $("ym").hidden = !smonth || found;
  $("cyear").value = `${cy}`;
  $("cmonth").value = `${cm}`;
  $("cmonth").hidden = syear;
  $("sprev").hidden = $("snext").hidden = found;
  $("sprev").textContent = smonth ? "‹ 前" : "‹ 前の日";
  $("snext").textContent = smonth ? "次 ›" : "次の日 ›";
  $("sprev").disabled = smonth ? cy === 2025 && (syear || cm === 1) : at === days.length - 1;
  $("snext").disabled = smonth ? cy === 2026 && (syear || cm === 12) : at === 0;
  $("snow").innerHTML =
    found || smonth
      ? ""
      : (n
          ? `確かめる会計が${n}つあります。`
          : stale()
            ? "刷った後に、売上が変わりました。"
            : p
              ? "日報は刷りました。"
              : "確かめる会計はありません。"
        ).replace(/\d+/, "<em>$&</em>");
  $("snow").hidden = smonth;
  for (const [id, on] of [
    ["sday", !smonth],
    ["smonth", smonth && !syear],
    ["smode", syear],
    ["stime", !sgoods],
    ["sgoods", sgoods],
  ])
    $(id).setAttribute("aria-pressed", on);
  $("stime").textContent = syear ? "月ごと" : smonth ? "日ごと" : "会計ごと";
  $("ssum").hidden = smonth || found || sgoods;
  $("ssum").setAttribute("aria-pressed", ssum);
  $("sback").hidden = !desk;
  $("sback").textContent = smonth ? "カレンダーへ戻る" : "会計へ戻る";
  $("sgo").hidden = found || (smonth && syear);
  $("sgo").textContent =
    sstep === 1
      ? smonth
        ? "月の紙を見る"
        : "紙を見る"
      : sstep === 4
        ? smonth
          ? "カレンダーへ戻る"
          : "ホームへ戻る"
        : p
          ? "もう一度刷る"
          : "刷る";
  const year = Array.from({ length: 12 }, (_, k) => monthSum(cy, k + 1)).reduce((a, b) => a + b, 0);
  $("sq").placeholder =
    `${sall && !sgoods ? "全部の日" : !smonth ? `${day0.y === 2026 ? "" : `${day0.y}年`}${day0.m}月${day0.d}日` : syear ? `${cy}年` : `${cm}月`}の${sgoods ? "商品" : "会計"}を探す`;
  $("swill").innerHTML = part
    ? `${sfound().length}件`
    : sstep === 4
      ? `${p.at}に印刷へ送りました。`
      : smonth
        ? syear
          ? `<b>${yen(year)}</b>${cy}年の合計`
          : `<b>${yen(monthSum(cy, cm))}</b>${cm}月の合計`
        : found
          ? `${sfound().length}件${sfound().length > 60 ? "（新しい60件を出しています）" : ""}`
          : `<b>${yen(stotal())}</b>会計 ${day0.bills.length}件${day0 === today && reg.state !== "new" ? `、${reg.at}まで` : ""}${n && desk ? "、不明の分も載ります" : ""}`;
}
export const spaint = (): void => {
  slist();
  spane();
  sfoot();
  if (sstep > 1) paperDraw();
};
export const openDay = (x: Day): void => {
  sall = false;
  day0 = x;
  smonth = syear = ssum = sgoods = false;
  sstep = 1;
  $("sq").value = "";
  bpick = x.bills.find(sneed) ?? x.bills[0];
  spaint();
};
export const bchoose = (b: Bill): void => {
  if (!sfind() && b.day !== day0) day0 = b.day;
  bpick = b;
  ssum = false;
  sstep = 1;
  spaint();
  $("spane").querySelector("h2").focus();
};
// 期間を替えても、見方（会計ごと・商品ごと）と並びはそのまま
export const span = (m, y) => {
  sall = false;
  if (m && !smonth) {
    cy = day0.y;
    cm = day0.m;
  }
  smonth = m;
  syear = y;
  ssum = false;
  sstep = 1;
  if (!sgoods) $("sq").value = "";
  spaint();
};

/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement): void {
  openDay(days[+(t.dataset.day ?? 0)]);
  $("spane").querySelector("h2").focus();
}

export function init() {
  $("sq").addEventListener("input", () => {
    if (!$("sq").value.trim()) sall = false;
    if (!sgoods) {
      const f = sfound();
      ssum = false;
      if (f.length && !f.includes(bpick)) bpick = f[0];
    }
    spaint();
  });
  for (const [id, on] of [
    ["stime", false],
    ["sgoods", true],
  ])
    $(id).addEventListener("click", () => {
      sgoods = on;
      sall = ssum = false;
      $("sq").value = "";
      spaint();
    });
  $("sday").addEventListener("click", () => span(false, false));
  $("smonth").addEventListener("click", () => span(true, false));
  $("smode").addEventListener("click", () => span(true, true));
  $("ssort").addEventListener("change", (e) => {
    sorts[sgoods ? "goods" : "time"] = e.target.value;
    spaint();
  });
  $("slist").addEventListener("click", (e) => {
    if (e.target.dataset.sall) {
      sall = true;
      spaint();
      $("sq").focus();
      return;
    }
    const g = e.target.closest("tr")?.dataset.g;
    if (g !== undefined) {
      sgpick = g;
      spaint();
      $("spane").querySelector("h2").focus();
      return;
    }
    const no = +e.target.closest("tr")?.dataset.no;
    if (no) bchoose(days.flatMap((x) => x.bills).find((b) => b.no === no));
  });
  for (const [id, step] of [
    ["sprev", 1],
    ["snext", -1],
  ])
    $(id).addEventListener("click", () => {
      if (!smonth) {
        const g = sgoods,
          q = $("sq").value;
        openDay(days[days.indexOf(day0) + step]);
        if (g) {
          sgoods = true;
          $("sq").value = q;
          spaint();
        }
        return;
      }
      if (syear) cy -= step;
      else {
        const t = new Date(cy, cm - 1 - step, 1);
        cy = t.getFullYear();
        cm = t.getMonth() + 1;
      }
      spaint();
    });
  $("cyear").innerHTML = [2026, 2025].map((y) => `<option value="${y}">${y}年</option>`).join("");
  $("cmonth").innerHTML = Array.from(
    { length: 12 },
    (_, k) => `<option value="${k + 1}">${k + 1}月</option>`,
  ).join("");
  $("cyear").addEventListener("change", (e) => {
    cy = +e.target.value;
    spaint();
  });
  $("cmonth").addEventListener("change", (e) => {
    cm = +e.target.value;
    spaint();
  });
  $("cal").addEventListener("click", (e) => {
    const mo = e.target.closest("[data-m]");
    if (mo) {
      cm = +mo.dataset.m;
      syear = false;
      spaint();
      $("spane").querySelector("h2").focus();
      return;
    }
    const b = e.target.closest("[data-d]");
    if (!b) return;
    day0 = monthOf(cy, cm).find((x) => x.d === +b.dataset.d);
    bpick = day0.bills.find(sneed) ?? day0.bills[0];
    spaint();
    $("cal").querySelector(".on").focus();
  });
  $("cal").addEventListener("dblclick", (e) => {
    if (e.target.closest("[data-d]")) openDay(day0);
  });
  $("ssum").addEventListener("click", () => {
    ssum = !ssum;
    spaint();
  });
  $("spane").addEventListener("input", (e) => {
    if ("shelf" in e.target.dataset) err(e.target, "");
    else hits();
  });
  $("spane").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing && "shelf" in e.target.dataset) {
      e.preventDefault();
      $("spane").querySelector("[data-act=shelf]").click();
    }
  });
  $("spane").addEventListener("click", (e) => {
    const act = e.target.dataset.act,
      b = bpick;
    if (!act) return;
    if (act === "sgsee") {
      const i = prod(sgpick);
      goTo(NAV("goods"), "in");
      if (i.gone) showGone();
      choose(i);
      return;
    }
    if (act === "spoil") {
      const l = b.lines.find((x) => x.n < 0);
      spoil(b, prod(l.name), l.n);
    }
    if (act === "unspoil") unspoil(b);
    if (act === "spoil" || act === "unspoil") {
      S.back = null;
      spaint();
      paint();
      $("spane").querySelector("h2").focus();
      return;
    }
    if (act === "snext") {
      bchoose(day0.bills.find(sneed));
      return;
    }
    if (act === "openday") {
      openDay(day0);
      $("spane").querySelector("h2").focus();
      return;
    }
    if (act === "shelf") {
      const box = $("spane").querySelector("[data-shelf]"),
        v = digits(box.value);
      if (!v || v.length > 4) {
        err(box, v ? "数が大きすぎる" : "数を打つ");
        return;
      }
      shelve(b, +v);
      spaint();
      paint();
      ($("spane").querySelector("[data-act=snext]") ?? $("spane").querySelector("h2")).focus();
      return;
    }
    if (act === "hit")
      settle(
        b,
        "item",
        all().find((i) => i.name === e.target.dataset.name),
      );
    else settle(b, act);
    spaint();
    paint();
    (
      $("spane").querySelector("[data-act=snext]") ??
      $("spane").querySelector("[data-item], [data-shelf]") ??
      $("spane").querySelector("h2")
    ).focus();
  });
  $("sback").addEventListener("click", () => {
    sstep = 1;
    spaint();
    $("spane").querySelector("h2").focus();
  });
  $("sgo").addEventListener("click", (e) => {
    if (e.detail > 1) return;
    if (smonth && sstep === 4) {
      sstep = 1;
      spaint();
      return;
    }
    if (sstep === 1) {
      if (!smonth && day0 === today) regTry();
      sstep = 2;
      draftAt = clock();
      spaint();
      $("desk").scrollTop = 0;
      $("desk").focus();
      return;
    }
    if (sstep === 4) {
      goTo(NAV("home"), "nav");
      return;
    }
    sstep = 3;
    steps();
    try {
      window.print?.();
    } catch {
      /* 見本の置き場所によっては印刷の画面を開けない */
    }
    if (smonth) saveMonthPrinted(draftAt, `${cy}-${cm}`);
    else savePrinted(draftAt, day0, paperBody());
    sstep = 4;
    sfoot();
    summary();
    $("sgo").focus();
  });
}
