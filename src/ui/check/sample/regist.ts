import { brands, houses } from "../../data/regist";
import { SCENE } from "../../state";

houses.push({ name: "みどり糸店", close: "20日" }, { name: "さくら手芸", close: "月末" });
brands.push(
  { name: "みどり糸", house: "みどり糸店" },
  { name: "竹針工房", house: "みどり糸店" },
  { name: "あさひ金具", house: "みどり糸店" },
  { name: "はな服飾", house: "さくら手芸" },
  { name: "ひかり産業", house: "" },
);
if (SCENE === "empty") houses.length = brands.length = 0;
