# German Character Keys for US Keyboards (ÄÖÜß)

[English](README.md) · [Deutsch](README.de.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md)

Type German characters directly on a US ANSI keyboard with a small desktop helper for Windows and macOS.

![German QWERTZ keyboard layout](public/images/german-keyboard-layout.png)

## Features

- Map four physical US keyboard keys to German characters.
- Use `Shift` and `Caps Lock` to enter uppercase and lowercase characters.
- Pass through keys combined with `Ctrl`, `Alt`, `Command`, `Option`, or `Windows` modifiers.
- Toggle the mapping with a configurable global shortcut.
- The default global toggle shortcut is `Command+K` on macOS and `Ctrl+K` on Windows; it can be recorded or reset in the shortcut editor.
- Optionally launch the app at login.
- Choose Light, Night, or Follow System appearance.
- Use the interface in Simplified Chinese, Traditional Chinese, English, or German.
- Open a dedicated help window with a keyboard reference and mapping details.

## Key mapping

When mapping is enabled, these physical keys produce German characters:

```text
[  -> ü / Ü
'  -> ä / Ä
;  -> ö / Ö
-  -> ß / ẞ
```

Hold `Shift` to enter an uppercase character. Caps Lock changes the default case, and holding `Shift` together with Caps Lock reverses it.

Keys used with `Ctrl`, `Alt`, `Command`, `Option`, or `Windows` are left unchanged. The app works with physical key events and does not inspect the state of an input method, so the mapping also applies while another input method is active.

## Usage

1. On macOS, open the DMG and drag `German Character Keys.app` into the `Applications` folder; on Windows, run the installer, then launch the app.
2. Enable German character mapping from the main window.
3. Press one of the mapped US keyboard keys in any supported text field.
4. Open the shortcut editor to record or reset the global toggle shortcut.
5. Use the language button to change the interface language.
6. Use the appearance button to choose Light, Night, or Follow System.
7. Open the three-dot menu in the top-right corner for Launch at login, Hide Dock icon (macOS only), and Help with the keyboard diagram and mapping explanation.

When launched manually, the main window opens immediately. Closing the main window hides the app in the macOS menu bar or Windows system tray without quitting it; click the tray icon to reopen it. If launch at login is enabled, the app starts quietly in the menu bar or system tray.

Launch at login and Hide Dock icon are both off by default. Change them in the three-dot menu; changes take effect immediately and are saved for the next launch. On macOS, hiding the Dock icon also removes the app from Command+Tab, including while the main or help window is open. The menu bar icon remains available to open the window or quit. Existing saved preferences are preserved when upgrading.

On macOS, grant the app permission in **System Settings > Privacy & Security > Accessibility** before enabling mapping. Windows does not require an additional accessibility permission for the keyboard hook.

## Platform support

| Platform | Support | Notes |
| --- | --- | --- |
| Windows x64 | Full mapping support | Uses a low-level keyboard hook; no additional app permission is required. |
| macOS Apple Silicon | Full mapping support | Requires Accessibility permission. |

## Limitations

- Password fields, macOS Secure Input, remote desktop sessions, and some elevated windows may restrict keyboard event interception.
