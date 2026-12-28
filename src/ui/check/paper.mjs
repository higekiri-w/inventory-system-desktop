// 刷る紙の書体（D-198 の 4、D-220 の 4）。画面の書体を替えても、紙は前のまま。番号は幅の狭い BIZ UDゴシックで、替えると紙が増える
// 使い方: node src/ui/check/build.mjs <アプリ.html> の後に、node src/ui/check/paper.mjs <アプリ.html>
import assert from "node:assert";
import { open } from "./open.mjs";
import { yes } from "./yes.mjs";

// 確認の窓は、出てすぐの操作を受けない。時計を、読むたびに 1 秒進める
let clock = Date.now();
Date.now = () => (clock += 1000);

const NO = '"BIZ UDGothic", "BIZ UDゴシック", monospace';
const WORD = '"BIZ UDPGothic", "BIZ UDPゴシック", "Noto Sans JP", sans-serif';
const { w, d, $, click, put, enter } = await open();
const go = (name) => click(d.querySelector(`nav [data-go=${name}]`));
/** 紙の中の、字の在る部品を全部見る。nos は、番号の升が在る紙か */
const see = (name, id, nos) => {
  const all = [...$(id).querySelectorAll("*")].filter((e) =>
    [...e.childNodes].some((n) => n.nodeType === 3 && n.data.trim()),
  );
  const no = all.filter((e) => /^\d{8,13}$/.test(e.textContent.trim()));
  assert.equal(no.length > 0, nos, `${name}: 番号の升`);
  assert.ok(
    all.some((e) => /円$/.test(e.textContent)),
    `${name}: 額が無い`,
  );
  for (const e of all)
    assert.equal(
      w.getComputedStyle(e).fontFamily,
      no.includes(e) ? NO : WORD,
      `${name}の「${e.textContent}」の書体`,
    );
};

go("sales");
click($("sgo"));
see("日報", "paper", true);
go("sales");
click($("smonth"));
click($("sgo"));
see("月の紙", "paper", false);
go("hist");
click($("wpaper"));
see("仕入れと廃棄の紙", "ppaper", false);
// 1 つだけ数え、残りを全部「在庫なし」にして、棚卸しを終える
go("take");
put(d.querySelector("#tlist input"), 1);
enter(d.querySelector("#tlist input"));
click($("tzerob"));
for (let e; (e = d.querySelector("#tlist .chk[aria-pressed=false]")); ) click(e);
click($("tgo"));
yes($, d.querySelectorAll("#cdlg .need").length);
click($("tgo"));
click($("tgo"));
click(d.querySelector("#tpane [data-act=tpaper]"));
see("棚卸しの一覧", "ppaper", true);
console.log("OK");
process.exit(0);
