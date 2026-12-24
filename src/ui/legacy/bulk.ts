// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import type { Delivery } from "../data/types";
import { addLine, deliveries, ln } from "../data/box";
import { DEPTS } from "../data/config";
import { addItem, all, depts, newItem, saveDept } from "../data/goods";
import { addBrand, brands, houses, newNo } from "../data/regist";
import { digits } from "../shared";
import { S } from "../state";
import { $, deptName, esc, UNITS } from "./base";
import { openBox, select } from "./box";
import { narrow } from "./goods";
import { summary } from "./home";
import { enter } from "./shell";

// ここから「まとめて登録」の画面。そろった行だけ登録し、足りない行は表に残す。
export const KCOL = [
  "jan",
  "maker",
  "name",
  "size",
  "color",
  "price",
  "cost",
  "unit",
  "dept",
  "qty",
  "note",
];
export const KSTEP = ["jan", "name", "size", "color", "price", "cost", "qty"];
export const KOWN = ["jan", "name", "size", "color", "price", "cost", "qty", "note"];
export const KNAME = {
  jan: "JAN",
  maker: "メーカー",
  name: "商品名",
  size: "大きさ",
  color: "色・柄",
  price: "売価",
  cost: "原価",
  unit: "数え方",
  dept: "部門",
  qty: "数",
  note: "備考",
};
export const kblank = () => Object.fromEntries(KCOL.map((c) => [c, ""]));
export let krows = [kblank(), kblank(), kblank()];
export let ksaid = "";
S.kfrom = null;
export const ktext = (v) => v.normalize("NFKC").trim();
export const knum = (v) => +ktext(v).replace(/[,円¥\s]/g, "") || 0;
export const kempty = (x) => KOWN.every((c) => !ktext(x[c]));
export const klast = () => krows.findLastIndex((x) => !kempty(x));
export const ktitle = (x) => [x.name, x.size, x.color].map(ktext).filter(Boolean).join(" ");
// 部門が空なら、上の欄、そのメーカーで多い部門の順に使う
export const topDept = (n) => {
  const c = {};
  all()
    .filter((i) => i.supplier === n)
    .forEach((i) => {
      const d = deptName(i);
      if (d) c[d] = (c[d] ?? 0) + 1;
    });
  return Object.entries(c).sort((a, b) => b[1] - a[1])[0]?.[0] ?? "";
};
export const kval = (x, c) =>
  ktext(x[c]) || ktext($(`k${c}`).value) || (c === "dept" ? topDept(kval(x, "maker")) : "");
// 行の状態: [言葉, 直す欄]。直す欄がなければ足せる。
export function kstate(x, k) {
  if (kempty(x)) return ["", ""];
  const j = digits(x.jan),
    same =
      all().find((i) => j && i.no === j) ??
      (ktext(x.name) && all().find((i) => i.name === ktitle(x)));
  if (ktext(x.jan) && j.length !== 8 && j.length !== 13) return ["8桁か13桁です", "jan"];
  if (same)
    return [
      `もう店にある（${same.name}${same.gone ? "、廃番" : ""}）`,
      j && same.no === j ? "jan" : "name",
    ];
  const up = krows.findIndex(
    (y, n) => n < k && !kempty(y) && (j ? digits(y.jan) === j : ktitle(y) === ktitle(x)),
  );
  if (up >= 0) return [`${up + 1}行目と同じ`, j ? "jan" : "name"];
  for (const c of ["name", "price", "cost"])
    if (c === "name" ? !ktext(x[c]) : !(knum(x[c]) > 0)) return ["まだ", c];
  for (const c of ["price", "cost", "qty"])
    if (knum(x[c]) >= (c === "qty" ? 1e4 : 1e6)) return ["大きすぎる", c];
  if (!UNITS.includes(kval(x, "unit"))) return ["選ぶ", "unit"];
  if (!DEPTS.includes(kval(x, "dept"))) return ["選ぶ", "dept"];
  return ["", ""];
}
export const kready = () => krows.filter((x, k) => !kempty(x) && !kstate(x, k)[1]);
export const kfull = (): unknown[] => krows.filter((x) => !kempty(x));
export const kopen = () =>
  kfull().length
    ? `<li><div class="what"><b>まとめて登録</b><p>表の${kfull().length}行を、まだ${S.kfrom ? "仕入れに足して" : "登録して"}いません。</p></div><button class="plain" data-go="bulk" aria-label="まとめて登録を続ける">続ける</button></li>`
    : "";
export const kadd = (d: Delivery, jan = "", name = ""): void => {
  S.kfrom = d;
  $("kmaker").value = houses.some((h) => h.name === d.house) ? "" : d.house;
  narrow();
  enter({ go: "bulk" }, "in", document.querySelector('nav [data-go="boxes"]'));
  if (jan || name) kpush({ ...kblank(), jan, name });
  else kdraw();
  kcell(jan || name ? klast() : 0, jan ? "name" : "jan").focus();
};
export const klistOf = (c) => (c === "unit" ? UNITS : DEPTS);
export function kdraw(): void {
  if (!$("kunit").innerHTML)
    $("kunit").innerHTML = UNITS.map((u) => `<option>${u}</option>`).join("");
  const now = $("kdept").value;
  $("kdept").innerHTML =
    `<option value="">メーカーで多い部門</option>` +
    DEPTS.map((d) => `<option>${d}</option>`).join("");
  $("kdept").value = DEPTS.includes(now) ? now : "";
  $("kqty").textContent = S.kfrom ? "届いた" : "店の数";
  $("klist").innerHTML = krows
    .map(
      (x, k) =>
        `<tr data-k="${k}">${KCOL.map((c) => {
          const name = `aria-label="${k + 1}行目の${KNAME[c]}"`;
          return c === "unit" || c === "dept"
            ? `<td><select data-c="${c}" ${name}></select><span class="ng"></span></td>`
            : `<td><input data-c="${c}" class="${c === "jan" ? "jan" : ["price", "cost", "qty"].includes(c) ? "n" : ""}" ${c === "maker" ? 'list="nmakers"' : ""} ${["jan", "qty"].includes(c) ? 'inputmode="numeric"' : ["price", "cost"].includes(c) ? 'inputmode="decimal"' : ""} autocomplete="off" value="${esc(x[c])}" ${name}><span class="ng"></span></td>`;
        }).join(
          "",
        )}<td class="kx"><i></i><button type="button" data-del="${k}" aria-label="${k + 1}行目を消す">×</button></td></tr>`,
    )
    .join("");
  kfoot();
}
export function kfoot() {
  krows.forEach((x, k) => {
    const [t, c] = kstate(x, k),
      tr = $("klist").children[k],
      blank = kempty(x);
    tr.querySelectorAll("[data-c]").forEach((b) => {
      b.classList.toggle("bad", b.dataset.c === c);
      b.nextElementSibling.textContent = b.dataset.c === c ? t : "";
    });
    for (const f of ["unit", "dept"]) {
      const b = tr.querySelector(`[data-c=${f}]`),
        v = blank ? ktext(x[f]) : kval(x, f),
        l = klistOf(f);
      b.innerHTML =
        `<option value="">${blank || l.includes(v) ? "" : esc(v)}</option>` +
        l.map((o) => `<option ${o === v ? "selected" : ""}>${o}</option>`).join("");
      b.value = l.includes(v) ? v : "";
    }
    tr.querySelector("[data-c=maker]").placeholder = blank ? "" : ktext($("kmaker").value);
    const i = tr.querySelector("i");
    i.textContent = blank || c ? "" : "✓";
    i.setAttribute("aria-label", i.textContent ? "そろった" : "");
  });
  const n = kready().length,
    rest = kfull().length - n;
  $("kgo").hidden = !n;
  $("kgo").textContent = S.kfrom ? "仕入れに足す" : "そろった行を登録";
  $("kwill").innerHTML = n
    ? `<b>${n}商品</b>${ksaid}${rest ? `直す行が${rest}つ残ります` : ""}`
    : rest
      ? `${ksaid}直す行が${rest}つあります。`
      : ksaid;
  $("ksame").hidden = klast() < 0;
  summary();
}
export const kcell = (k, c) => $("klist").children[k]?.querySelector(`[data-c="${c}"]`);
export const kedit = (e) => {
  const c = e.target.dataset.c;
  if (!c) return;
  krows[+e.target.closest("tr").dataset.k][c] = e.target.value;
  ksaid = "";
  kfoot();
};
// 貼り付け: 何行でも一度に入る。見出しがあれば見出しで、店のシートの行（メーカー、商品コード、品名…）ならその順で、どちらでもなければ押した欄から右へ入れる
export const KHEAD = {
  メーカー: "maker",
  商品コード: "jan",
  JAN: "jan",
  JANコード: "jan",
  品名: "name",
  商品名: "name",
  大きさ: "size",
  色: "color",
  売価: "price",
  原価: "cost",
  単位: "unit",
  数え方: "unit",
  部門: "dept",
  数量: "qty",
  備考: "note",
};
export const KSHEET = [
  "maker",
  "jan",
  "name",
  "price",
  "cost",
  "unit",
  "qty",
  "",
  "",
  "",
  "",
  "note",
];
export const kpush = (x) => {
  const at = klast() + 1;
  krows.splice(at, krows[at] && kempty(krows[at]) ? 1 : 0, x);
  kdraw();
  kcell(at, "jan").focus();
};

/** バックアップから戻した後。元の仕入れがもう無ければ、仕入れへは足さない */
export const forget = (): void => {
  if (S.kfrom && !deliveries.includes(S.kfrom)) S.kfrom = null;
};
/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement): void {
  narrow();
  kdraw();
  (klast() < 0 ? $("kmaker") : $("klist").querySelector("input")).focus();
}

export function init() {
  $("klist").addEventListener("input", (e) => {
    if (e.target.tagName === "INPUT") kedit(e);
  });
  $("klist").addEventListener("change", (e) => {
    if (e.target.tagName === "SELECT") kedit(e);
  });
  for (const id of ["kmaker", "kdept", "kunit"])
    $(id).addEventListener(id === "kmaker" ? "input" : "change", kfoot);
  $("klist").addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing || e.target.tagName !== "INPUT") return;
    e.preventDefault();
    const k = +e.target.closest("tr").dataset.k,
      n = KSTEP.indexOf(e.target.dataset.c === "maker" ? "jan" : e.target.dataset.c) + 1;
    if (n && n < KSTEP.length) {
      kcell(k, KSTEP[n]).focus();
      return;
    }
    if (!krows[k + 1]) {
      krows.push(kblank());
      kdraw();
    }
    kcell(k + 1, "jan").focus();
  });
  $("klist").addEventListener("paste", (e) => {
    const t = e.clipboardData?.getData("text/plain") ?? "";
    if (!/[\t\n]/.test(t.trim())) return;
    e.preventDefault();
    let lines = t
        .replace(/\r/g, "")
        .replace(/\n+$/, "")
        .split("\n")
        .map((l) => l.split("\t").map((v) => v.trim())),
      at = +e.target.closest("tr").dataset.k,
      cols;
    if (lines[0].filter((h) => KHEAD[h]).length >= 2) {
      cols = lines[0].map((h) => KHEAD[h] ?? "");
      lines = lines.slice(1);
    } else if (
      lines[0].length >= 5 &&
      lines.some((l) => /^(\d{8}|\d{13})$/.test(ktext(l[1] ?? "")))
    )
      cols = KSHEET;
    else cols = KCOL.slice(KCOL.indexOf(e.target.dataset.c));
    lines = lines.filter((l) => l.some(Boolean));
    lines.forEach((l, a) => {
      const x = (krows[at + a] ??= kblank());
      l.forEach((v, b) => {
        if (cols[b]) x[cols[b]] = v;
      });
    });
    ksaid = `${lines.length}行を貼り付けました。`;
    kdraw();
    kcell(at, "jan").focus();
  });
  $("klist").addEventListener("click", (e) => {
    const k = e.target.dataset.del;
    if (k === undefined) return;
    krows.splice(+k, 1);
    if (!krows.length) krows.push(kblank());
    kdraw();
    kcell(Math.min(+k, krows.length - 1), "jan").focus();
  });
  $("ksame").addEventListener("click", () => {
    const x = krows[klast()];
    kpush({ ...x, jan: "", color: "", qty: "", note: "" });
  });
  $("kmore").addEventListener("click", () => {
    krows.push(kblank());
    kdraw();
    kcell(krows.length - 1, "jan").focus();
  });
  // 仕入れから開いたときは、仕入れを在庫に入れるまで下書きのまま持つ
  $("kgo").addEventListener("click", () => {
    const r = kready(),
      d = S.kfrom;
    const made = r.map((x) => {
      const name = ktext(x.name),
        size = ktext(x.size),
        color = ktext(x.color),
        mk = kval(x, "maker"),
        dept = kval(x, "dept");
      if (mk && !brands.some((b) => b.name === mk)) addBrand(mk);
      const i = newItem({
        group: name,
        kind: [size, color].filter(Boolean).join(" "),
        size,
        color,
        name: ktitle(x),
        unit: kval(x, "unit"),
        base: d ? 0 : knum(x.qty),
        price: knum(x.price),
        cost: knum(x.cost),
        supplier: mk,
        note: ktext(x.note),
        draft: !!d,
        code: "",
        no: digits(x.jan) || newNo(),
      });
      if (depts[name.split(" ")[0]] === undefined) saveDept(name, dept);
      addItem(i);
      if (d) addLine(d, ln(i, knum(x.qty) || null));
      return i;
    });
    krows = krows.filter((x) => !r.includes(x) && !kempty(x));
    const rest = krows.length;
    while (krows.length < 3) krows.push(kblank());
    if (d && !rest) {
      S.kfrom = null;
      ksaid = "";
      openBox(d);
      select(d.lines.length - made.length);
      return;
    }
    ksaid = `${r.length}商品を${d ? "仕入れに足しました" : "登録しました"}。`;
    kdraw();
    kcell(0, "jan").focus();
  });
}
