import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert"; import {yes} from "../../yes.mjs";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"); const m=html.match(/<script>([\s\S]*)<\/script>/);
const w=new Window(); w.document.write(html.replace(m[0],"")); new Function("window","document",m[1])(w,w.document);
const d=w.document,$=i=>d.getElementById(i); const inp=(e,v)=>{e.value=String(v);e.dispatchEvent(new w.Event("input",{bubbles:true}))};
const nav=n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click(), P=$("ipane"), title=()=>P.querySelector("h2").textContent;
const press=t=>{const b=[...P.querySelectorAll("button")].find(b=>b.textContent.startsWith(t));assert.ok(b,t+" がない: "+P.textContent);b.click()};
const words=()=>[...d.querySelectorAll("#ilist .word")].map(x=>x.textContent), names=()=>[...$("list").children].map(r=>r.dataset.name);
const say=t=>{for(const x of d.querySelectorAll(".mk"))assert.ok(x.textContent.length<=10,x.textContent);for(const e of [P,$("iwill")])assert.ok((e.textContent.match(/。/g)||[]).length<=2,e.textContent);console.log(t,"|",$("inow").textContent,"|",title(),"|",$("iwill").textContent,$("igo").hidden?"":"[この内容で取り込む]")};
nav("ホーム");assert.doesNotMatch($("todo").textContent,/商品一覧/);
nav("商品");if($("fold")?.getAttribute("aria-pressed")==="true")$("fold").click();const before=names();$("more").click();[...$("gpane").querySelectorAll("button")].find(b=>b.textContent==="CSVから取り込む").click();
assert.equal(d.querySelector("nav [aria-current]").textContent,"商品を登録");nav("商品を登録");assert.equal($("gpane").querySelector("h2").textContent,"商品を登録");assert.equal(d.querySelectorAll("nav [aria-current]").length,1);[...$("gpane").querySelectorAll("button")].find(b=>b.textContent==="CSVから取り込む").click();say("開いた直後");assert.equal(title(),"コットン糸 赤");const cells=n=>[...P.querySelectorAll(".vs tbody tr")].find(r=>r.children[0].textContent===n), on=()=>[...P.querySelectorAll("[aria-pressed=true]")].map(b=>b.textContent).join();
const heads=()=>[...d.querySelectorAll("#ilist th")].map(x=>x.textContent);
assert.deepEqual(heads(),["店にある商品","新しい商品"]);assert.deepEqual(words().slice(0,4),["店の商品と同じ？","大きさがない","売価が違う","売価が違う"]);assert.equal(words()[7],"売価がない");
// 何と比べているかが並び、違う行だけ太い
assert.match(P.textContent,/ファイル店の商品/);assert.equal(cells("JAN").textContent,"JANなし2900000000001");assert.ok(cells("JAN").classList.contains("diff"));assert.ok(!cells("売価").classList.contains("diff"));assert.equal(cells("在庫").children[2].textContent,"1玉");assert.match(cells("メーカー").textContent,/みどり糸みどり糸/);
// 店内コードは、JAN のない商品にだけ出る
const row=n=>[...d.querySelectorAll("#ilist tr")][n].querySelector("td").click();
assert.equal(cells("店内コード"),undefined);row(6);assert.equal(cells("店内コード").textContent,"店内コード24000000000122400000000012");assert.equal(cells("JAN").textContent,"JANなしなし");row(8);assert.equal(cells("店内コード"),undefined);row(9);assert.equal(cells("店内コード").textContent,"店内コード自動で付く");assert.ok(P.querySelector("td")&&!P.querySelector(".err"));
// 決めないまま入れても、赤は二重に入らない
$("igo").click();yes($);say("決めずに入れた");nav("商品");assert.equal(names().filter(n=>n==="コットン糸 赤").length,1);assert.equal(names().length,before.length+4);
nav("ホーム");assert.match($("todo").textContent,/商品一覧.csv の商品決めることが5つ/);[...d.querySelectorAll("#todo button")].find(b=>b.dataset.go==="file").click();
// 選んだものが黒く残り、別のほうを押せば選び直せる。比べる表は消えない
press("同じ商品");assert.equal(on(),"同じ商品");assert.equal(words()[0],"変えない");assert.ok(cells("JAN"));press("別の商品");assert.equal(on(),"別の商品");assert.equal(words()[0],"新しく登録");press("同じ商品");press("次の商品へ");assert.equal(title(),"かぎ針");
assert.equal(P.querySelectorAll(".vs thead th").length,2);press("ほかの大きさ");const k=()=>P.querySelector("[data-kind]");k().value="４号";press("決める");const before2=$("iwill").textContent;assert.equal(k().closest(".two").nextElementSibling.textContent,"もう店にあります");assert.equal(d.activeElement===k(),true);inp(k(),"");assert.equal(P.querySelector(".err")===null,true);press("決める");assert.equal(P.querySelector(".err").textContent,"大きさを打つ");assert.equal(P.querySelector(".err .mk")===null,true);assert.ok(P.querySelector(".err .ng"));assert.equal($("iwill").textContent,before2);k().value="7号";press("決める");assert.equal(title(),"かぎ針 7号");
press("4号");assert.equal(title(),"かぎ針 4号");assert.equal(on(),"4号");assert.equal(P.querySelectorAll(".vs thead th").length,3);press("次の商品へ");
press("売価が違う2品とも");assert.equal(words()[3],"売価を変える");press("次の商品へ");assert.equal(title(),"丸ゴム 白");inp(P.querySelector("[data-fprice]"),"１１０");assert.equal(words()[7],"新しく登録");say("全部決めた");
$("igo").click();yes($);say("入れた");nav("商品");assert.equal(names().length,before.length+5);assert.match($("list").textContent,/160円/);nav("ホーム");assert.match($("todo").textContent,/ファスナー 20cm 白の値札160円に替える/);assert.doesNotMatch($("todo").textContent,/商品一覧/);
console.log("OK");process.exit(0)
