//! オートプレイリストの条件（ADR-042）
//!
//! 条件（`SmartRules`）は、項目・演算子・値の組の一覧と、その組み合わせ方（すべて / いずれか）、
//! 並び順、曲数の上限からなる。条件は`smart_playlists.rules`にJSONで保存し、曲の一覧は開くたびに
//! 条件から求め直す（曲の評価・再生回数などの変更に追随する）。
//!
//! 条件は、まとまり（`SmartRule::Group`）にして、まとまりごとに組み合わせ方を選べる（「Aかつ（BまたはC）」。
//! ADR-181）。入れ子は1段だけにする。条件の種類を見て回る時は、まとまりの中の条件が抜けないように、
//! `flat_rules`を使う。
//!
//! 条件からSQLを作るが、項目・演算子は列挙型から決まった式を選び、値はすべてプレースホルダーで
//! 渡す（入力した文字列をSQLへ埋め込まない）。
//!
//! 通常のプレイリスト・ほかのオートプレイリストを条件にできる（「入っている / 入っていない」。
//! ADR-116・ADR-127）。通常のプレイリストは入れてある曲、オートプレイリストはその条件に合う曲
//! （上限・並び順も含めて求めた曲）で比べる。そのオートプレイリスト自身や、互いを条件にする条件は、
//! 保存する時に断る（`validate_playlist_references`）。消したプレイリストは、曲のないプレイリストとして
//! 扱う。
//!
//! ランダムな並びは、種（`EvalContext::shuffle_seed`）と曲のIDから決める。種が同じ間は同じ並びに
//! なるため、曲の評価を変えた・1曲聴き終えたなどで一覧を取り直しても、並びは変わらない
//! （種は起動のたびに変わり、「選び直す」操作でも変わる。`AppState::reshuffle_smart_playlists`）。

use super::find_rules;
use crate::error::{AppError, AppResult, db_error};
use crate::models::Track;
use crate::multi_value::MatchOp;
use crate::repository::{ALBUM_ARTIST, TRACK_COLUMNS, query_tracks};
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use rusqlite::{Connection, ToSql};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

/// 条件の数の上限
const MAX_RULES: usize = 50;

/// 文字列の条件の値の長さの上限（文字数）
const MAX_TEXT_LENGTH: usize = 255;

/// 数値の条件の値の上限（長さは秒、ビットレートはkbps）
const MAX_NUMBER: i32 = 1_000_000;

/// 日付の条件の日数の上限（100年）
const MAX_DAYS: u32 = 36_500;

/// 期間の条件の日付として指定できる年
const DATE_YEARS: std::ops::RangeInclusive<i16> = 1900..=2999;

/// 曲数の上限として指定できる最大の値
const MAX_LIMIT: u32 = 100_000;

/// キーの条件の値の上限（主音の音名（0〜11）+ 12 × 調（0は長調・1は短調））
const MAX_KEY: i32 = 23;

/// 条件の組み合わせ方
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum MatchMode {
    /// すべての条件を満たす曲（条件がなければ、すべての曲）
    All,
    /// いずれかの条件を満たす曲（条件がなければ、曲なし）
    Any,
}

/// 文字列の項目
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum TextField {
    Title,
    Artist,
    AlbumArtist,
    Album,
    Genre,
    Composer,
    Grouping,
    Comment,
    /// ファイルの種類（mp3・flacなど）
    Format,
    /// ファイルの場所（フォルダ名での絞り込みに使う）
    Path,
}

/// 文字列の比べ方（大文字と小文字・全角と半角・ひらがなとカタカナは区別しない）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum TextOp {
    Contains,
    NotContains,
    Is,
    IsNot,
    StartsWith,
    EndsWith,
    /// 値がない（タグがない）
    IsEmpty,
    IsNotEmpty,
}

/// 数値の項目
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum NumberField {
    /// 評価（半分の星の単位。0は評価なし、7は星3.5。ADR-082）
    Rating,
    Year,
    PlayCount,
    SkipCount,
    /// 長さ（秒）
    Duration,
    TrackNumber,
    DiscNumber,
    /// ビットレート（kbps）
    Bitrate,
    /// タグのBPM
    Bpm,
    /// 曲の解析で求めたテンポ（四捨五入した整数で比べる。ADR-104）
    AnalyzedBpm,
    /// サンプルレート（Hz）
    SampleRate,
    /// ビット深度（bit）
    BitDepth,
    Channels,
}

/// 数値の比べ方
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum NumberOp {
    Is,
    IsNot,
    AtLeast,
    AtMost,
    /// `value`以上・`valueTo`以下
    Between,
    /// 値がない（タグにない・読めなかった。0も、値がないものとして扱う。ADR-181）
    IsEmpty,
    IsNotEmpty,
}

/// 日付の項目
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum DateField {
    /// 追加した日時
    CreatedAt,
    /// 最後に再生した日時
    LastPlayedAt,
}

/// 日付の比べ方
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum DateOp {
    /// 過去`days`日以内
    InLast,
    /// 過去`days`日より前（日付のない曲を含む。「長く聴いていない曲」には、未再生の曲も入る）
    NotInLast,
    /// `from`の日から`to`の日まで（どちらの日も含む。片方がなければ、その側は限らない。ADR-181）
    Between,
    /// 日付がない（未再生）
    IsEmpty,
    IsNotEmpty,
}

/// キー（曲の解析の結果）の比べ方
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum KeyOp {
    Is,
    /// そのキーではない（解析していない曲を含む）
    IsNot,
    /// キーがない（解析していない・解析できなかった・キーを決められなかった曲）
    IsEmpty,
    IsNotEmpty,
}

/// プレイリストに入っているかの比べ方
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PlaylistOp {
    /// 入っている
    Is,
    /// 入っていない
    IsNot,
}

/// 1つの条件
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SmartRule {
    /// 文字列の項目の条件（`IsEmpty`・`IsNotEmpty`では、`value`を使わない）
    Text {
        field: TextField,
        op: TextOp,
        value: String,
    },
    /// 数値の項目の条件（`value_to`は、`Between`の上端。`IsEmpty`・`IsNotEmpty`では、値を使わない）
    Number {
        field: NumberField,
        op: NumberOp,
        value: i32,
        #[serde(rename = "valueTo")]
        value_to: Option<i32>,
    },
    /// 日付の項目の条件（`days`は、`InLast`・`NotInLast`だけで使う。`from`・`to`は、`Between`の最初の日と
    /// 最後の日（`YYYY-MM-DD`）で、日の境目は手元の時間帯で決める）
    Date {
        field: DateField,
        op: DateOp,
        days: u32,
        from: Option<String>,
        to: Option<String>,
    },
    /// お気に入りかどうか
    Favorite { value: bool },
    /// コンピレーションの印があるか（ADR-093）
    Compilation { value: bool },
    /// アルバムアートがあるか（埋め込みの画像か、フォルダの画像。まだフォルダを確かめていない、埋め込みの
    /// ない曲は、どちらにも入らない。ADR-192）
    AlbumArt { value: bool },
    /// 歌詞があるか（埋め込みの歌詞か、歌詞ファイル。確かめていない曲の扱いは、`AlbumArt`と同じ）
    Lyrics { value: bool },
    /// 音楽フォルダの中にあるか（音楽フォルダが未設定なら、どの曲も中にない。ADR-084）
    InMusicFolder { value: bool },
    /// 曲の解析で求めたキー（`value`は、主音の音名 + 12 × 調（0は長調・1は短調）。0はハ長調、
    /// 21はイ短調。`IsEmpty`・`IsNotEmpty`では使わない）
    Key { op: KeyOp, value: i32 },
    /// 通常のプレイリストに入っているか（入れてある曲。ADR-116）
    Playlist {
        op: PlaylistOp,
        #[serde(rename = "playlistId")]
        playlist_id: String,
    },
    /// ほかのオートプレイリストの曲か（その条件に合う曲。ADR-116・ADR-127）
    SmartPlaylist {
        op: PlaylistOp,
        #[serde(rename = "playlistId")]
        playlist_id: String,
    },
    /// ファイルが見つからない曲か（ADR-023）
    Missing { value: bool },
    /// 条件のまとまり（中の条件を`matchMode`で組み合わせる。中に、まとまりは入れられない。ADR-181）
    Group {
        #[serde(rename = "matchMode")]
        match_mode: MatchMode,
        rules: Vec<SmartRule>,
    },
}

/// 並び順に使う項目
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum SmartOrderField {
    /// ランダム（選び直すまで、同じ並びになる）
    Random,
    Title,
    Artist,
    Album,
    CreatedAt,
    LastPlayedAt,
    PlayCount,
    Rating,
    Year,
    Duration,
}

/// 並び順（上限がある場合は、この順の先頭から選ぶ）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SmartOrder {
    pub field: SmartOrderField,
    /// 大きい方（新しい方）から並べるか（`Random`では使わない）
    pub descending: bool,
}

/// オートプレイリストの条件
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SmartRules {
    pub match_mode: MatchMode,
    pub rules: Vec<SmartRule>,
    pub order: SmartOrder,
    /// 曲数の上限（Noneは上限なし）
    pub limit: Option<u32>,
}

impl SmartRules {
    /// 保存してある条件を読めなかった場合の条件（どの曲にも合わない）
    ///
    /// 新しいバージョンで足した項目を含む条件を、前のバージョンで開いた場合など。
    /// 曲のない一覧にする（条件を編集し直せる）。
    pub fn unreadable() -> Self {
        Self {
            match_mode: MatchMode::Any,
            rules: Vec::new(),
            order: SmartOrder {
                field: SmartOrderField::CreatedAt,
                descending: true,
            },
            limit: None,
        }
    }
}

/// 条件から曲を求める時の状況
#[derive(Debug, Clone)]
pub struct EvalContext {
    /// 現在の日時（日付の条件「過去N日以内」の基準）。時間帯は、期間の条件の日の境目に使う
    pub now: ZonedDateTime,
    /// ランダムな並びの種（同じ種なら、同じ並びになる）
    pub shuffle_seed: u64,
}

/// 条件を、まとまりの中のものも含めて、1つずつ取り出す（まとまり自体は含まない）
///
/// 条件の種類を見て回る処理（条件の数・条件にしたプレイリストの検証・循環の検査）は、これを使う
/// （`SmartRules::rules`を直に見ると、まとまりの中の条件が抜ける）。
fn flat_rules(rules: &[SmartRule]) -> Vec<&SmartRule> {
    rules
        .iter()
        .flat_map(|rule| match rule {
            SmartRule::Group { rules, .. } => flat_rules(rules),
            rule => vec![rule],
        })
        .collect()
}

/// 期間の条件の日付を読む（`YYYY-MM-DD`だけ。ほかの形・ない日付・範囲の外の年はNone）
fn parse_rule_date(value: &str) -> Option<Date> {
    // 桁の足りない日付（`2026-1-1`）は、読めても使わない（保存する形を1つにする）
    if value.len() != "YYYY-MM-DD".len() {
        return None;
    }
    Date::strptime("%Y-%m-%d", value)
        .ok()
        .filter(|date| DATE_YEARS.contains(&date.year()))
}

/// 条件を検証する
pub fn validate_rules(rules: &SmartRules) -> AppResult<()> {
    let invalid = |message: &str| Err(AppError::Validation(message.to_string()));

    if flat_rules(&rules.rules).len() > MAX_RULES {
        return invalid(crate::error::reason::RULES_TOO_MANY);
    }
    if rules
        .limit
        .is_some_and(|limit| limit == 0 || limit > MAX_LIMIT)
    {
        return invalid(crate::error::reason::RULE_LIMIT_OUT_OF_RANGE);
    }

    for rule in &rules.rules {
        match rule {
            SmartRule::Group { rules, .. } if rules.is_empty() => {
                return invalid("条件のまとまりに、条件がありません");
            }
            SmartRule::Group { rules, .. } => rules.iter().try_for_each(validate_rule)?,
            rule => validate_rule(rule)?,
        }
    }
    Ok(())
}

/// 1つの条件（まとまりの外のものと、まとまりの中のもの）を検証する
fn validate_rule(rule: &SmartRule) -> AppResult<()> {
    let invalid = |message: &str| Err(AppError::Validation(message.to_string()));

    match rule {
        SmartRule::Text { op, value, .. } => {
            let needs_value = !matches!(op, TextOp::IsEmpty | TextOp::IsNotEmpty);
            if needs_value && value.trim().is_empty() {
                return invalid(crate::error::reason::RULE_VALUE_EMPTY);
            }
            if value.chars().count() > MAX_TEXT_LENGTH {
                return invalid(crate::error::reason::RULE_VALUE_TOO_LONG);
            }
        }
        SmartRule::Number {
            field,
            op,
            value,
            value_to,
        } => {
            // 値を使わない比べ方では、値を見ない
            if matches!(op, NumberOp::IsEmpty | NumberOp::IsNotEmpty) {
                return Ok(());
            }
            let max = if *field == NumberField::Rating {
                *crate::rating_tag::RATING_RANGE.end()
            } else {
                MAX_NUMBER
            };
            let in_range = |number: i32| (0..=max).contains(&number);
            if !in_range(*value) {
                return invalid(crate::error::reason::RULE_NUMBER_OUT_OF_RANGE);
            }
            if *op == NumberOp::Between {
                match value_to {
                    Some(value_to) if in_range(*value_to) && value_to >= value => {}
                    _ => {
                        return invalid(crate::error::reason::RULE_RANGE_ORDER);
                    }
                }
            }
        }
        SmartRule::Date {
            op, days, from, to, ..
        } => match op {
            DateOp::InLast | DateOp::NotInLast => {
                if !(1..=MAX_DAYS).contains(days) {
                    return invalid(crate::error::reason::RULE_DAYS_OUT_OF_RANGE);
                }
            }
            DateOp::Between => {
                if from.is_none() && to.is_none() {
                    return invalid(crate::error::reason::RULE_VALUE_EMPTY);
                }
                let dates = [from, to].map(|date| date.as_deref().map(parse_rule_date));
                if dates.contains(&Some(None)) {
                    return invalid("期間の条件の日付が正しくありません");
                }
                if let [Some(from), Some(to)] = dates
                    && from > to
                {
                    return invalid(crate::error::reason::RULE_RANGE_ORDER);
                }
            }
            DateOp::IsEmpty | DateOp::IsNotEmpty => {}
        },
        SmartRule::Key { op, value } => {
            let needs_value = matches!(op, KeyOp::Is | KeyOp::IsNot);
            if needs_value && !(0..=MAX_KEY).contains(value) {
                return invalid("キーの条件の値が範囲の外です");
            }
        }
        SmartRule::Playlist { playlist_id, .. } => {
            crate::validation::validate_playlist_id(playlist_id)?;
        }
        SmartRule::SmartPlaylist { playlist_id, .. } => {
            crate::validation::validate_smart_playlist_id(playlist_id)?;
        }
        SmartRule::Group { .. } => {
            return invalid("条件のまとまりの中に、まとまりは入れられません");
        }
        SmartRule::Favorite { .. }
        | SmartRule::Compilation { .. }
        | SmartRule::AlbumArt { .. }
        | SmartRule::Lyrics { .. }
        | SmartRule::InMusicFolder { .. }
        | SmartRule::Missing { .. } => {}
    }
    Ok(())
}

/// 条件にしたオートプレイリスト（同じものを2回条件にした場合は、2回返す）
fn referenced_smart_playlists(rules: &SmartRules) -> impl Iterator<Item = &str> {
    flat_rules(&rules.rules)
        .into_iter()
        .filter_map(|rule| match rule {
            SmartRule::SmartPlaylist { playlist_id, .. } => Some(playlist_id.as_str()),
            _ => None,
        })
}

/// 条件にしたプレイリスト・オートプレイリストを検証する（保存する時に呼ぶ。`validate_rules`のあとで呼ぶ）
///
/// 条件にしたプレイリスト・オートプレイリストがあることと、`smart_playlist_id`（条件を変える
/// オートプレイリスト。新しく作る時はNone）自身を、直接も、ほかのオートプレイリストを通しても条件に
/// しないこと（循環すると、曲を決められない）を確かめる。
pub fn validate_playlist_references(
    conn: &Connection,
    smart_playlist_id: Option<&str>,
    rules: &SmartRules,
) -> AppResult<()> {
    let invalid = |message: &str| Err(AppError::Validation(message.to_string()));
    for rule in flat_rules(&rules.rules) {
        if let SmartRule::Playlist { playlist_id, .. } = rule
            && !crate::playlist::playlist_exists(conn, playlist_id)?
        {
            return invalid(crate::error::reason::RULE_PLAYLIST_MISSING);
        }
    }

    let mut visited = HashSet::new();
    for target in referenced_smart_playlists(rules) {
        if Some(target) == smart_playlist_id {
            return invalid(crate::error::reason::RULE_REFERS_TO_ITSELF);
        }
        let Some(target_rules) = find_rules(conn, target)? else {
            return invalid(crate::error::reason::RULE_SMART_PLAYLIST_MISSING);
        };
        if let Some(smart_playlist_id) = smart_playlist_id
            && refers_to(conn, &target_rules, smart_playlist_id, &mut visited)?
        {
            return invalid(crate::error::reason::RULE_CIRCULAR);
        }
    }
    Ok(())
}

/// 条件が、（ほかのオートプレイリストを通してでも）オートプレイリストを条件にしているか
fn refers_to(
    conn: &Connection,
    rules: &SmartRules,
    smart_playlist_id: &str,
    visited: &mut HashSet<String>,
) -> AppResult<bool> {
    for target in referenced_smart_playlists(rules) {
        if target == smart_playlist_id {
            return Ok(true);
        }
        if !visited.insert(target.to_string()) {
            continue;
        }
        if let Some(target_rules) = find_rules(conn, target)?
            && refers_to(conn, &target_rules, smart_playlist_id, visited)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// SQLの条件式と、そのプレースホルダーに渡す値
struct Condition {
    sql: String,
    params: Vec<Box<dyn ToSql>>,
}

impl Condition {
    fn new(sql: impl Into<String>, params: Vec<Box<dyn ToSql>>) -> Self {
        Self {
            sql: sql.into(),
            params,
        }
    }
}

/// LIKEのパターンで特別な意味を持つ文字をエスケープする（`ESCAPE '\'`と組で使う）
fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn text_column(field: TextField) -> &'static str {
    match field {
        TextField::Title => "title",
        TextField::Artist => "artist",
        TextField::AlbumArtist => "album_artist",
        TextField::Album => "album",
        TextField::Genre => "genre",
        TextField::Composer => "composer",
        TextField::Grouping => "grouping",
        TextField::Comment => "comment",
        TextField::Format => "format",
        TextField::Path => "file_path",
    }
}

fn number_column(field: NumberField) -> &'static str {
    match field {
        NumberField::Rating => "rating",
        NumberField::Year => "year",
        NumberField::PlayCount => "play_count",
        NumberField::SkipCount => "skip_count",
        NumberField::Duration => "duration",
        NumberField::TrackNumber => "track_number",
        NumberField::DiscNumber => "disc_number",
        NumberField::Bitrate => "bitrate",
        NumberField::Bpm => "bpm",
        NumberField::AnalyzedBpm => concat!("ROUND(", crate::repository::analyzed_bpm_sql!(), ")"),
        NumberField::SampleRate => "sample_rate",
        NumberField::BitDepth => "bit_depth",
        NumberField::Channels => "channels",
    }
}

fn date_column(field: DateField) -> &'static str {
    match field {
        DateField::CreatedAt => "created_at",
        DateField::LastPlayedAt => "last_played_at",
    }
}

/// 文字列の比べ方を、複数の値の比べ方にする（合わない時に成り立つ条件は、2つ目がtrue）
///
/// 「空」「空でない」は、値ごとに比べる必要がないためNone。
fn multi_value_op(op: TextOp) -> Option<(MatchOp, bool)> {
    match op {
        TextOp::Contains => Some((MatchOp::Contains, false)),
        TextOp::NotContains => Some((MatchOp::Contains, true)),
        TextOp::StartsWith => Some((MatchOp::StartsWith, false)),
        TextOp::EndsWith => Some((MatchOp::EndsWith, false)),
        TextOp::Is => Some((MatchOp::Is, false)),
        TextOp::IsNot => Some((MatchOp::Is, true)),
        TextOp::IsEmpty | TextOp::IsNotEmpty => None,
    }
}

/// 条件から曲を求める間の状態（ほかのプレイリストを条件にした時に、その曲を求める）
struct Resolver<'a> {
    conn: &'a Connection,
    context: EvalContext,
    /// 曲を求めている途中のオートプレイリスト（保存してある条件が循環していても、止まるようにする）
    visiting: Vec<String>,
    /// 求めたオートプレイリストの曲のID（JSONの配列）。同じものを何度条件にしても、1回だけ求める
    members: HashMap<String, String>,
}

impl<'a> Resolver<'a> {
    fn new(conn: &'a Connection, context: EvalContext) -> Self {
        Self {
            conn,
            context,
            visiting: Vec::new(),
            members: HashMap::new(),
        }
    }

    /// 1つの条件を、SQLの条件式にする
    fn rule_condition(&mut self, rule: &SmartRule) -> AppResult<Condition> {
        let condition = match rule {
            SmartRule::Text { field, op, value } => {
                let column = text_column(*field);
                // 検索と同じ正規化（大文字と小文字・全角と半角・ひらがなとカタカナをそろえる）をして比べる
                let normalized = format!("search_text({column})");
                let needle = crate::search_text::normalize(value.trim());
                // アーティスト・ジャンル・作曲者は複数の値を持てるため、値のどれかが条件に合うかで
                // 比べる（「ジャンルがRock」は、`Rock; Pop`の曲にも合う。`multi_value`）
                if matches!(
                    field,
                    TextField::Artist | TextField::Genre | TextField::Composer
                ) && let Some((match_op, negate)) = multi_value_op(*op)
                {
                    return Ok(Condition::new(
                        format!(
                            "{}multi_value_match({column}, '{}', ?)",
                            if negate { "NOT " } else { "" },
                            match_op.as_sql()
                        ),
                        vec![Box::new(needle)],
                    ));
                }
                let like = |pattern: String, negate: bool| {
                    Condition::new(
                        format!(
                            "{normalized} {}LIKE ? ESCAPE '\\'",
                            if negate { "NOT " } else { "" }
                        ),
                        vec![Box::new(pattern)],
                    )
                };
                match op {
                    TextOp::Contains => like(format!("%{}%", escape_like(&needle)), false),
                    TextOp::NotContains => like(format!("%{}%", escape_like(&needle)), true),
                    TextOp::StartsWith => like(format!("{}%", escape_like(&needle)), false),
                    TextOp::EndsWith => like(format!("%{}", escape_like(&needle)), false),
                    TextOp::Is => {
                        Condition::new(format!("{normalized} = ?"), vec![Box::new(needle)])
                    }
                    TextOp::IsNot => {
                        Condition::new(format!("{normalized} != ?"), vec![Box::new(needle)])
                    }
                    TextOp::IsEmpty => {
                        Condition::new(format!("({column} IS NULL OR TRIM({column}) = '')"), vec![])
                    }
                    TextOp::IsNotEmpty => Condition::new(
                        format!("({column} IS NOT NULL AND TRIM({column}) != '')"),
                        vec![],
                    ),
                }
            }
            SmartRule::Number {
                field,
                op,
                value,
                value_to,
            } => {
                let column = number_column(*field);
                match op {
                    NumberOp::Is => Condition::new(format!("{column} = ?"), vec![Box::new(*value)]),
                    // 値のない曲（年のない曲など）は、「その値ではない」に含める
                    NumberOp::IsNot => {
                        Condition::new(format!("{column} IS NOT ?"), vec![Box::new(*value)])
                    }
                    NumberOp::AtLeast => {
                        Condition::new(format!("{column} >= ?"), vec![Box::new(*value)])
                    }
                    NumberOp::AtMost => {
                        Condition::new(format!("{column} <= ?"), vec![Box::new(*value)])
                    }
                    NumberOp::Between => Condition::new(
                        format!("{column} BETWEEN ? AND ?"),
                        vec![Box::new(*value), Box::new(value_to.unwrap_or(*value))],
                    ),
                    // 値がない項目はNULLで持つが、タグ・ファイルに0と書かれた曲（トラック番号0・読めなかった
                    // 長さなど）は0で入る。どの項目でも、0は意味のある値ではないため、値がないものとして扱う
                    // （ファイルの整理と同じ）。必ず値を持つ項目（評価・再生回数など）は、画面では選べない
                    NumberOp::IsEmpty => {
                        Condition::new(format!("COALESCE({column}, 0) = 0"), vec![])
                    }
                    NumberOp::IsNotEmpty => {
                        Condition::new(format!("COALESCE({column}, 0) != 0"), vec![])
                    }
                }
            }
            SmartRule::Date {
                field,
                op,
                days,
                from,
                to,
            } => {
                let column = date_column(*field);
                // 日時は、書式（タイムゾーンの表記など）をそろえてから比べる
                // `days`は`IsEmpty`・`IsNotEmpty`では検証しない（使わない）ため、桁があふれても止めずに端の日時にする
                let since = SignedDuration::from_hours(i64::from(*days) * 24);
                let cutoff = crate::datetime::to_rfc3339(
                    self.context
                        .now
                        .timestamp()
                        .saturating_sub(since)
                        .unwrap_or(Timestamp::MIN),
                );
                match op {
                    DateOp::InLast => Condition::new(
                        format!("datetime({column}) >= datetime(?)"),
                        vec![Box::new(cutoff)],
                    ),
                    DateOp::NotInLast => Condition::new(
                        format!("({column} IS NULL OR datetime({column}) < datetime(?))"),
                        vec![Box::new(cutoff)],
                    ),
                    DateOp::Between => self.date_range(column, from.as_deref(), to.as_deref()),
                    DateOp::IsEmpty => Condition::new(format!("{column} IS NULL"), vec![]),
                    DateOp::IsNotEmpty => Condition::new(format!("{column} IS NOT NULL"), vec![]),
                }
            }
            SmartRule::Favorite { value } => {
                Condition::new("is_favorite = ?", vec![Box::new(i32::from(*value))])
            }
            SmartRule::Compilation { value } => {
                Condition::new("compilation = ?", vec![Box::new(i32::from(*value))])
            }
            // フォルダにあるものの印は、確かめるまでNULL（NULLを含む`OR`は、片方が1なら1、
            // ほかはNULLになり、「ある」「ない」のどちらにも合わない）
            SmartRule::AlbumArt { value } => Condition::new(
                "(embedded_art OR folder_art) = ?",
                vec![Box::new(i32::from(*value))],
            ),
            SmartRule::Lyrics { value } => Condition::new(
                "(embedded_lyrics OR lyrics_file) = ?",
                vec![Box::new(i32::from(*value))],
            ),
            // 曲の場所が、音楽フォルダのパス＋区切り文字で始まるか（印はDBに持たず、場所から求める）
            SmartRule::InMusicFolder { value } => Condition::new(
                format!("{IN_MUSIC_FOLDER_SQL} = ?"),
                vec![Box::new(i32::from(*value))],
            ),
            SmartRule::Key { op, value } => {
                let key = crate::repository::analyzed_key_sql!();
                match op {
                    KeyOp::Is => Condition::new(format!("{key} = ?"), vec![Box::new(*value)]),
                    // 解析していない曲は、「そのキーではない」に含める（数値の条件と同じ）
                    KeyOp::IsNot => {
                        Condition::new(format!("{key} IS NOT ?"), vec![Box::new(*value)])
                    }
                    KeyOp::IsEmpty => Condition::new(format!("{key} IS NULL"), vec![]),
                    KeyOp::IsNotEmpty => Condition::new(format!("{key} IS NOT NULL"), vec![]),
                }
            }
            // 通常のプレイリストは、入れてある曲（消したプレイリストは、曲がない）
            SmartRule::Playlist { op, playlist_id } => with_playlist_op(
                *op,
                Condition::new(
                    "EXISTS (SELECT 1 FROM playlist_tracks AS member
                     WHERE member.playlist_id = ? AND member.track_id = tracks.id)",
                    vec![Box::new(playlist_id.clone())],
                ),
            ),
            SmartRule::SmartPlaylist { op, playlist_id } => {
                with_playlist_op(*op, self.smart_playlist_members(playlist_id)?)
            }
            SmartRule::Missing { value } => Condition::new(
                "(missing_since IS NOT NULL) = ?",
                vec![Box::new(i32::from(*value))],
            ),
            SmartRule::Group { match_mode, rules } => {
                self.combined_condition(*match_mode, rules)?
            }
        };
        Ok(condition)
    }

    /// 日付が、`from`の日の始まりから`to`の日の終わりまでかを求めるSQLの条件式
    ///
    /// 日の境目は、手元の時間帯（`EvalContext::now`の時間帯）で決める（一覧に出す日付と合う）。
    /// 「過去N日以内」と同じく、日時に直してから比べる。読めない日付（検証を通らない）の条件は、
    /// どの曲にも合わない。
    fn date_range(&self, column: &str, from: Option<&str>, to: Option<&str>) -> Condition {
        let start_of_day = |date: Date| -> Option<String> {
            let start = date
                .to_zoned_datetime(self.context.now.time_zone().clone())
                .ok()?;
            Some(crate::datetime::to_rfc3339(start.timestamp()))
        };
        let since = from.map(|date| parse_rule_date(date).and_then(start_of_day));
        // `to`の日を含めるため、次の日の始まりより前にする
        let until = to.map(|date| {
            parse_rule_date(date)
                .and_then(|date| date.tomorrow().ok())
                .and_then(start_of_day)
        });

        let mut parts = vec![format!("{column} IS NOT NULL")];
        let mut params: Vec<Box<dyn ToSql>> = Vec::new();
        for (bound, comparison) in [(since, ">="), (until, "<")] {
            match bound {
                Some(Some(bound)) => {
                    parts.push(format!("datetime({column}) {comparison} datetime(?)"));
                    params.push(Box::new(bound));
                }
                Some(None) => return Condition::new("0", vec![]),
                None => {}
            }
        }
        Condition::new(parts.join(" AND "), params)
    }

    /// オートプレイリストの曲を表すSQLの条件式
    ///
    /// その条件に合う曲（上限があれば、並び順の先頭からその曲数まで）。消したオートプレイリストは、
    /// 曲のないオートプレイリストとして扱う。
    fn smart_playlist_members(&mut self, smart_playlist_id: &str) -> AppResult<Condition> {
        let Some(rules) = find_rules(self.conn, smart_playlist_id)? else {
            return Ok(Condition::new("0", vec![]));
        };

        let ids = match self.members.get(smart_playlist_id) {
            Some(ids) => ids.clone(),
            None => {
                if self.visiting.iter().any(|id| id == smart_playlist_id) {
                    log::warn!("Smart playlist rules refer to each other: {smart_playlist_id}");
                    return Ok(Condition::new("0", vec![]));
                }
                self.visiting.push(smart_playlist_id.to_string());
                let ids = self.matching_ids(&rules);
                self.visiting.pop();
                let ids = serde_json::to_string(&ids?).map_err(|e| {
                    AppError::Database(format!("プレイリストの曲の取得に失敗しました: {}", e))
                })?;
                self.members
                    .insert(smart_playlist_id.to_string(), ids.clone());
                ids
            }
        };
        Ok(Condition::new(
            "tracks.id IN (SELECT value FROM json_each(?))",
            vec![Box::new(ids)],
        ))
    }

    /// 条件の一覧（全体か、1つのまとまり）を、1つのSQLの条件式にまとめる
    fn combined_condition(
        &mut self,
        match_mode: MatchMode,
        rules: &[SmartRule],
    ) -> AppResult<Condition> {
        if rules.is_empty() {
            // 「すべてを満たす」で条件がなければすべての曲、「いずれかを満たす」で条件がなければ曲なし
            let sql = match match_mode {
                MatchMode::All => "1",
                MatchMode::Any => "0",
            };
            return Ok(Condition::new(sql, vec![]));
        }

        let separator = match match_mode {
            MatchMode::All => " AND ",
            MatchMode::Any => " OR ",
        };
        let mut parts = Vec::with_capacity(rules.len());
        let mut params = Vec::new();
        for rule in rules {
            let condition = self.rule_condition(rule)?;
            parts.push(format!("({})", condition.sql));
            params.extend(condition.params);
        }
        Ok(Condition::new(parts.join(separator), params))
    }

    /// 条件に合う曲を、並び順のとおりに（上限があれば、その曲数まで）取得するSQL
    ///
    /// ランダムな並びでは、上限を付けない（取得したあとで並べて、上限の曲数にする。`limit_randomly`）。
    fn matching_query(&mut self, rules: &SmartRules, columns: &str) -> AppResult<Condition> {
        let condition = self.combined_condition(rules.match_mode, &rules.rules)?;
        let mut sql = format!(
            "SELECT {columns} FROM tracks WHERE {} ORDER BY {}",
            condition.sql,
            order_sql(rules.order)
        );
        let mut params = condition.params;
        if let Some(limit) = rules.limit.filter(|_| !is_random(rules)) {
            sql.push_str(" LIMIT ?");
            params.push(Box::new(limit));
        }
        Ok(Condition::new(sql, params))
    }

    /// 条件に合う曲のID（`matching_query`と同じ曲）
    fn matching_ids(&mut self, rules: &SmartRules) -> AppResult<Vec<String>> {
        let query = self.matching_query(rules, "id")?;
        let params: Vec<&dyn ToSql> = query.params.iter().map(|param| param.as_ref()).collect();
        let database = db_error("プレイリストの曲の取得");
        let mut stmt = self.conn.prepare(&query.sql).map_err(database)?;
        let mut ids = stmt
            .query_map(params.as_slice(), |row| row.get::<_, String>(0))
            .map_err(database)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(database)?;
        limit_randomly(&mut ids, rules, self.context.shuffle_seed, |id| id);
        Ok(ids)
    }
}

/// 「入っている」はそのまま、「入っていない」は否定した条件式にする
fn with_playlist_op(op: PlaylistOp, members: Condition) -> Condition {
    match op {
        PlaylistOp::Is => members,
        PlaylistOp::IsNot => Condition::new(format!("NOT ({})", members.sql), members.params),
    }
}

/// 曲（`tracks`の行）が音楽フォルダの中にあるか（1か0）を求めるSQLの式（ADR-084）
const IN_MUSIC_FOLDER_SQL: &str = "EXISTS (SELECT 1 FROM library_folders AS music
     WHERE music.is_music_folder = 1
       AND substr(tracks.file_path, 1, length(music.path) + 1) = music.path || '/')";

/// 並び順のSQL（同じ値の曲は、アーティスト → アルバム → アルバムの中の並びにする）
fn order_sql(order: SmartOrder) -> String {
    let expression = match order.field {
        // ランダムな並びは、取得したあとで決める（`find_tracks`）
        SmartOrderField::Random => return "id".to_string(),
        SmartOrderField::Title => "search_text(COALESCE(title_sort, title, file_name))",
        SmartOrderField::Artist => "search_text(COALESCE(artist_sort, artist))",
        SmartOrderField::Album => "search_text(COALESCE(album_sort, album))",
        SmartOrderField::CreatedAt => "datetime(created_at)",
        SmartOrderField::LastPlayedAt => "datetime(last_played_at)",
        SmartOrderField::PlayCount => "play_count",
        SmartOrderField::Rating => "rating",
        SmartOrderField::Year => "year",
        SmartOrderField::Duration => "duration",
    };
    let direction = if order.descending { "DESC" } else { "ASC" };
    format!(
        "{expression} {direction}, {ALBUM_ARTIST}, album,
         COALESCE(disc_number, 1), track_number, title, id"
    )
}

/// ランダムな並びでの、曲の位置を決める値（種と曲のIDから決まる）
fn shuffle_key(seed: u64, track_id: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    seed.hash(&mut hasher);
    track_id.hash(&mut hasher);
    hasher.finish()
}

fn is_random(rules: &SmartRules) -> bool {
    rules.order.field == SmartOrderField::Random
}

/// ランダムな並びの条件なら、取得した曲を種の並びにして、上限の曲数にする
fn limit_randomly<T>(
    items: &mut Vec<T>,
    rules: &SmartRules,
    seed: u64,
    id_of: impl Fn(&T) -> &str,
) {
    if !is_random(rules) {
        return;
    }
    items.sort_by_cached_key(|item| shuffle_key(seed, id_of(item)));
    if let Some(limit) = rules.limit {
        items.truncate(limit as usize);
    }
}

/// 条件に合う曲を、並び順のとおりに（上限があれば、その曲数まで）取得する
pub fn find_tracks(
    conn: &Connection,
    rules: &SmartRules,
    context: EvalContext,
) -> AppResult<Vec<Track>> {
    let shuffle_seed = context.shuffle_seed;
    let query = Resolver::new(conn, context).matching_query(rules, TRACK_COLUMNS)?;
    let params: Vec<&dyn ToSql> = query.params.iter().map(|param| param.as_ref()).collect();
    let mut tracks = query_tracks(conn, &query.sql, &params)?;
    limit_randomly(&mut tracks, rules, shuffle_seed, |track| &track.id);
    Ok(tracks)
}

/// 条件に合う曲数（上限があれば、それを超えない）を数える（条件の編集画面で、入力のたびに出す）
pub fn count_tracks(conn: &Connection, rules: &SmartRules, context: EvalContext) -> AppResult<u32> {
    let condition =
        Resolver::new(conn, context).combined_condition(rules.match_mode, &rules.rules)?;
    let sql = format!("SELECT COUNT(*) FROM tracks WHERE {}", condition.sql);
    let params: Vec<&dyn ToSql> = condition
        .params
        .iter()
        .map(|param| param.as_ref())
        .collect();
    let count: u32 = conn
        .query_row(&sql, params.as_slice(), |row| row.get(0))
        .map_err(db_error("曲数の取得"))?;
    Ok(rules.limit.map_or(count, |limit| count.min(limit)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::tz::TimeZone;

    fn setup() -> Connection {
        crate::db::open_in_memory()
    }

    /// 曲を入れる（指定しない項目は、既定の値）
    fn insert(conn: &Connection, id: &str, artist: &str, album: &str, genre: Option<&str>) {
        let track = crate::models::Track {
            title: Some(id.to_string()),
            artist: Some(artist.to_string()),
            album: Some(album.to_string()),
            genre: genre.map(str::to_string),
            created_at: "2026-01-01T00:00:00+00:00".to_string(),
            updated_at: "2026-01-01T00:00:00+00:00".to_string(),
            ..crate::test_support::track(id, format!("/music/{artist}/{album}/{id}.mp3"))
        };
        crate::test_support::insert_track(conn, &track);
    }

    fn set(conn: &Connection, id: &str, column: &str, value: &dyn ToSql) {
        // テスト用のため、列の名前は固定の文字列だけを渡す
        conn.execute(
            &format!("UPDATE tracks SET {column} = ?2 WHERE id = ?1"),
            rusqlite::params![id, value],
        )
        .unwrap();
    }

    fn rules(match_mode: MatchMode, rules: Vec<SmartRule>) -> SmartRules {
        SmartRules {
            match_mode,
            rules,
            order: SmartOrder {
                field: SmartOrderField::Title,
                descending: false,
            },
            limit: None,
        }
    }

    /// 現在の日時（日本の時間帯。日付の条件の日の境目が、UTCの日付とずれる）
    fn now() -> ZonedDateTime {
        "2026-10-10T00:00:00+00:00"
            .parse::<Timestamp>()
            .unwrap()
            .to_zoned_datetime(TimeZone::get("Asia/Tokyo").unwrap())
    }

    fn context(shuffle_seed: u64) -> EvalContext {
        EvalContext {
            now: now(),
            shuffle_seed,
        }
    }

    fn ids(conn: &Connection, rules: &SmartRules) -> Vec<String> {
        find_tracks(conn, rules, context(1))
            .unwrap()
            .into_iter()
            .map(|track| track.id)
            .collect()
    }

    fn text(field: TextField, op: TextOp, value: &str) -> SmartRule {
        SmartRule::Text {
            field,
            op,
            value: value.to_string(),
        }
    }

    fn number(field: NumberField, op: NumberOp, value: i32) -> SmartRule {
        SmartRule::Number {
            field,
            op,
            value,
            value_to: None,
        }
    }

    fn date(field: DateField, op: DateOp, days: u32) -> SmartRule {
        SmartRule::Date {
            field,
            op,
            days,
            from: None,
            to: None,
        }
    }

    fn date_range(field: DateField, from: Option<&str>, to: Option<&str>) -> SmartRule {
        SmartRule::Date {
            field,
            op: DateOp::Between,
            days: 0,
            from: from.map(str::to_string),
            to: to.map(str::to_string),
        }
    }

    fn group(match_mode: MatchMode, rules: Vec<SmartRule>) -> SmartRule {
        SmartRule::Group { match_mode, rules }
    }

    fn library() -> Connection {
        let conn = setup();
        insert(&conn, "a", "宇多田ヒカル", "First Love", Some("J-Pop"));
        insert(&conn, "b", "ZARD", "揺れる想い", Some("J-Pop"));
        insert(&conn, "c", "Miles Davis", "Kind of Blue", Some("Jazz"));
        insert(&conn, "d", "Bill Evans", "Waltz for Debby", None);
        conn
    }

    #[test]
    fn test_empty_rules_match_all_or_nothing() {
        let conn = library();

        assert_eq!(ids(&conn, &rules(MatchMode::All, vec![])).len(), 4);
        assert!(ids(&conn, &rules(MatchMode::Any, vec![])).is_empty());
        assert!(ids(&conn, &SmartRules::unreadable()).is_empty());
    }

    #[test]
    fn test_text_rules_ignore_case_width_and_kana() {
        let conn = library();
        let find = |field, op, value: &str| {
            ids(&conn, &rules(MatchMode::All, vec![text(field, op, value)]))
        };

        // ひらがな・全角・小文字で書いても一致する
        assert_eq!(find(TextField::Artist, TextOp::Contains, "ひかる"), ["a"]);
        assert_eq!(find(TextField::Artist, TextOp::Is, "ｚａｒｄ"), ["b"]);
        assert_eq!(find(TextField::Artist, TextOp::StartsWith, "miles"), ["c"]);
        assert_eq!(find(TextField::Album, TextOp::EndsWith, "BLUE"), ["c"]);
        assert_eq!(
            find(TextField::Genre, TextOp::IsNot, "j-pop"),
            // ジャンルのない曲は、「J-Popではない」に含める
            ["c", "d"]
        );
        assert_eq!(
            find(TextField::Genre, TextOp::NotContains, "pop"),
            ["c", "d"]
        );
        assert_eq!(find(TextField::Genre, TextOp::IsEmpty, ""), ["d"]);
        assert_eq!(find(TextField::Genre, TextOp::IsNotEmpty, "").len(), 3);
        // ファイルの場所（フォルダ名）・ファイルの種類でも絞り込める
        assert_eq!(find(TextField::Path, TextOp::Contains, "/zard/"), ["b"]);
        assert_eq!(find(TextField::Format, TextOp::Is, "MP3").len(), 4);
        assert!(find(TextField::Format, TextOp::Is, "flac").is_empty());
    }

    /// アーティスト・ジャンルが複数ある曲は、値のどれかが条件に合えば合う
    #[test]
    fn test_text_rules_match_each_value_of_artists_and_genres() {
        let conn = setup();
        insert(&conn, "a", "宇多田ヒカル; ZARD", "X", Some("Rock; J-Pop"));
        insert(&conn, "b", "ZARD", "Y", Some("J-Pop"));
        insert(&conn, "c", "Miles Davis", "Z", Some("Jazz"));
        insert(&conn, "d", "Popper", "W", None);
        let find = |field, op, value: &str| {
            ids(&conn, &rules(MatchMode::All, vec![text(field, op, value)]))
        };

        assert_eq!(find(TextField::Genre, TextOp::Is, "rock"), ["a"]);
        assert_eq!(find(TextField::Genre, TextOp::Is, "j-pop"), ["a", "b"]);
        // 値の一部だけでは「である」に合わない。分ける前の文字列そのものには合う
        assert!(find(TextField::Genre, TextOp::Is, "pop").is_empty());
        assert_eq!(find(TextField::Genre, TextOp::Is, "Rock; J-Pop"), ["a"]);
        // 「ではない」は、どの値も合わない曲（値のない曲を含む）
        assert_eq!(find(TextField::Genre, TextOp::IsNot, "j-pop"), ["c", "d"]);
        assert_eq!(
            find(TextField::Genre, TextOp::IsNot, "rock"),
            ["b", "c", "d"]
        );
        // 「で始まる」「で終わる」も、値ごとに比べる
        assert_eq!(
            find(TextField::Artist, TextOp::StartsWith, "zard"),
            ["a", "b"]
        );
        assert_eq!(find(TextField::Artist, TextOp::EndsWith, "ひかる"), ["a"]);
        assert_eq!(find(TextField::Artist, TextOp::Contains, "ar"), ["a", "b"]);
        assert_eq!(
            find(TextField::Artist, TextOp::NotContains, "zard"),
            ["c", "d"]
        );
        // アルバムなど、ほかの項目は分けない
        insert(&conn, "e", "Solo", "Live; Remastered", None);
        assert!(find(TextField::Album, TextOp::Is, "Live").is_empty());
        assert_eq!(
            find(TextField::Album, TextOp::Is, "Live; Remastered"),
            ["e"]
        );
    }

    #[test]
    fn test_text_rules_treat_like_wildcards_as_plain_characters() {
        let conn = setup();
        insert(&conn, "a", "100% Pure", "A_B", None);
        insert(&conn, "b", "100 Proof", "AxB", None);

        assert_eq!(
            ids(
                &conn,
                &rules(
                    MatchMode::All,
                    vec![text(TextField::Artist, TextOp::Contains, "100%")]
                )
            ),
            ["a"]
        );
        assert_eq!(
            ids(
                &conn,
                &rules(
                    MatchMode::All,
                    vec![text(TextField::Album, TextOp::Is, "a_b")]
                )
            ),
            ["a"]
        );
    }

    #[test]
    fn test_number_rules() {
        let conn = library();
        // 評価は半分の星の単位（bは星3.5）
        set(&conn, "a", "rating", &10);
        set(&conn, "b", "rating", &7);
        set(&conn, "c", "rating", &4);
        set(&conn, "a", "year", &1999);
        set(&conn, "c", "year", &1959);
        set(&conn, "a", "play_count", &30);
        let find = |rule| ids(&conn, &rules(MatchMode::All, vec![rule]));

        assert_eq!(
            find(number(NumberField::Rating, NumberOp::AtLeast, 7)),
            ["a", "b"]
        );
        // 星3.5と星4を分ける
        assert_eq!(
            find(number(NumberField::Rating, NumberOp::AtLeast, 8)),
            ["a"]
        );
        // 評価のない曲は、0として扱う
        assert_eq!(
            find(number(NumberField::Rating, NumberOp::AtMost, 4)),
            ["c", "d"]
        );
        assert_eq!(find(number(NumberField::Rating, NumberOp::Is, 0)), ["d"]);
        assert_eq!(find(number(NumberField::Year, NumberOp::Is, 1999)), ["a"]);
        // 年のない曲は、「その年ではない」に含め、「以上・以下・範囲」には含めない
        assert_eq!(
            find(number(NumberField::Year, NumberOp::IsNot, 1999)),
            ["b", "c", "d"]
        );
        assert_eq!(
            find(number(NumberField::Year, NumberOp::AtMost, 1999)),
            ["a", "c"]
        );
        assert_eq!(
            find(SmartRule::Number {
                field: NumberField::Year,
                op: NumberOp::Between,
                value: 1950,
                value_to: Some(1960),
            }),
            ["c"]
        );
        assert_eq!(
            find(number(NumberField::PlayCount, NumberOp::Is, 0)),
            ["b", "c", "d"]
        );
    }

    #[test]
    fn test_date_rules() {
        let conn = library();
        // 追加日: aは3日前、bは40日前（書式の違う日時も比べられる）
        set(&conn, "a", "created_at", &"2026-10-07T00:00:00+00:00");
        set(&conn, "b", "created_at", &"2026-08-31 00:00:00");
        // 最終再生日: aは昨日（タイムゾーン付き）、cは100日前、ほかは未再生
        set(&conn, "a", "last_played_at", &"2026-10-09T12:00:00+09:00");
        set(&conn, "c", "last_played_at", &"2026-07-02T00:00:00+00:00");
        let find =
            |field, op, days| ids(&conn, &rules(MatchMode::All, vec![date(field, op, days)]));

        assert_eq!(find(DateField::CreatedAt, DateOp::InLast, 7), ["a"]);
        assert_eq!(find(DateField::CreatedAt, DateOp::InLast, 60), ["a", "b"]);
        assert_eq!(
            find(DateField::CreatedAt, DateOp::NotInLast, 60),
            ["c", "d"]
        );
        assert_eq!(find(DateField::LastPlayedAt, DateOp::InLast, 7), ["a"]);
        // 「長く聴いていない曲」には、未再生の曲も入る
        assert_eq!(
            find(DateField::LastPlayedAt, DateOp::NotInLast, 30),
            ["b", "c", "d"]
        );
        assert_eq!(
            find(DateField::LastPlayedAt, DateOp::IsEmpty, 0),
            ["b", "d"]
        );
        assert_eq!(
            find(DateField::LastPlayedAt, DateOp::IsNotEmpty, 0),
            ["a", "c"]
        );
        // 日数を使わない比べ方では日数を検証しないため、どんな値でも止まらない
        assert_eq!(
            find(DateField::LastPlayedAt, DateOp::IsEmpty, u32::MAX),
            ["b", "d"]
        );
    }

    /// 値がないこと・あることの条件（タグに0と書かれた曲も、値がない曲として扱う）
    #[test]
    fn test_number_rules_for_missing_values() {
        let conn = library();
        set(&conn, "a", "year", &1999);
        set(&conn, "a", "track_number", &1);
        set(&conn, "b", "track_number", &0);
        set(&conn, "c", "track_number", &12);
        set(&conn, "c", "bpm", &120);
        conn.execute(
            "INSERT INTO track_analysis (track_id, duration, bpm, failed, analyzed_at)
             SELECT id, duration, 124.5, id = 'b', '2026-01-01T00:00:00+00:00'
             FROM tracks WHERE id IN ('a', 'b')",
            [],
        )
        .unwrap();
        let find = |field, op| ids(&conn, &rules(MatchMode::All, vec![number(field, op, 0)]));

        for (field, present) in [
            (NumberField::Year, vec!["a"]),
            (NumberField::TrackNumber, vec!["a", "c"]),
            (NumberField::DiscNumber, vec![]),
            (NumberField::Bpm, vec!["c"]),
            // 失敗した解析（b）は、値がない
            (NumberField::AnalyzedBpm, vec!["a"]),
            (NumberField::SampleRate, vec![]),
            (NumberField::BitDepth, vec![]),
            (NumberField::Channels, vec![]),
        ] {
            let missing: Vec<&str> = ["a", "b", "c", "d"]
                .into_iter()
                .filter(|id| !present.contains(id))
                .collect();
            assert_eq!(find(field, NumberOp::IsNotEmpty), present, "{field:?}");
            assert_eq!(find(field, NumberOp::IsEmpty), missing, "{field:?}");
        }
    }

    /// 期間の条件は、手元の時間帯の日の境目で、両端の日を含めて比べる
    #[test]
    fn test_date_range_rules() {
        let conn = library();
        // 日本時間では、a: 10月1日 0:00:00・b: 10月2日 23:59:59・c: 10月3日 0:00:00・d: 9月30日 23:59:59
        set(&conn, "a", "created_at", &"2026-09-30T15:00:00+00:00");
        set(
            &conn,
            "b",
            "created_at",
            &"2026-10-02T14:59:59.999999+00:00",
        );
        set(&conn, "c", "created_at", &"2026-10-03T00:00:00+09:00");
        // SQLiteの`datetime('now')`が書く形（UTC）
        set(&conn, "d", "created_at", &"2026-09-30 14:59:59");
        let find = |from, to| {
            ids(
                &conn,
                &rules(
                    MatchMode::All,
                    vec![date_range(DateField::CreatedAt, from, to)],
                ),
            )
        };

        assert_eq!(find(Some("2026-10-01"), Some("2026-10-02")), ["a", "b"]);
        assert_eq!(find(Some("2026-10-01"), Some("2026-10-01")), ["a"]);
        // 片方だけなら、その側は限らない
        assert_eq!(find(Some("2026-10-02"), None), ["b", "c"]);
        assert_eq!(find(None, Some("2026-10-01")), ["a", "d"]);
        // 読めない日付（検証を通らない）は、どの曲にも合わない
        assert!(find(Some("2026-02-30"), None).is_empty());
        assert!(find(Some("2026-10-01"), Some("x")).is_empty());

        // 日付のない曲（未再生）は、どの期間にも入らない
        set(&conn, "a", "last_played_at", &"2026-10-01T00:00:00+00:00");
        let played = |from, to| {
            ids(
                &conn,
                &rules(
                    MatchMode::All,
                    vec![date_range(DateField::LastPlayedAt, from, to)],
                ),
            )
        };
        assert_eq!(played(None, Some("2999-12-31")), ["a"]);
        assert_eq!(played(Some("1900-01-01"), None), ["a"]);
    }

    /// 期間の日の境目は、時間帯で変わる（夏時間の切り替わる日は、23時間・25時間になる）
    #[test]
    fn test_date_range_follows_the_time_zone() {
        let conn = library();
        // ニューヨークの2026-03-08は、夏時間が始まる日（23時間。5:00Z〜翌4:00Z）
        for (id, created_at) in [
            ("a", "2026-03-08T04:59:59+00:00"),
            ("b", "2026-03-08T05:00:00+00:00"),
            ("c", "2026-03-09T03:59:59+00:00"),
            ("d", "2026-03-09T04:00:00+00:00"),
        ] {
            set(&conn, id, "created_at", &created_at);
        }
        let day = rules(
            MatchMode::All,
            vec![date_range(
                DateField::CreatedAt,
                Some("2026-03-08"),
                Some("2026-03-08"),
            )],
        );
        let find = |time_zone: &str| -> Vec<String> {
            let context = EvalContext {
                now: now().with_time_zone(TimeZone::get(time_zone).unwrap()),
                shuffle_seed: 1,
            };
            find_tracks(&conn, &day, context)
                .unwrap()
                .into_iter()
                .map(|track| track.id)
                .collect()
        };

        assert_eq!(find("America/New_York"), ["b", "c"]);
        assert_eq!(find("UTC"), ["a", "b"]);
    }

    /// 条件のまとまり（「Aかつ（BまたはC）」「（AかつB）または（CかつD）」）
    #[test]
    fn test_groups_combine_rules_with_their_own_match_mode() {
        let conn = library();
        set(&conn, "a", "is_favorite", &1);
        set(&conn, "c", "is_favorite", &1);
        set(&conn, "d", "is_favorite", &1);
        set(&conn, "b", "year", &1993);
        let favorite = SmartRule::Favorite { value: true };
        let genre = |value: &str| text(TextField::Genre, TextOp::Is, value);
        let artist = |value: &str| text(TextField::Artist, TextOp::Is, value);

        // お気に入り かつ（J-Pop または Jazz）
        let either = group(MatchMode::Any, vec![genre("J-Pop"), genre("Jazz")]);
        let list = rules(MatchMode::All, vec![favorite.clone(), either.clone()]);
        assert_eq!(ids(&conn, &list), ["a", "c"]);
        assert_eq!(count_tracks(&conn, &list, context(1)).unwrap(), 2);
        // まとまりを先に置いても同じ（値を渡す順が、条件の順と合う）
        assert_eq!(
            ids(
                &conn,
                &rules(MatchMode::All, vec![either.clone(), favorite.clone()])
            ),
            ["a", "c"]
        );
        // （J-Pop かつ ZARD）または（お気に入り かつ Bill Evans）
        assert_eq!(
            ids(
                &conn,
                &rules(
                    MatchMode::Any,
                    vec![
                        group(MatchMode::All, vec![genre("J-Pop"), artist("ZARD")]),
                        group(MatchMode::All, vec![favorite, artist("Bill Evans")]),
                    ]
                )
            ),
            ["b", "d"]
        );
        // 値のない曲（NULLになる比べ方）が中にあっても、ほかの条件は効く
        assert_eq!(
            ids(
                &conn,
                &rules(
                    MatchMode::All,
                    vec![group(
                        MatchMode::Any,
                        vec![
                            number(NumberField::Year, NumberOp::AtLeast, 1990),
                            genre("Jazz")
                        ]
                    )]
                )
            ),
            ["b", "c"]
        );
    }

    #[test]
    fn test_compilation_rule() {
        let conn = library();
        set(&conn, "b", "compilation", &1);
        let compilation = |value| {
            ids(
                &conn,
                &rules(MatchMode::All, vec![SmartRule::Compilation { value }]),
            )
        };
        assert_eq!(compilation(true), ["b"]);
        assert_eq!(compilation(false), ["a", "c", "d"]);
    }

    /// アルバムアート・歌詞は、埋め込みでもフォルダのファイルでも「ある」とする。フォルダをまだ
    /// 確かめていない、埋め込みのない曲は、「ある」「ない」のどちらにも入らない
    #[test]
    fn test_album_art_and_lyrics_rules() {
        let find = |conn: &Connection, rule| ids(conn, &rules(MatchMode::All, vec![rule]));
        for (embedded, sidecar, rule) in [
            (
                "embedded_art",
                "folder_art",
                (|value| SmartRule::AlbumArt { value }) as fn(bool) -> SmartRule,
            ),
            ("embedded_lyrics", "lyrics_file", |value| {
                SmartRule::Lyrics { value }
            }),
        ] {
            let conn = library();
            // a: 埋め込みだけ（フォルダは未確認）、b: フォルダだけ、c: どちらもない、d: 未確認
            set(&conn, "a", embedded, &1);
            set(&conn, "b", sidecar, &1);
            set(&conn, "c", sidecar, &0);
            assert_eq!(find(&conn, rule(true)), ["a", "b"], "{embedded}");
            assert_eq!(find(&conn, rule(false)), ["c"], "{embedded}");
        }
    }

    /// 音楽フォルダの中にあるか（音楽フォルダが未設定なら、どの曲も中にない）
    #[test]
    fn test_in_music_folder_rule() {
        let conn = library();
        let inside = |value| {
            ids(
                &conn,
                &rules(MatchMode::All, vec![SmartRule::InMusicFolder { value }]),
            )
        };
        assert!(inside(true).is_empty());
        assert_eq!(inside(false), ["a", "b", "c", "d"]);

        // 音楽フォルダ（`/music/ZARD`）と、名前の先頭が同じだけのフォルダ（`/music/ZARD2`）
        let folder_id = crate::library_folder::register_folder(&conn, "/music/ZARD", &[])
            .unwrap()
            .unwrap();
        crate::library_folder::set_music_folder(&conn, &folder_id).unwrap();
        set(&conn, "c", "file_path", &"/music/ZARD2/c.mp3");
        assert_eq!(inside(true), ["b"]);
        assert_eq!(inside(false), ["a", "c", "d"]);
    }

    #[test]
    fn test_favorite_rule_and_match_modes() {
        let conn = library();
        set(&conn, "a", "is_favorite", &1);
        set(&conn, "c", "is_favorite", &1);
        let favorite = SmartRule::Favorite { value: true };
        let jazz = text(TextField::Genre, TextOp::Is, "Jazz");

        assert_eq!(
            ids(&conn, &rules(MatchMode::All, vec![favorite.clone()])),
            ["a", "c"]
        );
        assert_eq!(
            ids(
                &conn,
                &rules(MatchMode::All, vec![SmartRule::Favorite { value: false }])
            ),
            ["b", "d"]
        );
        // すべてを満たす / いずれかを満たす
        assert_eq!(
            ids(
                &conn,
                &rules(MatchMode::All, vec![favorite.clone(), jazz.clone()])
            ),
            ["c"]
        );
        let any = text(TextField::Artist, TextOp::Is, "ZARD");
        assert_eq!(
            ids(&conn, &rules(MatchMode::Any, vec![jazz, any])),
            ["b", "c"]
        );
    }

    #[test]
    fn test_order_and_limit() {
        let conn = library();
        set(&conn, "a", "play_count", &30);
        set(&conn, "b", "play_count", &10);
        set(&conn, "c", "play_count", &20);
        let ordered = |field, descending, limit| {
            ids(
                &conn,
                &SmartRules {
                    match_mode: MatchMode::All,
                    rules: vec![],
                    order: SmartOrder { field, descending },
                    limit,
                },
            )
        };

        assert_eq!(
            ordered(SmartOrderField::PlayCount, true, None),
            ["a", "c", "b", "d"]
        );
        // 上限は、並び順の先頭から選ぶ
        assert_eq!(
            ordered(SmartOrderField::PlayCount, true, Some(2)),
            ["a", "c"]
        );
        assert_eq!(ordered(SmartOrderField::PlayCount, false, Some(1)), ["d"]);
        // 名前の並びは、大文字と小文字を区別しない
        assert_eq!(
            ordered(SmartOrderField::Artist, false, None),
            ["d", "c", "b", "a"]
        );
    }

    /// ランダムな並びは、種が同じ間は変わらず、種を変えると変わる
    #[test]
    fn test_random_order_is_stable_for_a_seed() {
        let conn = setup();
        for index in 0..40 {
            insert(&conn, &format!("t{index:02}"), "Artist", "Album", None);
        }
        let random = |seed, limit| {
            let rules = SmartRules {
                match_mode: MatchMode::All,
                rules: vec![],
                order: SmartOrder {
                    field: SmartOrderField::Random,
                    descending: false,
                },
                limit,
            };
            find_tracks(&conn, &rules, context(seed))
                .unwrap()
                .into_iter()
                .map(|track| track.id)
                .collect::<Vec<_>>()
        };

        let first = random(1, None);
        // 合う曲がすべて入り、IDの順のままではない
        let mut sorted = first.clone();
        sorted.sort();
        assert_eq!(sorted.len(), 40);
        assert_ne!(first, sorted);
        // 同じ種なら同じ並び。上限は、その並びの先頭から選ぶ
        assert_eq!(random(1, None), first);
        assert_eq!(random(1, Some(5)), first[..5]);
        // 種を変えると、並びが変わる
        assert_ne!(random(2, None), first);

        // 曲が増えても、ほかの曲どうしの順は変わらない
        insert(&conn, "new", "Artist", "Album", None);
        let mut with_new = random(1, None);
        with_new.retain(|id| id != "new");
        assert_eq!(with_new, first);
    }

    #[test]
    fn test_count_tracks_respects_the_limit() {
        let conn = library();
        let mut all = rules(MatchMode::All, vec![]);

        assert_eq!(count_tracks(&conn, &all, context(1)).unwrap(), 4);
        all.limit = Some(3);
        assert_eq!(count_tracks(&conn, &all, context(1)).unwrap(), 3);
        all.limit = Some(10);
        assert_eq!(count_tracks(&conn, &all, context(1)).unwrap(), 4);
        let jazz = rules(
            MatchMode::All,
            vec![text(TextField::Genre, TextOp::Is, "jazz")],
        );
        assert_eq!(count_tracks(&conn, &jazz, context(1)).unwrap(), 1);
    }

    #[test]
    fn test_validate_rules() {
        let valid = |rule| validate_rules(&rules(MatchMode::All, vec![rule])).is_ok();

        assert!(validate_rules(&rules(MatchMode::All, vec![])).is_ok());
        assert!(valid(text(TextField::Title, TextOp::Contains, "a")));
        // 値のいらない演算子は、空でもよい
        assert!(valid(text(TextField::Genre, TextOp::IsEmpty, "")));
        assert!(!valid(text(TextField::Title, TextOp::Contains, "  ")));
        assert!(!valid(text(
            TextField::Title,
            TextOp::Contains,
            &"あ".repeat(256)
        )));

        assert!(valid(number(NumberField::Rating, NumberOp::AtLeast, 10)));
        assert!(!valid(number(NumberField::Rating, NumberOp::AtLeast, 11)));
        assert!(!valid(number(NumberField::Year, NumberOp::Is, -1)));
        let between = |value, value_to| SmartRule::Number {
            field: NumberField::Year,
            op: NumberOp::Between,
            value,
            value_to,
        };
        assert!(valid(between(1990, Some(1999))));
        assert!(!valid(between(1999, Some(1990))));
        assert!(!valid(between(1990, None)));

        // 値を使わない比べ方では、値を見ない
        assert!(valid(number(NumberField::Year, NumberOp::IsEmpty, -1)));

        assert!(valid(date(DateField::CreatedAt, DateOp::InLast, 30)));
        assert!(!valid(date(DateField::CreatedAt, DateOp::InLast, 0)));
        assert!(valid(date(DateField::CreatedAt, DateOp::IsEmpty, 0)));

        // 期間は、片方の日付だけでもよい。同じ日も指定できる
        let range = |from, to| date_range(DateField::CreatedAt, from, to);
        assert!(valid(range(Some("2026-01-01"), Some("2026-12-31"))));
        assert!(valid(range(Some("2026-01-01"), Some("2026-01-01"))));
        assert!(valid(range(Some("2026-01-01"), None)));
        assert!(valid(range(None, Some("2028-02-29"))));
        assert!(!valid(range(None, None)));
        assert!(!valid(range(Some("2026-12-31"), Some("2026-01-01"))));
        for wrong in [
            "",
            "2026-1-1",
            "2026-02-29",
            "2026/01/01",
            "0002-01-01",
            "2026-01-01T00:00:00Z",
        ] {
            assert!(!valid(range(Some(wrong), None)), "{wrong}");
            assert!(!valid(range(None, Some(wrong))), "{wrong}");
        }

        let mut limited = rules(MatchMode::All, vec![]);
        limited.limit = Some(0);
        assert!(validate_rules(&limited).is_err());
        limited.limit = Some(25);
        assert!(validate_rules(&limited).is_ok());
        let too_many = rules(
            MatchMode::All,
            vec![SmartRule::Favorite { value: true }; MAX_RULES + 1],
        );
        assert!(validate_rules(&too_many).is_err());
    }

    /// まとまりは1段だけで、中の条件も検証し、数の上限に数える
    #[test]
    fn test_validate_groups() {
        let favorite = SmartRule::Favorite { value: true };
        let valid = |list| validate_rules(&rules(MatchMode::All, list)).is_ok();

        assert!(valid(vec![
            favorite.clone(),
            group(MatchMode::Any, vec![favorite.clone(), favorite.clone()]),
        ]));
        // 空のまとまり・まとまりの中のまとまり
        assert!(!valid(vec![group(MatchMode::Any, vec![])]));
        assert!(!valid(vec![group(
            MatchMode::Any,
            vec![group(MatchMode::All, vec![favorite.clone()])]
        )]));
        // 中の条件の誤り
        assert!(!valid(vec![group(
            MatchMode::Any,
            vec![
                favorite.clone(),
                text(TextField::Title, TextOp::Contains, " ")
            ]
        )]));
        // 条件の数は、まとまりの中も合わせて数える
        let half = vec![favorite.clone(); MAX_RULES / 2];
        assert!(valid(vec![
            group(MatchMode::Any, half.clone()),
            group(MatchMode::All, half.clone()),
        ]));
        assert!(!valid(vec![
            favorite,
            group(MatchMode::Any, half.clone()),
            group(MatchMode::All, half),
        ]));
    }

    #[test]
    fn test_rules_serialize_as_tagged_camel_case_json() {
        let rules = SmartRules {
            match_mode: MatchMode::Any,
            rules: vec![
                text(TextField::AlbumArtist, TextOp::NotContains, "x"),
                SmartRule::Number {
                    field: NumberField::PlayCount,
                    op: NumberOp::Between,
                    value: 1,
                    value_to: Some(5),
                },
                date(DateField::LastPlayedAt, DateOp::NotInLast, 90),
                SmartRule::Favorite { value: true },
                SmartRule::SmartPlaylist {
                    op: PlaylistOp::IsNot,
                    playlist_id: "p1".to_string(),
                },
                group(
                    MatchMode::All,
                    vec![date_range(DateField::CreatedAt, Some("2026-01-01"), None)],
                ),
            ],
            order: SmartOrder {
                field: SmartOrderField::LastPlayedAt,
                descending: true,
            },
            limit: Some(25),
        };

        let json = serde_json::to_value(&rules).unwrap();
        assert_eq!(json["matchMode"], "any");
        assert_eq!(json["rules"][0]["kind"], "text");
        assert_eq!(json["rules"][0]["field"], "albumArtist");
        assert_eq!(json["rules"][0]["op"], "notContains");
        assert_eq!(json["rules"][1]["valueTo"], 5);
        assert_eq!(json["rules"][2]["field"], "lastPlayedAt");
        assert_eq!(json["rules"][3]["kind"], "favorite");
        assert_eq!(json["rules"][4]["kind"], "smartPlaylist");
        assert_eq!(json["rules"][4]["op"], "isNot");
        assert_eq!(json["rules"][4]["playlistId"], "p1");
        assert_eq!(json["rules"][5]["kind"], "group");
        assert_eq!(json["rules"][5]["matchMode"], "all");
        assert_eq!(json["rules"][5]["rules"][0]["op"], "between");
        assert_eq!(json["rules"][5]["rules"][0]["from"], "2026-01-01");
        assert_eq!(json["order"]["field"], "lastPlayedAt");
        assert_eq!(serde_json::from_value::<SmartRules>(json).unwrap(), rules);
    }

    /// フロントエンドが送る形（`src/lib/bindings.ts`の`SmartRules`）を読めること
    #[test]
    fn test_rules_deserialize_from_the_frontend_format() {
        let json = r#"{
            "matchMode": "all",
            "rules": [
                { "kind": "text", "field": "path", "op": "startsWith", "value": "/music/live" },
                { "kind": "number", "field": "trackNumber", "op": "atLeast", "value": 2, "valueTo": null },
                { "kind": "number", "field": "duration", "op": "between", "value": 60, "valueTo": 600 },
                { "kind": "date", "field": "createdAt", "op": "inLast", "days": 30 },
                { "kind": "favorite", "value": false }
            ],
            "order": { "field": "random", "descending": false },
            "limit": null
        }"#;

        let rules: SmartRules = serde_json::from_str(json).unwrap();

        assert_eq!(rules.match_mode, MatchMode::All);
        assert_eq!(
            rules.rules,
            [
                text(TextField::Path, TextOp::StartsWith, "/music/live"),
                number(NumberField::TrackNumber, NumberOp::AtLeast, 2),
                SmartRule::Number {
                    field: NumberField::Duration,
                    op: NumberOp::Between,
                    value: 60,
                    value_to: Some(600),
                },
                date(DateField::CreatedAt, DateOp::InLast, 30),
                SmartRule::Favorite { value: false },
            ]
        );
        assert_eq!(rules.order.field, SmartOrderField::Random);
        assert_eq!(rules.limit, None);
        assert!(validate_rules(&rules).is_ok());
        // 知らない項目のある条件は、読めない（保存してある条件なら、曲のないオートプレイリストにする）
        assert!(serde_json::from_str::<SmartRules>(&json.replace("trackNumber", "mood")).is_err());
    }

    /// まとまり・期間を足す前に保存した条件（すべての種類）を、そのまま読める（ADR-181）
    #[test]
    fn test_rules_saved_before_groups_are_still_readable() {
        let playlist_id = uuid::Uuid::new_v4().to_string();
        let json = r#"{"matchMode":"any","rules":[
            {"kind":"text","field":"genre","op":"isEmpty","value":""},
            {"kind":"number","field":"year","op":"between","value":1990,"valueTo":1999},
            {"kind":"number","field":"rating","op":"atLeast","value":8,"valueTo":null},
            {"kind":"date","field":"lastPlayedAt","op":"notInLast","days":90},
            {"kind":"date","field":"lastPlayedAt","op":"isEmpty","days":0},
            {"kind":"favorite","value":true},
            {"kind":"inMusicFolder","value":false},
            {"kind":"key","op":"isNot","value":21},
            {"kind":"playlist","op":"is","playlistId":"ID"},
            {"kind":"smartPlaylist","op":"isNot","playlistId":"ID"},
            {"kind":"missing","value":true}
        ],"order":{"field":"playCount","descending":true},"limit":25}"#
            .replace("ID", &playlist_id);

        let read: SmartRules = serde_json::from_str(&json).unwrap();

        assert_eq!(read.match_mode, MatchMode::Any);
        assert_eq!(
            read.rules,
            [
                text(TextField::Genre, TextOp::IsEmpty, ""),
                SmartRule::Number {
                    field: NumberField::Year,
                    op: NumberOp::Between,
                    value: 1990,
                    value_to: Some(1999),
                },
                number(NumberField::Rating, NumberOp::AtLeast, 8),
                date(DateField::LastPlayedAt, DateOp::NotInLast, 90),
                date(DateField::LastPlayedAt, DateOp::IsEmpty, 0),
                SmartRule::Favorite { value: true },
                SmartRule::InMusicFolder { value: false },
                SmartRule::Key {
                    op: KeyOp::IsNot,
                    value: 21
                },
                in_playlist(PlaylistOp::Is, &playlist_id),
                in_smart_playlist(PlaylistOp::IsNot, &playlist_id),
                SmartRule::Missing { value: true },
            ]
        );
        assert_eq!(read.limit, Some(25));
        assert!(validate_rules(&read).is_ok());
    }

    /// 作曲者・グループ・コメントの条件
    #[test]
    fn test_composer_grouping_and_comment_rules() {
        let conn = library();
        set(&conn, "a", "composer", &"Bach");
        set(&conn, "b", "composer", &"Bachmann; Schubert");
        set(&conn, "c", "grouping", &"Live");
        set(&conn, "d", "comment", &"Remastered 2020");

        let all = |rule| ids(&conn, &rules(MatchMode::All, vec![rule]));
        assert_eq!(all(text(TextField::Composer, TextOp::Is, "bach")), ["a"]);
        // 作曲者が複数ある曲は、そのどれかが合えばよい
        assert_eq!(
            all(text(TextField::Composer, TextOp::Is, "schubert")),
            ["b"]
        );
        assert_eq!(
            all(text(TextField::Composer, TextOp::Contains, "bach")),
            ["a", "b"]
        );
        assert_eq!(
            all(text(TextField::Composer, TextOp::IsEmpty, "")),
            ["c", "d"]
        );
        assert_eq!(all(text(TextField::Grouping, TextOp::Is, "live")), ["c"]);
        assert_eq!(
            all(text(TextField::Comment, TextOp::Contains, "remaster")),
            ["d"]
        );
    }

    /// BPM・解析したテンポ・サンプルレート・ビット深度・チャンネル数の条件
    #[test]
    fn test_bpm_and_audio_property_rules() {
        let conn = library();
        set(&conn, "a", "bpm", &128);
        set(&conn, "a", "sample_rate", &96_000);
        set(&conn, "a", "bit_depth", &24);
        set(&conn, "a", "channels", &2);
        set(&conn, "b", "sample_rate", &44_100);
        set(&conn, "b", "bit_depth", &16);
        set(&conn, "b", "channels", &1);
        for id in ["a", "b", "c", "d"] {
            set(&conn, id, "duration", &200);
        }
        let analyze = |id: &str, bpm: f64, failed: bool, duration: i32| {
            conn.execute(
                "INSERT INTO track_analysis (track_id, duration, bpm, failed, analyzed_at)
                 VALUES (?1, ?2, ?3, ?4, '2026-01-01T00:00:00+00:00')",
                rusqlite::params![id, duration, bpm, failed],
            )
            .unwrap();
        };
        analyze("a", 124.5, false, 200);
        analyze("b", 90.2, false, 200);
        // 失敗した解析と、長さが変わる前の解析は使わない
        analyze("c", 125.0, true, 200);
        analyze("d", 125.0, false, 180);

        let all = |rule| ids(&conn, &rules(MatchMode::All, vec![rule]));
        assert_eq!(all(number(NumberField::Bpm, NumberOp::AtLeast, 120)), ["a"]);
        // 解析したテンポは、四捨五入した整数で比べる
        assert_eq!(
            all(number(NumberField::AnalyzedBpm, NumberOp::Is, 125)),
            ["a"]
        );
        assert_eq!(
            all(number(NumberField::AnalyzedBpm, NumberOp::AtMost, 90)),
            ["b"]
        );
        assert_eq!(
            all(number(NumberField::AnalyzedBpm, NumberOp::IsNot, 125)),
            ["b", "c", "d"]
        );
        assert_eq!(
            all(number(NumberField::SampleRate, NumberOp::AtLeast, 48_000)),
            ["a"]
        );
        assert_eq!(all(number(NumberField::BitDepth, NumberOp::Is, 16)), ["b"]);
        assert_eq!(all(number(NumberField::Channels, NumberOp::Is, 1)), ["b"]);
    }

    /// キー（曲の解析の結果）の条件
    #[test]
    fn test_key_rules() {
        let conn = library();
        let analyze = |id: &str, pitch_class: Option<i32>, mode: Option<i32>| {
            conn.execute(
                "INSERT INTO track_analysis (track_id, duration, key_pitch_class, key_mode,
                                             analyzed_at)
                 VALUES (?1, NULL, ?2, ?3, '2026-01-01T00:00:00+00:00')",
                rusqlite::params![id, pitch_class, mode],
            )
            .unwrap();
        };
        // イ短調（9 + 12）・ハ長調（0）・キーを決められなかった曲（dは解析していない）
        analyze("a", Some(9), Some(1));
        analyze("b", Some(0), Some(0));
        analyze("c", None, None);

        let key = |op, value| {
            ids(
                &conn,
                &rules(MatchMode::All, vec![SmartRule::Key { op, value }]),
            )
        };
        assert_eq!(key(KeyOp::Is, 21), ["a"]);
        assert_eq!(key(KeyOp::Is, 0), ["b"]);
        assert_eq!(key(KeyOp::IsNot, 21), ["b", "c", "d"]);
        assert_eq!(key(KeyOp::IsEmpty, 0), ["c", "d"]);
        assert_eq!(key(KeyOp::IsNotEmpty, 0), ["a", "b"]);
    }

    /// ファイルが見つからない曲の条件
    #[test]
    fn test_missing_rule() {
        let conn = library();
        set(&conn, "b", "missing_since", &"2026-01-02T00:00:00+00:00");

        let missing = |value| {
            ids(
                &conn,
                &rules(MatchMode::All, vec![SmartRule::Missing { value }]),
            )
        };
        assert_eq!(missing(true), ["b"]);
        assert_eq!(missing(false), ["a", "c", "d"]);
    }

    fn in_playlist(op: PlaylistOp, playlist_id: &str) -> SmartRule {
        SmartRule::Playlist {
            op,
            playlist_id: playlist_id.to_string(),
        }
    }

    fn in_smart_playlist(op: PlaylistOp, smart_playlist_id: &str) -> SmartRule {
        SmartRule::SmartPlaylist {
            op,
            playlist_id: smart_playlist_id.to_string(),
        }
    }

    /// ほかのプレイリストを条件にする（通常のプレイリストは入れてある曲、オートプレイリストは条件に合う曲）
    #[test]
    fn test_playlist_rules() {
        let conn = library();
        let manual = crate::playlist::create_playlist(&conn, "車では聴かない").unwrap();
        crate::playlist::add_tracks_to_playlist(&conn, &manual.id, &["a".into(), "c".into()])
            .unwrap();
        // J-Popをタイトル順に1曲まで（a）
        let mut jpop = rules(
            MatchMode::All,
            vec![text(TextField::Genre, TextOp::Is, "J-Pop")],
        );
        jpop.limit = Some(1);
        let smart = super::super::create_smart_playlist(&conn, "J-Pop", &jpop).unwrap();

        let all = |rules_: Vec<SmartRule>| ids(&conn, &rules(MatchMode::All, rules_));
        assert_eq!(
            all(vec![in_playlist(PlaylistOp::Is, &manual.id)]),
            ["a", "c"]
        );
        assert_eq!(
            all(vec![in_playlist(PlaylistOp::IsNot, &manual.id)]),
            ["b", "d"]
        );
        // オートプレイリストは、上限まで求めた曲で比べる
        assert_eq!(
            all(vec![in_smart_playlist(PlaylistOp::Is, &smart.id)]),
            ["a"]
        );
        assert_eq!(
            ids(
                &conn,
                &rules(
                    MatchMode::Any,
                    vec![
                        in_playlist(PlaylistOp::Is, &manual.id),
                        in_smart_playlist(PlaylistOp::Is, &smart.id)
                    ]
                )
            ),
            ["a", "c"]
        );
        let count = |rules_: Vec<SmartRule>| {
            count_tracks(&conn, &rules(MatchMode::All, rules_), context(1)).unwrap()
        };
        assert_eq!(
            count(vec![in_smart_playlist(PlaylistOp::IsNot, &smart.id)]),
            3
        );
        // 種類を取り違えたIDは、曲のないプレイリストとして扱う（通常のプレイリストとオートプレイリストは
        // 別の表）
        assert!(all(vec![in_playlist(PlaylistOp::Is, &smart.id)]).is_empty());
        assert!(all(vec![in_smart_playlist(PlaylistOp::Is, &manual.id)]).is_empty());

        // 消したプレイリストは、曲のないプレイリストとして扱う
        crate::playlist::delete_playlist(&conn, &manual.id).unwrap();
        assert!(all(vec![in_playlist(PlaylistOp::Is, &manual.id)]).is_empty());
        assert_eq!(
            all(vec![in_playlist(PlaylistOp::IsNot, &manual.id)]),
            ["a", "b", "c", "d"]
        );
        super::super::delete_smart_playlist(&conn, &smart.id).unwrap();
        assert!(all(vec![in_smart_playlist(PlaylistOp::Is, &smart.id)]).is_empty());
    }

    /// 保存してある条件が互いを条件にしていても（ほかの版で保存したなど）、求めるのが止まる
    #[test]
    fn test_playlist_rules_stop_at_cycles() {
        let conn = library();
        let first = super::super::create_smart_playlist(&conn, "A", &rules(MatchMode::All, vec![]))
            .unwrap();
        let second = super::super::create_smart_playlist(
            &conn,
            "B",
            &rules(
                MatchMode::All,
                vec![in_smart_playlist(PlaylistOp::Is, &first.id)],
            ),
        )
        .unwrap();
        // 検証を通さずに、AがBを条件にするように書き換える
        let cyclic = rules(
            MatchMode::All,
            vec![in_smart_playlist(PlaylistOp::Is, &second.id)],
        );
        conn.execute(
            "UPDATE smart_playlists SET rules = ?1 WHERE id = ?2",
            rusqlite::params![serde_json::to_string(&cyclic).unwrap(), first.id],
        )
        .unwrap();

        assert!(ids(&conn, &cyclic).is_empty());

        // まとまりの中で互いを条件にしていても止まる
        let cyclic_group = rules(
            MatchMode::All,
            vec![group(MatchMode::Any, cyclic.rules.clone())],
        );
        conn.execute(
            "UPDATE smart_playlists SET rules = ?1 WHERE id = ?2",
            rusqlite::params![serde_json::to_string(&cyclic_group).unwrap(), first.id],
        )
        .unwrap();
        assert!(ids(&conn, &cyclic_group).is_empty());
    }

    /// まとまりの中で、ほかのプレイリストを条件にできる
    #[test]
    fn test_playlist_rules_in_groups() {
        let conn = library();
        let manual = crate::playlist::create_playlist(&conn, "通常").unwrap();
        crate::playlist::add_tracks_to_playlist(&conn, &manual.id, &["d".into()]).unwrap();
        let jazz = rules(
            MatchMode::All,
            vec![text(TextField::Genre, TextOp::Is, "Jazz")],
        );
        let smart = super::super::create_smart_playlist(&conn, "Jazz", &jazz).unwrap();
        let either = group(
            MatchMode::Any,
            vec![
                in_playlist(PlaylistOp::Is, &manual.id),
                in_smart_playlist(PlaylistOp::Is, &smart.id),
            ],
        );

        let list = rules(MatchMode::All, vec![either.clone()]);
        assert_eq!(ids(&conn, &list), ["c", "d"]);
        // まとまりのあるオートプレイリストを、さらに条件にする
        let grouped = super::super::create_smart_playlist(&conn, "まとまり", &list).unwrap();
        assert_eq!(
            ids(
                &conn,
                &rules(
                    MatchMode::All,
                    vec![in_smart_playlist(PlaylistOp::IsNot, &grouped.id)]
                )
            ),
            ["a", "b"]
        );
    }

    #[test]
    fn test_validate_playlist_references() {
        let conn = library();
        let manual = crate::playlist::create_playlist(&conn, "通常").unwrap();
        let first = super::super::create_smart_playlist(&conn, "A", &rules(MatchMode::All, vec![]))
            .unwrap();
        let refers = |id: &str| rules(MatchMode::All, vec![in_smart_playlist(PlaylistOp::Is, id)]);
        let refers_manual = |id: &str| rules(MatchMode::All, vec![in_playlist(PlaylistOp::Is, id)]);
        let second = super::super::create_smart_playlist(&conn, "B", &refers(&first.id)).unwrap();

        let validate = |smart_playlist_id: Option<&str>, rules_: &SmartRules| {
            validate_playlist_references(&conn, smart_playlist_id, rules_)
        };
        assert!(validate(None, &refers_manual(&manual.id)).is_ok());
        assert!(validate(Some(&first.id), &refers_manual(&manual.id)).is_ok());
        // そのオートプレイリスト自身
        assert!(matches!(
            validate(Some(&first.id), &refers(&first.id)),
            Err(AppError::Validation(_))
        ));
        // ないプレイリスト・オートプレイリスト（種類を取り違えたIDを含む）
        let unknown = uuid::Uuid::new_v4().to_string();
        for rules_ in [
            refers(&unknown),
            refers_manual(&unknown),
            refers(&manual.id),
            refers_manual(&first.id),
        ] {
            assert!(matches!(
                validate(None, &rules_),
                Err(AppError::Validation(_))
            ));
        }
        // BはAを条件にしているため、AはBを条件にできない（保存もしない）
        assert!(matches!(
            validate(Some(&first.id), &refers(&second.id)),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            super::super::update_smart_playlist(&conn, &first.id, "A", &refers(&second.id)),
            Err(AppError::Validation(_))
        ));
        // まとまりの中の条件も、同じように調べる（自分自身・互い・ないプレイリスト）
        let in_group = |rules_: SmartRules| {
            rules(
                MatchMode::All,
                vec![
                    SmartRule::Favorite { value: true },
                    group(MatchMode::Any, rules_.rules),
                ],
            )
        };
        assert!(validate(Some(&first.id), &in_group(refers_manual(&manual.id))).is_ok());
        for rules_ in [
            refers(&first.id),
            refers(&second.id),
            refers(&unknown),
            refers_manual(&unknown),
        ] {
            assert!(matches!(
                validate(Some(&first.id), &in_group(rules_)),
                Err(AppError::Validation(_))
            ));
        }
        // 条件にした先の、まとまりの中にある条件も辿る（まとまりの中でAを条件にしたDを、Aの条件にできない）
        let grouped =
            super::super::create_smart_playlist(&conn, "D", &in_group(refers(&first.id))).unwrap();
        assert!(matches!(
            validate(Some(&first.id), &refers(&grouped.id)),
            Err(AppError::Validation(_))
        ));
        // ほかのオートプレイリストを条件にするのはよい
        let third = super::super::create_smart_playlist(&conn, "C", &refers(&second.id)).unwrap();
        assert!(validate(Some(&third.id), &refers(&first.id)).is_ok());
    }

    #[test]
    fn test_validate_key_and_playlist_rules() {
        let key = |op, value| rules(MatchMode::All, vec![SmartRule::Key { op, value }]);
        assert!(validate_rules(&key(KeyOp::Is, 23)).is_ok());
        assert!(validate_rules(&key(KeyOp::Is, 24)).is_err());
        assert!(validate_rules(&key(KeyOp::IsNot, -1)).is_err());
        // 値を使わない比べ方では、値を見ない
        assert!(validate_rules(&key(KeyOp::IsEmpty, 99)).is_ok());

        for rule in [in_playlist, in_smart_playlist] {
            let playlist = |id: &str| rules(MatchMode::All, vec![rule(PlaylistOp::Is, id)]);
            assert!(validate_rules(&playlist(&uuid::Uuid::new_v4().to_string())).is_ok());
            assert!(validate_rules(&playlist("../other")).is_err());
        }
    }
}
