import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"); const m=html.match(/<script>([\s\S]*)<\/script>/);
const w=new Window(); w.document.write(html.replace(m[0],"")); new Function("window","document",m[1])(w,w.document);
const d=w.document,$=i=>d.getElementById(i),nav=n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click(),G=$("gpane"),gp=t=>{const b=[...G.querySelectorAll("button")].find(b=>b.textContent.startsWith(t));assert.ok(b,t+": "+G.textContent);b.click();assert.ok((G.textContent.match(/。/g)||[]).length<=2,G.textContent)};
const rows=()=>[...$("list").children].map(r=>r.textContent.trim()), row=t=>{const r=[...$("list").children].find(r=>r.textContent.trim().startsWith(t));assert.ok(r,rows().join("/"));r.querySelector("td").click()};
nav("商品");assert.equal($("gsort").value,"name");$("gsort").value="fold";$("gsort").dispatchEvent(new w.Event("change"));console.log(rows().join(" / "));
// まとめて見る: 色違いは1行。合計は中身と合い、押すと色ごとの在庫が出る
assert.ok(rows().some(t=>/^コットン糸5色みどり糸9玉500円3?つ?/.test(t)));row("コットン糸");assert.match(G.textContent,/コットン糸みどり糸、5色店の在庫の合計9玉/);assert.equal([...G.querySelectorAll(".mates b")].reduce((n,b)=>n+Number(b.textContent),0),9);gp("赤");assert.equal(G.querySelector("h2").textContent,"コットン糸 赤");
// 大きさの違うファスナーは別のまとまり、大きさだけのかぎ針は1行
assert.ok(rows().some(t=>t.startsWith("ファスナー20cm2色")));assert.ok(rows().some(t=>t.startsWith("ファスナー30cm紺")));assert.ok(rows().some(t=>/^かぎ針3つ/.test(t)));
// 探すと1つずつに戻る
$("q").value="こっとん";$("q").dispatchEvent(new w.Event("input",{bubbles:true}));assert.equal($("list").querySelectorAll("[data-name]").length,5);
// 知らせる数は仲間にも同じに付けられる
gp("知らせる数を変える");G.querySelector("[data-lown]").value="4";gp("仲間の5商品も同じに");$("q").value="";$("q").dispatchEvent(new w.Event("input",{bubbles:true}));row("コットン糸");gp("黒");assert.match(G.textContent,/知らせる数4玉以下/);
// 似た商品から写すと、決まりも付く
nav("商品を登録");gp("1つずつ登録");const inp=(id,v)=>{$(id).value=v;$(id).dispatchEvent(new w.Event("input",{bubbles:true}))};inp("rjan","2900000000777");inp("rname","コットン糸");[...$("rpane").querySelectorAll("button")].find(b=>b.textContent.startsWith("コットン糸")).click();inp("rcolor","88");$("rgo").click();[...$("rpane").querySelectorAll("button")].find(b=>b.textContent==="この商品を見る").click();assert.match(G.textContent,/知らせる数4玉以下/);
nav("設定");assert.doesNotMatch($("clist").textContent+$("cpane").textContent,/化粧品|トワニー|食品/);console.log("OK");process.exit(0)
