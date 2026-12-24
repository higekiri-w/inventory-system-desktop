// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import { deliveries, insertDelivery, removeDelivery, saveLine } from "../data/box";
import { addBackup, baks } from "../data/config";
import { everything, moveStock, saveItem, unmove } from "../data/goods";
import { settle, today } from "../data/sales";
import { forgetCount } from "../data/take";
import { dkey, R2 } from "../shared";
import { S } from "../state";
import { $, ask, btn, clock, mark, msOf, sign, slim2, told, undo } from "./base";
import { forget as forgetBox, paint } from "./box";
import { forget as forgetBulk } from "./bulk";
import { events, forget as forgetHist } from "./hist";
import { forget as forgetTake } from "./take";

S.upick = null;
S.uask = false;
S.usaid = "";
export let utime = "16時";
export let ukeep = "3日";
export let uusb = false;
// 戻した後の一覧と同じ数え方にする: 仕入れは1件の仕入れごと、ばらしたのは1回ごと
export const lostOf = (b) => {
  const c = {},
    late = (t) => dkey(t) > dkey(b.day),
    add = (k) => {
      c[k] = (c[k] ?? 0) + 1;
    };
  deliveries.filter((d) => late(d.day)).forEach(() => add("仕入れ"));
  events()
    .filter(
      (e) =>
        late(e.day) &&
        !(e.d && late(e.d.day)) &&
        !(e.m?.d && late(e.m.d.day)) &&
        !(e.m?.ms && e.m.ms[0][1] !== e.m),
    )
    .forEach((e) => add(e.b ? "売れた" : e.kind === "仕入れた" ? "仕入れ" : e.kind));
  return Object.entries(c);
};
export const opts = (v, list) =>
  list.map((x) => `<option ${x === v ? "selected" : ""}>${x}</option>`).join("");
// 戻した後: 売上は自動で受け取り直す。仕入れや廃棄は、入れ直すかを1件ずつ店主が決める
S.rl = null;
export let rcur = 0;
export const rrest = (): number => (S.rl ?? []).filter((x) => !x.done).length;
export const ropen = () =>
  rrest()
    ? `<li><div class="what"><b>バックアップから戻した後</b><p>入れ直すか決める記録が${rrest()}件あります。</p></div><button class="plain" data-go="backup" aria-label="入れ直す記録を続ける">続ける</button></li>`
    : "";
export function swing(x, s) {
  x.ms.forEach(([i, m]) => {
    s < 0 ? unmove([[i, m]]) : moveStock(i, m);
    if (m.l && !x.d) saveLine(m.l, { put: R2(m.l.put + s * m.n) });
  });
  if (!x.d) return;
  x.d.lines.forEach((l) => {
    if (!x.ms.some(([i]) => i === l.i)) saveItem(l.i, { base: R2(l.i.base + s * l.put) });
  });
  if (s < 0) removeDelivery(x.d);
  else insertDelivery(x.d);
}
export function restore(b) {
  const late = (t) => dkey(t.replace("今日", "12月22日")) > dkey(b.day),
    goods = everything(),
    seen = new Set(),
    list = [],
    mine = [];
  today.bills.filter((x) => x.answer).forEach((x) => settle(x, null)); // 会計の答えは、売上の「確かめる」に戻る
  goods.forEach((i) =>
    i.moves.forEach((m) => {
      if (m.w.startsWith("今日 ") && !seen.has(m)) {
        const ms = msOf(i, m);
        ms.forEach(([, y]) => seen.add(y));
        mine.push({ kind: m.w.slice(3), m, ms });
      }
    }),
  );
  deliveries
    .filter((d) => late(d.day))
    .forEach((d) =>
      list.push({
        kind: "仕入れ",
        day: d.day,
        title: d.house,
        rows: d.lines.map((l) => [l.i.name, l.arrived === null ? "—" : `${l.arrived}${l.i.unit}`]),
        d,
        ms: mine.filter((x) => x.m.d === d).flatMap((x) => x.ms),
      }),
    );
  mine
    .filter((x) => !(x.m.d && late(x.m.d.day)) && !["売れた", "棚卸しで数えた"].includes(x.kind))
    .forEach((x) =>
      list.push({
        kind: x.kind,
        day: "12月22日",
        title: x.ms[0][0].name,
        rows: x.ms.map(([i, m]) => [i.name, `${sign(m.n)}${i.unit}`]),
        ms: x.ms,
      }),
    );
  mine.filter((x) => x.kind === "棚卸しで数えた").forEach((x) => unmove(x.ms)); // 数えた商品は、棚卸しの「まだ」に戻る
  goods.filter((i) => i.count !== null && late(i.day)).forEach(forgetCount);
  forgetTake();
  forgetHist();
  S.back = S.result = null;
  list.sort((a, b) => dkey(b.day) - dkey(a.day)).forEach((x) => swing(x, -1));
  S.rl = list.length ? list : null;
  rcur = 0;
  forgetBox();
  forgetBulk();
}
export function redoPaint() {
  const n = rrest(),
    x = S.rl[rcur],
    word = { yes: "入れ直した", no: "入れない" };
  $("ucols").innerHTML = `<col class="r3"><col class="r4"><col><col class="r5">`;
  $("uhead").innerHTML = `<th>日</th><th>何を</th><th>中身</th><th class="word quiet">状態</th>`;
  $("unow").innerHTML = n ? `入れ直すか決める記録が<em>${n}</em>件あります。` : "全部決めました。";
  $("ulist").innerHTML = S.rl
    .map(
      (y, k) =>
        `<tr data-k="${k}" class="end ${k === rcur ? "cur" : ""}"><td>${y.day}</td><td>${y.kind}</td><td><button class="pick">${y.title}</button></td><td class="word ${y.done ? "quiet" : ""}">${y.done ? word[y.done] : mark("まだ")}</td></tr>`,
    )
    .join("");
  $("upane").innerHTML =
    `<h2 tabindex="-1">${x.title}</h2><p class="quiet">${x.day}　${x.kind}</p>${slim2(x.rows)}` +
    (x.done
      ? told(x.done === "yes" ? "入れ直しました。" : "入れません。", undo("rundo"))
      : ask("もう一度入れますか", btn("ryes", "入れ直す"), btn("rno", "入れない")));
  $("ugo").hidden = n > 0;
  $("ugo").textContent = "バックアップの一覧へ";
  $("uwill").textContent = S.usaid;
}
export function upaint(): void {
  if (S.rl) {
    redoPaint();
    return;
  }
  $("ugo").hidden = false;
  $("ugo").textContent = "今すぐバックアップ";
  $("ucols").innerHTML = `<col class="u1"><col><col class="u3">`;
  $("uhead").innerHTML = `<th>いつ</th><th>どうして</th><th class="num last">大きさ</th>`;
  $("unow").textContent = baks.length
    ? `最後は、${baks[0].day}の${baks[0].at}です。`
    : "まだバックアップはありません。";
  $("ulist").innerHTML = baks
    .map(
      (b, k) =>
        `<tr data-k="${k}" class="end ${b === S.upick ? "cur" : ""}"><td><button class="pick">${b.day} ${b.at}</button></td><td>${b.why}</td><td class="num last">4.2MB</td></tr>`,
    )
    .join("");
  const b = S.upick,
    lost = b ? lostOf(b) : [];
  $("upane").innerHTML = !b
    ? `<h2 tabindex="-1">バックアップの決まり</h2><label>毎日とる時刻<select id="utime">${opts(utime, ["12時", "15時", "16時"])}</select></label><label>残す日数<select id="ukeep">${opts(ukeep, ["3日", "7日", "14日", "30日"])}</select></label><label>USBメモリにも写す<select id="uusb">${opts(uusb ? "写す" : "写さない", ["写さない", "写す"])}</select></label><p class="quiet" style="margin-top:14px">ふだんは何もしなくても、このパソコンに残ります。</p><p class="bare">${btn("ufail", "見本：次の保存に失敗する", "undo")}</p>`
    : `<h2 tabindex="-1">${b.day} ${b.at}</h2>` +
      (S.uask
        ? `<div class="ask"><strong>この時点に戻しますか</strong><p>${lost.some(([k]) => k !== "売れた") ? "この後に入れた、次の記録は消えます。" : "消える記録はありません。"}今の内容は、戻す前に自動で残します。</p>${lost.length ? slim2(lost.map(([k, n]) => [k, `${n}件${k === "売れた" ? "（自動で戻る）" : ""}`])) : ""}${btn("urun", `${b.day}に戻す`)}${btn("ustop", "やめる", "undo")}</div>`
        : `<p class="quiet" style="margin-top:8px">${b.why}</p><div class="ask">${btn("uasks", "この時点に戻す", "sub2")}${btn("uclose", "決まりを見る", "undo")}</div>`);
  $("uwill").textContent = S.usaid;
}

/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement): void {
  if (S.rl && !rrest()) S.rl = null;
  S.upick = null;
  S.uask = false;
  S.usaid = "";
  upaint();
  $("upane").querySelector("h2").focus();
}

export function init() {
  $("ulist").addEventListener("click", (e) => {
    const k = e.target.closest("tr")?.dataset.k;
    if (k === undefined) return;
    if (S.rl) {
      rcur = +k;
      upaint();
      $("upane").querySelector("h2").focus();
      return;
    }
    S.upick = baks[+k];
    S.uask = false;
    S.usaid = "";
    upaint();
    $("upane").querySelector("h2").focus();
  });
  $("upane").addEventListener("change", (e) => {
    const v = e.target.value;
    if (e.target.id === "utime") {
      utime = v;
      S.usaid = `毎日${v}にとります。`;
    }
    if (e.target.id === "ukeep") {
      ukeep = v;
      S.usaid = `${v}ぶん残します。`;
    }
    if (e.target.id === "uusb") {
      uusb = v === "写す";
      S.usaid = uusb ? "USBメモリを差すと、そこにも写します。" : "USBメモリには写しません。";
    }
    $("uwill").textContent = S.usaid;
  });
  $("upane").addEventListener("click", (e) => {
    const act = e.target.dataset.act;
    if (!act) return;
    if (act === "uasks") S.uask = true;
    if (act === "ustop") S.uask = false;
    if (act === "uclose") S.upick = null;
    if (act === "urun") {
      const b = S.upick;
      addBackup(clock(), "戻す前の自動");
      S.upick = null;
      S.uask = false;
      S.usaid = `${b.day} ${b.at}に戻しました。売上は、レジから自動で受け取り直します。`;
      restore(b);
      paint();
    }
    if (act === "ryes" || act === "rno") {
      const x = S.rl[rcur];
      x.done = act === "ryes" ? "yes" : "no";
      if (x.done === "yes") swing(x, 1);
      S.usaid = "";
      const k = S.rl.findIndex((y) => !y.done);
      if (k >= 0) rcur = k;
      paint();
    }
    if (act === "rundo") {
      const x = S.rl[rcur];
      if (x.done === "yes") swing(x, -1);
      x.done = "";
      paint();
    }
    if (act === "ufail") {
      S.failNext = true;
      S.usaid = "次に保存すると、失敗します。";
    }
    upaint();
    $("upane").querySelector("h2").focus();
  });
  $("ugo").addEventListener("click", () => {
    if (S.rl) {
      S.rl = null;
      S.usaid = "";
      upaint();
      $("upane").querySelector("h2").focus();
      return;
    }
    addBackup(clock(), "自分で");
    S.upick = null;
    S.uask = false;
    S.usaid = "バックアップをとりました。";
    upaint();
    $("upane").querySelector("h2").focus();
  });
}
