// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import type { Delivery } from "../data/types";
import { deliveries } from "../data/box";
import { baks, reg, saveReg } from "../data/config";
import { all } from "../data/goods";
import { NAV } from "../shared";
import { S, SCENE } from "../state";
import { arrive as backupAt, upaint } from "./backup";
import { $, btn, clock, esc } from "./base";
import { arrive as boxAt, boxlist, brows, openBox, paint, unsent } from "./box";
import { arrive as bulkAt, kdraw } from "./bulk";
import { arrive as configAt, cpaint } from "./config";
import { arrive as fileAt, ipaint } from "./file";
import { arrive as goodsAt, gpaint, refind, setFind } from "./goods";
import { arrive as histAt, wpaint } from "./hist";
import { arrive as homeAt, summary } from "./home";
import { arrive as linkAt, lpaint } from "./link";
import { arrive as registAt, rpaint } from "./regist";
import { arrive as repriceAt, xpaint } from "./reprice";
import { arrive as salesAt, spaint } from "./sales";
import { pkind, sheetDraw } from "./sheet";
import { arrive as takeAt, tfind, tpaint } from "./take";
import { arrive as vendorAt, vpaint } from "./vendor";

// 保存に失敗したとき: 画面はそのまま残し、上の帯で言う。移ろうとしたら、先に聞く
S.failNext = false;
S.lostBy = null;
S.leaving = null;
export const SAVES = ["go", "lgo", "ggo", "rgo", "kgo", "xgo", "igo"];
export const isSave = (b) =>
  SAVES.includes(b.id) || (b.id === "tgo" && S.draft === null && (S.tzero || S.closing));
export const lostPaint = (): void => {
  document.body.classList.toggle("lost", !!S.lostBy);
  $("lost").hidden = !S.lostBy;
  $("lostgo").hidden = !S.leaving;
  $("lostkeep").hidden = !!S.leaving;
};
// 道筋: サイドバーから入ると始めからになり、画面の中で移ると後ろに足す。同じ画面へ戻れば、そこまで縮める。
export const LABEL = {
  link: "レジの商品と合わせる",
  boot: "店の在庫",
  home: "ホーム",
  boxes: "仕入れ",
  box: (x) => `${x.d.house} ${x.d.day}`,
  goods: () => (S.adding ? "商品を登録" : "商品"),
  regist: () => (S.redit ? "登録の内容を直す" : "1つずつ登録"),
  bulk: () => (S.kfrom ? "商品を登録" : "まとめて登録"),
  file: "商品一覧.csv",
  sheet: () => (pkind === "take" ? "棚卸しの一覧" : "仕入れと廃棄の紙"),
  sales: "売上",
  take: "2026年の棚卸し",
  hist: "在庫の履歴",
  vendor: "取引先",
  config: "設定",
  backup: "バックアップ",
  reprice: "売価の一括変更",
};
export const SCREENS = Object.keys(LABEL);
export const NAVOF = {
  link: '[data-go="config"]',
  box: '[data-go="boxes"]',
  regist: "[data-add]",
  bulk: "[data-add]",
  file: "[data-add]",
};
export let trail = [];
export function crumbs(): void {
  const t = (x) => esc(typeof LABEL[x.go] === "function" ? LABEL[x.go](x) : LABEL[x.go]),
    at = trail.at(-1);
  if (!at) return;
  $("trail").innerHTML = trail
    .map(
      (x, k) =>
        `<li>${x === at ? `<h1>${t(x)}</h1>` : `<button type="button" data-crumb="${k}">${t(x)}</button>`}</li>`,
    )
    .join("");
  $("more").hidden = at.go !== "goods" || S.adding;
  $("bnewbox").hidden = at.go !== "boxes";
  $("bnew").hidden = at.go !== "box" || !!at.d.old;
}
export function enter(x: { go: string; d?: Delivery }, way: "in" | "nav", by?: HTMLElement): void {
  const k = trail.findIndex((y) => y.go === x.go && y.d === x.d);
  trail = way === "nav" ? [x] : [...trail.slice(0, k < 0 ? undefined : k), x];
  for (const id of SCREENS) $(id).hidden = id !== x.go;
  const on = by ?? document.querySelector(`nav ${NAVOF[x.go] ?? `[data-go="${x.go}"]`}`);
  document
    .querySelectorAll("nav button")
    .forEach((b) =>
      b === on ? b.setAttribute("aria-current", "page") : b.removeAttribute("aria-current"),
    );
  crumbs();
}
export const reglink = (t) =>
  `<button type="button" class="tlink2" data-go="config" data-c="reg">${t}</button>`;
export const regText = () =>
  reg.state === "new" || (reg.state === "check" && reg.from === "new")
    ? `<span class="quiet">レジにまだつないでいません。</span>`
    : reg.state === "expired" || reg.state === "check"
      ? `<span class="ng">レジとつなぎ直してください。</span><br><span class="quiet">${reg.at}までの売上です。</span> ${reglink("つなぎ直す")}`
      : reg.ok
        ? `<span class="quiet">${reg.at}まで受け取りました。</span>`
        : `<span class="ng">レジとつながりません。</span><br><span class="quiet">${reg.at}までの売上です。${all().some(unsent) ? `<br>${all().filter(unsent).length}商品の新しい売価が、レジに届いていません。` : ""}</span>`;
export const regTry = (): void => {
  if (reg.ok) saveReg({ at: clock() });
  summary();
};
export const REPAINT: Record<string, () => void> = {
  link: () => lpaint(),
  home: () => summary(),
  boxes: () => boxlist(),
  goods: () => gpaint(),
  regist: () => rpaint(),
  bulk: () => kdraw(),
  file: () => ipaint(),
  sales: () => spaint(),
  take: () => {
    tfind();
    tpaint();
  },
  hist: () => wpaint(),
  sheet: () => sheetDraw(),
  vendor: () => vpaint(),
  config: () => cpaint(),
  backup: () => upaint(),
  reprice: () => xpaint(),
};
export function goTo(t: HTMLElement, way: "in" | "nav"): void {
  const go = t.dataset.go;
  S.onceBack = null;
  if (go === "box") {
    openBox(deliveries[+t.dataset.d]);
    return;
  }
  if (go === "bulk" && !t.closest("#todo")) S.kfrom = null;
  if (go === "goods") S.adding = !!t.dataset.add;
  enter(
    { go },
    way === "nav" || go === "home" || go === "boxes" ? "nav" : "in",
    way === "nav" ? t : undefined,
  );
  ARRIVE[go](t);
}
const ARRIVE = {
  home: (t) => homeAt(t),
  link: (t) => linkAt(t),
  reprice: (t) => repriceAt(t),
  hist: (t) => histAt(t),
  bulk: (t) => bulkAt(t),
  backup: (t) => backupAt(t),
  config: (t) => configAt(t),
  vendor: (t) => vendorAt(t),
  regist: (t) => registAt(t),
  boxes: (t) => boxAt(t),
  sales: (t) => salesAt(t),
  take: (t) => takeAt(t),
  goods: (t) => goodsAt(t),
  file: (t) => fileAt(t),
};
// 開いている途中と、開けないとき。ほかの画面へは行けない
export function boot(kind, pickB = null) {
  document.querySelector("nav").inert = true;
  enter({ go: "boot" }, "nav");
  $("bootbox").innerHTML =
    kind === "loading"
      ? `<h2>開いています</h2><p>商品と売上を読んでいます。</p>`
      : pickB
        ? `<h2 tabindex="-1">${pickB.day} ${pickB.at}に戻しますか</h2><p>この後に入れた仕入れや廃棄は消えます。開けないので、何が消えるかは数えられません。</p><p>売上は、レジから自動で受け取り直します。</p><div class="ask">${btn("bootrun", "この時点に戻す")}${btn("bootstop", "やめる", "undo")}</div>`
        : `<h2 tabindex="-1" class="ng">データを開けません</h2><p>レジの会計は、このまま続けられます。</p><div class="ask">${btn("boottry", "もう一度開く", "main")}</div><h3>それでも開けないときは、バックアップから戻します</h3>${baks.map((b, k) => `<button type="button" class="pick2" data-act="bootpick" data-k="${k}">${b.day} ${b.at}</button>`).join("")}<p class="bare" style="margin-top:20px">${btn("bootend", "見本：ふだんの見本に戻す", "undo")}</p>`;
  $("bootbox").querySelector("h2").focus();
}

export function init() {
  lostPaint();
  document.addEventListener(
    "click",
    (e) => {
      const b = e.target.closest?.("button"),
        away =
          S.lostBy &&
          e.target.closest?.("nav button, [data-go], [data-crumb], tr[data-name]:not(.cur)"),
        stop = () => {
          e.preventDefault();
          e.stopImmediatePropagation();
          lostPaint();
        };
      if (b && isSave(b)) {
        if (S.failNext) {
          S.failNext = false;
          S.lostBy = () => b.click();
          stop();
        } else if (S.lostBy) {
          S.lostBy = S.leaving = null;
          lostPaint();
        }
      } else if (away) {
        S.leaving = e.target;
        stop();
        $("lostdo").focus();
      }
    },
    true,
  );
  $("lostdo").addEventListener("mousedown", (e) => e.preventDefault());
  $("lostdo").addEventListener("click", () => {
    const f = S.lostBy;
    S.lostBy = S.leaving = null;
    lostPaint();
    f();
  });
  $("lostgo").addEventListener("click", () => {
    const t = S.leaving;
    S.lostBy = S.leaving = S.draft = null;
    lostPaint();
    t.click();
  });
  $("trail").addEventListener("click", (e) => {
    const x = trail[e.target.dataset.crumb];
    if (!x) return;
    if (x.go === "box") {
      openBox(x.d);
      return;
    }
    enter(x, "in");
    REPAINT[x.go]();
  });
  document.addEventListener("click", (e) => {
    if (e.target.dataset?.go) goTo(e.target, e.target.closest("nav") ? "nav" : "in");
  });
  brows();
  paint();
  $("hq").addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing) return;
    e.preventDefault();
    const v = $("hq").value;
    $("hq").value = "";
    goTo(NAV("goods"), "in");
    setFind(v);
    refind();
  });
  // 探す欄には、打った言葉を消す × を付ける

  $("bootbox").addEventListener("click", (e) => {
    const act = e.target.dataset.act;
    if (!act) return;
    if (act === "bootpick") boot("broken", baks[+e.target.dataset.k]);
    if (act === "bootstop") boot("broken");
    if (act === "boottry") {
      boot("loading");
      setTimeout(() => boot("broken"), 1200);
    }
    if (act === "bootrun" || act === "bootend") {
      window.location.hash = "";
      window.location.reload();
    }
  });
  if (SCENE === "loading") {
    boot("loading");
    setTimeout(() => {
      document.querySelector("nav").inert = false;
      goTo(NAV("home"), "nav");
    }, 4000);
  } else if (SCENE === "broken") boot("broken");
  else goTo(NAV("home"), "nav");
}
