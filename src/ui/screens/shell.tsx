// 枠: 左の目次、上の帯（道筋と、保存に失敗したときの帯）、画面の行き来
import { Fragment, type ReactNode } from "react";
import { arrive as boxesAt, boxlist, brows, openBox, paint } from "../box";
import { deliveries } from "../data/box";
import { reg, saveReg } from "../data/config";
import type { Delivery } from "../data/types";
import { arrive as backupAt, upaint } from "../legacy/backup";
import { arrive as bulkAt, kdraw } from "../legacy/bulk";
import { arrive as configAt, cpaint } from "../legacy/config";
import { arrive as fileAt, ipaint } from "../legacy/file";
import { arrive as goodsAt, gpaint } from "../legacy/goods";
import { arrive as homeAt, summary } from "../legacy/home";
import { arrive as registAt, rpaint } from "../legacy/regist";
import { arrive as salesAt, spaint } from "../legacy/sales";
import { pkind, sheetDraw } from "../legacy/sheet";
import { arrive as takeAt, tfind, tpaint } from "../legacy/take";
import { view } from "../parts";
import { $, NAV, R2, amount, clock, digits } from "../shared";
import { S, SCENE } from "../state";
import { boot } from "./boot";
import { arrive as histAt, wpaint } from "./hist";
import { arrive as linkAt, lpaint } from "./link";
import { arrive as repriceAt, xpaint } from "./reprice";
import { arrive as vendorAt, vpaint } from "./vendor";

interface At {
  go: string;
  d?: Delivery;
}

S.failNext = false;
S.lostBy = null;
S.leaving = null;
/** 道筋。左の目次から入ると始めからになり、画面の中で移ると後ろに足す。同じ画面へ戻れば、そこまで縮める */
let trail: At[] = [];
let here = ""; // 左の目次で印を付けるボタン（keyOf）
const barView = view();
const lostView = view();

const title = ({ go, d }: At) => {
  const names: Record<string, string> = {
    link: "レジの商品と合わせる",
    boot: "店の在庫",
    home: "ホーム",
    boxes: "仕入れ",
    box: d ? `${d.house} ${d.day}` : "",
    goods: S.adding ? "商品を登録" : "商品",
    regist: S.redit ? "登録の内容を直す" : "1つずつ登録",
    bulk: S.kfrom ? "商品を登録" : "まとめて登録",
    file: "商品一覧.csv",
    sheet: pkind === "take" ? "棚卸しの一覧" : "仕入れと廃棄の紙",
    sales: "売上",
    take: "2026年の棚卸し",
    hist: "在庫の履歴",
    vendor: "取引先",
    config: "設定",
    backup: "バックアップ",
    reprice: "売価の一括変更",
  };
  return names[go];
};

// ---- 左の目次
/** 同じ画面へ行くボタンが 2 つあるので、data-* の 3 つで見分ける */
const keyOf = ({ go, add, c }: DOMStringMap) => [go, add, c].join();
const ADD = { go: "goods", add: "1" };
/** 左の目次に無い画面で、印を付けるボタン */
const NAVOF: Partial<Record<string, DOMStringMap>> = {
  link: { go: "config" },
  box: { go: "boxes" },
  regist: ADD,
  bulk: ADD,
  file: ADD,
};
function Go({
  go,
  add,
  c,
  cls,
  icon,
  children,
}: {
  go: string;
  add?: string;
  c?: string;
  cls?: string;
  icon?: ReactNode;
  children: string;
}) {
  return (
    <button
      data-go={go}
      data-add={add}
      data-c={c}
      className={cls}
      aria-current={here === keyOf({ go, add, c }) ? "page" : undefined}
    >
      {icon && (
        <svg viewBox="0 0 24 24" aria-hidden="true">
          {icon}
        </svg>
      )}
      {children}
    </button>
  );
}
export function Nav() {
  barView.useKey();
  return (
    <nav aria-label="店の在庫" inert={trail.at(-1)?.go === "boot"}>
      <Go go="home" icon={<path d="M3 11 12 4l9 7v9h-6v-6H9v6H3z" />}>
        ホーム
      </Go>
      <Go
        go="boxes"
        icon={
          <>
            <path d="M3 8l9-4 9 4v9l-9 4-9-4z" />
            <path d="M3 8l9 4 9-4M12 12v9" />
          </>
        }
      >
        仕入れ
      </Go>
      <Go
        go="goods"
        icon={
          <>
            <path d="M3 12V4h8l10 10-8 8z" />
            <circle cx="7.5" cy="8.5" r="1.3" />
          </>
        }
      >
        商品
      </Go>
      <Go go="goods" add="1" cls="sub">
        商品を登録
      </Go>
      <Go go="reprice" cls="sub">
        売価の一括変更
      </Go>
      <Go
        go="sales"
        icon={
          <>
            <path d="M6 3h12v18l-3-2-3 2-3-2-3 2z" />
            <path d="M9 8h6M9 12h6" />
          </>
        }
      >
        売上
      </Go>
      <Go
        go="take"
        icon={
          <>
            <path d="M5 5h14v16H5zM9 3h6v4H9z" />
            <path d="M9 13l2 2 4-4" />
          </>
        }
      >
        棚卸し
      </Go>
      <Go
        go="hist"
        icon={
          <>
            <circle cx="12" cy="12" r="9" />
            <path d="M12 7v5l4 2" />
          </>
        }
      >
        在庫の履歴
      </Go>
      <Go go="vendor" cls="low push">
        取引先
      </Go>
      <Go go="backup" cls="low">
        バックアップ
      </Go>
      <Go go="config" cls="low">
        設定
      </Go>
      <Go go="config" c="size" cls="low">
        文字の大きさ
      </Go>
    </nav>
  );
}

// ---- 上の帯
/** 道筋で戻ったときは、絞り込みや打ちかけをそのまま残す */
function back(x: At) {
  if (x.d) {
    openBox(x.d);
    return;
  }
  enter(x, "in");
  REPAINT[x.go]();
}
export function Bar() {
  const n = barView.useKey();
  const at = trail.at(-1);
  return (
    <div id="bar">
      <ol id="trail" aria-label="ここまでの道筋">
        <Fragment key={n}>
          {trail.map((x, k) => (
            <li key={k}>
              {x === at ? (
                <h1>{title(x)}</h1>
              ) : (
                <button
                  type="button"
                  data-crumb={k}
                  onClick={() => {
                    back(x);
                  }}
                >
                  {title(x)}
                </button>
              )}
            </li>
          ))}
        </Fragment>
      </ol>
      <button type="button" id="bnewbox" className="go" hidden={at?.go !== "boxes"}>
        ＋ 新しい仕入れ
      </button>
      <button type="button" id="bnew" className="go" hidden={at?.go !== "box" || !!at.d?.old}>
        ＋ 商品を登録
      </button>
      <button type="button" id="more" className="go" hidden={at?.go !== "goods" || S.adding}>
        ＋ 商品を登録
      </button>
      <LostBar />
    </div>
  );
}
/** 保存に失敗したとき。画面はそのまま残し、上の帯で言う。移ろうとしたら、先に聞く */
function LostBar() {
  lostView.useKey();
  return (
    <div id="lost" role="alert" hidden={!S.lostBy}>
      <span className="ng">保存できませんでした。</span>
      <span id="lostkeep" hidden={!!S.leaving}>
        打った内容は残っています。
      </span>
      <button
        type="button"
        id="lostgo"
        className="tlink2"
        hidden={!S.leaving}
        onClick={() => {
          const t = S.leaving;
          S.lostBy = S.leaving = S.draft = null;
          lostPaint();
          t?.click();
        }}
      >
        保存しないで移る
      </button>
      <button
        type="button"
        id="lostdo"
        className="go"
        onMouseDown={(e) => {
          e.preventDefault();
        }}
        onClick={() => {
          const again = S.lostBy;
          S.lostBy = S.leaving = null;
          lostPaint();
          again?.();
        }}
      >
        もう一度保存
      </button>
    </div>
  );
}
export function lostPaint(): void {
  document.body.classList.toggle("lost", !!S.lostBy);
  lostView.patch();
}
const SAVES = ["go", "lgo", "ggo", "rgo", "kgo", "xgo", "igo"];
const isSave = (b: HTMLElement) =>
  SAVES.includes(b.id) || (b.id === "tgo" && S.draft === null && (S.tzero || S.closing));
/** どの画面の操作よりも先に、保存の失敗と、保存しないまま移ろうとしたことを受ける */
function guard(e: MouseEvent) {
  const t = e.target as HTMLElement;
  const b = t.closest("button");
  const stop = () => {
    e.preventDefault();
    e.stopImmediatePropagation();
    lostPaint();
  };
  if (b && isSave(b)) {
    if (S.failNext) {
      S.failNext = false;
      S.lostBy = () => {
        b.click();
      };
      stop();
    } else if (S.lostBy) {
      S.lostBy = S.leaving = null;
      lostPaint();
    }
  } else if (
    S.lostBy &&
    t.closest("nav button, [data-go], [data-crumb], tr[data-name]:not(.cur)")
  ) {
    S.leaving = t;
    stop();
    $("lostdo").focus();
  }
}

// ---- 画面の行き来
/** 道筋と、左の目次の印を描き直す */
export function crumbs(): void {
  barView.redraw();
}
export function enter(x: At, way: "in" | "nav", by?: HTMLElement): void {
  const k = trail.findIndex((y) => y.go === x.go && y.d === x.d);
  trail = way === "nav" ? [x] : [...trail.slice(0, k < 0 ? undefined : k), x];
  here = keyOf(by?.dataset ?? NAVOF[x.go] ?? { go: x.go });
  document.querySelectorAll("main").forEach((m) => {
    m.hidden = m.id !== x.go;
  });
  crumbs();
}
export function goTo(t: HTMLElement, way: "in" | "nav"): void {
  const go = t.dataset.go ?? "";
  S.onceBack = null;
  if (go === "box") {
    openBox(deliveries[Number(t.dataset.d)]);
    return;
  }
  if (go === "bulk" && !t.closest("#todo")) S.kfrom = null;
  if (go === "goods") S.adding = !!t.dataset.add;
  enter(
    { go },
    way === "nav" || go === "home" || go === "boxes" ? "nav" : "in",
    way === "nav" ? t : undefined,
  );
  arriveOf(go)(t);
}
// 画面の file はこの file も読むので、2 つの表とも、関数は呼ぶときに引く
/** その画面へ移ってきたときにすること */
const arriveOf = (go: string) => {
  const screens: Record<string, (t: HTMLElement) => void> = {
    home: homeAt,
    link: linkAt,
    reprice: repriceAt,
    hist: histAt,
    bulk: bulkAt,
    backup: backupAt,
    config: configAt,
    vendor: vendorAt,
    regist: registAt,
    boxes: boxesAt,
    sales: salesAt,
    take: takeAt,
    goods: goodsAt,
    file: fileAt,
  };
  return screens[go];
};
/** 道筋で戻ったときの描き直し */
export const REPAINT: Record<string, () => void> = {
  link: () => {
    lpaint();
  },
  home: () => {
    summary();
  },
  boxes: () => {
    boxlist();
  },
  goods: () => {
    gpaint();
  },
  regist: () => {
    rpaint();
  },
  bulk: () => {
    kdraw();
  },
  file: () => {
    ipaint();
  },
  sales: () => {
    spaint();
  },
  take: () => {
    tfind();
    tpaint();
  },
  hist: () => {
    wpaint();
  },
  sheet: () => {
    sheetDraw();
  },
  vendor: () => {
    vpaint();
  },
  config: () => {
    cpaint();
  },
  backup: () => {
    upaint();
  },
  reprice: () => {
    xpaint();
  },
};
export const regTry = (): void => {
  if (reg.ok) saveReg({ at: clock() });
  summary();
};

/** −＋ と上下の矢印で、数の欄を増減する。m の商品だけは 0.1 ずつ */
function bump(box: HTMLInputElement, n: number) {
  const v = box.dataset.u === "m" ? (amount(box.value, "m") ?? 0) + n / 10 : +digits(box.value) + n;
  box.value = String(R2(Math.max(0, v)));
  box.dispatchEvent(new window.Event("input", { bubbles: true }));
}
/** どの画面にもある操作を受け始め、始めの画面を開く */
export function init() {
  lostPaint();
  document.addEventListener("click", guard, true);
  document.addEventListener("click", (e) => {
    const t = e.target as HTMLElement;
    const box = t.dataset.step && t.closest(".step")?.querySelector("input");
    if (box) bump(box, Number(t.dataset.step));
    if (t.dataset.go) goTo(t, t.closest("nav") ? "nav" : "in");
  });
  document.addEventListener("keydown", (e) => {
    const t = e.target as HTMLElement;
    if (!(e.key === "ArrowUp" || e.key === "ArrowDown") || !t.matches(".step input")) return;
    e.preventDefault();
    bump(t as HTMLInputElement, e.key === "ArrowUp" ? 1 : -1);
  });
  brows();
  paint();
  if (SCENE === "loading") {
    boot("loading");
    setTimeout(() => {
      goTo(NAV("home"), "nav");
    }, 4000);
  } else if (SCENE === "broken") boot("broken");
  else goTo(NAV("home"), "nav");
}
