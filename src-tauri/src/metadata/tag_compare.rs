//! 2つのファイルのタグを比べて、違う項目だけを写す処理（ADR-195）
//!
//! 転送先デバイスの側で変えられたタグを、ライブラリのファイルへ反映するために使う。値は、編集画面に
//! 出す形（`Metadata`）で比べる。ファイルの形式が違う（転送する時にAACへ変換した）曲でも、同じ形で
//! 比べられる。

use super::tag_edit::{OpenedTags, can_hold};
use super::{TagEdit, TagField, editor_metadata, fallback_tag, read_tagged_file};
use super::{validate_metadata, validate_rating};
use crate::error::{AppError, AppResult};
use crate::models::Metadata;
use crate::rating_tag;
use lofty::config::ParseOptions;
use lofty::file::TaggedFileExt;
use lofty::tag::TagType;
use serde::Serialize;
use serde_json::{Map, Value};
use std::path::Path;

/// 比べるために読んだ、1つのファイルのタグ
#[derive(Debug, Clone)]
pub struct ComparableTags {
    /// `Metadata`の項目（キーは、画面へ渡す時と同じ名前。`TagField`の名前と同じ）
    values: Map<String, Value>,
    /// 評価（半分の星の単位。0は評価なし）
    rating: i32,
    /// 既定のタグの種類（この種類に書けない項目は、比べない）
    tag_type: TagType,
}

/// 値の違う項目（値がなければNone）
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TagValueDifference {
    pub field: TagField,
    /// ライブラリの側の値
    pub library: Option<String>,
    /// デバイスの側の値
    pub device: Option<String>,
}

/// 評価の違い（半分の星の単位。0は評価なし）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RatingDifference {
    pub library: i32,
    pub device: i32,
}

/// 2つのファイルのタグの違い
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TagDifferences {
    /// 値の違う項目（画面に出す順）
    pub fields: Vec<TagValueDifference>,
    pub rating: Option<RatingDifference>,
}

impl TagDifferences {
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.rating.is_none()
    }
}

/// `Metadata`の中の、この項目の名前
fn metadata_keys(field: TagField) -> Vec<String> {
    let name = match serde_json::to_value(field) {
        Ok(Value::String(name)) => name,
        _ => return Vec::new(),
    };
    match field {
        // 年と発売日は、同じタグの項目（ADR-185）。月日まで分かる方を先に見る
        TagField::Year => vec!["releaseDate".to_string(), name],
        _ => vec![name],
    }
}

/// 値があるか（空の文字列と、番号の`0`は、値がないものとする）
///
/// 番号の`0`は、総数だけを持つ曲で読める（ID3v2とMP4は、番号と総数を1つの項目に書くため、`0/12`になる）。
fn has_value(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => !text.trim().is_empty(),
        Value::Number(number) => number.as_i64() != Some(0),
        _ => true,
    }
}

/// 音楽ファイルのタグを、比べるために読む（画像は読まない）
pub fn read_comparable_tags(file_path: &Path) -> AppResult<ComparableTags> {
    let options = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false);
    let tagged_file = read_tagged_file(file_path, options)?;
    let tag = tagged_file
        .primary_tag()
        .or_else(|| fallback_tag(&tagged_file));
    let metadata = tag.map(editor_metadata).unwrap_or_default();
    let Ok(Value::Object(mut values)) = serde_json::to_value(metadata) else {
        return Err(AppError::Metadata(
            "タグの値を比べられる形にできませんでした".to_string(),
        ));
    };
    values.retain(|_, value| has_value(value));
    Ok(ComparableTags {
        values,
        rating: tag.map_or(0, rating_tag::read_rating),
        tag_type: tagged_file.primary_tag_type(),
    })
}

impl ComparableTags {
    /// 項目の値を、画面に出す文字列にする（値がなければNone。コンピレーションの印は`1`）
    fn text(&self, field: TagField) -> Option<String> {
        metadata_keys(field)
            .iter()
            .find_map(|key| match self.values.get(key)? {
                Value::String(text) => Some(text.clone()),
                Value::Number(number) => Some(number.to_string()),
                Value::Bool(true) => Some("1".to_string()),
                _ => None,
            })
    }

    /// この種類のタグに、この項目を書けるか
    fn can_hold(&self, field: TagField) -> bool {
        field.keys().iter().any(|key| can_hold(self.tag_type, *key))
    }

    /// 選んだ項目だけの`Metadata`にする（年は、発売日があればそれだけにする）
    fn pick(&self, fields: &[TagField]) -> AppResult<Metadata> {
        let picked: Map<String, Value> = fields
            .iter()
            .filter_map(|field| {
                metadata_keys(*field).into_iter().find_map(|key| {
                    let value = self.values.get(&key)?;
                    Some((key, value.clone()))
                })
            })
            .collect();
        serde_json::from_value(Value::Object(picked))
            .map_err(|e| AppError::Metadata(format!("タグの値を読めませんでした: {}", e)))
    }
}

/// ライブラリのファイルと、デバイスのファイルのタグを比べる
///
/// 前後の空白だけの違いは、違いとしない（書き込みでも、同じ値として扱う）。どちらかのファイルの
/// 形式のタグに書けない項目は、比べない（変換した曲で、変換先に書けなかった項目を「デバイスで
/// 消された」としない）。
pub fn compare_tags(library: &ComparableTags, device: &ComparableTags) -> TagDifferences {
    let fields = TagField::ALL
        .into_iter()
        .filter(|field| library.can_hold(*field) && device.can_hold(*field))
        .filter_map(|field| {
            let (library, device) = (library.text(field), device.text(field));
            let is_same = library.as_deref().map(str::trim) == device.as_deref().map(str::trim);
            (!is_same).then_some(TagValueDifference {
                field,
                library,
                device,
            })
        })
        .collect();
    TagDifferences {
        fields,
        rating: (library.rating != device.rating).then_some(RatingDifference {
            library: library.rating,
            device: device.rating,
        }),
    }
}

/// 違う項目だけを、`source`の値にそろえて、ファイルのタグへ書く
///
/// `source`に値のない項目は、タグから取り除く。ほかの項目・画像・音声には触れない。
/// 書く値が、編集画面で保存できない値（長すぎるなど）なら、`validate`がエラーを返し、何も書かない。
///
/// @returns 書き込みの前後のタグの値（評価は含まない。ADR-178）
pub fn copy_tag_differences(
    file_path: &Path,
    source: &ComparableTags,
    differences: &TagDifferences,
    validate: impl FnOnce(&Metadata) -> AppResult<()>,
) -> AppResult<TagEdit> {
    let fields: Vec<TagField> = differences.fields.iter().map(|diff| diff.field).collect();
    let metadata = source.pick(&fields)?;
    validate_metadata(&metadata)?;
    validate(&metadata)?;
    if differences.rating.is_some() {
        validate_rating(source.rating)?;
    }

    let mut file = OpenedTags::open(file_path)?;
    let tag = file.primary_tag_mut()?;
    super::apply_metadata(tag, &metadata, false);
    for difference in &differences.fields {
        if difference.device.is_none() {
            for key in difference.field.keys() {
                tag.remove_key(*key);
            }
        }
    }
    if differences.rating.is_some() {
        rating_tag::set_rating(tag, source.rating);
    }
    file.save(file_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::{update_file_metadata, update_file_rating};
    use crate::test_support::{TempDir, playback_fixture};
    use std::path::PathBuf;

    fn fixture(dir: &TempDir, fixture: &str, name: &str) -> PathBuf {
        let path = dir.path().join(name);
        std::fs::copy(playback_fixture(fixture), &path).unwrap();
        path
    }

    fn text(value: &str) -> Option<String> {
        Some(value.to_string())
    }

    fn compare(library: &Path, device: &Path) -> TagDifferences {
        compare_tags(
            &read_comparable_tags(library).unwrap(),
            &read_comparable_tags(device).unwrap(),
        )
    }

    /// 項目の名前は、`Metadata`の項目の名前と同じ（違うと、その項目の違いを見落とす）
    #[test]
    fn test_every_field_is_an_item_of_the_metadata() {
        let Ok(Value::Object(values)) = serde_json::to_value(Metadata::default()) else {
            panic!("metadata is an object");
        };
        for field in TagField::ALL {
            let keys = metadata_keys(field);
            assert!(!keys.is_empty());
            for key in keys {
                assert!(values.contains_key(&key), "{key} is not in the metadata");
            }
        }
    }

    /// 違う項目だけを見つけ、写すと同じになる（デバイスで消した項目は、取り除く）
    #[test]
    fn test_differences_are_found_and_copied() {
        let dir = TempDir::new();
        for name in ["lame.mp3", "flac.flac", "apple_aac.m4a"] {
            let library = fixture(&dir, name, &format!("library-{name}"));
            let original = Metadata {
                title: text("Title"),
                artist: text("A; B"),
                album: text("Album"),
                release_date: text("1999-05-03"),
                track_number: Some(3),
                track_total: Some(12),
                bpm: Some(120),
                comment: text("comment"),
                lyrics: text("words"),
                compilation: Some(true),
                ..Default::default()
            };
            update_file_metadata(&library, &original, true).unwrap();
            let device = dir.path().join(format!("device-{name}"));
            std::fs::copy(&library, &device).unwrap();
            assert!(compare(&library, &device).is_empty(), "{name}");

            let edited = Metadata {
                title: text("New title"),
                release_date: text("2001"),
                track_number: None,
                bpm: None,
                comment: None,
                lyrics: text("new words"),
                compilation: None,
                genre: text("Rock"),
                ..original.clone()
            };
            update_file_metadata(&device, &edited, true).unwrap();
            update_file_rating(&device, 7).unwrap();

            let differences = compare(&library, &device);
            let fields: Vec<TagField> = differences.fields.iter().map(|diff| diff.field).collect();
            assert_eq!(
                fields,
                [
                    TagField::Title,
                    TagField::Genre,
                    TagField::Year,
                    TagField::TrackNumber,
                    TagField::Bpm,
                    TagField::Compilation,
                    TagField::Comment,
                    TagField::Lyrics,
                ],
                "{name}"
            );
            assert_eq!(
                differences.fields[2],
                TagValueDifference {
                    field: TagField::Year,
                    library: text("1999-05-03"),
                    device: text("2001"),
                }
            );
            assert_eq!(differences.fields[3].device, None);
            assert_eq!(
                differences.rating,
                Some(RatingDifference {
                    library: 0,
                    device: 7
                })
            );

            let source = read_comparable_tags(&device).unwrap();
            let edit = copy_tag_differences(&library, &source, &differences, |_| Ok(())).unwrap();
            assert_eq!(edit.changed_fields(), fields, "{name}");
            assert!(compare(&library, &device).is_empty(), "{name}");
            // 違わなかった項目は、そのまま
            let tags = crate::metadata::read_file_tags(&library).unwrap();
            assert_eq!(tags.artist, original.artist);
            assert_eq!(tags.track_total, Some(12));
        }
    }

    /// 形式の違うファイル（転送する時に変換した曲）でも、書けない項目を違いとしない
    #[test]
    fn test_fields_the_other_format_cannot_hold_are_not_compared() {
        let dir = TempDir::new();
        let metadata = Metadata {
            title: text("Title"),
            artist: text("A; B"),
            album_artist: text("Album artist"),
            release_date: text("1999-05-03"),
            original_date: text("1980-01-02"),
            track_number: Some(3),
            track_total: Some(12),
            disc_number: Some(1),
            bpm: Some(120),
            comment: text("comment"),
            lyrics: text("words"),
            lyricist: text("Lyricist"),
            remixer: text("Remixer"),
            label: text("Label"),
            work: text("Work"),
            movement: text("Movement"),
            title_sort: text("title sort"),
            ..Default::default()
        };
        for name in [
            "flac.flac",
            "lame.mp3",
            "vorbis.ogg",
            "opus.opus",
            "wavpack.wv",
            "monkey.ape",
        ] {
            let library = fixture(&dir, name, &format!("library-{name}"));
            let device = fixture(&dir, "apple_aac.m4a", &format!("{name}.m4a"));
            update_file_metadata(&library, &metadata, true).unwrap();
            update_file_rating(&library, 7).unwrap();
            crate::metadata::copy_file_tags(&library, &device).unwrap();
            assert_eq!(
                compare(&library, &device),
                TagDifferences::default(),
                "{name}"
            );
        }
    }

    /// 保存できない値は書かず、ファイルをそのまま残す
    #[test]
    fn test_nothing_is_written_when_a_value_is_rejected() {
        let dir = TempDir::new();
        let library = fixture(&dir, "lame.mp3", "library.mp3");
        let device = fixture(&dir, "lame.mp3", "device.mp3");
        let metadata = Metadata {
            title: text("Edited on the device"),
            ..Default::default()
        };
        update_file_metadata(&device, &metadata, true).unwrap();
        let before = std::fs::read(&library).unwrap();

        let source = read_comparable_tags(&device).unwrap();
        let result = copy_tag_differences(&library, &source, &compare(&library, &device), |_| {
            Err(AppError::Validation("rejected".to_string()))
        });
        assert!(result.is_err());
        assert_eq!(std::fs::read(&library).unwrap(), before);
    }
}
