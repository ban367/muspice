//! 転送先デバイス上の管理ファイル（`.muspice/manifest.json`）
//!
//! デバイスのIDと、Muspiceがデバイスにコピーしたファイルの一覧を記録する。
//!
//! - 同期で削除・上書きするのは、ここに記録のあるファイルだけにする（ユーザーが自分で
//!   デバイスに置いたファイルには触れない）
//! - 接続の判定に使う（転送先のフォルダに、同じIDの管理ファイルがあるか）
//! - パスはデバイスのフォルダからの相対パスで、区切りは`/`
//!
//! 管理ファイルは外部メディア上にあり、書き換えられている可能性がある。記録されたパスは
//! `is_safe_relative_path`で検証し、フォルダの外を指すものは読み込まない。

use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 管理ファイルを置くフォルダ（デバイスのフォルダの直下）
pub const MANIFEST_DIR: &str = ".muspice";
const MANIFEST_FILE: &str = "manifest.json";
const MANIFEST_TEMP_FILE: &str = "manifest.json.tmp";

/// 管理ファイルの形式のバージョン（読めない新しい形式は、同期せずにエラーにする）
const MANIFEST_VERSION: u32 = 1;

/// デバイス上の管理ファイル
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub version: u32,
    pub device_id: String,
    /// Muspiceがコピーした曲のファイル
    #[serde(default)]
    pub files: Vec<ManifestFile>,
    /// Muspiceが書き出したプレイリストのファイル
    #[serde(default)]
    pub playlists: Vec<ManifestPlaylist>,
    /// Muspiceが曲に添えてコピーしたファイル（歌詞ファイル・フォルダの画像。ADR-112）
    ///
    /// 項目を足す前の版は、この項目を読まずに書き直すため、記録がなくなることがある（その版で
    /// 同期すると、添えたファイルは記録のないファイルになり、残る）。
    #[serde(default)]
    pub extras: Vec<ManifestExtra>,
}

/// 曲に添えてコピーしたファイル（歌詞ファイル・フォルダの画像）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestExtra {
    /// デバイスのフォルダからの相対パス（区切りは`/`）
    pub path: String,
    /// コピー元のファイルのパス（ライブラリの側）
    pub source: String,
    /// コピーした時点の、元のファイルのサイズと更新日時（UNIX時間の秒）
    pub size: i64,
    pub modified_at: Option<i64>,
}

/// デバイスにコピーした曲のファイル
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestFile {
    /// デバイスのフォルダからの相対パス（区切りは`/`）
    pub path: String,
    pub track_id: String,
    /// コピーした時点の、元のファイルのサイズと更新日時（UNIX時間の秒）
    ///
    /// 元のファイルが変わったかは、デバイス側の更新日時ではなくこの値と比べて判定する
    /// （FAT系の2秒の精度や、夏時間の切り替えによるずれの影響を受けない）。
    pub size: i64,
    pub modified_at: Option<i64>,
    /// 変換してコピーした場合の、デバイス上のファイルのサイズ（変換していなければ値なし。`size`と同じ）
    ///
    /// 項目を足す前の版は、この項目を読まずに書き直す（その版で同期すると、変換したファイルは
    /// サイズが合わないため、元のファイルでコピーし直される）。ADR-118。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_size: Option<i64>,
    /// 変換の設定（`aac-256`など。変換していなければ値なし）。設定を変えたら、コピーし直す
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcode: Option<String>,
}

impl ManifestFile {
    /// デバイス上のファイルのサイズ（変換していなければ、元のファイルのサイズと同じ）
    pub fn device_size(&self) -> i64 {
        self.device_size.unwrap_or(self.size)
    }
}

/// デバイスに書き出したプレイリストのファイル
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestPlaylist {
    /// デバイスのフォルダからの相対パス（区切りは`/`。`Playlists/プレイリスト名.m3u8`。ADR-135）
    pub path: String,
    pub playlist_id: String,
}

impl Manifest {
    /// 空の管理ファイル（デバイスの登録時に書く）
    pub fn new(device_id: &str) -> Self {
        Self {
            version: MANIFEST_VERSION,
            device_id: device_id.to_string(),
            files: Vec::new(),
            playlists: Vec::new(),
            extras: Vec::new(),
        }
    }
}

/// 管理ファイルに記録された相対パスが、デバイスのフォルダの中だけを指すか
///
/// 空の要素・`.`・`..`・絶対パス・`\`や`:`（Windowsのドライブ・代替データストリーム）を
/// 含むパスと、管理ファイルのフォルダ自身を指すパスは認めない。
pub fn is_safe_relative_path(path: &str) -> bool {
    if path.is_empty() || path.contains(['\\', ':', '\0']) {
        return false;
    }
    let mut components = path.split('/');
    let first_is_manifest_dir = components
        .clone()
        .next()
        .is_some_and(|first| first.eq_ignore_ascii_case(MANIFEST_DIR));
    !first_is_manifest_dir && components.all(|c| !c.is_empty() && c != "." && c != "..")
}

/// 相対パス（区切りは`/`）を、デバイスのフォルダの中のパスにする
pub fn to_device_path(root: &Path, relative_path: &str) -> PathBuf {
    relative_path
        .split('/')
        .fold(root.to_path_buf(), |path, component| path.join(component))
}

fn manifest_path(root: &Path) -> PathBuf {
    root.join(MANIFEST_DIR).join(MANIFEST_FILE)
}

/// 読み込む管理ファイルの大きさの上限
///
/// 1曲の記録は200〜300バイトほどで、数十万曲でも収まる。接続の判定（`read_device_id`）は、登録した
/// デバイスのフォルダを数秒おきに読むため、管理ファイルの場所に大きなファイルが置かれたボリュームが
/// 付いた時に、操作なしでメモリを使わないようにする。
const MAX_MANIFEST_BYTES: u64 = 64 * 1024 * 1024;

/// 管理ファイルを開く（リンクをたどらず、名前付きパイプでも待たない）
///
/// 種類を確かめてから開くと、その間に差し替えられたリンク・パイプを開いてしまうため、開いてから
/// 種類を確かめる（`read_manifest_bytes`）。`O_NOFOLLOW`は、管理ファイルがリンクなら開かない。
/// `O_NONBLOCK`は、名前付きパイプを、書き手を待たずに開く（通常のファイルの読み込みは変わらない）。
fn open_manifest_file(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(not(unix))]
    if fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "管理ファイルが、通常のファイルではありません",
        ));
    }
    options.open(path)
}

/// 管理ファイルの中身を読む（通常のファイルで、上限までの大きさのものだけ）
///
/// 管理ファイルは、別名で書いてから置き換えるため、通常のファイルになる。シンボリックリンク・
/// フォルダ・名前付きパイプなどは読まない（リンク先のファイルを読まない。パイプを開いて待ち続けない）。
fn read_manifest_bytes(root: &Path) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let file = open_manifest_file(&manifest_path(root))?;
    // 開いたファイルそのものの種類と大きさを確かめる
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "管理ファイルが、通常のファイルではありません",
        ));
    }
    let too_large = || io::Error::new(io::ErrorKind::InvalidData, "管理ファイルが大きすぎます");
    if metadata.len() > MAX_MANIFEST_BYTES {
        return Err(too_large());
    }
    // 確かめた後に大きくなったファイルも、上限までしか読まない
    let mut content = Vec::new();
    file.take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut content)?;
    if content.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(too_large());
    }
    Ok(content)
}

/// 管理ファイルを読む（ない場合はNone）
///
/// 壊れている・新しい形式で読めない場合はエラーにする（空として扱うと、デバイス上の
/// 曲を管理外とみなして、同じ曲を別の名前でもう一度コピーしてしまうため）。通常のファイルでない・
/// 大きすぎる（`MAX_MANIFEST_BYTES`）管理ファイルも、同じくエラーにする。
/// フォルダの外を指すパスの記録は読み込まない。
pub fn read_manifest(root: &Path) -> AppResult<Option<Manifest>> {
    let path = manifest_path(root);
    let content = match read_manifest_bytes(root) {
        Ok(content) => content,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        // 転送先のフォルダ自体がない（デバイスが外れている）場合も「ない」として扱う
        Err(_) if !root.is_dir() => return Ok(None),
        Err(e) => {
            return Err(AppError::Io(format!(
                "デバイスの管理ファイルを読み込めません: {}",
                e
            )));
        }
    };

    let mut manifest: Manifest = serde_json::from_slice(&content).map_err(|e| {
        AppError::Io(format!(
            "デバイスの管理ファイルが壊れています（{}）: {}",
            path.display(),
            e
        ))
    })?;
    if manifest.version > MANIFEST_VERSION {
        return Err(AppError::Validation(
            "デバイスの管理ファイルが新しいバージョンのMuspiceで作られているため、同期できません"
                .to_string(),
        ));
    }

    let file_count = manifest.files.len() + manifest.playlists.len() + manifest.extras.len();
    manifest.files.retain(|f| is_safe_relative_path(&f.path));
    manifest
        .playlists
        .retain(|p| is_safe_relative_path(&p.path));
    manifest.extras.retain(|e| is_safe_relative_path(&e.path));
    let dropped =
        file_count - manifest.files.len() - manifest.playlists.len() - manifest.extras.len();
    if dropped > 0 {
        log::warn!(
            "Ignored {} invalid path entries in the device manifest: {}",
            dropped,
            path.display()
        );
    }

    Ok(Some(manifest))
}

/// 管理ファイルに記録されたデバイスのID（管理ファイルがない・読めない場合はNone）
///
/// 接続の判定に使う。ファイルの一覧は読み込まない。通常のファイルでない・大きすぎる管理ファイルは
/// 読まない（`read_manifest_bytes`）。
pub fn read_device_id(root: &Path) -> Option<String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Header {
        device_id: String,
    }

    let content = read_manifest_bytes(root).ok()?;
    serde_json::from_slice::<Header>(&content)
        .ok()
        .map(|header| header.device_id)
}

/// ファイルを削除する（すでにない場合も成功として扱う）
///
/// シンボリックリンクの場合は、リンク先ではなくリンク自体を消す。
pub fn remove_file_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// 一時ファイルを新しく作る（同じ名前のものがあれば、先に消す）
///
/// `File::create`はシンボリックリンクをたどるため、デバイス上に一時ファイルの名前で
/// リンクが置かれていると、リンク先（デバイスのフォルダの外を含む）を書き換えてしまう。
/// 先に消し（リンクならリンク自体が消える）、`create_new`で開く（その間に置かれた
/// リンクもたどらずに失敗する）。消せないもの（フォルダなど）がある場合はエラーにする。
pub fn create_temp_file(path: &Path) -> io::Result<fs::File> {
    remove_file_if_exists(path)?;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

/// 管理ファイルを書く
///
/// 書き込みの途中でデバイスが外れても壊れないよう、別名で書いてから置き換える。
/// 管理ファイルのフォルダがシンボリックリンクなどでデバイスのフォルダの外を指す場合は
/// エラーにする。
pub fn write_manifest(root: &Path, manifest: &Manifest) -> AppResult<()> {
    let content = serde_json::to_vec(manifest)
        .map_err(|e| AppError::Io(format!("デバイスの管理ファイルを作成できません: {}", e)))?;
    write_manifest_file(root, &content)
        .map_err(|e| AppError::Io(format!("デバイスの管理ファイルを書き込めません: {}", e)))
}

/// `write_manifest`の本体（ファイルへの書き込み）
fn write_manifest_file(root: &Path, content: &[u8]) -> io::Result<()> {
    let dir = root.join(MANIFEST_DIR);
    fs::create_dir_all(&dir)?;
    if !dir.canonicalize()?.starts_with(root.canonicalize()?) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "管理ファイルのフォルダ（{}）がデバイスのフォルダの外を指しています",
                MANIFEST_DIR
            ),
        ));
    }

    // 置き換える前にディスクへ書き出す（取り外しで、空の管理ファイルが残らないようにする）
    crate::atomic_file::replace_file(
        &dir.join(MANIFEST_FILE),
        &dir.join(MANIFEST_TEMP_FILE),
        content,
    )
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::path::PathBuf;

    /// テスト用の一時フォルダ（破棄すると削除する）
    pub struct TempDir(PathBuf);

    impl TempDir {
        pub fn new() -> Self {
            let path = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&path).expect("一時フォルダの作成に失敗");
            Self(path)
        }

        pub fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::TempDir;
    use super::*;

    #[test]
    fn test_is_safe_relative_path() {
        assert!(is_safe_relative_path("Artist/Album/01 Title.mp3"));
        assert!(is_safe_relative_path("通勤.m3u8"));
        // ファイル名に".."を含むだけなら認める
        assert!(is_safe_relative_path("Artist/Album/Live..2024.mp3"));

        assert!(!is_safe_relative_path(""));
        assert!(!is_safe_relative_path("../outside.mp3"));
        assert!(!is_safe_relative_path("Artist/../../outside.mp3"));
        assert!(!is_safe_relative_path("/etc/passwd"));
        assert!(!is_safe_relative_path("Artist//Title.mp3"));
        assert!(!is_safe_relative_path("./Title.mp3"));
        assert!(!is_safe_relative_path("C:\\Windows\\system.ini"));
        assert!(!is_safe_relative_path("Artist\\Title.mp3"));
        assert!(!is_safe_relative_path("Title.mp3:stream"));
        // 管理ファイルのフォルダ自身は対象にしない
        assert!(!is_safe_relative_path(".muspice/manifest.json"));
        assert!(!is_safe_relative_path(".MUSPICE/manifest.json"));
    }

    #[test]
    fn test_to_device_path_joins_components() {
        let root = Path::new("/Volumes/SD");
        assert_eq!(
            to_device_path(root, "Artist/Album/01 Title.mp3"),
            root.join("Artist").join("Album").join("01 Title.mp3")
        );
    }

    #[test]
    fn test_write_and_read_manifest() {
        let dir = TempDir::new();
        assert_eq!(read_manifest(dir.path()).unwrap(), None);

        let mut manifest = Manifest::new("device-1");
        manifest.files.push(ManifestFile {
            path: "Artist/Album/01 Title.mp3".to_string(),
            track_id: "t1".to_string(),
            size: 123,
            modified_at: Some(456),
            device_size: None,
            transcode: None,
        });
        manifest.playlists.push(ManifestPlaylist {
            path: "通勤.m3u8".to_string(),
            playlist_id: "p1".to_string(),
        });
        write_manifest(dir.path(), &manifest).unwrap();

        assert_eq!(read_manifest(dir.path()).unwrap(), Some(manifest));
        assert_eq!(read_device_id(dir.path()).as_deref(), Some("device-1"));
        // 置き換えに使った別名のファイルは残らない
        assert!(
            !dir.path()
                .join(MANIFEST_DIR)
                .join(MANIFEST_TEMP_FILE)
                .exists()
        );
    }

    #[cfg(unix)]
    #[test]
    fn test_write_manifest_does_not_follow_symlink_at_temp_file() {
        let dir = TempDir::new();
        let root = dir.path().join("device");
        let secret = dir.path().join("secret.txt");
        fs::create_dir_all(root.join(MANIFEST_DIR)).unwrap();
        fs::write(&secret, "secret").unwrap();
        // 管理ファイルの一時ファイルの名前で、デバイスのフォルダの外を指すリンクがある
        let temp = root.join(MANIFEST_DIR).join(MANIFEST_TEMP_FILE);
        std::os::unix::fs::symlink(&secret, &temp).unwrap();

        write_manifest(&root, &Manifest::new("device-1")).unwrap();

        assert_eq!(fs::read_to_string(&secret).unwrap(), "secret");
        assert_eq!(read_device_id(&root).as_deref(), Some("device-1"));
        assert!(fs::symlink_metadata(&temp).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn test_write_manifest_refuses_folder_outside_device() {
        let dir = TempDir::new();
        let root = dir.path().join("device");
        let outside = dir.path().join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        // 管理ファイルのフォルダが、デバイスのフォルダの外を指すリンクになっている
        std::os::unix::fs::symlink(&outside, root.join(MANIFEST_DIR)).unwrap();

        let result = write_manifest(&root, &Manifest::new("device-1"));

        assert!(matches!(result, Err(AppError::Io(_))));
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    }

    #[test]
    fn test_read_manifest_returns_none_when_folder_is_missing() {
        let dir = TempDir::new();
        assert_eq!(read_manifest(&dir.path().join("unplugged")).unwrap(), None);
        assert_eq!(read_device_id(&dir.path().join("unplugged")), None);
    }

    #[test]
    fn test_read_manifest_drops_unsafe_paths() {
        let dir = TempDir::new();
        fs::create_dir_all(dir.path().join(MANIFEST_DIR)).unwrap();
        fs::write(
            manifest_path(dir.path()),
            r#"{
                "version": 1,
                "deviceId": "device-1",
                "files": [
                    { "path": "Artist/Album/01 Title.mp3", "trackId": "t1", "size": 1, "modifiedAt": null },
                    { "path": "../../Documents/secret.txt", "trackId": "t2", "size": 1, "modifiedAt": null },
                    { "path": "/etc/passwd", "trackId": "t3", "size": 1, "modifiedAt": null }
                ],
                "playlists": [{ "path": "../evil.m3u8", "playlistId": "p1" }]
            }"#,
        )
        .unwrap();

        let manifest = read_manifest(dir.path()).unwrap().unwrap();
        let paths: Vec<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["Artist/Album/01 Title.mp3"]);
        assert!(manifest.playlists.is_empty());
    }

    #[test]
    fn test_read_manifest_rejects_broken_or_newer_file() {
        let dir = TempDir::new();
        fs::create_dir_all(dir.path().join(MANIFEST_DIR)).unwrap();

        fs::write(manifest_path(dir.path()), "{ broken").unwrap();
        assert!(matches!(read_manifest(dir.path()), Err(AppError::Io(_))));

        fs::write(
            manifest_path(dir.path()),
            r#"{ "version": 99, "deviceId": "device-1" }"#,
        )
        .unwrap();
        assert!(matches!(
            read_manifest(dir.path()),
            Err(AppError::Validation(_))
        ));
    }

    /// 管理ファイルの場所にあるシンボリックリンク・フォルダ・名前付きパイプ・大きすぎるファイルは、読まない
    #[test]
    fn test_read_manifest_reads_only_a_regular_file_within_the_limit() {
        let dir = TempDir::new();
        let root = dir.path().join("device");
        fs::create_dir_all(root.join(MANIFEST_DIR)).unwrap();
        let assert_unreadable = |what: &str| {
            assert!(
                matches!(read_manifest(&root), Err(AppError::Io(_))),
                "{what}"
            );
            assert_eq!(read_device_id(&root), None, "{what}");
        };

        // フォルダ
        fs::create_dir(manifest_path(&root)).unwrap();
        assert_unreadable("folder");
        fs::remove_dir(manifest_path(&root)).unwrap();

        // デバイスの外の、正しい管理ファイルを指すリンク
        #[cfg(unix)]
        {
            let outside = dir.path().join("outside");
            fs::create_dir_all(&outside).unwrap();
            write_manifest(&outside, &Manifest::new("device-1")).unwrap();
            std::os::unix::fs::symlink(manifest_path(&outside), manifest_path(&root)).unwrap();
            assert_unreadable("symlink");
            fs::remove_file(manifest_path(&root)).unwrap();
        }

        // 名前付きパイプ（書き手を待って止まらない）
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let path = std::ffi::CString::new(manifest_path(&root).as_os_str().as_bytes()).unwrap();
            // SAFETY: `path`は、NULで終わる正しいパス
            assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
            assert_unreadable("fifo");
            fs::remove_file(manifest_path(&root)).unwrap();
        }

        // 上限を1バイト超えるファイル（中身は書かない）
        let file = fs::File::create(manifest_path(&root)).unwrap();
        file.set_len(MAX_MANIFEST_BYTES + 1).unwrap();
        drop(file);
        assert_unreadable("too large");

        // 通常の管理ファイルは読める
        fs::remove_file(manifest_path(&root)).unwrap();
        write_manifest(&root, &Manifest::new("device-1")).unwrap();
        assert_eq!(read_device_id(&root).as_deref(), Some("device-1"));
        assert!(read_manifest(&root).unwrap().is_some());
    }
}
