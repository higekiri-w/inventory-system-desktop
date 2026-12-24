// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import { deliveries } from "../data/box";
import { reg } from "../data/config";
import { all } from "../data/goods";
import { houses } from "../data/regist";
import { bills, days, past, today } from "../data/sales";
import { have } from "../shared";
import { S } from "../state";
import { ropen } from "./backup";
import { $, clashes, daysLeft, dname, mark, rtitle, rval, sneed, untagged, yen } from "./base";
import { boxfoot, dnow, ended, flush, onceRows, waits } from "./box";
import { kopen } from "./bulk";
import { isLow } from "./config";
import { ineeds, inowText, iready } from "./file";
import { lrest, lrows } from "./link";
import { xopen } from "./reprice";
import { stale, stotal } from "./sales";
import { regText } from "./shell";
import { takeNow } from "./take";

export function summary(): void {
  flush();
  boxfoot();
  $("htotal").innerHTML = `${stotal(today).toLocaleString("ja-JP")}<small>円</small>`;
  const typed = (i) => typeof i.limit === "number"; // 自分で数を決めた商品を先に出す
  $("hlink").innerHTML = regText();
  $("hpaper").innerHTML = !bills.length
    ? ""
    : !today.printed
      ? `日報はまだです。<button type="button" class="tlink2" data-go="sales">売上へ</button>`
      : stale(today)
        ? `日報を刷った後に、売上が変わりました。`
        : `<b>✓ 日報は${today.printed.at}に刷りました。</b>`;
  $("hyest").textContent = past[0] ? `昨日は${yen(stotal(past[0]))}でした。` : "";
  const low = all()
    .filter(isLow)
    .sort(
      (a, b) =>
        typed(b) - typed(a) ||
        (have(a) > 0) - (have(b) > 0) ||
        daysLeft(a) - daysLeft(b) ||
        have(a) - have(b),
    );
  $("low").innerHTML =
    low
      .slice(0, 5)
      .map(
        (i) =>
          `<div><dt><button class="pick" data-go="goods" data-name="${i.name}">${i.name}</button></dt><dd>${have(i)}${i.unit}</dd></div>`,
      )
      .join("") + (low.length > 5 ? `<div><dt>ほか${low.length - 5}商品</dt></div>` : "") ||
    `<div><dt>ありません</dt></div>`;
  // 使い始めの日は、先に済ませることが並ぶ。済んだものから消える
  const first = (on, t, p, go, label, c = "") =>
    on
      ? `<li><div class="what"><b>${t}</b><p>${p}</p></div><button class="plain" data-go="${go}" ${c}>${label}</button></li>`
      : "";
  $("todo").innerHTML =
    first(
      reg.state === "new",
      "レジ",
      "Squareにつなぐと、売上が自動で入ります。",
      "config",
      "つなぐ",
      'data-c="reg"',
    ) +
    first(!all().length, "商品", "店の表をまるごと貼り付けて、登録できます。", "bulk", "入れる") +
    first(!houses.length, "取引先", "問屋と締め日を入れます。", "vendor", "入れる") +
    deliveries
      .map((d, k) =>
        ended(d)
          ? ""
          : `<li><div class="what"><b>${d.house}からの仕入れ</b><span>${d.day}に届いた分</span><p>${dnow(d)}${
              waits(d).length
                ? `<br>${waits(d)
                    .map(([l, t]) => `${l.i.name}は、${mark(t)}`)
                    .join("<br>")}`
                : ""
            }</p></div><button class="plain" data-go="box" data-d="${k}" aria-label="${d.house}、${d.day}の仕入れを続ける">続ける</button></li>`,
      )
      .join("") +
    (bills.some(sneed) || stale(today)
      ? `<li><div class="what"><b>12月22日の売上</b><p>${bills.some(sneed) ? `確かめる会計が${bills.filter(sneed).length}つあります。` : "刷った後に、売上が変わりました。"}</p></div><button class="plain" data-go="sales" aria-label="売上を続ける">続ける</button></li>`
      : "") +
    past
      .filter((x) => !x.printed)
      .map(
        (x) =>
          `<li><div class="what"><b>${dname(x)}の売上</b><p>日報を刷っていません。</p></div><button class="plain" data-go="sales" data-day="${days.indexOf(x)}" aria-label="${dname(x)}の売上を続ける">続ける</button></li>`,
      )
      .join("") +
    ((rval("rname") || rval("rjan")) && !S.redit && !S.rdone && !S.keepForm
      ? `<li><div class="what"><b>商品の登録</b><p>${rtitle() || `JAN ${rval("rjan")}`}を、まだ登録していません。</p></div><button class="plain" data-go="regist" aria-label="商品の登録を続ける">続ける</button></li>`
      : "") +
    (S.started && (ineeds().length || iready().length)
      ? `<li><div class="what"><b>商品一覧.csv の商品</b><p>${inowText()}</p></div><button class="plain" data-go="file" aria-label="ファイルの商品を続ける">続ける</button></li>`
      : "") +
    (!all().length
      ? ""
      : S.takeDone
        ? S.tprinted
          ? ""
          : `<li><div class="what"><b>2026年の棚卸し</b><p>一覧の紙を刷っていません。</p></div><button class="plain" data-go="take" aria-label="棚卸しを続ける">続ける</button></li>`
        : `<li><div class="what"><b>2026年の棚卸し</b><p>${takeNow()}</p></div><button class="plain" data-go="take" aria-label="棚卸しを続ける">続ける</button></li>`) +
    (untagged().length > 3
      ? `<li><div class="what"><b>値札</b><p>${untagged().length}商品の${mark("値札がまだ")}</p></div><button class="plain" data-go="goods" data-tags="yet" aria-label="値札を続ける">続ける</button></li>`
      : "") +
    kopen() +
    xopen() +
    ropen() +
    onceRows() +
    ((lrows().length > clashes().length && lrest()) || clashes().length > 3
      ? `<li><div class="what"><b>レジの商品</b><p>${lrest()}商品が、${mark("レジと違う")}</p></div><button class="plain" data-go="link" aria-label="レジの商品と合わせる">続ける</button></li>`
      : clashes()
          .map(
            (i) =>
              `<li><div class="what"><b>${i.name}の売価</b><p>${mark("レジと値段が違う")}　アプリ${i.price}円、レジ${i.clash}円</p></div><button class="plain" data-go="goods" data-name="${i.name}" aria-label="${i.name}の売価を続ける">続ける</button></li>`,
          )
          .join("")) +
    (untagged().length > 3 ? [] : untagged())
      .map(
        (i) =>
          `<li><div class="what"><b>${i.name}の値札</b><p>${mark(`${i.price}円に替える`)}</p></div><button class="plain" data-go="goods" data-name="${i.name}" aria-label="${i.name}の値札を続ける">続ける</button></li>`,
      )
      .join("");
  if (!$("todo").innerHTML) {
    $("todo").innerHTML = `<li><div class="what"><b>途中のものはありません</b></div></li>`;
    return;
  }
  $("todo")
    .querySelectorAll("li")
    .forEach((li) => {
      const go = li.querySelector("button").dataset.go ?? "goods";
      li.insertAdjacentHTML(
        "afterbegin",
        (
          document.querySelector(
            `nav ${{ box: '[data-go="boxes"]', regist: '[data-go="goods"]', vendor: '[data-go="boxes"]', link: '[data-go="sales"]', config: '[data-go="sales"]', bulk: '[data-go="goods"]', file: '[data-go="goods"]', reprice: '[data-go="goods"]' }[go] ?? `[data-go="${go}"]`} svg`,
          ) ?? { outerHTML: "" }
        ).outerHTML,
      );
    });
}

/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement): void {
  summary();
  $("hq").focus();
}

export function init() {}
