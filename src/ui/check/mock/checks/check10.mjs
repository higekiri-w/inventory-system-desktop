import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert"; import {yes} from "../../yes.mjs";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"); const m=html.match(/<script>([\s\S]*)<\/script>/);
const w=new Window(); w.document.write(html.replace(m[0],"")); new Function("window","document",m[1])(w,w.document);
const d=w.document,$=i=>d.getElementById(i); const nav=n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click();
const low=()=>[...$("low").children].map(x=>x.textContent);
assert.equal($("home").hidden,false);assert.equal(d.activeElement===$("hq"),true);console.log("なくなりそう:",low().join("、"));assert.ok(low().some(t=>t.startsWith("かぎ針 4号1本")));assert.ok(!low().some(t=>t.startsWith("コットン糸 赤")));
$("low").querySelector("button").click();assert.equal($("goods").hidden,false);assert.equal($("gpane").querySelector("h2").textContent,low()[0].replace(/\d+[玉本]$/,""));
nav("ホーム");$("hq").value="こっとん 青";$("hq").dispatchEvent(new w.KeyboardEvent("keydown",{key:"Enter",bubbles:true}));assert.equal($("gpane").querySelector("h2").textContent,"コットン糸 青");
nav("仕入れ");$("blist").querySelector("[data-d] td").click();$("go").click();yes($,1);nav("ホーム");assert.ok(low().some(t=>/^コットン糸 赤3玉$/.test(t)),low().join());console.log("荷物の後:",low().join("、"));nav("ホーム");$("lowall").click();assert.equal($("gsort").value,"house");$("gsort").value="low";$("gsort").dispatchEvent(new w.Event("change",{bubbles:true}));const L=[...$("list").children].map(r=>parseFloat(r.querySelector(".stock").textContent));assert.deepEqual(L,[...L].sort((a,b)=>a-b));assert.ok(L.length>0&&L.length<13);assert.ok([...$("list").children].every(r=>/^(少ない|在庫なし)$/.test(r.lastElementChild.textContent)));nav("商品");assert.equal($("gsort").value,"name");console.log("OK");process.exit(0)
