// 外側の形: 左のメニューの開け閉めと、右の枠の幅。見た目は next.css の body の class（float・shut）と --pane が決める
import { $ } from "./shared";

/** float は、メニューを並べる広さが無いとき。docked は並べているとき、over は重ねているときに、開いているか */
const menu = { float: false, docked: true, over: false };

// ---- 右の枠の幅。選んだ幅は、この PC の中だけで覚える。読めない値と、範囲の外の値は使わない
const [MIN, FIRST, MAX] = [280, 360, 480];
const KEY = "inventory.paneWidth.v1";
function saved() {
  try {
    const v = Number(window.localStorage.getItem(KEY));
    return v >= MIN && v <= MAX ? Math.round(v) : FIRST;
  } catch {
    return FIRST;
  }
}
/** 人が選んだ幅。窓が狭くて出せない間も持っていて、広げたら戻る */
let want = saved();
const zoomed = () => (document.body.dataset.size === "s" ? 0.9 : 1);
/** 一覧に 640 を残す。メニュー（196）を並べている間は、next.css が列を隠さない 720 を残す */
const maxW = () => {
  const room = Math.floor(Math.max(960, window.innerWidth / zoomed()));
  return Math.max(MIN, Math.min(MAX, room - (menu.docked && !menu.float ? 196 + 720 : 640)));
};
const width = () => Math.min(want, maxW());
function setWidth(w: number) {
  const v = Math.round(Math.min(Math.max(MIN, w), maxW()));
  if (v !== width()) {
    want = v;
    try {
      window.localStorage.setItem(KEY, String(v));
    } catch {
      // 覚えられなくても、幅は変わる
    }
  }
  fit();
}
/** 右の枠の境目。画面を移るたびに、その画面の枠の前へ移すので、React の外で 1 つだけ作る */
const grip = Object.assign(document.createElement("div"), { id: "grip", tabIndex: 0 });
for (const [k, v] of [
  ["role", "separator"],
  ["aria-orientation", "vertical"],
  ["aria-label", "右の枠の幅"],
])
  grip.setAttribute(k, v);

/** 窓の幅か、開いている画面が変わるたびに、形を合わせ直す */
export function fit(): void {
  const was = menu.float;
  menu.float = window.innerWidth < 1280; // メニュー 196、右の枠 360、いちばん幅の要る一覧 721 の和が 1277
  if (was && !menu.float && menu.over) menu.docked = true;
  if (was !== menu.float) menu.over = false;
  const on = menu.float ? menu.over : menu.docked;
  if (!on && $("menu").contains(document.activeElement)) $("menub").focus();
  document.body.classList.toggle("float", menu.float);
  document.body.classList.toggle("shut", !on);
  const pane = document.querySelector("main:not([hidden]):not(.one) > .pane");
  if (pane && grip.parentElement !== pane.parentElement) pane.before(grip);
  document.body.style.setProperty("--pane", `${width()}px`);
  grip.setAttribute("aria-valuenow", String(width()));
  grip.setAttribute("aria-valuemin", String(MIN));
  grip.setAttribute("aria-valuemax", String(maxW()));
  $("menub").hidden = !$("boot").hidden;
  $("menub").setAttribute("aria-expanded", String(on));
}
const inMenu = (e: EventTarget | null) => !!(e as HTMLElement).closest("nav, #menub");
/** 重ねたメニューを閉じる。閉じていれば何もしない */
export function closeMenu(): void {
  if (!menu.float || !menu.over) return;
  menu.over = false;
  fit();
  if (document.activeElement === document.body) $("menub").focus();
}
export function toggleMenu(): void {
  const k = menu.float ? "over" : "docked";
  menu[k] = !menu[k];
  fit();
  if (menu.float && menu.over)
    (
      $("menu").querySelector<HTMLElement>("[aria-current]") ?? $("menu").querySelector("button")
    )?.focus();
}
/** 窓・境目・メニューの外の操作を受け始める */
export function watchFit(): void {
  let drag: { x: number; w: number } | null = null;
  grip.addEventListener("pointerdown", (e) => {
    if (e.button) return;
    drag = { x: e.clientX, w: width() };
    grip.setPointerCapture(e.pointerId);
    grip.classList.add("on");
  });
  // 掴んでも焦点を移さない。打ちかけの欄から離れると、その数が保存される
  grip.addEventListener("mousedown", (e) => {
    e.preventDefault();
  });
  grip.addEventListener("pointermove", (e) => {
    if (drag) setWidth(drag.w + (drag.x - e.clientX) / zoomed());
  });
  for (const t of ["pointerup", "pointercancel", "lostpointercapture"])
    grip.addEventListener(t, () => {
      drag = null;
      grip.classList.remove("on");
    });
  grip.addEventListener("keydown", (e) => {
    const step = { ArrowLeft: 16, ArrowRight: -16 }[e.key];
    if (!step) return;
    e.preventDefault();
    setWidth(width() + step);
  });
  document.addEventListener("focusin", (e) => {
    if (!inMenu(e.target)) closeMenu();
  });
  document.addEventListener("click", (e) => {
    if (!inMenu(e.target)) closeMenu();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || !menu.float || !menu.over) return;
    e.preventDefault();
    closeMenu();
  });
  window.addEventListener("resize", () => {
    fit();
    const a = document.activeElement;
    if (a?.matches("input, select")) a.scrollIntoView({ block: "nearest" }); // 打っている欄を見える所に置く
  });
}
