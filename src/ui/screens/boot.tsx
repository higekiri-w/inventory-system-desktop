// 開いている途中と、開けないとき（#boot）。ほかの画面へは行けない
import { Fragment, type MouseEvent } from "react";
import { baks } from "../data/config";
import type { Backup } from "../data/types";
import { Btn, H2, dataOf, view } from "../parts";
import { focusIn } from "../shared";
import { enter } from "./shell";

let kind: "loading" | "broken" = "loading";
/** 戻すかを聞いているバックアップ */
let to: Backup | undefined;
const bootView = view();

export function boot(k: typeof kind, b?: Backup) {
  kind = k;
  to = b;
  enter({ go: "boot" }, "nav");
  bootView.redraw();
  focusIn("bootbox", "h2");
}
function press(e: MouseEvent) {
  const { act, k } = dataOf(e) ?? {};
  if (act === "bootpick") boot("broken", baks[Number(k)]);
  if (act === "bootstop") boot("broken");
  if (act === "boottry") {
    boot("loading");
    setTimeout(() => {
      boot("broken");
    }, 1200);
  }
  if (act === "bootrun" || act === "bootend") {
    window.location.hash = "";
    window.location.reload();
  }
}
function Body() {
  if (kind === "loading") return <h2>開いています</h2>;
  if (to)
    return (
      <>
        <H2>{`${to.day} ${to.at}に戻しますか`}</H2>
        <p>この後に入れた仕入れや廃棄は消えます。開けないので、何が消えるかは数えられません。</p>
        <p>売上は、レジから自動で受け取り直します。</p>
        <div className="ask">
          <Btn act="bootrun">この時点に戻す</Btn>
          <Btn act="bootstop" cls="undo drop">
            やめる
          </Btn>
        </div>
      </>
    );
  return (
    <>
      <H2 cls="ng">データを開けません</H2>
      <p>レジの会計は、このまま続けられます。</p>
      <div className="ask">
        <Btn act="boottry" cls="main">
          もう一度開く
        </Btn>
      </div>
      <h3>それでも開けないときは、バックアップから戻します</h3>
      {baks.map((b, k) => (
        <button type="button" className="pick2" data-act="bootpick" data-k={k} key={k}>
          {`${b.day} ${b.at}`}
        </button>
      ))}
      <p className="bare" style={{ marginTop: 20 }}>
        <Btn act="bootend" cls="undo">
          見本：ふだんの見本に戻す
        </Btn>
      </p>
    </>
  );
}
export function Boot() {
  const n = bootView.useKey();
  return (
    <main id="boot" className="split one" hidden>
      <div className="left">
        {/* eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-noninteractive-element-interactions -- 中のボタンの操作を、ここでまとめて受ける */}
        <div
          id="bootbox"
          role="status"
          className={n ? (kind === "loading" ? "wait" : "") : undefined}
          onClick={press}
        >
          <Fragment key={n}>{n > 0 && <Body />}</Fragment>
        </div>
      </div>
    </main>
  );
}
