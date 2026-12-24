// 下絵の body の並び
import { Boxes, Box, Dlg } from "./box";
import { Confirm } from "./confirm";
import { Backup } from "./screens/backup";
import { Boot } from "./screens/boot";
import { Bulk } from "./screens/bulk";
import { Config } from "./screens/config";
import { File } from "./screens/file";
import { Goods } from "./screens/goods";
import { Hist } from "./screens/hist";
import { Home } from "./screens/home";
import { Link } from "./screens/link";
import { Pickdlg, Reprice } from "./screens/reprice";
import { Regist } from "./screens/regist";
import { Sales } from "./screens/sales";
import { Bar, Nav } from "./screens/shell";
import { Sheet } from "./screens/sheet";
import { Take } from "./screens/take";
import { Vendor } from "./screens/vendor";

export function Frame() {
  return (
    <>
      <Nav />
      <Bar />
      <Pickdlg />
      <Confirm />
      <Dlg />
      <Home />
      <Boxes />
      <Box />
      <Goods />
      <Take />
      <File />
      <Sales />
      <Regist />
      <Vendor />
      <Config />
      <Reprice />
      <Hist />
      <Bulk />
      <Backup />
      <Sheet />
      <Link />
      <Boot />
    </>
  );
}
