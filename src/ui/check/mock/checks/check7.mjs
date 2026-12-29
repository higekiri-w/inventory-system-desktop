import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert"; import {yes} from "../../yes.mjs";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"); const m=html.match(/<script>([\s\S]*)<\/script>/);
const w=new Window(); w.document.write(html.replace(m[0],"")); new Function("window","document",m[1])(w,w.document);
const d=w.document,$=i=>d.getElementById(i); const inp=(e,v)=>{e.value=String(v);e.dispatchEvent(new w.Event("input",{bubbles:true}))};
const key=(e,k)=>e.dispatchEvent(new w.KeyboardEvent("keydown",{key:k,bubbles:true})); const nav=n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click();
const n="コットン糸 白",R=()=>[...$("tlist").children].find(r=>r.dataset.name===n),I=()=>R().querySelector("input"),W=()=>R().querySelector(".word").textContent,app=()=>R().children[R().children.length-3].textContent;
nav("棚卸し"); $("tall").click(); const put=v=>{I().focus();inp(I(),v)}, ent=()=>key(I(),"Enter");
put(4);assert.equal(W(),"1玉少なかった");ent();assert.equal(W(),"1玉少なかった");assert.equal(app(),"5");
put(5);assert.equal(W(),"");ent();assert.equal(W(),"");assert.equal(app(),"5");           // 数え直して合えば、表記は消える
put(3);ent();put(6);ent();assert.equal(W(),"1玉多かった");                                    // 何度直しても、最初の5と比べる
put("");assert.equal(W(),"1玉多かった");$("tq").focus();assert.equal(I().value,"6");          // 消しただけなら保存済みの数に戻る
nav("仕入れ");nav("棚卸し");$("tall").click();assert.equal(W(),"1玉多かった");
nav("仕入れ");$("blist").querySelector("[data-d] td").click();$("go").click();yes($,2);nav("棚卸し");$("tall").click();assert.equal(app(),"5");assert.equal(W(),"1玉多かった"); put(9);assert.equal(app(),"8");ent();assert.equal(W(),"1玉多かった"); // 数えた後に3玉入荷しても差は変わらない

console.log("OK");process.exit(0)
