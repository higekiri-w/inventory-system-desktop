import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { beforeAll, expect, it } from "vitest";
import { build, compare } from "./compare";

let tmp = "";
let app = "";
beforeAll(async () => {
  tmp = fs.mkdtempSync(path.join(os.tmpdir(), "twins-"));
  app = path.join(tmp, "app.html");
  await build(app);
  return () => {
    fs.rmSync(tmp, { recursive: true });
  };
});

// UI-01b・UI-10・UI-14・UI-15 の画面を見本のデータで流す（D-200）。REQ を満たした印ではない
it.each([
  ["棚卸しで同じ名の商品の 2 行目を押す", 0],
  ["一括変更で同じ名の商品の 2 つ目を押す", 1],
  ["取引先を統合し、名を直さずに Enter を押し、取り消す", 2],
  ["何も打たずに登録を押す", 3],
])("ほかの検査が通らない操作のたびに同じ: %s", async (_, scene) => {
  expect(await compare(tmp, path.join(import.meta.dirname, "twins.mjs"), app, scene)).toBe("");
});
