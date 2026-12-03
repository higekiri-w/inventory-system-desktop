//! 右クリックのメニュー（UI_TECH_STACK §6.13 UI-CTX-D1〜D4、D-184）。
//!
//! Windows では WebView2 の `ContextMenuRequested` で元のメニューを絞る。文字の欄（`IsEditable`）では
//! 切り取り・コピー・貼り付け・すべて選択の 4 項目だけを残し、欄の外では何も出さない。項目の押せる・
//! 押せないと操作は WebView2 の元のまま。Windows 以外は元のメニューのまま（D-184）。

/// 元のメニューの項目を残すか。区切り線は残さず、Name が 4 項目のどれかと一致するものだけを残す。
/// 綴りは実機の WebView2 の Name の実測（PR #309 の試し `e6716330`、2026-12-03）のとおり。
#[cfg(any(windows, test))]
fn keeps_item(is_separator: bool, name: &str) -> bool {
    !is_separator && matches!(name, "cut" | "copy" | "paste" | "selectAll")
}

#[cfg(windows)]
fn trim(
    args: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2ContextMenuRequestedEventArgs,
) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
    };

    // SAFETY: args は WebView2 が handler を呼ぶ間だけ渡す生きた COM の object で、out の引数は
    // どれもこの関数の stack にある初期化済みの値を指す。Name の PWSTR は take_pwstr が解放する。
    unsafe {
        let mut editable = windows_core::BOOL::default();
        args.ContextMenuTarget()?.IsEditable(&mut editable)?;
        if !editable.as_bool() {
            return args.SetHandled(true);
        }
        let items = args.MenuItems()?;
        let mut count = 0;
        items.Count(&mut count)?;
        for index in (0..count).rev() {
            let item = items.GetValueAtIndex(index)?;
            let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND::default();
            item.Kind(&mut kind)?;
            let mut name = windows_core::PWSTR::null();
            item.Name(&mut name)?;
            let name = webview2_com::take_pwstr(name);
            if !keeps_item(kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR, &name) {
                items.RemoveValueAtIndex(index)?;
            }
        }
    }
    Ok(())
}

/// `main` の webview に `ContextMenuRequested` の handler を登録する。失敗は診断ログに `warn` を残し、
/// その起動の間は元のメニューが全部出る（D-184、TD-1037）。
#[cfg(windows)]
pub(crate) fn restrict(app: &tauri::App) {
    use tauri::Manager;
    use webview2_com::{
        ContextMenuRequestedEventHandler, Microsoft::Web::WebView2::Win32::ICoreWebView2_11,
    };
    use windows_core::Interface;

    let Some(window) = app.get_webview_window("main") else {
        tracing::warn!("右クリックのメニューの handler を登録できない: main の window が無い");
        return;
    };
    let dispatched = window.with_webview(|webview| {
        let handler = ContextMenuRequestedEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                if let Err(error) = trim(&args) {
                    tracing::warn!(%error, "右クリックのメニューを絞れなかった");
                }
            }
            Ok(())
        }));
        let mut token = 0;
        // SAFETY: with_webview はこの closure を WebView2 の UI thread（main thread）で呼び、
        // controller は生きている webview のもの。handler は WebView2 が参照を持ち続ける。
        let registered = unsafe {
            webview
                .controller()
                .CoreWebView2()
                .and_then(|core| core.cast::<ICoreWebView2_11>())
                .and_then(|core| core.add_ContextMenuRequested(&handler, &mut token))
        };
        if let Err(error) = registered {
            tracing::warn!(%error, "右クリックのメニューの handler を登録できない");
        }
    });
    if let Err(error) = dispatched {
        tracing::warn!(%error, "右クリックのメニューの handler を登録できない: with_webview の失敗");
    }
}

#[cfg(test)]
mod tests {
    use super::keeps_item;

    // UI-CTX-D1
    #[test]
    fn keeps_item_keeps_only_cut_copy_paste_select_all() {
        for name in ["cut", "copy", "paste", "selectAll"] {
            assert!(keeps_item(false, name), "{name} を残す");
        }
        // 実機の WebView2 の Name の実測（2026-12-03）のうち 4 項目の外と、綴りの違い
        for name in [
            "inspectElement",
            "moreTools",
            "print",
            "pasteAndMatchStyle",
            "redo",
            "undo",
            "emoji",
            "other",
            "selectall",
            "Cut",
            "",
        ] {
            assert!(!keeps_item(false, name), "{name} を消す");
        }
    }

    // UI-CTX-D1
    #[test]
    fn keeps_item_drops_separators_even_with_a_kept_name() {
        for name in ["other", "cut", "copy", "paste", "selectAll"] {
            assert!(!keeps_item(true, name), "区切り線（{name}）を消す");
        }
    }

    // UI-CTX-D1 / D-184（登録）
    #[test]
    fn setup_registers_context_menu_restriction_on_windows() {
        let source = include_str!("lib.rs");
        let setup_start = source
            .rfind(".setup(|app|")
            .expect("run() の .setup がある");
        let setup_end = source[setup_start..]
            .find(".invoke_handler(")
            .expect(".setup の後に .invoke_handler がある")
            + setup_start;
        let setup = &source[setup_start..setup_end];
        assert!(setup.contains("#[cfg(windows)]\n            context_menu::restrict(app);"));
        assert!(!setup.contains("/*"));
        let restrict = setup
            .find("context_menu::restrict(app);")
            .expect("restrict の呼出しがある");
        let diagnostics = setup
            .find("init_diagnostics(")
            .expect("診断ログの初期化がある");
        assert!(
            diagnostics < restrict,
            "登録の失敗の warn を診断ログに残すため、診断ログの初期化の後に呼ぶ"
        );
    }
}
