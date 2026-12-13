---
name: varlock
description: Secure environment variable management with Varlock. Use when handling secrets, API keys, credentials, or any sensitive configuration. Ensures secrets are never exposed in terminals, logs, traces, or Claude's context. Trigger phrases include "environment variables", "secrets", ".env", "API key", "credentials", "sensitive", "Varlock".
version: 1.0.0
---

# 環境設定を扱うとき

[Safety](../../../AGENTS.md#safety) を適用する。スキーマや見本を含む `.env*`、認証情報、鍵・証明書を開かず、出力・変更・コミットしない。ツールを介して環境ファイルの値を取得・表示・注入したり、外部スクリプトで導入したりしない。

必要な設定名や型は公開済みの宣言と利用箇所で調べる。挙動を確かめる場合は合成値で再現し、実際の秘密や接続情報を報告に含めない。

[Varlock 本体](https://github.com/dmno-dev/varlock)
