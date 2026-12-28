use crate::ape_tag;
use crate::error::{AppError, AppResult};
use crate::models::{EmbeddedContent, Metadata, ReplayGain, TrackDetails};
use crate::multi_value;
use crate::ogg_flac;
use crate::rating_tag;
use crate::vorbis_tag;
use lofty::aac::AacFile;
use lofty::config::{ParseOptions, ParsingMode, WriteOptions};
use lofty::file::{AudioFile, FileType, TaggedFile, TaggedFileExt};
use lofty::id3::v2::{Frame, Id3v2Tag, Id3v2Version};
use lofty::iff::aiff::AiffFile;
use lofty::iff::wav::WavFile;
use lofty::mpeg::MpegFile;
use lofty::picture::{MimeType, Picture, PictureInformation, PictureType};
use lofty::probe::Probe;
use lofty::tag::items::Timestamp;
use lofty::tag::{Accessor, ItemKey, ItemValue, Tag, TagItem, TagType};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

mod tag_compare;
mod tag_edit;
pub use tag_compare::{
    RatingDifference, TagDifferences, TagValueDifference, compare_tags, copy_tag_differences,
    read_comparable_tags,
};
use tag_edit::OpenedTags;
pub use tag_edit::{TagEdit, TagField, undo_file_edit};

/// アプリが扱う年の有効範囲
const YEAR_RANGE: std::ops::RangeInclusive<i32> = 1000..=9999;

/// トラック番号・ディスク番号と、その総数の有効範囲
const NUMBER_RANGE: std::ops::RangeInclusive<i32> = 1..=999;

/// BPMの有効範囲
const BPM_RANGE: std::ops::RangeInclusive<i32> = 1..=999;

/// タグから年を取得する
///
/// lofty 0.24 の `Timestamp` は年が未設定・不正なタグでも `year = 0` を返すことがあるため、
/// アプリが扱う範囲外の年は `None` に正規化する。
fn extract_year(tag: &Tag) -> Option<i32> {
    tag.date()
        .map(|d| d.year as i32)
        .filter(|y| YEAR_RANGE.contains(y))
}

/// レーベルを表すタグの項目（先にあるものを優先して読む）
///
/// ID3v2の`TPUB`は、loftyが`Publisher`として読む。Vorbisコメントは`LABEL`（`ORGANIZATION`）と
/// `PUBLISHER`が別の項目で、`PUBLISHER`だけを書くアプリもあるため、どちらも読む。
const LABEL_KEYS: [ItemKey; 2] = [ItemKey::Label, ItemKey::Publisher];

/// 日付の入力（`1999`・`1999-05`・`1999-05-03`）を読む（形が違う・ない日付はNone）
fn parse_date(value: &str) -> Option<Timestamp> {
    fn digits(part: &str, length: usize) -> Option<u16> {
        (part.len() == length && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse().ok())
            .flatten()
    }

    let mut parts = value.split('-');
    let year = parts
        .next()
        .and_then(|part| digits(part, 4))
        .filter(|year| YEAR_RANGE.contains(&i32::from(*year)))?;
    let month = parts
        .next()
        .map(|part| digits(part, 2))
        .map_or(Some(None), |month| month.map(Some))?;
    let day = parts
        .next()
        .map(|part| digits(part, 2))
        .map_or(Some(None), |day| day.map(Some))?;
    if parts.next().is_some() {
        return None;
    }
    // 日がなければ、その月の1日で、月が正しいかを確かめる
    jiff::civil::Date::new(
        year as i16,
        month.unwrap_or(1) as i8,
        day.unwrap_or(1) as i8,
    )
    .ok()?;
    Some(Timestamp {
        year,
        month: month.map(|month| month as u8),
        day: day.map(|day| day as u8),
        ..Default::default()
    })
}

/// タグの日付を、画面に出す形（`1999`・`1999-05`・`1999-05-03`）にする（時刻は出さない）
///
/// 年が範囲の外なら`None`。月・日が正しくなければ（`1999-00-00`など）、正しい所までを出す。
fn date_text(date: Timestamp) -> Option<String> {
    let year = format!("{:04}", date.year);
    let month = date.month.map(|month| format!("{year}-{month:02}"));
    let day = month
        .as_ref()
        .zip(date.day)
        .map(|(month, day)| format!("{month}-{day:02}"));
    [day, month, Some(year)]
        .into_iter()
        .flatten()
        .find(|text| parse_date(text).is_some())
}

/// タグから、最初に発売された日を取得する
///
/// Vorbisコメントは、`ORIGINALDATE`と`ORIGINALYEAR`の両方があることが多いため、月日まで分かる方を使う。
fn extract_original_date(tag: &Tag) -> Option<String> {
    let dates: Vec<String> = tag
        .get_strings(ItemKey::OriginalReleaseDate)
        .filter_map(|value| {
            Timestamp::parse(&mut value.trim().as_bytes(), ParsingMode::Relaxed)
                .ok()
                .flatten()
        })
        .filter_map(date_text)
        .collect();
    // 同じ長さなら、先にある方（`max_by_key`は最後のものを返すため、逆から見る）
    dates.into_iter().rev().max_by_key(String::len)
}

/// タグからレーベルを取得する（`LABEL_KEYS`を参照）
fn extract_label(tag: &Tag) -> Option<String> {
    LABEL_KEYS
        .into_iter()
        .find_map(|key| extract_multi_value(tag, key))
}

/// タグからアルバムアーティストを取得する（空の値は、タグがないものとして扱う）
fn extract_album_artist(tag: &Tag) -> Option<String> {
    tag.get_string(ItemKey::AlbumArtist)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// 音楽ファイルを読み込む
///
/// 形式は中身から判定し、判定できない場合は拡張子から決める（拡張子と中身が違うファイル、
/// たとえば`.ogg`の中がOpusのファイルも読めるようにする）。
///
/// APEv2タグを持つ形式（WavPack・Monkey's Audio）は、汎用タグで読めない項目（BPM・評価・画像）を
/// 足して返す（`ape_tag`）。ID3v2・MP4の形式は、評価をloftyが丸める前の値で読む（`rating_tag`。
/// 半分の星。ADR-082）。Oggの中のFLACは、loftyが判定できないため、先に確かめてFLACとして
/// 読む（`ogg_flac`）。
fn read_tagged_file(file_path: &Path, options: ParseOptions) -> AppResult<TaggedFile> {
    let read_error = |e: &dyn std::fmt::Display| {
        AppError::Metadata(format!("ファイルの読み取りに失敗しました: {}", e))
    };
    let mut reader = BufReader::new(
        File::open(file_path)
            .map_err(|e| AppError::Metadata(format!("ファイルのオープンに失敗しました: {}", e)))?,
    );
    if ogg_flac::is_ogg_flac(&mut reader).map_err(|e| read_error(&e))? {
        return ogg_flac::read_file(&mut reader, options).map_err(|e| read_error(&e));
    }

    // 中身から判定できなければ、拡張子から決めた形式で読む（`Probe::open`と同じ）
    let mut probe = Probe::new(reader).options(options);
    if let Some(file_type) = FileType::from_path(file_path) {
        probe = probe.set_file_type(file_type);
    }
    let probe = probe.guess_file_type().map_err(|e| read_error(&e))?;

    match probe.file_type() {
        Some(file_type) if ape_tag::uses_ape_tag(file_type) => {
            ape_tag::read_file(&mut probe.into_inner(), file_type, options)
                .map_err(rating_tag::ReadError::from)
        }
        Some(file_type) if rating_tag::reads_raw_rating(file_type) => {
            rating_tag::read_file(&mut probe.into_inner(), file_type, options)
        }
        _ => probe.read().map_err(rating_tag::ReadError::from),
    }
    .map_err(|e| read_error(&e))
}

/// 読み込んだファイルのタグを、ファイルへ保存する
///
/// loftyの汎用タグは、VorbisコメントとAPEv2タグを保存する時に、タグ全体を汎用タグの内容で
/// 置き換える（対応する項目がないものが、ファイルから消える）。この2つは、アプリが扱わない項目を
/// 残して書き込む（`vorbis_tag::save_tag`・`ape_tag::save_tag`）。ID3v2・MP4は、loftyが
/// 対応のない項目を残すため、そのまま保存する。
///
/// ID3v2は、ファイルにあったタグの版で書く（`id3v2_options`。ADR-075）。
///
/// 半分の星の評価は、loftyの汎用タグでは書けないため、`rating_tag::save_tag`が形式ごとのタグで
/// 書く（ADR-082）。
///
/// 書き込みは、元のファイルの写しに行ってから置き換える（`write_atomically`。ADR-074）。
fn save_tagged_file(tagged_file: &TaggedFile, file_path: &Path) -> AppResult<()> {
    let keeps_id3v23 = keeps_id3v23(file_path, tagged_file.file_type());
    save_tagged_file_as(tagged_file, file_path, keeps_id3v23)
}

/// `save_tagged_file`の本体（ID3v2をv2.3で書くかを、呼び出し側が決める）
fn save_tagged_file_as(
    tagged_file: &TaggedFile,
    file_path: &Path,
    keeps_id3v23: bool,
) -> AppResult<()> {
    let file_type = tagged_file.file_type();
    write_atomically(file_path, |temp| {
        tagged_file
            .tags()
            .iter()
            .try_for_each(|tag| match tag.tag_type() {
                TagType::Ape if ape_tag::uses_ape_tag(file_type) => {
                    ape_tag::save_tag(temp, file_type, tag)
                }
                TagType::VorbisComments if vorbis_tag::uses_vorbis_comments(file_type) => {
                    vorbis_tag::save_tag(temp, file_type, tag)
                }
                TagType::Id3v2 if keeps_id3v23 => {
                    let (tag, options) = id3v2_options(tag);
                    rating_tag::save_tag(&tag, temp, options)
                }
                // Lyrics3は、ファイルにあるままにする（`is_left_untouched`）
                tag_type if is_left_untouched(tag_type) => Ok(()),
                // 読めるだけで書けない種類のタグ（FLACのID3v2など）は、そのままにする
                tag_type if tagged_file.tag_support(tag_type).is_writable() => {
                    rating_tag::save_tag(tag, temp, WriteOptions::default())
                }
                _ => Ok(()),
            })
            .map_err(|e| AppError::Metadata(format!("メタデータの保存に失敗しました: {}", e)))
    })
}

/// ファイルにあったID3v2のタグが、v2.3（かv2.2）か
fn keeps_id3v23(file_path: &Path, file_type: FileType) -> bool {
    matches!(
        id3v2_version(file_path, file_type),
        Some(Id3v2Version::V2 | Id3v2Version::V3)
    )
}

/// ID3v2.3にないフレーム（loftyが、v2.3で書く時に捨てるもの）
///
/// 並び順（`TSOT`・`TSOP`・`TSOA`）・ムード（`TMOO`）・ディスクの副題（`TSST`）・発売日（`TDRL`）など。
const ID3V24_ONLY_FRAMES: &[&str] = &[
    "ASPI", "EQU2", "RVA2", "SEEK", "SIGN", "TDEN", "TDRL", "TDTG", "TMOO", "TPRO", "TSOA", "TSOP",
    "TSOT", "TSST",
];

/// v2.3で書くと、月や日が落ちる日付のフレームか
///
/// v2.3では、最初に発売された日（`TDOR` → `TORY`）は年しか、発売日（`TDRC` → `TYER`・`TDAT`）は
/// 年だけか月日までしか書けない。
fn loses_date_in_id3v23(frame: &Frame<'_>) -> bool {
    let Frame::Timestamp(date) = frame else {
        return false;
    };
    match frame.id_str() {
        "TDOR" => date.timestamp.month.is_some(),
        "TDRC" => date.timestamp.month.is_some() && date.timestamp.day.is_none(),
        _ => false,
    }
}

/// v2.3（かv2.2）だったID3v2のタグを書く時の、タグと指定
///
/// loftyは、ID3v2を既定でv2.4で書く。v2.4を読めない古い機器（カーオーディオなど）があるため、
/// v2.3のタグは、v2.3のまま書く（loftyはv2.2を書けないため、v2.2もv2.3で書く）。アーティスト・
/// ジャンルの複数の値は、`; `でつないだ1つの値にする（`join_multiple_values`）。
///
/// ただし、v2.3にないフレーム（`ID3V24_ONLY_FRAMES`。アプリで編集する並び順を含む）か、v2.3では
/// 月や日を書けない日付（`loses_date_in_id3v23`）がある場合は、v2.3で書くとその値が消えるため、
/// v2.4で書く。ID3v2のタグがなかったファイル（新しく作る
/// タグ）も、v2.4で書く（ADR-075）。
fn id3v2_options(tag: &Tag) -> (Tag, WriteOptions) {
    let mut joined = tag.clone();
    join_multiple_values(&mut joined);
    // 書くフレームを調べるだけのため、評価は除く（半分の星は、loftyが読めずに警告を出す）
    let frames = Id3v2Tag::from(rating_tag::without_ratings(&joined));
    let drops_frames = (&frames)
        .into_iter()
        .any(|frame| ID3V24_ONLY_FRAMES.contains(&frame.id_str()) || loses_date_in_id3v23(frame));
    if drops_frames {
        log::info!(
            "Writing ID3v2.4 tags because some fields (such as sort order) are not supported by ID3v2.3"
        );
        (tag.clone(), WriteOptions::default())
    } else {
        (joined, WriteOptions::default().use_id3v23(true))
    }
}

/// アーティスト・ジャンルなどの複数の値を、`; `でつないだ1つの値にする（`;`で区切った値。ADR-051）
///
/// 1つの項目に複数の値を書く決まりがないタグ（ID3v2.3・ID3v1・RIFF INFO・AIFFのテキストチャンク）に
/// 書く時に使う。loftyはID3v2.3でもv2.4の区切り（NUL文字）で書き、ID3v1は最初の値だけを、RIFF INFOは
/// 同じ項目を複数書くため、ほかのアプリでは最初の値しか出ない。
fn join_multiple_values(tag: &mut Tag) {
    for key in [
        ItemKey::TrackArtist,
        ItemKey::Genre,
        ItemKey::Lyricist,
        ItemKey::Conductor,
        ItemKey::Remixer,
        ItemKey::Label,
        ItemKey::Publisher,
    ] {
        let values: Vec<String> = tag.get_strings(key).map(str::to_string).collect();
        if values.len() > 1 {
            tag.remove_key(key);
            tag.insert_text(key, multi_value::join(&values));
        }
    }
}

/// ファイルにあるID3v2のタグの版（ID3v2を既定のタグにする形式だけ。タグがない・読めない場合はNone）
///
/// 汎用のタグ（`TaggedFile`）には版が残らないため、形式ごとの読み方で読み直す。
fn id3v2_version(file_path: &Path, file_type: FileType) -> Option<Id3v2Version> {
    let mut reader = BufReader::new(File::open(file_path).ok()?);
    let options = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false);
    let version = |tag: Option<&Id3v2Tag>| tag.map(Id3v2Tag::original_version);
    match file_type {
        FileType::Mpeg => MpegFile::read_from(&mut reader, options)
            .ok()
            .and_then(|file| version(file.id3v2())),
        FileType::Aac => AacFile::read_from(&mut reader, options)
            .ok()
            .and_then(|file| version(file.id3v2())),
        FileType::Wav => WavFile::read_from(&mut reader, options)
            .ok()
            .and_then(|file| version(file.id3v2())),
        FileType::Aiff => AiffFile::read_from(&mut reader, options)
            .ok()
            .and_then(|file| version(file.id3v2())),
        _ => None,
    }
}

/// 音楽ファイルを書き換える処理を、同じフォルダの写しで行い、終わってから元のファイルと置き換える
///
/// タグを書く処理（loftyと、Ogg FLACの自前の処理）は、ファイルを切り詰めてから全体を書き戻す。
/// 元のファイルへ直接書くと、書いている途中でアプリが落ちる・ディスクが一杯になった時に、利用者の
/// 音楽ファイルが壊れたまま残る。そのため、元のファイルを写した一時ファイルへ書き、ディスクへ
/// 書き出してから、`rename`で置き換える（同じフォルダのため、置き換えは一度に行われる）。
/// 途中で失敗した場合は一時ファイルを消し、元のファイルはそのまま残る（ADR-074）。
///
/// - 一時ファイルは、名前を`.`で始める（ライブラリの走査・フォルダの監視が読み飛ばす）。拡張子は
///   元のまま（形式を拡張子で決める処理があるため）。元の名前は含めず、長さを決まったものにする
/// - 写すのは`fs::copy`（macOSのAPFSではクローンになり、大きなファイルでもすぐに終わる。権限・
///   拡張属性も写すため、置き換えた後も元のファイルと同じ）
/// - シンボリックリンクは、リンクの先のファイルを置き換える（リンクは残す）
/// - ハードリンクは、置き換えたパスだけが新しい内容になる
fn write_atomically(file_path: &Path, write: impl FnOnce(&Path) -> AppResult<()>) -> AppResult<()> {
    let target = fs::canonicalize(file_path)
        .map_err(|e| AppError::Io(format!("ファイルを開けません: {}", e)))?;
    let temp = temp_path_for(&target);
    let result = fs::copy(&target, &temp)
        .map_err(|e| {
            AppError::Io(format!(
                "タグを書き込む前に、ファイルを写せません（空き容量・フォルダへの書き込みの権限を確かめてください）: {}",
                e
            ))
        })
        .and_then(|_| write(&temp))
        .and_then(|()| {
            // 置き換える前に、ディスクへ書き出す（電源が落ちても、置き換えた後のファイルが欠けない）
            File::open(&temp)
                .and_then(|file| file.sync_all())
                .map_err(|e| AppError::Io(format!("書き込んだファイルを保存できません: {}", e)))
        })
        .and_then(|()| {
            fs::rename(&temp, &target).map_err(|e| {
                AppError::Io(format!("書き込んだファイルで置き換えられません: {}", e))
            })
        });
    if result.is_err() {
        // 写しは消す（元のファイルは、そのまま）
        let _ = fs::remove_file(&temp);
    } else {
        // ライブラリフォルダの監視が、この書き込みで再スキャンしないように（`own_writes`）
        crate::own_writes::record(&target);
        crate::own_writes::record(file_path);
    }
    result
}

/// 書き換える時の一時ファイル（同じフォルダの、`.`で始まる名前。拡張子は元のまま）
///
/// 元の名前は含めない（名前の長さの上限（255バイト）に近い曲でも、一時ファイルを作れるように。
/// 元の名前を含めると42バイト長くなり、日本語で70文字ほどの名前の曲に、タグを書けなくなる）。
fn temp_path_for(path: &Path) -> PathBuf {
    let mut name = OsString::from(format!(".muspice-{}", uuid::Uuid::new_v4().simple()));
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    path.with_file_name(name)
}

/// ゲインとして受け付ける範囲（dB）。範囲外の値は壊れたタグとして無視する
const GAIN_RANGE_DB: std::ops::RangeInclusive<f64> = -60.0..=60.0;

/// EBU R128（-23 LUFS）とReplayGain（-18 LUFS）の基準の差（dB）
const R128_TO_REPLAY_GAIN_DB: f64 = 5.0;

/// ReplayGainのゲインの値（例: "-6.48 dB"、"+1.2 dB"）を解釈する
fn parse_gain_db(value: &str) -> Option<f64> {
    let number = value.trim();
    let number = number
        .strip_suffix("dB")
        .or_else(|| number.strip_suffix("db"))
        .or_else(|| number.strip_suffix("DB"))
        .unwrap_or(number)
        .trim();
    let gain: f64 = number.parse().ok()?;
    (gain.is_finite() && GAIN_RANGE_DB.contains(&gain)).then_some(gain)
}

/// ReplayGainのピークの値（例: "0.988769"）を解釈する
///
/// 無音の曲のピークは0（音量の解析も0を書く）。負の値は、正しくない値として扱わない。
fn parse_peak(value: &str) -> Option<f64> {
    let peak: f64 = value.trim().parse().ok()?;
    (peak.is_finite() && peak >= 0.0).then_some(peak)
}

/// EBU R128のゲインの値（Q7.8の整数。例: "-1536" = -6 dB）を、ReplayGainの基準のdBに変換する
fn parse_r128_gain(value: &str) -> Option<f64> {
    let q78: i32 = value.trim().parse().ok()?;
    let gain = f64::from(q78) / 256.0 + R128_TO_REPLAY_GAIN_DB;
    GAIN_RANGE_DB.contains(&gain).then_some(gain)
}

/// タグから音量の正規化に使うゲインとピークを読み取る
///
/// ReplayGainのタグを優先し、ない場合はEBU R128のタグ（Opus・Vorbisコメント）を使う。
/// R128にはピークがないため、ピークはReplayGainのタグからだけ読み取る。
fn extract_replay_gain(tag: &Tag) -> ReplayGain {
    let gain = |replay_gain_key: ItemKey, r128_key: ItemKey| {
        tag.get_string(replay_gain_key)
            .and_then(parse_gain_db)
            .or_else(|| tag.get_string(r128_key).and_then(parse_r128_gain))
    };
    ReplayGain {
        track_gain: gain(ItemKey::ReplayGainTrackGain, ItemKey::R128TrackGain),
        track_peak: tag
            .get_string(ItemKey::ReplayGainTrackPeak)
            .and_then(parse_peak),
        album_gain: gain(ItemKey::ReplayGainAlbumGain, ItemKey::R128AlbumGain),
        album_peak: tag
            .get_string(ItemKey::ReplayGainAlbumPeak)
            .and_then(parse_peak),
    }
}

/// タグから、空でない文字列の値を取得する（空白だけの値は、タグがないものとして扱う）
fn extract_text(tag: &Tag, key: ItemKey) -> Option<String> {
    tag.get_string(key)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
}

/// タグから、並び順に使う値（ソート用のタグ）を取得する（前後の空白は除く。空の値はタグがないものとして扱う）
///
/// ID3v2は`TSOT`・`TSOP`・`TSOA`・`TSO2`、Vorbisコメントは`TITLESORT`・`ARTISTSORT`・`ALBUMSORT`・
/// `ALBUMARTISTSORT`、MP4は`sonm`・`soar`・`soal`・`soaa`。
fn extract_sort_text(tag: &Tag, key: ItemKey) -> Option<String> {
    tag.get_string(key)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// タグからディスク番号を取得する（`1/2`のように総数と一緒に書かれている場合は、番号だけ）
fn extract_disc_number(tag: &Tag) -> Option<i32> {
    tag.get_string(ItemKey::DiscNumber)
        .and_then(|s| {
            s.split('/')
                .next()
                .and_then(|n| n.trim().parse::<i32>().ok())
        })
        .or_else(|| tag.disk().and_then(|d| i32::try_from(d).ok()))
        // 壊れたタグの、負の番号は使わない
        .filter(|number| *number >= 0)
}

/// タグから、複数の値を持てる項目（アーティスト・ジャンル・作曲者・作詞者など）を取得する
///
/// 同じ項目が複数ある場合と、1つの値に`;`で区切って書かれている場合は、値を`; `でつないだ
/// 文字列にする（`multi_value`）。複数の値でない項目は、そのままの文字列（空白だけの値は、タグが
/// ないものとして扱う）。
fn extract_multi_value(tag: &Tag, key: ItemKey) -> Option<String> {
    let items: Vec<&str> = tag.get_strings(key).collect();
    multi_value::display(&items).filter(|value| !value.trim().is_empty())
}

/// タグから、ライブラリ（データベース）に登録する項目を取り出す
///
/// インポート・再スキャンで全ファイルについて読むため、編集画面だけで使う項目（歌詞など）は
/// 取り出さない。
fn library_metadata(tag: &Tag) -> Metadata {
    // 空白だけの値（Vorbisコメントの空の`TITLE=`など）は、タグがないものとして扱う。タイトルが
    // ない曲は、取り込みでファイル名をタイトルにする
    Metadata {
        title: extract_text(tag, ItemKey::TrackTitle),
        artist: extract_multi_value(tag, ItemKey::TrackArtist),
        album: extract_text(tag, ItemKey::AlbumTitle),
        genre: extract_multi_value(tag, ItemKey::Genre),
        year: extract_year(tag),
        track_number: tag.track().and_then(|t| i32::try_from(t).ok()),
        disc_number: extract_disc_number(tag),
        album_artist: extract_album_artist(tag),
        composer: extract_multi_value(tag, ItemKey::Composer),
        title_sort: extract_sort_text(tag, ItemKey::TrackTitleSortOrder),
        artist_sort: extract_sort_text(tag, ItemKey::TrackArtistSortOrder),
        album_sort: extract_sort_text(tag, ItemKey::AlbumTitleSortOrder),
        album_artist_sort: extract_sort_text(tag, ItemKey::AlbumArtistSortOrder),
        // アルバムアーティストのないコンピレーションを、1つのアルバムにまとめるために使う（ADR-093）
        compilation: extract_compilation(tag),
        ..Default::default()
    }
}

/// タグからコンピレーションの印を取得する（印がある時だけ`Some(true)`。ない・外してある時はNone）
///
/// ID3v2は`TCMP`、MP4は`cpil`、Vorbisコメント・APEv2タグは`COMPILATION`。
fn extract_compilation(tag: &Tag) -> Option<bool> {
    tag.get_string(ItemKey::FlagCompilation)
        .map(|value| matches!(value.trim(), "1" | "true" | "TRUE" | "True"))
        .filter(|&compilation| compilation)
}

/// タグから、編集画面で扱うすべての項目を取り出す
fn editor_metadata(tag: &Tag) -> Metadata {
    // BPMは、タグの種類によって整数の項目（ID3v2の`TBPM`・MP4の`tmpo`）か、小数もありうる
    // 項目（Vorbisコメント・APEv2タグの`BPM`）に入っている。どちらも整数に丸めて扱う
    let bpm = tag
        .get_string(ItemKey::IntegerBpm)
        .or_else(|| tag.get_string(ItemKey::Bpm))
        .and_then(|value| value.trim().parse::<f64>().ok())
        .map(|bpm| bpm.round() as i32)
        .filter(|bpm| BPM_RANGE.contains(bpm));
    Metadata {
        track_total: tag.track_total().and_then(|t| i32::try_from(t).ok()),
        disc_total: tag.disk_total().and_then(|t| i32::try_from(t).ok()),
        grouping: extract_text(tag, ItemKey::ContentGroup),
        bpm,
        comment: tag
            .comment()
            .map(|s| s.to_string())
            .filter(|s| !s.trim().is_empty()),
        // 歌詞は、時刻のないもの（ID3v2の`USLT`など）を優先して読む
        lyrics: extract_text(tag, ItemKey::UnsyncLyrics)
            .or_else(|| extract_text(tag, ItemKey::Lyrics)),
        release_date: tag.date().and_then(date_text),
        lyricist: extract_multi_value(tag, ItemKey::Lyricist),
        conductor: extract_multi_value(tag, ItemKey::Conductor),
        remixer: extract_multi_value(tag, ItemKey::Remixer),
        label: extract_label(tag),
        original_date: extract_original_date(tag),
        copyright: extract_text(tag, ItemKey::CopyrightMessage),
        work: extract_text(tag, ItemKey::Work),
        movement: extract_text(tag, ItemKey::Movement),
        ..library_metadata(tag)
    }
}

/// 音楽ファイルのタグから、編集画面で扱うすべての項目を読む（タグがない項目は値なし）
///
/// 作曲者・コメント・歌詞などは、データベースに保存していないため、編集画面を開く時に
/// ファイルから読む。長さ・ビットレートなどは読まない。
pub fn read_file_tags(file_path: &Path) -> AppResult<Metadata> {
    let tagged_file = read_tagged_file(file_path, ParseOptions::new().read_properties(false))?;

    Ok(tagged_file
        .primary_tag()
        .or_else(|| fallback_tag(&tagged_file))
        .map(editor_metadata)
        .unwrap_or_default())
}

/// 音楽ファイルのタグから、表示する歌詞を読む（歌詞がなければ値なし）
///
/// 歌詞の項目が2つある場合（時刻のないもの・そうでないもの）は、時刻付き（LRC形式）のものを
/// 優先する（再生位置に合わせて表示できるため）。どちらも時刻付きでなければ、編集画面と同じく
/// 時刻のないものを優先する。
pub fn read_file_lyrics(file_path: &Path) -> AppResult<Option<String>> {
    let tagged_file = read_tagged_file(file_path, ParseOptions::new().read_properties(false))?;
    let Some(tag) = tagged_file
        .primary_tag()
        .or_else(|| fallback_tag(&tagged_file))
    else {
        return Ok(None);
    };

    let candidates = [
        extract_text(tag, ItemKey::UnsyncLyrics),
        extract_text(tag, ItemKey::Lyrics),
    ];
    let timed = candidates
        .iter()
        .flatten()
        .find(|text| crate::lyrics::has_timestamps(text));
    Ok(timed.or(candidates.iter().flatten().next()).cloned())
}

/// 音楽ファイルに埋め込まれた画像（アルバムアート）
#[derive(Debug, Clone)]
pub struct EmbeddedPicture {
    /// 画像データ
    pub data: Vec<u8>,
    /// MIMEタイプ (image/jpeg, image/png など)
    pub mime_type: String,
}

/// ファイルから一括抽出された情報（メタデータ、時間、ビットレート、サンプルレート）
///
/// 1回のProbe::openで全情報を取得することで、ファイルI/Oを4回→1回に削減する。
pub struct FileInfo {
    pub metadata: Metadata,
    pub duration: Option<i32>,
    pub bitrate: Option<i32>,
    pub sample_rate: Option<i32>,
    pub replay_gain: ReplayGain,
    /// 評価（半分の星の単位。0は評価なし、7は星3.5）
    pub rating: i32,
    /// 作曲者・グループ・コメント・BPM・ビット深度・チャンネル数（解析の項目は含まない。ADR-115）
    pub details: TrackDetails,
    /// 埋め込みのアルバムアート・歌詞があるか（ADR-192）
    pub embedded: EmbeddedContent,
}

/// タグとオーディオの情報から、一覧に使う後から足した項目（作曲者など。ADR-115）を取り出す
///
/// 解析の項目（`analyzed_bpm`・`analyzed_key`）は、ファイルには持たないため、空のまま返す。
fn track_details(
    tag: Option<&Tag>,
    properties: Option<&lofty::properties::FileProperties>,
) -> TrackDetails {
    let editor = tag.map(editor_metadata).unwrap_or_default();
    TrackDetails {
        composer: editor.composer,
        grouping: editor.grouping,
        comment: editor.comment,
        bpm: editor.bpm,
        bit_depth: properties
            .and_then(|p| p.bit_depth())
            .map(i32::from)
            .filter(|bits| *bits > 0),
        channels: properties
            .and_then(|p| p.channels())
            .map(i32::from)
            .filter(|channels| *channels > 0),
        ..Default::default()
    }
}

/// 音楽ファイルから全情報（タグ・長さ・ビットレート・サンプルレート・ReplayGain・評価）を
/// 1回のファイルオープンでまとめて抽出する
pub fn extract_all_file_info(file_path: &Path) -> AppResult<FileInfo> {
    let tagged_file = read_tagged_file(file_path, ParseOptions::new())?;

    // メタデータ抽出
    let tag = tagged_file
        .primary_tag()
        .or_else(|| fallback_tag(&tagged_file));

    let metadata = tag.map(library_metadata).unwrap_or_default();

    let replay_gain = tag.map(extract_replay_gain).unwrap_or_default();
    let rating = tag.map(rating_tag::read_rating).unwrap_or(0);

    // オーディオプロパティ抽出
    let properties = tagged_file.properties();
    // 壊れたファイルの、i32に収まらない値は、上限にする（負の値をDBに入れない）
    let duration = Some(i32::try_from(properties.duration().as_secs()).unwrap_or(i32::MAX));
    let bitrate = properties
        .audio_bitrate()
        .and_then(|b| i32::try_from(b).ok());
    let sample_rate = properties.sample_rate().and_then(|s| i32::try_from(s).ok());
    let details = track_details(tag, Some(properties));
    let embedded = tag.map(embedded_content).unwrap_or_default();

    Ok(FileInfo {
        metadata,
        duration,
        bitrate,
        sample_rate,
        replay_gain,
        rating,
        details,
        embedded,
    })
}

/// 埋め込みのアルバムアート・歌詞があるか（表示する時（`extract_album_art`・`read_file_lyrics`）と同じ決まり）
fn embedded_content(tag: &Tag) -> EmbeddedContent {
    let pictures = tag.pictures();
    EmbeddedContent {
        art: displayed_picture_index(pictures)
            .is_some_and(|index| is_displayable(&pictures[index])),
        lyrics: [ItemKey::UnsyncLyrics, ItemKey::Lyrics]
            .into_iter()
            .any(|key| extract_text(tag, key).is_some()),
    }
}

/// 埋め込める画像・フォルダの画像として読む画像のサイズの上限
pub const MAX_ALBUM_ART_BYTES: u64 = 10 * 1024 * 1024;

/// 表示する埋め込みの画像のサイズの上限
///
/// ほかのアプリが埋め込んだ画像は、`MAX_ALBUM_ART_BYTES`より大きいことがある。表示はするが、
/// とても大きな画像（壊れたタグ・細工されたファイル）を、表示のたびにメモリへ写さないよう、上限を置く
/// （画像のキャッシュの上限の半分。これより大きい画像は、埋め込みの画像がないものとして扱う）。
pub const MAX_DISPLAYED_ART_BYTES: usize = 32 * 1024 * 1024;

/// 中身で判定できない画像（JPEG・PNG以外）を配信する時の種類
const UNKNOWN_IMAGE_MIME_TYPE: &str = "application/octet-stream";

/// タグに書かれた画像の種類のうち、配信する時の`Content-Type`に使うもの（決まった種類だけ）
///
/// タグの文字列は、ファイルを作った人が自由に書ける。そのまま`Content-Type`に使うと、画像でない
/// 種類（`text/html`など）で配信することになるため、画像の種類の一覧にあるものだけを使う。
fn served_image_mime_type(tagged: &str) -> Option<&'static str> {
    match tagged.trim().to_ascii_lowercase().as_str() {
        "image/jpeg" | "image/jpg" => Some("image/jpeg"),
        "image/png" => Some("image/png"),
        "image/gif" => Some("image/gif"),
        "image/bmp" => Some("image/bmp"),
        "image/tiff" => Some("image/tiff"),
        "image/webp" => Some("image/webp"),
        _ => None,
    }
}

/// 画像データの先頭から、画像の種類（MIMEタイプ）を判定する（JPEG・PNGだけを扱う）
///
/// 拡張子ではなく中身で判定する（拡張子と中身が違うファイルを、誤った種類で埋め込まないため）。
pub fn sniff_image_mime_type(data: &[u8]) -> Option<&'static str> {
    const PNG_SIGNATURE: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if data.starts_with(PNG_SIGNATURE) {
        Some("image/png")
    } else {
        None
    }
}

/// 画像の幅と高さ（ピクセル）を読む（JPEG・PNG。読めない場合はNone）
pub fn image_dimensions(data: &[u8]) -> Option<(u32, u32)> {
    let information = match sniff_image_mime_type(data)? {
        "image/png" => PictureInformation::from_png(data).ok()?,
        _ => PictureInformation::from_jpeg(data).ok()?,
    };
    (information.width > 0 && information.height > 0)
        .then_some((information.width, information.height))
}

/// アルバムアートとして表示する画像の位置（フロントカバー。なければ最初の画像）
fn displayed_picture_index(pictures: &[Picture]) -> Option<usize> {
    pictures
        .iter()
        .position(|p| p.pic_type() == PictureType::CoverFront)
        .or(if pictures.is_empty() { None } else { Some(0) })
}

/// 音楽ファイルからアルバムアートを抽出
pub fn extract_album_art(file_path: &Path) -> AppResult<Option<EmbeddedPicture>> {
    let tagged_file = read_tagged_file(file_path, ParseOptions::new().read_properties(false))?;

    let tag = tagged_file
        .primary_tag()
        .or_else(|| fallback_tag(&tagged_file));

    Ok(tag.and_then(|tag| {
        let pictures = tag.pictures();
        let picture = &pictures[displayed_picture_index(pictures)?];
        let embedded = embedded_picture(picture);
        if embedded.is_none() {
            log::warn!(
                "Embedded picture is too large to display ({} bytes): {}",
                picture.data().len(),
                file_path.display()
            );
        }
        embedded
    }))
}

/// 表示できる大きさの画像か（`MAX_DISPLAYED_ART_BYTES`まで）
fn is_displayable(picture: &Picture) -> bool {
    picture.data().len() <= MAX_DISPLAYED_ART_BYTES
}

/// 表示する画像にする（表示できない大きさの画像はNone）
fn embedded_picture(picture: &Picture) -> Option<EmbeddedPicture> {
    is_displayable(picture).then(|| EmbeddedPicture {
        data: picture.data().to_vec(),
        mime_type: picture_mime_type(picture),
    })
}

/// 埋め込みの画像の種類（MIMEタイプ。配信する時の`Content-Type`・情報の表示に使う）
///
/// 中身で判定する。ほかのアプリが書いたタグには、`image/jpg`・`JPG`のような正しくない種類が
/// 書かれていることがあり、そのまま使うとWebViewが表示しないため。中身で判定できない画像
/// （JPEG・PNG以外）だけ、タグに書かれた種類を使う（画像の種類の一覧にあるものだけ。
/// `served_image_mime_type`）。どちらでも決まらない画像は、種類の分からないデータとして配信する。
fn picture_mime_type(picture: &Picture) -> String {
    sniff_image_mime_type(picture.data())
        .or_else(|| {
            picture
                .mime_type()
                .and_then(|tagged| served_image_mime_type(&tagged.to_string()))
        })
        .unwrap_or(UNKNOWN_IMAGE_MIME_TYPE)
        .to_string()
}

/// 画像を、アルバムアートとして音楽ファイルに埋め込む
///
/// 表示している画像（フロントカバー。なければ最初の画像）を置き換える。裏ジャケットなどの
/// ほかの画像は残す。画像は、JPEG・PNGで、`MAX_ALBUM_ART_BYTES`以下であること。
pub fn set_file_album_art(file_path: &Path, picture: &EmbeddedPicture) -> AppResult<()> {
    let mime_type = validate_album_art(&picture.data)?;

    modify_file_tag(file_path, |tag| {
        let new_picture = Picture::unchecked(picture.data.clone())
            .pic_type(PictureType::CoverFront)
            .mime_type(mime_type)
            .build();
        match displayed_picture_index(tag.pictures()) {
            Some(index) => tag.set_picture(index, new_picture),
            None => tag.push_picture(new_picture),
        }
    })
}

/// 埋め込む画像を検証し、タグに書く画像の種類を返す
fn validate_album_art(data: &[u8]) -> AppResult<MimeType> {
    if data.len() as u64 > MAX_ALBUM_ART_BYTES {
        return Err(AppError::Validation(format!(
            "{}（{}MBまで）",
            crate::error::reason::IMAGE_TOO_LARGE,
            MAX_ALBUM_ART_BYTES / (1024 * 1024)
        )));
    }
    match sniff_image_mime_type(data) {
        Some("image/png") => Ok(MimeType::Png),
        Some(_) => Ok(MimeType::Jpeg),
        None => Err(AppError::Validation(
            crate::error::reason::IMAGE_NOT_JPEG_OR_PNG.to_string(),
        )),
    }
}

/// 音楽ファイルから、埋め込みの画像をすべて取り除く
///
/// 表示している画像だけを取り除くと、残った画像（裏ジャケットなど）がアルバムアートとして
/// 表示されるため、すべてのタグのすべての画像を取り除く。
///
/// @returns 画像を取り除いたか（埋め込みの画像がないファイルは書き換えず、falseを返す）
pub fn remove_file_album_art(file_path: &Path) -> AppResult<bool> {
    let mut tagged_file = read_tagged_file(file_path, ParseOptions::new())?;

    let tag_types: Vec<TagType> = tagged_file
        .tags()
        .iter()
        .filter(|tag| !tag.pictures().is_empty())
        .map(|tag| tag.tag_type())
        .collect();
    if tag_types.is_empty() {
        return Ok(false);
    }

    for tag_type in tag_types {
        if let Some(tag) = tagged_file.tag_mut(tag_type) {
            while !tag.pictures().is_empty() {
                tag.remove_picture(0);
            }
        }
    }

    save_tagged_file(&tagged_file, file_path)?;
    Ok(true)
}

/// メタデータをバリデーション
pub fn validate_metadata(metadata: &Metadata) -> AppResult<()> {
    // 年のバリデーション
    if let Some(year) = metadata.year
        && !YEAR_RANGE.contains(&year)
    {
        return Err(AppError::Validation(
            crate::error::reason::YEAR_OUT_OF_RANGE.to_string(),
        ));
    }

    // 発売日・最初に発売された日のバリデーション
    for date in [&metadata.release_date, &metadata.original_date]
        .into_iter()
        .flatten()
    {
        if parse_date(date).is_none() {
            return Err(AppError::Validation(
                crate::error::reason::DATE_INVALID.to_string(),
            ));
        }
    }

    // トラック番号・ディスク番号と、その総数のバリデーション
    for (value, name) in [
        (metadata.track_number, "トラック番号"),
        (metadata.track_total, "トラックの総数"),
        (metadata.disc_number, "ディスク番号"),
        (metadata.disc_total, "ディスクの総数"),
    ] {
        if let Some(value) = value
            && !NUMBER_RANGE.contains(&value)
        {
            return Err(AppError::Validation(format!(
                "{}は1から999の範囲で指定してください",
                name
            )));
        }
    }

    if let Some(bpm) = metadata.bpm
        && !BPM_RANGE.contains(&bpm)
    {
        return Err(AppError::Validation(
            crate::error::reason::BPM_OUT_OF_RANGE.to_string(),
        ));
    }

    Ok(())
}

/// 音楽ファイルのタグを書き換えて保存する
///
/// タグがないファイルには、その形式の既定のタグを作る。
fn modify_file_tag(file_path: &Path, modify: impl FnOnce(&mut Tag)) -> AppResult<()> {
    modify_file_tag_of_type(file_path, |tag, _| {
        modify(tag);
        Ok(true)
    })
    .map(|_| ())
}

/// 音楽ファイルのタグを書き換えて保存する（書き換える処理に、ファイルの形式も渡す）
///
/// 書き換える処理は、タグを変えたかを返す。変えなかった場合と、エラーを返した場合は、保存しない。
/// @returns ファイルへ保存したか
fn modify_file_tag_of_type(
    file_path: &Path,
    modify: impl FnOnce(&mut Tag, FileType) -> AppResult<bool>,
) -> AppResult<bool> {
    // ファイルを読み込み
    let mut tagged_file = read_tagged_file(file_path, ParseOptions::new())?;
    let file_type = tagged_file.file_type();

    let tag = ensure_primary_tag(&mut tagged_file)?;
    if !modify(tag, file_type)? {
        return Ok(false);
    }

    mirror_primary_tag(&mut tagged_file);
    save_tagged_file(&tagged_file, file_path)?;
    Ok(true)
}

/// 既定のタグを取り出す（ない場合は作る）
///
/// 別の種類のタグだけがある場合（WAVのRIFF INFO、AIFFのテキストチャンクなど）は、その内容を
/// 引き継ぐ（読み取りでは既定のタグを優先するため、引き継がないと、評価だけを書いた後に
/// タイトル・アーティストなどが読めなくなる）。
fn ensure_primary_tag(tagged_file: &mut TaggedFile) -> AppResult<&mut Tag> {
    if tagged_file.primary_tag().is_none() {
        let tag_type = tagged_file.primary_tag_type();
        let mut tag = fallback_tag(tagged_file)
            .cloned()
            .unwrap_or_else(|| Tag::new(tag_type));
        tag.re_map(tag_type);
        tagged_file.insert_tag(tag);
    }
    tagged_file
        .primary_tag_mut()
        .ok_or_else(|| AppError::Metadata("タグの作成に失敗しました".to_string()))
}

/// 読むだけにして、書き換えないタグか（MP3のLyrics3）
///
/// Lyrics3は、歌詞のための古いタグで、loftyが0.26から読むようになった。このアプリは、歌詞を
/// 既定のタグ（ID3v2）と`.lrc`のファイルで扱う。ほかのタグと同じに、既定のタグの内容で作り直すと、
/// Lyrics3にだけ入っている歌詞・情報が消えるため、ファイルにあるままにする（ADR-172）。
fn is_left_untouched(tag_type: TagType) -> bool {
    matches!(tag_type, TagType::Lyrics3 | TagType::Lyrics3v2)
}

/// 既定のタグがない時に、代わりに読むタグ（ファイルの最初のタグ）
///
/// Lyrics3は使わない（`is_left_untouched`。Lyrics3だけを持つMP3は、0.25までと同じく、タグのない
/// ファイルとして扱う。歌詞だけを、Lyrics3から出すことはしない）。
fn fallback_tag(tagged_file: &TaggedFile) -> Option<&Tag> {
    tagged_file
        .tags()
        .iter()
        .find(|tag| !is_left_untouched(tag.tag_type()))
}

/// 既定のタグの内容を、ファイルにあるほかの書き込めるタグへ写す
///
/// 書き換えるのは既定のタグ（MP3・WAV・AIFFはID3v2）だけのため、写さないと、同じファイルの
/// ほかのタグ（MP3のID3v1・APEv2、WAVのRIFF INFO、AIFFのテキストチャンク、WavPack・APEの
/// ID3v1）が、編集する前の内容のまま残る。それらを先に読む機器では、古いタイトルなどが出る。
/// ほかのタグは、既定のタグの項目のうち、その種類のタグに書ける項目だけで作り直す（書けない項目・
/// そのタグにしかなかった項目はなくなる）。アーティスト・ジャンルの複数の値は、`; `でつないだ
/// 1つの値にする（`join_multiple_values`）。画像は、そのタグにもともと画像があった場合だけ写す
/// （MP3のAPEv2に、同じ画像をもう1つ足さない）。ID3v1は文字をLatin-1で書くため、日本語などの
/// 文字は`?`になる。ファイルになかった種類のタグは作らない（ADR-075）。Lyrics3には写さない
/// （`is_left_untouched`）。
fn mirror_primary_tag(tagged_file: &mut TaggedFile) {
    let primary_type = tagged_file.primary_tag_type();
    let Some(primary) = tagged_file.primary_tag() else {
        return;
    };
    let mirrored: Vec<Tag> = tagged_file
        .tags()
        .iter()
        .filter(|other| {
            other.tag_type() != primary_type
                && !is_left_untouched(other.tag_type())
                && tagged_file.tag_support(other.tag_type()).is_writable()
        })
        .map(|other| {
            // `Tag::re_map`は、既定のタグの形式ごとの項目を捨てる時に警告のログを出すため、
            // 項目を1つずつ移す（書けない項目は`push`が入れない）
            let mut tag = Tag::new(other.tag_type());
            for item in primary.items() {
                tag.push(item.clone());
            }
            join_multiple_values(&mut tag);
            if !other.pictures().is_empty() {
                for picture in primary.pictures() {
                    tag.push_picture(picture.clone());
                }
            }
            tag
        })
        .collect();
    for tag in mirrored {
        tagged_file.insert_tag(tag);
    }
}

/// ゲイン（dB）を、ReplayGainのタグの値にする（`-6.48 dB`）
fn format_gain_db(gain: f64) -> String {
    format!("{:+.2} dB", gain)
}

/// ピークを、ReplayGainのタグの値にする（`0.988769`）
fn format_peak(peak: f64) -> String {
    format!("{:.6}", peak)
}

/// ゲイン（ReplayGainの基準のdB）を、EBU R128のタグの値（Q7.8の整数）にする
fn format_r128_gain(gain: f64) -> String {
    let q78 = ((gain - R128_TO_REPLAY_GAIN_DB) * 256.0).round();
    (q78.clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16).to_string()
}

/// タグに、ゲインとピークを書く（値のある項目だけ）
///
/// Opusは、Opusの決まり（RFC 7845）に合わせて、`R128_TRACK_GAIN`・`R128_ALBUM_GAIN`で書く
/// （ピークの項目はない）。読む時に優先する`REPLAYGAIN_*`が残っていると、書いた値が使われないため、
/// 書いた項目に対応する`REPLAYGAIN_*`は取り除く。
/// @returns タグを変えたか（すでに同じ値が書かれていれば、変えない）
fn set_tag_replay_gain(tag: &mut Tag, file_type: FileType, values: &ReplayGain) -> AppResult<bool> {
    /// 項目を書く（同じ値が書かれていれば、何もしない）
    fn insert(tag: &mut Tag, key: ItemKey, value: String) -> AppResult<bool> {
        if tag.get_string(key) == Some(value.as_str()) {
            Ok(false)
        } else if tag.insert_text(key, value) {
            Ok(true)
        } else {
            Err(AppError::Metadata(
                "この形式のタグには、音量の情報を書き込めません".to_string(),
            ))
        }
    }
    let mut changed = false;

    if file_type == FileType::Opus {
        let gains = [
            (
                values.track_gain,
                ItemKey::R128TrackGain,
                [ItemKey::ReplayGainTrackGain, ItemKey::ReplayGainTrackPeak],
            ),
            (
                values.album_gain,
                ItemKey::R128AlbumGain,
                [ItemKey::ReplayGainAlbumGain, ItemKey::ReplayGainAlbumPeak],
            ),
        ];
        for (gain, key, replaced) in gains {
            let Some(gain) = gain else { continue };
            changed |= insert(tag, key, format_r128_gain(gain))?;
            for key in replaced {
                if tag.get(key).is_some() {
                    tag.remove_key(key);
                    changed = true;
                }
            }
        }
        return Ok(changed);
    }

    let items = [
        (
            values.track_gain.map(format_gain_db),
            ItemKey::ReplayGainTrackGain,
        ),
        (
            values.track_peak.map(format_peak),
            ItemKey::ReplayGainTrackPeak,
        ),
        (
            values.album_gain.map(format_gain_db),
            ItemKey::ReplayGainAlbumGain,
        ),
        (
            values.album_peak.map(format_peak),
            ItemKey::ReplayGainAlbumPeak,
        ),
    ];
    for (value, key) in items {
        if let Some(value) = value {
            changed |= insert(tag, key, value)?;
        }
    }
    Ok(changed)
}

/// 音楽ファイルに、解析したゲインとピークを書き込む（値のある項目だけ。ほかのタグは変えない）
///
/// すでに同じ値が書かれているファイルには、書き込まない（ファイルを変えない）。
/// @returns 書き込んだ後に、ファイルのタグから読めるゲインとピーク（データベースに記録する値）と、
///   ファイルへ書き込んだか
pub fn update_file_replay_gain(
    file_path: &Path,
    values: &ReplayGain,
) -> AppResult<(ReplayGain, bool)> {
    let finite = [
        values.track_gain,
        values.track_peak,
        values.album_gain,
        values.album_peak,
    ]
    .into_iter()
    .flatten()
    .all(f64::is_finite);
    if !finite {
        return Err(AppError::Validation(
            "音量の値が正しくありません".to_string(),
        ));
    }

    let written = modify_file_tag_of_type(file_path, |tag, file_type| {
        set_tag_replay_gain(tag, file_type, values)
    })?;
    Ok((read_file_replay_gain(file_path)?, written))
}

/// 音楽ファイルのタグを、別のファイル（形式を変換したファイル）へ写す
///
/// アプリが扱う項目（編集画面の項目・評価・ゲインとピーク・表示するアルバムアート）を、
/// 変換先の形式のタグの書き方で書く。変換先には、まだタグがないものとして扱う。
/// 入力の検証（文字数など）はしない（元のファイルにある値を、そのまま写す）。
pub fn copy_file_tags(source: &Path, destination: &Path) -> AppResult<()> {
    let tagged_file = read_tagged_file(source, ParseOptions::new().read_properties(false))?;
    let Some(tag) = tagged_file
        .primary_tag()
        .or_else(|| fallback_tag(&tagged_file))
    else {
        return Ok(());
    };
    let metadata = editor_metadata(tag);
    let rating = rating_tag::read_rating(tag);
    let replay_gain = extract_replay_gain(tag);
    let pictures = tag.pictures();
    let picture = displayed_picture_index(pictures).map(|index| pictures[index].clone());

    modify_file_tag_of_type(destination, |tag, file_type| {
        apply_metadata(tag, &metadata, false);
        rating_tag::set_rating(tag, rating);
        set_tag_replay_gain(tag, file_type, &replay_gain)?;
        if let Some(picture) = picture {
            tag.push_picture(picture);
        }
        Ok(true)
    })
    .map(|_| ())
}

/// 音楽ファイルのタグから、ゲインとピークを読む
pub fn read_file_replay_gain(file_path: &Path) -> AppResult<ReplayGain> {
    let tagged_file = read_tagged_file(file_path, ParseOptions::new().read_cover_art(false))?;
    let tag = tagged_file
        .primary_tag()
        .or_else(|| fallback_tag(&tagged_file));
    Ok(tag.map(extract_replay_gain).unwrap_or_default())
}

/// 文字列の項目の書き換え方
enum TextChange<'a> {
    Set(&'a str),
    Remove,
    Keep,
}

/// 文字列の項目を、どう書き換えるかを決める
///
/// 値があればその値にする。空の値は、項目を取り除く指定として扱う（タグの一括ツールで、
/// 置換の結果が空になった場合）。値がなければ、`clear_missing`の時だけ取り除く。
fn text_change(value: &Option<String>, clear_missing: bool) -> TextChange<'_> {
    match value.as_deref() {
        Some(value) if !value.is_empty() => TextChange::Set(value),
        Some(_) => TextChange::Remove,
        None if clear_missing => TextChange::Remove,
        None => TextChange::Keep,
    }
}

/// タグの文字列の項目を書き換える（`text_change`を参照）
///
/// 画面に出している値と同じなら、タグを変えない（1曲の編集は、すべての項目を渡すため。同じ項目が
/// 複数あるタグでは、画面に出すのは最初の値だけで、書き直すと2つ目以降の値が消える）。
fn apply_text(tag: &mut Tag, key: ItemKey, value: &Option<String>, clear_missing: bool) {
    match text_change(value, clear_missing) {
        TextChange::Set(value)
            if extract_text(tag, key).as_deref().map(str::trim) == Some(value.trim()) => {}
        TextChange::Set(value) => {
            tag.insert_text(key, value.to_string());
        }
        TextChange::Remove => tag.remove_key(key),
        TextChange::Keep => {}
    }
}

/// タグの、複数の値を持てる項目（アーティスト・ジャンル・作曲者・作詞者など）を書き換える
///
/// 値は、`;`で区切った文字列で受け取る。タグの今の値と同じなら、タグを変えない（書かれていた
/// 形のまま残す）。違う場合は、タグが「1つの値に`;`で区切って書く」形ならその形で、そうでなければ
/// 値ごとの項目として書く（形式ごとの書き方は、loftyが決める。Vorbisコメントは同じ項目を複数、
/// ID3v2.4は区切り付きの値、MP4は複数の値）。
fn apply_multi_value(tag: &mut Tag, key: ItemKey, value: &Option<String>, clear_missing: bool) {
    let text = match text_change(value, clear_missing) {
        TextChange::Set(text) => text,
        TextChange::Remove => {
            tag.remove_key(key);
            return;
        }
        TextChange::Keep => return,
    };

    let values = multi_value::split(text);
    let current: Vec<String> = tag.get_strings(key).map(str::to_string).collect();
    if values == multi_value::values_of(current.iter().map(String::as_str)) {
        return;
    }

    let was_joined =
        matches!(current.as_slice(), [single] if single.contains(multi_value::SEPARATOR));
    tag.remove_key(key);
    match values.as_slice() {
        // `;`だけの値は、値がないものとして扱う
        [] => {}
        // 複数の値でなければ、渡された文字列をそのまま書く
        [_] if !text.contains(multi_value::SEPARATOR) => {
            tag.insert_text(key, text.to_string());
        }
        _ if values.len() == 1 || was_joined => {
            tag.insert_text(key, multi_value::join(&values));
        }
        _ => {
            for value in values {
                tag.push(TagItem::new(key, ItemValue::Text(value)));
            }
        }
    }
}

/// タグのレーベルを書き換える（`LABEL_KEYS`を参照）
///
/// `PUBLISHER`だけがあるVorbisコメントでは、`PUBLISHER`を書き換える（同じ値を、別の項目へ
/// 移さない）。取り除く時は、どちらも取り除く。
fn apply_label(tag: &mut Tag, value: &Option<String>, clear_missing: bool) {
    if let TextChange::Remove = text_change(value, clear_missing) {
        LABEL_KEYS.into_iter().for_each(|key| tag.remove_key(key));
        return;
    }
    let key = LABEL_KEYS
        .into_iter()
        .find(|key| extract_multi_value(tag, *key).is_some())
        .unwrap_or(ItemKey::Label);
    apply_multi_value(tag, key, value, clear_missing);
}

/// タグの、最初に発売された日を書き換える
///
/// 画面に出している値と同じなら、タグを変えない（時刻・`ORIGINALYEAR`などを残す）。日付として
/// 読めず、画面に出していない値（`Spring 1999`など）は、欄が空のまま保存しても取り除かない。
fn apply_original_date(tag: &mut Tag, value: &Option<String>, clear_missing: bool) {
    let current = extract_original_date(tag);
    match value {
        Some(_) if *value == current => {}
        Some(value) => {
            tag.insert_text(ItemKey::OriginalReleaseDate, value.clone());
        }
        None if clear_missing && current.is_some() => {
            tag.remove_key(ItemKey::OriginalReleaseDate);
        }
        None => {}
    }
}

/// タグにメタデータを反映する
///
/// 値がある項目はその値にする。`clear_missing`がtrueなら、値がない項目をタグから取り除く
/// （1曲の編集で、欄を空にして保存した場合。編集画面は、すべての項目の値を渡す）。
/// falseなら、値がない項目は変えない（一括編集・データベースの内容の書き出し）。
/// アーティスト・ジャンル・作曲者などは、`;`で区切ると複数の値になる（`apply_multi_value`）。
/// 文字列の項目（コメント・歌詞を除く）は、空の値を「取り除く」指定として扱う
/// （タグの一括ツールで、置換の結果が空になった場合。`text_change`を参照）。
fn apply_metadata(tag: &mut Tag, metadata: &Metadata, clear_missing: bool) {
    match text_change(&metadata.title, clear_missing) {
        TextChange::Set(title) => tag.set_title(title.to_string()),
        TextChange::Remove => tag.remove_title(),
        TextChange::Keep => {}
    }

    apply_multi_value(tag, ItemKey::TrackArtist, &metadata.artist, clear_missing);

    match text_change(&metadata.album, clear_missing) {
        TextChange::Set(album) => tag.set_album(album.to_string()),
        TextChange::Remove => tag.remove_album(),
        TextChange::Keep => {}
    }

    apply_multi_value(tag, ItemKey::Genre, &metadata.genre, clear_missing);

    let release_date = metadata.release_date.as_deref().and_then(parse_date);
    match (release_date, metadata.year) {
        // 発売日（月日まで含む値）があれば、年より優先する。今の値と同じなら、時刻を残すため変えない
        (Some(release_date), _) => {
            if tag.date().and_then(date_text) != date_text(release_date) {
                tag.set_date(release_date);
            }
        }
        (None, Some(year)) => {
            // lofty 0.24 で set_year が廃止されたため date/Timestamp を使う。
            // 既存の月日などを消さないよう、現在の Timestamp の年だけを差し替える。
            let mut timestamp = tag.date().unwrap_or_default();
            timestamp.year = year as u16;
            tag.set_date(timestamp);
        }
        (None, None) if clear_missing => tag.remove_date(),
        (None, None) => {}
    }

    match metadata.track_number {
        Some(track_number) => tag.set_track(track_number as u32),
        None if clear_missing => tag.remove_track(),
        None => {}
    }

    match metadata.track_total {
        Some(track_total) => tag.set_track_total(track_total as u32),
        None if clear_missing => tag.remove_track_total(),
        None => {}
    }

    match metadata.disc_number {
        Some(disc_number) => tag.set_disk(disc_number as u32),
        None if clear_missing => tag.remove_disk(),
        None => {}
    }

    match metadata.disc_total {
        Some(disc_total) => tag.set_disk_total(disc_total as u32),
        None if clear_missing => tag.remove_disk_total(),
        None => {}
    }

    apply_text(
        tag,
        ItemKey::AlbumArtist,
        &metadata.album_artist,
        clear_missing,
    );
    apply_multi_value(tag, ItemKey::Composer, &metadata.composer, clear_missing);
    apply_text(
        tag,
        ItemKey::ContentGroup,
        &metadata.grouping,
        clear_missing,
    );
    for (key, value) in [
        (ItemKey::TrackTitleSortOrder, &metadata.title_sort),
        (ItemKey::TrackArtistSortOrder, &metadata.artist_sort),
        (ItemKey::AlbumTitleSortOrder, &metadata.album_sort),
        (ItemKey::AlbumArtistSortOrder, &metadata.album_artist_sort),
    ] {
        apply_text(tag, key, value, clear_missing);
    }
    for (key, value) in [
        (ItemKey::Lyricist, &metadata.lyricist),
        (ItemKey::Conductor, &metadata.conductor),
        (ItemKey::Remixer, &metadata.remixer),
    ] {
        apply_multi_value(tag, key, value, clear_missing);
    }
    apply_label(tag, &metadata.label, clear_missing);
    apply_original_date(tag, &metadata.original_date, clear_missing);
    for (key, value) in [
        (ItemKey::CopyrightMessage, &metadata.copyright),
        (ItemKey::Work, &metadata.work),
        (ItemKey::Movement, &metadata.movement),
    ] {
        apply_text(tag, key, value, clear_missing);
    }

    match &metadata.comment {
        Some(comment) => tag.set_comment(comment.clone()),
        None if clear_missing => tag.remove_comment(),
        None => {}
    }

    // BPM: タグの種類によって、整数の項目（ID3v2・MP4）か、もう一方の項目（Vorbisコメント）に書く。
    // APEv2タグは、loftyに対応する項目がないため、検査なしで入れる（保存時に`ape_tag`が書く）
    if metadata.bpm.is_some() || clear_missing {
        tag.remove_key(ItemKey::IntegerBpm);
        tag.remove_key(ItemKey::Bpm);
    }
    if let Some(bpm) = metadata.bpm
        && !tag.insert_text(ItemKey::IntegerBpm, bpm.to_string())
        && !tag.insert_text(ItemKey::Bpm, bpm.to_string())
        && tag.tag_type() == TagType::Ape
    {
        tag.insert_unchecked(TagItem::new(ItemKey::Bpm, ItemValue::Text(bpm.to_string())));
    }

    // コンピレーション: 印を付ける時だけ値を書き、外す時は項目ごと取り除く
    match metadata.compilation {
        Some(true) => {
            tag.insert_text(ItemKey::FlagCompilation, "1".to_string());
        }
        Some(false) => tag.remove_key(ItemKey::FlagCompilation),
        None if clear_missing => tag.remove_key(ItemKey::FlagCompilation),
        None => {}
    }

    // 歌詞: 時刻のない歌詞として書く。ID3v2は`USLT`（`UnsyncLyrics`）だけを持てるため、
    // 歌詞の項目（Vorbisコメントの`LYRICS`・MP4の`©lyr`）に書けない場合はそちらへ書く
    if metadata.lyrics.is_some() || clear_missing {
        tag.remove_key(ItemKey::Lyrics);
        tag.remove_key(ItemKey::UnsyncLyrics);
    }
    if let Some(lyrics) = &metadata.lyrics
        && !tag.insert_text(ItemKey::Lyrics, lyrics.clone())
    {
        tag.insert_text(ItemKey::UnsyncLyrics, lyrics.clone());
    }
}

/// 音楽ファイルのメタデータを更新
///
/// `clear_missing`の意味は`apply_metadata`を参照。
/// @returns 書き込みの前後の、タグの値（変わった項目だけ。後から元に戻すために記録する。ADR-178）
pub fn update_file_metadata(
    file_path: &Path,
    metadata: &Metadata,
    clear_missing: bool,
) -> AppResult<TagEdit> {
    // メタデータをバリデーション
    validate_metadata(metadata)?;

    let mut file = OpenedTags::open(file_path)?;
    apply_metadata(file.primary_tag_mut()?, metadata, clear_missing);
    file.save(file_path)
}

/// 音楽ファイルの評価を更新（0は評価のタグを取り除く）
pub fn update_file_rating(file_path: &Path, rating: i32) -> AppResult<()> {
    validate_rating(rating)?;

    modify_file_tag(file_path, |tag| rating_tag::set_rating(tag, rating))
}

/// 評価をバリデーション
pub fn validate_rating(rating: i32) -> AppResult<()> {
    if !rating_tag::RATING_RANGE.contains(&rating) {
        return Err(AppError::Validation(
            crate::error::reason::RATING_INVALID.to_string(),
        ));
    }
    Ok(())
}

/// テスト用の小さな画像・音楽ファイル（アルバムアートのテストで共有する）
#[cfg(test)]
pub(crate) mod test_images {
    use std::path::Path;

    /// 幅と高さだけを持つPNG（ヘッダーのみ。表示はできない）
    pub fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
        // ビット深度8・RGB・圧縮/フィルター/インターレースなし + CRC（検証されない）
        bytes.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
        bytes
    }

    /// 幅と高さだけを持つJPEG（ヘッダーのみ。表示はできない）
    pub fn jpeg(width: u16, height: u16) -> Vec<u8> {
        // SOI + APP0（JFIF）
        let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        bytes.extend_from_slice(b"JFIF\0");
        bytes.extend_from_slice(&[1, 1, 0, 0, 1, 0, 1, 0, 0]);
        // SOF0（精度8ビット・高さ・幅・3成分）
        bytes.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 8]);
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
        // EOI
        bytes.extend_from_slice(&[0xFF, 0xD9]);
        bytes
    }

    /// 最小のWAVファイル（無音・タグなし）を作る
    pub fn write_wav(path: &Path) {
        let samples: u32 = 16;
        let data_len = samples * 2;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&1u16.to_le_bytes()); // モノラル
        bytes.extend_from_slice(&8000u32.to_le_bytes());
        bytes.extend_from_slice(&16000u32.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.extend(std::iter::repeat_n(0u8, data_len as usize));
        std::fs::write(path, bytes).unwrap();
    }
}

#[cfg(test)]
mod tests;
