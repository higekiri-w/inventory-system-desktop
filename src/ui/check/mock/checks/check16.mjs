// 在庫の履歴、バックアップ
import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"); const m=html.match(/<script>([\s\S]*)<\/script>/);
const w=new Window(); w.document.write(html.replace(m[0],"")); new Function("window","document",m[1])(w,w.document);
const d=w.document,$=i=>d.getElementById(i),nav=n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click(),inp=(e,v)=>{e.value=String(v);e.dispatchEvent(new w.Event("input",{bubbles:true}))},key=(e,k)=>e.dispatchEvent(new w.KeyboardEvent("keydown",{key:k,bubbles:true})),sel=(id,v)=>{$(id).value=v;$(id).dispatchEvent(new w.Event("change",{bubbles:true}))};
const B=(id,t)=>{const b=[...$(id).querySelectorAll("button")].find(b=>b.textContent.startsWith(t));assert.ok(b,t+": "+$(id).textContent);b.click();look()},look=()=>{for(const x of d.querySelectorAll(".mk"))assert.ok(x.textContent.length<=10,x.textContent);for(const p of ["wpane","wwill","kwill","upane","uwill","gpane"])assert.ok(($(p).textContent.match(/。/g)||[]).length<=2,$(p).textContent)};
assert.equal(d.querySelectorAll('[data-go="none"]').length,0);
// 在庫の履歴: 今の在庫からさかのぼって合う。負にならない。元の記録へ行ける
nav("在庫の履歴");const W=()=>[...$("wlist").children].map(r=>[...r.children].map(c=>c.textContent));assert.ok(W().length>50);sel("wkind","仕入れた");assert.ok(W().every(r=>r[3]==="仕入れた"));sel("wkind","");
for(const n of ["かぎ針 3号","かぎ針 4号","コットン糸 赤","丸ゴム 黒","ファスナー 20cm 白","綿テープ 2cm 生成り","かぎ針 5号","コットン糸 白"]){inp($("wq"),n);const r=W();let after=null;for(const x of r){const a=+x[5],c=+x[4].replace("＋","").replace("−","-");assert.ok(a>=0&&a-c>=0,n+": "+x.join("|"));if(after!==null)assert.equal(a,after,n);after=a-c}}
inp($("wq"),"丸ゴム 黒");assert.deepEqual(W()[0].slice(0,6),["12月22日","12時48分","丸ゴム 黒","売れた","−4","12"]);$("wlist").querySelector("td").click();assert.match($("wpane").textContent,/前16→後12本会計の番号1046/);B("wpane","この会計を見る");assert.equal($("sales").hidden,false);assert.match($("spane").textContent,/12時48分の会計/);
nav("商品");inp($("q"),"丸ゴム 黒");B("gpane","廃棄・破損");inp($("gpane").querySelector("[data-job]"),2);$("ggo").click();B("gpane","在庫の履歴を見る");assert.equal($("wq").value,"丸ゴム 黒");assert.deepEqual(W()[0].slice(3),["廃棄・破損","−2","10"]);look();B("wpane","この記録を取り消す");assert.match($("wwill").textContent,/取り消しました/);assert.equal(W()[0][5],"12");sel("wspan","1");assert.ok(W().length>=1&&$("wlist").textContent.indexOf("12月21日")<0);sel("wspan","30");sel("wkind","仕入れた");$("wlist").querySelector("td").click();B("wpane","この仕入れを見る");assert.match($("trail").textContent,/^在庫の履歴さくら手芸 12月19日$|^商品在庫の履歴さくら手芸/);
console.log("OK");process.exit(0)
