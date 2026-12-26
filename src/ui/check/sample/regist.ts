import { brands, houses } from "../../data/regist";
import { SCENE } from "../../state";

houses.push(
  { id: 1, name: "みどり糸店", cut: "12-20" },
  { id: 2, name: "さくら手芸", cut: "12-31" },
);
brands.push(
  { id: 1, name: "みどり糸", house: "みどり糸店" },
  { id: 2, name: "竹針工房", house: "みどり糸店" },
  { id: 3, name: "あさひ金具", house: "みどり糸店" },
  { id: 4, name: "はな服飾", house: "さくら手芸" },
  { id: 5, name: "ひかり産業", house: "" },
);
if (SCENE === "empty") houses.length = brands.length = 0;
