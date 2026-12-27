// 店の版の入口。商品と取引先を読み終えてから、画面を開く
import "./ui/next.css";
import type { ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { load } from "./ui/data/load";

const box = document.getElementById("root");
if (!box) throw new Error("#root がない");
const root = createRoot(box);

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
    console.error(e);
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
  try {
    ui.start(root);
  } catch (e) {
    console.error(e); // 初めの画面を描けなかった。その画面は Catch が受けてあり、ほかの画面は使える
  }
}
void open();
