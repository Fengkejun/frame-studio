use tauri::{
    menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem as Item, Submenu},
    Emitter,
};

pub fn init(app: &tauri::App) -> tauri::Result<()> {
    let about = Item::about(
        app,
        Some("关于帧序"),
        Some(AboutMetadata {
            name: Some("帧序 · Frame Studio".into()),
            version: Some(app.package_info().version.to_string()),
            ..Default::default()
        }),
    )?;
    let workspace = Submenu::new(app, "工作空间", true)?;
    for (id, title) in [
        ("agent", "灵感创作"),
        ("workspace", "工作台"),
        ("workflow", "高级画布"),
        ("connections", "模型连接"),
        ("settings", "设置"),
    ] {
        workspace.append(&MenuItem::with_id(
            app,
            format!("navigate-{id}"),
            title,
            true,
            None::<&str>,
        )?)?;
    }
    let edit = Submenu::new(app, "编辑", true)?;
    #[cfg(target_os = "macos")]
    edit.append_items(&[
        &Item::undo(app, Some("撤销"))?,
        &Item::redo(app, Some("重做"))?,
        &Item::separator(app)?,
    ])?;
    edit.append_items(&[
        &Item::cut(app, Some("剪切"))?,
        &Item::copy(app, Some("复制"))?,
        &Item::paste(app, Some("粘贴"))?,
        &Item::select_all(app, Some("全选"))?,
    ])?;
    let menu = Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                "帧序",
                true,
                &[
                    &about,
                    &Item::separator(app)?,
                    #[cfg(target_os = "macos")]
                    &Item::hide(app, Some("隐藏帧序"))?,
                    #[cfg(target_os = "macos")]
                    &Item::hide_others(app, Some("隐藏其他应用"))?,
                    &Item::quit(app, Some("退出帧序"))?,
                ],
            )?,
            &workspace,
            &edit,
            &Submenu::with_items(
                app,
                "窗口",
                true,
                &[
                    &Item::minimize(app, Some("最小化"))?,
                    #[cfg(target_os = "macos")]
                    &Item::fullscreen(app, Some("切换全屏"))?,
                    &Item::close_window(app, Some("关闭窗口"))?,
                ],
            )?,
        ],
    )?;
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        if let Some(page) = event.id().as_ref().strip_prefix("navigate-") {
            let _ = app.emit("app-menu-navigate", page);
        }
    });
    Ok(())
}

/// Native edit actions retain the WebView's selection and system clipboard.
#[tauri::command]
pub fn show_edit_context_menu(
    window: tauri::WebviewWindow,
    editable: bool,
    secret: bool,
) -> Result<(), String> {
    let build = || -> tauri::Result<()> {
        let menu = Menu::new(&window)?;
        if editable {
            #[cfg(target_os = "macos")]
            menu.append_items(&[
                &Item::undo(&window, Some("撤销"))?,
                &Item::redo(&window, Some("重做"))?,
                &Item::separator(&window)?,
            ])?;
            if !secret {
                menu.append(&Item::cut(&window, Some("剪切"))?)?;
            }
        }
        if !secret {
            menu.append(&Item::copy(&window, Some("复制"))?)?;
        }
        if editable {
            menu.append(&Item::paste(&window, Some("粘贴"))?)?;
        }
        menu.append(&Item::select_all(&window, Some("全选"))?)?;
        window.popup_menu(&menu)
    };
    build().map_err(|_| "无法打开编辑菜单，请使用系统快捷键复制或粘贴".into())
}
