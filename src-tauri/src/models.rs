use serde::{Deserialize, Serialize};

/// 音楽トラックのデータモデル
#[derive(Debug, Serialize, Deserialize, Clone, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub file_path: String,
    pub file_name: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// アルバムアーティスト（タグにない曲は値なし。一覧では、ない場合に`artist`でまとめる）
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i32>,
    pub track_number: Option<i32>,
    pub disc_number: Option<i32>,
    pub duration: Option<i32>,
    // ファイルサイズは2^53未満の前提でnumberとしてエクスポートする
    #[specta(type = specta_typescript::Number)]
    pub file_size: i64,
    pub format: String,
    pub bitrate: Option<i32>,
    pub sample_rate: Option<i32>,
    pub is_favorite: bool,
    /// 評価（半分の星の単位。0は評価なし、7は星3.5、10は星5つ。ADR-082）
    pub rating: i32,
    /// 再生回数（曲の半分か4分を聴いた回数）
    pub play_count: i32,
    /// スキップ回数（再生回数に数える前に、別の曲へ移った回数）
    pub skip_count: i32,
    /// 最後に再生回数に数えた日時
    pub last_played_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// 音量の正規化に使うゲイン（タグにない項目は値なし）
    pub replay_gain: ReplayGain,
    /// 並び順に使う値（読みなど。タグにない項目は値なし）
    pub sort_tags: SortTags,
    /// ファイルが見つからない（再スキャンで見つからなくなった曲。利用者が外すまで残す）
    pub is_missing: bool,
    /// コンピレーション（複数のアーティストの曲を集めたアルバム）の印。アルバムアーティストがない曲は、
    /// 「Various Artists」のアルバムにまとめる（`group_artist`。ADR-093）
    pub compilation: bool,
    /// 一覧の列・検索に使う、タグとファイルの情報のうち、詳しい項目（ADR-115）
    pub details: TrackDetails,
    /// ファイルに埋め込まれたアルバムアート・歌詞があるか（ADR-192）
    ///
    /// オートプレイリストの条件（SQL）だけで使うため、フロントエンドへは渡さない。
    #[serde(skip)]
    pub embedded: EmbeddedContent,
    /// CUEシートの曲（アルバム1ファイルの中の1曲）の、元の音声ファイルと範囲（ふつうの曲はnull。ADR-123）
    ///
    /// CUEシートの曲の`file_path`は、仮のパス（`アルバム.cue#03`。`cue::virtual_path`）。
    pub cue: Option<TrackCue>,
}

/// CUEシートの曲の、元の音声ファイルと範囲（ADR-123）
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrackCue {
    /// 曲の入っている音声ファイル
    pub source: String,
    /// 曲の始まりと終わり（1/75秒。終わりがnullなら、ファイルの終わりまで）
    #[specta(type = specta_typescript::Number)]
    pub start: i64,
    #[specta(type = Option<specta_typescript::Number>)]
    pub end: Option<i64>,
}

/// 曲の、一覧の列・検索に使う項目のうち、詳しい項目（作曲者・BPM・ビット深度など。ADR-115）
///
/// タグ・ファイルの項目は、取り込み・再スキャン・編集の保存で記録する。解析の項目は、曲の解析の結果
/// （`track_analysis`。ADR-104）から読む。
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrackDetails {
    pub composer: Option<String>,
    pub grouping: Option<String>,
    pub comment: Option<String>,
    /// BPM（タグの値。整数）
    pub bpm: Option<i32>,
    /// ビット深度（PCMの形式など、ファイルが持つ場合だけ）
    pub bit_depth: Option<i32>,
    /// チャンネル数
    pub channels: Option<i32>,
    /// 曲の解析で求めたテンポ（BPM。解析していない・できなかった曲と、解析の後に長さが変わった曲はなし）
    pub analyzed_bpm: Option<f64>,
    /// 曲の解析で求めたキー（主音の0〜11。短調は12を足す。なしの扱いは`analyzed_bpm`と同じ）
    pub analyzed_key: Option<i32>,
}

/// ファイルに埋め込まれたアルバムアート・歌詞があるか（ADR-192）
///
/// フォルダの画像・歌詞ファイルは含まない（`sidecar`が、別の列に記録する）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EmbeddedContent {
    /// 表示できる画像
    pub art: bool,
    pub lyrics: bool,
}

/// コンピレーションの印があり、アルバムアーティストのない曲をまとめるアルバムアーティスト
///
/// アルバムの識別（`get_album_tracks`に渡す値）に使うため、表示の言語によらず固定にする。
pub const VARIOUS_ARTISTS: &str = "Various Artists";

impl Track {
    /// アルバム・アーティストの一覧で、この曲をまとめるアーティスト（ADR-022・ADR-093）
    ///
    /// アルバムアーティスト。なければ、コンピレーションの曲は`VARIOUS_ARTISTS`、ほかの曲は曲のアーティスト。
    /// `repository::ALBUM_ARTIST`（SQLの式）と同じ規則にする。
    pub fn group_artist(&self) -> Option<&str> {
        self.album_artist
            .as_deref()
            .or_else(|| self.compilation.then_some(VARIOUS_ARTISTS))
            .or(self.artist.as_deref())
    }
}

/// 再生回数・スキップ回数の上限（`Track`の`play_count`・`skip_count`が`i32`のため）
///
/// これを超える値がDBに1曲でも入ると、その曲を含む一覧を読めなくなる。DBへ書く値はこの値までに
/// 収める（ライブラリのXMLの取り込み・回数の加算）。
pub const MAX_PLAY_COUNT: i64 = i32::MAX as i64;

/// 並び順に使う値（ソート用のタグ。`TITLESORT`・`ARTISTSORT`・`ALBUMSORT`・`ALBUMARTISTSORT`）
///
/// 漢字の名前を読みの順に並べるための読み仮名などが入る。値のない項目は、表示用の値
/// （タイトル・アーティストなど）で並べる。
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SortTags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
}

/// M3Uのファイル1つを読み込んだ結果
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct M3uImportResult {
    /// 読み込んだファイルの名前
    pub file_name: String,
    /// 作ったプレイリストのIDと名前（対応する曲が1つもない・読めなかった場合は作らず、null）
    pub playlist_id: Option<String>,
    pub playlist_name: Option<String>,
    /// プレイリストに入れた曲数
    pub added_count: u32,
    /// 同じ曲が2回以上書かれていて、飛ばした数（プレイリストには、同じ曲を1回だけ入れる）
    pub duplicate_count: u32,
    /// ライブラリの曲と対応が付かなかった行の数
    pub unmatched_count: u32,
    /// 対応が付かなかった行（M3Uに書かれていたまま。多い場合は先頭の一部だけ）
    pub unmatched: Vec<String>,
    /// ファイルを読めなかった場合のエラー
    pub error: Option<String>,
}

/// プレイリストをM3U8へ書き出した結果
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct M3uExportResult {
    /// 書き出したファイルの名前
    pub file_name: String,
    /// 書き出した曲数
    pub track_count: u32,
}

/// 表示しているアルバムアートが、どこの画像か
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum AlbumArtSource {
    /// 音楽ファイルに埋め込まれた画像
    Embedded,
    /// 音楽ファイルと同じフォルダの画像（`cover.jpg`など）
    Folder,
}

/// トラックのアルバムアートの情報（アルバムアートの画面に出す）
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AlbumArtInfo {
    pub source: AlbumArtSource,
    /// フォルダの画像のファイル名（埋め込みの画像ではNone）
    pub file_name: Option<String>,
    /// MIMEタイプ（image/jpeg, image/png など）
    pub mime_type: String,
    /// 画像データのサイズ（バイト）
    pub size: u32,
    /// 幅・高さ（ピクセル。読めない場合はNone）
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// ライブラリのXML（iTunes形式）を取り込んだ結果
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryXmlImportResult {
    /// 取り込んだファイルの名前
    pub file_name: String,
    /// XMLの中の曲数（ファイルの場所がある曲）
    pub track_count: u32,
    /// ライブラリの曲と対応が付いた曲数
    pub matched_count: u32,
    /// 再生回数などの値が変わった曲数
    pub updated_count: u32,
    /// ライブラリの曲と対応が付かなかった曲数
    pub unmatched_count: u32,
    /// 対応が付かなかった曲の場所（多い場合は先頭の一部だけ）
    pub unmatched: Vec<String>,
    /// 作ったプレイリストの数
    pub playlist_count: u32,
    /// 対応する曲が1つもなく、作らなかったプレイリストの数
    pub skipped_playlist_count: u32,
}

/// 再生履歴の1件（再生回数に数えた再生）
///
/// 曲の情報は持たない（フロントエンドが、全曲の一覧のキャッシュからトラックIDで引く）。
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlayHistoryEntry {
    /// 履歴のID（同じ曲が何度も出るため、行の識別に使う）
    #[specta(type = specta_typescript::Number)]
    pub id: i64,
    pub track_id: String,
    /// 再生回数に数えた日時（RFC 3339。UTC）
    pub played_at: String,
}

/// 音量の正規化に使うゲインとピーク（ReplayGainのタグ、またはEBU R128のタグから読み取る）
///
/// ゲインはReplayGainの基準（-18 LUFS）に合わせたdB。ピークは最大振幅（1.0がフルスケール）。
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReplayGain {
    pub track_gain: Option<f64>,
    pub track_peak: Option<f64>,
    pub album_gain: Option<f64>,
    pub album_peak: Option<f64>,
}

/// プレイリストのデータモデル
#[derive(Debug, Serialize, Deserialize, Clone, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    /// 入っている曲（プレイリストの中の並び順）
    pub tracks: Vec<PlaylistTrack>,
    /// 入っているフォルダ（値なしは、フォルダの外）
    pub folder_id: Option<String>,
    /// 手動の並び順での位置（同じフォルダの中で、小さい方が先）
    pub position: i32,
    pub created_at: String,
    pub updated_at: String,
}

/// オートプレイリスト（条件で曲を集めるプレイリスト。ADR-042・ADR-127）
///
/// 通常のプレイリスト（`Playlist`）とは別の表に持つ。曲の一覧は持たず、開くたびに条件から求める。
/// フォルダには入れない。
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SmartPlaylist {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    /// 条件（読めない条件は、どの曲にも合わない条件。`SmartRules::unreadable`）
    pub rules: crate::smart_playlist::SmartRules,
    /// 手動の並び順での位置（小さい方が先）
    pub position: i32,
    pub created_at: String,
    pub updated_at: String,
}

/// プレイリストのフォルダ（1階層。フォルダの中にフォルダは作らない）
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistFolder {
    pub id: String,
    pub name: String,
    /// 手動の並び順での位置（小さい方が先）
    pub position: i32,
    pub created_at: String,
}

/// プレイリスト内のトラック情報
#[derive(Debug, Serialize, Deserialize, Clone, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistTrack {
    pub track_id: String,
    pub position: i32,
    pub added_at: String,
}

/// 曲のタグ（編集画面で扱う項目）
///
/// 読み出し（`get_track_tags`）では、ファイルのタグの内容を表す（タグにない項目は値なし）。
/// 書き込み（`update_track_metadata`・`update_multiple_tracks_metadata`）では、値のない項目の
/// 扱いがコマンドによって違う（1曲の編集はタグから取り除き、一括編集は変えない）。
///
/// データベースに保存するのは、一覧・検索に使う項目（タイトル・アーティスト・アルバム・
/// アルバムアーティスト・ジャンル・年・トラック番号・ディスク番号）だけで、そのほかは
/// ファイルのタグだけにある。
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    #[specta(optional)]
    pub title: Option<String>,
    #[specta(optional)]
    pub artist: Option<String>,
    #[specta(optional)]
    pub album: Option<String>,
    #[specta(optional)]
    pub genre: Option<String>,
    #[specta(optional)]
    pub year: Option<i32>,
    /// 発売日（`1999`・`1999-05`・`1999-05-03`。`year`と同じタグの項目の、月日まで含む値。ADR-185）
    ///
    /// 書き込みでは、値があれば`year`より優先する。値がなく`year`だけがある時は、タグの月日を
    /// 残して年だけを変える。
    #[specta(optional)]
    pub release_date: Option<String>,
    #[specta(optional)]
    pub track_number: Option<i32>,
    #[specta(optional)]
    pub disc_number: Option<i32>,
    #[specta(optional)]
    pub album_artist: Option<String>,
    #[specta(optional)]
    pub composer: Option<String>,
    /// アルバムのトラックの総数
    #[specta(optional)]
    pub track_total: Option<i32>,
    /// アルバムのディスクの総数
    #[specta(optional)]
    pub disc_total: Option<i32>,
    /// グループ（作品のまとまりなど）
    #[specta(optional)]
    pub grouping: Option<String>,
    #[specta(optional)]
    pub bpm: Option<i32>,
    /// コンピレーション（複数のアーティストの曲を集めたアルバム）の印
    #[specta(optional)]
    pub compilation: Option<bool>,
    #[specta(optional)]
    pub comment: Option<String>,
    /// 歌詞（時刻のないテキスト）
    #[specta(optional)]
    pub lyrics: Option<String>,
    /// 並び順に使う値（読みなど。`SortTags`を参照）
    #[specta(optional)]
    pub title_sort: Option<String>,
    #[specta(optional)]
    pub artist_sort: Option<String>,
    #[specta(optional)]
    pub album_sort: Option<String>,
    #[specta(optional)]
    pub album_artist_sort: Option<String>,
    /// 作詞者（`;`で区切ると複数の値。指揮者・リミキサー・レーベルも同じ）
    #[specta(optional)]
    pub lyricist: Option<String>,
    #[specta(optional)]
    pub conductor: Option<String>,
    #[specta(optional)]
    pub remixer: Option<String>,
    #[specta(optional)]
    pub label: Option<String>,
    /// 最初に発売された日（再発・リマスターの元の発売日。形は`release_date`と同じ）
    #[specta(optional)]
    pub original_date: Option<String>,
    /// 著作権の表示
    #[specta(optional)]
    pub copyright: Option<String>,
    /// 作品名（クラシックの曲の、楽章をまとめた作品）
    #[specta(optional)]
    pub work: Option<String>,
    /// 楽章名
    #[specta(optional)]
    pub movement: Option<String>,
}

impl Metadata {
    /// 並び順に使う値を、トラックに持たせる形にする
    pub fn sort_tags(&self) -> SortTags {
        SortTags {
            title: self.title_sort.clone(),
            artist: self.artist_sort.clone(),
            album: self.album_sort.clone(),
            album_artist: self.album_artist_sort.clone(),
        }
    }
}

/// アルバムの一覧の1件（曲は含めない。曲は`get_album_tracks`で取得する）
///
/// アルバムは「アルバムアーティスト（なければ曲のアーティスト）＋アルバム名」でまとめる。
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSummary {
    pub name: String,
    /// 並び順に使う値（アルバムの曲のソート用のタグ。なければ値なしで、`name`で並べる）
    pub sort_name: Option<String>,
    /// アルバムをまとめたアーティスト（アルバムアーティスト。なければ曲のアーティスト）
    pub artist: Option<String>,
    /// まとめたアーティストの並び順に使う値（アルバムの曲のうち最初に見つかったもの。なければ値なし）
    ///
    /// アルバムの画面のリスト表示で、アルバムアーティストを並べるために使う。
    pub artist_sort_name: Option<String>,
    /// アルバムの年（曲の年のうち、最も多いもの。同じ数なら古い方。年のある曲がなければ値なし）
    ///
    /// アルバムの画面で、年の順に並べるために使う（フロントエンドの`albumYear`と同じ規則。ADR-177）。
    pub year: Option<i32>,
    /// アルバムを追加した日時（アルバムの曲のうち、最も新しいもの。「最近追加した曲」と同じ）
    pub added_at: String,
    pub track_count: i32,
    pub total_duration: i32,
    pub representative_track_id: String,
}

/// アーティストの一覧の1件（アルバムと曲は含めない。`get_artist_albums`で取得する）
///
/// アーティストは、アルバムアーティスト（なければ曲のアーティスト）でまとめる。
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ArtistSummary {
    pub name: String,
    /// 並び順に使う値（アーティストの曲のソート用のタグ。なければ値なしで、`name`で並べる）
    pub sort_name: Option<String>,
    pub album_count: i32,
    pub track_count: i32,
    pub total_duration: i32,
    pub representative_track_id: String,
}

/// ジャンル・作曲者の一覧の1件（値ごとに曲をまとめたもの）
///
/// 曲は含めない。曲は`get_genre_tracks`・`get_composer_tracks`で取得する。
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TagValueSummary {
    pub name: String,
    pub track_count: i32,
    pub total_duration: i32,
    pub representative_track_id: String,
}

/// アルバムとその曲（アーティスト・アルバムアーティストの詳細で、アルバムごとに曲を表示するために使う）
#[derive(Debug, Serialize, Deserialize, Clone, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AlbumGroup {
    pub name: String,
    /// 並び順に使う値（`AlbumSummary::sort_name`と同じ）
    pub sort_name: Option<String>,
    pub artist: Option<String>,
    pub track_count: i32,
    pub total_duration: i32,
    pub representative_track_id: String,
    pub tracks: Vec<Track>,
}

/// 再生回数に数えた結果（新しい再生回数と、記録した最後に再生した日時）
///
/// フロントエンドは、キャッシュにあるその曲をこの値で書き換える（日時をDBと同じ書式にするため）。
#[derive(Debug, Serialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlayCountUpdate {
    pub play_count: i32,
    pub last_played_at: String,
}

/// 再生履歴のID（`PlayHistoryEntry::id`。コマンドの引数に使う）
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq, specta::Type)]
#[serde(transparent)]
pub struct PlayHistoryId(#[specta(type = specta_typescript::Number)] pub i64);

/// 曲の再生の記録（再生回数・スキップ回数・最後に再生した日時）
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlayStats {
    pub play_count: i32,
    pub skip_count: i32,
    /// 最後に再生した日時（RFC 3339。再生していない・分からない場合は`None`）
    pub last_played_at: Option<String>,
}

/// 曲の再生の記録を変えた結果（変える前と後の値）
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlayStatsChange {
    pub track_id: String,
    pub before: PlayStats,
    pub after: PlayStats,
}

/// 取り消した再生（再生回数のリセット・再生履歴の削除の結果。ADR-183）
///
/// フロントエンドは、キャッシュの曲を`after`の値で書き換え、「元に戻す」で、このまま
/// `restore_plays`へ渡す。
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RemovedPlays {
    /// 消した再生履歴（再生回数のリセットでは空）
    pub entries: Vec<PlayHistoryEntry>,
    /// 値が変わった曲
    pub changes: Vec<PlayStatsChange>,
}
