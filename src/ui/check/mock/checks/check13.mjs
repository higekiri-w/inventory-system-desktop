import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert"; import {yes} from "../../yes.mjs";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"); const m=html.match(/<script>([\s\S]*)<\/script>/);
const w=new Window(); w.document.write(html.replace(m[0],"")); w.print=()=>{}; new Function("window","document",m[1])(w,w.document);
const d=w.document,$=i=>d.getElementById(i),nav=n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click(),P=$("cpane");
const look=()=>{for(const e of [P,$("cwill")])assert.ok((e.textContent.match(/。/g)||[]).length<=2,e.textContent)}, press=t=>{[...P.querySelectorAll("button")].find(b=>b.textContent===t).click();look()}, row=n=>{[...$("clist").querySelectorAll("button")].find(r=>r.textContent.includes(n)).click();look()};
const paper=(y,mo,day)=>{nav("売上");$("smonth").click();$("cyear").value=String(y);$("cyear").dispatchEvent(new w.Event("change"));$("cmonth").value=String(mo);$("cmonth").dispatchEvent(new w.Event("change"));$("cal").querySelector(`[data-d="${day}"]`).click();[...$("spane").querySelectorAll("button")].find(b=>b.textContent==="この日の会計を見る").click();$("sgo").click();return $("paper").textContent};
const old=paper(2025,3,15).replace(/^.*現在/,"");

nav("設定");look();assert.match($("clist").textContent,/在庫が少ないときの知らせホームに出すかを、部門ごとに決めます。今は\d+商品が出ています/);assert.doesNotMatch($("clist").textContent,/店の名前/);
const like=n=>{[...P.querySelectorAll(".like")].find(b=>b.textContent.startsWith(n)).click();look()}, low=()=>{nav("ホーム");return $("low").textContent};
// 部門ごとに知らせる・知らせない。仕入れの途中は知らせないので、先に在庫へ入れる
nav("仕入れ");$("blist").querySelector("[data-d] td").click();$("go").click();yes($,1);nav("設定");
like("糸");press("知らせない");assert.doesNotMatch(low(),/コットン糸/);assert.match(low(),/かぎ針 4号/);nav("設定");like("糸");press("おまかせ（売れ方から）");assert.match(low(),/コットン糸 赤3玉/);nav("設定");like("糸");press("決めた数で知らせる");assert.doesNotMatch(low(),/コットン糸 赤/);nav("設定");like("糸");press("おまかせ（売れ方から）");
// 1商品ごと: 知らせないにすると消え、数を決めるとまた出る
const G=$("gpane"),open=n=>{nav("商品");$("q").value=n;$("q").dispatchEvent(new w.Event("input",{bubbles:true}));$("list").querySelector("td").click()},gp=t=>{[...G.querySelectorAll("button")].find(b=>b.textContent===t).click();assert.ok((G.textContent.match(/。/g)||[]).length<=2)};
open("コットン糸 赤");assert.match(G.textContent,/知らせる数\d+玉以下（おまかせ）/);gp("知らせる数を変える");gp("知らせない");assert.doesNotMatch(low(),/コットン糸 赤/);open("コットン糸 赤");gp("知らせる数を変える");G.querySelector("[data-lown]").value="3";gp("この数で知らせる");assert.match(low(),/コットン糸 赤3玉/);
// 部門: 使わないものは消せる。商品があれば消せない
nav("設定");row("売上と日報を分ける種類");like("宅急便");press("この部門を消す");assert.doesNotMatch(P.textContent,/宅急便/);like("糸");assert.match(P.textContent,/商品があるので、部門は消せません/);press("部門の一覧へ");
nav("売上");$("sgo").click();assert.doesNotMatch($("paper").textContent,/宅急便|8%/);
// 税: 先の日だけ変えられ、前の日報は変わらない
nav("設定");$("cq").value="消費税";$("cq").dispatchEvent(new w.Event("input",{bubbles:true}));assert.equal($("clist").querySelectorAll("button").length,1);row("消費税");const R=()=>P.querySelector("[data-rate]"),F=()=>P.querySelector("[data-from]");press("この日から変える");assert.equal(P.querySelector(".err").textContent,"0から99の数");R().value="１２";F().value="2026-12-22";press("この日から変える");assert.equal(P.querySelector(".err").textContent,"明日より後の日");F().value="2028-04-01";press("この日から変える");assert.match($("clist").textContent,/今は10%。2028年4月1日から12%になります/);press("消す");assert.doesNotMatch($("clist").textContent,/2028/);
assert.equal(paper(2025,3,15).replace(/^.*現在/,"").replace("宅急便0円",""),old.replace("宅急便0円",""));console.log("OK");process.exit(0)
