---
name: varlock
description: Secure environment variable management with Varlock. Use when handling secrets, API keys, credentials, or any sensitive configuration. Ensures secrets are never exposed in terminals, logs, traces, or Claude's context. Trigger phrases include "environment variables", "secrets", ".env", "API key", "credentials", "sensitive", "Varlock".
version: 1.0.0
---

# 環境設定を扱うとき

[Safety](../../../AGENTS.md#safety) を適用する。スキーマや見本を含む `.env*`、認証情報、鍵・証明書を開かず、出力・変更・コミットしない。値の表示、設定を読み込むツールの実行、外部スクリプトによる導入も行わない。

必要な設定名や型は公開済みの宣言と利用箇所で調べる。挙動を確かめる場合は合成値で再現し、実際の秘密や接続情報を報告に含めない。

[出典](https://github.com/dmno-dev/varlock)
