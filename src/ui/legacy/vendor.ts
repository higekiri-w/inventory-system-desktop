// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import { deliveries, saveDelivery } from "../data/box";
import { all, everything, saveItem } from "../data/goods";
import {
  addBrand,
  addHouse,
  brands,
  houses,
  removeFrom,
  saveBrand,
  saveHouse,
} from "../data/regist";
import { plain } from "../shared";
import { S } from "../state";
import { $, btn, err, esc } from "./base";

// ここから「取引先」の画面。メーカーは商品に、問屋は仕入れに結ぶ。
S.vmerge = null;
S.vundo = null;
export let vmode = "b";
export let vpickN = brands[0]?.name;
S.vnew = false;
export let vsaid = "";
export const CLOSE = ["20日", "月末", "12月分は翌年", "締め日なし"];
export function vpaint() {
  const b = vmode === "b",
    f = (b ? brands : houses).filter((x) => plain(x.name).includes(plain($("vq").value)));
  $("vb").setAttribute("aria-pressed", b);
  $("vh").setAttribute("aria-pressed", !b);
  $("vhead").innerHTML = b
    ? `<th>メーカー</th><th>いつもの問屋</th><th class="num">商品</th>`
    : `<th>問屋</th><th>締め日</th><th class="num">メーカー</th>`;
  $("vlist").innerHTML =
    f
      .map(
        (x) =>
          `<tr data-name="${x.name}" class="${x.name === vpickN && !S.vnew ? "cur" : ""}"><td style="padding-left:10px"><button class="pick">${x.name}</button></td><td>${b ? x.house || "直接" : x.close}</td><td class="num">${b ? all().filter((i) => i.supplier === x.name).length : brands.filter((y) => y.house === x.name).length}</td></tr>`,
      )
      .join("") ||
    `<tr><td colspan="3">${(b ? brands : houses).length ? "見つかりません。" : "まだありません。"}</td></tr>`;
  const x = (b ? brands : houses).find((y) => y.name === vpickN);
  const list = b ? brands : houses,
    uses = (n) =>
      b
        ? `${all().filter((i) => i.supplier === n).length}商品`
        : `${brands.filter((y) => y.house === n).length}メーカー`;
  if (S.vmerge !== null && x) {
    $("vpane").innerHTML =
      `<h2 tabindex="-1">${esc(x.name)}をまとめる</h2>` +
      (S.vmerge
        ? `<div class="ask"><strong style="font-size:22px">${esc(S.vmerge)}にまとめますか</strong><p>${uses(x.name)}が${esc(S.vmerge)}に移り、${esc(x.name)}はなくなります。</p>${btn("vjoin", "まとめる", "main")}${btn("vnojoin", "やめる", "undo")}</div>`
        : `<p style="margin-top:8px">どれと同じですか</p>${list
            .filter((y) => y !== x)
            .map(
              (y) =>
                `<button type="button" class="pick2" data-act="vto" data-name="${esc(y.name)}">${esc(y.name)}<small>${uses(y.name)}</small></button>`,
            )
            .join("")}<p class="bare">${btn("vnojoin", "やめる", "undo")}</p>`);
    $("vwill").textContent = "";
    return;
  }
  const pickOne = (now, list, act) =>
    `<div class="ask"><strong style="font-size:20px">${b ? "いつもの問屋" : "締め日"}</strong>${list.map((n) => `<button type="button" data-act="${act}" data-name="${n}" aria-pressed="${n === now}">${n}</button>`).join("")}</div>`;
  $("vpane").innerHTML = S.vnew
    ? `<h2 tabindex="-1">新しい${b ? "メーカー" : "問屋"}</h2><input class="search" data-vn autocomplete="off" aria-label="名前"><div class="ask">${btn("vsave", "足す", "main")}${btn("vstop", "やめる", "undo")}</div>`
    : (x
        ? `<h2 tabindex="-1">${x.name}</h2>${pickOne(b ? x.house || "直接" : x.close, b ? [...houses.map((h) => h.name), "直接"] : CLOSE, "vset")}<div class="ask"><label style="font-size:16px">名前<input class="search" data-vr value="${esc(x.name)}" autocomplete="off" style="margin-top:2px"></label>${btn("vrename", "この名前に直す", "sub2")}${list.length > 1 ? btn("vmerge", `ほかの${b ? "メーカー" : "問屋"}とまとめる`, "undo") : ""}</div>`
        : "") +
      (S.vundo ? `<p class="bare">${btn("vback", "まとめたのを取り消す", "undo")}</p>` : "") +
      `<div class="ask">${btn("vadd", `＋ ${b ? "メーカー" : "問屋"}を足す`, "sub2")}</div>`;
  $("vwill").textContent = vsaid || (b ? `メーカー ${brands.length}` : `問屋 ${houses.length}`);
}

/** この画面へ移ってきたとき */
export function arrive(t) {
  S.vnew = false;
  S.vmerge = S.vundo = null;
  vpaint();
  $("vq").focus();
}

export function init() {
  $("vq").addEventListener("input", vpaint);
  for (const [id, m] of [
    ["vb", "b"],
    ["vh", "h"],
  ])
    $(id).addEventListener("click", () => {
      vmode = m;
      S.vnew = false;
      S.vmerge = S.vundo = null;
      vsaid = "";
      $("vq").value = "";
      vpickN = (m === "b" ? brands : houses)[0]?.name;
      vpaint();
    });
  $("vlist").addEventListener("click", (e) => {
    const n = e.target.closest("tr")?.dataset.name;
    if (n) {
      vpickN = n;
      S.vnew = false;
      S.vmerge = S.vundo = null;
      vsaid = "";
      vpaint();
      $("vpane").querySelector("h2").focus();
    }
  });
  $("vpane").addEventListener("click", (e) => {
    const act = e.target.dataset.act,
      list = vmode === "b" ? brands : houses;
    if (!act) return;
    if (act === "vset") {
      const x = list.find((y) => y.name === vpickN),
        n = e.target.dataset.name;
      if (vmode === "b") saveBrand(x, { house: n === "直接" ? "" : n });
      else saveHouse(x, { close: n });
      vsaid = `${x.name}を「${n}」にしました。`;
    }
    const swap = (from, to) => {
      if (vmode === "b")
        everything()
          .filter((i) => i.supplier === from)
          .forEach((i) => saveItem(i, { supplier: to }));
      else {
        brands.filter((y) => y.house === from).forEach((y) => saveBrand(y, { house: to }));
        deliveries.filter((d) => d.house === from).forEach((d) => saveDelivery(d, { house: to }));
      }
    };
    if (act !== "vback") S.vundo = null;
    if (act === "vrename") {
      const box = $("vpane").querySelector("[data-vr]"),
        n = box.value.normalize("NFKC").trim(),
        x = list.find((y) => y.name === vpickN);
      if (n === x.name) return;
      if (!n || list.some((y) => y.name === n)) {
        err(box, n ? "もうあります。まとめるなら下から" : "名前を打つ");
        return;
      }
      swap(x.name, n);
      vsaid = `${x.name}を${n}に直しました。`;
      if (vmode === "b") saveBrand(x, { name: n });
      else saveHouse(x, { name: n });
      vpickN = n;
    }
    if (act === "vmerge") S.vmerge = "";
    if (act === "vto") S.vmerge = e.target.dataset.name;
    if (act === "vnojoin") S.vmerge = null;
    if (act === "vjoin") {
      const x = list.find((y) => y.name === vpickN),
        to = S.vmerge,
        b = vmode === "b",
        hit = b
          ? everything().filter((i) => i.supplier === x.name)
          : brands.filter((y) => y.house === x.name),
        dl = b ? [] : deliveries.filter((d) => d.house === x.name);
      swap(x.name, to);
      const putBack = removeFrom(list, x);
      vpickN = to;
      S.vmerge = null;
      vsaid = `${x.name}を${to}にまとめました。`;
      S.vundo = () => {
        hit.forEach((i) =>
          b ? saveItem(i, { supplier: x.name }) : saveBrand(i, { house: x.name }),
        );
        dl.forEach((d) => saveDelivery(d, { house: x.name }));
        putBack();
        vpickN = x.name;
      };
    }
    if (act === "vback") {
      S.vundo();
      S.vundo = null;
      vsaid = "取り消しました。";
    }
    if (act === "vadd") S.vnew = true;
    if (act === "vstop") S.vnew = false;
    if (act === "vsave") {
      const box = $("vpane").querySelector("[data-vn]"),
        n = box.value.normalize("NFKC").trim();
      if (!n || list.some((y) => y.name === n)) {
        err(box, n ? "もうあります" : "名前を打つ");
        return;
      }
      if (vmode === "b") addBrand(n);
      else addHouse(n);
      vpickN = n;
      S.vnew = false;
      vsaid = `${n}を足しました。`;
    }
    vpaint();
    ($("vpane").querySelector("[data-vn]") ?? $("vpane").querySelector("h2")).focus();
  });
}
