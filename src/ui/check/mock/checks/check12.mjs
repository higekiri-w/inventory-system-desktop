import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"); const m=html.match(/<script>([\s\S]*)<\/script>/);
const w=new Window(); w.document.write(html.replace(m[0],"")); new Function("window","document",m[1])(w,w.document);
const d=w.document,$=i=>d.getElementById(i),nav=n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click(),P=$("rpane");
const inp=(id,v)=>{$(id).value=v;$(id).dispatchEvent(new w.Event("input",{bubbles:true}));look()}, sel=(id,v)=>{$(id).value=v;$(id).dispatchEvent(new w.Event("change",{bubbles:true}))};
const press=t=>{const b=[...P.querySelectorAll("button")].find(b=>b.textContent.startsWith(t));assert.ok(b,t+" がない: "+P.textContent);b.click();look()}, errs=()=>[...d.querySelectorAll("#form .err")].map(x=>x.textContent);
const look=()=>{for(const x of d.querySelectorAll(".mk"))assert.ok(x.textContent.length<=10,x.textContent);for(const e of [P,$("rwill")])assert.ok((e.textContent.match(/。/g)||[]).length<=2,e.textContent)};
nav("商品を登録");[...$("gpane").querySelectorAll("button")].find(b=>b.textContent.startsWith("1つずつ登録")).click();assert.equal(d.querySelector("nav [aria-current]").textContent,"商品を登録");assert.ok(d.activeElement===$("rjan"));look();
$("rgo").click();assert.deepEqual(errs(),["JANを読むか「JANがない」","商品名を打つ","部門を選ぶ","原価を打つ","売価を打つ"]);assert.ok(d.activeElement===$("rjan"));
// 店にあるJAN: 並べて知らせ、二重に登録しない
inp("rjan","２９０００００００00０1");assert.match(P.textContent,/もう店にあります商品コットン糸 赤/);inp("rjan","12345");$("rgo").click();assert.equal(errs()[0],"8桁か13桁です");
// 似た商品から写す: 打つのは色だけ
inp("rjan","2900000000555");inp("rname","こっとん");press("コットン糸");assert.equal($("rprice").value,"500");assert.equal($("rdept").value,"糸");assert.equal($("runit").value,"玉");assert.ok(d.activeElement===$("rcolor"));assert.equal($("rmk").textContent,"みどり糸");assert.match(P.textContent,/消費税 10%問屋 みどり糸店/);
inp("rcolor","赤");$("rgo").click();assert.match(P.textContent,/もう店にあります/);inp("rcolor","225");assert.doesNotMatch(P.textContent,/もう店にあります/);inp("rqty","4");const plus=$("rqty").closest(".step").lastElementChild;{const u=$("runit").value;sel("runit","m");inp("rqty","9999.01");$("rqty").dispatchEvent(new w.KeyboardEvent("keydown",{key:"ArrowDown",bubbles:true}));assert.equal($("rqty").value,"9998.91");sel("runit",u);inp("rqty","10000");$("rqty").closest(".step").firstElementChild.click();assert.equal($("rqty").value,"9999");inp("rqty","4")}plus.click();plus.click();assert.equal($("rqty").value,"6");assert.equal($("rwill").textContent,"そろいました。");
nav("ホーム");assert.match($("todo").textContent,/商品の登録コットン糸 225を、まだ登録していません/);[...d.querySelectorAll("#todo button")].find(b=>b.dataset.go==="regist").click();assert.equal($("rcolor").value,"225");
$("rgo").click();look();assert.match(P.textContent,/登録しました商品コットン糸 225売価500円店の在庫6玉JAN2900000000555/);press("＋ 色違いの商品");assert.equal($("rname").value,"コットン糸");assert.equal($("rcolor").value,"");assert.equal($("rjan").value,"");assert.equal($("rprice").value,"500");assert.equal($("rqty").value,"0");assert.ok(d.activeElement===$("rjan"));
inp("rjan","2900000000556");inp("rcolor","30");$("rgo").click();press("＋ 新しい商品");assert.equal($("rname").value,"");assert.equal($("rmk").textContent,"選ぶ");
// メーカーは一覧から選び、無ければ問屋と一緒に足す
assert.doesNotMatch($("rdept").textContent,/食品|トワニー/);sel("rdept","");$("rmk").click();const mq=()=>P.querySelector("[data-mq]");mq().value="竹";mq().dispatchEvent(new w.Event("input",{bubbles:true}));press("竹針工房");assert.equal($("rdept").value,"手芸等材料");
$("rmk").click();mq().value="つばめ針";mq().dispatchEvent(new w.Event("input",{bubbles:true}));press("＋ 新しいメーカー「つばめ針」");press("さくら手芸");assert.equal($("rmk").textContent,"つばめ針");assert.match(P.textContent,/問屋 さくら手芸/);
// JANがない: 店内コードが付く
$("rnojan").click();assert.match(P.textContent,/店内コードは、登録すると付きます/);inp("rname","とじ針");sel("rdept","手芸等材料");inp("rcost","120");inp("rprice","２２０");$("rgo").click();assert.match(P.textContent,/店内コード2400000000201/);press("この商品を見る");assert.equal($("gpane").querySelector("h2").textContent,"とじ針");nav("ホーム");assert.doesNotMatch($("todo").textContent,/商品の登録/);
nav("商品");if($("fold")?.getAttribute("aria-pressed")==="true")$("fold").click();const L=[...$("list").children].filter(r=>r.dataset.name.startsWith("コットン糸")).map(r=>r.dataset.name.slice(6));assert.ok(L.indexOf("30")<L.indexOf("225"),L.join());
nav("取引先");assert.match($("vlist").textContent,/つばめ針さくら手芸1/);$("vh").click();assert.match($("vlist").textContent,/みどり糸店20日3/);const V=t=>[...$("vpane").querySelectorAll("button")].find(b=>b.textContent.includes(t)).click();V("月末");assert.match($("vlist").textContent,/みどり糸店月末/);$("vadd").click();V("足す");assert.equal($("vpane").querySelector(".err").textContent,"名前を打つ");console.log("OK");process.exit(0)
