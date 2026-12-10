// src/features/products/ProductFormPage.test.tsx

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { commands } from "@/lib/bindings";
import { d052InvalidationOracle, expectExactInvalidations } from "@/test/invalidation-oracle";
import { toast } from "sonner";
import {
  makeMockDepartment,
  makeMockProductWithRelations,
  makeMockSupplier,
} from "./lib/test-fixtures";
import { ProductFormPage } from "./ProductFormPage";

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
    getProduct: vi.fn(),
    createProduct: vi.fn(),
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
const mockCreateProduct = vi.mocked(commands.createProduct);
const mockUpdateProduct = vi.mocked(commands.updateProduct);
const mockToggleDiscontinue = vi.mocked(commands.toggleDiscontinue);

function renderWithClient(ui: ReactNode) {
  const qc = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: Number.POSITIVE_INFINITY } },
  });
  return {
    queryClient: qc,
    ...render(<QueryClientProvider client={qc}>{ui}</QueryClientProvider>),
  };
}

beforeEach(() => {
  mockListDepartments.mockReset();
  mockListSuppliers.mockReset();
  mockGetProduct.mockReset();
  mockCreateProduct.mockReset();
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

  it("REQ-101 / 51 §7.5 手順 2・4b（restore_missing）: 再登録は番号を読取専用で示し、二択を選ぶまで保存せず、選んだとおりに再登録の要求を送って復元の後に直す品の一覧へ戻る", async () => {
    const user = userEvent.setup();
    const onNavigateToList = vi.fn();
    const onNavigateToMissingList = vi.fn();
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

    renderWithClient(
      <ProductFormPage
        mode="create"
        reregister={{
          productCode: "2402000010016",
          instoreCode: "2402000010016",
          janCode: "01234565",
        }}
        onNavigateToList={onNavigateToList}
        onNavigateToMissingList={onNavigateToMissingList}
      />,
    );

    // 復元の前の元JAN は先頭の 0 を保って入る。二択は未選択で開く
    expect(await screen.findByDisplayValue("01234565")).toBeInTheDocument();
    expect(screen.getByText("前と同じ番号で登録し直します")).toBeInTheDocument();
    expect(screen.getAllByText("2402000010016")).toHaveLength(2);
    const toRegister = screen.getByRole("radio", {
      name: /^レジにも登録する（前の登録があれば今の品名・売価に更新する）/,
    });
    const appOnly = screen.getByRole("radio", {
      name: /^アプリにだけ登録し直す（レジは変えない）/,
    });
    expect(toRegister).not.toBeChecked();
    expect(appOnly).not.toBeChecked();

    await user.type(screen.getByLabelText(/^商品名/), "毛糸 赤");
    await user.click(screen.getByLabelText(/^部門/));
    await user.click(await screen.findByRole("option", { name: "通常部門" }));
    await user.clear(screen.getByLabelText(/^売価/));
    await user.type(screen.getByLabelText(/^売価/), "500");
    await user.clear(screen.getByLabelText(/^原価/));
    await user.type(screen.getByLabelText(/^原価/), "300");
    await user.click(screen.getByRole("button", { name: "登録する" }));

    expect(
      await screen.findByText(
        "レジにも登録するか、アプリにだけ登録し直すかを選んでから保存してください",
      ),
    ).toBeInTheDocument();
    expect(mockCreateProduct).not.toHaveBeenCalled();

    await user.click(appOnly);
    expect(appOnly).toBeChecked();
    await user.click(screen.getByRole("button", { name: "登録する" }));

    await waitFor(() => {
      expect(mockCreateProduct).toHaveBeenCalledTimes(1);
    });
    expect(mockCreateProduct.mock.calls[0][0]).toMatchObject({
      jan_code: "01234565",
      plu_target: false,
      reregister: { product_code: "2402000010016", instore_code: "2402000010016" },
    });
    await waitFor(() => {
      expect(onNavigateToMissingList).toHaveBeenCalledTimes(1);
    });
    expect(onNavigateToList).not.toHaveBeenCalled();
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
