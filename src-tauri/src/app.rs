use crate::{
    keyboard::{create_backend, BackendStatus, KeyboardBackend, OperationResult},
    state::{default_shortcut, RuntimeState, SharedState},
};
use std::{
    env,
    sync::{atomic::Ordering, Arc},
};
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::WebviewWindowBuilder,
    AppHandle, Emitter, LogicalSize, Manager, Runtime, Size, State, WebviewUrl,
};
use tauri_plugin_autostart::ManagerExt as AutoStartManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

const AUTOSTART_ARG: &str = "--from-autostart";

pub fn run() {
    #[allow(unused_mut)]
    let mut app = tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        let _ = toggle_enabled(app);
                        let _ = emit_mapping_state(app);
                        let _ = sync_tray(app);
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_main_window(app);
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(AUTOSTART_ARG)
                .build(),
        )
        .setup(setup)
        .invoke_handler(tauri::generate_handler![
            get_status,
            set_enabled,
            set_shortcut,
            reset_shortcut,
            set_launch_at_login,
            set_hide_dock_icon,
            get_permission_status,
            refresh_permission,
            open_accessibility_settings,
            quit_app,
            open_help_window
        ])
        .build(tauri::generate_context!())
        .expect("error while building application");
    let config_dir = app.path().app_config_dir().expect("无法获取应用配置目录");
    std::fs::create_dir_all(&config_dir)
        .unwrap_or_else(|error| panic!("无法创建应用配置目录 {}: {error}", config_dir.display()));
    let state = Arc::new(SharedState::load(config_dir.join("config.json")));
    // Set the initial policy before macOS finishes launching the event loop.
    #[cfg(target_os = "macos")]
    app.set_activation_policy(dock_activation_policy(
        state.config.lock().unwrap().hide_dock_icon,
    ));
    app.manage(state);
    app.run(|_, _| {});
}

#[cfg(target_os = "macos")]
fn dock_activation_policy(hidden: bool) -> tauri::ActivationPolicy {
    if hidden {
        tauri::ActivationPolicy::Accessory
    } else {
        tauri::ActivationPolicy::Regular
    }
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let launched_from_autostart = env::args().any(|arg| arg == AUTOSTART_ARG);
    let state = app.state::<Arc<SharedState>>().inner().clone();
    let backend: Arc<dyn KeyboardBackend> = Arc::from(create_backend(state.enabled.clone()));
    let permission = backend.permission_status();
    *state.accessibility_granted.lock().unwrap() = permission;

    if let Err(error) = backend.start() {
        state.enabled.store(false, Ordering::Relaxed);
        if backend.status() != BackendStatus::PermissionRequired {
            state.config.lock().unwrap().enabled = false;
            let _ = state.save();
        }
        set_backend_status(&state, backend.status(), Some(error));
    } else if let Err(error) = backend.set_enabled(state.enabled.load(Ordering::Relaxed)) {
        state.enabled.store(false, Ordering::Relaxed);
        state.config.lock().unwrap().enabled = false;
        let _ = state.save();
        set_backend_status(&state, backend.status(), Some(error));
    } else {
        set_backend_status(&state, backend.status(), None);
    }

    app.manage(backend);
    let runtime = state.runtime();
    let menu = build_tray_menu(app, &runtime)?;
    let mut tray_builder = TrayIconBuilder::with_id("main")
        .icon(tray_icon(&runtime))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => {
                let _ = toggle_enabled(app);
                let _ = emit_mapping_state(app);
                let _ = sync_tray(app);
            }
            "settings" => {
                show_main_window(app);
            }
            "quit" => app.exit(0),
            _ => {}
        });
    #[cfg(target_os = "macos")]
    {
        tray_builder = tray_builder.icon_as_template(true);
    }
    tray_builder.build(app)?;

    let _ = register_shortcut(app.handle(), &state.config.lock().unwrap().toggle_shortcut);
    if let Some(window) = app.get_webview_window("main") {
        apply_window_material(&window);
        let hidden_window = window.clone();
        window.on_window_event(move |event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = hidden_window.hide();
            }
        });
    }
    if !launched_from_autostart {
        show_main_window(app.handle());
    }
    Ok(())
}

fn apply_window_material<R: Runtime>(window: &tauri::WebviewWindow<R>) {
    #[cfg(target_os = "windows")]
    {
        let _ = window_vibrancy::apply_blur(window, Some((18, 24, 21, 180)));
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

fn apply_main_window_size<R: Runtime>(window: &tauri::WebviewWindow<R>) {
    #[cfg(target_os = "macos")]
    {
        let size = Size::Logical(LogicalSize::new(560.0, 370.0));
        let _ = window.set_size(size);
        let _ = window.set_min_size(Some(size));
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
    }
}

fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        apply_main_window_size(&window);
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn build_tray_menu<R: Runtime, M: Manager<R>>(
    app: &M,
    runtime: &RuntimeState,
) -> tauri::Result<Menu<R>> {
    let enable = CheckMenuItem::with_id(
        app,
        "toggle",
        "辅助映射",
        true,
        is_mapping_active(runtime),
        None::<&str>,
    )?;
    let status = MenuItem::with_id(app, "status", tray_status(runtime), false, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "设置", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    Menu::with_items(app, &[&status, &enable, &settings, &quit])
}

fn tray_status(runtime: &RuntimeState) -> String {
    match runtime.backend_status {
        BackendStatus::PermissionRequired => "当前状态：需要权限".into(),
        BackendStatus::InitializationFailed => "当前状态：初始化失败".into(),
        BackendStatus::Running if is_mapping_active(runtime) => "当前状态：开启".into(),
        _ => "当前状态：关闭".into(),
    }
}

fn is_mapping_active(runtime: &RuntimeState) -> bool {
    runtime.enabled && runtime.backend_status == BackendStatus::Running
}

fn tray_icon(runtime: &RuntimeState) -> Image<'static> {
    #[cfg(target_os = "macos")]
    {
        if is_mapping_active(runtime) {
            tauri::include_image!("icons/tray-macos-enabled@2x.png")
        } else {
            tauri::include_image!("icons/tray-macos-disabled@2x.png")
        }
    }
    #[cfg(windows)]
    {
        windows_tray_icon(windows_tray_icon_size(), is_mapping_active(runtime))
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = runtime;
        tauri::include_image!("icons/icon.png")
    }
}

#[cfg(windows)]
fn windows_tray_icon_size() -> u32 {
    use std::ptr::null;
    use windows_sys::Win32::UI::{
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        WindowsAndMessaging::{FindWindowW, GetSystemMetrics, SM_CXSMICON},
    };

    let taskbar_class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    // Query the taskbar's DPI because the app window may be on another display.
    let size = unsafe {
        let taskbar = FindWindowW(taskbar_class.as_ptr(), null());
        let dpi = GetDpiForWindow(taskbar);
        if dpi == 0 {
            GetSystemMetrics(SM_CXSMICON)
        } else {
            GetSystemMetricsForDpi(SM_CXSMICON, dpi)
        }
    };
    if size > 0 {
        size as u32
    } else {
        16
    }
}

#[cfg(any(windows, test))]
fn windows_tray_icon(size: u32, active: bool) -> Image<'static> {
    // Keep an exact match when available and prefer downsampling between sizes.
    let (disabled, enabled) = match size {
        0..=16 => (
            tauri::include_image!("icons/tray-windows-disabled-16.png"),
            tauri::include_image!("icons/tray-windows-enabled-16.png"),
        ),
        17..=20 => (
            tauri::include_image!("icons/tray-windows-disabled-20.png"),
            tauri::include_image!("icons/tray-windows-enabled-20.png"),
        ),
        21..=24 => (
            tauri::include_image!("icons/tray-windows-disabled-24.png"),
            tauri::include_image!("icons/tray-windows-enabled-24.png"),
        ),
        25..=28 => (
            tauri::include_image!("icons/tray-windows-disabled-28.png"),
            tauri::include_image!("icons/tray-windows-enabled-28.png"),
        ),
        29..=32 => (
            tauri::include_image!("icons/tray-windows-disabled-32.png"),
            tauri::include_image!("icons/tray-windows-enabled-32.png"),
        ),
        33..=40 => (
            tauri::include_image!("icons/tray-windows-disabled-40.png"),
            tauri::include_image!("icons/tray-windows-enabled-40.png"),
        ),
        41..=48 => (
            tauri::include_image!("icons/tray-windows-disabled-48.png"),
            tauri::include_image!("icons/tray-windows-enabled-48.png"),
        ),
        _ => (
            tauri::include_image!("icons/tray-windows-disabled-64.png"),
            tauri::include_image!("icons/tray-windows-enabled-64.png"),
        ),
    };
    if active {
        enabled
    } else {
        disabled
    }
}

fn sync_tray(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<Arc<SharedState>>();
    let runtime = state.runtime();
    let menu = build_tray_menu(app, &runtime).map_err(|e| e.to_string())?;
    let tray = app
        .tray_by_id("main")
        .ok_or_else(|| "托盘图标不存在".to_string())?;
    tray.set_menu(Some(menu)).map_err(|e| e.to_string())?;
    tray.set_icon_with_as_template(Some(tray_icon(&runtime)), cfg!(target_os = "macos"))
        .map_err(|e| e.to_string())
}

fn emit_mapping_state(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<Arc<SharedState>>();
    app.emit("mapping-state-changed", state.runtime())
        .map_err(|e| e.to_string())
}

fn register_shortcut(app: &AppHandle, value: &str) -> Result<(), String> {
    let state = app.state::<Arc<SharedState>>();
    let parsed = parse_shortcut(value);
    let result = parsed.map_err(|e| e.to_string()).and_then(|shortcut| {
        app.global_shortcut()
            .register(shortcut)
            .map_err(|e| e.to_string())
    });
    *state.shortcut_registered.lock().unwrap() = result.is_ok();
    if let Err(error) = result {
        *state.message.lock().unwrap() = Some(format!("快捷键注册失败: {error}"));
        return Err(error);
    }
    Ok(())
}

fn parse_shortcut(value: &str) -> Result<Shortcut, String> {
    value
        .parse()
        .map_err(|error| format!("无效快捷键: {error}"))
}

fn set_backend_status(state: &SharedState, status: BackendStatus, message: Option<String>) {
    *state.backend_status.lock().unwrap() = status;
    *state.message.lock().unwrap() = message;
}

fn result(state: &SharedState, success: bool, message: Option<String>) -> OperationResult {
    *state.message.lock().unwrap() = message.clone();
    OperationResult {
        success,
        message,
        status: state.runtime(),
    }
}

fn failure(state: &SharedState, message: impl Into<String>) -> OperationResult {
    result(state, false, Some(message.into()))
}

fn apply_enabled(app: &AppHandle, enabled: bool) -> Result<OperationResult, String> {
    let state = app.state::<Arc<SharedState>>();
    let _operation = state.operation_lock.lock().map_err(|e| e.to_string())?;
    apply_enabled_locked(app, &state, enabled)
}

fn apply_enabled_locked(
    app: &AppHandle,
    state: &SharedState,
    enabled: bool,
) -> Result<OperationResult, String> {
    let old_enabled = state.enabled.load(Ordering::Relaxed);
    if old_enabled == enabled {
        return Ok(result(state, true, None));
    }
    let backend = app.state::<Arc<dyn KeyboardBackend>>();
    if let Err(error) = backend.set_enabled(enabled) {
        set_backend_status(state, backend.status(), Some(error.clone()));
        return Ok(failure(state, error));
    }
    let old_config = state.config.lock().map_err(|e| e.to_string())?.clone();
    state.config.lock().map_err(|e| e.to_string())?.enabled = enabled;
    if let Err(error) = state.save_locked() {
        state
            .config
            .lock()
            .map_err(|e| e.to_string())?
            .clone_from(&old_config);
        let _ = backend.set_enabled(old_enabled);
        set_backend_status(state, backend.status(), Some(error.clone()));
        return Ok(failure(state, error));
    }
    state.enabled.store(enabled, Ordering::Relaxed);
    set_backend_status(state, backend.status(), None);
    Ok(result(state, true, None))
}

fn toggle_enabled(app: &AppHandle) -> Result<OperationResult, String> {
    let next = !app
        .state::<Arc<SharedState>>()
        .enabled
        .load(Ordering::Relaxed);
    apply_enabled(app, next)
}

#[tauri::command]
fn get_status(state: State<'_, Arc<SharedState>>) -> RuntimeState {
    state.runtime()
}

#[tauri::command]
fn set_enabled(app: AppHandle, enabled: bool) -> Result<OperationResult, String> {
    let operation = apply_enabled(&app, enabled)?;
    let _ = sync_tray(&app);
    Ok(operation)
}

#[tauri::command]
fn set_shortcut(app: AppHandle, shortcut: String) -> Result<OperationResult, String> {
    let parsed = parse_shortcut(&shortcut)?;
    let state = app.state::<Arc<SharedState>>();
    let _operation = state.operation_lock.lock().map_err(|e| e.to_string())?;
    let old_value = state
        .config
        .lock()
        .map_err(|e| e.to_string())?
        .toggle_shortcut
        .clone();
    let old_parsed: Option<Shortcut> = old_value.parse().ok();
    let manager = app.global_shortcut();
    manager.unregister_all().map_err(|e| e.to_string())?;
    if let Err(error) = manager.register(parsed) {
        let restored = old_parsed
            .and_then(|old| manager.register(old).err())
            .is_none();
        *state.shortcut_registered.lock().unwrap() = restored && old_parsed.is_some();
        return Ok(failure(
            &state,
            if restored {
                error.to_string()
            } else {
                format!("{error}; 旧快捷键恢复失败")
            },
        ));
    }
    state
        .config
        .lock()
        .map_err(|e| e.to_string())?
        .toggle_shortcut = shortcut;
    if let Err(error) = state.save_locked() {
        let _ = manager.unregister_all();
        let restored = old_parsed
            .and_then(|old| manager.register(old).err())
            .is_none();
        state
            .config
            .lock()
            .map_err(|e| e.to_string())?
            .toggle_shortcut = old_value;
        *state.shortcut_registered.lock().unwrap() = restored && old_parsed.is_some();
        return Ok(failure(&state, error));
    }
    *state.shortcut_registered.lock().unwrap() = true;
    let operation = result(&state, true, None);
    let _ = sync_tray(&app);
    Ok(operation)
}

#[tauri::command]
fn reset_shortcut(app: AppHandle) -> Result<OperationResult, String> {
    set_shortcut(app, default_shortcut())
}

#[tauri::command]
fn set_launch_at_login(app: AppHandle, enabled: bool) -> Result<OperationResult, String> {
    let state = app.state::<Arc<SharedState>>();
    let _operation = state.operation_lock.lock().map_err(|e| e.to_string())?;
    let old_config = state.config.lock().map_err(|e| e.to_string())?.clone();
    let old_autostart = app.autolaunch().is_enabled().map_err(|e| e.to_string())?;
    let operation = if enabled {
        app.autolaunch().enable()
    } else {
        app.autolaunch().disable()
    };
    if let Err(error) = operation {
        return Ok(failure(&state, error.to_string()));
    }
    state
        .config
        .lock()
        .map_err(|e| e.to_string())?
        .launch_at_login = enabled;
    if let Err(error) = state.save_locked() {
        let _ = if old_autostart {
            app.autolaunch().enable()
        } else {
            app.autolaunch().disable()
        };
        state
            .config
            .lock()
            .map_err(|e| e.to_string())?
            .clone_from(&old_config);
        return Ok(failure(&state, error));
    }
    Ok(result(&state, true, None))
}

#[cfg(any(target_os = "macos", test))]
fn apply_hide_dock_icon(
    state: &SharedState,
    enabled: bool,
    mut apply_policy: impl FnMut(bool) -> Result<(), String>,
) -> Result<OperationResult, String> {
    let _operation = state.operation_lock.lock().map_err(|e| e.to_string())?;
    let old_hidden = state
        .config
        .lock()
        .map_err(|e| e.to_string())?
        .hide_dock_icon;
    if old_hidden == enabled {
        return Ok(result(state, true, None));
    }
    if let Err(error) = apply_policy(enabled) {
        return Ok(failure(state, error));
    }
    state
        .config
        .lock()
        .map_err(|e| e.to_string())?
        .hide_dock_icon = enabled;
    if let Err(error) = state.save_locked() {
        state
            .config
            .lock()
            .map_err(|e| e.to_string())?
            .hide_dock_icon = old_hidden;
        let message = match apply_policy(old_hidden) {
            Ok(()) => error,
            Err(rollback_error) => format!("{error}; Dock 设置恢复失败: {rollback_error}"),
        };
        return Ok(failure(state, message));
    }
    Ok(result(state, true, None))
}

#[tauri::command]
fn set_hide_dock_icon(app: AppHandle, enabled: bool) -> Result<OperationResult, String> {
    let state = app.state::<Arc<SharedState>>();
    #[cfg(target_os = "macos")]
    {
        let focused_window = app
            .webview_windows()
            .into_values()
            .find(|window| window.is_focused().unwrap_or(false));
        let operation = apply_hide_dock_icon(&state, enabled, |hidden| {
            app.set_activation_policy(dock_activation_policy(hidden))
                .map_err(|error| error.to_string())
        });
        if let Some(window) = focused_window {
            let _ = window.set_focus();
        }
        operation
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = enabled;
        Ok(failure(&state, "隐藏 Dock 图标仅适用于 macOS"))
    }
}

#[tauri::command]
fn get_permission_status(state: State<'_, Arc<SharedState>>) -> bool {
    *state.accessibility_granted.lock().unwrap()
}

#[tauri::command]
fn refresh_permission(app: AppHandle) -> Result<OperationResult, String> {
    let state = app.state::<Arc<SharedState>>();
    let _operation = state.operation_lock.lock().map_err(|e| e.to_string())?;
    let backend = app.state::<Arc<dyn KeyboardBackend>>();
    let granted = match backend.refresh_permission() {
        Ok(granted) => granted,
        Err(error) => {
            set_backend_status(&state, backend.status(), Some(error.clone()));
            return Ok(failure(&state, error));
        }
    };
    *state.accessibility_granted.lock().unwrap() = granted;
    set_backend_status(&state, backend.status(), None);
    if !granted {
        return Ok(failure(&state, "仍未获得辅助功能权限"));
    }
    let operation = if state.config.lock().unwrap().enabled {
        apply_enabled_locked(&app, &state, true)?
    } else {
        result(&state, true, None)
    };
    let _ = sync_tray(&app);
    Ok(operation)
}

#[tauri::command]
fn open_accessibility_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn quit_app(app: AppHandle) -> Result<(), String> {
    app.exit(0);
    Ok(())
}

#[tauri::command]
async fn open_help_window(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("help") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }

    let mut builder = WebviewWindowBuilder::new(&app, "help", WebviewUrl::App("help.html".into()))
        .title("German Character Keys for US Keyboards (ÄÖÜß) - Help")
        .inner_size(820.0, 620.0)
        .resizable(true)
        .decorations(false);
    #[cfg(target_os = "macos")]
    {
        builder = builder.transparent(false);
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.transparent(true);
    }
    let window = builder.build().map_err(|error| error.to_string())?;
    apply_window_material(&window);
    let _ = window.set_focus();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{apply_hide_dock_icon, is_mapping_active, parse_shortcut, windows_tray_icon};
    use crate::{
        keyboard::BackendStatus,
        state::{RuntimeState, SharedState},
    };

    #[test]
    fn windows_tray_icons_choose_a_native_size_for_both_states() {
        for (requested, expected) in [
            (16, 16),
            (17, 20),
            (20, 20),
            (24, 24),
            (28, 28),
            (32, 32),
            (40, 40),
            (48, 48),
            (56, 64),
            (64, 64),
            (80, 64),
        ] {
            let disabled = windows_tray_icon(requested, false);
            let enabled = windows_tray_icon(requested, true);
            for icon in [&disabled, &enabled] {
                assert_eq!((icon.width(), icon.height()), (expected, expected));
                assert_eq!(icon.rgba()[3], 0);
            }
            assert_ne!(disabled.rgba(), enabled.rgba());
        }
    }

    #[test]
    fn dock_preference_is_saved_and_restored_on_reload() {
        let path = std::env::temp_dir().join(format!(
            "german-character-keys-dock-{}.json",
            std::process::id()
        ));
        let state = SharedState::load(path.clone());
        let mut hidden = false;
        for enabled in [true, false] {
            let operation = apply_hide_dock_icon(&state, enabled, |next| {
                hidden = next;
                Ok(())
            })
            .unwrap();
            assert!(operation.success);
            assert_eq!(hidden, enabled);
            assert_eq!(operation.status.hide_dock_icon, enabled);
            assert_eq!(
                SharedState::load(path.clone()).runtime().hide_dock_icon,
                enabled
            );
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn dock_policy_failure_preserves_the_previous_preference() {
        let path = std::env::temp_dir().join(format!(
            "german-character-keys-dock-policy-failure-{}.json",
            std::process::id()
        ));
        let state = SharedState::load(path.clone());
        let operation =
            apply_hide_dock_icon(&state, true, |_| Err("policy failed".into())).unwrap();
        assert!(!operation.success);
        assert!(!operation.status.hide_dock_icon);
        assert_eq!(operation.message.as_deref(), Some("policy failed"));
        assert!(!path.exists());
    }

    #[test]
    fn dock_save_failure_restores_the_previous_policy_and_preference() {
        let directory = std::env::temp_dir().join(format!(
            "german-character-keys-dock-save-failure-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("config.json");
        let state = SharedState::load(path.clone());
        // A directory at the destination makes the atomic config replacement fail.
        std::fs::create_dir(&path).unwrap();
        let mut policies = Vec::new();
        let operation = apply_hide_dock_icon(&state, true, |hidden| {
            policies.push(hidden);
            Ok(())
        })
        .unwrap();
        assert!(!operation.success);
        assert!(!operation.status.hide_dock_icon);
        assert_eq!(policies, [true, false]);
        assert!(operation.message.is_some());
        assert!(!path.with_extension("json.tmp").exists());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn parses_multi_modifier_shortcuts() {
        assert!(parse_shortcut("Ctrl+Shift+K").is_ok());
        assert!(parse_shortcut("Ctrl+Shift+KeyK").is_ok());
        assert!(parse_shortcut("Alt+Digit1").is_ok());
        assert!(parse_shortcut("Command+Option+K").is_ok());
        assert!(parse_shortcut("Alt+Shift+A").is_ok());
        assert!(parse_shortcut("Ctrl+F12").is_ok());
    }

    #[test]
    fn rejects_invalid_shortcuts() {
        assert!(parse_shortcut("Ctrl+K+Shift").is_err());
        assert!(parse_shortcut("Ctrl").is_err());
    }

    #[test]
    fn tray_is_active_only_when_mapping_is_running() {
        let mut runtime = RuntimeState {
            enabled: true,
            shortcut_registered: false,
            accessibility_granted: true,
            shortcut: "Ctrl+K".into(),
            platform: "test".into(),
            launch_at_login: false,
            hide_dock_icon: false,
            backend_status: BackendStatus::Running,
            message: None,
        };
        assert!(is_mapping_active(&runtime));

        runtime.backend_status = BackendStatus::Disabled;
        assert!(!is_mapping_active(&runtime));

        runtime.backend_status = BackendStatus::Running;
        runtime.enabled = false;
        assert!(!is_mapping_active(&runtime));
    }
}
