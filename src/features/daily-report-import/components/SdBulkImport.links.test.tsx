// UI-07-D17 の (A-2) の分（Test Plan L1・L2）: 一括の結果から控えの画面へ。実の Router と控えの画面の search の schema で、
// link を押した先が受ける値を見る（href の完全一致は見ない。PR #305 の closure P3）
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  Link,
  Outlet,
  RouterProvider,
} from "@tanstack/react-router";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { z } from "zod";
import type { EjImportResult, RegisterSdBulkResponse } from "@/lib/bindings";
import { csvImportSearchSchema } from "@/features/csv-import/types";
import { ejReceiptsSearchSchema } from "@/features/ej-receipts/types";
import { returnToLinkProps } from "@/lib/return-to";
import { SdBulkImport } from "./SdBulkImport";

function ejResult(overrides: Partial<EjImportResult> = {}): EjImportResult {
  return {
    inserted_count: 3,
    already_count: 0,
    conflict_count: 0,
    conflicts: [],
    held_count: 0,
    unreadable_files: [],
    gaps: [],
    ...overrides,
  };
}

function renderInRouter(
  result: EjImportResult,
  items: RegisterSdBulkResponse["items"] = [
    { source: { type: "Ej" }, outcome: { type: "ImportedEj", ...result } },
  ],
) {
  const response: RegisterSdBulkResponse = {
    z004_new_count: 0,
    retry: null,
    committed_z004_hashes: [],
    items,
  };
  const rootRoute = createRootRoute({ component: () => <Outlet /> });
  const indexRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: "/",
    component: () => (
      <SdBulkImport
        scan={{
          volume_label: "E:",
          scanned_from: "2026-11-01",
          candidates: [],
          skipped_unknown_count: 0,
          z004_new_count: 0,
          z004_unreadable_count: 0,
          z004_unresolved: [],
          tidy_failure: null,
          ej: null,
        }}
        answers={{}}
        onAnswer={() => undefined}
        busy={false}
        importing={false}
        response={response}
        retry={response.retry}
        ejManual={{ result: null, error: null, pending: false }}
        onBulkImport={() => undefined}
        onChooseEjFiles={() => undefined}
        onConfirmCandidate={() => undefined}
      />
    ),
  });
  const receiptsRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: "/reports/receipts",
    validateSearch: ejReceiptsSearchSchema,
    component: function Receipts() {
      return <output>{JSON.stringify(receiptsRoute.useSearch())}</output>;
    },
  });
  // 詳細画面の「前の画面へ戻る」と同じ組み方（CsvImportRecordDetailPage の backLinkProps）
  const csvRecordRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: "/csv-import/records/$importId",
    validateSearch: z.object({ returnTo: z.string().optional() }),
    component: function CsvRecord() {
      const { returnTo } = csvRecordRoute.useSearch();
      const back = returnToLinkProps(returnTo) ?? { to: "/inventory/records", search: {} };
      return (
        <>
          <output>{JSON.stringify(csvRecordRoute.useParams())}</output>
          <Link to={back.to} search={back.search}>
            前の画面へ戻る
          </Link>
        </>
      );
    },
  });
  const csvImportRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: "/csv-import",
    validateSearch: csvImportSearchSchema,
    component: function CsvImport() {
      return <p>{JSON.stringify(csvImportRoute.useSearch())}</p>;
    },
  });
  const router = createRouter({
    routeTree: rootRoute.addChildren([indexRoute, receiptsRoute, csvRecordRoute, csvImportRoute]),
    history: createMemoryHistory({ initialEntries: ["/"] }),
  });
  render(<RouterProvider router={router} />);
  return router;
}

describe("SdBulkImport links to UI-09c REQ-908", () => {
  it("L1: 結果の下の「レシートの控えを見る」で控えの画面が開く", async () => {
    const user = userEvent.setup();
    const router = renderInRouter(ejResult());
    await user.click(await screen.findByRole("link", { name: "レシートの控えを見る" }));
    expect(await screen.findByRole("status")).toHaveTextContent("{}");
    expect(router.state.location.pathname).toBe("/reports/receipts");
  });

  it("L2: saved が true の食い違いの番号だけに link を出し、押すと控えの画面が文字列の番号を受ける", async () => {
    const user = userEvent.setup();
    renderInRouter(
      ejResult({
        conflict_count: 2,
        conflicts: [
          { machine_prefix: "0001", record_no: "100000", saved: true },
          { machine_prefix: "0001", record_no: "000200", saved: false },
        ],
      }),
    );
    expect(await screen.findByText(/前の控えは「レシートの控え」で見られます/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "000200" })).not.toBeInTheDocument();
    expect(screen.getByText(/記録 000200: 同じ番号の控えが食い違っていたため/)).toBeInTheDocument();
    await user.click(screen.getByRole("link", { name: "100000" }));
    expect(await screen.findByRole("status")).toHaveTextContent('{"no":"100000"}');
  });

  it("L2: saved が true の食い違いが無ければ控えの画面への番号の文を出さない", async () => {
    renderInRouter(
      ejResult({
        conflict_count: 1,
        conflicts: [{ machine_prefix: "0001", record_no: "000200", saved: false }],
      }),
    );
    expect(await screen.findByText(/記録 000200/)).toBeInTheDocument();
    expect(screen.queryByText(/前の控えは「レシートの控え」で見られます/)).not.toBeInTheDocument();
  });

  it("U2 REQ-401（(B)）・DSR-18: 一部を取り込んだ Z004 の「取り込まなかった行を見る」でその取込みの詳細が開き、「前の画面へ戻る」で日報取込みのタブに戻る", async () => {
    const user = userEvent.setup();
    const router = renderInRouter(ejResult(), [
      {
        source: {
          type: "Z004",
          sd_relative_path: "XZ\\2026\\03\\Z004_21 .CSV",
          settlement_date: "2026-03-21",
        },
        outcome: {
          type: "ImportedZ004",
          csv_import_id: 42,
          status: "completed_partial",
          total_items: 1,
          total_amount: 1000,
          skipped_count: 1,
          settlement_gaps: [],
          settlement_date_after_today: false,
          recheck_targets: [],
        },
      },
    ]);
    await user.click(await screen.findByRole("link", { name: "取り込まなかった行を見る" }));
    expect(await screen.findByRole("status")).toHaveTextContent('{"importId":"42"}');
    expect(router.state.location.pathname).toBe("/csv-import/records/42");
    await user.click(screen.getByRole("link", { name: "前の画面へ戻る" }));
    expect(await screen.findByText('{"tab":"daily-report"}')).toBeInTheDocument();
    expect(router.state.location.pathname).toBe("/csv-import");
  });
});
