// UI-06d 在庫の履歴の画面（81、Plan Packet 2026-12-23-stock-history の T9〜T14）。
// アプリと同じ router（createAppRouter）と QueryClient（createAppQueryClient）で動かし、command の応答だけを差し替える。

import { QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, RouterProvider } from "@tanstack/react-router";
import { scrollRestorationCache } from "@tanstack/router-core";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { makeMockProductWithRelations } from "@/features/products/lib/test-fixtures";
import { makeMockStockDetail } from "@/features/stock-inquiry/lib/test-fixtures";
import { createAppRouter } from "@/lib/app-router";
import {
  commands,
  type CmdError,
  type MovementRecord,
  type ProductWithRelations,
  type ReceivingRecordDetail,
  type StockHistoryQuery,
  type StockHistoryRow,
} from "@/lib/bindings";
import { createAppQueryClient } from "@/lib/query-client";
import { stockHistoryRowId } from "./types";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ setTitle: vi.fn().mockResolvedValue(undefined) }),
}));

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ setZoom: vi.fn().mockResolvedValue(undefined) }),
}));

vi.mock("@/features/backup-restore/useAutoBackupCheck", () => ({
  useAutoBackupCheck: () => undefined,
  resumeAutoBackupCheck: vi.fn(),
  suspendAutoBackupCheckAndWait: vi.fn().mockResolvedValue(undefined),
  holdAutoBackupCheckForRestore: vi.fn(),
  releaseAutoBackupCheckAfterRestore: vi.fn(),
}));

vi.mock("@tanstack/react-router-devtools", () => ({ TanStackRouterDevtools: () => null }));

vi.mock("@/lib/bindings", () => ({
  commands: {
    listStockHistory: vi.fn(),
    getStockDetail: vi.fn(),
    getReceivingRecord: vi.fn(),
    cancelInventoryRecord: vi.fn(),
    listRecheckProducts: vi.fn(),
    listInventoryRecords: vi.fn(),
    listDepartments: vi.fn(),
    listMovements: vi.fn(),
  },
}));

const listStockHistory = vi.mocked(commands.listStockHistory);
const getStockDetail = vi.mocked(commands.getStockDetail);
const getReceivingRecord = vi.mocked(commands.getReceivingRecord);
const cancelInventoryRecord = vi.mocked(commands.cancelInventoryRecord);

const FAILED: { status: "error"; error: CmdError } = {
  status: "error",
  error: {
    kind: "internal",
    message: "合成の失敗",
    field: null,
    error_id: null,
    stocktake_recovery: null,
  },
};

/** 店の DB の代わり。command の mock はここから、呼ばれた時点の応答を作る */
let db: { rows: StockHistoryRow[]; stock: Record<string, Partial<ProductWithRelations>> };
/** 応答だけを止める所（DB は読み終えている） */
let gates: { history?: Promise<void>; stock?: Promise<void> };
/** 1 ページの行の数（実物の 200 の代わり） */
const PER_PAGE = 30;

function movementRow(
  id: number,
  overrides: Partial<Omit<StockHistoryRow, "item">> & {
    date?: string;
    savedAt?: string;
    movement?: Partial<MovementRecord>;
  } = {},
): StockHistoryRow {
  const {
    date = "2026-12-20",
    savedAt = "2026-12-20T10:00:00",
    movement,
    product_code = `P-${String(id).padStart(3, "0")}`,
    ...row
  } = overrides;
  return {
    group: "received",
    product_code,
    product_name: `商品${String(id).padStart(3, "0")}`,
    stock_unit: "pcs",
    ...row,
    item: {
      kind: "movement",
      business_date: date,
      settlement_no: null,
      saved_at: savedAt,
      count: null,
      movement: {
        id,
        product_code,
        movement_type: "receiving",
        quantity: 5,
        stock_after: 15,
        reference_type: "receiving_record",
        reference_id: 12,
        source: { label: "入庫記録 #12", route: "/inventory/receiving/records/12" },
        note: null,
        created_at: savedAt,
        ...movement,
      },
    },
  };
}

function countRow(
  id: number,
  value: number,
  overrides: Partial<Omit<StockHistoryRow, "item">> & { date?: string } = {},
): StockHistoryRow {
  const { date = "2026-12-20", ...row } = overrides;
  const stock_unit = row.stock_unit ?? "pcs";
  return {
    group: "adjusted",
    product_code: `P-${String(id).padStart(3, "0")}`,
    product_name: `商品${String(id).padStart(3, "0")}`,
    ...row,
    stock_unit,
    item: {
      kind: "count",
      business_date: date,
      settlement_no: null,
      saved_at: "2026-12-21T09:30:00",
      movement: null,
      count: {
        id,
        count_value: value,
        stock_unit,
        count_kind: "default",
        stocktake_id: null,
        source: null,
      },
    },
  };
}

function receivingDetail(): ReceivingRecordDetail {
  const movements = db.rows.flatMap(({ item }) =>
    item.movement?.reference_id === 12 ? [item.movement] : [],
  );
  return {
    id: 12,
    receiving_date: "2026-12-20",
    slip_date: null,
    wholesaler_name: null,
    supplier_id: null,
    supplier_name: null,
    note: null,
    status: movements.length > 0 ? "active" : "canceled",
    canceled_at: movements.length > 0 ? null : "2026-12-22T10:00:00",
    cancel_reason: movements.length > 0 ? null : "打ち間違い",
    created_at: "2026-12-20T10:00:00",
    total_cost: 0,
    items: [],
    movements,
  };
}

function searchRows(query: StockHistoryQuery) {
  const words = (query.keyword ?? "").split(/\s+/);
  const found = db.rows.filter(
    (row) =>
      (query.group === null || row.group === query.group) &&
      (query.product_code === null || row.product_code === query.product_code) &&
      words.every((word) => `${row.product_name} ${row.product_code}`.includes(word)),
  );
  const offset = (query.page - 1) * PER_PAGE;
  return {
    items: structuredClone(found.slice(offset, offset + PER_PAGE)),
    total_count: found.length,
    page: query.page,
    per_page: PER_PAGE,
  };
}

// ---------------------------------------------------------------------------
// happy-dom は配置を計算しないので、左の箱と行の高さをここで決める
// ---------------------------------------------------------------------------

const ROW_HEIGHT = 40;
const HEAD_HEIGHT = 40;
const BOX_HEIGHT = 400;

function listBox(): HTMLElement {
  const box = document.querySelector<HTMLElement>("[data-list-scroll-container]");
  if (box === null) throw new Error("左の箱が無い");
  return box;
}

function rowTop(row: Element): number {
  const rows = [...listBox().querySelectorAll("tbody tr")];
  return HEAD_HEIGHT + rows.indexOf(row) * ROW_HEIGHT;
}

function isInView(row: Element): boolean {
  const { scrollTop } = listBox();
  return (
    rowTop(row) >= scrollTop + HEAD_HEIGHT && rowTop(row) + ROW_HEIGHT <= scrollTop + BOX_HEIGHT
  );
}

function installLayout() {
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.hasAttribute("data-list-scroll-container") ? BOX_HEIGHT : 0;
  });
  vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.hasAttribute("data-list-scroll-container")
      ? HEAD_HEIGHT + this.querySelectorAll("tbody tr").length * ROW_HEIGHT
      : 0;
  });
  // block: "nearest" と同じく、見えていなければ近い方の端まで動かす
  vi.spyOn(HTMLElement.prototype, "scrollIntoView").mockImplementation(function (
    this: HTMLElement,
  ) {
    if (isInView(this)) return;
    const top = rowTop(this);
    listBox().scrollTop =
      top < listBox().scrollTop + HEAD_HEIGHT ? top - HEAD_HEIGHT : top + ROW_HEIGHT - BOX_HEIGHT;
  });
}

function scrollList(top: number) {
  listBox().scrollTop = top;
  fireEvent.scroll(listBox());
}

// ---------------------------------------------------------------------------
// 画面の操作
// ---------------------------------------------------------------------------

async function renderApp(href = "/inventory/history") {
  const history = createMemoryHistory({ initialEntries: [href] });
  const router = createAppRouter({ history });
  render(
    <QueryClientProvider client={createAppQueryClient()}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  await screen.findByRole("heading", { level: 1, name: "在庫の履歴" });
  return { user: userEvent.setup(), router, history };
}

type AppRouter = Awaited<ReturnType<typeof renderApp>>["router"];

async function goTo(router: AppRouter, href: string) {
  await act(async () => {
    await router.navigate({ href });
  });
}

/** 応答を止める。返す関数を呼ぶと、止めていた応答が届く */
function hold(name: keyof typeof gates): () => Promise<void> {
  let release: () => void = () => undefined;
  gates[name] = new Promise((resolve) => {
    release = resolve;
  });
  return async () => {
    gates[name] = undefined;
    release();
    await settle();
  };
}

/** 止めていない応答が画面に届き、読み直しと位置の動きが終わるのを待つ */
async function settle() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
}

function currentRow(): HTMLElement | null {
  return listBox().querySelector<HTMLElement>('tr[aria-current="true"]');
}

/** 行の商品名の button の、読み上げの名（「商品名 日 何があったか」）の始まり */
function rowName(name: string): RegExp {
  return new RegExp(`^${name} `);
}

function rowButton(name: string, index = 0): HTMLElement {
  return within(listBox()).getAllByRole("button", { name: rowName(name) })[index];
}

/** 一覧の行の商品名を、表の順に */
function shownNames(): (string | null)[] {
  return [...listBox().querySelectorAll("tbody tr button")].map((node) => node.textContent);
}

function currentStock(): HTMLElement {
  return screen.getByRole("region", { name: "今の在庫" });
}

async function choose(
  user: ReturnType<typeof userEvent.setup>,
  label: string,
  option: string,
): Promise<void> {
  await user.click(screen.getByRole("combobox", { name: label }));
  await user.click(await screen.findByRole("option", { name: option }));
}

/** 開いている記録を取り消す */
async function cancelRecord(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "この記録を取り消す" }));
  await user.type(await screen.findByLabelText("取り消す理由（必須）"), "打ち間違い");
  await user.click(screen.getByRole("button", { name: "取り消す" }));
}

async function goBack(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("link", { name: "前の画面へ戻る" }));
  await screen.findByRole("heading", { level: 1, name: "在庫の履歴" });
  await settle();
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-22T12:00:00") });
  sessionStorage.clear();
  scrollRestorationCache?.set(() => ({}));
  installLayout();
  db = { rows: [], stock: {} };
  gates = {};
  listStockHistory.mockImplementation(async (query) => {
    const data = searchRows(query);
    await gates.history;
    return { status: "ok", data };
  });
  getStockDetail.mockImplementation(async (code) => {
    const data = makeMockStockDetail({
      product: makeMockProductWithRelations({ product_code: code, ...db.stock[code] }),
    });
    await gates.stock;
    return { status: "ok", data };
  });
  getReceivingRecord.mockImplementation(() =>
    Promise.resolve({ status: "ok", data: receivingDetail() }),
  );
  vi.mocked(commands.listRecheckProducts).mockResolvedValue({ status: "ok", data: [] });
  vi.mocked(commands.listDepartments).mockResolvedValue({ status: "ok", data: [] });
  vi.mocked(commands.listInventoryRecords).mockResolvedValue({
    status: "ok",
    data: { items: [], total_count: 0, page: 1, per_page: 50 },
  });
  vi.mocked(commands.listMovements).mockImplementation((query) => {
    const items = db.rows
      .filter((row) => row.product_code === query.product_code)
      .map(({ item }) => item);
    return Promise.resolve({
      status: "ok",
      data: { items, total_count: items.length, page: 1, per_page: query.per_page },
    });
  });
});

afterEach(() => {
  vi.useRealTimers();
});

describe("StockHistoryPage 行って戻る (UI-06d-D7 / REQ-207)", () => {
  it("StockHistoryPage: 元の記録から戻ると絞り込み・ページ・選んだ行が残り、行が見える所に出る", async () => {
    db.rows = Array.from({ length: 60 }, (_, index) => movementRow(index + 1));
    const { user, router, history } = await renderApp("/inventory/history?kind=received&page=2");
    // 2 ページ目は 商品031〜商品060
    await screen.findByRole("button", { name: rowName("商品031") });
    await settle();
    const reads = listStockHistory.mock.calls.length;
    expect(isInView(listBox().querySelectorAll("tbody tr")[20])).toBe(false);

    // A を選ぶ → 下げて B を選ぶ → 上げて A を選び直す。一覧は動かず、読み直さず、履歴も増えない
    scrollList(700);
    // 高さが足りない窓では、画面全体（main）も動いている
    const main = screen.getByRole("main");
    main.scrollTop = 50;
    await user.click(rowButton("商品051"));
    await settle();
    expect(currentRow()).toHaveTextContent("商品051");
    expect(listBox().scrollTop).toBe(700);
    expect(main.scrollTop).toBe(50);
    scrollList(840);
    await user.click(rowButton("商品058"));
    await settle();
    expect(listBox().scrollTop).toBe(840);
    scrollList(600);
    await user.click(rowButton("商品051"));
    await settle();
    expect(currentRow()).toHaveTextContent("商品051");
    expect(listBox().scrollTop).toBe(600);
    expect(listStockHistory).toHaveBeenCalledTimes(reads);
    expect(history.length).toBe(1);

    // 選び直さずに A が見えなくなるまで動かす → 元の記録 → 戻る
    scrollList(0);
    const selectedRow = currentRow();
    expect(selectedRow !== null && isInView(selectedRow)).toBe(false);
    const sourceHref = router.state.location.href;
    expect(sourceHref).toBe("/inventory/history?kind=received&page=2&selected=movement-51");
    await user.click(screen.getByRole("link", { name: "入庫記録 #12 を開く" }));
    await screen.findByRole("heading", { name: "入庫記録 #12" });
    await goBack(user);

    expect(router.state.location.href).toBe(sourceHref);
    expect(screen.getByRole("combobox", { name: "何があったか" })).toHaveTextContent("仕入れた");
    expect(screen.getByText("2 / 2 ページ")).toBeInTheDocument();
    const returned = currentRow();
    expect(returned).toHaveTextContent("商品051");
    expect(returned !== null && isInView(returned)).toBe(true);
    expect(screen.getByRole("heading", { level: 2, name: "商品051" })).toBeInTheDocument();

    // 左のメニューから入ると始めからになる
    await user.click(screen.getByRole("link", { name: "在庫の履歴" }));
    await screen.findByRole("button", { name: rowName("商品001") });
    await settle();
    expect(router.state.location.href).toBe("/inventory/history");
    expect(currentRow()).toHaveTextContent("商品001");
    expect(listBox().scrollTop).toBe(0);
  });

  it("UI-06d-D7: 行を押さずに先頭の行から開いても、戻ると同じ行が出る", async () => {
    db.rows = Array.from({ length: 5 }, (_, index) => movementRow(index + 1));
    const { user, router } = await renderApp("/inventory/history?q=%E5%95%86%E5%93%81");
    await user.click(await screen.findByRole("link", { name: "入庫記録 #12 を開く" }));
    await screen.findByRole("heading", { name: "入庫記録 #12" });
    // 見ている間に、もっと新しい動きが入る
    db.rows.unshift(movementRow(99));
    await goBack(user);

    expect(router.state.location.search).toEqual({ q: "商品", selected: "movement-1" });
    expect(currentRow()).toHaveTextContent("商品001");
    expect(shownNames()[0]).toBe("商品099");
  });

  it("UI-06d-D7・D8: 前に読んだ一覧に無い行を選んで入っても、読み終えるまで「ありません」と言わず、読み終えたら見える所に出す", async () => {
    db.rows = Array.from({ length: 20 }, (_, index) => movementRow(index + 1));
    const { router } = await renderApp();
    await screen.findByRole("button", { name: rowName("商品001") });
    await goTo(router, "/inventory/records");
    // 見ていない間に、下のほうへ 1 件入る
    db.rows.push(movementRow(99));
    const release = hold("history");
    await goTo(router, "/inventory/history?selected=movement-99");
    await settle();

    expect(shownNames()).toHaveLength(20);
    expect(screen.queryByText("選んでいた記録は、この一覧にありません。")).toBeNull();
    await release();
    const row = currentRow();
    expect(row).toHaveTextContent("商品099");
    expect(row !== null && rowTop(row) > BOX_HEIGHT && isInView(row)).toBe(true);
  });
});

/** 商品 A と B を入れた入庫 #12 と、同じ番号の計数。どちらも入庫より前の日付で数えてある */
function seedCanceling() {
  const a = { product_code: "P-A", product_name: "商品A" };
  const b = { product_code: "P-B", product_name: "商品B" };
  db.rows = [
    movementRow(7, a),
    movementRow(8, b),
    countRow(7, 10, { ...a, date: "2026-12-10" }),
    countRow(8, 20, { ...b, date: "2026-12-10" }),
  ];
  db.stock = {
    "P-A": { name: "商品A", stock_quantity: 15 },
    "P-B": { name: "商品B", stock_quantity: 25 },
  };
}

function commitCancel() {
  db.rows = db.rows.filter(({ item }) => item.movement?.reference_id !== 12);
  db.stock["P-A"].stock_quantity = 10;
  db.stock["P-B"].stock_quantity = 20;
}

describe("StockHistoryPage 取り消して戻る (UI-06d-D5・D8・D10 / REQ-208)", () => {
  beforeEach(() => {
    seedCanceling();
    cancelInventoryRecord.mockImplementation(() => {
      commitCancel();
      return Promise.resolve({ status: "ok", data: { stock_warnings: [] } });
    });
  });

  function expectMissingRecord() {
    expect(screen.getByText("選んでいた記録は、この一覧にありません。")).toBeInTheDocument();
    expect(currentRow()).toBeNull();
    expect(within(screen.getByRole("main")).queryByRole("heading", { level: 2 })).toBeNull();
  }

  it("StockHistoryPage: 記録を取り消して戻ると読み直し、選んでいた記録が無いことを言う", async () => {
    const { user, router } = await renderApp();
    // 行を押さず、右に出ている先頭の変動から開く
    await user.click(await screen.findByRole("link", { name: "入庫記録 #12 を開く" }));
    await cancelRecord(user);
    await screen.findByText("この記録は取消済みです");
    await goBack(user);

    expect(router.state.location.search).toEqual({ selected: "movement-7" });
    expect(shownNames()).toEqual(["商品A", "商品B"]);
    expect(screen.getByText("全 2 件のうち 1〜2 件を表示（1 / 1 ページ）")).toBeInTheDocument();
    expectMissingRecord();

    // 取り消した記録は、入出庫履歴の「取消済み」で見られる
    await user.click(screen.getAllByRole("link", { name: "取り消した記録を見る" })[1]);
    await screen.findByRole("heading", { level: 1, name: "入出庫履歴" });
    expect(router.state.location.href).toBe("/inventory/records?status=canceled");
  });

  it("UI-06d-D10: 取り消しの応答も詳細の読み直しも失って戻っても、どの条件とどの商品でも取り消した後を出す", async () => {
    const { user, router } = await renderApp();
    await waitFor(() => {
      expect(currentStock()).toHaveTextContent("15 個");
    });
    // 別の絞り込みで一度読んでから戻す
    await goTo(router, "/inventory/history?kind=received");
    await settle();
    expect(shownNames()).toEqual(["商品A", "商品B"]);
    await goTo(router, "/inventory/history");
    await settle();
    // B の今の在庫を読んでから、A の変動の記録を開く
    await user.click(rowButton("商品B"));
    await waitFor(() => {
      expect(currentStock()).toHaveTextContent("25 個");
    });
    await user.click(rowButton("商品A"));
    await waitFor(() => {
      expect(currentStock()).toHaveTextContent("15 個");
    });
    await user.click(screen.getByRole("link", { name: "入庫記録 #12 を開く" }));
    await screen.findByRole("heading", { name: "入庫記録 #12" });

    // 取り消しは済むが、応答と、その後の詳細の読み直しを失う
    cancelInventoryRecord.mockImplementation(() => {
      commitCancel();
      getReceivingRecord.mockResolvedValue(FAILED);
      return Promise.resolve(FAILED);
    });
    await cancelRecord(user);
    await screen.findByRole("button", { name: "状態をもう一度確かめる" });
    await user.click(screen.getByRole("button", { name: "キャンセル" }));
    await goBack(user);

    expect(shownNames()).toEqual(["商品A", "商品B"]);
    expectMissingRecord();
    // A の計数、B の計数の順に選ぶ
    await user.click(rowButton("商品A"));
    await settle();
    expect(router.state.location.search).toEqual({ selected: "count-7" });
    expect(currentStock()).toHaveTextContent("10 個");
    await user.click(rowButton("商品B"));
    await settle();
    expect(router.state.location.search).toEqual({ selected: "count-8" });
    expect(currentStock()).toHaveTextContent("20 個");
    // 取り消す前に読んだ条件へ替えても、消えた行は出ない
    await goTo(router, "/inventory/history?kind=received");
    await settle();
    expect(shownNames()).toEqual([]);
    expect(screen.getByRole("status")).toHaveTextContent("0 件");
  });

  it.each([
    { held: ["history", "stock"] as const, label: "履歴と今の在庫" },
    { held: ["history"] as const, label: "履歴だけ" },
    { held: ["stock"] as const, label: "今の在庫だけ" },
  ])(
    "UI-06d-D10: 読みかけの応答（$label）が取り消した後に届いても、取り消す前の一覧と在庫を出さない",
    async ({ held }) => {
      const { user, router } = await renderApp();
      await waitFor(() => {
        expect(currentStock()).toHaveTextContent("15 個");
      });
      // 記録を開いて戻り、読み直しを始めさせる。DB は読み終えたが、応答だけが止まっている
      await user.click(screen.getByRole("link", { name: "入庫記録 #12 を開く" }));
      await screen.findByRole("heading", { name: "入庫記録 #12" });
      const releases: (() => void)[] = [];
      for (const name of held) {
        gates[name] = new Promise((resolve) => {
          releases.push(resolve);
        });
      }
      const reads = [listStockHistory.mock.calls.length, getStockDetail.mock.calls.length];
      await goBack(user);
      expect(listStockHistory.mock.calls.length).toBeGreaterThan(reads[0]);
      expect(getStockDetail.mock.calls.length).toBeGreaterThan(reads[1]);
      // 前に読んだ一覧は出たままにし、前に読んだ在庫は出さない
      expect(shownNames()).toHaveLength(4);
      expect(currentStock().textContent).toBe(
        held.some((name) => name === "stock") ? "今の在庫" : "今の在庫15 個",
      );

      await user.click(screen.getByRole("link", { name: "入庫記録 #12 を開く" }));
      gates = {};
      await cancelRecord(user);
      await screen.findByText("この記録は取消済みです");
      await goBack(user);
      const showCountOfA = async () => {
        await user.click(rowButton("商品A", rowButtonCount("商品A") - 1));
        await settle();
        expect(router.state.location.search).toEqual({ selected: "count-7" });
      };
      if (!held.some((name) => name === "history")) await showCountOfA();

      await act(async () => {
        for (const release of releases) release();
        await Promise.resolve();
      });
      await settle();

      expect(shownNames()).toEqual(["商品A", "商品B"]);
      if (held.some((name) => name === "history")) {
        expectMissingRecord();
        await showCountOfA();
      }
      expect(currentStock()).toHaveTextContent("10 個");
    },
  );

  it("UI-06d-D10: 履歴だけを読み直している間は、前の行を残して「読み直しています…」と言う", async () => {
    const { user } = await renderApp();
    await user.click(await screen.findByRole("link", { name: "入庫記録 #12 を開く" }));
    await cancelRecord(user);
    await screen.findByText("この記録は取消済みです");
    const release = hold("history");
    await goBack(user);

    expect(shownNames()).toHaveLength(4);
    expect(screen.getByRole("status").textContent).toBe("読み直しています…");
    expect(currentStock().textContent).toBe("今の在庫10 個");
    await release();
    expect(shownNames()).toEqual(["商品A", "商品B"]);
    expect(screen.getByRole("status")).toHaveTextContent("全 2 件");
  });

  it("UI-06d-D10: 今の在庫だけを読み直している間は、前に読んだ数を出さない", async () => {
    const { user } = await renderApp();
    await user.click(await screen.findByRole("link", { name: "入庫記録 #12 を開く" }));
    await cancelRecord(user);
    await screen.findByText("この記録は取消済みです");
    const release = hold("stock");
    await goBack(user);

    expect(screen.getByRole("status")).toHaveTextContent("全 2 件");
    await user.click(rowButton("商品A"));
    await settle();
    expect(currentStock().textContent).toBe("今の在庫");
    await release();
    expect(currentStock().textContent).toBe("今の在庫10 個");
  });

  it("UI-06d-D10: 商品別の在庫変動履歴で読みかけた在庫が取り消した後に届いても、取り消した後の数を出す", async () => {
    const { user, router } = await renderApp();
    await settle();
    // B の在庫は、商品別の画面で初めて読む。DB は読み終えたが、応答だけが止まっている
    const release = hold("stock");
    await goTo(router, "/stock/P-B/movements");
    await screen.findByRole("heading", { level: 1, name: "在庫変動履歴" });
    await user.click((await screen.findAllByRole("link", { name: "入庫記録 #12" }))[0]);
    await cancelRecord(user);
    await screen.findByText("この記録は取消済みです");
    gates = {};
    await goTo(router, "/inventory/history?selected=count-8");
    await settle();
    await release();

    expect(shownNames()).toEqual(["商品A", "商品B"]);
    expect(currentStock().textContent).toBe("今の在庫20 個");
  });
});

function rowButtonCount(name: string): number {
  return within(listBox()).queryAllByRole("button", { name: rowName(name) }).length;
}

describe("StockHistoryPage 条件 (UI-06d-D1 / REQ-303)", () => {
  it("StockHistoryPage: 条件を query に写し、操作ごとに URL の表のとおり変える", async () => {
    // 仕入れた記録が 40 件（2 ページ）あり、その 36 件目だけが商品 P-X。P-X には、ほかに売れた記録が 24 件ある
    const target = { product_code: "P-X", product_name: "毛糸 的" };
    db.rows = [
      ...Array.from({ length: 40 }, (_, index) =>
        movementRow(index + 1, {
          product_name: `毛糸 ${String(index + 1).padStart(2, "0")}`,
          ...(index === 35 ? target : {}),
        }),
      ),
      ...Array.from({ length: 24 }, (_, index) =>
        movementRow(index + 101, { ...target, group: "sold", date: "2026-12-10" }),
      ),
    ];
    // P-X の 1 商品だけの一覧でも、選んだ行が先頭から見えない所に来るようにする
    db.rows = [...db.rows.slice(40), ...db.rows.slice(0, 40)];
    const { user, router } = await renderApp();
    const lastQuery = () => listStockHistory.mock.lastCall?.[0];
    const search = () => router.state.location.search;
    await screen.findAllByRole("button", { name: rowName("毛糸 的") });
    // 期間の終わりは切らない（先の日付で入れた記録も見える）
    expect(lastQuery()).toEqual({
      product_code: null,
      keyword: null,
      date_from: "2026-11-23",
      date_to: null,
      group: null,
      page: 1,
      per_page: 200,
    });
    expect(screen.getByRole("combobox", { name: "期間" })).toHaveTextContent("30日");

    // 行を選ぶ: selected だけ。読み直さず、一覧も動かない
    await settle();
    const reads = listStockHistory.mock.calls.length;
    scrollList(500);
    await user.click(rowButton("毛糸 03"));
    await settle();
    expect(search()).toEqual({ selected: "movement-3" });
    expect(listStockHistory).toHaveBeenCalledTimes(reads);
    expect(listBox().scrollTop).toBe(500);

    // 何があったか: page と selected を外し、先頭へ
    await choose(user, "何があったか", "仕入れた");
    await settle();
    expect(search()).toEqual({ kind: "received" });
    expect(lastQuery()).toMatchObject({ group: "received", page: 1 });
    expect(listBox().scrollTop).toBe(0);

    // 商品も検索語も無いときは「すべて」の期間を選べない
    await user.click(screen.getByRole("combobox", { name: "期間" }));
    expect((await screen.findAllByRole("option")).map((node) => node.textContent)).toEqual([
      "今日",
      "7日",
      "30日",
      "月を選ぶ",
    ]);
    await user.click(screen.getByRole("option", { name: "月を選ぶ" }));
    await settle();
    expect(search()).toEqual({ kind: "received", period: "month" });
    expect(lastQuery()).toMatchObject({ date_from: "2026-12-01", date_to: "2026-12-31" });
    await user.click(screen.getByRole("button", { name: "前月" }));
    await settle();
    expect(search()).toEqual({ kind: "received", period: "month", month: "2026-11" });
    expect(lastQuery()).toMatchObject({ date_from: "2026-11-01", date_to: "2026-11-30" });

    // 検索語: 選んだ行を外し、先頭へ。期間で「すべて」を選べる
    await user.click(rowButton("毛糸 05"));
    scrollList(300);
    await user.type(screen.getByRole("searchbox", { name: "商品名か番号" }), "毛糸{Enter}");
    await settle();
    expect(search()).toEqual({ kind: "received", period: "month", month: "2026-11", q: "毛糸" });
    expect(lastQuery()).toMatchObject({ keyword: "毛糸" });
    expect(listBox().scrollTop).toBe(0);
    await choose(user, "期間", "すべて");
    await settle();
    expect(search()).toEqual({ kind: "received", period: "all", q: "毛糸" });
    expect(lastQuery()).toMatchObject({ keyword: "毛糸", date_from: null, date_to: null });

    // ページ: page だけを変え、selected を外して先頭へ
    await user.click(rowButton("毛糸 06"));
    scrollList(300);
    await user.click(screen.getByRole("button", { name: "次のページ" }));
    await settle();
    expect(search()).toEqual({ kind: "received", period: "all", q: "毛糸", page: 2 });
    expect(lastQuery()).toMatchObject({ page: 2 });
    expect(listBox().scrollTop).toBe(0);

    // この商品だけを見る: 右に出ている行を selected に残し、その行が見える所に出る
    await user.click(rowButton("毛糸 的"));
    await user.click(screen.getByRole("button", { name: "この商品だけを見る" }));
    await settle();
    expect(search()).toEqual({ period: "all", product: "P-X", selected: "movement-36" });
    expect(lastQuery()).toMatchObject({ product_code: "P-X", keyword: null, group: null, page: 1 });
    expect(screen.queryByRole("searchbox", { name: "商品名か番号" })).toBeNull();
    expect(screen.getByText("毛糸 的 だけを見ています")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "すべての商品に戻す" })).toHaveFocus();
    expect(shownNames()).toHaveLength(25);
    const chosen = currentRow();
    expect(chosen !== null && rowTop(chosen) > BOX_HEIGHT && isInView(chosen)).toBe(true);
    expect(screen.queryByRole("button", { name: "この商品だけを見る" })).toBeNull();

    // すべての商品に戻す: 「すべて」の期間も外れる
    await user.click(screen.getByRole("button", { name: "すべての商品に戻す" }));
    await settle();
    expect(search()).toEqual({});
    expect(lastQuery()).toMatchObject({ product_code: null, date_from: "2026-11-23" });
    expect(listBox().scrollTop).toBe(0);

    // 先頭の行のままでも、右に出ている行が残る
    await user.click(screen.getByRole("button", { name: "この商品だけを見る" }));
    await settle();
    expect(search()).toEqual({ product: "P-X", selected: "movement-101" });
  });

  it("UI-06d: 「この商品だけを見る」は、画面に出ている期間を変えない", async () => {
    db.rows = [movementRow(1), movementRow(2)];
    const { user, router } = await renderApp("/inventory/history?q=%E5%95%86%E5%93%81&period=all");
    const lastQuery = () => listStockHistory.mock.lastCall?.[0];
    const period = () => screen.getByRole("combobox", { name: "期間" });
    await screen.findByRole("button", { name: rowName("商品001") });
    expect(period()).toHaveTextContent("すべて");
    // 検索語を消すと「すべて」は選べなくなり、30 日に戻る
    await user.clear(screen.getByRole("searchbox", { name: "商品名か番号" }));
    await user.keyboard("{Enter}");
    await settle();
    expect(period()).toHaveTextContent("30日");

    await user.click(screen.getByRole("button", { name: "この商品だけを見る" }));
    await settle();
    expect(period()).toHaveTextContent("30日");
    expect(lastQuery()).toMatchObject({ product_code: "P-001", date_from: "2026-11-23" });

    // 選んだ月も変えない
    await goTo(router, "/inventory/history?period=month&month=2026-11");
    await user.click(await screen.findByRole("button", { name: "この商品だけを見る" }));
    await settle();
    expect(period()).toHaveTextContent("月を選ぶ");
    expect(lastQuery()).toMatchObject({ product_code: "P-001", date_from: "2026-11-01" });
  });

  it("UI-06d: 検索語は先頭の 100 字で探し、欄の字も同じにする", async () => {
    const { user, router } = await renderApp();
    const box = () => screen.getByRole<HTMLInputElement>("searchbox", { name: "商品名か番号" });
    const keyword = () => listStockHistory.mock.lastCall?.[0].keyword;
    const hundred = "あ".repeat(100);
    const enter = async (text: string) => {
      await user.clear(box());
      await user.click(box());
      await user.paste(text);
      await user.keyboard("{Enter}");
      await settle();
    };

    await enter(`${"い".repeat(99)}う`);
    expect(keyword()).toBe(`${"い".repeat(99)}う`);
    expect(box().value).toBe(`${"い".repeat(99)}う`);

    await enter(`${hundred}う`);
    expect(keyword()).toBe(hundred);
    expect(router.state.location.search).toEqual({ q: hundred });
    expect(box().value).toBe(hundred);
    expect(box()).toHaveFocus();

    // Enter を押さずに足した 101 字目も、欄に残らない（探している字は変わらない）
    await user.type(box(), "え");
    expect(box().value).toBe(`${hundred}え`);
    await waitFor(() => {
      expect(box().value).toBe(hundred);
    });
    expect(keyword()).toBe(hundred);
    expect(box()).toHaveFocus();
  });
});

describe("StockHistoryPage キーボード (UI-06d-D9 / UI_TECH_STACK §5.2・§5.4)", () => {
  it("StockHistoryPage: 一覧の Tab の止まり先は 1 つで、上下・Home・End で行を選び、見える所へ動かす", async () => {
    db.rows = Array.from({ length: 40 }, (_, index) => movementRow(index + 1));
    const { user, router, history } = await renderApp();
    await screen.findByRole("button", { name: rowName("商品001") });
    await settle();
    const stops = () =>
      [...listBox().querySelectorAll<HTMLElement>("tbody button")]
        .filter((node) => node.tabIndex === 0)
        .map((node) => node.textContent);
    const expectAt = (name: string, selected: string) => {
      expect(router.state.location.search).toEqual({ selected });
      expect(rowButton(name)).toHaveFocus();
      expect(rowButton(name)).toHaveAttribute("aria-current", "true");
      expect(listBox().querySelectorAll('button[aria-current="true"]')).toHaveLength(1);
      expect(stops()).toEqual([name]);
      const row = currentRow();
      expect(row).toHaveTextContent(name);
      expect(row !== null && isInView(row)).toBe(true);
    };

    // まだ選んでいなければ、先頭の行に止まる
    expect(stops()).toEqual(["商品001"]);
    act(() => {
      rowButton("商品001").focus();
    });
    await user.keyboard("{ArrowDown}{ArrowDown}");
    await settle();
    expectAt("商品003", "movement-3");
    await user.keyboard("{ArrowUp}");
    await settle();
    expectAt("商品002", "movement-2");
    await user.keyboard("{End}");
    await settle();
    expectAt("商品030", "movement-30");
    await user.keyboard("{ArrowDown}");
    await settle();
    expectAt("商品030", "movement-30");
    await user.keyboard("{Home}");
    await settle();
    expectAt("商品001", "movement-1");
    expect(history.length).toBe(1);

    // 次の Tab は、残りの行を通らずに一覧の外へ出る
    await user.tab();
    expect(document.activeElement?.closest("tbody")).toBeNull();

    // 選んだ行が一覧に無ければ、先頭の行に止まる
    await goTo(router, "/inventory/history?selected=movement-99");
    await settle();
    expect(stops()).toEqual(["商品001"]);
  });

  it("StockHistoryPage: 行の button の名に日と「何があったか」が入り、右の欄に名がある", async () => {
    db.rows = [
      movementRow(1, { product_name: "商品A", group: "sold" }),
      countRow(1, 3, { product_name: "商品A", date: "2025-12-10" }),
    ];
    await renderApp();
    await screen.findByRole("button", { name: "商品A 12月20日 売れた" });
    expect(
      screen.getByRole("button", { name: "商品A 2025年12月10日 数を直した" }),
    ).toBeInTheDocument();
    expect(
      within(screen.getByRole("region", { name: "選んだ記録" })).getByRole("heading", { level: 2 }),
    ).toHaveTextContent("商品A");
  });
});

describe("StockHistoryPage 中身 (UI-06d-D3・D4 / SPEC-UNIT-D3)", () => {
  it("StockHistoryPage: 記録したときの在庫と今の在庫を分け、長さは m、数えた行は記録した数と「—」で出す", async () => {
    const cloth = { product_code: "P-M", product_name: "綿の布", stock_unit: "m" as const };
    // 保存した順は逆: 12/20 の売上を先に、12/18 の仕入れを後から入れた
    db.rows = [
      movementRow(1, {
        ...cloth,
        group: "sold",
        savedAt: "2026-12-20T10:00:00",
        movement: { quantity: -130, stock_after: 320 },
      }),
      countRow(2, 450, { ...cloth }),
      movementRow(3, {
        ...cloth,
        date: "2025-12-18",
        savedAt: "2026-12-21T16:05:09",
        group: "registered",
        movement: { quantity: 250, stock_after: 570, source: null, reference_type: null },
      }),
      movementRow(4, { date: "2025-12-18", movement: { quantity: 5, stock_after: 1234 } }),
    ];
    db.stock["P-M"] = { name: "綿の布", stock_unit: "m", stock_quantity: 777 };
    const { user } = await renderApp();
    await waitFor(() => {
      expect(currentStock()).toHaveTextContent("7.77 m");
    });

    const cells = [...listBox().querySelectorAll("tbody tr")].map((row) =>
      [...row.querySelectorAll("td")].map((cell) => cell.textContent),
    );
    expect(cells).toEqual([
      ["12月20日", "綿の布", "売れた", "-1.3 m減少", "3.2 m"],
      ["12月20日", "綿の布", "数を直した", "—", "記録した数4.5 m"],
      ["2025年12月18日", "綿の布", "登録したときの数", "+2.5 m増加", "5.7 m"],
      ["2025年12月18日", "商品004", "仕入れた", "+5増加", "1,234 個"],
    ]);
    // 同じ日が続く行の日は、読み上げにだけ渡す
    expect(
      [...listBox().querySelectorAll("tbody tr td:first-child span")].map((node) =>
        node.classList.contains("sr-only"),
      ),
    ).toEqual([false, true, false, true]);

    const fact = (term: string) => screen.getByText(term, { selector: "dt" }).nextElementSibling;
    expect(fact("日")).toHaveTextContent("12月20日");
    expect(fact("増減")).toHaveTextContent("-1.3 m減少");
    expect(fact("記録したときの在庫")).toHaveTextContent("3.2 m");
    expect(fact("保存した日時")).toHaveTextContent("2026-12-20 10:00:00");
    expect(screen.getByText("P-M")).toBeInTheDocument();

    await user.click(rowButton("綿の布", 1));
    expect(fact("何があったか")).toHaveTextContent("数を直した");
    expect(fact("増減")).toHaveTextContent("—");
    expect(fact("記録した数")).toHaveTextContent("4.5 m");
    expect(screen.queryByText("記録したときの在庫", { selector: "dt" })).toBeNull();
    expect(currentStock()).toHaveTextContent("7.77 m");

    await user.click(rowButton("綿の布", 2));
    expect(fact("記録したときの在庫")).toHaveTextContent("5.7 m");
    expect(fact("保存した日時")).toHaveTextContent("2026-12-21 16:05:09");
    expect(screen.getByText("元の記録はありません")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /を開く$/ })).toBeNull();
  });

  it("StockHistoryPage: 要再確認は範囲で出し、商品の情報が読めなくても一覧は残る", async () => {
    db.rows = [movementRow(1), movementRow(2)];
    db.stock["P-001"] = {
      name: "商品001",
      stock_quantity: 9,
      stock_recheck: true,
      stock_range_low: 8,
      stock_range_high: 9,
    };
    const { user } = await renderApp();
    await waitFor(() => {
      expect(currentStock()).toHaveTextContent("8〜9 個");
    });
    expect(within(currentStock()).getByText("要再確認")).toBeInTheDocument();
    expect(
      within(currentStock()).getByRole("link", { name: "棚卸しの画面で入れ直す" }),
    ).toBeInTheDocument();

    // 一度読めた商品の読み直しに失敗したら、前に読んだ数を出さない
    await user.click(rowButton("商品002"));
    await waitFor(() => {
      expect(currentStock()).toHaveTextContent("10 個");
    });
    getStockDetail.mockResolvedValue(FAILED);
    await user.click(rowButton("商品001"));
    await within(currentStock()).findByText("今の在庫を読めませんでした", undefined, {
      timeout: 3000,
    });
    expect(currentStock()).not.toHaveTextContent("8〜9");
    expect(shownNames()).toEqual(["商品001", "商品002"]);
    expect(screen.getByRole("link", { name: "入庫記録 #12 を開く" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "この商品だけを見る" })).toBeInTheDocument();
  });
});

describe("StockHistoryPage 読めないとき (UI-06d-D6・D10)", () => {
  it("StockHistoryPage: 読み込み中・0 件と解除・失敗と読み直し・範囲の外のページを見分ける", async () => {
    let release: () => void = () => undefined;
    gates.history = new Promise((resolve) => {
      release = resolve;
    });
    db.rows = Array.from({ length: 40 }, (_, index) => movementRow(index + 1));
    const { user, router } = await renderApp();
    const status = screen.getByRole("status");
    expect(status).toHaveTextContent("読み込んでいます");
    expect(status).not.toHaveTextContent("0 件");
    await act(async () => {
      release();
      await gates.history;
    });
    gates = {};
    await screen.findByRole("button", { name: rowName("商品001") });
    expect(status).toHaveTextContent("全 40 件のうち 1〜30 件を表示（1 / 2 ページ）");

    // 絞り込みで 0 件
    await user.type(screen.getByRole("searchbox", { name: "商品名か番号" }), "無い品{Enter}");
    await user.click(await screen.findByRole("button", { name: "絞り込みを解除" }));
    await screen.findByRole("button", { name: rowName("商品001") });
    expect(router.state.location.href).toBe("/inventory/history");

    // 範囲の外のページ
    await goTo(router, "/inventory/history?page=9");
    await user.click(await screen.findByRole("button", { name: "最初のページへ" }));
    await screen.findByRole("button", { name: rowName("商品001") });
    expect(router.state.location.href).toBe("/inventory/history");

    // 一度読めた後の読み直しの失敗: 前に読んだ行も右の中身も出さない
    await goTo(router, "/inventory/history?kind=sold");
    await screen.findByRole("button", { name: "絞り込みを解除" });
    listStockHistory.mockResolvedValue(FAILED);
    await goTo(router, "/inventory/history");
    const retry = await screen.findByRole("button", { name: "もう一度読む" }, { timeout: 3000 });
    expect(screen.getByRole("alert")).toHaveTextContent("在庫の履歴を読めませんでした");
    expect(status).toHaveTextContent("在庫の履歴を読めませんでした");
    expect(shownNames()).toEqual([]);
    expect(within(screen.getByRole("main")).queryByRole("heading", { level: 2 })).toBeNull();
    expect(screen.queryByText("絞り込みを解除")).toBeNull();

    listStockHistory.mockImplementation((query) =>
      Promise.resolve({ status: "ok", data: searchRows(query) }),
    );
    await user.click(retry);
    await screen.findByRole("button", { name: rowName("商品001") });
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it.each([
    {
      search: "?q=x",
      title: "この期間に在庫の動きはありません",
      next: "期間を「すべて」にすると、もっと前の動きも探せます",
    },
    {
      search: "?product=x&period=month",
      title: "この期間に在庫の動きはありません",
      next: "期間を「すべて」にすると、もっと前の動きも探せます",
    },
    {
      search: "?kind=sold",
      title: "この期間に在庫の動きはありません",
      next: "期間を長くするか、前の月を選んでください",
    },
    {
      search: "?q=x&period=all",
      title: "在庫の動きはありません",
      next: "検索語か「何があったか」を変えてください",
    },
    {
      search: "?product=x&period=all",
      title: "在庫の動きはありません",
      next: "「何があったか」を変えてください",
    },
  ])("UI-06d: 0 件（$search）では、期間の中だけの話かを分け、次の一手を出す", async (example) => {
    await renderApp(`/inventory/history${example.search}`);
    expect(await screen.findByRole("heading", { level: 3, name: example.title })).toBeVisible();
    expect(screen.getByText(example.next)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "絞り込みを解除" })).toBeInTheDocument();
  });

  it("UI-06d: 絞り込んでいないときの 0 件には、解除を出さない", async () => {
    await renderApp();
    expect(await screen.findByText("この期間に在庫の動きはありません")).toBeInTheDocument();
    expect(screen.getByText("期間を長くするか、前の月を選んでください")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("0 件");
    expect(screen.queryByRole("button", { name: "絞り込みを解除" })).toBeNull();
  });

  it("UI-06d: 行の印は、種類と ID の組にする", () => {
    expect(stockHistoryRowId(movementRow(7))).toBe("movement-7");
    expect(stockHistoryRowId(countRow(7, 3))).toBe("count-7");
  });
});
