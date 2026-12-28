//! ライブラリフォルダ（インポートしたフォルダ）の一覧・削除・場所の付け替え・再スキャンと、
//! 読み込まないフォルダ（除外）のコマンド

use super::import::create_track_from_file;
use super::notify_library_changed;
use super::{pick_folder, run_blocking};
use crate::cancel_scope::{CancelFlag, is_cancelled};
use crate::error::{AppError, AppResult};
use crate::events::LibraryScanProgress;
use crate::library::{modified_at_of, scan_directory, to_count};
use crate::library_folder::{
    DiskFile, ExclusionRecord, FolderExclusion, FolderRecord, LibraryFolder, LibraryFolderList,
    RescanPlan, RescanResult, add_exclusion, delete_exclusion, excluded_path, find_all_folders,
    find_exclusion, find_exclusions, find_folder, folders_overlap, normalize_folder_path,
    plan_rescan, relative_to_folder, relocate_folder, scan_exclusions, track_path_prefix,
};
use crate::library_sync::LibrarySync;
use crate::models::Track;
use crate::settings::Language;
use crate::state::AppState;
use crate::track_relink::MissingTrackIndex;
use crate::validation::validate_track_id;
use rusqlite::Connection;
use serde::Serialize;
use specta::Type;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_specta::Event;

/// 1回のトランザクションで書き込むトラック数（インポートと同じ）
const BATCH_SIZE: usize = 50;

/// ライブラリフォルダIDをバリデーション（UUID形式）
fn validate_folder_id(id: &str) -> AppResult<()> {
    validate_track_id(id)
        .map_err(|_| AppError::Validation("不正なライブラリフォルダID形式です".to_string()))
}

/// 読み込まないフォルダのIDをバリデーション（UUID形式）
fn validate_exclusion_id(id: &str) -> AppResult<()> {
    validate_track_id(id)
        .map_err(|_| AppError::Validation("不正な読み込まないフォルダのID形式です".to_string()))
}

/// ライブラリフォルダの一覧を取得
///
/// フォルダの存在確認は、外れたネットワークドライブなどで時間がかかることがあるため、
/// ブロッキング処理用スレッドで行う。
#[tauri::command]
pub async fn get_library_folders(app_handle: AppHandle) -> AppResult<LibraryFolderList> {
    run_blocking(move || list_folders(app_handle.state::<AppState>().inner())).await
}

/// `get_library_folders`の本体（同期処理）
fn list_folders(state: &AppState) -> AppResult<LibraryFolderList> {
    let (records, counts, exclusions, total, missing_track_count) = state.with_db(|db| {
        let records = find_all_folders(db)?;
        let counts = records
            .iter()
            .map(|f| crate::repository::count_tracks_under(db, &track_path_prefix(&f.path)))
            .collect::<AppResult<Vec<_>>>()?;
        let exclusions = records
            .iter()
            .map(|f| {
                find_exclusions(db, &f.id)?
                    .into_iter()
                    .map(|exclusion| to_folder_exclusion(db, &f.path, exclusion))
                    .collect::<AppResult<Vec<_>>>()
            })
            .collect::<AppResult<Vec<_>>>()?;
        let total = crate::repository::count_all_tracks(db)?;
        let missing = crate::repository::count_missing_tracks(db)?;
        Ok((records, counts, exclusions, total, missing))
    })?;

    // フォルダの存在確認はファイルシステムへのアクセスのため、DBロックの外で行う
    let network_mounts = crate::library_folder::network_mount_points();
    let folders: Vec<LibraryFolder> = records
        .into_iter()
        .zip(counts.iter())
        .zip(exclusions)
        .map(|((record, &track_count), exclusions)| LibraryFolder {
            exists: Path::new(&record.path).is_dir(),
            is_network: network_mounts
                .iter()
                .any(|mount| Path::new(&record.path).starts_with(mount)),
            id: record.id,
            path: record.path,
            track_count,
            added_at: record.added_at,
            last_scanned_at: record.last_scanned_at,
            exclusions,
            is_music_folder: record.is_music_folder,
        })
        .collect();

    // フォルダ同士は入れ子にしないため、各フォルダのトラック数の合計は重複しない
    let registered: u32 = counts.iter().sum();
    let outside_music_folder_track_count = folders
        .iter()
        .find(|folder| folder.is_music_folder)
        .map(|music_folder| total.saturating_sub(music_folder.track_count));
    Ok(LibraryFolderList {
        folders,
        unregistered_track_count: total.saturating_sub(registered),
        missing_track_count,
        outside_music_folder_track_count,
    })
}

/// ライブラリフォルダの記録を削除する
///
/// `remove_tracks`がtrueなら、フォルダ内のトラックもライブラリから外す（ファイルは消さない）。
/// 外したトラック数を返す。音楽フォルダのライブラリフォルダは、削除できない（`VALIDATION`。音楽フォルダを
/// ない状態にしない。ほかのフォルダに変えるには、設定の音楽フォルダを変える。ADR-139）。
#[tauri::command]
pub async fn remove_library_folder(
    folder_id: String,
    remove_tracks: bool,
    app_handle: AppHandle,
) -> AppResult<u32> {
    validate_folder_id(&folder_id)?;

    // 再スキャン（自動のものを含む）が終わるのを待ち、監視の更新もするため、ブロッキング処理用スレッドで行う
    run_blocking(move || remove_folder_blocking(&folder_id, remove_tracks, &app_handle)).await
}

/// `remove_library_folder`の本体（同期処理）
fn remove_folder_blocking(
    folder_id: &str,
    remove_tracks: bool,
    app_handle: &AppHandle,
) -> AppResult<u32> {
    let state = app_handle.state::<AppState>();
    let removed = {
        // 同じフォルダの再スキャンの途中で消すと、再スキャンが曲を書き戻してしまうため、終わるまで待つ
        let _scan = state.lock_library_scan();
        remove_folder(state.inner(), folder_id, remove_tracks)?
    };

    // 削除したフォルダは監視しない
    app_handle
        .state::<LibrarySync>()
        .refresh_watches(app_handle);

    if removed > 0 {
        notify_library_changed(app_handle);
    }
    Ok(removed)
}

/// ライブラリフォルダの記録を削除する（`remove_folder_blocking`のDBの処理。呼び出し側がスキャンのロックを持つ）
///
/// 音楽フォルダのライブラリフォルダは、削除しない（`VALIDATION`）。
/// @returns ライブラリから外した曲の数
fn remove_folder(state: &AppState, folder_id: &str, remove_tracks: bool) -> AppResult<u32> {
    state.with_transaction(|tx| {
        let folder = find_folder(tx, folder_id)?;
        if folder.is_music_folder {
            return Err(AppError::Validation(
                crate::error::reason::MUSIC_FOLDER_NOT_REMOVABLE.to_string(),
            ));
        }
        let removed = if remove_tracks {
            crate::repository::delete_tracks_under(tx, &track_path_prefix(&folder.path))?
        } else {
            0
        };
        crate::library_folder::delete_folder(tx, &folder.id)?;
        to_count(removed)
    })
}

/// ライブラリフォルダの付け替え先を選んだ結果（ADR-072）
#[derive(Debug, PartialEq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FolderRelocation {
    /// 付け替えられる（選んだ場所を預かる。付け替えるなら`relocate_library_folder`、やめるなら
    /// `cancel_library_folder_relocation`）
    Ready {
        path: String,
        /// フォルダの中の曲の数
        #[serde(rename = "trackCount")]
        track_count: u32,
        /// 新しい場所に、ファイルが見つかった曲の数
        #[serde(rename = "foundCount")]
        found_count: u32,
    },
    /// 今の場所と重なるフォルダ（同じフォルダ・中のフォルダ・外側のフォルダ）を選んだ
    OverlapsCurrent { path: String },
    /// ほかのライブラリフォルダと重なるフォルダを選んだ（フォルダは入れ子にしない）
    OverlapsLibraryFolder {
        path: String,
        #[serde(rename = "libraryFolderPath")]
        library_folder_path: String,
    },
    /// 転送先デバイスのフォルダと重なるフォルダを選んだ（デバイスへコピーした曲を取り込まないため）
    OverlapsDevice {
        path: String,
        #[serde(rename = "deviceName")]
        device_name: String,
    },
    /// 付け替えると、ライブラリにあるほかの曲と同じ場所になる曲がある（フォルダの外から取り込んだ曲など）
    Conflicts {
        path: String,
        #[serde(rename = "conflictCount")]
        conflict_count: u32,
    },
}

/// ライブラリフォルダを付け替えた結果
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RelocationResult {
    /// 新しい場所
    pub path: String,
    /// パスを付け替えた曲の数
    pub relocated_count: u32,
    /// 付け替えた後の再スキャンの結果（新しい場所が見つからず、再スキャンしなかった場合はnull）
    pub rescan: Option<RescanResult>,
}

crate::held::held_state! {
    /// 付け替え先を選んでから、付け替えるかを決めるまで預かっている場所（Tauriの管理状態。多くても1つ）
    ///
    /// 付け替えるコマンドは、WebViewから場所を受け取らない（ADR-065）。
    pub struct PendingRelocation(HeldRelocation);
}

/// 預かっている付け替え先
pub struct HeldRelocation {
    folder_id: String,
    path: String,
}

/// ライブラリフォルダの付け替え先を選ぶダイアログを開き、付け替えられるかと、見つかる曲の数を返す
///
/// ダイアログはRust側で、呼び出したウィンドウの上に、今の場所の外側（見つからなければ、見つかる
/// 一番近い外側のフォルダ）を開いた状態で出す。付け替えられる場所なら預かり（`Ready`）、付け替える
/// かは画面で確かめてから`relocate_library_folder`で行う。フォルダが今も見つかるかは問わない
/// （同じ曲を別のドライブへ写した場合なども付け替えられる）。
///
/// @returns 付け替え先を選んだ結果（選ばずに閉じた場合はnull）
#[tauri::command]
pub async fn plan_library_folder_relocation(
    folder_id: String,
    window: WebviewWindow,
    app_handle: AppHandle,
) -> AppResult<Option<FolderRelocation>> {
    validate_folder_id(&folder_id)?;

    run_blocking(move || {
        let state = app_handle.state::<AppState>();
        let pending = app_handle.state::<PendingRelocation>();
        // 前に選んだ場所は手放す（選び直した場所だけを付け替える）
        pending.take();
        let folder = state.with_db(|db| find_folder(db, &folder_id))?;

        let title = match crate::menu::current_language(&app_handle) {
            Language::Ja => "ライブラリフォルダの新しい場所を選択",
            Language::En => "Select the New Location of the Library Folder",
        };
        let mut dialog = app_handle
            .dialog()
            .file()
            .set_parent(&window)
            .set_title(title);
        if let Some(directory) = Path::new(&folder.path)
            .ancestors()
            .skip(1)
            .find(|path| path.is_dir())
        {
            dialog = dialog.set_directory(directory);
        }
        let Some(selected) = pick_folder(dialog)? else {
            return Ok(None);
        };

        let relocation = check_relocation(state.inner(), &folder, &selected)?;
        if let FolderRelocation::Ready { path, .. } = &relocation {
            pending.hold(HeldRelocation {
                folder_id: folder.id,
                path: path.clone(),
            });
        }
        Ok(Some(relocation))
    })
    .await
}

/// 預かっている付け替え先（`plan_library_folder_relocation`で選んだ場所）へ、ライブラリフォルダを付け替える
///
/// 中の曲のパスの先頭を1つのトランザクションで書き換え（曲のID・お気に入り・再生回数・プレイリストへの
/// 登録・読み込まないフォルダ・音楽フォルダの印を保つ）、新しい場所を再スキャンする（`LibraryScanProgress`を
/// 送る。新しい場所に見つからなかった曲は、移動・改名の先のファイルに結び付けるか、見つからない曲になる）。
/// 預かっている場所がない（別のフォルダの場所を含む）場合は`NOT_FOUND`、選んだ後にほかのフォルダの登録などで
/// 付け替えられなくなった場合は`VALIDATION`。
#[tauri::command]
pub async fn relocate_library_folder(
    folder_id: String,
    app_handle: AppHandle,
) -> AppResult<RelocationResult> {
    validate_folder_id(&folder_id)?;

    run_blocking(move || {
        let held = app_handle
            .state::<PendingRelocation>()
            .take()
            .filter(|held| held.folder_id == folder_id)
            .ok_or_else(|| AppError::NotFound("付け替える場所が選ばれていません".to_string()))?;
        let state = app_handle.state::<AppState>();
        let relocated_count = {
            // 再スキャンの途中で付け替えると、再スキャンが前の場所の曲を書き込むため、終わるまで待つ
            let _scan = state.lock_library_scan();
            relocate_folder_paths(state.inner(), &folder_id, &held.path)?
        };
        log::info!(
            "Relocated library folder: {} tracks={}",
            held.path,
            relocated_count
        );

        // 新しい場所を監視し、曲のパスが変わったことを知らせる（再スキャンで変更がなくても知らせる）
        state.clear_album_art_cache();
        app_handle
            .state::<LibrarySync>()
            .refresh_watches(&app_handle);
        notify_library_changed(&app_handle);

        let rescan = if Path::new(&held.path).is_dir() {
            Some(rescan_folder(&folder_id, state.inner(), &app_handle, true)?)
        } else {
            None
        };
        Ok(RelocationResult {
            path: held.path,
            relocated_count,
            rescan,
        })
    })
    .await
}

/// 預かっている付け替え先を手放す（預かっていなければ、何もしない）
#[tauri::command]
pub fn cancel_library_folder_relocation(
    pending: tauri::State<'_, PendingRelocation>,
) -> AppResult<()> {
    pending.take();
    Ok(())
}

/// 付け替え先を確かめ、付け替えられるなら、新しい場所でファイルが見つかる曲を数える
///
/// ファイルの有無はDBのロックの外で確かめる。
fn check_relocation(
    state: &AppState,
    folder: &FolderRecord,
    selected: &Path,
) -> AppResult<FolderRelocation> {
    let path = relocation_path(selected)?;
    if let Some(blocked) = relocation_blocker(state, folder, &path)? {
        return Ok(blocked);
    }

    let from_prefix = track_path_prefix(&folder.path);
    let to_prefix = track_path_prefix(&path);
    let tracks =
        state.with_db(|db| crate::repository::find_track_file_states_under(db, &from_prefix))?;
    let found = tracks
        .iter()
        .filter_map(|track| track.file_path.strip_prefix(&from_prefix))
        .filter(|relative| Path::new(&format!("{to_prefix}{relative}")).is_file())
        .count();
    Ok(FolderRelocation::Ready {
        path,
        track_count: to_count(tracks.len())?,
        found_count: to_count(found)?,
    })
}

/// 付け替え先のパス（記録用の形。扱えない文字を含むパスは`VALIDATION`）
fn relocation_path(selected: &Path) -> AppResult<String> {
    selected.to_str().map(normalize_folder_path).ok_or_else(|| {
        AppError::Validation("フォルダのパスに扱えない文字が含まれています".to_string())
    })
}

/// 付け替えられない場所なら、その理由（付け替えられる場所ならNone）
///
/// フォルダの重なりはファイルシステムを読む（リンクを解決する）ため、DBのロックの外で比べる。
fn relocation_blocker(
    state: &AppState,
    folder: &FolderRecord,
    path: &str,
) -> AppResult<Option<FolderRelocation>> {
    let (folders, devices, conflicts) = state.with_db(|db| {
        Ok((
            find_all_folders(db)?,
            crate::device::find_all_devices(db)?,
            crate::repository::count_track_path_conflicts(
                db,
                &track_path_prefix(&folder.path),
                &track_path_prefix(path),
            )?,
        ))
    })?;
    let target = Path::new(path);
    let path = path.to_string();

    if folders_overlap(target, Path::new(&folder.path)) {
        return Ok(Some(FolderRelocation::OverlapsCurrent { path }));
    }
    if let Some(other) = folders
        .iter()
        .find(|other| other.id != folder.id && folders_overlap(target, Path::new(&other.path)))
    {
        return Ok(Some(FolderRelocation::OverlapsLibraryFolder {
            path,
            library_folder_path: other.path.clone(),
        }));
    }
    if let Some(device) = devices
        .iter()
        .find(|device| folders_overlap(target, Path::new(&device.path)))
    {
        return Ok(Some(FolderRelocation::OverlapsDevice {
            path,
            device_name: device.name.clone(),
        }));
    }
    if conflicts > 0 {
        return Ok(Some(FolderRelocation::Conflicts {
            path,
            conflict_count: conflicts,
        }));
    }
    Ok(None)
}

/// ライブラリフォルダを付け替える（同期処理。呼び出し側が`AppState::lock_library_scan`を取る）
///
/// 選んだ後にほかのフォルダの登録などで付け替えられなくなった場合は`VALIDATION`。
/// @returns 付け替えた曲の数
fn relocate_folder_paths(state: &AppState, folder_id: &str, path: &str) -> AppResult<u32> {
    let folder = state.with_db(|db| find_folder(db, folder_id))?;
    if relocation_blocker(state, &folder, path)?.is_some() {
        return Err(AppError::Validation(
            "選んだ場所には付け替えられなくなりました。もう一度選んでください".to_string(),
        ));
    }
    to_count(state.with_db(|db| relocate_folder(db, folder_id, path))?)
}

/// 読み込まないフォルダの中にある、ライブラリの曲のパスに共通する接頭辞
fn exclusion_track_prefix(folder_path: &str, exclusion: &ExclusionRecord) -> AppResult<String> {
    let excluded = excluded_path(folder_path, &exclusion.path);
    let excluded = excluded.to_str().ok_or_else(|| {
        AppError::Validation("読み込まないフォルダのパスを扱えません".to_string())
    })?;
    Ok(track_path_prefix(excluded))
}

/// 記録している読み込まないフォルダを、一覧表示用にする（中にある曲を数える）
fn to_folder_exclusion(
    db: &Connection,
    folder_path: &str,
    exclusion: ExclusionRecord,
) -> AppResult<FolderExclusion> {
    let track_count = crate::repository::count_tracks_under(
        db,
        &exclusion_track_prefix(folder_path, &exclusion)?,
    )?;
    Ok(FolderExclusion {
        id: exclusion.id,
        path: exclusion.path,
        track_count,
    })
}

/// 読み込まないフォルダを選ぶダイアログを開き、ライブラリフォルダの除外の一覧へ足す
///
/// ダイアログはRust側で、ライブラリフォルダを開いた状態で出す（WebViewからパスを受け取らない）。
/// 足せるのは、ライブラリフォルダの中のフォルダだけ。中の曲はライブラリに残す（外すかは、
/// 利用者が選び、`remove_excluded_tracks`で外す）。
///
/// @returns 足した除外（中にある曲の数を含む。選ばずに閉じた場合はnull）
#[tauri::command]
pub async fn add_library_folder_exclusion(
    folder_id: String,
    window: WebviewWindow,
    app_handle: AppHandle,
) -> AppResult<Option<FolderExclusion>> {
    validate_folder_id(&folder_id)?;

    run_blocking(move || {
        let state = app_handle.state::<AppState>();
        let folder = state.with_db(|db| find_folder(db, &folder_id))?;
        if !Path::new(&folder.path).is_dir() {
            return Err(AppError::NotFound(format!(
                "フォルダが見つかりません: {}（外付けドライブなどが接続されているか確認してください）",
                folder.path
            )));
        }

        let title = match crate::menu::current_language(&app_handle) {
            Language::Ja => "読み込まないフォルダを選択",
            Language::En => "Select a Folder to Exclude",
        };
        let dialog = app_handle
            .dialog()
            .file()
            .set_parent(&window)
            .set_title(title)
            .set_directory(&folder.path);
        let Some(selected) = pick_folder(dialog)? else {
            return Ok(None);
        };
        let relative = relative_to_folder(&folder.path, &selected)?;

        // 再スキャンの途中で足すと、その再スキャンが除外の前の内容で曲を書き込むため、終わるまで待つ
        let _scan = state.lock_library_scan();
        let exclusion = state.with_db(|db| {
            let added = add_exclusion(db, &folder.id, &relative)?;
            to_folder_exclusion(db, &folder.path, added)
        })?;
        Ok(Some(exclusion))
    })
    .await
}

/// 読み込まないフォルダの中にある曲を、ライブラリから外す（ファイルは消さない）
///
/// 外したトラック数を返す。
#[tauri::command]
pub async fn remove_excluded_tracks(exclusion_id: String, app_handle: AppHandle) -> AppResult<u32> {
    validate_exclusion_id(&exclusion_id)?;

    run_blocking(move || {
        let state = app_handle.state::<AppState>();
        let removed = {
            let _scan = state.lock_library_scan();
            state.with_db(|db| {
                let exclusion = find_exclusion(db, &exclusion_id)?;
                let folder = find_folder(db, &exclusion.folder_id)?;
                let prefix = exclusion_track_prefix(&folder.path, &exclusion)?;
                to_count(crate::repository::delete_tracks_under(db, &prefix)?)
            })?
        };
        if removed > 0 {
            notify_library_changed(&app_handle);
        }
        Ok(removed)
    })
    .await
}

/// 読み込まないフォルダを除外の一覧から外し、ライブラリフォルダを再スキャンする
///
/// 除外していたフォルダの曲を読み込み、除外の前から登録されていた曲も、再び比べる対象にする。
/// 再スキャンは`rescan_library_folder`と同じ（`LibraryScanProgress`を送る）。
///
/// @returns 再スキャンの結果（フォルダが見つからない場合は、再スキャンせずにnull）
#[tauri::command]
pub async fn remove_library_folder_exclusion(
    exclusion_id: String,
    app_handle: AppHandle,
) -> AppResult<Option<RescanResult>> {
    validate_exclusion_id(&exclusion_id)?;

    run_blocking(move || {
        let state = app_handle.state::<AppState>();
        let folder = state.with_db(|db| {
            let exclusion = find_exclusion(db, &exclusion_id)?;
            delete_exclusion(db, &exclusion.id)?;
            find_folder(db, &exclusion.folder_id)
        })?;
        if !Path::new(&folder.path).is_dir() {
            return Ok(None);
        }
        rescan_folder(&folder.id, state.inner(), &app_handle, true).map(Some)
    })
    .await
}

/// 見つからない曲（ファイルが見つからなくなったトラック）を、すべてライブラリから外す
///
/// 外したトラック数を返す。ファイルには触れない。
#[tauri::command]
pub async fn remove_missing_tracks(app_handle: AppHandle) -> AppResult<u32> {
    run_blocking(move || {
        let state = app_handle.state::<AppState>();
        let removed = {
            // 再スキャンの途中（見つからない曲にしてから、移動・改名の先のファイルに結び付けるまでの間）に
            // 外さないよう、終わるまで待つ
            let _scan = state.lock_library_scan();
            let removed = state.with_db(|db| crate::repository::delete_missing_tracks(db))?;
            to_count(removed)?
        };
        if removed > 0 {
            notify_library_changed(&app_handle);
        }
        Ok(removed)
    })
    .await
}

/// ライブラリフォルダを再スキャンし、追加・移動・削除・変更されたファイルをライブラリに反映する
///
/// フォルダが見つからない場合はエラーにする（トラックは見つからない曲にしない）。
#[tauri::command]
pub async fn rescan_library_folder(
    folder_id: String,
    app_handle: AppHandle,
) -> AppResult<RescanResult> {
    validate_folder_id(&folder_id)?;

    run_blocking(move || {
        let state = app_handle.state::<AppState>();
        // 設定の画面から始めた再スキャンは、`cancel_library_rescan`で中止できる
        let _cancel = app_handle.state::<RescanCancel>().0.begin();
        rescan_folder(&folder_id, state.inner(), &app_handle, true)
    })
    .await
}

/// 設定の画面から始めた再スキャンの中止（Tauriの管理状態）
///
/// 中止の印は、その再スキャンを実行しているスレッドにだけ見せる（`cancel_scope`）。自動の再スキャン
/// （起動時・定期・監視）と、場所の付け替え・読み込まないフォルダを外した後の再スキャンは、止めない。
#[derive(Default)]
pub struct RescanCancel(CancelFlag);

/// 実行中の再スキャン（`rescan_library_folder`・`rescan_outside_tracks`）を中止する
///
/// 次のファイルの前で止まる（それまでに読み込んだ曲は残る）。結果の`cancelled`がtrueになり、スキャンの
/// 日時は記録しない（残りは、次の再スキャンで読み込む）。実行中でなければ、何もしない。
#[tauri::command]
pub fn cancel_library_rescan(cancel: tauri::State<'_, RescanCancel>) -> AppResult<()> {
    cancel.0.request();
    Ok(())
}

/// どのライブラリフォルダにも属さない曲のファイルを確かめ、変更をライブラリに反映する（ADR-084）
///
/// 登録済みの曲だけを確かめる（そのフォルダの新しいファイルは追加しない）。消えたファイルの曲は
/// 見つからない曲にし、変わったファイルは読み直す。曲のフォルダが見つからない曲は、そのままにする。
#[tauri::command]
pub async fn rescan_outside_tracks(app_handle: AppHandle) -> AppResult<RescanResult> {
    run_blocking(move || {
        let state = app_handle.state::<AppState>();
        let _cancel = app_handle.state::<RescanCancel>().0.begin();
        rescan_outside(state.inner(), &app_handle)
    })
    .await
}

/// `rescan_outside_tracks`の本体（同期処理。自動の再スキャンも使う）
pub(crate) fn rescan_outside(state: &AppState, app_handle: &AppHandle) -> AppResult<RescanResult> {
    let _scan = state.lock_library_scan();
    let (tracks, folders) = state.with_db(|db| {
        let folders = find_all_folders(db)?;
        let tracks = crate::library_folder::outside_tracks(
            crate::repository::find_all_track_file_states(db)?,
            &folders,
        );
        Ok((tracks, folders))
    })?;
    if tracks.is_empty() {
        return Ok(RescanResult::default());
    }
    // ファイルの状態の確認は、DBロックの外で行う
    let plan = crate::library_folder::plan_outside_rescan(
        tracks,
        crate::library_folder::outside_file_state,
    );

    let mut result = RescanResult::default();
    let outcome = record_file_states(state, &plan, &mut result)
        .and_then(|newly_missing| {
            read_and_write_tracks(&plan, state, None, newly_missing, &mut result)
        })
        .map(|_| ());
    // フォルダの画像・歌詞ファイルの印を、今のフォルダの中身に合わせる（ADR-192）
    let prefixes: Vec<String> = folders
        .iter()
        .map(|folder| track_path_prefix(&folder.path))
        .collect();
    let sidecar_changes = refresh_sidecars(state, outcome.is_ok() && !result.cancelled, |path| {
        !prefixes
            .iter()
            .any(|prefix| path.starts_with(prefix.as_str()))
    });
    if result.updated_count > 0
        || result.missing_count > 0
        || result.restored_count > 0
        || !plan.to_record_modified_at.is_empty()
    {
        log::info!(
            "Rescanned tracks outside library folders: updated={}, missing={}, restored={}, errors={}",
            result.updated_count,
            result.missing_count,
            result.restored_count,
            result.error_count
        );
    }
    if result.updated_count > 0 || result.restored_count > 0 || sidecar_changes > 0 {
        state.clear_album_art_cache();
    }
    if result.updated_count > 0
        || result.missing_count > 0
        || result.restored_count > 0
        || sidecar_changes > 0
    {
        notify_library_changed(app_handle);
    }
    outcome.map(|()| result)
}

/// 再スキャンの最後に、フォルダの画像・歌詞ファイルの印を、今のフォルダの中身に合わせる（ADR-192）
///
/// 曲のファイルが変わらなくても、画像・歌詞ファイルは増えたり消えたりするため、対象の曲（`applies`に
/// 曲の場所を渡す）をすべて確かめる。途中でやめた再スキャン（`completed`がfalse）では、読み込んだ曲の分
/// だけにする。失敗しても、曲の再スキャンは済んでいるため、ログに残すだけにする。
/// @returns 印を書き換えた曲の数
fn refresh_sidecars(state: &AppState, completed: bool, applies: impl Fn(&str) -> bool) -> usize {
    if !completed {
        crate::sidecar::refresh_unchecked(state);
        return 0;
    }
    crate::sidecar::refresh(state, |track| applies(&track.file_path)).unwrap_or_else(|e| {
        log::warn!("Failed to check folder images and lyrics files: {}", e);
        0
    })
}

/// 走査で見つけたファイルの、大きさと更新日時（取得できなければNone）
///
/// CUEシートの曲（仮のパス）は、CUEシートと音声ファイルの状態（`cue::file_state`。ADR-123）。
pub(crate) fn disk_file_of(path: &Path) -> Option<DiskFile> {
    let path_str = path.to_str()?.to_string();
    if crate::cue::is_virtual(&path_str) {
        let state = crate::cue::file_state(&path_str);
        return Some(DiskFile {
            size: state.map(|(size, _)| size),
            modified_at: state.and_then(|(_, modified_at)| modified_at),
            path: path_str,
        });
    }
    let metadata = fs::metadata(path).ok();
    Some(DiskFile {
        size: metadata.as_ref().map(|m| m.len() as i64),
        modified_at: metadata.as_ref().and_then(modified_at_of),
        path: path_str,
    })
}

/// ライブラリフォルダを再スキャンする（同期処理。`rescan_library_folder`と自動の再スキャンが使う）
///
/// 他のインポート・再スキャンが終わるまで待ってから始める。
/// `report_progress`がtrueなら`LibraryScanProgress`を送る（設定ウィンドウの手動の再スキャン用）。
pub(crate) fn rescan_folder(
    folder_id: &str,
    state: &AppState,
    app_handle: &AppHandle,
    report_progress: bool,
) -> AppResult<RescanResult> {
    let _scan = state.lock_library_scan();
    // ほかの処理が終わるのを待っている間に中止された場合は、何もしない
    if is_cancelled() {
        return Ok(RescanResult {
            cancelled: true,
            ..RescanResult::default()
        });
    }
    let folder = state.with_db(|db| find_folder(db, folder_id))?;
    let folder_path = Path::new(&folder.path);
    if !folder_path.is_dir() {
        return Err(AppError::NotFound(format!(
            "フォルダが見つかりません: {}（外付けドライブなどが接続されているか確認してください）",
            folder.path
        )));
    }

    // 1. ディスク上のファイルとライブラリのトラックを比べる（ファイルの走査はロックの外）
    let exclusions = state.with_db(|db| scan_exclusions(db, &folder))?;
    let scanned = scan_directory(folder_path, &exclusions)?;
    let disk_files = scanned
        .audio_files
        .iter()
        .filter_map(|path| disk_file_of(path))
        .collect();
    // 読めなかったフォルダ（権限がないなど）の中のトラックは、比べる対象から外す
    // （ファイルがあるかを確かめられないため、見つからない曲にしない）。読み飛ばす場所
    // （隠しフォルダ・ゴミ箱・パッケージ・読み込まないフォルダ）の中のトラックも、走査していない
    // ため比べず、そのまま残す（外すかは利用者が選ぶ。ADR-062）
    let tracks = state
        .with_db(|db| {
            crate::repository::find_track_file_states_under(db, &track_path_prefix(&folder.path))
        })?
        .into_iter()
        .filter(|track| {
            let path = Path::new(&track.file_path);
            !scanned.is_in_unreadable_dir(path) && !exclusions.skips(folder_path, path)
        })
        .collect();
    let mut plan = plan_rescan(disk_files, tracks);
    // ライブラリから削除した曲は、読み込み直さない（ADR-141。設定の一覧から戻せる）
    let removed = state.with_db(|db| crate::removed_tracks::find_paths(db))?;
    crate::library_folder::skip_removed(&mut plan, &removed);

    let unreadable = scanned.unreadable_dir_errors();
    let mut result = RescanResult {
        missing_skipped: plan.missing_skipped,
        error_count: to_count(unreadable.len())?,
        errors: unreadable,
        ..RescanResult::default()
    };

    // 2. 見つからなくなったトラックを見つからない曲にし、同じ場所に戻ったトラックを元に戻す。
    //    ファイルの読み込みの前に行い、見つからない曲（これまでの分を含む）を、新しく見つかった
    //    ファイルの対応付けの候補にする。途中で失敗しても、見つからない曲は次の再スキャンで対応付けられる
    let progress = report_progress.then_some(app_handle);
    let outcome = record_file_states(state, &plan, &mut result)
        // 3. 追加・変更のあったファイルを読み込み、バッチごとに書き込む
        .and_then(|newly_missing| {
            read_and_write_tracks(&plan, state, progress, newly_missing, &mut result)
        })
        // 4. スキャン日時を記録する（途中で失敗した・中止した場合は記録しない）
        .and_then(|cancelled| {
            if cancelled {
                return Ok(());
            }
            state.with_db(|db| crate::library_folder::mark_scanned(db, &folder.id))
        });
    // 5. フォルダの画像・歌詞ファイルの印を、今のフォルダの中身に合わせる（走査しなかった場所の曲は除く）
    let prefix = track_path_prefix(&folder.path);
    let sidecar_changes = refresh_sidecars(state, outcome.is_ok() && !result.cancelled, |path| {
        path.starts_with(prefix.as_str()) && !exclusions.skips(folder_path, Path::new(path))
    });

    // 失敗した場合も、それまでに書き込んだバッチはライブラリに反映されているため、通知する
    log::info!(
        "Rescanned library folder: {} added={}, updated={}, relinked={}, missing={}, restored={}, errors={}",
        folder.path,
        result.added_count,
        result.updated_count,
        result.relinked_count,
        result.missing_count,
        result.restored_count,
        result.error_count
    );

    if result.updated_count > 0
        || result.relinked_count > 0
        || result.restored_count > 0
        || sidecar_changes > 0
    {
        // 同じトラックのファイルが差し替わった・見つかった・フォルダの画像が増減したため、
        // アルバムアートを読み直させる
        state.clear_album_art_cache();
    }
    if result.added_count > 0
        || result.updated_count > 0
        || result.relinked_count > 0
        || result.missing_count > 0
        || result.restored_count > 0
        || sidecar_changes > 0
    {
        notify_library_changed(app_handle);
    }

    outcome.map(|()| result)
}

/// 更新日時を記録し、見つからなくなったトラックを見つからない曲に、同じ場所に戻ったトラックを元に戻す
///
/// @returns 今回の再スキャンで見つからない曲にしたトラックのID
fn record_file_states(
    state: &AppState,
    plan: &RescanPlan,
    result: &mut RescanResult,
) -> AppResult<HashSet<String>> {
    let (newly_missing, restored) = state.with_transaction(|tx| {
        for (track_id, modified_at) in &plan.to_record_modified_at {
            crate::repository::set_track_file_modified_at(tx, track_id, *modified_at)?;
        }
        let now = crate::datetime::now_rfc3339();
        let mut newly_missing = HashSet::new();
        for track_id in &plan.to_mark_missing {
            if crate::repository::mark_track_missing(tx, track_id, &now)? > 0 {
                newly_missing.insert(track_id.clone());
            }
        }
        let mut restored = 0;
        for track_id in &plan.to_restore {
            restored += crate::repository::restore_missing_track(tx, track_id)?;
        }
        Ok((newly_missing, restored))
    })?;
    result.missing_count = to_count(newly_missing.len())?;
    result.restored_count = to_count(restored)?;
    Ok(newly_missing)
}

/// 読み込んだファイルの書き込み方
enum WriteAction {
    /// 新しいトラックとして追加する
    Insert,
    /// 同じパスのトラックを、読み直した内容で更新する
    Update,
    /// 見つからない曲（このID）を、移動・改名の先のこのファイルに結び付ける
    Relink(String),
}

/// 追加・変更のあったファイルを読み込んでライブラリに書き込む
///
/// ファイルの読み込み（メタデータの抽出）はDBロックの外で行い、ロックはバッチ単位の
/// 書き込みの間だけ保持する（インポートと同じ）。
/// 新しいファイルが、見つからない曲（ほかのライブラリフォルダの分を含む）の移動・改名の先と
/// 判定できた場合は、新しいトラックとして追加せず、その曲に結び付ける。
/// `progress`を渡すと、ファイルごとに`LibraryScanProgress`を送る。
/// `newly_missing`は、今回の再スキャンで見つからない曲にしたトラックのID
/// （結び付けた分を、結果の「見つからない曲にした数」から除くために使う）。
///
/// 中止を頼まれたら（`cancel_library_rescan`。中止できる再スキャンの時だけ）、次のファイルの前で止まる。
/// そこまでに読んだ曲は書き込み、`result.cancelled`をtrueにする。
/// @returns 中止したか
fn read_and_write_tracks(
    plan: &RescanPlan,
    state: &AppState,
    progress: Option<&AppHandle>,
    mut newly_missing: HashSet<String>,
    result: &mut RescanResult,
) -> AppResult<bool> {
    // (ファイル, 新規か)
    let files: Vec<(&DiskFile, bool)> = plan
        .to_add
        .iter()
        .map(|f| (f, true))
        .chain(plan.to_update.iter().map(|f| (f, false)))
        .collect();
    let total = to_count(files.len())?;
    let mut processed: u32 = 0;

    // 新しいファイルがある場合だけ、見つからない曲を対応付けの候補として読み込む
    let mut missing_tracks = if plan.to_add.is_empty() {
        MissingTrackIndex::default()
    } else {
        MissingTrackIndex::new(state.with_db(|db| crate::repository::find_missing_tracks(db))?)
    };

    for chunk in files.chunks(BATCH_SIZE) {
        let mut pending: Vec<(Track, WriteAction, Option<i64>)> = Vec::new();

        for (file, is_new) in chunk {
            if is_cancelled() {
                result.cancelled = true;
                break;
            }
            let path = Path::new(&file.path);
            processed += 1;
            if let Some(app_handle) = progress {
                let event = LibraryScanProgress {
                    current: processed,
                    total,
                    current_file: path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("不明なファイル")
                        .to_string(),
                };
                if let Err(e) = event.emit(app_handle) {
                    log::warn!("Failed to emit rescan progress event: {}", e);
                }
            }

            match create_track_from_file(path) {
                Ok(track) => {
                    let action = if !*is_new {
                        WriteAction::Update
                    } else if let Some(moved) = missing_tracks.take_match(&track, file.modified_at)
                    {
                        WriteAction::Relink(moved.id)
                    } else {
                        WriteAction::Insert
                    };
                    pending.push((track, action, file.modified_at));
                }
                Err(e) => {
                    result.errors.push(format!("{}: {}", file.path, e));
                    result.error_count += 1;
                }
            }
        }

        if pending.is_empty() {
            if result.cancelled {
                break;
            }
            continue;
        }

        state.with_transaction(|tx| {
            for (track, action, modified_at) in &pending {
                let written = match action {
                    WriteAction::Insert => crate::repository::insert_track(tx, track, *modified_at),
                    WriteAction::Update => {
                        crate::repository::update_track_by_file_path(tx, track, *modified_at)
                    }
                    WriteAction::Relink(track_id) => crate::repository::relink_track(
                        tx,
                        track_id,
                        &track.file_path,
                        &track.file_name,
                        *modified_at,
                        track.cue.as_ref(),
                    ),
                };
                match (written, action) {
                    (Ok(()), WriteAction::Insert) => result.added_count += 1,
                    (Ok(()), WriteAction::Update) => result.updated_count += 1,
                    (Ok(()), WriteAction::Relink(track_id)) => {
                        result.relinked_count += 1;
                        // 今回見つからなくなった曲の移動・改名だった（見つからない曲のままではない）
                        if newly_missing.remove(track_id) {
                            result.missing_count = result.missing_count.saturating_sub(1);
                        }
                    }
                    (Err(e), _) => {
                        result.errors.push(format!("{}: {}", track.file_path, e));
                        result.error_count += 1;
                    }
                }
            }
            Ok(())
        })?;
        if result.cancelled {
            break;
        }
    }

    Ok(result.cancelled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library_folder::register_folder;
    use crate::test_support::TempDir;

    fn test_state() -> AppState {
        AppState::new(crate::db::open_in_memory())
    }

    fn path_str(path: &Path) -> String {
        path.to_str().unwrap().to_string()
    }

    /// テスト用の音楽ファイル（タグのない無音のWAV）を作る
    fn write_wav(path: &Path) {
        let data_len: u32 = 1600;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&8000u32.to_le_bytes());
        bytes.extend_from_slice(&16000u32.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.extend(std::iter::repeat_n(0u8, data_len as usize));
        fs::write(path, bytes).unwrap();
    }

    /// 中止を頼まれた再スキャンは、次のファイルを読まずに止まる。中止できる再スキャンの外（自動の
    /// 再スキャンなど）では、中止の印を見ない
    #[test]
    fn test_cancelled_rescan_reads_no_more_files() {
        let dir = TempDir::new();
        let files = [dir.path().join("a.wav"), dir.path().join("b.wav")];
        for file in &files {
            write_wav(file);
        }
        let state = test_state();
        let plan = RescanPlan {
            to_add: files.iter().filter_map(|file| disk_file_of(file)).collect(),
            ..RescanPlan::default()
        };
        let cancel = RescanCancel::default();

        let scope = cancel.0.begin();
        cancel.0.request();
        let mut result = RescanResult::default();
        let cancelled =
            read_and_write_tracks(&plan, &state, None, HashSet::new(), &mut result).unwrap();
        drop(scope);

        assert!(cancelled && result.cancelled);
        assert_eq!(result.added_count, 0);

        // 中止の印が立ったままでも、中止できる再スキャンの外では止まらない
        cancel.0.request();
        let mut result = RescanResult::default();
        let cancelled =
            read_and_write_tracks(&plan, &state, None, HashSet::new(), &mut result).unwrap();
        assert!(!cancelled && !result.cancelled);
        assert_eq!(result.added_count, 2);
    }

    /// 曲を入れる（パスだけ。ファイルは作らない）
    fn insert_tracks(state: &AppState, paths: &[&Path]) {
        state
            .with_db(|db| {
                for (index, path) in paths.iter().enumerate() {
                    let track = crate::models::Track {
                        file_size: 5,
                        ..crate::test_support::track(format!("t{index}"), path)
                    };
                    crate::test_support::insert_track(db, &track);
                }
                Ok(())
            })
            .unwrap();
    }

    /// フォルダを登録する（フォルダは作らない）
    fn register(state: &AppState, folder: &Path) -> FolderRecord {
        state
            .with_db(|db| {
                let id = register_folder(db, &path_str(folder), &[])?.unwrap();
                find_folder(db, &id)
            })
            .unwrap()
    }

    fn check(state: &AppState, folder: &FolderRecord, selected: &Path) -> FolderRelocation {
        check_relocation(state, folder, selected).unwrap()
    }

    /// ファイルを作る（上のフォルダも作る）
    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "audio").unwrap();
    }

    /// 音楽フォルダのライブラリフォルダは削除せず、ほかのフォルダは曲ごと削除できる
    #[test]
    fn test_remove_folder_keeps_the_music_folder() {
        let state = test_state();
        let music = register(&state, Path::new("/home/Music/Muspice"));
        let other = register(&state, Path::new("/Volumes/NAS"));
        state
            .with_db(|db| crate::library_folder::set_music_folder(db, &music.id))
            .unwrap();
        insert_tracks(
            &state,
            &[
                Path::new("/home/Music/Muspice/a.mp3"),
                Path::new("/Volumes/NAS/b.mp3"),
            ],
        );

        let error = remove_folder(&state, &music.id, true).unwrap_err();
        assert!(matches!(error, AppError::Validation(_)));
        let count = |state: &AppState| {
            state
                .with_db(|db| crate::repository::count_all_tracks(db))
                .unwrap()
        };
        assert_eq!(count(&state), 2);
        assert!(state.with_db(|db| find_folder(db, &music.id)).is_ok());

        assert_eq!(remove_folder(&state, &other.id, true).unwrap(), 1);
        assert_eq!(count(&state), 1);
        assert!(state.with_db(|db| find_folder(db, &other.id)).is_err());
    }

    /// 付け替えられる場所なら、中の曲の数と、新しい場所でファイルが見つかった曲の数を返す
    #[test]
    fn test_check_relocation_counts_tracks_found_in_the_new_place() {
        let dir = TempDir::new();
        // 前の場所（外れた外付けドライブなど）は見つからない
        let old = dir.path().join("Old Drive/Music");
        let new = dir.path().join("New Drive/Music");
        let state = test_state();
        let folder = register(&state, &old);
        insert_tracks(
            &state,
            &[
                &old.join("Artist/a.mp3"),
                &old.join("b.flac"),
                &old.join("c.mp3"),
            ],
        );
        touch(&new.join("Artist/a.mp3"));
        touch(&new.join("b.flac"));

        assert_eq!(
            check(&state, &folder, &new),
            FolderRelocation::Ready {
                path: path_str(&new),
                track_count: 3,
                found_count: 2,
            }
        );
    }

    /// 今の場所・ほかのライブラリフォルダ・転送先デバイスのフォルダと重なる場所には付け替えない
    #[test]
    fn test_check_relocation_rejects_overlapping_places() {
        let dir = TempDir::new();
        let current = dir.path().join("Music");
        let other = dir.path().join("Other/Library");
        let device = dir.path().join("SD/MUSIC");
        for folder in [&current, &other, &device] {
            fs::create_dir_all(folder).unwrap();
        }
        let state = test_state();
        let folder = register(&state, &current);
        register(&state, &other);
        state
            .with_db(|db| crate::device::insert_device(db, "d1", "SDカード", &path_str(&device)))
            .unwrap();

        // 今の場所そのもの・中のフォルダ・外側のフォルダ
        for selected in [
            current.clone(),
            current.join("Sub"),
            dir.path().to_path_buf(),
        ] {
            fs::create_dir_all(&selected).unwrap();
            assert_eq!(
                check(&state, &folder, &selected),
                FolderRelocation::OverlapsCurrent {
                    path: path_str(&selected)
                }
            );
        }
        // ほかのライブラリフォルダの中・それを含むフォルダ
        for selected in [other.join("Inside"), dir.path().join("Other")] {
            fs::create_dir_all(&selected).unwrap();
            assert_eq!(
                check(&state, &folder, &selected),
                FolderRelocation::OverlapsLibraryFolder {
                    path: path_str(&selected),
                    library_folder_path: path_str(&other),
                }
            );
        }
        // 転送先デバイスのフォルダ
        assert_eq!(
            check(&state, &folder, &device),
            FolderRelocation::OverlapsDevice {
                path: path_str(&device),
                device_name: "SDカード".to_string(),
            }
        );
    }

    /// 付け替えると、ライブラリにあるほかの曲と同じ場所になる曲があれば、付け替えない
    #[test]
    fn test_check_relocation_reports_conflicting_tracks() {
        let dir = TempDir::new();
        let old = dir.path().join("Old");
        let new = dir.path().join("New");
        fs::create_dir_all(&new).unwrap();
        let state = test_state();
        let folder = register(&state, &old);
        // 新しい場所の曲を、フォルダの外から取り込んである（1曲は同じ場所、1曲は別の場所）
        insert_tracks(
            &state,
            &[
                &old.join("a.mp3"),
                &old.join("b.mp3"),
                &new.join("b.mp3"),
                &new.join("other.mp3"),
            ],
        );

        assert_eq!(
            check(&state, &folder, &new),
            FolderRelocation::Conflicts {
                path: path_str(&new),
                conflict_count: 1,
            }
        );
    }

    /// 付け替える時も場所を確かめ直し、付け替えられれば、中の曲のパスと記録のパスを書き換える
    #[test]
    fn test_relocate_folder_paths_rechecks_the_place() {
        let dir = TempDir::new();
        let old = dir.path().join("Old");
        let new = dir.path().join("New/Music");
        fs::create_dir_all(&new).unwrap();
        let state = test_state();
        let folder = register(&state, &old);
        insert_tracks(&state, &[&old.join("a.mp3"), &old.join("Album/b.mp3")]);

        // 選んだ後に、新しい場所を含むフォルダが登録された
        let outer = register(&state, &dir.path().join("New"));
        let error = relocate_folder_paths(&state, &folder.id, &path_str(&new)).unwrap_err();
        assert!(matches!(error, AppError::Validation(_)));
        state
            .with_db(|db| crate::library_folder::delete_folder(db, &outer.id))
            .unwrap();

        assert_eq!(
            relocate_folder_paths(&state, &folder.id, &path_str(&new)).unwrap(),
            2
        );
        let paths = state
            .with_db(|db| crate::repository::find_all_file_paths(db))
            .unwrap();
        assert_eq!(
            paths,
            HashSet::from([
                path_str(&new.join("a.mp3")),
                path_str(&new.join("Album/b.mp3"))
            ])
        );
        assert_eq!(
            state
                .with_db(|db| find_folder(db, &folder.id))
                .unwrap()
                .path,
            path_str(&new)
        );
    }

    /// 預かった付け替え先は、取り出すと手放す
    #[test]
    fn test_pending_relocation_is_taken_once() {
        let pending = PendingRelocation::default();
        pending.hold(HeldRelocation {
            folder_id: "f1".to_string(),
            path: "/new".to_string(),
        });
        assert_eq!(
            pending.take().map(|held| held.path),
            Some("/new".to_string())
        );
        assert!(pending.take().is_none());
    }
}
