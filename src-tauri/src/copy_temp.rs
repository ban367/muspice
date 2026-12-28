//! コピーの途中のファイルの名前と、残ったファイルの掃除
//!
//! 曲などのコピーは、同じフォルダの別名に書いてから、コピー先の名前にする（途中で止まっても、
//! 書きかけのファイルを曲として残さない）。別名は、このアプリのものだと分かる形
//! （`.{UUID}.copying.part`）にする。利用者のファイルと重ならず、異常終了で残っても、名前だけで
//! 見分けて消せる。

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// コピーの途中のファイルの名前の、UUIDの後ろ
const SUFFIX: &str = ".copying.part";

/// Macのフォルダに残った、コピーの途中のファイルを消すまでの時間（最後に書かれてから）
///
/// ほかで実行中のコピー（開発の起動など、別のMuspice）のファイルを消さない。
pub const STALE_AGE: Duration = Duration::from_secs(60 * 60);

/// コピーの途中のファイルのパス（コピー先と同じフォルダ。呼ぶたびに、違う名前になる）
pub fn path_beside(dest: &Path) -> PathBuf {
    dest.with_file_name(format!(".{}{}", uuid::Uuid::new_v4(), SUFFIX))
}

/// ファイル名が、コピーの途中のファイルの名前（`.{UUID}.copying.part`）か
fn is_copy_temp(name: &str) -> bool {
    name.strip_prefix('.')
        .and_then(|rest| rest.strip_suffix(SUFFIX))
        .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
}

/// 異常終了で残った、コピーの途中のファイルを消す
///
/// 見るのは、これからコピーするファイルを置くフォルダ（`dests`の親）の直下だけ。
/// - `min_age`: 最後に書かれてからの時間が、これより短いファイルは消さない
pub fn remove_leftovers<'a>(dests: impl IntoIterator<Item = &'a Path>, min_age: Duration) {
    let dirs: BTreeSet<&Path> = dests.into_iter().filter_map(Path::parent).collect();
    for dir in dirs {
        remove_matching_files(dir, is_copy_temp, min_age);
    }
}

/// フォルダの直下の、名前が条件に合うファイルを消す（フォルダ・リンクは消さない。失敗は無視する）
///
/// - `min_age`: 最後に書かれてからの時間が、これより短いファイルは消さない（0なら、どれも消す）
pub fn remove_matching_files(dir: &Path, matches: impl Fn(&str) -> bool, min_age: Duration) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        if !entry.file_name().to_str().is_some_and(&matches) {
            continue;
        }
        // `DirEntry::metadata`は、リンクをたどらない
        let is_leftover = entry.metadata().is_ok_and(|metadata| {
            metadata.is_file()
                && (min_age.is_zero()
                    || metadata
                        .modified()
                        .ok()
                        .and_then(|modified| modified.elapsed().ok())
                        .is_some_and(|age| age >= min_age))
        });
        if is_leftover && fs::remove_file(entry.path()).is_ok() {
            log::info!("Removed a leftover file: {}", entry.path().display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn test_names_are_unique_and_recognized() {
        let dest = Path::new("/music/Album/01 Song.mp3");
        let temp = path_beside(dest);
        assert_eq!(temp.parent(), dest.parent());
        assert_ne!(temp, path_beside(dest));
        assert!(is_copy_temp(temp.file_name().unwrap().to_str().unwrap()));

        let id = uuid::Uuid::new_v4();
        assert!(!is_copy_temp(&format!("{id}.copying.part")));
        assert!(!is_copy_temp(".song.copying.part"));
        assert!(!is_copy_temp("01 Song.mp3.part"));
    }

    #[test]
    fn test_removes_only_leftover_copies_beside_the_destinations() {
        let dir = TempDir::new();
        let album = dir.path().join("Album");
        let other = dir.path().join("Other");
        fs::create_dir_all(&album).unwrap();
        fs::create_dir_all(&other).unwrap();
        let dest = album.join("01 Song.mp3");
        let leftover = path_beside(&dest);
        let elsewhere = path_beside(&other.join("01 Song.mp3"));
        let users_file = album.join("01 Song.mp3.part");
        for path in [&leftover, &elsewhere, &users_file] {
            fs::write(path, "half").unwrap();
        }
        let folder = path_beside(&dest);
        fs::create_dir(&folder).unwrap();

        // 書かれたばかりのファイルは、実行中のコピーのものかもしれない
        remove_leftovers([dest.as_path()], STALE_AGE);
        assert!(leftover.exists());

        // まだないフォルダがあっても、失敗しない
        let missing = dir.path().join("Missing/01 Song.mp3");
        remove_leftovers([dest.as_path(), missing.as_path()], Duration::ZERO);
        assert!(!leftover.exists());
        assert!(elsewhere.exists());
        assert!(users_file.exists());
        assert!(folder.is_dir());
    }
}
