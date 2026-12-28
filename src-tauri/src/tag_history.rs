//! タグの書き込みの記録（後から元に戻すため。ADR-178）
//!
//! 1回の書き込み（1曲の編集・複数の曲の編集・タグの一括ツール・デバイスのタグの反映・元に戻す操作）ごとに、書き換えた曲の、
//! 書き込みの前後のタグの値（`metadata::TagEdit`）を、アプリデータの`tag-history/`に1つのJSONの
//! ファイルで残す。残すのは直近の`MAX_ENTRIES`回分で、それより古いものは消す。
//!
//! 1回ごとに別のファイルにするのは、1曲を編集するたびに、前の大きな書き込み（数千曲）の記録まで
//! 書き直さないため。読めないファイル（壊れている・知らない形）は、ないものとして扱う。
//!
//! 記録はタグの書き込みを助けるだけのもので、記録に失敗しても、タグの書き込みは失敗にしない
//! （元に戻せないだけ）。

use crate::error::{AppError, AppResult};
use crate::metadata::{TagEdit, TagField};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// 残す記録の数
const MAX_ENTRIES: usize = 10;

/// 曲数の多い書き込みの途中で、記録を保存する間隔
///
/// 終わるまで保存しないと、途中でアプリが終わった時に、それまでに書き込んだ曲を戻せない。1曲ごとに
/// 保存すると、記録全体を曲の数だけ書き直すことになる。
const CHECKPOINT_INTERVAL: Duration = Duration::from_secs(5);

/// 記録のファイルの拡張子
const EXTENSION: &str = "json";

/// 記録を書く時の一時ファイル（1つずつ書くため、名前は決めておく。残っても、次の書き込みで消える）
const TEMP_FILE_NAME: &str = "writing.tmp";

/// タグを書き込んだ操作
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum TagWriteKind {
    /// 1曲の編集
    Single,
    /// 複数の曲の編集
    Bulk,
    /// タグの一括ツール
    Tools,
    /// 前の書き込みを元に戻した
    Undo,
    /// 転送先デバイスの側で変えられたタグの反映（ADR-195）
    Device,
}

/// 1曲分の記録
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackTagEdit {
    pub track_id: String,
    /// 書き込んだ時の場所（曲がライブラリにない時に、画面に出すため。戻す時は、IDで今の場所を探す）
    pub file_path: String,
    /// 書き込む前にタイトルがなかった曲の、一覧に出していたタイトル（ファイル名から付けたもの）
    ///
    /// 書き込みの後に、音楽フォルダの自動の整理でファイル名が変わっていても、元のタイトルに戻すため。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub untitled_name: Option<String>,
    pub edit: TagEdit,
}

/// 1回の書き込みの記録
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagWriteEntry {
    /// 書き込んだ日時（RFC 3339）
    pub created_at: String,
    pub kind: TagWriteKind,
    pub tracks: Vec<TrackTagEdit>,
}

/// 1回の書き込みの要約（画面の一覧に出す）
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TagWriteSummary {
    pub id: String,
    /// 書き込んだ日時（RFC 3339）
    pub created_at: String,
    pub kind: TagWriteKind,
    /// 元に戻せる曲の数
    pub track_count: u32,
    /// 書き換えた項目
    pub fields: Vec<TagField>,
    /// 最初の曲のファイル名（どの書き込みかを見分けるため）
    pub first_file_name: String,
}

impl TagWriteEntry {
    fn summary(&self, id: String) -> TagWriteSummary {
        let changed: Vec<TagField> = self
            .tracks
            .iter()
            .flat_map(|track| track.edit.changed_fields())
            .collect();
        TagWriteSummary {
            id,
            created_at: self.created_at.clone(),
            kind: self.kind,
            track_count: u32::try_from(self.tracks.len()).unwrap_or(u32::MAX),
            fields: TagField::ALL
                .into_iter()
                .filter(|field| changed.contains(field))
                .collect(),
            first_file_name: self
                .tracks
                .first()
                .and_then(|track| Path::new(&track.file_path).file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
        }
    }
}

/// タグの書き込みの記録（Tauriの管理状態）
pub struct TagHistory {
    dir: PathBuf,
    /// 記録のファイルの読み書きを、1つずつ行う
    files: Mutex<()>,
    /// 元に戻す処理を、1つずつ行う（同じ記録を、2回同時に戻さない）
    undoing: Mutex<()>,
    /// 最後に作った記録のIDの日時（ミリ秒）
    last_id_millis: Mutex<i64>,
}

/// ロックを持ったままパニックしたスレッドがあっても、続ける（守っているのは、ファイルの読み書きの
/// 順序と、1つの数だけ）
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl TagHistory {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            files: Mutex::new(()),
            undoing: Mutex::new(()),
            last_id_millis: Mutex::new(0),
        }
    }

    /// 書き込みの記録を始める（曲ごとに`push`で足し、`finish`で保存する）
    pub fn recorder(&self, kind: TagWriteKind) -> TagWriteRecorder<'_> {
        TagWriteRecorder {
            history: self,
            id: self.new_id(),
            entry: TagWriteEntry {
                created_at: crate::datetime::now_rfc3339(),
                kind,
                tracks: Vec::new(),
            },
            last_saved: Instant::now(),
        }
    }

    /// 元に戻す処理を始める（前の処理が終わるまで待つ。返り値を持っている間、ほかの処理は待つ）
    pub fn begin_undo(&self) -> MutexGuard<'_, ()> {
        lock(&self.undoing)
    }

    /// 記録の一覧（新しい順）
    pub fn list(&self) -> Vec<TagWriteSummary> {
        let _files = lock(&self.files);
        let mut ids = self.ids();
        ids.reverse();
        ids.into_iter()
            .filter_map(|id| Some(self.read(&id)?.summary(id)))
            .collect()
    }

    /// 記録を読む（ない・読めない時は`NotFound`）
    pub fn load(&self, id: &str) -> AppResult<TagWriteEntry> {
        let _files = lock(&self.files);
        // IDはWebViewから届くため、パスにせず、フォルダにある記録の名前と比べる
        self.ids()
            .iter()
            .find(|known| *known == id)
            .and_then(|known| self.read(known))
            .ok_or_else(|| {
                AppError::NotFound(
                    "元に戻す記録が見つかりません（すでに元に戻したか、古くなって消えています）"
                        .to_string(),
                )
            })
    }

    /// 元に戻す処理を終える（戻した書き込みの記録を保存し、元の記録を、まだ戻していない曲・項目だけにする）
    ///
    /// @param recorder - 元に戻すために書き込んだ内容の記録
    /// @param id - 元に戻した記録
    /// @param remaining - 元に戻した記録のうち、まだ戻していない分（すべて戻したら、記録を消す）
    pub fn finish_undo(&self, recorder: TagWriteRecorder, id: &str, remaining: TagWriteEntry) {
        let _files = lock(&self.files);
        // 元に戻す前の値の記録を、先に保存する
        if !recorder.entry.tracks.is_empty()
            && let Err(e) = self.write(&recorder.id, &recorder.entry)
        {
            log::warn!("Failed to save the tag history of undoing: {}", e);
        }
        let result = if remaining.tracks.is_empty() {
            fs::remove_file(self.path(id))
        } else {
            self.write(id, &remaining)
        };
        if let Err(e) = result {
            // 残っても害はない（もう一度戻しても、すでに元の値の項目は書き換えない）
            log::warn!("Failed to update the tag history after undoing: {}", e);
        }
        // 戻しきれなかった記録は、いちばん古くても残す（もう一度戻せるように）
        self.prune(Some(id));
    }

    /// 新しい記録のID（名前の順に並べると、古い順になる）
    ///
    /// 同じミリ秒の間に続けて作っても順が決まるように、前のIDより必ず進める。
    fn new_id(&self) -> String {
        let mut last = lock(&self.last_id_millis);
        *last = jiff::Timestamp::now().as_millisecond().max(*last + 1);
        format!("{:013}-{}", *last, uuid::Uuid::new_v4().simple())
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(id).with_extension(EXTENSION)
    }

    /// 記録のID（ファイル名。古い順）
    fn ids(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            // まだ1回も記録していない
            return Vec::new();
        };
        let mut ids: Vec<String> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == EXTENSION))
            .filter_map(|path| Some(path.file_stem()?.to_str()?.to_string()))
            .collect();
        ids.sort();
        ids
    }

    fn read(&self, id: &str) -> Option<TagWriteEntry> {
        let path = self.path(id);
        fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|json| serde_json::from_slice(&json).map_err(|e| e.to_string()))
            .inspect_err(|e| log::warn!("Ignoring unreadable tag history {}: {}", id, e))
            .ok()
    }

    fn write(&self, id: &str, entry: &TagWriteEntry) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let json = serde_json::to_vec(entry)?;
        crate::atomic_file::replace_file(&self.path(id), &self.dir.join(TEMP_FILE_NAME), &json)
    }

    /// 上限を超えた分の、古い記録を消す
    ///
    /// @param kept - 古くても消さない記録
    fn prune(&self, kept: Option<&str>) {
        let ids = self.ids();
        let excess = ids.len().saturating_sub(MAX_ENTRIES);
        for old in ids
            .iter()
            .filter(|id| Some(id.as_str()) != kept)
            .take(excess)
        {
            if let Err(e) = fs::remove_file(self.path(old)) {
                log::warn!("Failed to remove old tag history {}: {}", old, e);
            }
        }
    }
}

/// 実行中の書き込みの記録
pub struct TagWriteRecorder<'a> {
    history: &'a TagHistory,
    id: String,
    entry: TagWriteEntry,
    last_saved: Instant,
}

impl TagWriteRecorder<'_> {
    /// 書き込めた曲を足す（値が変わらなかった曲は、記録しない）
    pub fn push(&mut self, track: TrackTagEdit) {
        if !track.edit.is_empty() {
            self.entry.tracks.push(track);
        }
    }

    /// 時間のかかる書き込みの途中で、ここまでの記録を保存する（前の保存から時間が経っていれば）
    pub fn checkpoint(&mut self) {
        if self.last_saved.elapsed() < CHECKPOINT_INTERVAL || self.entry.tracks.is_empty() {
            return;
        }
        let _files = lock(&self.history.files);
        // 失敗しても、書き込みは続ける（終わりに、もう一度保存する）。古い記録は、終わりに消す
        // （元に戻している途中に、戻している記録を消さないように）
        if let Err(e) = self.history.write(&self.id, &self.entry) {
            log::warn!("Failed to save the tag history while writing: {}", e);
        }
        self.last_saved = Instant::now();
    }

    /// 記録を保存する
    ///
    /// @returns 元に戻すためのID（値の変わった曲がない・保存できなかった時はNone）
    pub fn finish(self) -> Option<String> {
        if self.entry.tracks.is_empty() {
            return None;
        }
        let _files = lock(&self.history.files);
        match self.history.write(&self.id, &self.entry) {
            Ok(()) => {
                self.history.prune(None);
                Some(self.id)
            }
            Err(e) => {
                log::warn!("Failed to save the tag history: {}", e);
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::{test_images::write_wav, update_file_metadata};
    use crate::models::Metadata;
    use crate::test_support::TempDir;

    /// 実際のファイルのタイトルを書き換えて、記録を作る
    fn edit_of(dir: &TempDir, name: &str) -> TrackTagEdit {
        let path = dir.path().join(name);
        write_wav(&path);
        let metadata = Metadata {
            title: Some("新しいタイトル".to_string()),
            ..Metadata::default()
        };
        TrackTagEdit {
            track_id: name.to_string(),
            file_path: path.to_string_lossy().into_owned(),
            untitled_name: None,
            edit: update_file_metadata(&path, &metadata, false).unwrap(),
        }
    }

    fn record(history: &TagHistory, kind: TagWriteKind, tracks: &[TrackTagEdit]) -> Option<String> {
        let mut recorder = history.recorder(kind);
        for track in tracks {
            recorder.push(track.clone());
        }
        recorder.finish()
    }

    /// 同じミリ秒の間に続けて作っても、IDの順が、作った順になる
    #[test]
    fn test_ids_sort_in_the_order_they_were_created() {
        let dir = TempDir::new();
        let history = TagHistory::new(dir.path().join("tag-history"));
        let ids: Vec<String> = (0..1000).map(|_| history.new_id()).collect();
        assert!(ids.is_sorted());
    }

    #[test]
    fn test_records_are_saved_listed_and_loaded() {
        let dir = TempDir::new();
        let history = TagHistory::new(dir.path().join("tag-history"));
        assert!(history.list().is_empty());

        let (a, b) = (edit_of(&dir, "a.wav"), edit_of(&dir, "b.wav"));
        let first = record(&history, TagWriteKind::Single, std::slice::from_ref(&a)).unwrap();
        let second = record(&history, TagWriteKind::Tools, &[b.clone(), a.clone()]).unwrap();

        let list = history.list();
        assert_eq!(
            list.iter().map(|entry| &entry.id).collect::<Vec<_>>(),
            [&second, &first]
        );
        assert_eq!(list[0].kind, TagWriteKind::Tools);
        assert_eq!(list[0].track_count, 2);
        assert_eq!(list[0].fields, [TagField::Title]);
        assert_eq!(list[0].first_file_name, "b.wav");
        assert_eq!(history.load(&second).unwrap().tracks, [b.clone(), a]);

        // 戻していない曲だけを残し、すべて戻したら消す
        let mut entry = history.load(&second).unwrap();
        entry.tracks.truncate(1);
        finish_undo(&history, &second, &[], entry.clone());
        assert_eq!(history.load(&second).unwrap().tracks, [b]);
        entry.tracks.clear();
        finish_undo(&history, &second, &[], entry);
        assert!(matches!(history.load(&second), Err(AppError::NotFound(_))));
        assert_eq!(history.list().len(), 1);
    }

    /// 元に戻す処理を終えたことにする（`undone`は、戻すために書き込んだ内容）
    fn finish_undo(
        history: &TagHistory,
        id: &str,
        undone: &[TrackTagEdit],
        remaining: TagWriteEntry,
    ) {
        let mut recorder = history.recorder(TagWriteKind::Undo);
        for track in undone {
            recorder.push(track.clone());
        }
        history.finish_undo(recorder, id, remaining);
    }

    /// 上限まで記録がある時に、いちばん古い記録を戻しきれなくても、その記録を消さない
    #[test]
    fn test_partly_undone_record_survives_even_if_it_is_the_oldest() {
        let dir = TempDir::new();
        let history = TagHistory::new(dir.path().join("tag-history"));
        let edit = [edit_of(&dir, "a.wav")];
        let ids: Vec<String> = (0..MAX_ENTRIES)
            .map(|_| record(&history, TagWriteKind::Single, &edit).unwrap())
            .collect();

        let remaining = history.load(&ids[0]).unwrap();
        finish_undo(&history, &ids[0], &edit, remaining);
        let kept = history.list();
        assert_eq!(kept.len(), MAX_ENTRIES);
        assert_eq!(kept[0].kind, TagWriteKind::Undo);
        assert!(history.load(&ids[0]).is_ok());
        assert!(history.load(&ids[1]).is_err());

        // すべて戻した時は、その記録と入れ替わるだけで、ほかの記録は消えない
        let mut remaining = history.load(&ids[5]).unwrap();
        remaining.tracks.clear();
        finish_undo(&history, &ids[5], &edit, remaining);
        assert_eq!(history.list().len(), MAX_ENTRIES);
        assert!(history.load(&ids[5]).is_err());
        assert!(history.load(&ids[0]).is_ok() && history.load(&ids[2]).is_ok());
    }

    #[test]
    fn test_only_the_latest_records_are_kept() {
        let dir = TempDir::new();
        let history = TagHistory::new(dir.path().join("tag-history"));
        let edit = [edit_of(&dir, "a.wav")];
        let ids: Vec<String> = (0..MAX_ENTRIES + 2)
            .map(|_| record(&history, TagWriteKind::Single, &edit).unwrap())
            .collect();

        let mut kept: Vec<String> = history.list().into_iter().map(|entry| entry.id).collect();
        kept.reverse();
        assert_eq!(kept, ids[2..]);
        // 一時ファイルは残らない
        assert_eq!(
            fs::read_dir(dir.path().join("tag-history"))
                .unwrap()
                .count(),
            MAX_ENTRIES
        );
    }

    /// 壊れた記録は、ないものとして扱う（ほかの記録は使える）
    #[test]
    fn test_unreadable_records_are_ignored() {
        let dir = TempDir::new();
        let history = TagHistory::new(dir.path().join("tag-history"));
        let id = record(&history, TagWriteKind::Bulk, &[edit_of(&dir, "a.wav")]).unwrap();
        let broken = dir
            .path()
            .join("tag-history")
            .join("9999999999999-broken.json");
        fs::write(&broken, "{\"createdAt\": ").unwrap();

        assert_eq!(history.list().len(), 1);
        assert!(history.load("9999999999999-broken").is_err());
        assert!(history.load(&id).is_ok());
    }

    /// フォルダの外のファイルを、IDで指せない
    #[test]
    fn test_ids_cannot_point_outside_the_folder() {
        let dir = TempDir::new();
        let history = TagHistory::new(dir.path().join("tag-history"));
        let id = record(&history, TagWriteKind::Bulk, &[edit_of(&dir, "a.wav")]).unwrap();
        fs::copy(history.path(&id), dir.path().join("outside.json")).unwrap();

        assert!(matches!(
            history.load("../outside"),
            Err(AppError::NotFound(_))
        ));
        assert!(matches!(history.load(""), Err(AppError::NotFound(_))));
    }

    /// 記録を保存できない時・値の変わった曲がない時は、IDを返さない
    #[test]
    fn test_recorder_returns_no_id_when_nothing_is_saved() {
        let dir = TempDir::new();
        let blocked = dir.path().join("blocked");
        fs::write(&blocked, "a file, not a folder").unwrap();
        let history = TagHistory::new(blocked);
        let edit = edit_of(&dir, "a.wav");
        assert_eq!(
            record(&history, TagWriteKind::Bulk, std::slice::from_ref(&edit)),
            None
        );
        assert!(history.list().is_empty());

        let history = TagHistory::new(dir.path().join("tag-history"));
        let unchanged = TrackTagEdit {
            edit: TagEdit::default(),
            ..edit
        };
        assert_eq!(record(&history, TagWriteKind::Bulk, &[unchanged]), None);
        assert!(!dir.path().join("tag-history").exists());
    }
}
