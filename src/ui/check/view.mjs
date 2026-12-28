// 下絵と移植を 1 つの HTML に並べ、同じ操作をして、全部の要素の位置と大きさを browser で比べる。
// 使い方: node src/ui/check/build.mjs <移植.html> の後に、node src/ui/check/view.mjs <移植.html> <出力.html>。
// 出力を Windows の Chrome か Edge で開くと、店の窓・開くときの幅・大きい窓・いちばん小さい窓の順に比べ、終わると DONE と結果だけを出す。
// headless では --headless=new --virtual-time-budget=600000 --window-size=2000,2300 --dump-dom を付ける。
import fs from "node:fs";
import path from "node:path";
import { embed } from "./fonts.ts";

const mock = path.join(import.meta.dirname, "mock/nimotsu-46.html");
const quote = (f) =>
  embed(fs.readFileSync(f, "utf8")).replace(/&/g, "&amp;").replace(/"/g, "&quot;");

/* global document, DataTransfer -- 次の関数だけは、出力の page の中で動く。外の名は使えない */
async function compare() {
  const frames = [...document.querySelectorAll("iframe")];
  const docs = () => frames.map((f) => f.contentDocument);
  // 描き直しでなく時間で待つ。headless は、画面を描かずに時計だけを進めることがある
  const wait = (ms) => new Promise((done) => setTimeout(done, ms));
  const shown = (d) =>
    [...d.body.querySelectorAll("*")].filter(
      (e) => e.id !== "root" && e.tagName !== "SCRIPT" && e.getClientRects().length,
    );
  const name = (e) =>
    `<${e.tagName.toLowerCase()}${e.id && ` #${e.id}`}> ${e.textContent.trim().slice(0, 20)}`;
  // 書体は、使う字が出てから読まれる。先に読み、控えの書体で比べない
  for (const d of docs())
    for (const weight of [400, 700]) {
      const got = await d.fonts.load(`${weight} 18px "Bundled Noto Sans JP"`);
      if (!got.length) throw new Error(`太さ ${weight} の書体が無い`);
    }
  const out = ["DONE"];
  for (const [w, h] of [
    [1366, 768],
    [1280, 680],
    [1920, 1040],
    [960, 600],
  ]) {
    for (const f of frames) Object.assign(f, { width: w, height: h });
    await wait(300);
    // 右の枠の幅は、前にこの browser で開いた page の物が残る。下絵とそろえる
    for (const d of docs())
      for (const key of [...Array(13).fill("ArrowRight"), ...Array(5).fill("ArrowLeft")])
        d.getElementById("grip").dispatchEvent(
          new d.defaultView.KeyboardEvent("keydown", { key, bubbles: true }),
        );
    let n = 0;
    const bad = [];
    const look = async (at) => {
      await wait(30);
      const [x, y] = docs().map(shown);
      if (x.length !== y.length) bad.push(`${at}: 要素の数 ${x.length} と ${y.length}`);
      for (const [k, e] of x.entries()) {
        if (!y[k]) break;
        n++;
        const [p, q] = [e, y[k]].map((z) => z.getBoundingClientRect());
        const d = ["left", "top", "width", "height"].filter((z) => Math.abs(p[z] - q[z]) > 0.5);
        if (d.length)
          bad.push(`${at}: ${name(e)} ${d.map((z) => `${z} ${p[z]}→${q[z]}`).join(" ")}`);
      }
    };
    const nav = (d) => [...d.querySelectorAll("nav button")];
    const rows = (d) => [...d.querySelectorAll("main:not([hidden]) tbody tr")];
    for (const [k, b] of nav(docs()[0]).entries()) {
      if (b.dataset.go === "backup") continue; // 店のデータにつないだので、下絵と比べない（record.mjs と同じ）
      const go = () => docs().forEach((d) => nav(d)[k].click());
      go();
      await look(b.textContent);
      const m = Math.min(rows(docs()[0]).length, 6);
      for (let r = 0; r < m; r++) {
        docs().forEach((d) => rows(d)[r]?.querySelector("td")?.click());
        await look(`${b.textContent} ${r + 1}行目`);
        go();
      }
    }
    const each = (f) => docs().forEach(f);
    const id = (d, x) => d.getElementById(x);
    const press = (at, t) => at.find((b) => b.textContent.trim().startsWith(t)).click();
    const to = (t) => each((d) => press(nav(d), t));
    const put = (d, css, v) => {
      d.querySelector(css).value = v;
      d.querySelector(css).dispatchEvent(new d.defaultView.Event("input", { bubbles: true }));
    };
    /** 打つ欄に焦点を置いて入れ、欄の幅を超えない。打っている間だけ、枠が太くなる欄がある */
    const fits = (all, v) =>
      each((d) => {
        for (const css of all) {
          d.querySelector(css).focus();
          const e = d.querySelector(css);
          if (!e.matches(":focus")) throw new Error(`${css} に焦点が無い。page を前に出して流す`);
          const was = e.value;
          e.value = v;
          if (e.scrollWidth > e.clientWidth) bad.push(`${css} で ${v} が欠ける`);
          e.value = was;
          e.blur();
        }
      });
    /** 窓を出し、出たのを見てから比べる。閉じるのは直に行う（出てから 0.5 秒は、ボタンを押せない） */
    const win = async (go, title, sum, more) => {
      each((d) => id(d, go).click());
      each((d) => {
        const now = `${id(d, "cdlg").open} ${id(d, "cdlgt").textContent} ${id(d, "csum").textContent}`;
        if (!now.startsWith(`true ${title} `) || !now.includes(sum))
          throw new Error(`窓が違う: ${now}`);
      });
      await more();
      each((d) => {
        const wide = [...d.querySelectorAll("#crows td.num")].find(
          (e) => e.scrollWidth > e.clientWidth,
        );
        if (wide) bad.push(`窓の ${wide.textContent} が、となりの列に出る`);
        for (const e of d.querySelectorAll("#cheads th")) {
          const text = d.createRange();
          text.selectNodeContents(e);
          if (text.getClientRects().length > 1) bad.push(`窓の見出し ${e.textContent} が折れる`);
        }
      });
      each((d) => id(d, "cdlg").close());
      each((d) => {
        if (id(d, "cdlg").open) throw new Error("窓が閉じない");
      });
    };
    to("棚卸し");
    fits(["#tlist td.arrived input"], "9999");
    // 在庫なしに選んだ商品の、状態の言葉
    each((d) => id(d, "tzerob").click());
    each((d) => {
      for (let b; (b = d.querySelector("#tlist .chk[aria-pressed=false]")); ) b.click();
    });
    await look("在庫なしを選んだ後");
    each((d) => {
      for (const e of d.querySelectorAll("#tlist .word"))
        if (e.scrollWidth > e.clientWidth) bad.push(`状態の「${e.textContent}」が欄を出る`);
    });
    to("売価の一括変更");
    each((d) => {
      put(d, "#xq", "ファスナー 20cm 紺");
      d.querySelector("#xhits button").click();
    });
    fits(["#xlist [data-f=price]", "#xlist [data-f=cost]"], "99999");
    each((d) => d.querySelector("#xlist [data-del]").click());
    // 右の面の、−＋の付いた欄と、大きい売価
    to("売上");
    each((d) => {
      d.querySelector('#slist [data-no="1047"] td').click();
      if (!d.querySelector("#spane [data-shelf]"))
        press([...d.querySelectorAll("#spane button")], "店の商品");
    });
    fits(["#spane [data-shelf]"], "9999");
    to("商品");
    each((d) => {
      d.querySelector('#list [data-name="Dカン 15mm 10個入り"] td').click();
      d.querySelector("#gpane [data-act=cut]").click();
    });
    for (const v of ["9999", "12.55"]) fits(["#gpane [data-cut=n]"], v);
    each((d) => {
      d.querySelector("#gpane [data-act=cutstop]").click();
      d.querySelector("#gpane [data-act=price]").click();
      put(d, "#gpane [data-job]", "99999");
      const big = d.querySelector("#gpane .big");
      if (big.scrollWidth > big.clientWidth) bad.push(`${big.textContent} が枠を出る`);
      d.querySelector("#gpane [data-act=stop]").click();
    });
    // 確認の窓。仕入れと、まとめて登録の 40 商品。合計とボタンはいつも窓の中にあり、一覧だけが動く
    to("仕入れ");
    each((d) => d.querySelector("#blist [data-d] td").click());
    fits(["#rows input"], "9999");
    each((d) => d.querySelector('#rows [data-k="3"] td').click());
    each((d) => d.querySelector("#pane [data-act=change]").click());
    fits(["#pane [data-price]"], "99999");
    each((d) => d.querySelector("#pane [data-act=reprice]").click());
    // 9 桁の金額（9999 玉 × 99999円）
    each((d) => {
      put(d, '#rows [data-k="2"] input', "9999");
      d.querySelector("#pane [data-act=costedit]").click();
      put(d, "#pane [data-cost]", "99999");
      d.querySelector("#pane [data-act=costok]").click();
    });
    await win("go", "この内容で在庫に入れますか", "4商品", () => look("仕入れの窓"));
    each((d) => d.querySelector('nav [data-add="1"]').click());
    each((d) => press([...d.querySelectorAll("#gpane button")], "まとめて登録"));
    const lines = Array.from(
      { length: 40 },
      (_, k) => `見本 ${k}号\t${k ? 100 : 10}\t50\t1\t雑貨\t個`,
    );
    // 長い名と、5 桁の金額
    lines[1] = "やわらかいウールの並太毛糸 お徳用の大きな玉 100g\t99999\t88888\t9999\t雑貨\t個";
    each((d) => {
      const clipboardData = new DataTransfer();
      clipboardData.setData(
        "text/plain",
        ["商品名\t売価\t原価\t数量\t部門\t単位", ...lines].join("\n"),
      );
      const e = new d.defaultView.ClipboardEvent("paste", {
        bubbles: true,
        cancelable: true,
        clipboardData,
      });
      d.querySelector("#klist input").dispatchEvent(e);
    });
    fits(["#klist [data-c=price]", "#klist [data-c=cost]"], "99999");
    fits(["#klist [data-c=qty]"], "9999");
    fits(["#klist [data-c=maker]"], "あさひ金具");
    await win("kgo", "この内容で登録しますか", "40商品", async () => {
      for (const at of [0, 1e6]) {
        each((d) => Object.assign(id(d, "clst"), { scrollTop: at }));
        await look(`40 商品の窓 ${at ? "終わり" : "初め"}`);
        each((d) => {
          const list = id(d, "clst");
          const inside = ["cdlgt", "csum", "cleft", "cstop", "cgo"].every((x) => {
            const r = id(d, x).getBoundingClientRect();
            return r.height > 0 && r.top >= 0 && r.bottom <= h && r.right <= w;
          });
          if (!inside) bad.push("合計かボタンが、窓の外へ出た");
          if (list.scrollHeight <= list.clientHeight || !!list.scrollTop !== !!at)
            bad.push("一覧が動かない");
          if (list.scrollWidth > list.clientWidth) bad.push("一覧が横にはみ出した");
        });
      }
    });
    // レジ合わせの窓。売価の列が 3 つ並ぶ
    to("設定");
    each((d) => press([...d.querySelectorAll("#clist button")], "見本の場面"));
    each((d) => press([...d.querySelectorAll("#cpane button")], "レジと違う値段が多いとき"));
    to("ホーム");
    each((d) => d.querySelector("#todo [data-go=link]").click());
    await win("lgo", "レジの売価を、アプリに合わせますか", "商品", () => look("レジ合わせの窓"));
    // 次の大きさのために、貼った行を消す
    each((d) => {
      while (d.querySelectorAll("#klist tr").length > 1)
        d.querySelector("#klist [data-del]").click();
    });
    each((d) => d.querySelector("#klist [data-del]").click());
    out.push(`${w}x${h}: ${n} 個の位置と大きさを比べた。違い ${bad.length}`, ...bad.slice(0, 60));
  }
  document.body.innerHTML = "<pre></pre>";
  document.body.firstChild.textContent = out.join("\n");
}

const [app, out] = process.argv.slice(2);
fs.writeFileSync(
  out,
  `<!doctype html><meta charset="utf-8"><title>下絵と移植の見比べ</title><body>
${[mock, app].map((f) => `<iframe srcdoc="${quote(f)}"></iframe>`).join("\n")}
<script>
${compare}
addEventListener("load", () => compare().catch((e) => { document.body.innerHTML = "<pre></pre>"; document.body.firstChild.textContent = "ERROR " + e.stack; }));
</script>`,
);
