// 検査の見本の裏側。build.mjs が src/lib/bindings と差し替える。その場で返事をする。
// 名に「失敗の見本」を入れると失敗する（上の帯を見るため。tour.mjs）
let last = 100;
const reply = (name = "", data: object | null = null) => ({
  then: (done: (r: unknown) => void) => {
    const error = { kind: "internal", message: "", error_id: "E-20261226-120000-abcd" };
    done(name.includes("失敗の見本") ? { status: "error", error } : { status: "ok", data });
  },
});
const named = (id: number, name: string) => reply(name, { id, name });
export const commands = {
  createSupplier: (name: string) => named(++last, name),
  createWholesaler: (name: string) => named(++last, name),
  renameSupplier: named,
  updateWholesaler: named,
  setSupplierDefaultWholesaler: () => reply(),
  mergePartners: () => reply(),
  undoPartnerMerge: () => reply(),
};
