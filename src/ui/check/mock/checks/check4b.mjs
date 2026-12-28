import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert"; import {yes} from "../../yes.mjs";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"); const m=html.match(/<script>([\s\S]*)<\/script>/);
const w=new Window(); w.document.write(html.replace(m[0],"")); new Function("window","document",m[1])(w,w.document);
const d=w.document,$=i=>d.getElementById(i); const inp=(e,v)=>{e.value=String(v);e.dispatchEvent(new w.Event("input",{bubbles:true}))};
const key=(e,k)=>e.dispatchEvent(new w.KeyboardEvent("keydown",{key:k,bubbles:true}));
const nav=n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click();
const names=()=>[...d.querySelectorAll("#list tr[data-name]")].map(r=>r.dataset.name), title=()=>$("gpane").querySelector("h2").textContent, bigt=()=>$("gpane").querySelector(".big").textContent;
const act=a=>$("gpane").querySelector(`[data-act=${a}]`).click(), job=v=>inp($("gpane").querySelector("[data-job]"),v);
// 仕入れで入れた数が「商品」に出る
nav("商品"); assert.equal(names().length,16); assert.ok(d.activeElement===$("q")); nav("仕入れ"); $("blist").querySelector("[data-d] td").click(); $("go").click();yes($,1);
nav("商品"); assert.equal(names().length,16); inp($("q"),"こっとん 赤"); assert.deepEqual(names(),["コットン糸 赤"]); assert.equal(title(),"コットン糸 赤"); assert.equal(bigt(),"3玉"); assert.match($("gpane").textContent,/今日 仕入れた＋2/);
// 番号と Enter、上下の矢印
inp($("q"),"2900000000009"); key($("q"),"Enter"); assert.equal(title(),"かぎ針 4号"); inp($("q"),"かぎ針"); key($("q"),"ArrowDown"); console.log("矢印の後:",title(),names().join("/"));
inp($("q"),"ぞんざいしない"); assert.equal($("list").textContent,"「ぞんざいしない」に合う商品はありません。"); assert.equal($("gpane").textContent,"合う商品はありませんぞんざいしない");
// 捨てた: 在庫より多くは引けない、引ける、取り消せる
inp($("q"),"コットン糸 赤"); act("loss"); job(9); assert.equal($("ggo").hidden,true); assert.match($("gpane").querySelector(".ask .err").textContent,/在庫より多い/); job("１"); assert.equal(bigt(),"今の在庫3→引いた後2玉"); assert.equal($("ggo").textContent,"在庫から引く"); console.log("下の帯:",$("gwill").textContent); $("ggo").click(); assert.equal(bigt(),"前3→後2玉"); $("gpane").querySelector("[data-un]").click(); assert.equal(bigt(),"3玉");
// 絞り込みを開いて閉じても、打った数と訳は残る
const box=()=>$("gpane").querySelector("[data-job]"),fold=()=>{$("nopen").click();$("nclose").click()}; act("loss"); job(9); fold(); assert.equal(box().value,"9"); assert.match($("gpane").textContent,/在庫より多い/); assert.equal($("ggo").hidden,true); job(1); fold(); assert.equal(box().value,"1"); assert.equal(bigt(),"今の在庫3→引いた後2玉"); assert.equal($("ggo").hidden,false); act("stop"); act("price"); job(700); fold(); assert.equal(box().value,"700"); assert.equal($("ggo").hidden,false); act("stop"); act("price"); assert.equal(box().value,""); assert.equal($("ggo").hidden,true); act("stop");
act("count"); job(0); assert.equal($("ggo").hidden,false); job(3); assert.equal($("ggo").hidden,true); act("stop");
// 絞り込みを開いている間は、見えない数を決めるボタンが無い。廃棄の 0 は、在庫より多いと言わない
act("loss"); job(0); assert.match($("gpane").textContent,/数を打つ/); job(1); $("nopen").click(); assert.equal($("ggo").hidden,true); $("nclose").click(); assert.equal($("ggo").hidden,false); act("stop");
// 打っていない欄は、取り消した後の在庫で開き直す。打ちかけなら残す。ばらす数や備考の途中で取り消しても、打った字は残る
const undo=()=>$("list").querySelector("[data-un]").click(); for(const v of ["",7]){act("count");job(9);$("ggo").click();act("count");assert.equal(box().value,"9");if(v)job(v);undo();assert.equal(box().value,String(v||3));assert.equal($("ggo").hidden,!v);act("stop")}
act("count"); job(9); $("ggo").click(); act("noteedit"); inp($("gpane").querySelector("[data-note]"),"夏物"); undo(); assert.equal($("gpane").querySelector("[data-note]").value,"夏物"); assert.equal(bigt(),"3玉"); act("noteno");
// 売価を変えると、値札がホームに残り、替えると消える
act("price"); job(520); assert.equal(bigt(),"今の売価500→新しい売価520円"); $("ggo").click(); console.log("下の帯:",$("gwill").textContent);
nav("ホーム"); assert.match($("todo").textContent,/コットン糸 赤の値札520円に替える/); const n=$("todo").children.length; [...d.querySelectorAll("#todo button")].at(-1).click(); assert.equal(title(),"コットン糸 赤"); act("tagged"); nav("ホーム"); assert.equal($("todo").children.length,n-1);
console.log("OK");process.exit(0)
