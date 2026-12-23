// 下絵と移植を 1 つの HTML に並べ、同じ操作をして、全部の要素の位置と大きさを browser で比べる。
// 使い方: node src/ui/check/build.mjs <移植.html> の後に、node src/ui/check/view.mjs <移植.html> <出力.html>。
// 出力を Windows の Chrome か Edge で開くと、店の窓・いちばん小さい窓・大きい窓の順に比べ、終わると DONE と結果だけを出す。
// headless では --headless=new --virtual-time-budget=600000 --window-size=2000,2300 --dump-dom を付ける。
import fs from "node:fs";
import path from "node:path";

const mock = path.join(import.meta.dirname, "mock/nimotsu-45.html");
const quote = (f) => fs.readFileSync(f, "utf8").replace(/&/g, "&amp;").replace(/"/g, "&quot;");

/* global document -- 次の関数だけは、出力の page の中で動く。外の名は使えない */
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
  const out = ["DONE"];
  for (const [w, h] of [
    [1366, 768],
    [1280, 680],
    [1920, 1040],
  ]) {
    for (const f of frames) Object.assign(f, { width: w, height: h });
    await wait(300);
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
