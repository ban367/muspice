//! タグの書き込みの前後の値と、それを使って書き込みを元に戻す処理（ADR-178）
//!
//! 前後の値は、画面に出す形（`Metadata`）でなく、**タグに書かれていた項目のまま**持つ。画面に出す形は、
//! 日付の月日・2つ目以降のコメント・`01`のような書き方・数字でない番号などを落としていて、それを
//! 書き戻しても、元のタグにならないため。
//!
//! 後の値は、書き込んだファイルを読み直して取る。形式によって、書いた値と読める値が違うことがあり
//! （ID3v2.3は複数の値を1つにまとめる、など）、元に戻す時に「今の値が、書き込んだ値と同じか」を
//! 比べられなくなるため。

use super::{
    LABEL_KEYS, ensure_primary_tag, extract_text, fallback_tag, is_left_untouched, keeps_id3v23,
    mirror_primary_tag, read_tagged_file, save_tagged_file_as,
};
use crate::error::AppResult;
use lofty::config::ParseOptions;
use lofty::file::{TaggedFile, TaggedFileExt};
use lofty::tag::items::Lang;
use lofty::tag::{ItemKey, ItemValue, Tag, TagItem, TagType};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

/// タグの編集で書き換える項目（`Metadata`の項目と同じ名前。評価・アルバムアートは含まない）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum TagField {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Genre,
    Year,
    TrackNumber,
    TrackTotal,
    DiscNumber,
    DiscTotal,
    Composer,
    Grouping,
    Bpm,
    Compilation,
    Comment,
    Lyrics,
    TitleSort,
    ArtistSort,
    AlbumSort,
    AlbumArtistSort,
    Lyricist,
    Conductor,
    Remixer,
    Label,
    OriginalDate,
    Copyright,
    Work,
    Movement,
}

impl TagField {
    /// すべての項目（画面に出す順）
    pub const ALL: [Self; 28] = [
        Self::Title,
        Self::Artist,
        Self::Album,
        Self::AlbumArtist,
        Self::Genre,
        Self::Year,
        Self::TrackNumber,
        Self::TrackTotal,
        Self::DiscNumber,
        Self::DiscTotal,
        Self::Composer,
        Self::Grouping,
        Self::Bpm,
        Self::Compilation,
        Self::Comment,
        Self::Lyrics,
        Self::TitleSort,
        Self::ArtistSort,
        Self::AlbumSort,
        Self::AlbumArtistSort,
        Self::Lyricist,
        Self::Conductor,
        Self::Remixer,
        Self::Label,
        Self::OriginalDate,
        Self::Copyright,
        Self::Work,
        Self::Movement,
    ];

    /// この項目を書き換える時に、`apply_metadata`が触るタグの項目（すべて）
    pub(super) fn keys(self) -> &'static [ItemKey] {
        match self {
            Self::Title => &[ItemKey::TrackTitle],
            Self::Artist => &[ItemKey::TrackArtist],
            Self::Album => &[ItemKey::AlbumTitle],
            Self::AlbumArtist => &[ItemKey::AlbumArtist],
            Self::Genre => &[ItemKey::Genre],
            Self::Year => &[ItemKey::RecordingDate, ItemKey::Year],
            Self::TrackNumber => &[ItemKey::TrackNumber],
            Self::TrackTotal => &[ItemKey::TrackTotal],
            Self::DiscNumber => &[ItemKey::DiscNumber],
            Self::DiscTotal => &[ItemKey::DiscTotal],
            Self::Composer => &[ItemKey::Composer],
            Self::Grouping => &[ItemKey::ContentGroup],
            Self::Bpm => &[ItemKey::IntegerBpm, ItemKey::Bpm],
            Self::Compilation => &[ItemKey::FlagCompilation],
            Self::Comment => &[ItemKey::Comment],
            Self::Lyrics => &[ItemKey::Lyrics, ItemKey::UnsyncLyrics],
            Self::TitleSort => &[ItemKey::TrackTitleSortOrder],
            Self::ArtistSort => &[ItemKey::TrackArtistSortOrder],
            Self::AlbumSort => &[ItemKey::AlbumTitleSortOrder],
            Self::AlbumArtistSort => &[ItemKey::AlbumArtistSortOrder],
            Self::Lyricist => &[ItemKey::Lyricist],
            Self::Conductor => &[ItemKey::Conductor],
            Self::Remixer => &[ItemKey::Remixer],
            Self::Label => &LABEL_KEYS,
            Self::OriginalDate => &[ItemKey::OriginalReleaseDate],
            Self::Copyright => &[ItemKey::CopyrightMessage],
            Self::Work => &[ItemKey::Work],
            Self::Movement => &[ItemKey::Movement],
        }
    }
}

/// `ItemKey`の名前と値の対応（記録のファイルには、名前で書く）
static ITEM_KEYS: LazyLock<HashMap<String, ItemKey>> = LazyLock::new(|| {
    ItemKey::VARIANTS
        .iter()
        .map(|key| (format!("{key:?}"), *key))
        .collect()
});

/// 記録するタグの種類（既定のタグから作り直す、ほかのタグになりうるもの）
const OTHER_TAG_TYPES: &[TagType] = &[
    TagType::Id3v1,
    TagType::Id3v2,
    TagType::Ape,
    TagType::RiffInfo,
    TagType::AiffText,
];

/// タグの1つの項目（言語・説明は、ID3v2のコメントと歌詞だけにある）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "StoredValue", into = "StoredValue")]
struct TagValue(TagItem);

/// 記録のファイルに書く、タグの1つの項目
#[derive(Serialize, Deserialize)]
struct StoredValue {
    key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    locator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    binary: Option<Vec<u8>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lang: Option<Lang>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}

impl From<TagValue> for StoredValue {
    fn from(TagValue(item): TagValue) -> Self {
        let mut stored = Self {
            key: format!("{:?}", item.key()),
            text: None,
            locator: None,
            binary: None,
            lang: (*item.lang() != lofty::tag::items::UNKNOWN_LANGUAGE).then(|| *item.lang()),
            description: (!item.description().is_empty()).then(|| item.description().to_string()),
        };
        match item.into_value() {
            ItemValue::Text(text) => stored.text = Some(text),
            ItemValue::Locator(locator) => stored.locator = Some(locator),
            ItemValue::Binary(binary) => stored.binary = Some(binary),
        }
        stored
    }
}

impl TryFrom<StoredValue> for TagValue {
    type Error = String;

    fn try_from(stored: StoredValue) -> Result<Self, Self::Error> {
        let key = *ITEM_KEYS
            .get(&stored.key)
            .ok_or_else(|| format!("unknown tag item: {}", stored.key))?;
        let value = match (stored.text, stored.locator, stored.binary) {
            (Some(text), None, None) => ItemValue::Text(text),
            (None, Some(locator), None) => ItemValue::Locator(locator),
            (None, None, Some(binary)) => ItemValue::Binary(binary),
            _ => return Err(format!("tag item without a single value: {}", stored.key)),
        };
        let mut item = TagItem::new(key, value);
        if let Some(lang) = stored.lang {
            item.set_lang(lang);
        }
        if let Some(description) = stored.description {
            item.set_description(description);
        }
        Ok(Self(item))
    }
}

/// 項目を、比べられる順にそろえる（同じ項目の複数の値は、タグにあった順のまま）
///
/// ID3v2のコメント・歌詞は、loftyが書くたびに、説明の違うもの同士の順が変わる。順だけの違いを、
/// 値が変わったものとして扱わないようにする。
fn sorted(mut items: Vec<TagValue>) -> Vec<TagValue> {
    items.sort_by_cached_key(|TagValue(item)| {
        (
            format!("{:?}", item.key()),
            item.description().to_string(),
            *item.lang(),
        )
    });
    items
}

/// 1つの項目の、書き込みの前後の値（値がなければ空）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct FieldEdit {
    field: TagField,
    before: Vec<TagValue>,
    after: Vec<TagValue>,
}

impl FieldEdit {
    /// 値の書き方だけでなく、値が変わったか
    ///
    /// 1曲の編集は、すべての項目を書き直すため、変えていない項目も書き方がそろうことがある
    /// （`01` → `1`、`YEAR` → `DATE`）。元へ戻せるように記録はするが、変えた項目としては出さない。
    fn changes_value(&self) -> bool {
        fn values(items: &[TagValue]) -> Vec<String> {
            items
                .iter()
                .map(|TagValue(item)| match item.value() {
                    ItemValue::Text(text) | ItemValue::Locator(text) => {
                        let text = text.trim();
                        text.parse::<u32>()
                            .map_or_else(|_| text.to_string(), |number| number.to_string())
                    }
                    ItemValue::Binary(binary) => format!("{binary:?}"),
                })
                .filter(|value| !value.is_empty())
                .collect()
        }
        values(&self.before) != values(&self.after)
    }
}

/// 既定のタグから作り直す、ほかのタグ（ADR-075）の、書き込みの前後の内容（全項目）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct OtherTagEdit {
    #[serde(with = "tag_type_name")]
    tag_type: TagType,
    before: Vec<TagValue>,
    after: Vec<TagValue>,
}

/// `TagType`を、名前で読み書きする
mod tag_type_name {
    use super::OTHER_TAG_TYPES;
    use lofty::tag::TagType;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(tag_type: &TagType, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&format!("{tag_type:?}"))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<TagType, D::Error> {
        let name = String::deserialize(deserializer)?;
        OTHER_TAG_TYPES
            .iter()
            .copied()
            .find(|tag_type| format!("{tag_type:?}") == name)
            .ok_or_else(|| D::Error::custom(format!("unknown tag type: {name}")))
    }
}

/// 1つのファイルへの、1回の書き込みの前後の、タグの値（変わった項目だけ）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagEdit {
    fields: Vec<FieldEdit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    other_tags: Vec<OtherTagEdit>,
    /// ID3v2.3だったタグをv2.4で書いた時（並び順など、v2.3にない項目を足した時。ADR-075）の、
    /// 書いた直後の既定のタグの全項目
    ///
    /// v2.3で書き直すと、v2.3で表せない値（年と月だけの日付など）が落ちる。書き込みの後に、ほかの
    /// 値が加わっていないことを確かめてから、v2.3に戻すために持つ。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    upgraded_id3v23: Option<Vec<TagValue>>,
}

impl TagEdit {
    /// 書き込みの前後で、変わった項目がないか
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// 値が変わった項目（画面に出す順。書き方だけがそろった項目は、含めない）
    pub fn changed_fields(&self) -> Vec<TagField> {
        TagField::ALL
            .into_iter()
            .filter(|field| {
                self.fields
                    .iter()
                    .any(|edit| edit.field == *field && edit.changes_value())
            })
            .collect()
    }

    /// 書き込みの前に、タイトルがなかったか（ライブラリでは、ファイル名をタイトルにしていた曲）
    pub fn adds_title(&self) -> bool {
        self.fields
            .iter()
            .any(|edit| edit.field == TagField::Title && edit.before.is_empty())
    }
}

/// 読み込んだタグの、記録する項目の値
struct TagSnapshot {
    /// 既定のタグの全項目（編集画面にない項目も含む）
    primary: Vec<TagValue>,
    /// 既定のタグの項目（`TagField::ALL`の順）
    fields: Vec<Vec<TagValue>>,
    /// ほかの書き込めるタグの、全項目
    other_tags: Vec<(TagType, Vec<TagValue>)>,
}

impl TagSnapshot {
    fn of(tagged_file: &TaggedFile) -> Self {
        let primary_type = tagged_file.primary_tag_type();
        // 既定のタグがなければ、書き込む時に内容を引き継ぐタグ（`ensure_primary_tag`）の値を見る
        let inherited = tagged_file.primary_tag().is_none().then(|| {
            let mut tag = fallback_tag(tagged_file)
                .cloned()
                .unwrap_or_else(|| Tag::new(primary_type));
            tag.re_map(primary_type);
            tag
        });
        let primary = inherited.as_ref().or(tagged_file.primary_tag());
        let all_items = |tag: &Tag| sorted(tag.items().cloned().map(TagValue).collect());
        let fields = TagField::ALL
            .into_iter()
            .map(|field| {
                let items = field
                    .keys()
                    .iter()
                    .flat_map(|key| primary.into_iter().flat_map(|tag| tag.get_items(*key)))
                    .cloned()
                    .map(TagValue)
                    .collect();
                sorted(items)
            })
            .collect();
        let other_tags = tagged_file
            .tags()
            .iter()
            .filter(|tag| is_mirrored(tagged_file, tag.tag_type()))
            .map(|tag| (tag.tag_type(), all_items(tag)))
            .collect();
        Self {
            primary: primary.map(all_items).unwrap_or_default(),
            fields,
            other_tags,
        }
    }

    fn field(&self, field: TagField) -> &[TagValue] {
        TagField::ALL
            .iter()
            .position(|candidate| *candidate == field)
            .map_or(&[], |index| &self.fields[index])
    }

    /// ほかのタグの全項目（そのタグがなければ空）
    fn other_tag(&self, tag_type: TagType) -> &[TagValue] {
        self.other_tags
            .iter()
            .find(|(candidate, _)| *candidate == tag_type)
            .map_or(&[], |(_, items)| items)
    }

    /// 書き込みの後の値と比べて、記録を作る
    fn compare(self, after: &Self, upgraded_id3v23: bool) -> TagEdit {
        let fields: Vec<FieldEdit> = TagField::ALL
            .into_iter()
            .filter(|field| self.field(*field) != after.field(*field))
            .map(|field| FieldEdit {
                field,
                before: self.field(field).to_vec(),
                after: after.field(field).to_vec(),
            })
            .collect();
        if fields.is_empty() {
            return TagEdit::default();
        }
        // ほかのタグは、書き込みで変わっていなくても記録する（元に戻す時の書き込みでも、既定のタグから
        // 作り直されるため、元の内容が要る）
        let other_tags = self
            .other_tags
            .into_iter()
            .map(|(tag_type, before)| OtherTagEdit {
                tag_type,
                before,
                after: after.other_tag(tag_type).to_vec(),
            })
            .collect();
        TagEdit {
            fields,
            other_tags,
            upgraded_id3v23: upgraded_id3v23.then(|| after.primary.clone()),
        }
    }
}

/// 既定のタグの内容で作り直す、ほかのタグか（`mirror_primary_tag`と同じ条件）
fn is_mirrored(tagged_file: &TaggedFile, tag_type: TagType) -> bool {
    tag_type != tagged_file.primary_tag_type()
        && !is_left_untouched(tag_type)
        && tagged_file.tag_support(tag_type).is_writable()
}

/// 書き換えるために読み込んだファイル（書き込みの前の値を持つ）
pub(super) struct OpenedTags {
    tagged_file: TaggedFile,
    before: TagSnapshot,
    is_id3v23: bool,
}

impl OpenedTags {
    pub(super) fn open(file_path: &Path) -> AppResult<Self> {
        let mut tagged_file = read_tagged_file(file_path, ParseOptions::new())?;
        let is_id3v23 = keeps_id3v23(file_path, tagged_file.file_type());
        ensure_primary_tag(&mut tagged_file)?;
        let before = TagSnapshot::of(&tagged_file);
        Ok(Self {
            tagged_file,
            before,
            is_id3v23,
        })
    }

    /// 書き換える、既定のタグ
    pub(super) fn primary_tag_mut(&mut self) -> AppResult<&mut Tag> {
        ensure_primary_tag(&mut self.tagged_file)
    }

    /// 書き換えたタグを保存し、書き込みの前後の値を返す
    pub(super) fn save(self, file_path: &Path) -> AppResult<TagEdit> {
        self.save_with(file_path, Vec::new(), false)
    }

    /// `save`の本体
    ///
    /// @param other_tags - 既定のタグから作り直す代わりに、そのまま書くタグ（元に戻す時の、ほかのタグ）
    /// @param restores_id3v23 - v2.4のID3v2を、v2.3に戻して書くか
    fn save_with(
        mut self,
        file_path: &Path,
        other_tags: Vec<Tag>,
        restores_id3v23: bool,
    ) -> AppResult<TagEdit> {
        mirror_primary_tag(&mut self.tagged_file);
        for mut tag in other_tags {
            // 画像は記録していないため、今のタグ（作り直したもの）の画像を引き継ぐ
            if let Some(mirrored) = self.tagged_file.remove(tag.tag_type()) {
                for picture in mirrored.pictures() {
                    tag.push_picture(picture.clone());
                }
            }
            self.tagged_file.insert_tag(tag);
        }
        save_tagged_file_as(
            &self.tagged_file,
            file_path,
            self.is_id3v23 || restores_id3v23,
        )?;

        let options = ParseOptions::new()
            .read_properties(false)
            .read_cover_art(false);
        let after = match read_tagged_file(file_path, options) {
            Ok(written) => TagSnapshot::of(&written),
            // 書き込みは済んでいるため、失敗にしない（書いた値を、後の値として記録する）
            Err(e) => {
                log::warn!("Failed to read the tags back after writing: {}", e);
                TagSnapshot::of(&self.tagged_file)
            }
        };
        let upgraded = self.is_id3v23 && !keeps_id3v23(file_path, self.tagged_file.file_type());
        Ok(self.before.compare(&after, upgraded))
    }

    /// 既定のタグに、これらの値をすべて書けるか
    ///
    /// 書けない値があるのは、書き込みの後に、ファイルの形式が変わった時（形式の変換）だけ。
    fn can_hold(&self, values: &[TagValue]) -> bool {
        let tag_type = self.tagged_file.primary_tag_type();
        values
            .iter()
            .all(|TagValue(item)| can_hold(tag_type, item.key()))
    }

    /// 既定のタグの項目を、記録した値に置き換える（値がなければ取り除く）
    fn replace_field(&mut self, field: TagField, values: &[TagValue]) -> AppResult<()> {
        let tag = self.primary_tag_mut()?;
        for key in field.keys() {
            tag.remove_key(*key);
        }
        for TagValue(item) in values {
            // 書けることは、`can_hold`で確かめてある（APEv2のBPMは、loftyに対応がなく、検査なしで入れる）
            tag.push_unchecked(item.clone());
        }
        Ok(())
    }

    /// ほかのタグのうち、書き込みの後に変わっていないものの、元の内容
    ///
    /// 変わっていたタグ・もともと空だったタグは、含めない（既定のタグから作り直す）。
    fn restorable_other_tags(&self, edit: &TagEdit) -> Vec<Tag> {
        edit.other_tags
            .iter()
            .filter(|other| {
                !other.before.is_empty()
                    && is_mirrored(&self.tagged_file, other.tag_type)
                    && self.before.other_tag(other.tag_type) == other.after
            })
            .map(|other| {
                let mut tag = Tag::new(other.tag_type);
                for TagValue(item) in &other.before {
                    tag.push_unchecked(item.clone());
                }
                tag
            })
            .collect()
    }
}

/// この種類のタグに、この項目を書けるか
pub(super) fn can_hold(tag_type: TagType, key: ItemKey) -> bool {
    key.map_key(tag_type).is_some() || (tag_type == TagType::Ape && key == ItemKey::Bpm)
}

/// 1つのファイルへの書き込みを、元に戻した結果
#[derive(Debug, Default)]
pub struct FileUndo {
    /// 元の値になった項目（すでに元の値だったものを含む）
    pub restored: Vec<TagField>,
    /// 書き込みの後に値が変わっていたため、戻さなかった項目
    pub changed: Vec<TagField>,
    /// 戻さなかった項目の記録（すべて戻せたらNone）
    pub remaining: Option<TagEdit>,
    /// 戻すために書き込んだ内容の、前後の値（書き込まなかった時は空）
    pub edit: TagEdit,
    /// 戻した後のタグに、タイトルがないか
    pub is_untitled: bool,
}

/// 記録した書き込みを、元に戻す
///
/// 今の値が、書き込んだ値と同じ項目だけを、書き込む前の値に戻す（値がなかった項目は、タグから
/// 取り除く）。書き込みの後に、ほかの操作・ほかのアプリで値が変わった項目は、そのままにして
/// `changed`で返す。戻す項目がなければ、ファイルを書き換えない。
///
/// ほかのタグ（ID3v1など。ADR-075）は、すべての項目を戻せて、そのタグも書き込みの後に変わって
/// いない時だけ、元の内容に戻す。そうでなければ、いつもの編集と同じく、既定のタグから作り直す。
/// 書き込みでID3v2.4になったタグをv2.3に戻すのも、既定のタグが、書き込んだ時のままの時だけ。
pub fn undo_file_edit(file_path: &Path, edit: &TagEdit) -> AppResult<FileUndo> {
    let mut file = OpenedTags::open(file_path)?;
    let mut undo = FileUndo::default();
    let mut remaining = Vec::new();
    let mut needs_write = false;
    let restores_id3v23 = edit.upgraded_id3v23.as_ref() == Some(&file.before.primary);

    for recorded in &edit.fields {
        let current = file.before.field(recorded.field);
        if current == recorded.after && file.can_hold(&recorded.before) {
            file.replace_field(recorded.field, &recorded.before)?;
            needs_write = true;
        } else if current != recorded.before {
            undo.changed.push(recorded.field);
            remaining.push(recorded.clone());
            continue;
        }
        undo.restored.push(recorded.field);
    }

    undo.is_untitled = extract_text(file.primary_tag_mut()?, ItemKey::TrackTitle).is_none();
    if needs_write {
        let other_tags = if remaining.is_empty() {
            file.restorable_other_tags(edit)
        } else {
            Vec::new()
        };
        undo.edit = file.save_with(file_path, other_tags, restores_id3v23)?;
    }
    if !remaining.is_empty() {
        undo.remaining = Some(TagEdit {
            fields: remaining,
            ..edit.clone()
        });
    }
    Ok(undo)
}

#[cfg(test)]
mod tests;
