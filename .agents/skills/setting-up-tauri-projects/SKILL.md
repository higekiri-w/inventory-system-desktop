---
name: setting-up-tauri-projects
description: Helps users create and initialize new Tauri v2 projects for building cross-platform desktop and mobile applications. Covers system prerequisites and setup requirements for macOS, Windows, and Linux. Guides through project creation using create-tauri-app or manual Tauri CLI initialization. Explains project directory structure and configuration files. Supports vanilla JavaScript, TypeScript, React, Vue, Svelte, Angular, SolidJS, and Rust-based frontends.
---

# このアプリの開発環境

既存の Tauri プロジェクトを使う。初期設定は [環境構築](../../../docs/DEV_SETUP_CHECKLIST.md)、依存の変更は [npm 供給網ガード](../../../AGENTS.md#npm-供給網ガードd-030) に従う。新規プロジェクトの生成や設定の再初期化は行わない。

ルートでの依存の再構築は `npm ci --ignore-scripts`。再構築直後は `npm run generate:routes` でルートを生成する。既存の依存を使い、画面だけなら `npm run dev`、デスクトップ版なら `npm run tauri dev` で起動する。

起動先とビルド時の設定は `src-tauri/tauri.conf.json`、実行できるコマンドは `package.json` の scripts、権限は `src-tauri/capabilities/` を確認する。実機試験は [Windows の準備](../../../docs/templates/windows-l3.md) に沿ってデータを分離する。
