// 店の版の入口。商品と取引先を読み終えてから、画面を開く
import "./ui/next.css";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { tell } from "./ui/data/fail";
import { load } from "./ui/data/load";

const box = document.getElementById("root");
if (!box) throw new Error("#root がない");
const root = createRoot(box, {
  onCaughtError: (e, { componentStack }) => void tell("draw", e, componentStack),
});
window.addEventListener("error", (e) => void tell("error", e.error));
window.addEventListener("unhandledrejection", (e) => void tell("promise", e.reason));

/** 窓の ×。画面を開くまでは無く、そのまま閉じる */
let shut: ((bye: () => void) => void) | undefined;
/** × の受け口を 1 つ置く。壊れたら、止めずに閉じる（D-153 の (4)） */
async function watch() {
  const bye = () => void getCurrentWindow().destroy();
  try {
    await getCurrentWindow().onCloseRequested((e) => {
      if (!shut) return;
      try {
        shut(bye);
      } catch (x) {
        void tell("close", x);
        return;
      }
      e.preventDefault();
    });
    sessionStorage.setItem("shut", "1");
  } catch (e) {
    console.error(e);
    // 読み直した後は、前の受け口が裏側に残り、× が効かない
    if (sessionStorage.getItem("shut")) bye();
  }
}
void watch();

/** 窓の真ん中に出す。wait は、読んでいる間 */
const show = (children: ReactNode, wait = false) => {
  root.render(
    <main id="boot" className="split one">
      <div className="left">
        <div id="bootbox" role="status" className={wait ? "wait" : ""}>
          {children}
        </div>
      </div>
    </main>,
  );
};
async function open() {
  show(<h2>開いています</h2>, true);
  try {
    await load();
  } catch (e) {
    void tell("open", e);
    show(
      <>
        <h2 className="ng">データを読めませんでした</h2>
        <p>{e instanceof Error ? e.message : String(e)}</p>
        <div className="ask">
          <button type="button" className="main" onClick={() => void open()}>
            もう一度読む
          </button>
        </div>
      </>,
    );
    return;
  }
  // 画面の file は、読み込まれた時に商品を取る。読み終えるまで読み込まない
  const ui = await import("./ui/start").catch((e: unknown) => {
    void tell("import", e);
  });
  if (!ui) {
    show(
      <>
        <h2>この画面を開けません</h2>
        <p>アプリを閉じて、開き直してください。</p>
      </>,
    );
    return;
  }
  shut = ui.shut;
  try {
    ui.start(root);
  } catch (e) {
    void tell("start", e); // 初めの画面を描けなかった。その画面は Catch が受けてあり、ほかの画面は使える
  }
}
void open();
