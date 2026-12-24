// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import type { Item } from "../data/types";
import { deliveries } from "../data/box";
import {
  addDept,
  deptLimit,
  DEPTS,
  reg,
  removeDept,
  removeTax,
  saveLimit,
  saveReg,
  saveTax,
  TAX,
} from "../data/config";
import { all, depts, saveItem } from "../data/goods";
import { bills } from "../data/sales";
import { digits, have, plain } from "../shared";
import { S, SCENE } from "../state";
import { $, btn, err, LINKGO, pace, slim2, stepper } from "./base";
import { pending, unsent } from "./box";
import { summary } from "./home";
import { lrest, makeLinks } from "./link";
import { deptOptions } from "./regist";
import { goTo, regTry } from "./shell";

export const TODAY = "2026-12-22";
export const rateAt = (day: string): number => TAX.filter((x) => x[0] <= day).at(-1)[1];
export const taxOf = (d: string, day: string = TODAY): number => rateAt(day);
// 在庫の知らせ: "pace" は売れ方から、数はその数以下、null は知らせない。商品に決めてあればそれ、なければ部門の決まり。
export const deptOf = (d) => (d in deptLimit ? deptLimit[d] : "pace");
export const ruleOf = (i) =>
  i.limit !== undefined ? i.limit : deptOf(depts[i.group.split(" ")[0]]);
// 売れて残り1つになったら知らせる。よく売れる商品（3か月に6つ以上）は、2週間ぶんとゆとりを切ったら知らせる。売れていない商品は出さない。
export const lowAt = (i) => {
  const t = (pace(i) / 90) * 14;
  return pace(i) >= 6 ? Math.ceil(t + Math.sqrt(t)) : 1;
};
// 自分で打った数がいちばん強い。なければ部門の決まり、それもなければ売れ方から見積もる。
export const lowLine = (i: Item): number => {
  const r = ruleOf(i);
  return r === null ? -1 : r !== "pace" ? r : pace(i) > 0 ? lowAt(i) : -1;
};
export const coming = (i: Item): boolean =>
  deliveries.some((d) => d.lines.some((l) => l.i === i && pending(l) > 0));
export const few = (i: Item): boolean => !i.gone && !i.sale && have(i) <= lowLine(i);
export const isLow = (i: Item): boolean => few(i) && !coming(i);
export const ruleText = (i: Item): string => {
  const r = ruleOf(i);
  return r === null
    ? "知らせない"
    : lowLine(i) < 0
      ? "売れてから"
      : `${lowLine(i)}${i.unit}以下${r === "pace" ? "（おまかせ）" : ""}`;
};
// ここから「設定」の画面。1か所で変えると、使っている所が全部変わる。前の記録は変えない。
S.cpick = "low";
S.cdept = "";
S.csaid = "";
export const jday = (t) => {
  const [y, m, d] = t.split("-").map(Number);
  return `${y}年${m}月${d}日`;
};
export const inDept = (d) => all().filter((i) => depts[i.group.split(" ")[0]] === d);
export const future = () => TAX.filter((x) => x[0] > TODAY);
export const limitText = (d) => {
  const r = deptOf(d);
  return r === null ? "知らせない" : r === "pace" ? "おまかせ" : `${r}以下で知らせる`;
};
export const cicon = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
export const SIZES = [
  ["l", "大きい", 76, 18],
  ["m", "ふつう", 57, 18],
  ["s", "小さい", 51, 16],
];
export const CONF = {
  size: {
    sec: "見た目",
    t: "文字の大きさ",
    s: () =>
      `画面の字と数字の大きさです。今は「${SIZES.find((x) => x[0] === document.body.dataset.size)[1]}」`,
    i: '<path d="M3 19 9 5l6 14M5 14h8M15 19l3-8 3 8M16 17h4"/>',
  },
  low: {
    sec: "商品",
    t: "在庫が少ないときの知らせ",
    s: () =>
      `ホームに出すかを、部門ごとに決めます。今は${all().filter(isLow).length}商品が出ています`,
    i: '<path d="M6 16V11a6 6 0 0 1 12 0v5l2 2H4zM10 21h4"/>',
  },
  dept: {
    sec: "商品",
    t: "部門",
    s: () => `売上と日報を分ける種類です。今は${DEPTS.length}部門`,
    i: '<path d="M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z"/>',
  },
  reg: {
    sec: "レジ",
    t: "レジとのつながり",
    s: () =>
      ({
        on: `つながっています。${reg.at}まで受け取りました`,
        off: `つながりません。${reg.at}までの売上を出しています`,
        expired: `つなぎ直しが要ります。${reg.at}までの売上を出しています`,
        new: "まだつないでいません",
        check: "どの店につなぐかを確かめています",
      })[reg.state],
    i: '<path d="M4 13h16v7H4zM7 13V5h10v8M10 9h4"/>',
  },
  tax: {
    sec: "日報",
    t: "消費税の率",
    s: () =>
      `今は${rateAt(TODAY)}%。${future().length ? `${jday(future()[0][0])}から${future()[0][1]}%になります` : "変わる日が決まったら、先に入れておけます"}`,
    i: '<path d="M6 18 18 6"/><circle cx="7.5" cy="7.5" r="2.5"/><circle cx="16.5" cy="16.5" r="2.5"/>',
  },
  demo: {
    sec: "見本",
    t: "見本の場面",
    s: () => "ふだん見ない場面を出します",
    i: '<path d="M4 5h16v11H4zM9 20h6M12 16v4"/>',
  },
};
export const demos = (...v) => v.map(([a, t]) => btn(a, `見本：${t}`, "undo")).join("");
export function regPane(head) {
  const wait = all().some(unsent)
      ? [["届いていない売価", `${all().filter(unsent).length}商品`]]
      : [],
    rows = [["最後に受け取った", reg.at], ["今日の会計", `${bills.length}件`], ...wait];
  if (reg.state === "new")
    return (
      head("Squareにつなぐ", "売上を受け取り、商品と売価を送ります。") +
      `<div class="ask">${btn("reglogin", "Squareにログインする", "main")}${demos(["regon", "つながったとき"])}</div>`
    );
  if (reg.state === "check")
    return (
      head(
        "この店につなぎますか",
        reg.from === "new" ? "ほかの店の売上が混ざらないように確かめます。" : "前と同じ店です。",
      ) +
      slim2([
        ["事業者", "見本の手芸店"],
        ["店舗", "本店"],
        ["使い道", "本番"],
      ]) +
      `<div class="ask">${btn("regyes", "この店につなぐ", "main")}${btn("regno", "ちがう店です", "sub2")}</div>`
    );
  if (reg.state === "expired")
    return (
      head("レジとのつながり", `<span class="ng">つなぎ直しが必要です。</span>`) +
      slim2(rows) +
      `<p style="margin-top:14px">商品や仕入れは、そのまま使えます。</p><div class="ask">${btn("reglogin", "Squareにログインする", "main")}${demos(["regon", "つながったとき"])}</div>`
    );
  return (
    head(
      "レジとのつながり",
      reg.ok ? "売上は自動で受け取ります。" : `<span class="ng">レジとつながりません。</span>`,
    ) +
    slim2(rows) +
    (reg.ok ? "" : `<p style="margin-top:14px">レジに送り残しがあるかは、レジで確かめます。</p>`) +
    `<div class="ask">${btn("regtry", reg.ok ? "今すぐ受け取る" : "もう一度つなぐ", "main")}${lrest() ? btn("reglinks", `レジの商品と合わせる（あと${lrest()}）`, "sub2") : ""}${reg.ok ? demos(["regoff", "つながらないとき"], ["regexp", "期限が切れたとき"], ["regnew", "初めてつなぐとき"]) : demos(["regon", "つながったとき"])}</div>`
  );
}
export function cpaint(): void {
  const words = plain($("cq").value),
    hit = Object.entries(CONF).filter(([, c]) => plain(`${c.t} ${c.s()} ${c.sec}`).includes(words));
  $("clist").innerHTML =
    hit
      .map(
        ([k, c], n) =>
          `${hit[n - 1]?.[1].sec !== c.sec ? `<h2>${c.sec}</h2>` : ""}<button data-c="${k}" class="${k === S.cpick ? "on" : ""}">${cicon(c.i)}<span><b>${c.t}</b><small>${c.s()}</small></span></button>`,
      )
      .join("") || "<p>見つかりません。</p>";
  const k = S.cpick,
    head = (t, lead) => `<h2 tabindex="-1">${t}</h2><p class="lead">${lead}</p>`,
    P = $("cpane");
  if (k === "size")
    P.innerHTML =
      head("文字の大きさ", "押すと、すぐに変わります。") +
      SIZES.map(
        ([v, t, n, f]) =>
          `<button type="button" class="size" data-act="csize" data-name="${v}" aria-pressed="${v === document.body.dataset.size}"><b>${t}</b><span style="font-size:${f}px">コットン糸 赤<br>店の在庫</span><em style="font-size:${n}px">12</em></button>`,
      ).join("");
  else if (k === "tax")
    P.innerHTML =
      head("消費税の率", "日報の消費税の計算に使います。") +
      `<p class="big" style="font-size:calc(60px * var(--k))">${rateAt(TODAY)}<small>%</small></p>` +
      (future().length
        ? `<dl class="slim">${future()
            .map(
              ([d, r]) =>
                `<div><dt>${jday(d)}から</dt><dd>${r}% ${btn("cdel", "消す", "tlink").replace("data-act", `data-day="${d}" data-act`)}</dd></div>`,
            )
            .join("")}</dl>`
        : "") +
      `<div class="ask"><strong style="font-size:20px">率を変える</strong><div class="row2"><label>何%<input data-rate inputmode="numeric"></label><label>いつから<input data-from type="date" min="2026-12-23"></label></div>${btn("cset", "この日から変える", "main")}<p style="margin-top:10px" class="quiet">前の売上と日報は変わりません。</p></div>`;
  else if (k === "demo")
    P.innerHTML =
      head("見本の場面", "この下絵だけのものです。") +
      [
        ["empty", "使い始めの日"],
        ["loading", "開いている途中"],
        ["broken", "データを開けないとき"],
      ]
        .filter(([v]) => v !== SCENE)
        .map(
          ([v, t]) =>
            `<button type="button" class="like" data-act="scene" data-name="${v}">${t}</button>`,
        )
        .join("") +
      `<button type="button" class="like" data-act="many">レジと違う値段が多いとき</button>` +
      (SCENE
        ? `<button type="button" class="like" data-act="scene" data-name="">ふだんの見本に戻す</button>`
        : "");
  else if (k === "reg") P.innerHTML = regPane(head);
  else if (S.cdept) {
    const n = inDept(S.cdept).length,
      v = deptOf(S.cdept);
    P.innerHTML =
      head(S.cdept, `商品 ${n}`) +
      `<div class="ask"><strong style="font-size:20px">在庫が少ないとき</strong>${[
        ["cpace", "おまかせ（売れ方から）", v === "pace"],
        ["con", "決めた数で知らせる", typeof v === "number"],
        ["coff", "知らせない", v === null],
      ]
        .map(
          ([a, t, on]) =>
            `<button type="button" data-act="${a}" aria-pressed="${on}">${t}</button>`,
        )
        .join(
          "",
        )}${v === "pace" ? `<p style="margin-top:12px" class="quiet">売れて残り1つか、よく売れる商品は2週間ぶんで出します。</p>` : ""}${typeof v === "number" ? `<p style="margin:14px 0 6px">この数以下で、ホームに出す</p>${stepper(`<input data-low inputmode="numeric" value="${v}" aria-label="この数以下で知らせる">`)}` : ""}</div>` +
      (k === "dept"
        ? `<div class="ask">${n ? `<p class="quiet">商品があるので、部門は消せません。</p>` : btn("cgone", "この部門を消す", "sub2")}</div>`
        : "") +
      `<p class="bare">${btn("cback", "部門の一覧へ", "undo")}</p>`;
  } else
    P.innerHTML =
      head(
        CONF[k].t,
        k === "low" ? "部門を押すと、知らせ方を選べます。" : "使わない部門は消せます。",
      ) +
      DEPTS.map(
        (d) =>
          `<button type="button" class="like" data-act="cone" data-name="${d}">${d}<small>${k === "low" ? limitText(d) : `商品 ${inDept(d).length}`}</small></button>`,
      ).join("") +
      (k === "dept"
        ? `<div class="ask"><input data-newd autocomplete="off" aria-label="新しい部門の名前">${btn("cadd", "部門を足す", "sub2")}</div>`
        : `<p class="quiet" style="margin-top:12px">商品の画面で決めた数があれば、そちらを使います。</p>`);
  $("cwill").textContent = S.csaid;
}

/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement): void {
  S.cpick = t.dataset.c ?? "low";
  S.csaid = S.cdept = "";
  $("cq").value = "";
  cpaint();
  $("cpane").querySelector("h2").focus();
}

export function init() {
  $("cq").addEventListener("input", cpaint);
  $("clist").addEventListener("click", (e) => {
    const k = e.target.closest("button")?.dataset.c;
    if (k) {
      S.cpick = k;
      S.cdept = S.csaid = "";
      cpaint();
      $("cpane").querySelector("h2").focus();
    }
  });
  $("cpane").addEventListener("input", (e) => {
    err(e.target, "");
    if (!("low" in e.target.dataset)) return;
    const v = digits(e.target.value);
    if (!v || v.length > 3) return;
    saveLimit(S.cdept, +v);
    summary();
    S.csaid = `${S.cdept}は、${+v}以下で知らせます。`;
    $("cwill").textContent = S.csaid;
    const sm = $("clist").querySelector("[data-c=low] small");
    if (sm) sm.textContent = CONF.low.s();
  });
  $("cpane").addEventListener("click", (e) => {
    const act = e.target.dataset.act,
      P = $("cpane");
    if (!act) return;
    if (act === "cset") {
      const r = P.querySelector("[data-rate]"),
        f = P.querySelector("[data-from]"),
        v = r.value.normalize("NFKC").trim();
      err(r, "");
      err(f, "");
      if (!/^\d{1,2}$/.test(v)) {
        err(r, "0から99の数");
        return;
      }
      if (!f.value || f.value <= TODAY) {
        err(f, "明日より後の日");
        return;
      }
      saveTax(f.value, +v);
      S.csaid = `${jday(f.value)}から${+v}%にします。売価は変えません。`;
    }
    if (act === "cdel") {
      removeTax(e.target.dataset.day);
      S.csaid = `${jday(e.target.dataset.day)}からの変更を消しました。`;
    }
    if (act === "regtry") {
      regTry();
      S.csaid = reg.ok
        ? "受け取りました。"
        : "まだつながりません。つながると、残りを自動で受け取ります。";
    }
    const to = { regon: "on", regoff: "off", regexp: "expired", regnew: "new" }[act];
    if (to) {
      saveReg({ state: to });
      S.csaid = "";
      if (to === "new") S.links = [];
    }
    if (act === "reglogin") {
      saveReg({ from: reg.state, state: "check" });
      S.csaid = "ログインは、ブラウザーで行います。（見本では省きます）";
    }
    if (act === "regno") {
      saveReg({ state: reg.from });
      S.csaid = "つないでいません。";
    }
    if (act === "regyes") {
      saveReg({ state: "on" });
      S.csaid = "つなぎました。";
      if (reg.from === "new") {
        makeLinks();
        summary();
        if (lrest()) {
          goTo(LINKGO, "in");
          return;
        }
      }
    }
    if (act === "reglinks") {
      goTo(LINKGO, "in");
      return;
    }
    if (act === "scene") {
      window.location.hash = e.target.dataset.name;
      window.location.reload();
      return;
    }
    if (act === "many") {
      all()
        .filter((i) => !i.gone && !i.clash)
        .slice(0, 5)
        .forEach((i) => saveItem(i, { clash: i.price + 20, reg: i.price + 20 }));
      summary();
      goTo(LINKGO, "in");
      return;
    }
    if (act === "csize") document.body.dataset.size = e.target.dataset.name;
    if (act === "cone") {
      S.cdept = e.target.dataset.name;
      S.csaid = "";
    }
    if (act === "cback") {
      S.cdept = S.csaid = "";
    }
    if (act === "cpace") {
      saveLimit(S.cdept, "pace");
      S.csaid = `${S.cdept}は、売れ方から知らせます。`;
    }
    if (act === "con") {
      if (typeof deptLimit[S.cdept] !== "number") saveLimit(S.cdept, 1);
      S.csaid = `${S.cdept}は、${deptLimit[S.cdept]}以下で知らせます。`;
    }
    if (act === "coff") {
      saveLimit(S.cdept, null);
      S.csaid = `${S.cdept}は、知らせません。`;
    }
    if (act === "cgone") {
      removeDept(S.cdept);
      S.csaid = `${S.cdept}を消しました。`;
      S.cdept = "";
      deptOptions();
    }
    if (act === "cadd") {
      const box = P.querySelector("[data-newd]"),
        n = box.value.normalize("NFKC").trim();
      if (!n || DEPTS.includes(n)) {
        err(box, n ? "もうあります" : "名前を打つ");
        return;
      }
      addDept(n);
      S.csaid = `${n}を足しました。`;
      deptOptions();
    }
    summary();
    cpaint();
    P.querySelector("h2").focus();
  });
}
