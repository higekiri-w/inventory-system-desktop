// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import type { Item } from "../data/types";
import { all, items, moveStock, onceReset, prod, saveItem, unmove } from "../data/goods";
import { houseOf } from "../data/regist";
import { amount, digits, have, plain, R2 } from "../shared";
import { S } from "../state";
import {
  $,
  ask,
  btn,
  deptName,
  err,
  esc,
  inst,
  mark,
  mates,
  pace,
  partsOf,
  sentText,
  serKey,
  serName,
  sign,
  slim2,
  stepper,
  sw,
  tile,
  words1,
} from "./base";
import { flush, onceDue, paint, pair, regRow, settleClash, unsent } from "./box";
import { coming, few, lowLine, ruleText } from "./config";
import { events } from "./hist";
import { summary } from "./home";
import { ICO, more1, openEdit, rpaint } from "./regist";
import { crumbs } from "./shell";

S.adding = false;
S.pick = items[0];
S.job = null;
S.said = "";
S.back = null;
export function found() {
  const words = plain($("q").value).split(/\s+/).filter(Boolean);
  return all()
    .filter((i) =>
      words.every((x) => plain(`${i.name} ${i.no} ${i.code ?? ""} ${i.note ?? ""}`).includes(x)),
    )
    .sort(
      (a, b) =>
        a.group.localeCompare(b.group, "ja") ||
        (a.size ?? "").localeCompare(b.size ?? "", "ja", { numeric: true }) ||
        (a.color ?? "").localeCompare(b.color ?? "", "ja", { numeric: true }),
    );
}
export const jobs = {
  loss: {
    ask: (i) => `廃棄・破損数`,
    go: "在庫から引く",
    after: "引いた後",
    to: (i, v) => R2(have(i) - v),
    ok: (i, v) => v > 0 && v <= have(i),
    bad: "在庫より多い",
  },
  count: {
    ask: (i) => `棚で数えた数`,
    go: "在庫数を直す",
    after: "直した後",
    to: (i, v) => v,
    ok: (i, v) => v !== have(i),
    bad: "今の数と同じ",
  },
  price: {
    ask: (i) => `新しい売価`,
    go: "売価を変える",
    after: "新しい売価",
    to: (i, v) => v,
    ok: (i, v) => v > 0 && v !== i.price,
    bad: "今と同じか0円",
  },
};
export const ready = () => S.job && S.job.v !== null && jobs[S.job.type].ok(S.pick, S.job.v);
// 相手が何種類かあるときは、増えた分だけ打つ。空の欄は増やさない
export const splitOk = () =>
  S.split.n > 0 &&
  S.split.n <= have(S.pick) &&
  S.split.to.some((t) => t.n > 0) &&
  S.split.to.every((t) => !t.bad && !(t.n >= 1e4));
export const cutrow = (k, n, i, word, label) =>
  `<div class="cutrow">${stepper(`<input data-cut="${k}" data-u="${i.unit}" inputmode="decimal" value="${n ?? ""}" aria-label="${label}">`)}<span>${i.unit}${word}</span></div>`;
export const splitPane = (i) =>
  `<div class="ask cuts">${cutrow("n", S.split.n, i, "をばらして", "ばらす数")}${S.split.to.map((t, k) => `<p class="got"><span><b>${t.i.name}</b>を</span></p>${cutrow(k, t.n, t.i, "増やす", `${t.i.name}の増える数`)}`).join("")}${btn("cutedit", "増える商品を変える", "undo")}${btn("cutstop", "やめる", "undo")}</div>`;
// 前にばらしたときの数を先に入れておく。ばらす数を変えると、まだ直していない数は同じ割合で動く
export const cutto = (t, v) => {
  const n = R2((v || 0) * t.per);
  t.n = n > 0 && (t.i.unit === "m" || Number.isInteger(n)) ? n : null;
};
export function cutstart(i) {
  const m = i.moves.find((x) => x.n < 0 && x.ms?.[0][0] === i),
    n = m && -m.n <= have(i) ? -m.n : 1;
  return {
    n,
    to: partsOf(i).map((x) => {
      const y = m?.ms.find(([z]) => z === x)?.[1],
        t = { i: x, n: null };
      if (y) {
        t.per = y.n / -m.n;
        cutto(t, n);
      }
      return t;
    }),
  };
}
export const cutscale = (v) =>
  S.split.to.forEach((t, k) => {
    if (!t.per) return;
    cutto(t, v);
    $("gpane").querySelector(`[data-cut="${k}"]`).value = t.n ?? "";
  });
export function cutrun() {
  const i = S.pick,
    ms = [],
    go = (x, n) => {
      const m = { w: "今日 ばらした", n, ms };
      ms.push([x, m]);
      moveStock(x, m);
    };
  go(i, -S.split.n);
  S.split.to.filter((t) => t.n > 0).forEach((t) => go(t.i, t.n));
  S.said = `${i.name}を${S.split.n}${i.unit}ばらしました。`;
  S.split = null;
  S.back = { item: i, run: () => unmove(ms) };
}
export function big() {
  if (S.split)
    return `${splitOk() ? pair(have(S.pick), R2(have(S.pick) - S.split.n), "今の在庫", "ばらした後") : have(S.pick)}<small>${S.pick.unit}</small>`;
  const price = S.job?.type === "price",
    now = price ? S.pick.price : have(S.pick);
  return `${ready() ? pair(now, jobs[S.job.type].to(S.pick, S.job.v), price ? "今の売価" : "今の在庫", jobs[S.job.type].after) : now}<small>${price ? "円" : S.pick.unit}</small>`;
}
export function serPane() {
  const v = all()
      .filter((i) => serKey(i) === S.ser && goneOk(i, $("ngone").value))
      .sort(
        (a, b) =>
          (a.size || "").localeCompare(b.size || "", "ja", { numeric: true }) ||
          (a.color || "").localeCompare(b.color || "", "ja", { numeric: true }),
      ),
    i = v[0];
  $("gpane").innerHTML =
    `<h2 tabindex="-1">${serName(i)}</h2><p class="quiet">${i.supplier}、${v.length}${i.color ? "色" : "つの大きさ"}</p><p class="label">店の在庫の合計</p><p class="big">${v.reduce((n, x) => n + have(x), 0)}<small>${i.unit}</small></p><div class="mates">${v.map((x) => `<button type="button" data-act="mate" data-name="${x.name}"><span>${x.color || x.size}</span><b>${have(x)}</b></button>`).join("")}</div>`;
}
// 直した数が入ったかをその場で見られるよう、新しい2件だけを在庫の数のすぐ下に出す。続きは履歴で見る
export const recent = (i) => {
  const v = events()
    .filter((e) => e.i === i)
    .slice(0, 2);
  return `<div class="mv"><h3>最近の動き</h3><button type="button" class="tlink2" data-go="hist" data-name="${i.name}">在庫の履歴を見る</button></div>${v.length ? `<dl class="slim">${v.map((e) => `<div><dt>${e.day === "12月22日" ? "今日" : e.day} ${e.kind}</dt><dd>${sign(e.n)}</dd></div>`).join("")}</dl>` : ""}`;
};
export function gpane() {
  if (S.ser && !S.adding) {
    serPane();
    return;
  }
  const i = S.pick;
  if (S.adding || !i) {
    $("gpane").innerHTML =
      `<h2 tabindex="-1">商品を登録</h2><div class="ways"><button class="big1" data-go="regist"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 12V4h8l10 10-8 8z"/><circle cx="7.5" cy="8.5" r="1.3"/></svg><span>1つずつ登録<small>ふだんはこちら</small></span></button><button class="mid" data-go="bulk"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 5h18v14H3zM3 10h18M3 14.5h18M9 5v14"/></svg><span>まとめて登録<small>表に打つ、貼り付ける</small></span></button><button class="link" data-go="file">CSVから取り込む</button></div>`;
    return;
  }
  $("gpane").innerHTML =
    `<h2 tabindex="-1">${i.name}${i.gone ? `<span class="gone">廃番</span>` : ""}${i.sale ? `<span class="gone">処分価格</span>` : ""}</h2><p class="quiet">${i.supplier} ${i.code}</p><p class="label">${S.job?.type === "price" ? "売価" : "店の在庫"}</p><p class="big ${S.job?.type === "price" ? "yen" : ""}">${big()}</p>` +
    (S.split
      ? splitPane(i)
      : S.job
        ? ask(
            jobs[S.job.type].ask(i),
            S.job.type === "price"
              ? `<label><input data-job inputmode="numeric" aria-label="${jobs[S.job.type].ask(i)}"> 円</label>`
              : `<div>${stepper(`<input data-job data-u="${i.unit}" inputmode="decimal" value="${S.job.type === "count" ? have(i) : ""}" aria-label="${jobs[S.job.type].ask(i)}">`)}</div>`,
            btn("stop", "やめる", "undo"),
          )
        : noteEdit
          ? `<div class="ask"><strong style="font-size:22px">備考</strong><input class="text" data-note value="${esc(i.note ?? "")}" autocomplete="off" aria-label="備考">${btn("noteok", "この備考にする", "main")}${btn("noteno", "やめる", "undo")}</div>`
          : lowEdit
            ? lowPane(i)
            : recent(i) +
              slim2([
                [i.unit === "m" ? "1mの売価" : "売価", `${i.price}円`],
                ...regRow(i),
                ["原価", `${i.cost}円${i.once ? "（今回だけ）" : ""}`],
                ...(i.once ? [["いつもの原価", `${i.once.cost}円`]] : []),
                ...(i.gone || i.sale ? [] : [["知らせる数", ruleText(i)]]),
                ...(coming(i) ? [["次の入荷", "仕入れの途中"]] : []),
                ["問屋", houseOf(i.supplier) || "直接"],
                [inst(i.no) ? "店内コード" : "JAN", `<span class="jan">${i.no}</span>`],
                ...(i.note ? [["備考", esc(i.note)]] : []),
              ]) +
              (i.tagWait
                ? `<div class="ask"><strong>値札を <span style="margin-left:6px">${mark(`${i.price}円に替える`)}</span></strong>${btn("tagged", "替えた", "main")}</div>`
                : "") +
              (onceDue(i)
                ? ask(
                    "原価を戻しますか",
                    btn("oncego", `いつもの${i.once.cost}円に戻す`, "main"),
                    btn("oncekeep", `${i.cost}円のままにする`, "sub2"),
                  )
                : "") +
              (i.clash
                ? ask(
                    "レジと値段が違う",
                    btn("useapp", `アプリの${i.price}円にする`),
                    btn("usereg", `レジの${i.clash}円にする`),
                  )
                : "") +
              (S.back?.item === i
                ? `<p class="ask bare">${btn("back", "今の変更を取り消す", "undo")}</p>`
                : "") +
              `<div class="tiles">${tile("price", "売価を変える", ICO.price)}${tile("count", "在庫数を直す", ICO.count)}${tile("loss", "廃棄・破損", ICO.loss)}</div><div class="menu">${have(i) > 0 && partsOf(i).length ? more1("cut", `ばらして${partsOf(i).length > 1 ? "別の商品" : partsOf(i)[0].name}にする`) : ""}${more1("edit", "登録の内容を直す")}${i.gone || i.sale ? "" : more1("lowedit", "知らせる数を変える")}${more1("noteedit", i.note ? "備考を直す" : "備考を書く")}</div><div class="menu">${sw("sale", "処分価格", i.sale)}${sw("gone", "廃番", i.gone)}</div>`);
}
export function gfoot(): void {
  if (S.split) {
    const ok = splitOk();
    $("ggo").hidden = !ok;
    $("ggo").textContent = "この数でばらす";
    $("gwill").innerHTML = ok
      ? `<b>−${S.split.n}${S.pick.unit}</b>${S.split.to
          .filter((t) => t.n > 0)
          .map((t) => `${t.i.name} ＋${t.n}${t.i.unit}`)
          .join("、")}`
      : "";
    return;
  }
  const r = ready();
  $("ggo").hidden = !r;
  if (r) {
    const d = R2(
      jobs[S.job.type].to(S.pick, S.job.v) - (S.job.type === "price" ? S.pick.price : have(S.pick)),
    );
    $("ggo").textContent = jobs[S.job.type].go;
    $("gwill").innerHTML =
      `<b>${d > 0 ? "＋" : "−"}${Math.abs(d)}${S.job.type === "price" ? "円" : S.pick.unit === "m" ? "m" : "点"}</b>${S.pick.name}`;
  } else if ($("ntag").value === "yet" && !S.nshow && !S.adding && shown().length) {
    $("ggo").hidden = false;
    $("ggo").textContent = "全部の値札を替えた";
    $("gwill").innerHTML = `<b>${shown().length}商品</b>の値札`;
  } else
    $("gwill").textContent =
      S.said || `${shown().length}商品${hidden() ? `、ほかに廃番${hidden()}` : ""}`;
}
export const NARROW = [
  "nhouse",
  "nmaker",
  "ndept",
  "nstock",
  "nsold",
  "ngone",
  "ntag",
  "nsale",
  "nmin",
  "nmax",
];
export const NAMES = ["問屋", "メーカー", "部門", "在庫", "売れ方", "", "", "", "", ""];
export const sortBy = () => $("gsort").value;
S.nshow = false;
export const goneOk = (i, g) => g === "all" || !!i.gone === (g === "only");
export const orderTo = (i) =>
  houseOf(i.supplier) || (i.supplier ? `${i.supplier}（直接）` : "仕入れ先なし");
export function shown(g: string = $("ngone").value): Item[] {
  const [h, m, d, k, n, , t, sale, min, max] = NARROW.map((id) => $(id).value.trim()),
    f = found().filter(
      (i) =>
        goneOk(i, g) &&
        (!h || (houseOf(i.supplier) || "直接") === h) &&
        (!m || plain(i.supplier).includes(plain(m))) &&
        (!d || deptName(i) === d) &&
        (!k || (k === "low" ? few(i) : have(i) === 0)) &&
        (!n || pace(i) === 0) &&
        (!t || i.tagWait) &&
        (!sale || !!i.sale === (sale === "only")) &&
        (!digits(min) || i.price >= +digits(min)) &&
        (!digits(max) || i.price <= +digits(max)),
    );
  if (sortBy() === "house")
    return f.sort(
      (a, b) =>
        !houseOf(a.supplier) - !houseOf(b.supplier) ||
        orderTo(a).localeCompare(orderTo(b), "ja") ||
        have(a) - have(b) ||
        pace(b) - pace(a),
    );
  return sortBy() === "low" ? f.sort((a, b) => have(a) - have(b) || pace(b) - pace(a)) : f;
}
export const hidden = () => ($("ngone").value ? 0 : shown("only").length);
export function narrow(): void {
  const v = all(),
    one = (list) => [...new Set(list)].filter(Boolean),
    set = (id, list) => {
      const now = $(id).value;
      $(id).innerHTML =
        `<option value="">すべて</option>` +
        one(list)
          .map((n) => `<option>${n}</option>`)
          .join("");
      $(id).value = list.includes(now) ? now : "";
    };
  set(
    "nhouse",
    v.map((i) => houseOf(i.supplier) || "直接"),
  );
  set("ndept", v.map(deptName));
  $("nmakers").innerHTML = one(v.map((i) => i.supplier))
    .map((n) => `<option value="${n}"></option>`)
    .join("");
  NARROW.forEach((id) => $(id).classList.toggle("on", !!$(id).value.trim()));
  const text = (id) =>
      id === "nmin"
        ? `${+digits($(id).value)}円から`
        : id === "nmax"
          ? `${+digits($(id).value)}円まで`
          : id === "nmaker"
            ? $(id).value.trim().replace(/[<&"]/g, "")
            : $(id).options[$(id).selectedIndex].textContent,
    on = NARROW.filter((id) => $(id).value.trim());
  $("nchips").innerHTML =
    on
      .map((id) => {
        const t = `${NAMES[NARROW.indexOf(id)] ? `${NAMES[NARROW.indexOf(id)]}：` : ""}${text(id)}`;
        return `<button type="button" data-off="${id}" aria-label="${t}をやめる">${t}　×</button>`;
      })
      .join("") +
    (on.length > 1 ? `<button type="button" class="undo" data-off="all">全部やめる</button>` : "") +
    (sortBy() === "name" ? "" : `<span>並び：${text("gsort")}</span>`);
  $("nchips").hidden = !$("nchips").innerHTML;
  $("nopen").setAttribute("aria-pressed", S.nshow);
  $("npane").hidden = !S.nshow;
  $("gpane").hidden = S.nshow;
}
export const nset = (on) => {
  S.nshow = on;
  gpaint();
  (on ? $("npane") : $("gpane")).querySelector("h2")?.focus();
};
export const wide = (): void => {
  NARROW.forEach((id) => {
    $(id).value = "";
  });
  $("q").value = "";
};
export const gpaneFocus = (a) => $("gpane").querySelector(`[data-act=${a}]`).focus();
S.ser = null;
export function foldRows() {
  const seen = new Map();
  shown().forEach((i) => {
    const k = serKey(i);
    seen.set(k, [...(seen.get(k) ?? []), i]);
  });
  return [...seen.values()];
}
export function glist() {
  narrow();
  if (sortBy() === "fold" && !$("q").value.trim()) {
    $("list").innerHTML = foldRows()
      .map((v) => {
        const i = v[0],
          one = v.length === 1,
          low = v.filter(few).length,
          p = v.map((x) => x.price),
          tags = v.filter((x) => x.tagWait).length;
        return `<tr class="end ${S.ser ? (serKey(i) === S.ser ? "cur" : "") : v.includes(S.pick) ? "cur" : ""}" ${one ? `data-name="${i.name}"` : `data-ser="${serKey(i)}"`}><td class="kind" style="font-weight:700"><button class="pick" style="font-weight:700">${i.group}</button></td><td style="font-size:20px">${i.color || one ? i.size : `${v.length}つ`}</td><td style="font-size:20px">${one ? i.color : i.color ? `${v.length}色` : ""}</td><td class="wide">${i.supplier}</td><td class="wide"></td><td class="num stock">${R2(v.reduce((n, x) => n + have(x), 0))}<small class="u">${i.unit}</small></td><td class="num">${Math.min(...p) === Math.max(...p) ? "" : "〜"}${Math.max(...p)}円</td><td class="word ${tags ? "" : "quiet"}">${tags ? mark("値札がまだ") : low ? (one ? "少ない" : `${low}つ少ない`) : ""}</td></tr>`;
      })
      .join("");
    return;
  }
  const rows = shown(),
    byHouse = sortBy() === "house",
    flat = byHouse || sortBy() === "low";
  $("list").innerHTML =
    rows
      .map((i, k) => {
        const first = flat || rows[k - 1]?.group !== i.group,
          size = flat ? 1 : rows.filter((x) => x.group === i.group).length;
        const head =
          byHouse && (!k || orderTo(rows[k - 1]) !== orderTo(i))
            ? `<tr class="part"><td colspan="6">${orderTo(i)}　${rows.filter((x) => orderTo(x) === orderTo(i)).length}商品</td><td class="wide"></td><td class="wide"></td></tr>`
            : "";
        return (
          head +
          `<tr data-name="${i.name}" class="${flat || rows[k + 1]?.group !== i.group ? "end" : ""} ${i === S.pick ? "cur" : ""}">
    ${first ? `<th scope="rowgroup" rowspan="${size}">${i.group}${byHouse && i.code ? `<small class="hit">${i.code}</small>` : ""}</th>` : ""}
    <td class="kind">${i.size || !i.color ? `<button class="pick">${i.size ? words1(i.size) : "—"}</button>` : ""}</td><td style="font-size:20px">${i.size || !i.color ? i.color : `<button class="pick">${i.color}</button>`}${noteHit(i)}</td><td class="wide">${i.supplier}</td><td class="wide jan" style="font-size:16px">${inst(i.no) ? "—" : i.no}</td><td class="num stock">${have(i)}<small class="u">${i.unit}</small></td><td class="num">${i.price}円</td>
    <td class="word ${i.tagWait ? "" : "quiet"}">${i.tagWait ? mark("値札がまだ") : i.clash ? mark("レジと違う") : stateTag(i)}</td></tr>`
        );
      })
      .join("") ||
    `<tr><td colspan="6">${all().length ? "見つかりません。" : "まだ商品がありません。"}${hidden() ? `<button type="button" class="backl" data-seegone="1" style="display:inline;padding:0 12px">廃番の${hidden()}商品を見る</button>` : ""}</td></tr>`;
}
export const noteHit = (i) => {
  const w = plain($("q").value).split(/\s+/).filter(Boolean);
  return i.note && w.some((x) => !plain(`${i.name} ${i.no} ${i.code ?? ""}`).includes(x))
    ? `<small class="hit">備考　${esc(i.note)}</small>`
    : "";
};
export const stateTag = (i) =>
  unsent(i)
    ? "レジにまだ"
    : i.gone
      ? "廃番"
      : coming(i) && (have(i) <= 0 || few(i))
        ? "仕入れの途中"
        : have(i) <= 0
          ? `<span class="out">在庫なし</span>`
          : i.sale
            ? "処分価格"
            : few(i)
              ? "少ない"
              : "";
export let lowEdit = false;
export let noteEdit = false;
export const lowPane = (i) =>
  `<div class="ask"><strong style="font-size:22px">在庫がこの数以下で知らせる</strong>${stepper(`<input data-lown inputmode="numeric" value="${Math.max(0, lowLine(i))}" aria-label="この数以下で知らせる">`)}${btn("lowone", "この数で知らせる", "main")}${mates(i).length > 1 ? btn("lowname", `仲間の${mates(i).length}商品も同じに`, "sub2") : ""}<div class="two">${btn("lowauto", "おまかせ", "sub2")}${btn("lowoff", "知らせない", "sub2")}</div><p class="quiet" style="margin-top:10px">おまかせは、この3か月に売れた${pace(i)}${i.unit}から見積もります。</p>${btn("lowstop", "やめる", "undo")}</div>`;
export const gpaint = (): void => {
  flush();
  glist();
  gpane();
  gfoot();
  crumbs();
};
export const choose = (i: Item): void => {
  if (i !== S.pick) S.back = null;
  S.pick = i;
  S.job = S.split = null;
  S.ser = null;
  S.adding = lowEdit = noteEdit = false;
  gpaint();
};
export const refind = (): void => {
  S.ser = null;
  S.said = "";
  const f = shown();
  if (f.length && !f.includes(S.pick)) choose(f[0]);
  else gpaint();
};

/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement): void {
  wide();
  if (t.id === "lowall") $("nstock").value = "low";
  $("gsort").value = t.id === "lowall" ? "house" : "name";
  S.said = "";
  S.nshow = false;
  if (t.dataset.tags) $("ntag").value = t.dataset.tags;
  const n = t.dataset.name;
  if (n && prod(n)?.gone) $("ngone").value = "all";
  if (n) choose(all().find((i) => i.name === n));
  else {
    S.adding = !!t.dataset.add;
    S.job = S.split = null;
    S.ser = null;
    if (!shown().includes(S.pick)) S.pick = shown()[0] ?? S.pick;
    gpaint();
  }
  (S.adding ? $("gpane").querySelector("button") : $("q")).focus();
}

/** 廃番も一覧に出す */
export const showGone = (): void => {
  $("ngone").value = "all";
};
/** 探す言葉を入れ替える */
export const setFind = (v: string): void => {
  $("q").value = v;
};

export function init() {
  $("more").addEventListener("click", () => {
    S.adding = true;
    S.nshow = false;
    narrow();
    crumbs();
    S.job = S.split = null;
    gpane();
    gfoot();
    $("gpane").querySelector("button").focus();
  });
  $("todo").addEventListener("click", (e) => {
    const n = e.target.dataset.once;
    if (!n) return;
    if (n === "undo") {
      saveItem(S.onceBack.i, S.onceBack.was);
      S.onceBack = null;
    } else {
      const i = prod(n);
      S.onceBack = { i, was: onceReset(i) };
    }
    summary();
    $("todo").querySelector("[data-once]")?.focus();
  });
  $("q").addEventListener("input", () => refind());
  $("q").addEventListener("keydown", (e) => {
    if (e.isComposing) return;
    const f = shown(),
      k = f.indexOf(S.pick),
      step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (step && f[k + step]) {
      e.preventDefault();
      choose(f[k + step]);
      document.querySelector("#list .cur")?.scrollIntoView?.({ block: "nearest" });
    }
    if (e.key === "Enter") {
      e.preventDefault();
      if (f.length) {
        choose(f.includes(S.pick) ? S.pick : f[0]);
        $("q").select();
      }
    }
  });
  for (const id of [...NARROW, "gsort"])
    $(id).addEventListener(["nmaker", "nmin", "nmax"].includes(id) ? "input" : "change", refind);
  $("nopen").addEventListener("click", () => nset(!S.nshow));
  $("nclose").addEventListener("click", () => nset(false));
  $("nchips").addEventListener("click", (e) => {
    const id = e.target.dataset.off;
    if (!id) return;
    (id === "all" ? NARROW : [id]).forEach((x) => {
      $(x).value = "";
    });
    refind();
    $("q").focus();
  });
  $("list").addEventListener("click", (e) => {
    if (e.target.dataset.seegone) {
      $("ngone").value = "all";
      refind();
      return;
    }
    S.nshow = false;
    const k = e.target.closest("tr")?.dataset.ser;
    if (k) {
      S.ser = k;
      S.adding = lowEdit = false;
      S.job = null;
      gpaint();
      $("gpane").querySelector("h2").focus();
      return;
    }
    const n = e.target.closest("tr")?.dataset.name;
    if (n && !e.target.closest("th")) {
      choose(all().find((i) => i.name === n));
      $("gpane").querySelector("h2").focus();
    }
  });
  $("gpane").addEventListener("input", (e) => {
    if ("lown" in e.target.dataset || "note" in e.target.dataset) {
      err(e.target, "");
      return;
    }
    if ("cut" in e.target.dataset) {
      const k = e.target.dataset.cut,
        v = amount(e.target.value, e.target.dataset.u);
      (k === "n" ? S.split : S.split.to[+k]).n = v;
      if (k === "n") cutscale(v);
      else {
        delete S.split.to[+k].per;
        S.split.to[+k].bad = v === null && e.target.value.trim() !== "";
      }
      $("gpane").querySelector(".big").innerHTML = big();
      err(
        e.target,
        k === "n" && v > have(S.pick)
          ? "在庫より多い"
          : v >= 1e4
            ? "数が大きすぎる"
            : v === null && e.target.value.trim()
              ? "数を打つ"
              : "",
      );
      gfoot();
      return;
    }
    S.job.v =
      S.job.type === "price"
        ? digits(e.target.value)
          ? +digits(e.target.value)
          : null
        : amount(e.target.value, S.pick.unit);
    $("gpane").querySelector(".big").innerHTML = big();
    err(e.target, S.job.v !== null && !ready() ? jobs[S.job.type].bad : "");
    gfoot();
  });
  $("gpane").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing && e.target.tagName === "INPUT") {
      e.preventDefault();
      if ("cut" in e.target.dataset) {
        (splitOk()
          ? $("ggo")
          : ([...$("gpane").querySelectorAll("[data-cut]")].find((b) => !b.value) ?? e.target)
        ).focus();
        return;
      }
      if ("note" in e.target.dataset) {
        gpaneFocus("noteok");
        return;
      }
      if ("lown" in e.target.dataset) {
        $("gpane").querySelector("[data-act=lowone]").focus();
        return;
      }
      if (ready()) $("ggo").focus();
      else if (S.job.v === null) err(e.target, "数を打つ");
    }
  });
  $("gpane").addEventListener("click", (e) => {
    const act = e.target.dataset.act;
    if (!act) return;
    if (act === "mate") {
      choose(all().find((i) => i.name === e.target.dataset.name));
      $("gpane").querySelector("h2").focus();
      return;
    }
    if (act === "cutedit") {
      S.split = null;
      openEdit(S.pick);
      S.rparton = true;
      rpaint();
      $("rpane").querySelector("[data-pf]").focus();
      return;
    }
    if (act === "cut") {
      S.split = cutstart(S.pick);
      S.job = null;
    } else if (act === "cutstop") S.split = null;
    else if (act === "lowedit") lowEdit = true;
    else if (act.startsWith("low")) {
      if (act === "lowone" || act === "lowname") {
        const box = $("gpane").querySelector("[data-lown]"),
          v = digits(box.value);
        if (!v || v.length > 4) {
          err(box, v ? "数が大きすぎる" : "数を打つ");
          return;
        }
        (act === "lowone" ? [S.pick] : mates(S.pick)).forEach((x) => saveItem(x, { limit: +v }));
        S.said = `${act === "lowone" ? S.pick.name : serName(S.pick)}は、${+v}${S.pick.unit}以下で知らせます。`;
      }
      if (act === "lowauto") {
        saveItem(S.pick, { limit: "pace" });
        S.said = `${S.pick.name}は、売れ方から見積もって知らせます。`;
      }
      if (act === "lowoff") {
        saveItem(S.pick, { limit: null });
        S.said = `${S.pick.name}は、知らせません。`;
      }
      lowEdit = false;
    } else if (act === "sale") {
      saveItem(S.pick, { sale: !S.pick.sale });
      S.said = S.pick.sale
        ? `${S.pick.name}を処分価格にしました。`
        : `${S.pick.name}の処分価格をやめました。`;
      if (S.pick.sale) {
        gpaint();
        paint();
        gpaneFocus("price");
        return;
      }
    } else if (act === "edit") {
      openEdit(S.pick);
      return;
    } else if (act === "noteedit") noteEdit = true;
    else if (act === "noteno") noteEdit = false;
    else if (act === "noteok") {
      saveItem(S.pick, { note: $("gpane").querySelector("[data-note]").value.trim() });
      noteEdit = false;
      S.said = "備考を直しました。";
    } else if (act === "gone") {
      saveItem(S.pick, { gone: !S.pick.gone });
      S.said = S.pick.gone
        ? `${S.pick.name}を廃番にしました。`
        : `${S.pick.name}の廃番をやめました。`;
    } else if (jobs[act]) S.job = { type: act, v: null };
    else if (act === "stop") S.job = null;
    else if (act === "tagged") {
      saveItem(S.pick, { tagWait: false });
      S.said = `${S.pick.name}の値札を替えました。${S.pick.clash ? "" : sentText(S.pick)}`;
      S.back = null;
    } else if (act === "oncego") {
      const i = S.pick,
        was = onceReset(i);
      S.back = { item: i, run: () => saveItem(i, was) };
      S.said = `${i.name}の原価を${i.cost}円に戻しました。`;
    } else if (act === "oncekeep") {
      saveItem(S.pick, { once: null });
      S.said = `${S.pick.name}の原価は、${S.pick.cost}円のままです。`;
    } else if (act === "useapp") {
      settleClash(S.pick, false);
      S.said = S.pick.tagWait ? "" : sentText(S.pick);
    } else if (act === "usereg") {
      settleClash(S.pick, true);
      S.said = `${S.pick.name}を${S.pick.price}円にしました。`;
    } else if (act === "back") {
      S.back.run();
      S.back = null;
      S.said = "取り消しました。";
    }
    gpaint();
    paint();
    (
      $("gpane").querySelector("[data-job], [data-note], [data-cut]") ??
      $("gpane").querySelector("h2")
    ).focus();
  });
  $("ggo").addEventListener("click", () => {
    if (S.split) {
      cutrun();
      gpaint();
      paint();
      $("gpane").querySelector("h2").focus();
      return;
    }
    if (!ready()) {
      const v = shown();
      v.forEach((i) => saveItem(i, { tagWait: false }));
      $("ntag").value = "";
      refind();
      S.said = `${v.length}商品の値札を替えました。${sentText()}`;
      gfoot();
      summary();
      $("gpane").querySelector("h2").focus();
      return;
    }
    const i = S.pick,
      v = S.job.v,
      was = { base: i.base, price: i.price, tagWait: i.tagWait, moves: i.moves };
    if (S.job.type === "price") {
      saveItem(i, { price: v, tagWait: true });
      S.said = `${i.name}を${v}円にしました。値札がまだです。`;
    } else {
      const d = R2(jobs[S.job.type].to(i, v) - have(i));
      moveStock(i, { w: S.job.type === "loss" ? "今日 廃棄・破損" : "今日 数を直した", n: d });
      S.said = `${i.name}は、${have(i)}${i.unit}になりました。`;
    }
    S.back = { item: i, run: () => saveItem(i, was) };
    S.job = null;
    gpaint();
    paint();
    $("gpane").querySelector("h2").focus();
  });
}
