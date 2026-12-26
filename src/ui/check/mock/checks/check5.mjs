import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"); const m=html.match(/<script>([\s\S]*)<\/script>/);
const w=new Window(); w.document.write(html.replace(m[0],"")); new Function("window","document",m[1])(w,w.document);
const d=w.document,$=i=>d.getElementById(i); const inp=(e,v)=>{e.value=String(v);e.dispatchEvent(new w.Event("input",{bubbles:true}))};
const key=(e,k)=>e.dispatchEvent(new w.KeyboardEvent("keydown",{key:k,bubbles:true}));
const nav=n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click();
const R=n=>[...$("tlist").children].find(r=>r.dataset.name===n), I=n=>R(n).querySelector("input"), title=()=>$("tpane").querySelector("h2").textContent, big=()=>$("tpane").querySelector(".big").textContent, word=n=>R(n).querySelector(".word").textContent;
nav("棚卸し"); assert.equal(d.activeElement===I("かぎ針 4号"),true); $("tall").click(); I("かぎ針 4号").focus(); console.log("始め:",$("tnow").textContent,"|",$("twill").textContent); assert.equal(title(),"かぎ針 4号"); assert.equal(d.activeElement===I("かぎ針 4号"),true); assert.ok($("tgo").hidden);
// Enter で保存して下へ。差が出る
inp(I("かぎ針 4号"),2); assert.equal(big(),"アプリの数1→数えた数2本"); assert.equal($("tgo").textContent,"保存して次へ"); key(d.activeElement,"Enter"); assert.equal(word("かぎ針 4号"),"1本多かった"); console.log("次:",title(),"|",$("twill").textContent);
// 別の行へ移っても保存される。大きすぎる数は保存しない
inp(I("コットン糸 赤"),0); I("コットン糸 赤").focus(); inp(d.activeElement,0); I("コットン糸 青").focus(); assert.equal(I("コットン糸 赤").value,"0"); assert.match(word("コットン糸 赤"),/1玉少なかった/);
inp(d.activeElement,"2900000000010"); assert.match(word("コットン糸 青"),/大きすぎる/); I("コットン糸 白").focus(); assert.equal(word("コットン糸 青"),""); assert.equal(I("コットン糸 青").value,"");
// 番号を読む→打つ→検索欄へ戻る
$("tq").focus(); inp($("tq"),"2900000000010"); key($("tq"),"Enter"); assert.equal(title(),"ファスナー 20cm 白"); assert.match($("tpane").textContent,/数えた日に、1本売れて/); inp(d.activeElement,6); key(d.activeElement,"Enter"); assert.equal(d.activeElement===$("tq"),true); assert.equal(word("ファスナー 20cm 白"),"");
// ボタンでも保存できる、0 にする
I("コットン糸 青").focus(); inp(d.activeElement,2); $("tgo").click(); assert.equal(I("コットン糸 青").value,"2");
{ const z=title(); assert.notEqual(z,"コットン糸 青"); $("tpane").querySelector("[data-act=zero]").click(); assert.equal(I(z).value,"0"); }
$("tleft").click(); console.log("まだ:",[...$("tlist").children].map(r=>r.dataset.name).join("/")); $("tall").click();
nav("ホーム"); assert.match($("todo").textContent,/2026年の棚卸しあと\d品/); [...d.querySelectorAll("#todo button")].find(b=>b.dataset.go==="take").click();
for (const r of [...$("tlist").children]) { const e=r.querySelector("input"); if(!e.value){e.focus();inp(e,3);key(e,"Enter");} }
console.log("全部:",$("tnow").textContent,"|",$("tgo").textContent); assert.equal($("tgo").textContent,"棚卸しを終える"); $("tgo").click(); console.log("確認:",$("tpane").textContent.replace(/\s+/g," ")); assert.equal($("tgo").textContent,"この額で終える");
$("tpane").querySelector("[data-act=stay]").click(); assert.equal($("tgo").textContent,"棚卸しを終える"); $("tgo").click(); $("tgo").click(); assert.match($("tnow").textContent,/終わりました/); assert.ok(I("コットン糸 赤").readOnly);
nav("ホーム"); assert.match($("todo").textContent,/2026年の棚卸し一覧の紙を刷っていません/); nav("商品"); inp($("q"),"コットン糸 青"); assert.equal($("gpane").querySelector(".big").textContent,"2玉"); assert.match($("gpane").textContent,/棚卸しで数えた/); console.log("OK");process.exit(0)
