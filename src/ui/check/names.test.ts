import { execFile } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";
import { it } from "vitest";
import { build } from "./compare";

it("名前の字は、下絵と違って打ったとおりに出る", async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "names-"));
  const app = path.join(tmp, "app.html");
  await build(app);
  await promisify(execFile)("node", [path.join(import.meta.dirname, "names.mjs"), app]);
  fs.rmSync(tmp, { recursive: true });
});
