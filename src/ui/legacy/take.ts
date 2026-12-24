// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import { deliveries, saveLine } from "../data/box";
import { all, more } from "../data/goods";
import { houses } from "../data/regist";
import { days } from "../data/sales";
import { saveCount } from "../data/take";
import { amount, digits, dkey, have, plain, R2 } from "../shared";
import { S } from "../state";
import { $, ask, btn, esc, mark, row, slim2, told, words1, yen } from "./base";
import { paint, pair } from "./box";
import { prefill, rclear, rpaint } from "./regist";
import { openSheet, total } from "./sheet";
import { goTo, lostPaint } from "./shell";

// ここから「棚卸し」の画面。1品ごとに、Enter か別の商品へ移ったときに保存する。
S.tpick = more[1];
S.draft = null;
export let view = [];
S.scanned = false;
S.onlyLeft = true;
export let wasLeft = true;
S.tsaid = "";
S.closing = false;
S.takeDone = false;
// 今日もう売れた商品には、それを先に見せる。打つのはいつも、今、棚にある数
S.tzero = false;
S.tset = new Set();
export const soldToday = (i) =>
  days[0].bills.reduce(
    (n, b) => n + b.lines.reduce((a, l) => a + (l.name === i.name && !b.ask ? l.n : 0), 0),
    0,
  ) - i.moves.reduce((n, m) => n + (m.w === "今日 売れた" ? m.n : 0), 0);
export const todoCount = () => all().filter((i) => i.count === null);
export const redo = () => all().filter((i) => i.again);
// 翌年に払う仕入れ: 問屋の締めの日より後に届き、もう在庫に入っている分。数えるのは全部で、原価の合計から引く
S.tfix = null;
S.tprinted = false;
export const lateCut = (h) =>
  ({ "20日": 20, "12月分は翌年": 0 })[houses.find((x) => x.name === h)?.close] ?? 31;
export const lates = () =>
  deliveries
    .filter((d) => dkey(d.day) > 1200 + lateCut(d.house))
    .flatMap((d) => d.lines.filter((l) => l.put > 0).map((l) => ({ d, l })));
export function tdata() {
  const off = new Map(),
    v = lates().filter((x) => !x.l.inYear);
  v.forEach(({ l }) => off.set(l.i, R2((off.get(l.i) ?? 0) + l.put)));
  const rows = all().map((i) => ({
    name: i.name,
    no: i.no,
    maker: i.supplier,
    unit: i.unit,
    price: i.price,
    cost: i.cost,
    n: Math.max(0, R2(have(i) - (off.get(i) ?? 0))),
  }));
  return {
    rows: rows.filter((x) => x.n > 0),
    sum: total(rows),
    gross: total(all().map((i) => ({ n: have(i), cost: i.cost }))),
    late: v.map(({ d, l }) => ({
      house: d.house,
      day: d.day,
      name: l.i.name,
      n: l.put,
      unit: l.i.unit,
    })),
  };
}
export const takeNow = (): string => {
  if (!all().length) return "まだ商品がありません。";
  const a = todoCount().length,
    b = redo().length;
  return a || b
    ? [a ? `あと${a}品です。` : "", b ? `数え直す商品が${b}つあります。` : ""].join("")
    : "全部数えました。まだ終えていません。";
};
export function tfind(): void {
  const words = plain($("tq").value).split(/\s+/).filter(Boolean);
  view = all()
    .filter(
      (i) =>
        words.every((x) => plain(`${i.name} ${i.no}`).includes(x)) &&
        (!$("tmaker").value || i.supplier === $("tmaker").value) &&
        (!(S.onlyLeft || S.tzero) || i.count === null || i.again),
    )
    .sort(
      (a, b) =>
        a.supplier.localeCompare(b.supplier, "ja") ||
        a.group.localeCompare(b.group, "ja") ||
        (a.size ?? "").localeCompare(b.size ?? "", "ja", { numeric: true }) ||
        (a.color ?? "").localeCompare(b.color ?? "", "ja", { numeric: true }),
    );
}
// 差は、この棚卸しで数える前のアプリの数と比べる。数え直しても比べる相手は変えず、間の出入りだけ足す。
export const before = (i) => (i.count === null ? have(i) : R2(i.app + have(i) - i.count));
export const seen = (i) => (i.count === null ? have(i) : i.app);
export const differ = (n, a, u) =>
  n === null || n === a ? "" : `${R2(Math.abs(n - a))}${u}${n > a ? "多かった" : "少なかった"}`;
export const gap = (i) => differ(i.count, seen(i), i.unit);
export function tlist() {
  tmakers();
  const q = $("tq").value.trim();
  $("tlist").innerHTML =
    view
      .map(
        (
          i,
        ) => `<tr data-name="${i.name}" class="end"><td>${i.group}</td><td>${words1(i.size)}</td><td>${i.color ?? ""}${i.gone ? `<span class="gone">廃番</span>` : ""}</td><td class="num ordered opt">${i.prev ?? "—"}</td><td class="num ordered">${seen(i)}</td>
    <td class="num arrived">${S.tzero ? `<button type="button" class="chk" aria-pressed="${S.tset.has(i)}" aria-label="${i.name}は在庫なし">${S.tset.has(i) ? "✓" : ""}</button>` : `<input inputmode="numeric" autocomplete="off" ${S.takeDone ? "readonly" : ""} value="${i.count ?? ""}" class="${i.count === null || i.again ? "blank" : ""}" aria-label="${i.name}を数えた数">`}</td>
    <td class="word ${i.again && !S.tzero ? "" : "quiet"}">${S.tzero ? (S.tset.has(i) && have(i) > 0 ? `アプリでは${have(i)}${i.unit}` : "") : i.again ? mark("数え直す") : gap(i)}</td></tr>`,
      )
      .join("") ||
    `<tr><td colspan="7" style="font-weight:400">${!all().length ? "まだ商品がありません。" : !q ? "ここは全部数えました。" : all().some((i) => bfits(i, q)) ? "もう数えた商品です。「全部」で出ます。" : `見つかりません。<button type="button" class="tlink2" data-treg="1" style="margin-left:14px">＋ 商品を登録</button>`}</td></tr>`;
  tmark();
}
export const bfits = (i, q) =>
  plain(q)
    .split(/\s+/)
    .filter(Boolean)
    .every((x) => plain(`${i.name} ${i.no}`).includes(x));
// メーカーの欄に、あといくつ残っているかを出す。3,000 商品でも、1つずつ片づけられる
export function tmakers() {
  const now = $("tmaker").value,
    m = new Map();
  all().forEach((i) =>
    m.set(i.supplier, (m.get(i.supplier) ?? 0) + (i.count === null || i.again ? 1 : 0)),
  );
  $("tmaker").innerHTML =
    `<option value="">すべてのメーカー</option>` +
    [...m]
      .map(
        ([n, k]) =>
          `<option value="${esc(n)}">${esc(n || "メーカーなし")}　${k ? `あと${k}` : "済み"}</option>`,
      )
      .join("");
  $("tmaker").value = m.has(now) ? now : "";
}
export const tmark = () =>
  $("tlist")
    .querySelectorAll("tr")
    .forEach((r) => r.classList.toggle("cur", !S.closing && r.dataset.name === S.tpick?.name));
export function tpaneDraw() {
  if (S.tzero) {
    const v = [...S.tset].sort((a, b) => have(b) - have(a)); // アプリに数が残っている商品を先に見せる
    $("tpane").innerHTML =
      `<h2 tabindex="-1">在庫なしを選ぶ</h2><p style="margin-top:8px">棚にない商品に、チェックを入れます。入れなかった商品は、まだのまま残ります。</p>${v.length ? `<h3>チェックした${v.length}商品</h3>${slim2(v.slice(0, 12).map((i) => [i.name, have(i) > 0 ? `アプリでは${have(i)}${i.unit}` : "—"]))}${v.length > 12 ? `<p class="quiet">ほか${v.length - 12}商品</p>` : ""}` : ""}`;
    return;
  }
  if (!S.tpick) {
    $("tpane").innerHTML =
      `<h2 tabindex="-1">まだ商品がありません</h2><p style="margin-top:8px">商品を登録すると、ここで数えられます。</p>`;
    return;
  }
  const i = S.tpick,
    prev = Math.round(all().reduce((n, x) => n + (x.prev ?? 0) * x.cost, 0));
  if (S.closing || S.takeDone) {
    const t = S.tfix ?? tdata(),
      v = S.takeDone ? [] : lates();
    $("tpane").innerHTML =
      `<h2 tabindex="-1">原価の合計</h2><p class="big" style="font-size:calc(52px * var(--k))">${yen(t.sum)}</p><p class="quiet">前回は${yen(prev)}でした。</p>${
        t.late.length || v.length
          ? slim2([
              ["数えた分", yen(t.gross)],
              ["翌年に払う分", t.gross > t.sum ? `−${yen(t.gross - t.sum)}` : "0円"],
            ])
          : ""
      }` +
      (v.length
        ? `<h3>締め日の後に届いた仕入れ</h3>${v
            .map(
              ({ d, l }, k) =>
                `<div class="ny"><span>${l.i.name}<small>${l.put}${l.i.unit}　${d.house} ${d.day}</small></span><span class="seg">${[
                  ["late", "翌年", !l.inYear],
                  ["inyear", "年内", l.inYear],
                ]
                  .map(
                    ([a, w, on]) =>
                      `<button type="button" data-act="${a}" data-k="${k}" aria-pressed="${!!on}" aria-label="${l.i.name}は${w}に払う">${w}</button>`,
                  )
                  .join("")}</span></div>`,
            )
            .join("")}`
        : "") +
      (S.takeDone
        ? told("この額で終えました。") +
          `<div class="ask">${btn("tpaper", S.tprinted ? "一覧の紙をもう一度見る" : "一覧の紙を見る", "main")}</div>`
        : ask(
            "この額で終えますか",
            `<p>終えると、数えた数は後から直せません。</p>`,
            btn("stay", "まだ終えない"),
          ));
    return;
  }
  const late = R2(lates().reduce((n, { l }) => n + (l.i === i && !l.inYear ? l.put : 0), 0));
  $("tpane").innerHTML =
    `<h2 tabindex="-1">${i.name}</h2><p class="label">アプリの数</p><p class="big">${S.draft === null ? have(i) : pair(have(i), S.draft, "アプリの数", "数えた数")}<small>${i.unit}</small></p>
    ${slim2([[i.unit === "m" ? "1mの売価" : "売価", `${i.price}円`], ["原価", `${i.cost}円`], ["前回", i.prev == null ? "なし" : `${i.prev}${i.unit}`], ["メーカー", i.supplier || "なし"], ...(late ? [["翌年に払う分", `${late}${i.unit}`]] : [])])}` +
    (S.draft !== null
      ? told(`${S.draft}${i.unit}で保存します。`)
      : i.again
        ? ask("もう一度数える", `<p>${i.again}</p>`)
        : i.count === null
          ? told(
              `${soldToday(i) > 0 ? `今日、${soldToday(i)}${i.unit}売れました。` : ""}${late ? "箱のままの分も合わせた数を打ってください。" : "今、棚にある数を打ってください。"}`,
            ) + `<div class="ask">${btn("zero", "在庫なし（0にする）")}</div>`
          : told(`${i.day}、${i.count}${i.unit}と数えました。`));
}
export function tfoot() {
  const rest = todoCount().length + redo().length;
  $("tnow").innerHTML = (S.takeDone ? "終わりました。" : takeNow()).replace(/\d+/, "<em>$&</em>");
  $("tzerob").hidden = S.takeDone || (!rest && !S.tzero);
  $("tzerob").textContent = S.tzero ? "やめる" : "在庫なしをまとめて選ぶ";
  $("tgo").hidden = S.tzero
    ? !S.tset.size
    : S.takeDone || !all().length || (S.draft === null && rest > 0);
  $("tbye").hidden = !S.takeDone;
  if (S.tzero) {
    $("tgo").textContent = "在庫なしにする";
    $("twill").innerHTML = S.tset.size ? `<b>${S.tset.size}商品</b>` : "まだ選んでいません。";
    return;
  }
  $("tgo").textContent =
    S.draft !== null ? "保存して次へ" : S.closing ? "この額で終える" : "棚卸しを終える";
  $("twill").textContent =
    S.draft !== null
      ? `${S.tpick.name} ${S.draft}${S.tpick.unit}`
      : S.tsaid || `${all().length}品のうち${all().length - todoCount().length}品を数えました。`;
}
export const tpaint = (): void => {
  tlist();
  tpaneDraw();
  tfoot();
};
export const tselect = (i) => {
  S.tpick = i;
  S.draft = null;
  S.closing = false;
  tmark();
  tpaneDraw();
  tfoot();
};
export function save(v) {
  if (S.failNext) {
    S.failNext = false;
    S.lostBy = () => {
      if (save(S.draft ?? v)) onward();
    };
    lostPaint();
    return false;
  }
  if (S.lostBy) {
    S.lostBy = S.leaving = null;
    lostPaint();
  }
  const i = S.tpick;
  saveCount(i, v, before(i));
  S.draft = null;
  S.back = null;
  S.tsaid = `${i.name}を${v}${i.unit}で保存しました。`;
  tmakers();
  const r = row(i);
  if (r) {
    r.children[r.children.length - 3].textContent = seen(i);
    r.querySelector("input").value = v;
    r.querySelector("input").classList.remove("blank");
    r.querySelector(".word").textContent = gap(i);
    r.querySelector(".word").classList.add("quiet");
  }
  tpaneDraw();
  tfoot();
  paint();
  return true;
}
// 番号を読んで選んだときは検索欄へ戻り、一覧で打ったときは下の商品へ進む。
export function onward() {
  if (S.scanned) {
    S.scanned = false;
    S.onlyLeft = wasLeft;
    segs();
    $("tq").value = "";
    tfind();
    tlist();
    $("tq").focus();
    return;
  }
  const at = view.indexOf(S.tpick),
    later = [...view.slice(at + 1), ...view.slice(0, at)].find((i) => i.count === null || i.again);
  const r = later && row(later);
  if (r) r.querySelector("input").focus();
  else ($("tgo").hidden ? $("tq") : $("tgo")).focus();
}
export const segs = () => {
  $("tall").setAttribute("aria-pressed", !S.onlyLeft);
  $("tleft").setAttribute("aria-pressed", S.onlyLeft);
};

/** バックアップから戻した後。終えた印と打ちかけを捨てる */
export const forget = (): void => {
  S.takeDone = S.closing = S.tprinted = false;
  S.tfix = S.draft = null;
  S.tsaid = "";
};
/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement): void {
  S.tpick ??= all()[0];
  S.tzero = false;
  S.tset = new Set();
  S.closing = false;
  S.draft = null;
  S.scanned = false;
  S.onlyLeft = !S.takeDone;
  $("tq").value = $("tmaker").value = "";
  segs();
  tfind();
  tpaint();
  if (!S.takeDone) (row(S.tpick)?.querySelector("input") ?? $("tq")).focus();
}

export function init() {
  $("tlist").addEventListener("focusin", (e) => {
    const i = view.find((x) => x.name === e.target.closest("tr").dataset.name);
    if (i && (i !== S.tpick || S.closing)) {
      if (S.lostBy && S.draft !== null) row(S.tpick)?.querySelector("input").focus();
      else tselect(i);
    }
  });
  $("tlist").addEventListener("click", (e) => {
    if (!S.takeDone && !e.target.closest("th"))
      e.target.closest("tr")?.querySelector("input")?.focus();
  });
  $("tlist").addEventListener("input", (e) => {
    const v = amount(e.target.value, S.tpick.unit),
      big = v >= 1e4;
    S.draft = v !== null && !big ? v : null;
    const r = row(S.tpick),
      w = r.querySelector(".word");
    r.children[r.children.length - 3].textContent =
      S.draft !== null ? before(S.tpick) : seen(S.tpick);
    w.innerHTML = big
      ? `<span class="ng" role="alert">数が大きすぎる</span>`
      : S.draft !== null
        ? differ(S.draft, before(S.tpick), S.tpick.unit)
        : S.tpick.again
          ? mark("数え直す")
          : gap(S.tpick);
    w.classList.toggle("quiet", !big && (S.draft !== null || !S.tpick.again));
    tpaneDraw();
    tfoot();
  });
  $("tlist").addEventListener("focusout", (e) => {
    if (e.target.tagName !== "INPUT" || S.takeDone) return;
    if (S.draft !== null) {
      if (!S.lostBy) save(S.draft);
      return;
    }
    const i = view.find((x) => x.name === e.target.closest("tr").dataset.name),
      w = e.target.closest("tr").querySelector(".word");
    e.target.value = i.count ?? "";
    w.innerHTML = i.again ? mark("数え直す") : gap(i);
    w.classList.toggle("quiet", !i.again);
  });
  $("tlist").addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing) return;
    e.preventDefault();
    if (S.draft !== null && save(S.draft)) onward();
  });
  $("tq").addEventListener("input", () => {
    tfind();
    tlist();
  });
  $("tq").addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing) return;
    e.preventDefault();
    if (S.tzero) return;
    if (/^\d{8,13}$/.test(digits($("tq").value))) {
      wasLeft = S.onlyLeft;
      S.onlyLeft = false;
      $("tmaker").value = "";
      segs();
    }
    tfind();
    tlist();
    const hit =
      view.find((i) => i.no === digits($("tq").value)) ?? (view.length === 1 ? view[0] : null);
    if (hit) {
      tselect(hit);
      row(hit).querySelector("input").focus();
      row(hit).querySelector("input").select();
      S.scanned = true;
    }
  });
  for (const [id, v] of [
    ["tall", false],
    ["tleft", true],
  ])
    $(id).addEventListener("click", () => {
      S.onlyLeft = v;
      segs();
      tfind();
      tlist();
    });
  $("tmaker").addEventListener("change", () => {
    tfind();
    tlist();
    $("tlist").querySelector("input")?.focus();
  });
  $("tzerob").addEventListener("click", () => {
    if (S.tzero) {
      S.tzero = false;
      S.tset = new Set();
      tfind();
      tpaint();
      return;
    }
    S.tzero = true;
    S.tset = new Set();
    S.draft = null;
    S.closing = false;
    S.onlyLeft = true;
    segs();
    tfind();
    tpaint();
    $("tpane").querySelector("h2").focus();
  });
  $("tlist").addEventListener("click", (e) => {
    const n = S.tzero && e.target.closest("tr")?.dataset.name;
    if (!n) return;
    const i = view.find((x) => x.name === n);
    S.tset.has(i) ? S.tset.delete(i) : S.tset.add(i);
    tlist();
    tpaneDraw();
    tfoot();
    row(i).querySelector(".chk").focus();
  });
  // 棚にあるのに登録がない商品は、ここから登録して戻れる
  $("tlist").addEventListener("click", (e) => {
    if (!e.target.dataset.treg) return;
    const v = $("tq").value.trim(),
      j = digits(v);
    const b = document.createElement("button");
    b.dataset.go = "regist";
    rclear(false);
    goTo(b, "in");
    prefill(/^\d{8,13}$/.test(j) ? { rjan: j } : { rname: v });
    rpaint();
    $("tq").value = "";
  });
  $("tpane").addEventListener("click", (e) => {
    const act = e.target.dataset.act;
    if (act === "zero" && save(0)) onward();
    if (act === "tpaper") openSheet("take");
    if (act === "late" || act === "inyear") {
      const k = e.target.dataset.k;
      saveLine(lates()[+k].l, { inYear: act === "inyear" });
      tpaneDraw();
      $("tpane").querySelector(`[data-act=${act}][data-k="${k}"]`).focus();
    }
    if (act === "stay") {
      S.closing = false;
      tpaint();
      $("tpane").querySelector("h2").focus();
    }
  });
  $("tgo").addEventListener("mousedown", (e) => e.preventDefault());
  $("tgo").addEventListener("click", (e) => {
    if (e.detail > 1) return; // 続けて2回押しても、終える確認を飛ばさない
    if (S.tzero) {
      const v = [...S.tset];
      S.tzero = false;
      S.tset = new Set();
      tfind();
      tlist();
      v.forEach((i) => {
        S.tpick = i;
        save(0);
      });
      S.tsaid = `${v.length}商品を在庫なしにしました。「全部」から直せます。`;
      tfind();
      tpaint();
      $("tpane").querySelector("h2").focus();
      return;
    }
    if (S.draft !== null) {
      if (save(S.draft)) onward();
      return;
    }
    if (!S.closing) S.closing = true;
    else {
      S.closing = false;
      S.tfix = tdata();
      S.takeDone = true;
      S.tsaid = "";
      S.onlyLeft = false;
      segs();
      tfind();
    }
    tpaint();
    paint();
    $("tpane").querySelector("h2").focus();
  });
}
