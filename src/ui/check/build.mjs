// アプリの画面を、下絵と同じ「1 つの HTML」にまとめる。検査 19 本はこの file をそのまま読む。
import fs from "node:fs";
import path from "node:path";
import react from "@vitejs/plugin-react";
import { build } from "vite";
import { sites } from "./code.ts";

const root = path.join(import.meta.dirname, "../../..");
const html = fs.readFileSync(path.join(root, "index.html"), "utf8");
// 入口は、店の版と同じ index.html が名指すものを使う
const entry = /<script type="module" src="\/([^"]+)"><\/script>/.exec(html);
if (!entry || html.split(/<script/i).length !== 2)
  throw new Error("index.html の script は、入口の 1 つだけにする");

// MARK=1 なら、欄とボタンを書いてある所の全部に印を付ける。parts.mjs が、どれも画面に出たかを見る。
// data-src は要素そのもの、data-call は、渡した物をそのまま input に付ける部品を呼ぶ所
const mark = {
  name: "mark",
  enforce: "pre",
  transform: (code, id) =>
    id.endsWith(".tsx")
      ? sites(id, code).reduceRight(
          (t, { at, end }) =>
            `${t.slice(0, end)} data-${/[A-Z]\w*$/.test(at) ? "call" : "src"}="${at}"${t.slice(end)}`,
          code,
        )
      : undefined,
};

const [{ output }] = await build({
  configFile: false,
  root,
  logLevel: "error",
  mode: "production",
  plugins: [process.env.MARK && mark, react()],
  define: { "process.env.NODE_ENV": '"production"' },
  build: {
    write: false,
    minify: false,
    cssMinify: false,
    lib: { entry: path.join(root, entry[1]), formats: ["iife"], name: "app" },
  },
});
const js = output.find((f) => f.type === "chunk").code.replaceAll("</script", "<\\/script");
const css = output.find((f) => f.fileName.endsWith(".css")).source;
const page = html
  .replace("</head>", () => `<style>${css}</style></head>`)
  .replace(entry[0], () => `<script>${js}</script>`);
fs.writeFileSync(process.argv[2], page);
