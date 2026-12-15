// src/features/products/ProductFormPage.test.tsx

import { QueryClient, QueryClientProvider, QueryObserver } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState, type ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { commands, type RestoreMissingProduct, type RestorePreviousProduct } from "@/lib/bindings";
import { queryKeys } from "@/lib/query-keys";
import { d052InvalidationOracle, expectExactInvalidations } from "@/test/invalidation-oracle";
import { toast } from "sonner";
import {
  makeMockDepartment,
  makeMockProductWithRelations,
  makeMockSupplier,
} from "./lib/test-fixtures";
import { ProductFormPage } from "./ProductFormPage";
import { BatchEntry } from "./components/BatchEntry";
import { newEntry } from "./lib/batch-entry";

// U4: 離脱の確認に渡した dirty を記録する（何も変えないと false のまま）
const unsavedDirty = vi.hoisted(() => [] as boolean[]);
vi.mock("@/hooks/useUnsavedChangesWarning", () => ({
  useUnsavedChangesWarning: (dirty: boolean) => {
    unsavedDirty.push(dirty);
    return {
      isBlocked: false,
      continueEditing: vi.fn(),
      discardAndProceed: vi.fn(),
    };
  },
}));

vi.mock("@/lib/bindings", () => ({
  commands: {
    listDepartments: vi.fn(),
    listSuppliers: vi.fn(),
    createSupplier: vi.fn(),
    getSettings: vi.fn(),
    getProduct: vi.fn(),
    createProduct: vi.fn(),
    createProductBatch: vi.fn(),
    getUnconfirmedProductBatch: vi.fn(),
    acknowledgeProductBatch: vi.fn(),
    lookupProductNumber: vi.fn(),
    updateProduct: vi.fn(),
    toggleDiscontinue: vi.fn(),
  },
}));

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn(), dismiss: vi.fn() },
}));

const mockToastSuccess = vi.mocked(toast.success);

/** BIZ の拒否の message（30）。画面は出さない（51） */
const BIZ_RECOUNT_MESSAGE =
  "連動しない間の売上があります。今の数を入れてから在庫連動にしてください";

const mockListDepartments = vi.mocked(commands.listDepartments);
const mockListSuppliers = vi.mocked(commands.listSuppliers);
const mockGetProduct = vi.mocked(commands.getProduct);
const mockCreateSupplier = vi.mocked(commands.createSupplier);
const mockGetSettings = vi.mocked(commands.getSettings);
const mockCreateProduct = vi.mocked(commands.createProduct);
const createBatch = vi.mocked(commands.createProductBatch);
const readBatch = vi.mocked(commands.getUnconfirmedProductBatch);
const acknowledgeBatch = vi.mocked(commands.acknowledgeProductBatch);
const mockUpdateProduct = vi.mocked(commands.updateProduct);
const mockToggleDiscontinue = vi.mocked(commands.toggleDiscontinue);

function renderWithClient(
  ui: ReactNode,
  qc = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: Number.POSITIVE_INFINITY } },
  }),
) {
  return {
    queryClient: qc,
    ...render(<QueryClientProvider client={qc}>{ui}</QueryClientProvider>),
  };
}

beforeEach(() => {
  mockListDepartments.mockReset();
  mockListSuppliers.mockReset();
  mockGetProduct.mockReset();
  mockCreateSupplier.mockReset();
  mockGetSettings.mockReset();
  mockCreateProduct.mockReset();
  createBatch.mockReset();
  readBatch.mockReset().mockResolvedValue({ status: "ok", data: null });
  acknowledgeBatch.mockReset().mockResolvedValue({ status: "ok", data: null });
  mockUpdateProduct.mockReset();
  mockToggleDiscontinue.mockReset();
  mockToastSuccess.mockReset();
});

describe("ProductFormPage (UI-01b)", () => {
  it("REQ-907 / UI-01b-D19（撤去）: 修正の画面に「レジメモリNo.」を出さない", async () => {
    mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
    mockGetProduct.mockResolvedValue({ status: "ok", data: makeMockProductWithRelations() });

    renderWithClient(
      <ProductFormPage mode="edit" productCode="P-001" onNavigateToList={vi.fn()} />,
    );

    expect(await screen.findByLabelText(/^商品名/)).toBeInTheDocument();
    expect(screen.queryByLabelText("レジメモリNo.")).not.toBeInTheDocument();
    expect(screen.queryByText(/メモリNo/)).not.toBeInTheDocument();
  });

  it("REQ-101 / UI-01b-D4 submits a JAN-less create in any department with a retry key and shows the 店内コード hint", async () => {
    // 旧い「JAN が空なら独自コードを振れる部門だけ」の制限は D-188 で外した（51 UI-01b-D4・§7.5 Create 2・5）
    const user = userEvent.setup();
    mockListDepartments.mockResolvedValue({
      status: "ok",
      data: [makeMockDepartment({ id: 2, name: "通常部門" })],
    });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
    mockCreateProduct.mockResolvedValue({
      status: "ok",
      data: {
        product_code: "2402000010016",
        instore_code: "2402000010016",
        reassigned_product_codes: [],
        warnings: [],
      },
    });

    renderWithClient(<ProductFormPage mode="create" onNavigateToList={vi.fn()} />);

    await user.type(await screen.findByLabelText(/^商品名/), "テスト商品");
    expect(screen.getByLabelText("商品コード")).toHaveValue("保存時に自動決定");
    expect(
      screen.getByText("JANコードの無い商品は、保存時に店内コードを発行します。"),
    ).toBeInTheDocument();
    await user.click(screen.getByLabelText(/^部門/));
    await user.click(await screen.findByRole("option", { name: "通常部門" }));
    await user.clear(screen.getByLabelText(/^売価/));
    await user.type(screen.getByLabelText(/^売価/), "500");
    await user.clear(screen.getByLabelText(/^原価/));
    await user.type(screen.getByLabelText(/^原価/), "300");
    await user.click(screen.getByRole("button", { name: "登録する" }));

    await waitFor(() => {
      expect(mockCreateProduct).toHaveBeenCalledTimes(1);
    });
    expect(mockCreateProduct.mock.calls[0][0]).toMatchObject({
      jan_code: null,
      department_id: 2,
      plu_target: false,
      idempotency_key: expect.stringMatching(/^product-create-/) as string,
      confirmed_candidate_keys: null,
      reregister: null,
    });
  });

  describe("復元の後の再登録（51 §7.5 Create 2a、UI-01b-D27・D29、Test Plan reregister_prefill）", () => {
    const KEY = "2402000010016";
    // 復元の前の値の 1 組（43 §43.9）: 既定と違う値を全部の欄に持つ。要再確認（7〜12）・廃番
    const PREVIOUS: RestorePreviousProduct = {
      name: "毛糸 赤",
      jan_code: "01234565",
      department_name: "通常部門",
      supplier_name: "合成の取引先",
      selling_price: 1200,
      cost_price_centi: 8333,
      tax_rate: "8",
      stock_unit: "ball",
      stock_quantity: 9,
      stock_range: { low: 7, high: 12 },
      maker_code: "MK-1",
      pos_stock_sync: false,
      is_discontinued: true,
    };
    const rowOf = (previous: RestorePreviousProduct | null): RestoreMissingProduct => ({
      product_code: KEY,
      instore_code: KEY,
      has_reservation: true,
      previous,
    });
    const settingsOf = (rows: unknown) =>
      ({
        status: "ok",
        data: [
          {
            key: "restore_missing_products",
            value: typeof rows === "string" ? rows : JSON.stringify(rows),
            updated_at: "2026-12-11T00:00:00",
          },
        ],
      }) as Awaited<ReturnType<typeof commands.getSettings>>;
    const ORDER_GUIDE =
      "控えを取った日より後の日の売上は、この品を登録する前に取り込んでください。上の在庫数にもう入っている売上を、登録した後に取り込むと、その分が二重に引かれることがあります。";
    const DETAIL_GUIDE =
      "復元の前にまだ取り込んでいなかった売上は、先に取り込むと、この品の在庫から引かれません。「売上データ取込み」の「商品別CSV取込み（Z004）」タブの「取り込んだ記録を見る」から、その精算の「詳細を見る」を開き、「明細」でこの品の売上が別の品に入っていないかを確かめてから、初期在庫を棚の数に合わせてください。";
    const STOCK_GUIDE = "復元の前の在庫数を入れてあります。棚の数と違えば直してください。";
    const SUPPLIER_REQUIRED = "取引先を選び直してから保存してください";
    const onNavigateToList = vi.fn();
    const onNavigateToMissingList = vi.fn();

    const renderReregister = (queryClient?: QueryClient) =>
      renderWithClient(
        <ProductFormPage
          mode="create"
          reregister={{ productCode: KEY, instoreCode: KEY }}
          onNavigateToList={onNavigateToList}
          onNavigateToMissingList={onNavigateToMissingList}
        />,
        queryClient,
      );
    const chooseRadio = async (user: ReturnType<typeof userEvent.setup>, name: RegExp) => {
      await user.click(screen.getByRole("radio", { name }));
    };
    const TO_REGISTER = /^レジにも登録する（前の登録があれば今の品名・売価に更新する）/;
    const APP_ONLY = /^アプリにだけ登録し直す（レジは変えない）/;
    const save = async (user: ReturnType<typeof userEvent.setup>) => {
      await user.click(screen.getByRole("button", { name: "登録する" }));
    };

    beforeEach(() => {
      onNavigateToList.mockReset();
      onNavigateToMissingList.mockReset();
      unsavedDirty.length = 0;
      mockListDepartments.mockResolvedValue({
        status: "ok",
        data: [makeMockDepartment({ id: 2, name: "通常部門" })],
      });
      mockListSuppliers.mockResolvedValue({
        status: "ok",
        data: [
          makeMockSupplier({ id: 5, name: "合成の取引先" }),
          makeMockSupplier({ id: 6, name: "別の取引先" }),
        ],
      });
      mockGetSettings.mockResolvedValue(settingsOf([rowOf(PREVIOUS)]));
      mockCreateProduct.mockResolvedValue({
        status: "ok",
        data: {
          product_code: KEY,
          instore_code: KEY,
          reassigned_product_codes: [],
          warnings: [],
        },
      });
    });

    it("REQ-101 / REQ-907 UI-01b-D27: 前回の失敗を再訪後の取得結果にしない", async () => {
      const client = new QueryClient();
      mockGetSettings.mockRejectedValueOnce(new Error("読取り失敗"));
      const first = renderReregister(client);
      await screen.findByText("復元の前の内容を読めませんでした");
      first.unmount();
      let resolve!: (settings: Awaited<ReturnType<typeof commands.getSettings>>) => void;
      mockGetSettings.mockReturnValueOnce(
        new Promise((done) => {
          resolve = done;
        }),
      );
      renderReregister(client);
      await waitFor(() => {
        expect(mockGetSettings).toHaveBeenCalledTimes(2);
      });
      expect(screen.queryByText("復元の前の内容を読めませんでした")).toBeNull();
      expect(screen.queryByLabelText(/^商品名/)).toBeNull();
      resolve(settingsOf([rowOf(PREVIOUS)]));
      expect(await screen.findByLabelText(/^商品名/)).toHaveValue(PREVIOUS.name);
    });

    it("REQ-101 / REQ-907 UI-01b-D27: すぐに再訪しても最新の品名と数量を一緒に入れる", async () => {
      const client = new QueryClient();
      const view = renderReregister(client);
      expect(await screen.findByLabelText(/^商品名/)).toHaveValue(PREVIOUS.name);
      view.unmount();
      mockGetSettings.mockResolvedValueOnce(
        settingsOf([rowOf({ ...PREVIOUS, name: "毛糸 青", stock_quantity: 7 })]),
      );
      renderReregister(client);
      await screen.findByText("毛糸 青 を、前と同じ番号で登録し直します");
      expect(screen.getByLabelText(/^商品名/)).toHaveValue("毛糸 青");
      expect(screen.getByLabelText(/^初期在庫/)).toHaveValue("7");
      expect(mockGetSettings).toHaveBeenCalledTimes(2);
    });

    it("REQ-101 / REQ-907 UI-01b-D27: JANの入力だけではレジへの登録を選ばない", async () => {
      const user = userEvent.setup();
      renderReregister();
      const jan = await screen.findByLabelText("JANコード");
      await user.clear(jan);
      await user.type(jan, "49123456");
      expect(screen.getByRole("radio", { name: TO_REGISTER })).not.toBeChecked();
      expect(screen.getByRole("radio", { name: APP_ONLY })).not.toBeChecked();
      expect(screen.queryByLabelText("レジにバーコード登録する")).toBeNull();
      await save(user);
      expect(mockCreateProduct).not.toHaveBeenCalled();
      await chooseRadio(user, APP_ONLY);
      await user.clear(jan);
      await user.type(jan, "49123456");
      expect(screen.getByRole("radio", { name: APP_ONLY })).toBeChecked();
    });

    it("REQ-101 / REQ-907 UI-01b-D27: 期限切れの同名の取引先は再取得に失敗しても代わりに送らない", async () => {
      const user = userEvent.setup();
      const client = new QueryClient();
      client.setQueryData(
        queryKeys.productForm.suppliers(),
        [makeMockSupplier({ id: 77, name: "合成の取引先" })],
        { updatedAt: 1 },
      );
      let fail!: (error: Error) => void;
      mockListSuppliers.mockReturnValueOnce(
        new Promise((_, reject) => {
          fail = reject;
        }),
      );
      renderReregister(client);
      await waitFor(() => {
        expect(client.getQueryState(queryKeys.productForm.restoreMissingList())?.status).toBe(
          "success",
        );
        expect(client.getQueryState(queryKeys.productList.departments())?.status).toBe("success");
      });
      expect(mockListSuppliers).toHaveBeenCalledTimes(1);
      expect(screen.queryByRole("button", { name: "登録する" })).not.toBeInTheDocument();
      fail(new Error("取引先取得失敗"));
      await screen.findByText("取引先候補を取得できませんでした");
      await chooseRadio(user, APP_ONLY);
      await save(user);
      expect(mockCreateProduct).not.toHaveBeenCalled();
      expect(screen.getByText(SUPPLIER_REQUIRED)).toBeInTheDocument();
      expect(screen.getByLabelText("取引先")).toHaveTextContent("選択してください");
      expect(
        screen.queryByText("取引先を指定しない登録・保存は続行できます。"),
      ).not.toBeInTheDocument();
    });

    it("REQ-101 / REQ-907 UI-01b-D8: 前の取引先がない品は候補の取得に失敗しても未指定で再登録できる", async () => {
      const user = userEvent.setup();
      mockGetSettings.mockResolvedValue(settingsOf([rowOf({ ...PREVIOUS, supplier_name: null })]));
      mockListSuppliers.mockRejectedValueOnce(new Error("取引先取得失敗"));
      renderReregister();
      await screen.findByText("取引先を指定しない登録・保存は続行できます。");
      expect(screen.getByLabelText("取引先")).toHaveTextContent("取引先なし");
      await chooseRadio(user, APP_ONLY);
      await save(user);
      await waitFor(() => {
        expect(onNavigateToMissingList).toHaveBeenCalledOnce();
      });
      expect(mockCreateProduct.mock.calls[0][0].supplier_id).toBeNull();
    });

    it("REQ-101 / REQ-907 UI-01b-D27: 送信中にレジの選択も商品も変えられず、送った内容で一覧に戻る", async () => {
      const user = userEvent.setup();
      let finish!: (value: Awaited<ReturnType<typeof commands.createProduct>>) => void;
      mockCreateProduct.mockReturnValueOnce(
        new Promise((resolve) => {
          finish = resolve;
        }),
      );
      renderReregister();
      const name = await screen.findByLabelText(/^商品名/);
      await user.type(name, "A");
      await chooseRadio(user, APP_ONLY);
      await save(user);
      await waitFor(() => {
        expect(screen.getByRole("button", { name: "登録する" })).toBeDisabled();
      });
      expect(mockCreateProduct.mock.calls[0][0]).toMatchObject({
        plu_target: false,
        name: "毛糸 赤A",
      });
      expect(unsavedDirty[unsavedDirty.length - 1]).toBe(true);
      await chooseRadio(user, TO_REGISTER);
      await user.type(name, "青");
      expect(screen.getByRole("radio", { name: APP_ONLY })).toBeChecked();
      expect(name).toHaveValue("毛糸 赤A");
      for (const select of screen.getAllByRole("combobox")) {
        expect(select).toBeDisabled();
        await user.click(select);
        expect(select).toHaveAttribute("aria-expanded", "false");
      }
      for (const field of [
        ...screen.getAllByRole("radio"),
        ...screen.getAllByRole("checkbox"),
        ...screen.getAllByRole("textbox"),
        screen.getByLabelText("取引先"),
        screen.getByRole("button", { name: "袋の値段から出す" }),
      ]) {
        expect(field).toBeDisabled();
      }
      finish({
        status: "ok",
        data: { product_code: KEY, instore_code: KEY, reassigned_product_codes: [], warnings: [] },
      });
      await waitFor(() => {
        expect(onNavigateToMissingList).toHaveBeenCalledOnce();
      });
      expect(mockCreateProduct).toHaveBeenCalledOnce();
      expect(unsavedDirty[unsavedDirty.length - 1]).toBe(false);
    });

    it("REQ-101 / REQ-907 UI-01b-D27: 保存失敗後は入力と選択を残し、直して再登録できる", async () => {
      const user = userEvent.setup();
      mockCreateProduct.mockRejectedValueOnce(new Error("登録失敗"));
      renderReregister();
      const name = await screen.findByLabelText(/^商品名/);
      await user.type(name, "A");
      await chooseRadio(user, APP_ONLY);
      await save(user);
      await screen.findByText("保存できませんでした");
      expect(onNavigateToMissingList).not.toHaveBeenCalled();
      expect(name).toHaveValue("毛糸 赤A");
      expect(screen.getByRole("radio", { name: APP_ONLY })).toBeChecked();
      await chooseRadio(user, TO_REGISTER);
      await user.type(name, "B");
      await save(user);
      await waitFor(() => {
        expect(onNavigateToMissingList).toHaveBeenCalledOnce();
      });
      expect(mockCreateProduct.mock.calls[1][0]).toMatchObject({
        name: "毛糸 赤AB",
        plu_target: true,
      });
    });

    it("REQ-101 / REQ-907 UI-01b-D27: JANなしの再登録は予約の商品キーを表示し、新しい番号の発行を案内しない", async () => {
      const productCode = "01234565";
      mockGetSettings.mockResolvedValue(
        settingsOf([{ ...rowOf({ ...PREVIOUS, jan_code: null }), product_code: productCode }]),
      );
      renderWithClient(
        <ProductFormPage
          mode="create"
          reregister={{ productCode, instoreCode: KEY }}
          onNavigateToList={onNavigateToList}
        />,
      );
      await screen.findByText("毛糸 赤 を、前と同じ番号で登録し直します");
      expect(screen.getByLabelText("JANコード")).toHaveValue("");
      expect(screen.queryByText(/保存時に店内コードを発行/)).not.toBeInTheDocument();
      expect(screen.getByLabelText("商品コード")).toHaveValue(productCode);
      expect(screen.getByLabelText("商品コード")).toHaveAttribute("readonly");
      expect(screen.getByText(KEY)).toBeInTheDocument();
    });

    it("REQ-101 / REQ-907 UI-01b-D27（TD-1284・1285・1292）: 案内に品名が出て、復元の前の値が全部の欄に入って開き、開いただけでは未保存にならず、直した値で 1 回登録して一覧へ戻る。オフの在庫連動は単位を変えてもオフのまま", async () => {
      const user = userEvent.setup();
      renderReregister();

      // 案内: どの品か（品名）と、変えられない商品キー・店内コード
      expect(
        await screen.findByText("毛糸 赤 を、前と同じ番号で登録し直します"),
      ).toBeInTheDocument();
      expect(screen.getAllByText(KEY)).toHaveLength(2);
      expect(
        screen.getByText(
          "復元の前の内容を入れてあります。違うところは直してから保存してください。",
        ),
      ).toBeInTheDocument();
      // 入れる欄（先頭の 0 を保つ元JAN、原価は円、数量単位・税率・部門・取引先は名前で）
      expect(screen.getByLabelText(/^商品名/)).toHaveValue("毛糸 赤");
      expect(screen.getByLabelText("JANコード")).toHaveValue("01234565");
      expect(screen.getByLabelText("メーカー品番")).toHaveValue("MK-1");
      expect(screen.getByLabelText(/^売価/)).toHaveValue("1200");
      expect(screen.getByLabelText(/^原価/)).toHaveValue("83.33");
      expect(screen.getByLabelText(/^初期在庫/)).toHaveValue("9");
      expect(screen.getByLabelText(/^部門/)).toHaveTextContent("通常部門");
      expect(screen.getByRole("button", { name: /^取引先/ })).toHaveTextContent("合成の取引先");
      expect(screen.getByLabelText("税率")).toHaveTextContent("8%");
      expect(screen.getByLabelText("数量単位")).toHaveTextContent("玉");
      const posSync = screen.getByRole("checkbox", { name: /^POS販売で在庫を減らす/ });
      expect(posSync).not.toBeChecked();
      // 入れない欄: レジの二択は未選択
      expect(screen.getByRole("radio", { name: TO_REGISTER })).not.toBeChecked();
      expect(screen.getByRole("radio", { name: APP_ONLY })).not.toBeChecked();
      // 初期在庫の欄の下: 復元の前の在庫数の文、当時の範囲（TD-1292）、順の案内と合わせる案内（UI-01b-D29）
      expect(screen.getByText(STOCK_GUIDE)).toBeInTheDocument();
      expect(screen.getByText("復元の前も要再確認でした（7〜12 玉）。")).toBeInTheDocument();
      expect(screen.getByText(ORDER_GUIDE)).toBeInTheDocument();
      expect(screen.getByText(DETAIL_GUIDE)).toBeInTheDocument();
      // 開いただけでは未保存の変更にしない
      expect(unsavedDirty.every((dirty) => !dirty)).toBe(true);

      // 数量単位だけを別の個数の単位に変えても、復元の値でオフの在庫連動を提案で書き換えない
      await user.click(screen.getByLabelText("数量単位"));
      await user.click(await screen.findByRole("option", { name: "個" }));
      expect(posSync).not.toBeChecked();
      // 値を直す（代表の値 9 を棚の数に）
      await user.clear(screen.getByLabelText(/^初期在庫/));
      await user.type(screen.getByLabelText(/^初期在庫/), "10");

      // 二択を選ぶまで保存しない
      await save(user);
      expect(
        await screen.findByText(
          "レジにも登録するか、アプリにだけ登録し直すかを選んでから保存してください",
        ),
      ).toBeInTheDocument();
      expect(mockCreateProduct).not.toHaveBeenCalled();
      await chooseRadio(user, TO_REGISTER);
      await save(user);

      await waitFor(() => {
        expect(onNavigateToMissingList).toHaveBeenCalledTimes(1);
      });
      expect(mockCreateProduct).toHaveBeenCalledTimes(1);
      const request = mockCreateProduct.mock.calls[0][0];
      expect(request).toMatchObject({
        jan_code: "01234565",
        name: "毛糸 赤",
        department_id: 2,
        supplier_id: 5,
        selling_price: 1200,
        cost_price_centi: 8333,
        tax_rate: "8",
        stock_unit: "pcs",
        initial_stock: 10,
        maker_code: "MK-1",
        pos_stock_sync: false,
        plu_target: true,
        reregister: { product_code: KEY, instore_code: KEY },
      });
      // 廃番の値は要求に入らない（登録した品は表示中。TD-1288）
      expect(JSON.stringify(request)).not.toMatch(/discontinued/);
      expect(onNavigateToList).not.toHaveBeenCalled();
    });

    it("REQ-101 / REQ-907 UI-01b-D27・D29: `m` の品の在庫数 130 は初期在庫 1.3 で入り、要再確認でない品には範囲の文が出ず、負の在庫数はそのまま入って 0 以上に直すまで保存できない。前の取引先が無い品は「取引先なし」のまま保存できる", async () => {
      const user = userEvent.setup();
      mockGetSettings.mockResolvedValue(
        settingsOf([
          rowOf({
            ...PREVIOUS,
            supplier_name: null,
            stock_unit: "m",
            stock_quantity: 130,
            stock_range: null,
          }),
        ]),
      );
      const length = renderReregister();
      expect(await screen.findByLabelText(/^初期在庫/)).toHaveValue("1.3");
      expect(screen.getByText(STOCK_GUIDE)).toBeInTheDocument();
      expect(screen.queryByText(/要再確認/)).not.toBeInTheDocument();
      // 「POS販売で在庫を減らす」がオフの品にも同じ案内が出る（出し分けない）
      expect(screen.getByText(ORDER_GUIDE)).toBeInTheDocument();
      expect(screen.getByText(DETAIL_GUIDE)).toBeInTheDocument();
      expect(screen.getByRole("button", { name: /^取引先/ })).toHaveTextContent("取引先なし");
      length.unmount();

      mockGetSettings.mockResolvedValue(
        settingsOf([
          rowOf({ ...PREVIOUS, supplier_name: null, stock_quantity: -4, stock_range: null }),
        ]),
      );
      renderReregister();
      const stock = await screen.findByLabelText(/^初期在庫/);
      expect(stock).toHaveValue("-4");
      await chooseRadio(user, APP_ONLY);
      await save(user);
      expect(
        await screen.findByText("初期在庫は0以上の整数で入力してください"),
      ).toBeInTheDocument();
      expect(mockCreateProduct).not.toHaveBeenCalled();
      await user.clear(stock);
      await user.type(stock, "3");
      await save(user);
      await waitFor(() => {
        expect(mockCreateProduct).toHaveBeenCalledTimes(1);
      });
      expect(mockCreateProduct.mock.calls[0][0]).toMatchObject({
        initial_stock: 3,
        supplier_id: null,
        plu_target: false,
      });
    });

    it("REQ-101 / REQ-907 UI-01b-D27・D29: 復元の前の値の無い行・組に当たる行の無い search は通常の初期値で開き、案内は商品キーで呼び、順の案内を出さない。通常の新規は一覧を読まない", async () => {
      for (const rows of [
        [rowOf(null)],
        [{ ...rowOf(PREVIOUS), instore_code: "2402000020015" }],
        [],
      ]) {
        mockGetSettings.mockResolvedValue(settingsOf(rows));
        const view = renderReregister();
        expect(
          await screen.findByText(`商品キー ${KEY} の品 を、前と同じ番号で登録し直します`),
        ).toBeInTheDocument();
        expect(
          screen.getByText(
            "この品は、復元の前の内容が残っていません。商品名などを入れてください。",
          ),
        ).toBeInTheDocument();
        expect(screen.getByLabelText(/^商品名/)).toHaveValue("");
        expect(screen.getByLabelText("商品コード")).toHaveValue(KEY);
        expect(screen.queryByText(/保存時に店内コードを発行/)).not.toBeInTheDocument();
        expect(screen.getByLabelText("JANコード")).toHaveValue("");
        expect(screen.getByLabelText(/^初期在庫/)).toHaveValue("0");
        expect(screen.getByRole("checkbox", { name: /^POS販売で在庫を減らす/ })).toBeChecked();
        expect(screen.getByRole("button", { name: /^取引先/ })).toHaveTextContent("取引先なし");
        for (const text of [STOCK_GUIDE, ORDER_GUIDE, DETAIL_GUIDE]) {
          expect(screen.queryByText(text)).not.toBeInTheDocument();
        }
        expect(screen.queryByText(/復元の前の内容を入れてあります/)).not.toBeInTheDocument();
        view.unmount();
      }

      mockGetSettings.mockClear();
      renderWithClient(<ProductFormPage mode="create" onNavigateToList={vi.fn()} />);
      expect(await screen.findByLabelText(/^商品名/)).toHaveValue("");
      for (const text of [STOCK_GUIDE, ORDER_GUIDE, DETAIL_GUIDE]) {
        expect(screen.queryByText(text)).not.toBeInTheDocument();
      }
      expect(mockGetSettings).not.toHaveBeenCalled();
    });

    it("REQ-101 / REQ-907 UI-01b-D27: 一覧の読取りの失敗（取得の失敗、欄の欠けた行、範囲の値の並びが違う行）は form を出さず、再試行でき、一覧へ戻れる", async () => {
      const user = userEvent.setup();
      // JSON にすると `stock_range` の欄が欠ける
      const withoutRange = { ...PREVIOUS, stock_range: undefined };
      const failures: Awaited<ReturnType<typeof commands.getSettings>>[] = [
        {
          status: "error",
          error: {
            kind: "internal",
            message: "設定を読めません",
            field: null,
            error_id: null,
            stocktake_recovery: null,
          },
        } as never,
        settingsOf("{broken"),
        settingsOf([{ ...rowOf(null), previous: withoutRange }]),
        settingsOf([rowOf({ ...PREVIOUS, stock_range: { low: 12, high: 7 } })]),
        // 別の組の行でも、形が違えば一覧の全体が読取りの失敗
        settingsOf([rowOf(PREVIOUS), { product_code: "K-1" }]),
      ];
      for (const failure of failures) {
        mockGetSettings.mockReset();
        mockGetSettings.mockResolvedValueOnce(failure);
        const view = renderReregister();
        expect(await screen.findByText("復元の前の内容を読めませんでした")).toBeInTheDocument();
        // 既定の値で黙って開かない
        expect(screen.queryByLabelText(/^商品名/)).not.toBeInTheDocument();
        expect(screen.queryByRole("button", { name: "登録する" })).not.toBeInTheDocument();

        // 開くたびに読む（前の読取りの結果を使い回さない）: 再試行で読めれば form が出る
        mockGetSettings.mockResolvedValue(settingsOf([rowOf(PREVIOUS)]));
        await user.click(screen.getByRole("button", { name: "もう一度読む" }));
        expect(await screen.findByLabelText(/^商品名/)).toHaveValue("毛糸 赤");
        view.unmount();
      }

      mockGetSettings.mockReset();
      mockGetSettings.mockResolvedValue(settingsOf("{broken"));
      renderReregister();
      await user.click(await screen.findByRole("button", { name: "復元の後に直す品の一覧へ戻る" }));
      expect(onNavigateToMissingList).toHaveBeenCalledTimes(1);
      expect(mockCreateProduct).not.toHaveBeenCalled();
    });

    it("REQ-101 / REQ-907 UI-01b-D27（D-127）: 前の取引先の名前が今の候補に無ければ未選択で開いて前の名前を名指し、選ぶまで登録しない。今ある取引先・新しく足した同じ名前・「取引先なし」のどれを選んでも保存できる", async () => {
      const NOTICE =
        "復元の前の取引先「合成の取引先」は、いまの取引先にありません。取引先を選び直してください。同じ名前は「新しい取引先を追加」で足せます。";
      const openPicker = async (user: ReturnType<typeof userEvent.setup>) => {
        await user.click(screen.getByRole("button", { name: /^取引先/ }));
        return within(await screen.findByRole("dialog", { name: "取引先を選択" }));
      };
      const choices: {
        label: string;
        choose: (user: ReturnType<typeof userEvent.setup>) => Promise<void>;
        supplierId: number | null;
      }[] = [
        {
          label: "今ある取引先",
          choose: async (user) => {
            const picker = await openPicker(user);
            // ピッカーの中でも未選択（「取引先なし」を選択中にしない）
            expect(picker.getByText("未選択")).toBeInTheDocument();
            expect(picker.queryByText("選択中")).not.toBeInTheDocument();
            await user.click(picker.getByRole("button", { name: "別の取引先" }));
          },
          supplierId: 6,
        },
        {
          label: "取引先なし",
          choose: async (user) => {
            await user.click((await openPicker(user)).getByRole("button", { name: "取引先なし" }));
          },
          supplierId: null,
        },
        {
          label: "新しい取引先を追加で同じ名前を足す",
          choose: async (user) => {
            const created = makeMockSupplier({ id: 9, name: "合成の取引先" });
            mockCreateSupplier.mockResolvedValue({ status: "ok", data: created });
            mockListSuppliers.mockResolvedValue({
              status: "ok",
              data: [makeMockSupplier({ id: 6, name: "別の取引先" }), created],
            });
            await user.click(
              (await openPicker(user)).getByRole("button", { name: "新しい取引先を追加" }),
            );
            await user.type(await screen.findByLabelText("取引先名"), "合成の取引先");
            await user.click(screen.getByRole("button", { name: "追加する" }));
          },
          supplierId: 9,
        },
      ];
      for (const { label, choose, supplierId } of choices) {
        const user = userEvent.setup();
        mockCreateProduct.mockClear();
        mockListSuppliers.mockResolvedValue({
          status: "ok",
          data: [makeMockSupplier({ id: 6, name: "別の取引先" })],
        });
        const view = renderReregister();
        expect(await screen.findByText(NOTICE), label).toBeInTheDocument();
        // 未選択（「取引先なし」に寄せない）
        expect(screen.getByRole("button", { name: /^取引先/ })).toHaveTextContent(
          "選択してください",
        );
        await chooseRadio(user, TO_REGISTER);
        await save(user);
        expect(await screen.findByText(SUPPLIER_REQUIRED), label).toBeInTheDocument();
        expect(mockCreateProduct, label).not.toHaveBeenCalled();

        await choose(user);
        await waitFor(() => {
          expect(screen.queryByText(NOTICE), label).not.toBeInTheDocument();
        });
        await save(user);
        await waitFor(() => {
          expect(mockCreateProduct, label).toHaveBeenCalledTimes(1);
        });
        expect(mockCreateProduct.mock.calls[0][0].supplier_id, label).toBe(supplierId);
        view.unmount();
      }
    });

    it("REQ-101 / REQ-907 UI-01b-D27（D-127）: 同じ名前の取引先は ID が違っても選んだ状態で開き、候補を取得できない間は選ぶまで登録せず、前の部門の名前が無ければ部門を未選択で開いて名指す", async () => {
      const user = userEvent.setup();
      // 同じ名前が別の ID で在る（復元で ID が変わった）
      mockListSuppliers.mockResolvedValue({
        status: "ok",
        data: [makeMockSupplier({ id: 77, name: "合成の取引先" })],
      });
      const sameName = renderReregister();
      await screen.findByText("毛糸 赤 を、前と同じ番号で登録し直します");
      expect(screen.getByRole("button", { name: /^取引先/ })).toHaveTextContent("合成の取引先");
      await chooseRadio(user, APP_ONLY);
      await save(user);
      await waitFor(() => {
        expect(mockCreateProduct).toHaveBeenCalledTimes(1);
      });
      expect(mockCreateProduct.mock.calls[0][0].supplier_id).toBe(77);
      sameName.unmount();

      // 取引先の候補を取得できない: 前の取引先がある品は、選ぶまで登録しない（「取引先なし」に寄せて保存しない）
      mockCreateProduct.mockClear();
      mockListSuppliers.mockResolvedValue({
        status: "error",
        error: {
          kind: "internal",
          message: "取引先取得失敗",
          field: null,
          error_id: null,
          stocktake_recovery: null,
        },
      } as never);
      const noCandidates = renderReregister();
      expect(await screen.findByText("取引先候補を取得できませんでした")).toBeInTheDocument();
      expect(
        screen.queryByText("取引先を指定しない登録・保存は続行できます。"),
      ).not.toBeInTheDocument();
      await chooseRadio(user, APP_ONLY);
      await save(user);
      expect(await screen.findByText(SUPPLIER_REQUIRED)).toBeInTheDocument();
      expect(mockCreateProduct).not.toHaveBeenCalled();
      noCandidates.unmount();

      // 前の部門の名前が今の候補に無い
      mockListSuppliers.mockResolvedValue({
        status: "ok",
        data: [makeMockSupplier({ id: 5, name: "合成の取引先" })],
      });
      mockListDepartments.mockResolvedValue({
        status: "ok",
        data: [makeMockDepartment({ id: 3, name: "別の部門" })],
      });
      renderReregister();
      const NOTICE =
        "復元の前の部門「通常部門」は、いまの部門にありません。部門を選び直してください。";
      expect(await screen.findByText(NOTICE)).toBeInTheDocument();
      expect(screen.getByLabelText(/^部門/)).toHaveTextContent("選択してください");
      await chooseRadio(user, APP_ONLY);
      await save(user);
      expect(await screen.findByText("部門を選択してください")).toBeInTheDocument();
      expect(mockCreateProduct).not.toHaveBeenCalled();
      await user.click(screen.getByLabelText(/^部門/));
      await user.click(await screen.findByRole("option", { name: "別の部門" }));
      expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();
      await save(user);
      await waitFor(() => {
        expect(mockCreateProduct).toHaveBeenCalledTimes(1);
      });
      expect(mockCreateProduct.mock.calls[0][0]).toMatchObject({
        department_id: 3,
        supplier_id: 5,
      });
    });
  });

  it("allows no-supplier create when supplier options fail", async () => {
    const user = userEvent.setup();
    const onNavigateToList = vi.fn();
    mockListDepartments.mockResolvedValue({
      status: "ok",
      data: [makeMockDepartment({ id: 1 })],
    });
    mockListSuppliers.mockResolvedValue({
      status: "error",
      error: {
        kind: "internal",
        message: "取引先取得失敗",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });
    mockCreateProduct.mockResolvedValue({
      status: "ok",
      data: {
        product_code: "Y-0001",
        instore_code: null,
        reassigned_product_codes: [],
        warnings: [],
      },
    });

    const { queryClient } = renderWithClient(
      <ProductFormPage
        mode="create"
        returnTo="/products?q=布"
        onNavigateToList={onNavigateToList}
      />,
    );
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");

    await user.type(await screen.findByLabelText(/^商品名/), "テスト商品");
    await user.click(screen.getByLabelText(/^部門/));
    await user.click(await screen.findByRole("option", { name: "毛糸" }));
    await user.clear(screen.getByLabelText(/^売価/));
    await user.type(screen.getByLabelText(/^売価/), "500");
    await user.clear(screen.getByLabelText(/^原価/));
    await user.type(screen.getByLabelText(/^原価/), "300");
    await user.click(screen.getByRole("button", { name: "登録する" }));

    await waitFor(() => {
      expect(mockCreateProduct).toHaveBeenCalledWith(
        expect.objectContaining({ supplier_id: null }),
      );
    });
    await waitFor(() => {
      expect(onNavigateToList).toHaveBeenCalledWith("/products?q=%E5%B8%83");
    });
    // UI-01b-D14: 保存成功 toast（id 固定）
    expect(mockToastSuccess).toHaveBeenCalledWith(
      expect.stringContaining("Y-0001"),
      expect.objectContaining({ id: "product-save-success" }),
    );
    expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.productCreate());
  });

  it("blocks save when department options fail", async () => {
    mockListDepartments.mockResolvedValue({
      status: "error",
      error: {
        kind: "internal",
        message: "部門取得失敗",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });

    renderWithClient(<ProductFormPage mode="create" onNavigateToList={vi.fn()} />);

    expect(await screen.findByText("部門候補を取得できませんでした")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "登録する" })).toBeDisabled();
  });

  it("shows recovery when edit target is not found", async () => {
    const user = userEvent.setup();
    const onNavigateToList = vi.fn();
    mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
    mockGetProduct.mockResolvedValue({
      status: "error",
      error: {
        kind: "not_found",
        message: "商品が見つかりません",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });

    renderWithClient(
      <ProductFormPage
        mode="edit"
        productCode="P-MISSING"
        returnTo="/products?page=2"
        onNavigateToList={onNavigateToList}
      />,
    );

    expect(await screen.findByText("商品が見つかりません")).toBeInTheDocument();
    expect(screen.getByText("商品一覧へ戻って、もう一度選択してください。")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "一覧へ戻る" }));

    expect(onNavigateToList).toHaveBeenCalledWith("/products?page=2");
  });

  it("edit save sends only supported changed fields and preserves form on duplicate error", async () => {
    const user = userEvent.setup();
    mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [makeMockSupplier({ id: 1 })] });
    mockGetProduct.mockResolvedValue({
      status: "ok",
      data: makeMockProductWithRelations({ product_code: "P-001", name: "変更前" }),
    });
    mockUpdateProduct.mockResolvedValue({
      status: "error",
      error: {
        kind: "duplicate",
        message: "この商品コードは既に使用されています",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });

    const { queryClient } = renderWithClient(
      <ProductFormPage mode="edit" productCode="P-001" onNavigateToList={vi.fn()} />,
    );
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");

    const name = await screen.findByLabelText(/^商品名/);
    await user.clear(name);
    await user.type(name, "変更後");
    await user.click(screen.getByRole("button", { name: "保存する" }));

    await waitFor(() => {
      expect(mockUpdateProduct).toHaveBeenCalledWith("P-001", { name: "変更後" });
    });
    expect(await screen.findByText("この商品コードは既に使用されています")).toBeInTheDocument();
    expect(screen.getByDisplayValue("変更後")).toBeInTheDocument();
    expect(invalidateSpy).not.toHaveBeenCalled();
  });

  it("UI-01b-D23: 単位を変えて保存すると stock_unit を送り、拒否は保存の error に出る", async () => {
    const user = userEvent.setup();
    mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
    mockGetProduct.mockResolvedValue({
      status: "ok",
      data: makeMockProductWithRelations({ product_code: "P-001", stock_unit: "pcs" }),
    });
    mockUpdateProduct.mockResolvedValue({
      status: "error",
      error: {
        kind: "validation",
        message: "在庫単位は個数の単位どうしでだけ変えられます",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });

    renderWithClient(
      <ProductFormPage mode="edit" productCode="P-001" onNavigateToList={vi.fn()} />,
    );

    await user.click(await screen.findByLabelText("数量単位"));
    await user.click(await screen.findByRole("option", { name: "玉" }));
    await user.click(screen.getByRole("button", { name: "保存する" }));

    await waitFor(() => {
      expect(mockUpdateProduct).toHaveBeenCalledWith("P-001", { stock_unit: "ball" });
    });
    expect(
      await screen.findByText("在庫単位は個数の単位どうしでだけ変えられます"),
    ).toBeInTheDocument();
  });

  it("D-052-C2a update success invalidates the exact independent oracle set", async () => {
    const user = userEvent.setup();
    const onNavigateToList = vi.fn();
    mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
    mockGetProduct.mockResolvedValue({
      status: "ok",
      data: makeMockProductWithRelations({ product_code: "P-001", name: "変更前" }),
    });
    mockUpdateProduct.mockResolvedValue({ status: "ok", data: { warnings: [] } });

    const { queryClient } = renderWithClient(
      <ProductFormPage mode="edit" productCode="P-001" onNavigateToList={onNavigateToList} />,
    );
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");

    const name = await screen.findByLabelText(/^商品名/);
    await user.clear(name);
    await user.type(name, "変更後");
    await user.click(screen.getByRole("button", { name: "保存する" }));

    await waitFor(() => {
      expect(onNavigateToList).toHaveBeenCalled();
      expectExactInvalidations(
        invalidateSpy.mock.calls,
        d052InvalidationOracle.productUpdate("P-001"),
      );
    });
  });

  it("D-052-C2b discontinue toggle invalidates the same exact update oracle set", async () => {
    const user = userEvent.setup();
    mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
    mockGetProduct.mockResolvedValue({
      status: "ok",
      data: makeMockProductWithRelations({ product_code: "P-001", name: "廃番対象" }),
    });
    mockToggleDiscontinue.mockResolvedValue({ status: "ok", data: true });

    const { queryClient } = renderWithClient(
      <ProductFormPage mode="edit" productCode="P-001" onNavigateToList={vi.fn()} />,
    );
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");

    await user.click(await screen.findByRole("button", { name: "廃番にする" }));
    await user.click(screen.getByRole("button", { name: "廃番にする" }));

    await waitFor(() => {
      expect(mockToggleDiscontinue).toHaveBeenCalledWith("P-001");
      expectExactInvalidations(
        invalidateSpy.mock.calls,
        d052InvalidationOracle.productUpdate("P-001"),
      );
    });
  });

  it("D-052-C2b restore toggle invalidates the same exact update oracle set", async () => {
    const user = userEvent.setup();
    mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
    mockGetProduct.mockResolvedValue({
      status: "ok",
      data: makeMockProductWithRelations({
        product_code: "P-001",
        name: "復帰対象",
        is_discontinued: true,
      }),
    });
    mockToggleDiscontinue.mockResolvedValue({ status: "ok", data: false });

    const { queryClient } = renderWithClient(
      <ProductFormPage mode="edit" productCode="P-001" onNavigateToList={vi.fn()} />,
    );
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");

    await user.click(await screen.findByRole("button", { name: "表示に戻す" }));

    await waitFor(() => {
      expect(mockToggleDiscontinue).toHaveBeenCalledWith("P-001");
      expectExactInvalidations(
        invalidateSpy.mock.calls,
        d052InvalidationOracle.productUpdate("P-001"),
      );
    });
  });

  // 51 の D-118 の節: recount_required の拒否（mock の message は BIZ の文で、画面の文と違う）
  function mockRecountRequiredRejection() {
    mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
    mockGetProduct.mockResolvedValue({
      status: "ok",
      data: makeMockProductWithRelations({ product_code: "P-005", pos_stock_sync: false }),
    });
    mockUpdateProduct.mockResolvedValue({
      status: "error",
      error: {
        kind: "stocktake_guard",
        message: BIZ_RECOUNT_MESSAGE,
        field: null,
        error_id: null,
        stocktake_recovery: {
          code: "recount_required",
          targets: [
            {
              product_code: "P-005",
              product_name: "連動なしの糸",
              stock_unit: "pcs",
              stock: 7,
              stock_range_low: null,
              stock_range_high: null,
              stocktake_item_id: null,
              stocktake_id: null,
              action: "count_now",
              block_reason: null,
              recount_reasons: [],
            },
          ],
          settlement_pending: null,
        },
      },
    });
  }

  async function saveWithPosSync() {
    const user = userEvent.setup();
    const checkbox = await screen.findByLabelText("POS販売で在庫を減らす");
    expect(checkbox).not.toBeChecked();
    await user.click(checkbox);
    await user.click(screen.getByRole("button", { name: "保存する" }));
    await waitFor(() => {
      expect(mockUpdateProduct).toHaveBeenCalledWith("P-005", { pos_stock_sync: true });
    });
    return user;
  }

  it("SF2 (U12) stock link start rejection names the POS field and offers the recount link (51)", async () => {
    const onNavigateToList = vi.fn();
    const onNavigateToStocktake = vi.fn();
    mockRecountRequiredRejection();
    renderWithClient(
      <ProductFormPage
        mode="edit"
        productCode="P-005"
        onNavigateToList={onNavigateToList}
        onNavigateToStocktake={onNavigateToStocktake}
      />,
    );
    const user = await saveWithPosSync();

    const notice = await screen.findByRole("alert", {
      name: "「POS販売で在庫を減らす」にできません",
    });
    expect(
      within(notice).getByText(
        "「減らさない」の間の売上が在庫の数に入っているか確認できません。「今の数を入れる」で棚の数を入れてから、もう一度「減らす」にして保存してください",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(BIZ_RECOUNT_MESSAGE)).not.toBeInTheDocument();
    expect(within(notice).queryByText(/在庫連動/)).not.toBeInTheDocument();
    expect(screen.getByLabelText("POS販売で在庫を減らす")).toBeChecked();
    expect(mockToastSuccess).not.toHaveBeenCalled();
    expect(onNavigateToList).not.toHaveBeenCalled();

    await user.click(within(notice).getByRole("button", { name: "今の数を入れる" }));
    expect(onNavigateToStocktake).toHaveBeenCalledWith({
      product: "P-005",
      returnTo: "/products/P-005/edit",
    });
  });

  it("SF3 recount notice renders right after the POS field inside the stock section and takes focus (51)", async () => {
    mockRecountRequiredRejection();
    renderWithClient(
      <ProductFormPage
        mode="edit"
        productCode="P-005"
        onNavigateToList={vi.fn()}
        onNavigateToStocktake={vi.fn()}
      />,
    );
    await saveWithPosSync();

    const notices = await screen.findAllByRole("alert", {
      name: "「POS販売で在庫を減らす」にできません",
    });
    expect(notices).toHaveLength(1);
    const notice = notices[0];
    const checkbox = screen.getByLabelText("POS販売で在庫を減らす");
    // 欄の後ろ（DOM で checkbox に続く）で、同じ在庫の節の中
    expect(
      checkbox.compareDocumentPosition(notice) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    const section = checkbox.closest("section");
    expect(section).not.toBeNull();
    expect(section?.contains(notice)).toBe(true);
    // focus は案内の領域で、導線の button ではない
    await waitFor(() => {
      expect(notice).toHaveFocus();
    });
    expect(within(notice).getByRole("button", { name: "今の数を入れる" })).not.toHaveFocus();
  });
});

describe("ProductFormPage の現在庫（D-118 b2、51）", () => {
  it("U4 edit form shows read-only stock range and recheck badge without dirty state", async () => {
    // REQ-102 / REQ-301 / SPEC-STK-CNT-D3（Matrix U4）: 修正の画面の読取り専用の「現在庫」に範囲、label の隣に badge。
    // 何も変えなければ dirty にならない（離脱の確認が出ない）
    mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
    mockGetProduct.mockResolvedValue({
      status: "ok",
      data: makeMockProductWithRelations({
        stock_quantity: 9,
        stock_recheck: true,
        stock_range_low: 7,
        stock_range_high: 12,
      }),
    });
    unsavedDirty.length = 0;
    renderWithClient(
      <ProductFormPage mode="edit" productCode="P-001" onNavigateToList={vi.fn()} />,
    );

    const stock = await screen.findByLabelText("現在庫");
    await waitFor(() => {
      expect(stock).toHaveValue("7〜12 個");
    });
    expect(stock).toHaveAttribute("readonly");
    const label = screen.getByText("現在庫", { selector: "label" });
    const badge = within(label.parentElement ?? label).getByText("要再確認");
    expect(badge).toHaveAttribute("data-tone", "warning");
    expect(unsavedDirty[unsavedDirty.length - 1]).toBe(false);
  });

  it("U4 create form has no recheck badge", async () => {
    // REQ-101（Matrix U4）: 登録の画面は今のまま
    mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
    renderWithClient(<ProductFormPage mode="create" onNavigateToList={vi.fn()} />);
    expect(await screen.findByLabelText("初期在庫（必須）")).toHaveValue("0");
    expect(screen.queryByText("要再確認")).not.toBeInTheDocument();
  });
});

describe("ProductFormPage の同じ元JAN の商品の確認（UI-01b-D26、D-188）", () => {
  // 旧い D-141 の確認（独自コードで登録し、同じ JAN の商品の在庫連動を外す）は D-188 で置き換えた:
  // 候補を品名で示し、同じ商品なら選んで開き、別の商品なら表示した候補を添えて追加する（51 UI-01b-D26、30 §4.2）
  const JAN = "4901234567887";
  const NAME = "青の布 2 色目";
  const MESSAGE = "同じ元JANの商品があります";
  const RED = { product_code: "P-901", name: "赤の布" };
  const WHITE = { product_code: "P-902", name: "白の布" };
  const WARNING = "同じ元JANの商品「赤の布」に店内コード 2401000010019 を付けました";
  const CREATED = {
    product_code: "2401000010026",
    instore_code: "2401000010026",
    reassigned_product_codes: ["P-901"],
    warnings: [WARNING],
  };

  function cmdError(kind: "duplicate" | "validation", message: string, field: string | null) {
    return {
      status: "error" as const,
      error: { kind, message, field, error_id: null, stocktake_recovery: null },
    };
  }

  function candidatesError(candidates: { product_code: string; name: string }[]) {
    const base = cmdError("duplicate", MESSAGE, "jan_code");
    return { ...base, error: { ...base.error, jan_candidates: candidates } };
  }

  function mockOptions() {
    mockListDepartments.mockResolvedValue({
      status: "ok",
      data: [makeMockDepartment({ id: 1, name: "布" })],
    });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
  }

  async function submitWithJan() {
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText(/^商品名/), NAME);
    await user.click(screen.getByLabelText(/^部門/));
    await user.click(await screen.findByRole("option", { name: "布" }));
    await user.type(screen.getByLabelText(/^JANコード/), JAN);
    await user.clear(screen.getByLabelText(/^売価/));
    await user.type(screen.getByLabelText(/^売価/), "500");
    await user.clear(screen.getByLabelText(/^原価/));
    await user.type(screen.getByLabelText(/^原価/), "300");
    await user.click(screen.getByRole("button", { name: "登録する" }));
    return user;
  }

  function renderCreate(onNavigateToList = vi.fn()) {
    mockOptions();
    const onNavigateToProduct = vi.fn();
    const rendered = renderWithClient(
      <ProductFormPage
        mode="create"
        returnTo="/products?q=布"
        onNavigateToList={onNavigateToList}
        onNavigateToProduct={onNavigateToProduct}
      />,
    );
    const invalidateSpy = vi.spyOn(rendered.queryClient, "invalidateQueries");
    return { invalidateSpy, onNavigateToList, onNavigateToProduct };
  }

  it("U2 REQ-101 / UI-01b-D26 shows the candidates by name and key and keeps the input", async () => {
    mockCreateProduct.mockResolvedValueOnce(candidatesError([RED, WHITE]));
    const { onNavigateToList } = renderCreate();
    const user = await submitWithJan();

    const dialog = await screen.findByRole("alertdialog");
    expect(
      within(dialog).getByRole("heading", { name: "同じJANコードの商品が登録されています" }),
    ).toBeInTheDocument();
    const list = within(dialog).getByRole("list", { name: "同じJANコードの商品" });
    const items = within(list).getAllByRole("listitem");
    expect(items.map((item) => item.textContent)).toEqual([
      "赤の布商品コード: P-901この商品を開く",
      "白の布商品コード: P-902この商品を開く",
    ]);
    // 候補の一覧だけが scroll し、題と下の button は scroll の外（高さは viewport の中に収める）
    expect(dialog).toHaveClass("flex", "max-h-[90vh]", "flex-col");
    expect(list).toHaveClass("min-h-0", "overflow-y-auto");
    const back = within(dialog).getByRole("button", { name: "戻る" });
    const confirm = within(dialog).getByRole("button", { name: "別の商品として追加する" });
    for (const button of [back, confirm]) {
      expect(button).toBeEnabled();
      expect(list).not.toContainElement(button);
    }
    // keyboard だけで候補の button と下の button を回れる
    await waitFor(() => {
      expect(back).toHaveFocus();
    });
    await user.tab();
    expect(confirm).toHaveFocus();
    await user.tab();
    expect(
      within(dialog).getByRole("button", { name: "この商品を開く: 赤の布（P-901）" }),
    ).toHaveFocus();
    expect(onNavigateToList).not.toHaveBeenCalled();
    expect(screen.queryByText("保存できませんでした")).not.toBeInTheDocument();
    expect(screen.getByDisplayValue(NAME)).toBeInTheDocument();
  });

  it("U3 REQ-101 / UI-01b-D26 same product: opens the chosen candidate without saving or asking again", async () => {
    // Test Plan replay:「同じ商品」は該当キーへ戻る。入力は登録せず、離脱の確認を重ねない
    mockCreateProduct.mockResolvedValueOnce(candidatesError([RED, WHITE]));
    unsavedDirty.length = 0;
    const { onNavigateToList, onNavigateToProduct } = renderCreate();
    const user = await submitWithJan();
    const dialog = await screen.findByRole("alertdialog");

    await user.click(
      within(dialog).getByRole("button", { name: "この商品を開く: 白の布（P-902）" }),
    );

    expect(onNavigateToProduct).toHaveBeenCalledWith("P-902", "/products?q=%E5%B8%83");
    expect(unsavedDirty[unsavedDirty.length - 1]).toBe(false);
    expect(mockCreateProduct).toHaveBeenCalledTimes(1);
    expect(onNavigateToList).not.toHaveBeenCalled();
  });

  it("U3 REQ-101 / UI-01b-D26 other product: resends the shown keys with the same retry key, toasts warnings, invalidates C23", async () => {
    mockCreateProduct
      .mockResolvedValueOnce(candidatesError([RED, WHITE]))
      .mockResolvedValueOnce({ status: "ok", data: CREATED });
    // UI-USW-D1: 遷移の時点で baseline が同期済み（離脱の確認に渡る dirty が false）
    unsavedDirty.length = 0;
    let dirtyAtNavigate: boolean | undefined;
    const { invalidateSpy, onNavigateToList } = renderCreate(
      vi.fn(() => {
        dirtyAtNavigate = unsavedDirty[unsavedDirty.length - 1];
      }),
    );
    const user = await submitWithJan();
    const dialog = await screen.findByRole("alertdialog");
    // 在庫連動の checkbox は on のまま送る（同じ元JAN の品は各品の連動を保つ）
    expect(screen.getByLabelText("POS販売で在庫を減らす")).toBeChecked();

    await user.click(within(dialog).getByRole("button", { name: "別の商品として追加する" }));

    await waitFor(() => {
      expect(onNavigateToList).toHaveBeenCalled();
    });
    expect(dirtyAtNavigate).toBe(false);
    expect(mockCreateProduct).toHaveBeenCalledTimes(2);
    const first = mockCreateProduct.mock.calls[0][0];
    expect(first).toMatchObject({
      jan_code: JAN,
      pos_stock_sync: true,
      plu_target: true,
      confirmed_candidate_keys: null,
    });
    expect(mockCreateProduct.mock.calls[1][0]).toEqual({
      ...first,
      confirmed_candidate_keys: ["P-901", "P-902"],
    });
    expect(mockToastSuccess).toHaveBeenCalledWith(
      `商品「${NAME}」を登録しました（商品コード: 2401000010026）`,
      expect.objectContaining({ id: "product-save-success" }),
    );
    const options = mockToastSuccess.mock.calls[0][1] as { description?: ReactNode };
    render(<>{options.description}</>);
    expect(screen.getByText(WARNING)).toBeInTheDocument();
    expectExactInvalidations(
      invalidateSpy.mock.calls,
      d052InvalidationOracle.productCreateSharedJan(),
    );
  });

  it("U3 REQ-101 / UI-01b-D26 resends the confirmed keys when the answer to the confirmed request was lost", async () => {
    // Final round 1 の Codex P2-2（51 §7.5 Create 5、30 §4.2 手順 3）: 確認の後の応答を失い、入力を変えずに
    // 「登録する」を押したら、同じ鍵・同じ確認済みのキーで送る（保存済みの結果を受け取れる）
    mockCreateProduct
      .mockResolvedValueOnce(candidatesError([RED]))
      .mockRejectedValueOnce(new Error("synthetic lost response"))
      .mockResolvedValueOnce({ status: "ok", data: { ...CREATED, warnings: [] } });
    const { onNavigateToList } = renderCreate();
    const user = await submitWithJan();
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "別の商品として追加する" }));
    await waitFor(() => {
      expect(mockCreateProduct).toHaveBeenCalledTimes(2);
    });
    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    });

    await user.click(screen.getByRole("button", { name: "登録する" }));

    await waitFor(() => {
      expect(onNavigateToList).toHaveBeenCalled();
    });
    const calls = mockCreateProduct.mock.calls.map(([request]) => request);
    expect(calls[1]).toMatchObject({ confirmed_candidate_keys: ["P-901"] });
    expect(calls[2]).toEqual(calls[1]);
  });

  it("U3 REQ-101 / UI-01b-D26 releases the confirmed request when BIZ refuses with an empty candidate set", async () => {
    // closure round 2 の P2（51 §7.5、30 §4.2 手順 3）: 確認の後、保存の直前に候補が 0 件になった。BIZ は何も書かずに
    // 空の候補の集合で拒む。次の「登録する」は古い確認済みのキーを送り直さず、今の候補（無し）で登録する
    mockCreateProduct
      .mockResolvedValueOnce(candidatesError([RED]))
      .mockResolvedValueOnce(candidatesError([]))
      .mockResolvedValueOnce({ status: "ok", data: { ...CREATED, warnings: [] } });
    const { onNavigateToList } = renderCreate();
    const user = await submitWithJan();
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "別の商品として追加する" }));
    await waitFor(() => {
      expect(mockCreateProduct).toHaveBeenCalledTimes(2);
    });
    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    });

    await user.click(screen.getByRole("button", { name: "登録する" }));

    await waitFor(() => {
      expect(onNavigateToList).toHaveBeenCalled();
    });
    const keys = mockCreateProduct.mock.calls.map(
      ([request]) =>
        (request as { confirmed_candidate_keys: string[] | null }).confirmed_candidate_keys,
    );
    expect(keys).toEqual([null, ["P-901"], null]);
  });

  it("U3 REQ-101 / UI-01b-D26 asks again with the new set when the candidates changed before saving", async () => {
    // Test Plan replay: 保存直前の候補差で書込み 0 件・新集合を再確認
    mockCreateProduct
      .mockResolvedValueOnce(candidatesError([RED]))
      .mockResolvedValueOnce(candidatesError([RED, WHITE]))
      .mockResolvedValueOnce({ status: "ok", data: { ...CREATED, warnings: [] } });
    const { onNavigateToList } = renderCreate();
    const user = await submitWithJan();
    const confirm = () =>
      user.click(
        within(screen.getByRole("alertdialog")).getByRole("button", {
          name: "別の商品として追加する",
        }),
      );
    await screen.findByRole("alertdialog");
    await confirm();

    expect(
      await screen.findByRole("button", { name: "この商品を開く: 白の布（P-902）" }),
    ).toBeInTheDocument();
    expect(onNavigateToList).not.toHaveBeenCalled();
    await confirm();

    await waitFor(() => {
      expect(onNavigateToList).toHaveBeenCalled();
    });
    const keys = mockCreateProduct.mock.calls.map(
      ([request]) =>
        (request as { confirmed_candidate_keys: string[] | null }).confirmed_candidate_keys,
    );
    expect(keys).toEqual([null, ["P-901"], ["P-901", "P-902"]]);
    const options = mockToastSuccess.mock.calls[0][1] as { description?: ReactNode };
    expect(options.description).toBeUndefined();
  });

  it("U4 REQ-101 / UI-01b-D26 back closes the dialog without resending and keeps the dirty input", async () => {
    mockCreateProduct.mockResolvedValueOnce(candidatesError([RED]));
    unsavedDirty.length = 0;
    renderCreate();
    const user = await submitWithJan();
    const dialog = await screen.findByRole("alertdialog");

    await user.click(within(dialog).getByRole("button", { name: "戻る" }));

    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    });
    expect(mockCreateProduct).toHaveBeenCalledTimes(1);
    expect(screen.getByDisplayValue(NAME)).toBeInTheDocument();
    expect(screen.getByDisplayValue(JAN)).toBeInTheDocument();
    expect(unsavedDirty[unsavedDirty.length - 1]).toBe(true);
  });

  it("U6 REQ-101 / UI-01b-D26 keeps the form-level alert for duplicate without candidates", async () => {
    mockCreateProduct.mockResolvedValueOnce(
      cmdError("duplicate", "この商品コードは既に使用されています: X", null),
    );
    renderCreate();
    await submitWithJan();

    expect(await screen.findByText("保存できませんでした")).toBeInTheDocument();
    expect(screen.getByText("この商品コードは既に使用されています: X")).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("U7 REQ-101 / UI-01b-D26 closes the dialog and shows the save error when the resend fails, then retries with the same key", async () => {
    // 51 §7.5 Create 5: 応答を失った再送・失敗の後の再送は同じ鍵で行う
    const WAIT =
      "控えを戻した後、レジの登録との照合がまだ済んでいないため、新しい店内コードを発番できません";
    const wait = cmdError("validation", WAIT, null);
    mockCreateProduct
      .mockResolvedValueOnce(candidatesError([RED]))
      .mockResolvedValueOnce({ ...wait, error: { ...wait.error, kind: "instore_issue_wait" } })
      .mockResolvedValueOnce(candidatesError([RED]));
    const { onNavigateToList } = renderCreate();
    const user = await submitWithJan();
    const dialog = await screen.findByRole("alertdialog");

    await user.click(within(dialog).getByRole("button", { name: "別の商品として追加する" }));

    expect(await screen.findByText(WAIT)).toBeInTheDocument();
    expect(screen.getByText("保存できませんでした")).toBeInTheDocument();
    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    });
    expect(onNavigateToList).not.toHaveBeenCalled();
    expect(mockToastSuccess).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "登録する" }));
    await screen.findByRole("alertdialog");
    const sentKeys = mockCreateProduct.mock.calls.map(
      ([request]) => (request as { idempotency_key: string }).idempotency_key,
    );
    expect(new Set(sentKeys).size).toBe(1);
  });
});

it("REQ-101 / UI-01b-D30: まとめて登録の新規行は番号を自動で複製しない", async () => {
  const user = userEvent.setup();
  mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
  mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
  renderWithClient(<ProductFormPage mode="create" onNavigateToList={vi.fn()} />);
  await user.click(await screen.findByRole("button", { name: "まとめて登録" }));
  await user.type(await screen.findByLabelText("1行目の元JAN"), "01234565");
  await user.click(screen.getByRole("button", { name: "＋ 行を追加" }));
  expect(screen.getByLabelText("2行目の商品名（必須）")).toHaveFocus();
  expect(screen.getByLabelText("2行目の元JAN")).toHaveValue("");
  expect(mockCreateProduct).not.toHaveBeenCalled();
});

it.each(["商品登録", "入庫"])(
  "UI-01b-D30 / UI-02-D21 / TD-1461: %sのゴミ箱は指定行だけを外し、次行・前行・追加へ移る",
  async (mode) => {
    function ReceivingEntries() {
      const [rows, setRows] = useState(() => [newEntry()]);
      return <BatchEntry receiving rows={rows} onChange={setRows} />;
    }
    const user = userEvent.setup();
    mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
    if (mode === "商品登録") {
      renderWithClient(<ProductFormPage mode="create" onNavigateToList={vi.fn()} />);
      await user.click(await screen.findByRole("button", { name: "まとめて登録" }));
    } else {
      renderWithClient(<ReceivingEntries />);
    }
    const add = await screen.findByRole("button", { name: "＋ 行を追加" });
    const names = () => screen.getAllByLabelText(/行目の商品名（必須）$/);
    const values = () =>
      screen.getAllByLabelText(mode === "商品登録" ? /行目の売価（/ : /行目の今回入庫（/);
    const remove = (row: number) =>
      screen.getByRole("button", { name: `${String(row)}行目の削除` });
    for (const [i, name] of ["赤", "青", "緑"].entries()) {
      if (i > 0) await user.click(add);
      await user.type(names()[i], name);
      await user.type(values()[i], String(i + 1));
      expect(remove(i + 1).querySelector("svg.lucide-trash-2")).toHaveAttribute(
        "aria-hidden",
        "true",
      );
    }

    await user.click(remove(2));
    expect(names()).toHaveLength(2);
    expect(names()[0]).toHaveValue("赤");
    expect(values()[0]).toHaveValue("1");
    expect(names()[1]).toHaveValue("緑");
    expect(values()[1]).toHaveValue("3");
    await waitFor(() => {
      expect(names()[1]).toHaveFocus();
    });
    await user.click(remove(2));
    expect(names()).toHaveLength(1);
    expect(names()[0]).toHaveValue("赤");
    expect(values()[0]).toHaveValue("1");
    await waitFor(() => {
      expect(names()[0]).toHaveFocus();
    });
    await user.click(remove(1));
    expect(screen.queryByLabelText(/行目の商品名（必須）$/)).toBeNull();
    await waitFor(() => {
      expect(add).toHaveFocus();
    });
    if (mode === "商品登録")
      expect(screen.getByRole("button", { name: "内容を確認" })).toBeDisabled();
    expect(createBatch).not.toHaveBeenCalled();
  },
);

it("UI-01b-D7・D21・D30: 表で追加した取引先を次の行にも提案し、行ごとに選び直せる", async () => {
  const user = userEvent.setup();
  const added = makeMockSupplier({ id: 8, name: "新しい織物店" });
  mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
  mockListSuppliers
    .mockResolvedValueOnce({ status: "ok", data: [makeMockSupplier()] })
    .mockResolvedValue({ status: "ok", data: [makeMockSupplier(), added] });
  mockCreateSupplier.mockResolvedValue({ status: "ok", data: added });
  renderWithClient(<ProductFormPage mode="create" onNavigateToList={vi.fn()} />);
  await user.click(await screen.findByRole("button", { name: "まとめて登録" }));
  await user.click(await screen.findByText("メーカー品番・取引先"));
  const trigger = screen.getByRole("button", { name: "1行目の取引先 指定なし" });
  await user.click(trigger);
  await user.click(screen.getByRole("button", { name: "新しい取引先を追加" }));
  await user.type(screen.getByLabelText("取引先名"), "  新しい織物店  ");
  await user.click(screen.getByRole("button", { name: "追加する" }));
  expect(mockCreateSupplier).toHaveBeenCalledWith(added.name);
  expect(mockListSuppliers).toHaveBeenCalledTimes(2);
  await waitFor(() => {
    expect(trigger).toHaveTextContent(added.name);
    expect(trigger).toHaveFocus();
  });
  await user.click(screen.getByRole("button", { name: "＋ 行を追加" }));
  await user.click(screen.getByLabelText("2行目のメーカー品番・取引先（新しい織物店）"));
  await user.click(screen.getByRole("button", { name: "2行目の取引先 新しい織物店" }));
  await user.click(screen.getByRole("button", { name: "テスト取引先" }));
  expect(screen.getByRole("button", { name: "2行目の取引先 テスト取引先" })).toBeVisible();
  expect(trigger).toHaveTextContent(added.name);
});

it("UI-01b-D12・D22・D30: 行ごとの必須欄と選択を識別し、長さの価格に単価の基準を示す", async () => {
  const user = userEvent.setup();
  mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
  mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
  renderWithClient(<ProductFormPage mode="create" onNavigateToList={vi.fn()} />);
  await user.click(await screen.findByRole("button", { name: "まとめて登録" }));
  await user.click(await screen.findByRole("button", { name: "＋ 行を追加" }));
  for (const title of ["番号なし", "棚にある分を入力", "レジ登録対象", "POS販売で在庫を減らす"]) {
    expect(screen.getByRole("checkbox", { name: "1行目の" + title })).toBeVisible();
    expect(screen.getByRole("checkbox", { name: "2行目の" + title })).toBeVisible();
  }
  await user.click(screen.getByRole("combobox", { name: "2行目の単位" }));
  await user.click(screen.getByRole("option", { name: "m" }));
  expect(screen.getByLabelText("2行目のPOS販売で在庫を減らす")).not.toBeChecked();
  expect(screen.getByLabelText("1行目のPOS販売で在庫を減らす")).toBeChecked();
  expect(screen.getByText("売価（税込、必須、1 m あたり）")).toBeVisible();
  expect(screen.getByText("原価（税抜、必須、1 m あたり）")).toBeVisible();
  expect(screen.getByText("売価（税込、必須）")).toBeVisible();
  expect(screen.getByText("原価（税抜、必須）")).toBeVisible();
  await user.click(screen.getByRole("combobox", { name: "2行目の税率" }));
  await user.click(screen.getByRole("option", { name: "8%" }));
  expect(screen.getByLabelText("2行目の税率")).toHaveTextContent("8%");
  expect(screen.getByLabelText("1行目の税率")).toHaveTextContent("10%");
});

it("REQ-101 / UI-01b-D30: 未確認のJANでは送信せず、棚の数量は明示した行だけ", async () => {
  const user = userEvent.setup();
  mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
  mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
  createBatch.mockResolvedValue({
    status: "ok",
    data: {
      rows: [
        { row_id: "1", product_name: "見本1", product_code: "P1", instore_code: "2401000010019" },
        { row_id: "2", product_name: "見本2", product_code: "P2", instore_code: "2401000010026" },
      ],
      warnings: [],
      reassigned: [],
    },
  });
  renderWithClient(<ProductFormPage mode="create" onNavigateToList={vi.fn()} />);
  await user.click(await screen.findByRole("button", { name: "まとめて登録" }));
  await user.click(await screen.findByRole("combobox", { name: "1行目の部門（必須）" }));
  await user.click(await screen.findByRole("option", { name: "毛糸" }));
  await user.click(screen.getByRole("button", { name: "内容を確認" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("番号なし");
  expect(commands.createProductBatch).not.toHaveBeenCalled();
  for (const i of [1, 2]) {
    if (i === 2) await user.click(screen.getByRole("button", { name: "＋ 行を追加" }));
    await user.type(screen.getByLabelText(`${String(i)}行目の商品名（必須）`), "見本" + String(i));
    await user.type(screen.getByLabelText(`${String(i)}行目の売価（税込、必須）`), "150");
    await user.type(screen.getByLabelText(`${String(i)}行目の原価（税抜、必須）`), "83.33");
    await user.click(screen.getByLabelText(`${String(i)}行目の番号なし`));
  }
  await user.click(screen.getByLabelText("1行目の棚にある分を入力"));
  await user.click(screen.getByRole("button", { name: "内容を確認" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(/1行目.*初期在庫/);
  expect(createBatch).not.toHaveBeenCalled();
  await user.type(screen.getByLabelText("1行目の初期在庫（必須）"), "4");
  await user.click(screen.getByRole("button", { name: "内容を確認" }));
  await user.click(await screen.findByRole("button", { name: "まとめて登録" }));
  expect(await screen.findByText("2件を登録しました")).toBeInTheDocument();
  const request = createBatch.mock.calls[0][0];
  expect(request.rows).toMatchObject([
    { initial_stock: 4, cost_price_centi: 8333, no_jan: true },
    { initial_stock: null, cost_price_centi: 8333, no_jan: true },
  ]);
  expect(screen.getByText(/見本1.*販売番号 2401000010019/)).toBeInTheDocument();
  expect(screen.getByText(/見本2.*販売番号 2401000010026/)).toBeInTheDocument();
  expect(unsavedDirty[unsavedDirty.length - 1]).toBe(false);
  expect(acknowledgeBatch).not.toHaveBeenCalled();
  expect(screen.queryByRole("button", { name: "単品登録へ戻る" })).not.toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "結果を確認して続ける" }));
  expect(acknowledgeBatch).toHaveBeenCalledWith(request.idempotency_key);
  expect(await screen.findByLabelText("1行目の商品名（必須）")).toHaveValue("");
  expect(screen.queryByLabelText("2行目の商品名（必須）")).not.toBeInTheDocument();
  expect(screen.getByLabelText("1行目の番号なし")).not.toBeChecked();
});

describe("REQ-101・903 / UI-01b-D30 / TD-1453: 単独表の再起動", () => {
  const result = {
    rows: [
      { row_id: "1", product_name: "青の布", product_code: "P1", instore_code: "2401000010019" },
    ],
    reassigned: [
      { row_id: "", product_name: "赤の布", product_code: "P2", instore_code: "2401000010026" },
    ],
    warnings: ["赤の布の値札を貼り替えてください"],
  };
  const returnTo = "/products?q=01234565&dept=1&sort=name&dir=desc&page=3";

  beforeEach(() => {
    mockListDepartments.mockResolvedValue({ status: "ok", data: [makeMockDepartment()] });
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [] });
  });

  async function fillBatch(user: ReturnType<typeof userEvent.setup>) {
    await user.click(await screen.findByRole("button", { name: "まとめて登録" }));
    await user.type(await screen.findByLabelText("1行目の商品名（必須）"), "青の布");
    await user.click(screen.getByRole("combobox", { name: "1行目の部門（必須）" }));
    await user.click(await screen.findByRole("option", { name: "毛糸" }));
    await user.type(screen.getByLabelText("1行目の売価（税込、必須）"), "150");
    await user.type(screen.getByLabelText("1行目の原価（税抜、必須）"), "80");
    await user.click(screen.getByLabelText("1行目の番号なし"));
  }

  async function submit(user: ReturnType<typeof userEvent.setup>) {
    await fillBatch(user);
    await user.click(screen.getByRole("button", { name: "内容を確認" }));
    await user.click(await screen.findByRole("button", { name: "まとめて登録" }));
    return createBatch.mock.calls[0][0];
  }

  it("UI-01b-D30: 確定時に候補が変わると現在の商品を示して編集に戻す", async () => {
    const user = userEvent.setup();
    renderWithClient(<ProductFormPage mode="create" onNavigateToList={vi.fn()} />);
    createBatch.mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "duplicate",
        message: "元JAN 01234565（青の布）の商品をもう一度確認してください",
        field: "jan_code",
        error_id: null,
        stocktake_recovery: null,
        jan_candidates: [{ product_code: "P-901", name: "赤の布" }],
      },
    });
    await submit(user);
    expect(await screen.findByRole("alert")).toHaveTextContent(/01234565.*青の布.*赤の布.*P-901/);
    expect(screen.getByLabelText("1行目の商品名（必須）")).toBeEnabled();
  });

  it("UI-01b-D8: 確認中に一覧から消えた取引先のまま登録せず、指定なしを選び直せる", async () => {
    const user = userEvent.setup();
    mockListSuppliers.mockResolvedValue({ status: "ok", data: [makeMockSupplier()] });
    const { queryClient } = renderWithClient(
      <ProductFormPage mode="create" onNavigateToList={vi.fn()} />,
    );
    await fillBatch(user);
    await user.click(screen.getByLabelText("1行目のメーカー品番・取引先"));
    await user.click(screen.getByRole("button", { name: "1行目の取引先 指定なし" }));
    await user.click(screen.getByRole("button", { name: "テスト取引先" }));
    await user.click(screen.getByRole("button", { name: "内容を確認" }));
    queryClient.setQueryData(queryKeys.productForm.suppliers(), []);
    const trigger = await screen.findByRole("button", {
      name: "1行目の取引先 取引先を確認できません",
    });
    expect(trigger).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "まとめて登録" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/1行目.*取引先.*選び直し/);
    expect(createBatch).not.toHaveBeenCalled();
    await user.click(trigger);
    await user.click(screen.getByRole("button", { name: "指定なし" }));
    createBatch.mockResolvedValue({ status: "ok", data: result });
    await user.click(screen.getByRole("button", { name: "内容を確認" }));
    await user.click(screen.getByRole("button", { name: "まとめて登録" }));
    expect(createBatch.mock.calls[0][0].rows[0].supplier_id).toBeNull();
  });

  it("UI-01b-D30: 一覧の再取得に失敗しても登録結果を保ち、再登録させない", async ({
    onTestFinished,
  }) => {
    const user = userEvent.setup();
    createBatch.mockResolvedValueOnce({ status: "ok", data: result });
    const { queryClient } = renderWithClient(
      <ProductFormPage mode="create" onNavigateToList={vi.fn()} />,
    );
    const refetch = vi.fn().mockRejectedValue(new Error("一覧取得失敗"));
    const observer = new QueryObserver(queryClient, {
      queryKey: queryKeys.productList.search({}),
      initialData: [],
      staleTime: Infinity,
      queryFn: refetch,
    });
    onTestFinished(observer.subscribe(vi.fn()));

    const request = await submit(user);
    expect(refetch).toHaveBeenCalledTimes(1);
    expect(await screen.findByText("登録済みです。一覧を開き直してください。")).toBeVisible();
    expect(screen.getByText(/青の布.*販売番号 2401000010019/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "まとめて登録" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "結果を確認して続ける" }));
    expect(acknowledgeBatch).toHaveBeenCalledWith(request.idempotency_key);
    expect(createBatch).toHaveBeenCalledTimes(1);
  });

  it.each(["通常成功", "登録応答を失って再開"])(
    "%s後に元の一覧へ戻る。確認の応答を失ったら同じキーで再試行する",
    async (scenario) => {
      const user = userEvent.setup();
      const navigate = vi.fn();
      const page = (
        <ProductFormPage mode="create" returnTo={returnTo} onNavigateToList={navigate} />
      );
      const first = renderWithClient(page);
      const invalidate = vi.spyOn(first.queryClient, "invalidateQueries");
      if (scenario === "通常成功")
        createBatch.mockResolvedValueOnce({ status: "ok", data: result });
      else createBatch.mockRejectedValueOnce(new Error("登録応答なし"));
      const request = await submit(user);
      if (scenario === "通常成功") {
        expectExactInvalidations(
          invalidate.mock.calls,
          d052InvalidationOracle.productCreateSharedJan(),
        );
      } else {
        expect(await screen.findByRole("button", { name: "同じ登録の結果を確認" })).toBeEnabled();
        expect(screen.getByLabelText("1行目の商品名（必須）")).toBeDisabled();
        first.unmount();
        readBatch.mockResolvedValueOnce({
          status: "ok",
          data: {
            idempotency_key: request.idempotency_key,
            created_at: "2026-12-15T10:20:30",
            result,
          },
        });
        renderWithClient(page);
        await user.click(await screen.findByRole("button", { name: "まとめて登録" }));
        expect(await screen.findByText(/2026-12-15 10:20:30/)).toBeInTheDocument();
      }
      expect(await screen.findByText(/青の布.*販売番号 2401000010019/)).toBeInTheDocument();
      expect(screen.getByText(/登録済みの.*赤の布.*2401000010026/)).toBeInTheDocument();
      expect(screen.getByText(result.warnings[0])).toBeInTheDocument();
      expect(screen.queryByLabelText("1行目の商品名（必須）")).not.toBeInTheDocument();
      expect(acknowledgeBatch).not.toHaveBeenCalled();
      acknowledgeBatch.mockRejectedValueOnce(new Error("確認応答なし"));
      const back = screen.getByRole("button", { name: "結果を確認して一覧へ戻る" });
      await user.click(back);
      expect(await screen.findByRole("alert")).toHaveTextContent("確認応答なし");
      expect(navigate).not.toHaveBeenCalled();
      expect(screen.getByText(/青の布.*販売番号 2401000010019/)).toBeInTheDocument();
      await user.click(back);
      await waitFor(() => {
        expect(navigate).toHaveBeenCalledWith(returnTo);
      });
      expect(acknowledgeBatch.mock.calls).toEqual([
        [request.idempotency_key],
        [request.idempotency_key],
      ]);
      expect(createBatch).toHaveBeenCalledTimes(1);
    },
  );

  it("登録応答がない間は同じ要求で照合し、一覧以外の戻り先は使わない", async () => {
    const user = userEvent.setup();
    const navigate = vi.fn();
    renderWithClient(
      <ProductFormPage mode="create" returnTo="/products/new" onNavigateToList={navigate} />,
    );
    createBatch
      .mockRejectedValueOnce(new Error("登録応答なし"))
      .mockResolvedValueOnce({ status: "ok", data: result });
    const request = await submit(user);
    expect(screen.getByRole("button", { name: "入力に戻る" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "同じ登録の結果を確認" }));
    expect(createBatch.mock.calls).toEqual([[request], [request]]);
    await user.click(await screen.findByRole("button", { name: "結果を確認して一覧へ戻る" }));
    await waitFor(() => {
      expect(navigate).toHaveBeenCalledWith("/products");
    });
    expect(acknowledgeBatch.mock.calls).toEqual([[request.idempotency_key]]);
  });

  it("照合失敗を空にせず、表示だけで閉じた結果を再開して確認後に空の表へ進む", async () => {
    const user = userEvent.setup();
    readBatch.mockRejectedValueOnce(new Error("読取り失敗")).mockResolvedValue({
      status: "ok",
      data: { idempotency_key: "batch-old", created_at: "2026-12-15T10:20:30", result },
    });
    const page = <ProductFormPage mode="create" onNavigateToList={vi.fn()} />;
    const first = renderWithClient(page);
    await user.click(await screen.findByRole("button", { name: "まとめて登録" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("読取り失敗");
    expect(screen.queryByLabelText("1行目の商品名（必須）")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "再試行" }));
    expect(await screen.findByText(/青の布.*販売番号 2401000010019/)).toBeInTheDocument();
    first.unmount();
    expect(acknowledgeBatch).not.toHaveBeenCalled();
    renderWithClient(page);
    await user.click(await screen.findByRole("button", { name: "まとめて登録" }));
    const next = await screen.findByRole("button", { name: "結果を確認して続ける" });
    let finish!: () => void;
    acknowledgeBatch.mockReturnValueOnce(
      new Promise((resolve) => {
        finish = () => {
          resolve({ status: "ok", data: null });
        };
      }),
    );
    await user.click(next);
    expect(next).toBeDisabled();
    expect(screen.getByRole("button", { name: "結果を確認して一覧へ戻る" })).toBeDisabled();
    expect(screen.queryByLabelText("1行目の商品名（必須）")).not.toBeInTheDocument();
    finish();
    expect(await screen.findByLabelText("1行目の商品名（必須）")).toHaveValue("");
    expect(acknowledgeBatch.mock.calls).toEqual([["batch-old"]]);
    expect(createBatch).not.toHaveBeenCalled();
  });
});
