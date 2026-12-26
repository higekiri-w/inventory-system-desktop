// アプリの画面を、下絵と同じ「1 つの HTML」にまとめる。検査 19 本はこの file をそのまま読む。
import fs from "node:fs";
import path from "node:path";
import react from "@vitejs/plugin-react";
import { build } from "vite";
import { sites } from "./code.ts";

const root = path.join(import.meta.dirname, "../../..");
const html = fs.readFileSync(path.join(root, "index.html"), "utf8");
// index.html は店の版と同じ物を使い、入口だけを、見本を詰める main.tsx に替える
const entry = /<script type="module" src="\/([^"]+)"><\/script>/.exec(html);
if (entry?.[1] !== "src/main.tsx" || html.split(/<script/i).length !== 2)
  throw new Error("index.html の script は、入口の src/main.tsx の 1 つだけにする");

// MARK=1 なら、欄とボタンを書いてある所の全部に印を付ける。parts.mjs が、どれも画面に出たかを見る。
// data-src は要素そのもの、data-call は、中に欄かボタンを持つ部品を呼ぶ所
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
  resolve: {
    alias: [
      {
        find: /^(.*\/lib\/bindings|@tauri-apps\/api\/window)$/,
        replacement: path.join(import.meta.dirname, "sample/back.ts"),
      },
    ],
  },
  define: { "process.env.NODE_ENV": '"production"' },
  build: {
    write: false,
    minify: false,
    cssMinify: false,
    lib: { entry: path.join(import.meta.dirname, "main.tsx"), formats: ["iife"], name: "app" },
  },
});
const js = output.find((f) => f.type === "chunk").code.replaceAll("</script", "<\\/script");
const css = output.find((f) => f.fileName.endsWith(".css")).source;
const page = html
  .replace("</head>", () => `<style>${css}</style></head>`)
  .replace(entry[0], () => `<script>${js}</script>`);
fs.writeFileSync(process.argv[2], page);
