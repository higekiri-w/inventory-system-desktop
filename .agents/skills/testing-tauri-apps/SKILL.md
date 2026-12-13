---
name: testing-tauri-apps
description: Guides developers through testing Tauri applications including unit testing with mock runtime, mocking Tauri APIs, WebDriver end-to-end testing with Selenium and WebdriverIO, and CI integration with GitHub Actions.
---

# Tauri のテスト

導入済みの Vitest と `@tauri-apps/api/mocks` を使う。実際の設定は `vitest.config.ts` と `src/test/setup.ts` を参照する。対象を絞るときは `npm test -- <テストファイル>` を使う。

## テストで代替する範囲

画面では呼び出すコマンドと引数、返す値と失敗時の表示を確かめる。IPC のモックを使った場合はテストごとに `clearMocks()` で解除する。モックで確認できるのは代替した境界までで、Rust の実処理や実際のウィンドウの挙動は別に確認する。

窓を閉じる処理は [リスナーのテスト](../../../src/lib/window-close-listener.test.ts) で登録と失敗時の扱いを、[ダイアログのテスト](../../../src/components/layout/WindowCloseDialog.test.tsx) で画面側の操作を確認できる。

## Windows の起動確認

[CI の L3 Smoke](../../../docs/ci.md#l3-smoke) はドライバーの版と起動確認の対象を定める。[実機で人が判断する項目](../../../docs/DEV_WORKFLOW.md#l3) は別に確認する。汎用の CI 例やドライバー導入手順をこのプロジェクトに追加しない。

## References

- [Tauri Testing Documentation](https://v2.tauri.app/develop/tests/)
