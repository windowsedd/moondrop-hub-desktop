//! Localized runtime messages: toasts, tray hints, and short labels that are not part of the
//! static `Strings` tables. Every entry must provide all four languages, so a missing translation
//! is a compile error instead of an English string leaking into another locale.

use std::fmt::Display;

use crate::error::HidError;
use crate::i18n::Language;

macro_rules! messages {
    ($(
        $name:ident($($arg:ident: $ty:ty),*) {
            $en:literal, $hans:literal, $hant:literal, $ja:literal $(,)?
        }
    )*) => {
        impl Language {
            $(pub fn $name(self, $($arg: $ty),*) -> String {
                match self {
                    Self::En => format!($en),
                    Self::ZhHans => format!($hans),
                    Self::ZhHant => format!($hant),
                    Self::Ja => format!($ja),
                }
            })*
        }
    };
}

macro_rules! labels {
    ($(
        $name:ident { $en:literal, $hans:literal, $hant:literal, $ja:literal $(,)? }
    )*) => {
        impl Language {
            $(pub fn $name(self) -> &'static str {
                match self {
                    Self::En => $en,
                    Self::ZhHans => $hans,
                    Self::ZhHant => $hant,
                    Self::Ja => $ja,
                }
            })*
        }
    };
}

// Order in every entry: English, Simplified Chinese, Traditional Chinese, Japanese.
labels! {
    // --- Device ---
    msg_scanning_devices {
        "Scanning USB-HID devices…", "正在扫描 USB-HID 设备…",
        "正在掃描 USB-HID 裝置…", "USB-HID デバイスをスキャン中…",
    }

    // --- Parametric EQ ---
    msg_exited_flat {
        "Exited Flat (B) — editing Custom (A)", "已退出直通 (B) — 正在编辑自定义 (A)",
        "已離開直通 (B) — 正在編輯自訂 (A)", "フラット (B) を終了 — カスタム (A) を編集中",
    }
    msg_comparing_flat {
        "Comparing: Flat (B) — Bypass EQ", "对比中：直通 (B) — 已绕过 EQ",
        "比對中：直通 (B) — 已略過 EQ", "比較中: フラット (B) — EQ バイパス",
    }
    msg_active_custom {
        "Active: Custom (A)", "当前：自定义 (A)", "目前：自訂 (A)", "有効: カスタム (A)",
    }
    msg_peq_undone {
        "Undid PEQ edit", "已撤销 PEQ 修改", "已復原 PEQ 變更", "PEQ の編集を元に戻しました",
    }
    msg_peq_redone {
        "Redid PEQ edit", "已重做 PEQ 修改", "已重做 PEQ 變更", "PEQ の編集をやり直しました",
    }
    msg_reading_peq {
        "Reading 8-band PEQ from device…", "正在从设备读取 8 段 PEQ…",
        "正在從裝置讀取 8 段 PEQ…", "デバイスから 8 バンド PEQ を読み込み中…",
    }
    msg_peq_loaded_from_device {
        "Loaded 8-band PEQ from device", "已从设备读取 8 段 PEQ",
        "已從裝置讀取 8 段 PEQ", "デバイスから 8 バンド PEQ を読み込みました",
    }
    msg_switch_to_custom_before_write {
        "Switch back to Custom (A) before writing to device", "写入设备前请先切回自定义 (A)",
        "寫入裝置前請先切回自訂 (A)", "デバイスに書き込む前にカスタム (A) に戻してください",
    }
    msg_switch_to_custom_before_save {
        "Switch back to Custom (A) before saving preset", "保存预设前请先切回自定义 (A)",
        "儲存預設前請先切回自訂 (A)", "プリセットを保存する前にカスタム (A) に戻してください",
    }
    msg_writing_peq {
        "Writing PEQ and saving to flash…", "正在写入 PEQ 并保存到闪存…",
        "正在寫入 PEQ 並儲存至快閃記憶體…", "PEQ を書き込み、フラッシュに保存中…",
    }
    msg_peq_written {
        "Custom PEQ & Pre-Gain saved to flash", "自定义 PEQ 与前级增益已保存到闪存",
        "自訂 PEQ 與前級增益已儲存至快閃記憶體",
        "カスタム PEQ とプリゲインをフラッシュに保存しました",
    }
    msg_peq_reset_flat {
        "Reset PEQ curve to flat (click Write Config to flash)",
        "PEQ 曲线已归零（点击「写入设备」以保存）",
        "PEQ 曲線已歸零（點擊「寫入裝置」以儲存）",
        "PEQ をフラットに戻しました（「デバイスに書込」で保存）",
    }
    msg_no_target_curve {
        "No target curve available for AutoEQ", "没有可用于 AutoEQ 的目标曲线",
        "沒有可用於 AutoEQ 的目標曲線", "AutoEQ に使えるターゲットカーブがありません",
    }
    msg_apo_copied {
        "Copied Equalizer APO PEQ text to clipboard", "已将 Equalizer APO PEQ 文本复制到剪贴板",
        "已將 Equalizer APO PEQ 文字複製到剪貼簿",
        "Equalizer APO 形式の PEQ をクリップボードにコピーしました",
    }
    msg_clipboard_empty {
        "Clipboard is empty (copy Equalizer APO text first)",
        "剪贴板为空（请先复制 Equalizer APO 文本）",
        "剪貼簿是空的（請先複製 Equalizer APO 文字）",
        "クリップボードが空です（先に Equalizer APO テキストをコピーしてください）",
    }

    // --- Quick access ---
    quick_access_hint {
        "Drag to reorder", "拖动可调整顺序", "拖曳可調整順序", "ドラッグで並べ替え",
    }
    favorite_move_up { "Move up", "上移", "上移", "上へ移動" }
    favorite_move_down { "Move down", "下移", "下移", "下へ移動" }
    favorite_unpin { "Unpin", "取消收藏", "取消收藏", "お気に入りから外す" }

    // --- Font & updates ---
    settings_font_title { "Font", "字体", "字型", "フォント" }
    settings_font_desc {
        "Rounded and playful, or the standard Windows font",
        "圆润可爱的字体，或 Windows 标准字体",
        "圓潤可愛的字型，或 Windows 標準字型",
        "丸くてかわいい書体、または Windows の標準書体",
    }
    settings_font_cute { "Cute", "可爱", "可愛", "かわいい" }
    settings_font_system { "Standard", "标准", "標準", "標準" }
    open_language_settings { "Language", "语言", "語言", "言語" }
    update_title { "Updates", "软件更新", "軟體更新", "アップデート" }
    update_idle {
        "See whether a newer version is available", "检查是否有新版本",
        "檢查是否有新版本", "新しいバージョンがあるか確認します",
    }
    update_not_checked { "Not checked yet", "尚未检查", "尚未檢查", "まだ確認していません" }
    update_checking { "Checking for updates…", "正在检查更新…", "正在檢查更新…", "更新を確認中…" }
    update_starting_installer {
        "Installing. The app will reopen by itself.", "正在安装，完成后应用会自动重新打开。",
        "正在安裝，完成後應用程式會自動重新開啟。",
        "インストール中です。完了後にアプリが自動で開きます。",
    }
    update_btn_check { "Check for updates", "检查更新", "檢查更新", "更新を確認" }
    update_btn_install { "Update now", "立即更新", "立即更新", "今すぐ更新" }
    update_btn_page { "Open download page", "打开下载页面", "開啟下載頁面", "ダウンロードページを開く" }
    update_auto_title {
        "Check automatically", "自动检查更新", "自動檢查更新", "自動で確認",
    }
    update_auto_desc {
        "Looks for a new version when the app opens. Nothing is installed without asking.",
        "打开应用时检查新版本，未经同意不会安装。",
        "開啟應用程式時檢查新版本，未經同意不會安裝。",
        "起動時に新しいバージョンを確認します。勝手にインストールはしません。",
    }

    // --- EQ toolbar menu ---
    peq_more { "More", "更多", "更多", "その他" }
    peq_menu_read { "Read from device", "从设备读取", "從裝置讀取", "デバイスから読み込む" }
    peq_menu_import {
        "Import APO from clipboard", "从剪贴板导入 APO", "從剪貼簿匯入 APO",
        "クリップボードから APO を読み込む",
    }
    peq_menu_export {
        "Copy as APO text", "复制为 APO 文本", "複製為 APO 文字", "APO テキストとしてコピー",
    }
    peq_menu_reset { "Reset to flat", "归零", "歸零", "フラットに戻す" }

    // --- Page sections ---
    presets_section_main { "Main", "常用", "常用", "メイン" }
    presets_section_official { "Official games", "官方游戏", "官方遊戲", "公式ゲーム" }
    presets_section_saved { "Saved", "已保存", "已儲存", "保存済み" }
    settings_section_general { "General", "通用", "一般", "一般" }
    settings_section_startup { "Startup", "启动", "啟動", "起動" }
    settings_section_audio { "Audio & games", "音频与游戏", "音訊與遊戲", "音声とゲーム" }
    settings_section_backup { "Backup", "备份", "備份", "バックアップ" }
    settings_section_icon { "Tray icon", "托盘图标", "系統匣圖示", "トレイ" }
    settings_section_about { "About", "关于", "關於", "情報" }
    game_source_common { "Common games", "常见游戏", "常見遊戲", "主なゲーム" }
    game_choose_eq { "Choose an EQ…", "选择 EQ…", "選擇 EQ…", "EQ を選択…" }

    // --- Presets & backup ---
    preset_author_self { "My Tuning", "我的调音", "我的調音", "マイチューニング" }
    preset_desc_self {
        "Created in Custom EQ", "在自定义 EQ 中创建", "於自訂 EQ 中建立", "カスタム EQ で作成",
    }
    saved_preset_fallback { "Saved preset", "已保存的预设", "已儲存的預設", "保存済みプリセット" }
    backup_import_prompt {
        "Import MOONDROP Hub Backup (.json)", "导入 MOONDROP Hub 备份 (.json)",
        "匯入 MOONDROP Hub 備份 (.json)", "MOONDROP Hub バックアップを読み込む (.json)",
    }
    community_featured { "FEATURED", "精选", "精選", "おすすめ" }

    // --- Auto Game Mode ---
    msg_game_mode_on {
        "Auto-Detect Game Mode enabled", "已启用自动游戏模式",
        "已啟用自動遊戲模式", "自動ゲームモードを有効にしました",
    }
    msg_game_mode_off {
        "Auto-Detect Game Mode paused", "已暂停自动游戏模式",
        "已暫停自動遊戲模式", "自動ゲームモードを一時停止しました",
    }
    msg_revert_on {
        "Will revert to default preset when game exits", "游戏退出后将恢复默认预设",
        "遊戲結束後將還原預設調音", "ゲーム終了時にデフォルトへ戻します",
    }
    msg_revert_off {
        "Will keep game preset after exit", "游戏退出后将保留游戏预设",
        "遊戲結束後將保留遊戲調音", "ゲーム終了後もゲーム用プリセットを維持します",
    }
    msg_enter_exe_first {
        "Enter or pick a game .exe first (e.g. cs2.exe)", "请先输入或选择游戏 .exe（例如 cs2.exe）",
        "請先輸入或選擇遊戲 .exe（例如 cs2.exe）",
        "先にゲームの .exe を入力または選択してください（例: cs2.exe）",
    }
    msg_choose_eq_first {
        "Choose an EQ preset to assign to this game first", "请先为该游戏选择一个 EQ 预设",
        "請先為此遊戲選擇 EQ 預設", "先にこのゲームに割り当てる EQ を選択してください",
    }
    msg_rules_cleared {
        "Cleared all game rules", "已清空所有游戏规则",
        "已清除所有遊戲規則", "ゲームルールをすべて削除しました",
    }
    game_detected { "Detected", "已检测到", "已偵測到", "検出済み" }
    game_live_badge { "LIVE", "运行中", "執行中", "実行中" }

    // --- Tray popover ---
    tray_active_game { "Active Game", "当前游戏", "目前遊戲", "検出中のゲーム" }
    tray_scanning { "Scanning…", "监听中…", "監控中…", "監視中…" }
    tray_paused { "Paused", "已暂停", "已暫停", "一時停止中" }
    tray_rules_empty {
        "No games assigned yet. Open “Add game” to assign one.",
        "尚未绑定任何游戏。打开「添加游戏」即可绑定。",
        "尚未指派任何遊戲。開啟「新增遊戲」即可指派。",
        "ルールが未登録です。「ゲーム追加」から登録できます。",
    }
    tray_add_game { "Add game", "添加游戏", "新增遊戲", "ゲーム追加" }
    tray_section_pinned { "Pinned", "收藏", "收藏", "お気に入り" }
    tray_section_modes { "Modes", "模式", "模式", "モード" }
    tray_section_games { "Official", "官方", "官方", "公式" }
    tray_pinned_empty {
        "Nothing pinned yet. Tap ☆ on any preset to pin it here.",
        "暂无收藏。点击任意预设的 ☆ 即可添加到此处。",
        "尚無收藏。點擊任一預設的 ☆ 即可加入此處。",
        "お気に入りはまだありません。プリセットの ☆ で追加できます。",
    }
    tray_device { "Device", "设备", "裝置", "デバイス" }
    tray_connection { "Connection", "连接方式", "連線方式", "接続" }
    tray_firmware { "Firmware", "固件", "韌體", "ファームウェア" }
    tray_usb_direct { "USB-HID Direct", "USB-HID 直连", "USB-HID 直連", "USB-HID 直接接続" }
    tray_disconnected { "Disconnected", "未连接", "未連線", "未接続" }
    tray_icon_preview {
        "Tray Icon Preview", "托盘图标预览", "系統匣圖示預覽", "トレイアイコンのプレビュー",
    }
    tray_accent_badge {
        "Accent & Badge Text", "强调色与徽章文字", "強調色與徽章文字", "アクセントとバッジ文字",
    }
}

messages! {
    // --- Device, presets & gain ---
    msg_status_error(err: &dyn Display) {
        "Status error: {err}", "读取状态失败：{err}", "讀取狀態失敗：{err}", "状態の取得に失敗: {err}",
    }
    msg_applying_preset(name: &str) {
        "Applying {name}…", "正在应用「{name}」…", "正在套用「{name}」…", "「{name}」を適用中…",
    }
    msg_preset_saved(name: &str) {
        "Preset saved: {name}", "预设已保存：{name}", "預設已儲存：{name}",
        "プリセットを保存しました: {name}",
    }
    msg_preset_failed(err: &dyn Display) {
        "Preset failed: {err}", "应用预设失败：{err}", "套用預設失敗：{err}",
        "プリセットの適用に失敗: {err}",
    }
    msg_saving_gain(db: f32) {
        "Saving gain {db:.1} dB…", "正在保存增益 {db:.1} dB…", "正在儲存增益 {db:.1} dB…",
        "ゲイン {db:.1} dB を保存中…",
    }
    msg_gain_saved(db: f32) {
        "Global gain saved ({db:.1} dB)", "输出增益已保存（{db:.1} dB）",
        "輸出增益已儲存（{db:.1} dB）", "出力ゲインを保存しました（{db:.1} dB）",
    }
    msg_gain_failed(err: &dyn Display) {
        "Gain write failed: {err}", "写入增益失败：{err}", "寫入增益失敗：{err}",
        "ゲインの書き込みに失敗: {err}",
    }

    // --- Parametric EQ ---
    msg_ab_preview_failed(err: &dyn Display) {
        "A/B preview sync failed: {err}", "A/B 预览同步失败：{err}", "A/B 預覽同步失敗：{err}",
        "A/B プレビューの同期に失敗: {err}",
    }
    msg_peq_read_failed(err: &dyn Display) {
        "PEQ read failed: {err}", "读取 PEQ 失败：{err}", "讀取 PEQ 失敗：{err}",
        "PEQ の読み込みに失敗: {err}",
    }
    msg_peq_write_failed(err: &dyn Display) {
        "PEQ write failed: {err}", "写入 PEQ 失败：{err}", "寫入 PEQ 失敗：{err}",
        "PEQ の書き込みに失敗: {err}",
    }
    msg_auto_pre_gain_set(db: f32) {
        "Auto Pre-Gain set to {db:.1} dB", "自动前级增益已设为 {db:.1} dB",
        "自動前級增益已設為 {db:.1} dB", "自動プリゲインを {db:.1} dB に設定しました",
    }
    msg_auto_eq_fitted(target: &str) {
        "AutoEQ fitted to {target}", "AutoEQ 已拟合至 {target}", "AutoEQ 已擬合至 {target}",
        "AutoEQ を {target} に合わせました",
    }
    msg_apo_imported(db: f32) {
        "Imported Equalizer APO PEQ (Pre-Gain {db:.1} dB)",
        "已导入 Equalizer APO PEQ（前级增益 {db:.1} dB）",
        "已匯入 Equalizer APO PEQ（前級增益 {db:.1} dB）",
        "Equalizer APO の PEQ を読み込みました（プリゲイン {db:.1} dB）",
    }
    msg_apo_import_failed(err: &dyn Display) {
        "APO import failed: {err}", "导入 APO 失败：{err}", "匯入 APO 失敗：{err}",
        "APO の読み込みに失敗: {err}",
    }
    custom_peq_title(n: usize) {
        "Custom PEQ #{n}", "自定义 PEQ #{n}", "自訂 PEQ #{n}", "カスタム PEQ #{n}",
    }

    // --- Saved, community & favourite presets ---
    msg_fav_added(title: &str) {
        "★ Added \"{title}\" to Favourites", "★ 已收藏「{title}」", "★ 已收藏「{title}」",
        "★「{title}」をお気に入りに追加しました",
    }
    msg_fav_removed(title: &str) {
        "Removed \"{title}\" from Favourites", "已取消收藏「{title}」", "已取消收藏「{title}」",
        "「{title}」をお気に入りから外しました",
    }
    msg_fav_failed(err: &dyn Display) {
        "Favourite update failed: {err}", "更新收藏失败：{err}", "更新收藏失敗：{err}",
        "お気に入りの更新に失敗: {err}",
    }
    msg_saving_and_starring(title: &str) {
        "Saving & starring \"{title}\"…", "正在保存并收藏「{title}」…",
        "正在儲存並收藏「{title}」…", "「{title}」を保存してお気に入りに追加中…",
    }
    msg_saved_and_pinned(title: &str) {
        "★ Saved & pinned \"{title}\" to Favourites", "★ 已保存并收藏「{title}」",
        "★ 已儲存並收藏「{title}」", "★「{title}」を保存してお気に入りに追加しました",
    }
    msg_saved_offline(title: &str) {
        "Saved \"{title}\" to offline Presets & Tray", "「{title}」已保存至离线预设与托盘",
        "「{title}」已儲存至離線預設與系統匣", "「{title}」をプリセットとトレイに保存しました",
    }
    msg_save_failed(err: &dyn Display) {
        "Save failed: {err}", "保存失败：{err}", "儲存失敗：{err}", "保存に失敗: {err}",
    }
    msg_community_fetch_failed(err: &dyn Display) {
        "Could not load community presets: {err}", "无法加载社区调音：{err}",
        "無法載入社群調音：{err}", "コミュニティプリセットを読み込めません: {err}",
    }
    msg_downloading(title: &str) {
        "Downloading \"{title}\"…", "正在下载「{title}」…", "正在下載「{title}」…",
        "「{title}」をダウンロード中…",
    }
    msg_downloading_and_flashing(title: &str) {
        "Downloading & flashing \"{title}\"…", "正在下载并写入「{title}」…",
        "正在下載並寫入「{title}」…", "「{title}」をダウンロードして書き込み中…",
    }
    msg_flashing(title: &str) {
        "Flashing \"{title}\"…", "正在写入「{title}」…", "正在寫入「{title}」…",
        "「{title}」を書き込み中…",
    }
    msg_flashed(title: &str) {
        "Flashed \"{title}\"", "已写入「{title}」", "已寫入「{title}」",
        "「{title}」を書き込みました",
    }
    msg_flash_failed(err: &dyn Display) {
        "Flash failed: {err}", "写入失败：{err}", "寫入失敗：{err}", "書き込みに失敗: {err}",
    }
    msg_loaded_into_editor(title: &str) {
        "Loaded \"{title}\" into PEQ editor", "已将「{title}」载入 PEQ 编辑器",
        "已將「{title}」載入 PEQ 編輯器", "「{title}」を PEQ エディタに読み込みました",
    }
    msg_saving_to_app(title: &str) {
        "Saving \"{title}\" to app…", "正在将「{title}」保存到应用…",
        "正在將「{title}」儲存至應用程式…", "「{title}」をアプリに保存中…",
    }
    msg_saved_to_app(title: &str) {
        "Saved \"{title}\" — now available offline in Presets, Tray & Auto Game",
        "已保存「{title}」— 可在预设、托盘与自动游戏中离线使用",
        "已儲存「{title}」— 可在預設、系統匣與自動遊戲中離線使用",
        "「{title}」を保存しました — プリセット・トレイ・自動ゲームでオフライン利用できます",
    }
    msg_removed_from_app(title: &str) {
        "Removed \"{title}\" from app", "已从应用移除「{title}」", "已從應用程式移除「{title}」",
        "「{title}」をアプリから削除しました",
    }
    msg_remove_failed(err: &dyn Display) {
        "Remove failed: {err}", "移除失败：{err}", "移除失敗：{err}", "削除に失敗: {err}",
    }
    msg_saved_preset_active(title: &str) {
        "Active saved preset: {title}", "当前预设：{title}", "目前預設：{title}",
        "有効なプリセット: {title}",
    }
    no_presets_match(query: &str) {
        "No presets match \"{query}\"", "没有与「{query}」匹配的预设", "沒有符合「{query}」的預設",
        "「{query}」に一致するプリセットがありません",
    }
    community_by_author(author: &str) {
        "by {author}", "作者：{author}", "作者：{author}", "作成者: {author}",
    }

    // --- Backup ---
    msg_backup_export_failed(err: &dyn Display) {
        "Backup export failed: {err}", "导出备份失败：{err}", "匯出備份失敗：{err}",
        "バックアップの書き出しに失敗: {err}",
    }
    msg_backup_import_failed(err: &dyn Display) {
        "Backup import failed: {err}", "导入备份失败：{err}", "匯入備份失敗：{err}",
        "バックアップの読み込みに失敗: {err}",
    }

    // --- Auto Game Mode ---
    msg_game_mode_error(err: &dyn Display) {
        "Game mode error: {err}", "自动游戏模式出错：{err}", "自動遊戲模式發生錯誤：{err}",
        "自動ゲームモードのエラー: {err}",
    }
    msg_exit_preset_set(name: &str) {
        "Exit preset set to {name}", "退出后恢复预设已设为「{name}」",
        "結束後恢復預設已設為「{name}」", "終了時プリセットを「{name}」に設定しました",
    }
    msg_rule_assigned(game: &str, exe: &str, target: &str) {
        "Assigned: {game} ({exe}) → {target}", "已绑定：{game}（{exe}）→ {target}",
        "已指派：{game}（{exe}）→ {target}", "割り当てました: {game}（{exe}）→ {target}",
    }
    msg_rule_save_failed(err: &dyn Display) {
        "Rule save failed: {err}", "保存规则失败：{err}", "儲存規則失敗：{err}",
        "ルールの保存に失敗: {err}",
    }
    msg_rule_enabled(game: &str) {
        "{game}: enabled", "{game}：已启用", "{game}：已啟用", "{game}: 有効",
    }
    msg_rule_disabled(game: &str) {
        "{game}: disabled", "{game}：已停用", "{game}：已停用", "{game}: 無効",
    }
    msg_game_selected_pick_eq(game: &str) {
        "Selected {game} — now pick an EQ preset and click Assign Rule",
        "已选择 {game} — 请选择 EQ 预设，然后点击「保存规则」",
        "已選擇 {game} — 請選擇 EQ 預設，然後點擊「指派規則」",
        "{game} を選択しました — EQ を選んで「ルール登録」を押してください",
    }
    msg_rule_loaded(exe: &str) {
        "Loaded {exe} into editor", "已将 {exe} 载入编辑区", "已將 {exe} 載入編輯區",
        "{exe} を編集欄に読み込みました",
    }
    msg_rule_removed(exe: &str) {
        "Removed rule: {exe}", "已删除规则：{exe}", "已刪除規則：{exe}",
        "ルールを削除しました: {exe}",
    }
    msg_exe_selected(exe: &str) {
        "Selected {exe}", "已选择 {exe}", "已選擇 {exe}", "{exe} を選択しました",
    }
    game_active_named(game: &str) {
        "Active Game: {game}", "当前游戏：{game}", "目前遊戲：{game}", "検出中ゲーム: {game}",
    }
    game_live_named(game: &str) {
        "Live · {game}", "运行中 · {game}", "執行中 · {game}", "実行中 · {game}",
    }

    // --- Updates ---
    update_up_to_date(version: &str) {
        "You have the latest version ({version})", "已是最新版本（{version}）",
        "已是最新版本（{version}）", "最新バージョンです（{version}）",
    }
    update_available(version: &str) {
        "Version {version} is available", "新版本 {version} 可用", "有新版本 {version}",
        "バージョン {version} が利用できます",
    }
    update_available_toast(version: &str) {
        "Version {version} is available — see Settings › About",
        "新版本 {version} 可用 — 请前往「设置 › 关于」",
        "有新版本 {version} — 請前往「設定 › 關於」",
        "バージョン {version} が利用できます — 「設定 › 情報」へ",
    }
    update_downloading(percent: u64) {
        "Downloading… {percent}%", "正在下载… {percent}%", "正在下載… {percent}%",
        "ダウンロード中… {percent}%",
    }
    update_failed(err: &dyn Display) {
        "Update failed: {err}", "更新失败：{err}", "更新失敗：{err}", "更新に失敗: {err}",
    }

    // --- Settings ---
    msg_open_folder_failed(err: &dyn Display) {
        "Open folder failed: {err}", "打开文件夹失败：{err}", "開啟資料夾失敗：{err}",
        "フォルダを開けませんでした: {err}",
    }
    msg_autostart_error(err: &dyn Display) {
        "Autostart error: {err}", "设置开机自启失败：{err}", "設定開機自動啟動失敗：{err}",
        "自動起動の設定に失敗: {err}",
    }
    msg_icon_failed(err: &dyn Display) {
        "Tray icon update failed: {err}", "更新托盘图标失败：{err}", "更新系統匣圖示失敗：{err}",
        "トレイアイコンの更新に失敗: {err}",
    }
}

impl Language {
    /// Short display label for a hardware EQ preset index (buttons, toasts, rule chips).
    pub fn preset_short_name(self, index: u8) -> &'static str {
        match self {
            Self::En => crate::state::preset_short_name(index),
            Self::ZhHans => match index {
                0 => "默认",
                1 => "音乐",
                2 => "3A 影院",
                3 => "FPS 1",
                4 => "FPS 2",
                7 => "自定义 PEQ",
                _ => "自定义",
            },
            Self::ZhHant => match index {
                0 => "預設調音",
                1 => "音樂",
                2 => "3A 劇院",
                3 => "FPS 1",
                4 => "FPS 2",
                7 => "自訂 PEQ",
                _ => "自訂",
            },
            Self::Ja => match index {
                0 => "デフォルト",
                1 => "音楽",
                2 => "AAA シネマ",
                3 => "FPS 1",
                4 => "FPS 2",
                7 => "カスタム PEQ",
                _ => "カスタム",
            },
        }
    }

    /// Localizes the stored English `source` of a preset; unknown sources are shown unchanged.
    pub fn preset_source_label(self, source: &str) -> &str {
        let s = self.strings();
        match source {
            "User Shared" => s.community_src_shared,
            "Official" => s.community_src_official,
            "Community" => s.nav_community,
            "Custom" => s.nav_peq,
            other => other,
        }
    }

    /// Appends the pre-gain that was applied automatically, e.g. `… (Pre-Gain -4.0 dB)`.
    pub fn with_auto_pre_gain(self, msg: String, pre_gain_db: Option<f32>) -> String {
        let Some(db) = pre_gain_db else {
            return msg;
        };
        match self {
            Self::En => format!("{msg} (Auto Pre-Gain {db:.1} dB)"),
            Self::ZhHans => format!("{msg}（自动前级增益 {db:.1} dB）"),
            Self::ZhHant => format!("{msg}（自動前級增益 {db:.1} dB）"),
            Self::Ja => format!("{msg}（自動プリゲイン {db:.1} dB）"),
        }
    }

    /// Confirm-button label that names exactly how many rules will be deleted.
    pub fn game_confirm_clear(self, count: usize) -> String {
        match self {
            Self::En if count == 1 => "Clear 1 rule".to_string(),
            Self::En => format!("Clear all {count} rules"),
            Self::ZhHans => format!("清空 {count} 条规则"),
            Self::ZhHant => format!("清除 {count} 條規則"),
            Self::Ja => format!("{count} 件のルールを削除"),
        }
    }

    /// Explains a device error; the common "nothing plugged in" case is fully localized and
    /// low-level driver details are passed through for troubleshooting.
    pub fn describe_error(self, err: &HidError) -> String {
        match err {
            HidError::DeviceNotFound(_) => self.strings().toast_no_device.to_string(),
            other => other.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_names_are_localized_for_every_hardware_slot() {
        for index in [0, 1, 2, 7] {
            let en = Language::En.preset_short_name(index);
            for lang in [Language::ZhHans, Language::ZhHant, Language::Ja] {
                assert_ne!(lang.preset_short_name(index), en, "{lang:?} slot {index}");
            }
        }
        assert_eq!(
            Language::ZhHant.msg_preset_saved(Language::ZhHant.preset_short_name(0)),
            "預設已儲存：預設調音"
        );
    }

    #[test]
    fn auto_pre_gain_suffix_is_only_added_when_applied() {
        let msg = Language::ZhHant.msg_flashed("CS2");
        assert_eq!(
            Language::ZhHant.with_auto_pre_gain(msg.clone(), Some(-4.0)),
            "已寫入「CS2」（自動前級增益 -4.0 dB）"
        );
        assert_eq!(Language::ZhHant.with_auto_pre_gain(msg.clone(), None), msg);
    }

    #[test]
    fn clear_confirmation_names_the_rule_count() {
        assert_eq!(Language::En.game_confirm_clear(1), "Clear 1 rule");
        assert_eq!(Language::En.game_confirm_clear(3), "Clear all 3 rules");
        for lang in Language::ALL {
            assert!(lang.game_confirm_clear(12).contains("12"));
        }
    }

    #[test]
    fn missing_device_error_is_localized_and_details_are_kept() {
        let missing = HidError::DeviceNotFound("No Moondrop device connected".into());
        assert_eq!(
            Language::ZhHant.describe_error(&missing),
            "未偵測到 MOONDROP USB 裝置"
        );
        let icon = HidError::InvalidIcon("bad size".into());
        assert!(Language::ZhHant.describe_error(&icon).contains("bad size"));
    }

    #[test]
    fn unknown_preset_sources_are_shown_unchanged() {
        assert_eq!(
            Language::ZhHant.preset_source_label("User Shared"),
            "玩家分享"
        );
        assert_eq!(Language::ZhHant.preset_source_label("某論壇"), "某論壇");
    }
}
