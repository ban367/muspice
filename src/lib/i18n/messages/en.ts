/**
 * 英語のメッセージ（形は日本語（`ja.ts`）の`Messages`型に合わせる）
 */
import type { ErrorReason, Messages } from './ja.js';

/** 数に合わせて単数形・複数形を選ぶ */
function plural(count: number, one: string, other: string): string {
  return `${count} ${count === 1 ? one : other}`;
}

export const en: Messages = {
  common: {
    rangeSeparator: '–',
    cueFormat: (format) => `${format} (CUE)`,
    ok: 'OK',
    cancel: 'Cancel',
    close: 'Close',
    undo: 'Undo',
    discardConfirm: 'Discard what you entered and close?',
    keepEditing: 'Keep Editing',
    discardAndClose: 'Discard and Close',
    delete: 'Delete',
    deleting: 'Deleting...',
    save: 'Save',
    saving: 'Saving...',
    apply: 'Apply',
    loading: 'Loading...',
    loadFailed: 'Could not load',
    errorOccurred: 'An error occurred',
    unknownError: 'Unknown error',
    unknownArtist: 'Unknown Artist',
    unknownAlbum: 'Unknown Album',
    unknownGenre: 'Unknown Genre',
    unknownComposer: 'Unknown Composer',
    fileMissing: 'File not found',
    more: 'More',
    play: 'Play',
    playAll: 'Play All',
    playNow: 'Play Now',
    playNext: 'Play Next',
    addToQueue: 'Add to End of Queue',
    replaceQueue: 'Replace Queue and Play',
    albumArt: 'Album art',
    trackCount: (count) => plural(count, 'track', 'tracks'),
    addToFavorites: 'Add to Favorites',
    removeFromFavorites: 'Remove from Favorites',
    trackCountAndDuration: (count, duration) => `${plural(count, 'track', 'tracks')} · ${duration}`,
    itemCount: (count) => `${count}`,
    disc: (number) => `Disc ${number}`
  },

  fields: {
    title: 'Title',
    artist: 'Artist',
    album: 'Album',
    genre: 'Genre',
    year: 'Year',
    duration: 'Time',
    rating: 'Rating',
    playCount: 'Plays',
    albumArtist: 'Album Artist',
    composer: 'Composer',
    grouping: 'Grouping',
    comment: 'Comment',
    lyrics: 'Lyrics',
    trackNumber: 'Track number',
    trackTotal: 'Track total',
    discNumber: 'Disc number',
    discTotal: 'Disc total',
    bpm: 'BPM',
    compilation: 'Compilation',
    favorite: 'Favorite',
    skipCount: 'Skips',
    lastPlayedAt: 'Last Played',
    createdAt: 'Date Added',
    format: 'Format',
    bitrate: 'Bitrate',
    sampleRate: 'Sample Rate',
    fileSize: 'Size',
    filePath: 'Location',
    bitDepth: 'Bit Depth',
    channels: 'Channels',
    analyzedBpm: 'Tempo (Analyzed)',
    analyzedKey: 'Key (Analyzed)',
    titleSort: 'Sort Title',
    artistSort: 'Sort Artist',
    albumArtistSort: 'Sort Album Artist',
    albumSort: 'Sort Album',
    releaseDate: 'Year / Date',
    originalDate: 'Original Release Date',
    lyricist: 'Lyricist',
    conductor: 'Conductor',
    remixer: 'Remixer',
    label: 'Label',
    copyright: 'Copyright',
    work: 'Work',
    movement: 'Movement'
  },

  format: {
    totalDuration: (hours, minutes) => (hours > 0 ? `${hours} hr ${minutes} min` : `${minutes} min`)
  },

  errors: {
    // バックエンドのメッセージは日本語のため、英語ではすべてのコードを汎用メッセージにする
    byCode: {
      NOT_FOUND: 'The item could not be found. It may have been moved or deleted.',
      VALIDATION: 'The input is invalid. Please check the values and try again.',
      BUSY: 'Another task is running. Wait for it to finish, or stop it, and try again.',
      UNAVAILABLE:
        'The device is not available. It may have been disconnected, or another app may be using it.',
      DATABASE: 'A database error occurred. Please try again.',
      IO: 'A file error occurred. Please check the file.',
      METADATA: 'Failed to process the metadata. The file may be corrupted.',
      PLAYBACK:
        'This file could not be played. The format may be unsupported, the file may be corrupted, or the output device may be unavailable.'
    },
    // 利用者が画面で直せる理由（バックエンドの`error::reason`の文）は、英語でも理由を出す
    byReason: {
      conversionRunning: 'A format conversion is running.',
      loudnessScanRunning: 'A loudness scan is running.',
      organizeRunning: 'Files are being organized.',
      otherSyncRunning: 'Another device is being synced.',
      ejectDuringSync: "The device can't be ejected while a sync is running.",
      deviceSyncing:
        "This device can't be changed while it is being synced. Try again when it ends.",
      analysisRunning: 'Track analysis is running. Stop it before deleting the results.',
      deviceLostDuringSync: 'The sync was stopped because the device is no longer available.',
      ejectFailed: 'The device could not be ejected. Another app may have files on it open.',
      deviceNotRegisteredHere:
        'The device was not found. It may have been removed, or another drive with the same name is connected.',
      deviceAlreadyEjected: 'The device was not found. It may already have been ejected.',
      syncNothingSelected: 'Choose what to sync: all tracks or playlists.',
      deviceStorageFull: 'There is not enough free space on the device.',
      deviceFolderInUse: 'This folder is already the destination of another device.',
      deviceFolderOverlapsLibrary:
        "A folder that overlaps a library folder can't be used as a destination.",
      deviceTemplateUnreadable:
        "The device's path template can't be read. Fix the template on the device page.",
      deviceNameEmpty: 'Enter a device name.',
      deviceManifestNewer:
        "This device was synced with a newer version of Muspice, so this version can't sync it.",
      templateEmpty: 'Enter a template.',
      templateTooLong: 'The template is too long.',
      templateNoFileName: 'Add a file name template after the last "/".',
      templateNoField:
        'Include a field such as %title% in the file name (the part after the last "/").',
      templateUnclosedPercent: 'A "%" is not closed.',
      templateUnknownField: 'The template uses a field that is not available.',
      templateNestedBracket: 'A "[" can\'t be written inside another "[".',
      templateUnmatchedBracket: 'A "]" has no matching "[".',
      templateUnclosedBracket: 'A "[" is not closed.',
      rulesTooMany: 'There are too many rules (up to 50).',
      ruleLimitOutOfRange: 'The track limit must be between 1 and 100000.',
      ruleValueEmpty: 'Enter a value for the rule.',
      ruleValueTooLong: 'The rule value is too long (up to 255 characters).',
      ruleNumberOutOfRange: 'A number in a rule is out of range.',
      ruleRangeOrder:
        'For a range rule, enter the smaller value first and the larger value second.',
      ruleDaysOutOfRange: 'The number of days must be between 1 and 36500.',
      rulePlaylistMissing: 'A playlist used in a rule was not found.',
      ruleRefersToItself: "An auto playlist can't be used in its own rules.",
      ruleSmartPlaylistMissing: 'An auto playlist used in a rule was not found.',
      ruleCircular:
        "The auto playlist used in a rule already uses this auto playlist in its rules. Two auto playlists can't refer to each other.",
      playlistNameEmpty: 'Enter a playlist name.',
      playlistNameTooLong: 'The playlist name must be 100 characters or fewer.',
      playlistNameInvalidChars: "The playlist name contains characters that can't be used.",
      folderNameEmpty: 'Enter a folder name.',
      folderNameTooLong: 'The folder name must be 100 characters or fewer.',
      descriptionTooLong: 'The description must be 1000 characters or fewer.',
      imageNotJpegOrPng: 'Choose a JPEG or PNG image.',
      imageTooLarge: 'The image is too large.',
      yearOutOfRange: 'The year must be between 1000 and 9999.',
      dateInvalid:
        'Enter a date as a year, a year and month, or a full date, such as 1999, 1999-05 or 1999-05-03.',
      bpmOutOfRange: 'BPM must be between 1 and 999.',
      ratingInvalid: 'The rating must be between 0 and 5 stars, in steps of 0.5.',
      musicFolderNotRemovable:
        "The music folder can't be removed. To use another folder, change the music folder.",
      exclusionOutsideLibrary: 'Choose a folder inside a library folder.',
      exclusionIsLibraryFolder: "A library folder itself can't be excluded.",
      exclusionAlreadyExcluded: 'This folder is already excluded, or is inside an excluded folder.',
      musicFolderNotSet: 'The music folder is not set.',
      musicFolderDriveFull: "There is not enough free space on the music folder's drive.",
      importNoMusicFiles: 'There are no music files that can be imported.',
      importChoicePending:
        'A folder is waiting for you to choose how to import it (reference or copy). Choose or cancel first, then import.',
      libraryXmlNoTracks:
        'This file has no tracks that can be imported. Choose a library XML file in the iTunes format.',
      backupFolderInAppData:
        "A folder inside the app data folder can't be used as the additional backup folder.",
      backupFolderMissing:
        'The additional backup folder is not found. Check the connection to the drive.',
      locateFileInLibrary: 'The chosen file is already in the library as another track.',
      locateFileUnsupported: 'The chosen file is not a supported music file.',
      locateFileAlreadyFound: "This track's file has already been found.",
      cueTrackReadOnly:
        "Tracks from a CUE sheet don't support operations that rewrite the file (editing tags or album art, organizing files, converting formats, loudness scans).",
      cueTrackNotLocatable:
        'A file location can\'t be set for a track from a CUE sheet. Use "Search in Folder...", or rescan the folder that contains the CUE sheet.'
    } satisfies Record<ErrorReason, string>,
    unknown: 'An error occurred',
    withContext: (context, message) => `${context}: ${message}`,
    playbackFailed: 'Failed to play the track',
    screen: {
      title: 'This screen could not be shown',
      hint: 'If trying again does not help, restart the app. The details of the error are in the log, which you can open with "Show Log Folder" in the Help menu.',
      notFound: 'This screen was not found',
      retry: 'Try Again',
      reload: 'Reload',
      home: 'Back to Songs'
    }
  },

  operations: {
    fetchTracks: 'Loading tracks',
    searchTracks: 'Searching tracks',
    fetchFavorites: 'Loading favorites',
    fetchMostPlayed: 'Loading most played tracks',
    fetchPlayHistory: 'Loading play history',
    fetchAlbums: 'Loading albums',
    fetchArtists: 'Loading artists',
    fetchGenres: 'Loading genres',
    fetchComposers: 'Loading composers',
    setFavorite: 'Updating favorites',
    setRating: 'Setting rating',
    resetPlayCounts: 'Resetting play counts',
    deletePlayHistory: 'Deleting play history',
    restorePlays: 'Restoring the plays',
    deleteTracks: 'Deleting tracks',
    deleteTracksAndFiles: 'Deleting tracks and files',
    reloadLibrary: 'Reloading the library',
    loudnessScan: 'Analyzing loudness',
    musicAnalysis: 'Analyzing tracks',
    convert: 'Converting',
    showInFolder: 'Showing the file',
    copyTracks: 'Copying the tracks',
    fetchPlaylists: 'Loading playlists',
    fetchSmartPlaylists: 'Loading auto playlists',
    createSmartPlaylist: 'Creating auto playlist',
    updateSmartPlaylist: 'Updating auto playlist',
    deleteSmartPlaylist: 'Deleting auto playlist',
    saveSmartPlaylistAsPlaylist: 'Saving as a playlist',
    countSmartPlaylistTracks: 'Counting matching tracks',
    reshuffleSmartPlaylists: 'Reshuffling tracks',
    createPlaylist: 'Creating the playlist',
    addTrackToPlaylist: 'Adding the track to the playlist',
    removeTrackFromPlaylist: 'Removing the track from the playlist',
    restorePlaylistTracks: 'Putting the tracks back in the playlist',
    updatePlaylistInfo: 'Updating the playlist',
    movePlaylist: 'Moving the playlist',
    fetchPlaylistFolders: 'Loading folders',
    createPlaylistFolder: 'Creating the folder',
    renamePlaylistFolder: 'Renaming the folder',
    deletePlaylistFolder: 'Deleting the folder',
    reorderPlaylistTracks: 'Reordering tracks',
    deletePlaylist: 'Deleting the playlist',
    importM3u: 'Importing playlists',
    importLibraryXml: 'Importing the library XML',
    exportLibrary: 'Exporting the library',
    undoTagWrite: 'Undoing the tag changes',
    exportM3u: 'Exporting the playlist',
    fetchAlbumArtInfo: 'Loading the album art details',
    loadSettings: 'Loading settings',
    loadOutputDevices: 'Loading output devices',
    loadGlobalShortcuts: 'Loading global shortcuts',
    saveSettings: 'Saving settings',
    openProjectPage: 'Opening the page',
    fetchLibraryFolders: 'Loading library folders',
    fetchRemovedTracks: 'Loading removed tracks',
    pickAiShuffleTrack: 'Picking a track for AI Shuffle',
    fillAutoDj: 'Picking tracks for Auto DJ',
    restoreRemovedTracks: 'Restoring removed tracks',
    rescanLibraryFolder: 'Rescanning',
    rescanOutsideTracks: 'Checking tracks outside library folders',
    removeLibraryFolder: 'Removing the library folder',
    planLibraryFolderRelocation: 'Checking the new location',
    relocateLibraryFolder: 'Changing the location of the library folder',
    exportLibraryBackup: 'Saving the backup',
    planLibraryRestore: 'Checking the backup',
    restoreLibraryBackup: 'Restoring from the backup',
    fetchBackupFolder: 'Loading the additional backup folder',
    chooseBackupFolder: 'Choosing the additional backup folder',
    clearBackupFolder: 'Removing the additional backup folder',
    showBackupFolder: 'Showing the additional backup folder',
    removeMissingTracks: 'Removing missing tracks',
    locateTrackFile: 'Locating the file',
    findMissingTracksInFolder: 'Searching for missing tracks',
    addLibraryFolderExclusion: 'Adding the excluded folder',
    removeLibraryFolderExclusion: 'Removing the excluded folder',
    removeExcludedTracks: 'Removing the tracks in the excluded folder',
    fetchMusicFolder: 'Loading the music folder',
    setMusicFolder: 'Setting the music folder',
    pickMusicFolder: 'Choosing the music folder',
    fetchDevices: 'Loading devices',
    registerDevice: 'Adding the device',
    updateDevice: 'Changing the device settings',
    relinkDevice: 'Changing the destination',
    removeDevice: 'Removing the device',
    ejectDevice: 'Ejecting the device',
    cancelDeviceSync: 'Stopping the sync'
  },

  notices: {
    trackFileMissing: 'This track cannot be played because its file was not found',
    playlistCreated: 'Playlist created',
    smartPlaylistCreated: 'Auto playlist created',
    smartPlaylistUpdated: 'Auto playlist updated',
    smartPlaylistDeleted: 'Auto playlist deleted',
    tracksAddedToPlaylist: (count, name) =>
      `Added ${plural(count, 'track', 'tracks')} to "${name}"`,
    cueTracksSkipped: (count) =>
      `Skipped ${plural(count, 'cue sheet track', 'cue sheet tracks')}, which this action does not support`,
    tracksAlreadyInPlaylist: (name) => `Already in "${name}"`,
    playCountsReset: (count) => `Reset the play count of ${plural(count, 'track', 'tracks')}`,
    playHistoryDeleted: (count) =>
      `Deleted ${plural(count, 'play', 'plays')} from the history and lowered the play counts to match`,
    playHistoryCleared: (count) =>
      `Deleted the whole play history (${plural(count, 'play', 'plays')})`,
    playsRestored: 'Restored the plays',
    tracksRemovedFromPlaylist: (count) =>
      `Removed ${plural(count, 'track', 'tracks')} from the playlist`,
    tracksRestoredToPlaylist: (count) =>
      `Put ${plural(count, 'track', 'tracks')} back in the playlist`,
    playlistCreatedWithTracks: (name, count) =>
      `Created the playlist "${name}" (${plural(count, 'track', 'tracks')})`,
    playlistInfoUpdated: 'Playlist updated',
    tracksReordered: 'Reordered the tracks',
    playlistDeleted: 'Playlist deleted',
    m3uImported: (name, count) =>
      `Imported the playlist "${name}" (${plural(count, 'track', 'tracks')})`,
    m3uImportedMany: (count) => `Imported ${plural(count, 'playlist', 'playlists')}`,
    m3uExported: (fileName, count) =>
      `Exported to "${fileName}" (${plural(count, 'track', 'tracks')})`,
    playlistsExported: (folder, count) =>
      `Exported ${plural(count, 'playlist', 'playlists')} to "${folder}"`,
    noPlaylistsToExport: 'There are no playlists to export (auto playlists are not exported)',
    tracksRemovedFromLibrary: (count) =>
      count === 1
        ? 'Removed the track from the library'
        : `Removed ${count} tracks from the library`,
    tracksAndFilesDeleted: (count) =>
      count === 1 ? 'Deleted the track and its file' : `Deleted ${count} tracks and their files`,
    tracksDeletedAndFilesTrashed: (count) =>
      count === 1
        ? 'Deleted the track and moved its file to the Trash'
        : `Deleted ${count} tracks and moved their files to the Trash`,
    tracksPartiallyDeleted: (deleted, failed) =>
      `Deleted ${plural(deleted, 'track', 'tracks')} (${failed} could not be deleted)`,
    allTracksDeleteFailed: 'Failed to delete all of the tracks',
    tracksRated: (count) => `Changed the rating of ${plural(count, 'track', 'tracks')}`,
    tracksPartiallyRated: (rated, failed) =>
      `Changed the rating of ${plural(rated, 'track', 'tracks')} (${failed} could not be changed)`,
    allTracksRatingFailed: 'Failed to change the rating',
    tracksCopied: (count) => `Copied ${plural(count, 'track', 'tracks')}`,
    tracksPartiallyCopied: (copied, missing) =>
      `Copied ${plural(copied, 'track', 'tracks')} (only the names of ${missing} missing)`,
    onlyTrackNamesCopied: 'Copied only the names because the files are missing'
  },

  validation: {
    tooLong: (field, maxLength, length) =>
      `${field} must be ${maxLength} characters or fewer (currently ${length})`,
    numberOutOfRange: (field, min, max) =>
      `${field} must be a whole number between ${min} and ${max}`,
    dateInvalid: (field) =>
      `${field} must be a year, a year and month, or a full date, such as 1999, 1999-05 or 1999-05-03`,
    playlistNameRequired: 'Enter a playlist name',
    playlistNameTooLong: 'The playlist name must be 100 characters or fewer',
    playlistNameInvalid: 'The playlist name contains characters that cannot be used',
    folderNameRequired: 'Enter a folder name',
    folderNameTooLong: 'The folder name must be 100 characters or fewer',
    descriptionTooLong: 'The description must be 1000 characters or fewer',
    inputRequired: 'Enter a value'
  },

  dialog: {
    confirmTitle: 'Confirm'
  },

  trackList: {
    outsideMusicFolder: 'Outside the music folder',
    columns: 'Columns',
    resetSort: 'Reset Sort Order',
    resetColumns: 'Reset Columns and Sort Order',
    /** Totals below the list (ADR-114) */
    summary: (count, duration, size) =>
      `${plural(count, 'track', 'tracks')} · ${duration} · ${size}`,
    selectionSummary: (count, duration, size) =>
      `${plural(count, 'track', 'tracks')} selected (${duration} · ${size})`,
    sortedColumn: (column, descending) =>
      `${column} (sorted ${descending ? 'descending' : 'ascending'})`
  },

  player: {
    noTrack: 'Select a track to play',
    revealCurrentTrack: 'Show the current track in the list (⌘L)',
    shuffleTitle: 'Shuffle (S)',
    shuffle: 'Shuffle',
    aiShuffleTitle: 'AI Shuffle (adds a track that suits the current one each time a track starts)',
    aiShuffle: 'AI Shuffle',
    previousTitle: 'Previous (⌘←)',
    previous: 'Previous track',
    playTitle: 'Play (Space)',
    pauseTitle: 'Pause (Space)',
    play: 'Play',
    pause: 'Pause',
    nextTitle: 'Next (⌘→)',
    next: 'Next track',
    repeatTitle: (mode) => `Repeat (R): ${mode}`,
    repeat: (mode) => `Repeat: ${mode}`,
    repeatModes: { off: 'Off', all: 'All', one: 'One' },
    seek: 'Playback position',
    muteTitle: 'Mute (M)',
    mute: 'Mute',
    unmuteTitle: 'Unmute (M)',
    unmute: 'Unmute',
    volume: 'Volume',
    volumeTitle: 'Volume (⌘↑ / ⌘↓)',
    outputDeviceLost: 'Paused because the output device was disconnected'
  },

  sidebar: {
    importFolder: 'Import Music',
    browse: 'Browse',
    songs: 'Songs',
    albums: 'Albums',
    artists: 'Artists',
    genres: 'Genres',
    expandGenres: 'Expand genres',
    composers: 'Composers',
    library: 'Library',
    favorites: 'Favorites',
    playHistory: 'Play History',
    mostPlayed: 'Most Played',
    duplicates: 'Duplicates',
    missing: 'Missing Songs',
    recentlyAdded: 'Recently Added',
    folders: 'Folders',
    years: 'Years',
    playlists: 'Playlists',
    newPlaylistTitle: 'New Playlist (⌘N)',
    smartPlaylists: 'Auto Playlists',
    newSmartPlaylistTitle: 'New Auto Playlist (⌥⌘N)',
    smartPlaylistMenu: 'Order',
    noSmartPlaylists: 'No auto playlists',
    playlistMenu: 'Folders and Order',
    newFolder: 'New Folder',
    folderName: 'Folder name',
    sortBy: 'Order',
    sortOptions: {
      name: 'Name',
      createdAt: 'Date created (newest first)',
      manual: 'Manual (drag to reorder)'
    },
    renameFolderTitle: 'Rename Folder',
    newFolderName: 'New folder name',
    deleteFolder: 'Delete Folder',
    confirmDeleteFolder: (name) =>
      `Delete the folder "${name}"?\nThe playlists in it are kept and moved out of the folder.`,
    emptyFolder: 'No playlists',
    playlistCountInFolder: (count) => plural(count, 'playlist', 'playlists'),
    expandFolder: 'Expand the folder',
    collapseFolder: 'Collapse the folder',
    noPlaylists: 'No playlists',
    newPlaylist: 'New Playlist',
    playlistName: 'Playlist name',
    create: 'Create',
    openMenu: 'Open menu',
    devices: 'Devices',
    addDevice: 'Add Device',
    noDevices: 'No devices'
  },

  rightSidebar: {
    queueTitle: 'Queue',
    openQueue: 'Open the queue',
    soundTitle: 'Sound',
    openSound: 'Open sound settings',
    albumInfoTitle: 'Album Info',
    openAlbumInfo: 'Open album info',
    trackInfoTitle: 'Selected Track',
    openTrackInfo: 'Open the selected track',
    pin: 'Pin the sidebar',
    unpin: 'Unpin',
    clear: 'Clear',
    clearQueue: 'Clear the queue',
    clearConfirm: 'Clear the queue? The current track will also stop.',
    nowPlaying: 'Now Playing',
    selectedTrack: 'Selected Track',
    lastSelectedTrack: 'Last Selected',
    nothingPlaying: 'Nothing playing',
    nothingSelected: 'No track selected',
    queueTracks: (count) => `Track List (${plural(count, 'track', 'tracks')})`,
    removeFromQueue: 'Remove from queue',
    addedByAiShuffle: 'Added by AI Shuffle',
    dragToReorder: 'Drag to reorder',
    saveAsPlaylist: 'Save as Playlist',
    saveAsPlaylistTitle: 'Save the Queue as a Playlist',
    saveAsPlaylistDefaultName: (date) => `Queue ${date}`,
    save: 'Save'
  },

  albumInfo: {
    album: 'Album',
    empty: 'Play a track to see its album here',
    noAlbum: 'This track has no album information',
    notFound:
      'No tracks found. They may have been removed from the library, or their tags may have changed',
    trackDetails: 'Track Info',
    playing: 'Playing',
    selected: 'Selected',
    trackNumber: (number: number) => `Track ${number}`,
    playCount: (count: number) => `Played ${plural(count, 'time', 'times')}`,
    lastPlayed: (date: string) => `Last played ${date}`
  },

  trackInfo: {
    empty: 'Select a track to see its details here',
    autoShow: 'Show on select',
    autoShowHint:
      'Switch to this panel when you select a track in the main view (while the sidebar is open)',
    othersSelected: (count: number) => `${count} more`,
    tags: 'Tags',
    file: 'File',
    history: 'Play History',
    edit: 'Edit Song Info',
    editUnavailableForCue: "Song info can't be edited for cue sheet tracks"
  },

  miniPlayer: {
    title: 'Mini Player',
    enter: 'Switch to the mini player',
    enterTitle: 'Switch to the mini player (⇧⌘M)',
    exit: 'Return to the full window',
    exitTitle: 'Return to the full window (⇧⌘M)',
    alwaysOnTop: 'Always on top',
    switchFailed: 'Switching the mini player'
  },

  nowPlaying: {
    title: 'Now Playing',
    open: 'Open Now Playing (album art and lyrics)',
    close: 'Close Now Playing (Esc)',
    upNext: 'Up Next',
    lyrics: 'Lyrics',
    noLyrics: 'No lyrics',
    noLyricsHint:
      'Add lyrics in the tag editor, or put a .lrc file with the same name as the track in the same folder.',
    lyricsFailed: (message) => `Could not load the lyrics: ${message}`
  },

  playbackAids: {
    title: 'Playback Speed, Stop Timing, Sleep Timer and Auto DJ',
    speed: 'Playback Speed',
    speedValue: (speed) => `${speed}×`,
    speedSlider: 'Fine-tune the playback speed',
    speedReset: 'Back to 1×',
    speedHint: 'The pitch stays the same. The speed goes back to 1× when the app restarts.',
    stopAfterCurrent: 'Stop after the current track',
    sleepTimer: 'Sleep Timer',
    minutes: (minutes) => `${minutes} min`,
    remaining: (time) => `${time} left`,
    fadingOut: 'Fading out...',
    waitForTrackEnd: 'When the time is up, play to the end of the track',
    cancelSleepTimer: 'Cancel Timer',
    autoDj: 'Auto DJ',
    autoDjHint: 'Adds tracks and keeps playing when the last track of the queue is reached.',
    autoDjSource: 'Pick tracks from',
    autoDjLibrary: 'The whole library',
    autoDjNoTracks: 'Auto DJ: the source has no tracks, so nothing can be added'
  },

  equalizer: {
    title: 'Equalizer',
    turnOff: 'Turn off the equalizer',
    turnOn: 'Turn on the equalizer',
    custom: 'Custom',
    preset: 'Preset',
    builtIn: 'Built-in',
    presets: {
      flat: 'Flat',
      bass_boost: 'Bass Boost',
      treble_boost: 'Treble Boost',
      vocal: 'Vocal',
      rock: 'Rock',
      pop: 'Pop',
      jazz: 'Jazz',
      classical: 'Classical'
    },
    saved: 'Saved',
    savePreset: 'Save preset',
    savePresetHint: 'Change the preset to save it',
    reset: 'Reset',
    resetLabel: 'Reset the equalizer',
    presetName: 'Preset name',
    deletePreset: 'Delete preset',
    confirmDeletePreset: (name) => `Delete "${name}"?`,
    preamp: 'Preamp'
  },

  soundPanel: {
    replayGain: 'ReplayGain',
    turnOnReplayGain: 'Turn on ReplayGain',
    turnOffReplayGain: 'Turn off ReplayGain',
    replayGainMode: 'Mode',
    replayGainModes: { track: 'Track', album: 'Album', auto: 'Auto' },
    preamp: 'Preamp',
    preampValue: (db) => `${db > 0 ? '+' : ''}${db} dB`,
    untaggedPreamp: 'Tracks without tags',
    preventClipping: 'Prevent clipping',
    currentGain: 'Now playing',
    gainValue: (db) => `${db > 0 ? '+' : ''}${db.toFixed(1)} dB`,
    gainDetail: (value, source) => `${value} (${source})`,
    gainSources: { track: 'Track', album: 'Album', untagged: 'No tags' },
    gainLimited: 'Limited to prevent clipping',
    gapless: 'Gapless playback',
    turnOnGapless: 'Turn on gapless playback',
    turnOffGapless: 'Turn off gapless playback',
    crossfade: 'Crossfade',
    turnOnCrossfade: 'Turn on crossfade',
    turnOffCrossfade: 'Turn off crossfade',
    crossfadeDuration: 'Duration',
    crossfadeSeconds: (seconds) => `${seconds} s`,
    crossfadeSkipAlbumTracks: 'Not between consecutive album tracks',
    crossfeed: 'Crossfeed',
    turnOnCrossfeed: 'Turn on crossfeed',
    turnOffCrossfeed: 'Turn off crossfeed',
    crossfeedLevel: 'Strength',
    crossfeedLevels: { weak: 'Weak', medium: 'Medium', strong: 'Strong' }
  },

  metadataEditor: {
    bulkEditTitle: (count) => `Edit ${plural(count, 'song', 'songs')} together`,
    savedWithWarnings: 'Saved. Please check the following',
    tagsSavedArtFailed: (reason) =>
      `The tags were saved, but the album art could not be written: ${reason}`,
    openFailed: 'Opening the editor',
    previousTrack: 'Previous Song (⌘[)',
    nextTrack: 'Next Song (⌘])',
    position: (current, count) => `${current} / ${count}`,
    moveFailed: 'Moving to another song',
    cannotMove: 'There is no song to move to in that direction (the rest cannot be edited)',
    loadingTracks: 'Loading songs...',
    noTracks: 'The songs to edit were not found. They may have been removed from the library',
    bulkHint:
      'Empty fields are left unchanged. Fill in only the fields you want to change. The title (and its sort name), track number, lyrics and movement are edited one track at a time.',
    bulkPartiallyFailed: (updated, failed) =>
      `Updated ${plural(updated, 'track', 'tracks')} (${failed} could not be written to the file)`,
    bulkAllFailed: (reason) => `Could not write to the files: ${reason}`,
    unchanged: 'Unchanged',
    titlePlaceholder: 'Title',
    artistPlaceholder: 'Artist',
    albumPlaceholder: 'Album',
    genrePlaceholder: 'Genre',
    multiValueHint:
      'Separate multiple artists, genres or composers with ";" (for example: Rock; Pop).',
    detailsMultiValueHint: 'Separate multiple lyricists, conductors, remixers or labels with ";".',
    releaseDatePlaceholder: 'e.g. 2023-04-05',
    originalDatePlaceholder: 'e.g. 1987 or 1987-06-05',
    workHeading: 'Work (classical music, etc.)',
    writesToFile: 'Changes are written to the tags of the music files',
    /** タブ */
    tabs: {
      tags: 'Tags',
      details: 'Details',
      sort: 'Sorting',
      lyrics: 'Lyrics',
      albumArt: 'Album Art',
      file: 'File Info'
    },
    sortHint:
      'Enter the names used for ordering (for example, a phonetic reading). Empty fields are ordered by the displayed name.',
    sortHeading: 'Sorting',
    track: 'Track',
    disc: 'Disc',
    /** トラック番号・ディスク番号の、番号と総数の間の文字（例: 3 / 12） */
    of: 'of',
    compilationHint: '(an album collecting tracks by several artists)',
    compilationOn: 'Set',
    compilationOff: 'Clear',
    lyricsPlaceholder: 'Enter the lyrics (embedded in the file)',
    loadingTags: 'Reading the tags of the file...',
    tagsUnavailable: (reason) =>
      `The tags of the file cannot be read, so it cannot be edited: ${reason}`,
    /** ファイル情報 */
    file: {
      fileName: 'File name',
      location: 'Location',
      format: 'Format',
      bitrate: 'Bit rate',
      sampleRate: 'Sample rate',
      bitDepth: 'Bit depth',
      channels: 'Channels',
      duration: 'Length',
      size: 'Size',
      addedAt: 'Date added',
      lastPlayedAt: 'Last played',
      playCount: 'Plays',
      skipCount: 'Skips',
      never: 'Never played',
      kbps: (value) => `${value} kbps`,
      hz: (value) => `${value.toLocaleString('en-US')} Hz`,
      bits: (value) => `${value} bit`,
      times: (count) => `${count}`,
      missing: 'The file is missing'
    }
  },

  convert: {
    title: (count) => `Convert Format (${plural(count, 'track', 'tracks')})`,
    format: 'Convert to',
    formats: {
      aac: 'AAC (.m4a)',
      alac: 'Apple Lossless (.m4a)',
      flac: 'FLAC',
      wav: 'WAV',
      aiff: 'AIFF'
    },
    bitrate: 'Bitrate',
    bitrateValue: (kbps) => `${kbps} kbps`,
    destination: 'Destination',
    modes: { export: 'Export to another folder', replace: 'Replace the original files' },
    template: 'Location format',
    addToLibrary: 'Add the exported tracks to the library',
    exportHint:
      'You will choose the folder after pressing the button. The tracks in the library and the original files are not changed. The format uses the same syntax as Organize Files.',
    replaceHint:
      'A converted file is created next to each original and takes its place. The track stays in the library with its favorites, play counts and playlists. The original files are moved to the Trash.',
    warnings: {
      lossyToLossless: (count) =>
        `${plural(count, 'track is', 'tracks are')} in a lossy format. Converting to a lossless format does not bring the quality back (the files only get larger).`,
      lossyToLossy: (count) =>
        `${plural(count, 'track is', 'tracks are')} in a lossy format. Converting to a lossy format again lowers the quality.`,
      losslessReplaced: (count) =>
        `${plural(count, 'lossless track', 'lossless tracks')} will be replaced with a lossy format. The original quality cannot be restored (the original files stay in the Trash).`
    },
    conversions: 'Tracks to convert',
    conversionCount: (count) => `${plural(count, 'track', 'tracks')} will be converted`,
    noConversions: 'Nothing to convert',
    blocked: 'Tracks that will not be converted',
    columnSource: 'Original file',
    columnOutput: 'Output',
    reasons: {
      missing: 'The file is missing',
      targetExists: 'A file with the same name is already there',
      sameTarget: 'Another selected track would be written to the same place'
    },
    startExport: 'Choose Folder and Convert',
    startReplace: 'Convert and Replace',
    converting: 'Converting...',
    progress: (current, total) => `${current} / ${plural(total, 'track', 'tracks')}`,
    cancel: 'Stop',
    cancelling: 'Stopping...',
    continueInBackground: 'Close (keep converting)',
    result: (converted, skipped, failed) =>
      `Conversion finished (converted: ${converted}, not converted: ${skipped}, failed: ${failed})`,
    cancelledResult: (converted, skipped, failed) =>
      `Conversion stopped (converted: ${converted}, not converted: ${skipped}, failed: ${failed})`
  },

  musicAnalysis: {
    title: 'Track Analysis (Tempo and Key)',
    description:
      'Analyzes the tempo (BPM) and key of your tracks on this Mac and uses them for "Similar Tracks" in AI Shuffle (files are not changed and nothing is sent anywhere). Analysis runs in the background one track at a time and resumes on the next launch if it has not finished',
    unavailable:
      'Not available on this Mac (requires macOS 27 or later). AI Shuffle picks tracks by tags and play counts',
    analyzedCount: (analyzed, total) => `${analyzed} of ${total} tracks analyzed`,
    failedCount: (count) => `Could not analyze: ${plural(count, 'track', 'tracks')}`,
    running: 'Analyzing. You can keep using the app',
    stopping: 'Stopping after the current track...',
    start: 'Start Analysis',
    stop: 'Stop Analysis',
    delete: 'Delete Analysis Data',
    deleteConfirm:
      'Delete the track analysis data? "Similar Tracks" in AI Shuffle will use tags only.'
  },

  loudnessScan: {
    title: 'Loudness analysis',
    description:
      'Analyzes the loudness of tracks that have no loudness information (ReplayGain tags) and writes it to the tags in the files. It is used by "ReplayGain" in the Sound panel of the right sidebar. Album loudness is calculated from all tracks of the album in the library. The analysis runs in the background; if you stop it, the next run continues with the remaining tracks.',
    pending: (count) => `Tracks without loudness information: ${count}`,
    noPending: 'All tracks have loudness information',
    startMissing: 'Analyze tracks without tags',
    confirmMissing: (count) =>
      `The loudness of ${plural(count, 'track', 'tracks')} will be analyzed and written to the tags in the music files. The files will be modified. Continue?`,
    confirmMissingOk: 'Analyze',
    dialogTitle: (count) => `Analyze Loudness (${plural(count, 'track', 'tracks')})`,
    dialogDescription:
      'Analyzes the selected tracks again and writes the result to the tags in the files (ReplayGain). Album loudness is calculated from all tracks of the album in the library and written to all of them (the other tracks of the album are read too).',
    start: 'Analyze',
    alreadyRunning: 'Another analysis is running. Try again when it has finished.',
    continueInBackground: 'Close (keep analyzing)',
    preparing: 'Starting the analysis...',
    progress: (current, total) => `${current} / ${plural(total, 'track', 'tracks')}`,
    cancel: 'Stop',
    cancelling: 'Stopping...',
    result: (written, unchanged, errors) =>
      `Loudness analysis finished (written: ${written}, unchanged: ${unchanged}, errors: ${errors})`,
    cancelledResult: (written, unchanged, errors) =>
      `Loudness analysis stopped (written: ${written}, unchanged: ${unchanged}, errors: ${errors})`
  },

  fileOrganize: {
    title: (count) => `Organize Files (${plural(count, 'track', 'tracks')})`,
    template: 'Format',
    preset: 'Examples',
    templateHint:
      'Fields: %title% %artist% %album% %albumartist% %genre% %year% %track% %disc% %filename%. Use "/" to make folders; without "/", files are renamed in their current folder. A part in [ ] is left out for songs that have no value for the fields inside it.',
    scopeHint:
      'Files are moved within the library folder they are in. Lyrics files (.lrc) with the same name move with the song, folder images move when a whole folder moves, and folders left empty are removed.',
    destination: 'Destination',
    destinationLibrary: 'Organize within the library folder they are in',
    destinationMusicFolder: 'Collect into the music folder',
    musicFolderMissing: (path) =>
      `The music folder (${path}) could not be found. Check that the external drive is connected`,
    musicFolderTemplate: 'Format (music folder format)',
    musicFolderTemplateHint: 'You can change the music folder format in Settings > Library.',
    collectHint: (path) =>
      `Songs are moved into the music folder (${path}) using its format, wherever they are. Lyrics files and folder images move with them, and folders left empty inside library folders are removed (the library folders stay registered).`,
    copyAcrossDrives: (count, size, trash) =>
      `${plural(count, 'song', 'songs')} (${size}) ${count === 1 ? 'is' : 'are'} on another drive, so ${count === 1 ? 'it is' : 'they are'} copied and checked first, and then the original files are ${trash ? 'moved to the Trash' : 'deleted'}.`,
    freeSpace: (size) => `Free space: ${size}`,
    notEnoughSpace: (required, free) =>
      `There is not enough free space on the music folder's drive (needed: ${required}, free: ${free})`,
    moves: 'Files to move',
    moveCount: (count) => `${plural(count, 'file', 'files')} will be moved`,
    noMoves: 'Nothing to move',
    unchanged: (count) =>
      `${plural(count, 'song is', 'songs are')} already where the format puts them`,
    blocked: 'Files that will not move',
    blockedCount: (count) => plural(count, 'song', 'songs'),
    more: (count) => `and ${count} more`,
    columnCurrent: 'Current location',
    columnNew: 'New location',
    columnReason: 'Reason',
    reasons: {
      outsideLibrary: 'Outside the library folders',
      missing: 'The file is missing',
      targetExists: 'A file with the same name is already there',
      targetRegistered:
        'A missing song in the library uses this place (remove it or locate its file first)',
      sameTarget: 'Another selected song would move to the same place'
    },
    apply: 'Organize',
    applyCollect: 'Collect',
    applying: 'Organizing...',
    progress: (current, total) => `Organizing... (${current}/${total})`,
    cancel: 'Stop',
    cancelling: 'Stopping...',
    cancelled: (moved) => `Stopped organizing (${plural(moved, 'file was', 'files were')} moved)`,
    moved: (count) => `Organized ${plural(count, 'file', 'files')}`,
    partiallyFailed: (moved, failed) =>
      `Organized ${plural(moved, 'file', 'files')} (${failed} could not be moved)`,
    allFailed: (reason) => `Could not move the files: ${reason}`,
    resultTitle: 'File Organization Result'
  },
  tagTools: {
    title: (count) => `Tag Tools (${plural(count, 'track', 'tracks')})`,
    tabs: {
      fileName: 'From File Name',
      renumber: 'Renumber',
      replace: 'Find & Replace',
      history: 'Recent Changes'
    },
    pattern: 'Pattern',
    patternPreset: 'Examples',
    patternHint:
      'Fields: %title% %artist% %album% %albumartist% %genre% %year% %track% %disc% (use %dummy% to skip a part). Separate with "/" to use parent folder names.',
    renumberHint: 'Renumbers the tracks in the order of the list.',
    startNumber: 'Start at',
    setTotal: 'Also write the track total',
    targetFields: 'Fields',
    search: 'Find',
    replaceWith: 'Replace with',
    matchCase: 'Match case',
    useRegex: 'Regular expression',
    caseConversion: 'Letter case',
    caseOptions: {
      none: 'Keep',
      upper: 'UPPERCASE',
      lower: 'lowercase',
      title: 'Capitalize Each Word'
    },
    trim: 'Trim leading and trailing spaces',
    preview: 'Changes',
    summary: (tracks, fields) =>
      `${plural(tracks, 'track', 'tracks')}, ${plural(fields, 'change', 'changes')}`,
    noChanges: 'No changes',
    unmatched: (count) =>
      `${plural(count, 'track does', 'tracks do')} not match the pattern and will be left unchanged`,
    moreChanges: (count) => `and ${plural(count, 'more track', 'more tracks')}`,
    columnTrack: 'Track',
    columnField: 'Field',
    columnBefore: 'Before',
    columnAfter: 'After',
    empty: '(none)',
    unknown: '—',
    apply: 'Apply',
    applying: 'Writing...',
    applied: (count) => `Updated the tags of ${plural(count, 'track', 'tracks')}`,
    partiallyFailed: (updated, failed) =>
      `Updated ${plural(updated, 'track', 'tracks')} (${plural(failed, 'file', 'files')} could not be written)`,
    allFailed: (reason) => `Could not write to the files: ${reason}`,
    resultTitle: 'Tag Writing Result',
    errors: {
      emptyPattern: 'Enter a pattern',
      noPlaceholder: 'Add a field such as %title% to the pattern',
      unknownPlaceholder: (name) => `Unknown field: ${name}`,
      duplicatePlaceholder: (name) => `A field can be used only once: ${name}`,
      adjacentPlaceholders: (name) => `Put a separator before ${name}`,
      invalidRegex: 'The regular expression is not valid',
      numberOutOfRange: 'Track numbers must be between 1 and 999',
      noFields: 'Choose at least one field',
      tooLong: 'A value would be too long after the change'
    }
  },

  tagUndo: {
    hint: 'You can undo the last 10 tag changes (track edits, multi-track edits, Tag Tools, and tags from a device). Fields changed again afterwards are left as they are. Rating and album art changes cannot be undone.',
    empty: 'No tag changes yet',
    kinds: {
      single: 'Track edit',
      bulk: 'Multi-track edit',
      tools: 'Tag Tools',
      undo: 'Undo',
      device: 'Tags from a device'
    },
    tracks: (firstFileName, count) =>
      count > 1
        ? `${firstFileName} and ${plural(count - 1, 'more track', 'more tracks')}`
        : firstFileName,
    fields: (names) => names.join(', '),
    undoWrite: (date) => `Undo the changes made on ${date}`,
    running: 'Undoing the tag changes...',
    restored: (count) => `Restored the tags of ${plural(count, 'track', 'tracks')}`,
    resultTitle: 'Undo Result',
    partiallyRestored: (count) =>
      `Restored the tags of ${plural(count, 'track', 'tracks')}. The following could not be restored (they stay in Recent Changes, so you can try again later).`,
    noneRestored:
      'The tags could not be restored (they stay in Recent Changes, so you can try again later).',
    reasons: {
      changed: (fields) => `Changed again afterwards, so left as is (${fields.join(', ')})`,
      notInLibrary: 'The track is not in the library',
      fileMissing: 'File not found',
      writeFailed: (reason) => `Could not write to the file: ${reason}`
    }
  },

  albumArtEditor: {
    target: (count) => `Applies to ${plural(count, 'track', 'tracks')}`,
    previewOf: (title) => `Showing the art of "${title}"`,
    embedded: 'Image embedded in the file',
    folder: (fileName) => `Image in the folder (${fileName})`,
    none: 'No image',
    dimensions: (width, height) => `${width} × ${height}`,
    folderHint:
      'Folder images are shown for tracks without an embedded image. An embedded image takes priority.',
    choose: 'Choose an Image...',
    remove: 'Remove Embedded Images',
    undo: 'Undo Change',
    picked: 'New image',
    willEmbed: (count) =>
      `When you save, this image is embedded into ${plural(count, 'file', 'files')} (replacing the image shown).`,
    willRemove: (count) =>
      `When you save, all embedded images are removed from ${plural(count, 'file', 'files')}. This cannot be undone.`,
    writesToFile:
      'The image (JPEG or PNG, up to 10 MB) is embedded into the music files as is, without resizing.',
    missingExcluded: (count) =>
      `${plural(count, 'track', 'tracks')} with a missing file will be left out`,
    allMissing: 'The file is missing, so the art cannot be changed',
    partiallyFailed: (failed) =>
      `The album art could not be written to ${plural(failed, 'file', 'files')}`,
    allFailed: (reason) => `Could not write the album art: ${reason}`
  },

  libraryReload: {
    confirm: 'Reload the library?\nThe info of every song is read again from its file.',
    run: 'Reload',
    running: 'Reloading the library...',
    done: (missing, failed) => {
      const details = [
        missing > 0 ? `missing: ${plural(missing, 'song', 'songs')}` : null,
        failed > 0 ? `could not be read: ${plural(failed, 'song', 'songs')}` : null
      ].filter((detail) => detail !== null);
      return details.length === 0
        ? 'Reloaded the library'
        : `Reloaded the library (${details.join(', ')})`;
    }
  },

  libraryExport: {
    title: 'Export the Library',
    description:
      'The iTunes-style library XML contains tracks, ratings, play counts and playlists (auto playlists with the tracks matching their rules now), readable by DJ software (rekordbox, Serato, Traktor, etc.) and other library managers. The CSV contains the track list for spreadsheet apps.',
    xml: 'Export as XML...',
    csv: 'Export as CSV...',
    exporting: 'Exporting...',
    exported: (path) => `Exported: ${path}`
  },

  libraryXmlImport: {
    title: 'Import from Another Player',
    description:
      'Imports play counts, last played dates, dates added and favorites, which are not stored in file tags, from the library XML (iTunes format) written by MusicBee or iTunes / Music. Tracks are matched by the file name and the names of the folders above it, so import the tracks into the library first',
    rules:
      'Play and skip counts take the larger value, the last played date the newer one and the date added the older one (importing again never keeps adding; play counts you have reset go back to those in the XML)',
    musicBeeHint:
      'In MusicBee, enable the option to export the library as an iTunes-formatted XML file in the Library preferences; the XML is created next to the library file',
    includePlaylists: 'Also import playlists (a number is added to the name when it is taken)',
    choose: 'Choose an XML File...',
    importing: 'Importing...',
    result: (updated, matched, total) =>
      `Import finished: ${matched} of ${plural(total, 'track', 'tracks')} matched the library and ${plural(updated, 'track was', 'tracks were')} updated`,
    playlists: (created, skipped) =>
      skipped > 0
        ? `Playlists: ${created} created (${skipped} without any matching track not created)`
        : `Playlists: ${created} created`,
    unmatched: (count) =>
      `${plural(count, 'track', 'tracks')} did not match a track in the library`,
    unmatchedMore: (count) => `and ${count} more`
  },

  contextMenu: {
    selectedCount: (count) => `${plural(count, 'track', 'tracks')} selected`,
    cueTracksUnsupported: 'Not available for cue sheet tracks',
    editMetadata: 'Edit Song Info...',
    tagTools: 'Tag Tools...',
    fileOrganize: 'Organize Files...',
    loudnessScan: 'Analyze Loudness...',
    convert: 'Convert Format...',
    copy: 'Copy',
    showInFolder: 'Show in Folder',
    locateFile: 'Locate File...',
    locateUnavailableForCue:
      'A file location can\'t be set for a cue sheet track. Relink it with "Search in Folder..." on the Missing Songs page.',
    goToAlbum: 'Go to Album',
    goToArtist: 'Go to Artist',
    goToComposer: 'Go to Composer',
    noRating: 'None',
    /** 再生回数・スキップ回数・最後に再生した日時を、一度も再生していない状態に戻す */
    resetPlayCounts: 'Reset Play Count',
    ratingResultTitle: 'Rating Result',
    deleteEllipsis: 'Delete...',
    addToPlaylist: 'Add to Playlist',
    noPlaylists: 'No playlists',
    rename: 'Rename',
    renameConfirm: 'Rename',
    moveToFolder: 'Move to Folder',
    noFolder: 'Outside folders'
  },

  removedTracks: {
    title: 'Tracks Removed from the Library',
    summary: (count) =>
      `${plural(count, 'track was', 'tracks were')} removed from the library (the files are kept). Rescans and folder imports do not add them again.`,
    show: 'Show...',
    hint: 'These tracks were removed from the library while keeping their files. Rescans and folder imports do not add them again.',
    restoreHint:
      'Restore adds a track back as a new track (play counts, favorites and playlists are not restored). Importing the file itself also brings it back.',
    empty: 'No tracks were removed from the library',
    restore: 'Restore',
    restoreAll: 'Restore All',
    restored: (count) => `Restored ${plural(count, 'track', 'tracks')} to the library.`,
    restoreMissing: (count) =>
      `${plural(count, 'track was', 'tracks were')} dropped from the list because the file was not found.`,
    restoreErrors: (count) => `${plural(count, 'track', 'tracks')} could not be read.`
  },

  operationFailures: {
    listLabel: (count) => `What could not be done and why (${plural(count, 'item', 'items')})`
  },

  deleteDialog: {
    title: 'Delete Tracks',
    resultTitle: 'Deletion Result',
    confirm: { before: 'Delete "', after: '"?' },
    confirmMany: { before: 'Delete ', after: '?' },
    fromLibrary: 'Remove from library',
    fromLibraryHint:
      'The files are kept and rescans will not add them again (restore them from Library in Settings)',
    cueOnly:
      'Cue sheet tracks are removed from the library without deleting their files (the cue sheet and the audio file).',
    cueMixed: (count) =>
      `${plural(count, 'cue sheet track is', 'cue sheet tracks are')} removed from the library without deleting the files (the cue sheet and the audio file), even when you choose to delete the files.`,
    withFiles: 'Also permanently delete the files',
    withFilesHint: 'This cannot be undone',
    moveFilesToTrash: 'Also move the files to the Trash',
    moveFilesToTrashHint: 'Restorable from the Trash (play counts and playlists are not)'
  },

  importDialog: {
    title: 'Import Music',
    importFailed: (message) => `Import failed: ${message}`,
    duplicates: 'Duplicate files',
    skip: 'Skip (keep existing files)',
    replace: 'Replace (overwrite with the new files)',
    importing: (current, total) => `Importing... (${current}/${total})`,
    copying: (current, total) => `Copying to the music folder... (${current}/${total})`,
    scanning: 'Scanning...',
    completed: 'Import Complete',
    cancel: 'Stop',
    cancelling: 'Stopping...',
    continueInBackground: 'Continue in Background',
    cancelledTitle: 'Import Stopped',
    cancelledHint:
      'The songs imported so far stay in the library. Importing again continues with the rest.',
    backgroundDone: (count) => `Import finished (${plural(count, 'song', 'songs')} imported)`,
    backgroundCancelled: (count) =>
      `Import stopped (${plural(count, 'song was', 'songs were')} imported)`,
    alreadyImporting:
      'An import is in progress. Wait for it to finish (or stop it) before importing again',
    imported: 'Imported:',
    skipped: 'Skipped:',
    relinked: 'Relinked moved files:',
    removedSkipped: 'Removed from the library (not imported):',
    copied: 'Copied to the music folder:',
    errors: 'Errors:',
    errorDetails: 'Error details:',
    notCopied: (count) => `Not copied (${plural(count, 'song', 'songs')}, not imported):`,
    notCopiedReasons: {
      targetExists: 'A file with the same name is already there',
      targetRegistered:
        'A missing song in the library uses this place (remove it or locate its file first)',
      sameTarget: 'Another song would be copied to the same place'
    },
    selectFolder: 'Choose a Folder to Import...',
    selectFiles: 'Choose Files to Import...',
    sourceHint:
      'Choosing a folder adds all of its tracks and keeps the folder as a library folder. Choosing files adds only those tracks (their folder is not rescanned automatically).',
    copyHint: (path) =>
      `Imported songs are copied into the music folder (${path}) using its format before they are added. The original files are kept. When you choose a folder, you can copy it or use it where it is.`,
    chooseMode: 'Choose how to import the folder',
    pendingSummary: (count, size) => `${plural(count, 'song', 'songs')} (${size})`,
    reference: 'Use Where It Is',
    referenceHint:
      'Keeps the folder as a library folder and reads the songs from their current location. No files are copied.',
    referenceBlocked: (device) =>
      `This folder overlaps the folder of the device "${device}", so it cannot be used where it is (syncing would delete or move the song files). Copy it to the music folder instead.`,
    copy: 'Copy to the Music Folder',
    copyModeHint: (path, count, size) =>
      `Copies ${plural(count, 'song', 'songs')} (${size}) into the music folder (${path}) using its format. The original files are kept.`,
    alreadyInLibrary: (count) =>
      `${plural(count, 'song is', 'songs are')} already in the library and will be used as they are.`,
    freeSpace: (size) => `Free space: ${size}`,
    musicFolderMissing: (path) =>
      `The music folder (${path}) could not be found. Check that the external drive is connected`,
    notEnoughSpace: (required, free) =>
      `There is not enough free space on the music folder's drive (needed: ${required}, free: ${free})`,
    dropHere: 'Drop here to import'
  },

  openedFiles: {
    context: 'Playing the opened files',
    failed: (error) => `The file could not be opened: ${error}`,
    resultTitle: 'Opened Files',
    allFailed: 'None of the opened files could be played',
    partiallyOpened: (opened, failed) =>
      `Opened ${plural(opened, 'track', 'tracks')} (${failed} could not be opened)`
  },

  startup: {
    context: 'Startup notices',
    title: 'Library data',
    databaseQuarantined: (path, hasBackups) =>
      `The library data could not be opened, so Muspice started with an empty library.\n\nThe data that could not be opened is kept at:\n${path}\n\n${
        hasBackups
          ? 'To go back to your previous library, choose an automatic backup with "Restore from Backup..." in the Backup settings.'
          : 'No backup to restore was found. Set the music folder again to load your tracks again (information only this app had, such as play counts and playlists, will not come back).'
      }`,
    restoreFailed: (detail) =>
      `Restoring from the backup failed. The library is as it was before the restore.\nMuspice will try the restore again the next time it starts.\n\nDetails: ${detail}`,
    globalShortcutsUnavailable: (actions) =>
      `Could not register the global shortcuts (${actions}). Another app is using them. You can assign different keys under General in Settings`
  },

  shortcuts: {
    title: 'Keyboard Shortcuts',
    note: 'Playback keys are not available while typing',
    groups: {
      playback: 'Playback',
      navigation: 'Navigation and Search',
      list: 'Song Lists',
      editing: 'Playlists and Editing',
      window: 'Window'
    },
    items: {
      toggle: 'Play / Pause',
      previous: 'Previous track',
      next: 'Next track',
      volumeUp: 'Increase volume',
      volumeDown: 'Decrease volume',
      toggleMute: 'Toggle mute',
      toggleShuffle: 'Toggle shuffle',
      toggleRepeat: 'Toggle repeat',
      find: 'Go to the search field',
      revealCurrentTrack: 'Show the current track in the list',
      closeNowPlaying: 'Close Now Playing',
      expandTree: 'Expand / collapse an item in the folder and year lists',
      moveSelection: 'Move the selection (← → in grid view and similar)',
      moveToEnds: 'Go to the first / last song',
      extendSelection: 'Extend the selection',
      selectAll: 'Select all',
      copyTracks: 'Copy the selected songs (files and names)',
      activate: 'Play the selected song / open the item',
      removeFromList: 'Remove from the playlist, the queue or the play history',
      showInFinder: 'Show in Finder',
      rate: 'Rate (0 clears the rating, 1–5 set the stars)',
      newPlaylist: 'New playlist',
      newSmartPlaylist: 'New auto playlist',
      importFolder: 'Import a folder',
      importFiles: 'Import files',
      editTrackInfo: 'Edit song info',
      editAdjacentTrack: 'Go to the previous / next song in the editor',
      toggleSidebar: 'Show / hide the sidebar',
      toggleMiniPlayer: 'Toggle the mini player',
      toggleFullscreen: 'Toggle full screen',
      settings: 'Open Settings',
      showShortcuts: 'Show keyboard shortcuts'
    },
    or: '/',
    rangeTo: '–',
    globalGroup: 'While Using Other Apps (Global Shortcuts)',
    globalDisabled: 'Turned off. You can turn them on under General in Settings',
    globalNone: 'No keys assigned. You can assign them under General in Settings'
  },

  about: {
    title: 'About Muspice',
    version: (version) => `Version ${version}`,
    tagline: 'A modern music player',
    builtWith: 'Built with Tauri + Svelte'
  },

  licenses: {
    open: 'Open Source Licenses',
    title: 'Open Source Licenses',
    intro:
      'Muspice (MIT License) includes the following open source software. Select a name to show its license text.',
    count: (count) => plural(count, 'package', 'packages'),
    unavailable:
      'The license list is included in built apps (it is not available in development screens).',
    rustMissing: 'This list does not include the Rust libraries (frontend-only build).'
  },

  library: {
    detailResize: 'Height of the details area',
    closeDetail: 'Close the details area',
    songs: 'Songs',
    albums: 'Albums',
    artists: 'Artists',
    genres: 'Genres',
    composers: 'Composers',
    songCount: (count) => plural(count, 'song', 'songs'),
    albumCount: (count) => plural(count, 'album', 'albums'),
    artistCount: (count) => plural(count, 'artist', 'artists'),
    genreCount: (count) => plural(count, 'genre', 'genres'),
    composerCount: (count) => plural(count, 'composer', 'composers'),
    albumSummary: (count) => plural(count, 'album', 'albums'),
    artistSummary: (count) => plural(count, 'artist', 'artists'),
    genreSummary: (count) => plural(count, 'genre', 'genres'),
    composerSummary: (count) => plural(count, 'composer', 'composers'),
    searchSongs: 'Search songs...',
    searchInList: 'Search this list...',
    recentlyAdded: 'Recently Added',
    selectFolder: 'Select a folder',
    selectYear: 'Select a decade or a year',
    decade: (decade) => `${decade}s`,
    unknownYear: 'Unknown year',
    columnBrowser: 'Column Browser',
    browserColumnsHint: 'Right-click to choose the columns to show',
    browserAll: (count) => `All (${count})`,
    filters: {
      button: 'Filter',
      anyRating: 'Any',
      ratingAtLeast: (stars) => `${stars} and up`,
      yearFrom: 'From',
      yearTo: 'To',
      favoritesOnly: 'Favorites only',
      outsideMusicFolderOnly: 'Outside the music folder only',
      clear: 'Clear'
    },
    noMatches: 'No songs match',
    noMatchesHint: 'Change the search, the filters or the column browser selection',
    noMatchesInListHint: 'Change the search or the filters',
    clearFilters: 'Clear Filters',
    filteredCount: (count, total) => `${count} of ${plural(total, 'song', 'songs')}`,
    albumSort: {
      title: 'Sort Albums By',
      name: 'Name',
      ascending: 'Ascending',
      descending: 'Descending',
      current: (field, descending) =>
        `Album order: ${field} (${descending ? 'descending' : 'ascending'})`
    },
    searchAlbums: 'Search albums...',
    searchArtists: 'Search artists...',
    searchGenres: 'Search genres...',
    searchComposers: 'Search composers...',
    search: 'Search...',
    clearSearch: 'Clear search',
    selectAlbumArtist: 'Select an album artist',
    selectArtist: 'Select an artist',
    listView: 'List view',
    gridView: 'Grid view',
    loadingItems: (item) => `Loading ${item.toLowerCase()}...`,
    loadItemsFailed: (item) => `Failed to load ${item.toLowerCase()}`,
    noMatch: (query, item) => `No ${item.toLowerCase()} match "${query}"`,
    emptyLibrary: 'Your music library is empty',
    emptyLibraryHint: 'Import a folder to add music',
    noAlbums: 'No albums',
    noAlbumsHint: 'Import music to add albums',
    noArtists: 'No artists',
    noArtistsHint: 'Import music to add artists',
    noGenres: 'No genres',
    noGenresHint: 'Import music to add genres',
    noComposers: 'No songs have a composer',
    noComposersHint: 'You can enter composers in the track editor',
    playAlbum: 'Play album',
    playArtist: 'Play artist',
    playGenre: 'Play genre',
    playComposer: 'Play songs by this composer',
    albumsAndTracks: (albums, tracks) =>
      `${plural(albums, 'album', 'albums')} · ${plural(tracks, 'track', 'tracks')}`,
    stars: (count) => plural(count, 'star', 'stars'),
    genreList: 'Genres',
    noTracksInGenre: 'No songs in this genre',
    noTracksInGenreHint: 'Select another genre',
    composerList: 'Composers',
    noTracksByComposer: 'No songs by this composer',
    noTracksByComposerHint: 'Select another composer',
    noMostPlayed: 'No most played songs yet',
    noMostPlayedHint: 'A play is counted once you listen to half of a song or 4 minutes',
    duplicates: 'Duplicates',
    duplicatesDescription: 'Songs with the same title and artist and nearly the same length',
    duplicatesSummary: (groups: number, tracks: number) =>
      `${groups} ${groups === 1 ? 'group' : 'groups'} · ${tracks} songs`,
    noDuplicates: 'No duplicate songs',
    noDuplicatesHint:
      'Songs with the same title and artist and nearly the same length will appear here',
    missing: 'Missing Songs',
    missingDescription:
      'Songs whose files were not found. Relink them with "Locate File..." in the context menu or "Search in Folder..." (favorites, play counts and playlists are kept)',
    missingCount: (count: number) => `${count} ${count === 1 ? 'song' : 'songs'}`,
    noMissing: 'No missing songs',
    noMissingHint: 'Songs whose files are no longer found by a rescan will appear here',
    findInFolder: 'Search in Folder...',
    findingInFolder: 'Searching...',
    removeMissing: 'Remove from Library...',
    removeMissingConfirm: (count: number) =>
      `Remove the ${count === 1 ? 'song' : `${count} songs`} whose files were not found from the library? They are also removed from playlists, and their favorites and play counts are lost.`,
    removeMissingOk: 'Remove',
    foundInFolder: (relinked: number, remaining: number) =>
      remaining > 0
        ? `Relinked ${relinked} ${relinked === 1 ? 'song' : 'songs'} (${remaining} still missing)`
        : `Relinked ${relinked} ${relinked === 1 ? 'song' : 'songs'}`,
    notFoundInFolder: 'No files of the missing songs were found in this folder',
    locatedFile: 'Changed the file location',
    noFavorites: 'No favorite songs yet',
    noFavoritesHint: 'Click the heart on a song to add it here',
    playHistory: 'Play History',
    noPlayHistory: 'No play history yet',
    noPlayHistoryHint: 'A song is recorded here once you listen to half of it or 4 minutes',
    /** 再生履歴の日付の見出し */
    today: 'Today',
    yesterday: 'Yesterday',
    /** 再生履歴の、再生した時刻の列 */
    playedAt: 'Time',
    /** 選んだ再生履歴を消す（右クリックのメニュー） */
    deleteFromPlayHistory: 'Delete from Play History',
    clearPlayHistory: 'Delete All History...',
    clearPlayHistoryConfirm: (count: number) =>
      `Delete the whole play history (${count} ${count === 1 ? 'play' : 'plays'})? This cannot be undone. Play counts and last played dates are not changed.`
  },

  playlists: {
    title: 'Playlists',
    empty: 'No playlists',
    emptyHint: 'Create a playlist with the "+" button in the sidebar',
    confirmDelete: (name) => `Delete the playlist "${name}"?\nThis cannot be undone.`,
    notFound: 'Playlist not found',
    notFoundHint: 'The playlist does not exist or may have been deleted',
    backToList: 'Back to playlists',
    deletePlaylist: 'Delete playlist',
    noTracks: 'This playlist has no tracks yet',
    noTracksHint: 'Drag and drop tracks from the library to add them',
    removeFromPlaylist: 'Remove from playlist',
    editInfo: 'Edit Name and Description',
    editInfoEllipsis: 'Edit Name and Description...',
    infoTitle: 'Playlist Info',
    name: 'Name',
    description: 'Description',
    descriptionCount: (length, max) => `${length} / ${max} characters`,
    outsideFolders: 'Outside folders',
    importM3u: 'Import M3U',
    exportM3u: 'Export as M3U8...',
    importResultTitle: 'Playlist Import Results',
    /** 読み込んだファイルごとの結果 */
    importCreated: (name, count) =>
      `Created the playlist "${name}" (${plural(count, 'track', 'tracks')})`,
    importNotCreated: 'No playlist was created because no line matched a track in the library',
    importFailed: (message) => `Could not be imported: ${message}`,
    importDuplicates: (count) =>
      `${plural(count, 'repeated entry was', 'repeated entries were')} skipped (a track is added once)`,
    importUnmatched: (count) =>
      `${plural(count, 'line', 'lines')} did not match a track in the library`,
    importUnmatchedMore: (count) => `and ${count} more`,
    importUnmatchedHint:
      'Lines are matched by the file name and the names of the folders above it. Import the tracks into the library, then import the playlist again.',
    exportTitle: 'Export Playlist',
    exportDescription: (name) => `Export "${name}" to an M3U8 (UTF-8) file.`,
    exportPathStyle: 'Track locations',
    exportAbsolute: 'Absolute paths',
    exportAbsoluteHint:
      'Writes the locations on this Mac as they are. Best for opening the playlist in another app on this Mac.',
    exportRelative: 'Paths relative to the playlist file',
    exportRelativeHint:
      'Writes the locations as seen from the playlist file. Best for moving the playlist together with the tracks to another place or device.',
    exportConfirm: 'Choose Location...',
    exportAll: 'Export All Playlists...',
    exportAllTitle: 'Export All Playlists',
    exportAllDescription:
      'Exports the regular playlists to M3U8 (UTF-8) files in the folder you choose. Playlist folders become folders inside it. Files with the same names are replaced (auto playlists are not exported). You can bring the files back with "Import M3U".',
    exportAllConfirm: 'Choose Folder...'
  },

  smartPlaylist: {
    title: 'Auto Playlists',
    newTitle: 'New Auto Playlist',
    editTitle: 'Edit Auto Playlist',
    name: 'Name',
    badge: 'Auto',
    match: 'Match',
    matchModes: {
      all: 'Tracks matching all of the rules',
      any: 'Tracks matching any of the rules'
    },
    rules: 'Rules',
    ruleField: 'Field',
    ruleOp: 'Comparison',
    ruleValue: 'Value',
    ruleValueTo: 'Upper value',
    ruleDateFrom: 'First day of the range',
    ruleDateTo: 'Last day of the range',
    addRule: 'Add Rule',
    removeRule: 'Remove rule',
    addGroup: 'Add Group',
    addGroupTitle: 'Add a group of rules (each group can match all or any of its rules)',
    removeGroup: 'Remove group',
    group: 'Group of rules',
    groupMatchModes: {
      all: 'Matching all of these rules',
      any: 'Matching any of these rules'
    },
    dateRangeHint: 'A date range can have only one date (on or after it, or on or before it).',
    noRules: 'With no rules, every track in the library matches.',
    textHint: 'Case, character width, and hiragana/katakana differences are ignored.',
    limit: 'Limit the number of tracks',
    limitUnit: 'tracks',
    order: 'Order',
    orderHint: 'When limited, tracks are picked from the top of this order.',
    ascending: 'Ascending',
    descending: 'Descending',
    random: 'Random',
    pathField: 'File Location',
    inMusicFolderField: 'Music folder',
    playlistField: 'Playlist',
    choosePlaylist: 'Choose a playlist',
    deletedPlaylist: '(Deleted playlist)',
    smartPlaylistField: 'Auto playlist',
    chooseSmartPlaylist: 'Choose an auto playlist',
    deletedSmartPlaylist: '(Deleted auto playlist)',
    missingField: 'File',
    noRating: 'No rating',
    days: 'days',
    minutesUnit: 'min',
    minutes: (value: string) => `${value} min`,
    ops: {
      text: {
        contains: 'contains',
        notContains: 'does not contain',
        is: 'is',
        isNot: 'is not',
        startsWith: 'starts with',
        endsWith: 'ends with',
        isEmpty: 'is empty',
        isNotEmpty: 'is not empty'
      },
      number: {
        is: 'is',
        isNot: 'is not',
        atLeast: 'is at least',
        atMost: 'is at most',
        between: 'is between',
        isEmpty: 'is empty',
        isNotEmpty: 'is not empty'
      },
      date: {
        inLast: 'is in the last N days',
        notInLast: 'is not in the last N days',
        between: 'is in the date range',
        isEmpty: 'is empty (never played)',
        isNotEmpty: 'is not empty'
      },
      favorite: {
        is: 'is true',
        isNot: 'is false'
      },
      compilation: {
        is: 'is true',
        isNot: 'is false'
      },
      albumArt: {
        is: 'is present',
        isNot: 'is missing'
      },
      lyrics: {
        is: 'are present',
        isNot: 'are missing'
      },
      inMusicFolder: {
        is: 'contains the track',
        isNot: 'does not contain the track'
      },
      key: {
        is: 'is',
        isNot: 'is not',
        isEmpty: 'is empty (not analyzed)',
        isNotEmpty: 'is not empty'
      },
      playlist: {
        is: 'contains the track',
        isNot: 'does not contain the track'
      },
      smartPlaylist: {
        is: 'contains the track',
        isNot: 'does not contain the track'
      },
      missing: {
        is: 'is missing',
        isNot: 'is present'
      }
    },
    describe: {
      rule: (field: string, text: string) => `${field}: ${text}`,
      text: {
        contains: (value: string) => `contains "${value}"`,
        notContains: (value: string) => `does not contain "${value}"`,
        is: (value: string) => `"${value}"`,
        isNot: (value: string) => `not "${value}"`,
        startsWith: (value: string) => `starts with "${value}"`,
        endsWith: (value: string) => `ends with "${value}"`,
        isEmpty: () => 'empty',
        isNotEmpty: () => 'not empty'
      },
      number: {
        is: (value: string) => value,
        isNot: (value: string) => `not ${value}`,
        atLeast: (value: string) => `${value} or more`,
        atMost: (value: string) => `${value} or less`,
        between: (value: string, valueTo: string) => `${value} to ${valueTo}`,
        isEmpty: () => 'none',
        isNotEmpty: () => 'any'
      },
      date: {
        inLast: (days: number) => `in the last ${plural(days, 'day', 'days')}`,
        notInLast: (days: number) => `not in the last ${plural(days, 'day', 'days')}`,
        isEmpty: () => 'none',
        isNotEmpty: () => 'any'
      },
      dateRange: (from: string | null, to: string | null) =>
        to === null
          ? `on or after ${from}`
          : from === null
            ? `on or before ${to}`
            : `${from} to ${to}`,
      favorite: (value: boolean) => (value ? 'Favorite' : 'Not a favorite'),
      compilation: (value: boolean) => (value ? 'Compilation' : 'Not a compilation'),
      albumArt: (value: boolean) => (value ? 'Has album art' : 'No album art'),
      lyrics: (value: boolean) => (value ? 'Has lyrics' : 'No lyrics'),
      group: (rules: string[], matchMode: 'all' | 'any') =>
        rules.join(matchMode === 'all' ? ' and ' : ' or '),
      inMusicFolder: (value: boolean) =>
        value ? 'In the music folder' : 'Outside the music folder',
      key: {
        is: (key: string) => key,
        isNot: (key: string) => `not ${key}`,
        isEmpty: () => 'none (not analyzed)',
        isNotEmpty: () => 'any'
      },
      playlist: (name: string, value: boolean) => `${value ? 'In' : 'Not in'} "${name}"`,
      smartPlaylist: (name: string, value: boolean) =>
        `${value ? 'In' : 'Not in'} auto playlist "${name}"`,
      missing: (value: boolean) => (value ? 'File is missing' : 'File is present'),
      order: (field: string, descending: boolean) =>
        `${field}, ${descending ? 'descending' : 'ascending'}`,
      limited: (order: string, limit: number) =>
        `${order}, up to ${plural(limit, 'track', 'tracks')}`
    },
    matchCount: (count: number) => `Matching tracks: ${count}`,
    counting: 'Counting matching tracks...',
    create: 'Create',
    errors: {
      valueRequired: 'Enter a value for the rule',
      valueTooLong: 'The rule value is too long (up to 255 characters)',
      numberInvalid: 'Enter a number of 0 or more',
      ratingInvalid: 'Choose a rating from 0 to 5 stars',
      rangeInvalid: 'Enter the range from the smaller value to the larger value',
      daysInvalid: 'Enter a number of days from 1 to 36500',
      dateRequired: 'Enter the first or the last day of the range',
      dateInvalid: 'Enter valid dates for the range (from the year 1900 to 2999)',
      dateRangeInvalid: 'The first day of the range must not be after the last day',
      limitInvalid: 'Enter a limit from 1 to 100000',
      tooManyRules: 'Too many rules (up to 50)',
      playlistRequired: 'Choose a playlist for the rule',
      smartPlaylistRequired: 'Choose an auto playlist for the rule'
    },
    editRules: 'Edit Rules',
    editRulesEllipsis: 'Edit Rules...',
    reshuffle: 'Reshuffle',
    reshuffleTitle: 'Pick a new random order (also reshuffles other auto playlists)',
    noMatches: 'No tracks match the rules',
    noMatchesHint: 'Change the rules with "Edit Rules"',
    unreadable: 'The rules could not be read. Set them again with "Edit Rules".',
    saveAsPlaylist: 'Save as Playlist...',
    saveAsPlaylistTitle: 'Save as Playlist',
    saveAsPlaylistLabel: 'Name of the new playlist',
    saveAsPlaylistHint:
      'Creates a playlist with the tracks matching the rules now, in the current order. The playlist does not follow later changes to the rules.',
    saveAsPlaylistConfirm: 'Save',
    notFound: 'Auto playlist not found',
    notFoundHint: 'The auto playlist was deleted or does not exist',
    confirmDelete: (name: string) => `Delete the auto playlist "${name}"?`,
    deleteTitle: 'Delete Auto Playlist'
  },

  settings: {
    title: 'Settings',
    sections: {
      general: 'General',
      playback: 'Playback',
      library: 'Library',
      ai: 'AI Features',
      appearance: 'Appearance'
    },
    aiNote: 'Track analysis and AI Shuffle run only on this Mac',
    aiShuffleMode: 'AI Shuffle picks',
    aiShuffleModes: {
      similar: 'Similar tracks',
      frequentlyPlayed: 'Frequently played tracks',
      rarelyPlayed: 'Rarely played tracks'
    },
    aiShuffleModeHint:
      'When AI Shuffle is on in the player, each time a track starts, a track of this kind is picked and added next. "Similar tracks" are close in tempo and key (from track analysis), genre, artist, and year',
    loadFailed: 'Could not load the settings',
    language: 'Language',
    startupPage: 'Open at startup',
    startupPages: { lastOpened: 'The last opened page', songs: 'Songs' },
    sidebarItems: 'Sidebar items',
    sidebarItemsHint: 'Unchecked items are hidden from the sidebar',
    stayInMenuBar: 'Stay in the menu bar',
    stayInMenuBarHint:
      'Shows an icon in the menu bar (tray) and keeps playing when the window is closed. The icon menu controls playback, shows the window and quits the app',
    notifyTrackChange: 'Notify when the track changes',
    notifyTrackChangeHint:
      'Shows the title and artist in an OS notification while the window is not in front (notifications for Muspice must be allowed in the OS settings)',
    globalShortcuts: 'Use global shortcuts',
    globalShortcutsHint:
      'Control playback with these keys while using other apps (the media keys on the keyboard work regardless of this setting)',
    globalShortcutActions: {
      toggle: 'Play/Pause',
      next: 'Next track',
      previous: 'Previous track',
      volumeUp: 'Volume up',
      volumeDown: 'Volume down',
      toggleMute: 'Mute'
    },
    globalShortcutUnavailable: 'Could not be registered because another app is using it',
    globalShortcutChange: 'Change',
    globalShortcutClear: 'Clear',
    globalShortcutUnassigned: 'Not assigned',
    globalShortcutRecording: 'Press the keys to assign (Esc to cancel)',
    globalShortcutNeedsModifier: 'Press it together with Control, Option or Command',
    globalShortcutUnsupported: 'This key cannot be assigned',
    globalShortcutInUse: (action) => `Already assigned to "${action}"`,
    globalShortcutRisky: 'This combination is likely to clash with other apps',
    globalShortcutRiskyHint:
      'A combination with only one of Control, Option and Command clashes with shortcuts in other apps (⌘C, ⌘W and so on) and with typing. Once assigned, those actions stop working in other apps. A combination with two or more of them (such as ⌃⌥P) is recommended',
    applied: 'Settings applied',
    soundPanelNote:
      'ReplayGain, gapless playback, crossfade, the equalizer and crossfeed are in the Sound panel of the right sidebar.',
    outputDevice: 'Output device',
    outputDeviceDefault: 'System default',
    outputDeviceDisconnected: 'Disconnected device',
    outputDeviceHint:
      'The device that plays the sound. While the selected device is disconnected, the system default device is used. Changing it during playback continues from the same position.',
    resumeLongTracks: 'Resume long tracks where you left off',
    resumeLongTracksHint:
      'Songs of 20 minutes or longer and audiobooks (.m4b) start from where you stopped. Once you reach the end, they start from the beginning again. To go back to the beginning at any time, press Previous.',
    autoSync: 'Automatic updates',
    watchFolders: 'Watch folders for changes',
    watchFoldersHint:
      'When files are added, deleted or changed in a library folder, the library is updated a few seconds later. Changes on external or network drives may not be notified.',
    scanInterval: 'Rescan periodically',
    networkFolderHint:
      'A library folder is on a network volume (such as a NAS). Changes made from other devices are not notified to folder watching, so set a periodic rescan.',
    scanIntervals: {
      0: 'Never',
      15: 'Every 15 minutes',
      30: 'Every 30 minutes',
      60: 'Every hour',
      360: 'Every 6 hours'
    },
    scanIntervalHint:
      'With either option on, the folders are also rescanned at startup. Missing folders (such as a disconnected external drive) are skipped without removing their tracks from the library.',
    theme: 'Theme',
    themes: { dark: 'Dark', light: 'Light', system: 'Use the system setting' },
    themeHint: 'With "Use the system setting", the theme follows the dark mode of the OS.',
    accentColor: 'Accent color',
    accentColorHint: 'Used for buttons, selected items and so on.',
    resetToDefault: 'Reset to Default'
  },

  libraryFolders: {
    title: 'Library',
    folders: 'Library folders',
    foldersHint:
      'Folders you have imported. Rescanning updates the library with the files added, deleted or changed in the folder.',
    rescanAll: 'Rescan All',
    progress: (current, total, file) => `Loading ${current} / ${total}: ${file}`,
    checking: 'Checking the folders...',
    loadFailed: 'Could not load the library folders',
    empty:
      'There are no library folders yet. Folders you import with "Import Folder..." in the menu appear here.',
    folderMeta: (count, scannedAt) =>
      `${plural(count, 'track', 'tracks')} · Last scan: ${scannedAt}`,
    missing: 'Folder not found',
    missingHint: (count) =>
      ` (${plural(count, 'track', 'tracks')}. Check that the external drive or the like is connected. If you moved the folder, choose its new location with "Change Location...".)`,
    rescan: 'Rescan',
    rescanning: 'Rescanning...',
    relocate: 'Change Location...',
    relocateTitle: 'Change the Location of the Library Folder',
    relocateFrom: 'Current location',
    relocateTo: 'New location',
    relocateFound: (found, total) =>
      `The files of ${found} of the ${plural(total, 'track', 'tracks')} were found in the new location.`,
    relocateNotFound: (count) =>
      `For the ${plural(count, 'track', 'tracks')} not found, the rescan after the change checks whether a moved or renamed file is the same track. Tracks that cannot be matched become missing tracks.`,
    relocateNoneFound:
      'None of the files of these tracks were found in the new location. Check that you chose the right folder.',
    relocateHint:
      'Favorites, play counts and playlists of the tracks, and the excluded folders and music folder setting, are kept. No files are moved.',
    relocateConfirm: 'Change Location',
    relocating: 'Changing the location...',
    relocated: (path, count) =>
      `Changed the location of the library folder to "${path}" (${plural(count, 'track', 'tracks')})`,
    relocatedNotScanned: 'The new location was not found, so it was not rescanned',
    relocateOverlapsCurrent: (path) =>
      `"${path}" overlaps the current location (the same folder, or a folder inside or outside it), so the location cannot be changed to it. If you moved files within the folder, rescan it to keep them as the same tracks`,
    relocateOverlapsLibraryFolder: (path, libraryFolderPath) =>
      `"${path}" overlaps the library folder "${libraryFolderPath}", so the location cannot be changed to it`,
    relocateOverlapsDevice: (path, deviceName) =>
      `"${path}" overlaps the folder of the device "${deviceName}", so the location cannot be changed to it`,
    relocateConflicts: (path, count) =>
      `In "${path}", ${plural(count, 'track would have', 'tracks would have')} the same location as other tracks in the library (such as tracks imported from outside the folder), so the location cannot be changed to it. Remove those tracks from the library and choose the folder again`,
    unregistered: (count) =>
      `${plural(count, 'track is', 'tracks are')} not in any library folder (such as files you chose to import). Changes to these files are also picked up by automatic updates and by "Check" (new files in their folders are not added). Import the same folder again to register it as a library folder.`,
    checkOutside: 'Check',
    outsideMusicFolder: (count) =>
      `${plural(count, 'track is', 'tracks are')} outside the music folder. Find them by the mark in the track list or with the "Outside the music folder only" filter, and move them with "Gather into the Music Folder" in Organize Files.`,
    removeTitle: 'Remove Library Folder',
    removeConfirm: (path) => `Remove "${path}" from the library folders?`,
    removeTracks: (count) =>
      `Also remove the ${plural(count, 'track', 'tracks')} in the folder from the library`,
    removeTracksHint:
      'The files are not deleted. The removed tracks are also removed from playlists.',
    removed: 'Removed the library folder',
    removedWithTracks: (count) =>
      `Removed the library folder and ${plural(count, 'track', 'tracks')} from the library`,
    readErrors: (count) => `Could not read ${plural(count, 'file', 'files')}`,
    missingSkipped: (path) =>
      `No music files were found, so the tracks were left as they are: ${path}`,
    missingTracks: (count) =>
      `The ${plural(count, 'file of a track was', 'files of tracks were')} not found. When a moved or renamed file is found by a rescan (or by importing the folder it was moved to), it is kept as the same track (favorites, play counts and playlists are preserved).`,
    removeMissing: 'Remove Missing Tracks',
    removeMissingTitle: 'Remove Missing Tracks',
    removeMissingConfirm: (count) =>
      `Remove the ${plural(count, 'track', 'tracks')} whose files were not found from the library?`,
    removeMissingHint:
      'The removed tracks are also removed from playlists, and their favorites and play counts are lost. If you only moved or renamed the files, rescan instead of removing.',
    missingRemoved: (count) =>
      `Removed ${plural(count, 'missing track', 'missing tracks')} from the library`,
    rescanned: (changes) =>
      changes.length > 0 ? `Rescanned (${changes.join(', ')})` : 'Rescanned (no changes)',
    cancelRescan: 'Stop',
    cancellingRescan: 'Stopping...',
    rescanCancelled: (changes) =>
      changes.length > 0
        ? `Rescan stopped (${changes.join(', ')}). The rest is loaded on the next rescan`
        : 'Rescan stopped. The rest is loaded on the next rescan',
    added: (count) => `${count} added`,
    updated: (count) => `${count} updated`,
    relinked: (count) => `${count} moved`,
    markedMissing: (count) => `${count} missing`,
    restored: (count) => `${count} found again`,
    exclusionsSummary: (paths) =>
      paths.length > 0 ? `Excluded folders: ${paths.join(', ')}` : 'Excluded folders: none',
    editExclusions: 'Change...',
    exclusionsTitle: 'Excluded Folders',
    exclusionsHint: (path) =>
      `Folders in "${path}" that are not read when importing, rescanning or watching the folder. Folders managed by other apps (such as Music and MusicBee) were added when the folder was registered.`,
    alwaysSkippedHint:
      'Hidden folders, trash folders and packages (such as GarageBand and Logic projects) are never read, even if they are not in this list.',
    noExclusions: 'There are no excluded folders',
    exclusionTracks: (count) => `${plural(count, 'track', 'tracks')} in the library`,
    addExclusion: 'Add Folder...',
    removeExclusion: 'Remove from List',
    exclusionAdded: (path) => `Excluded "${path}"`,
    exclusionRemoved: (path) =>
      `Removed "${path}" from the list. The folder was not rescanned because it was not found`,
    excludedTracksTitle: 'Tracks in the Excluded Folder',
    excludedTracksConfirm: (path, count) =>
      `The library has ${plural(count, 'track', 'tracks')} in "${path}". Remove them from the library?`,
    excludedTracksHint:
      'The files are not deleted. The removed tracks are also removed from playlists. Tracks you keep stay as they are and are not updated by rescans.',
    keepExcludedTracks: 'Keep in Library',
    removeExcludedTracks: 'Remove from Library',
    excludedTracksRemoved: (path, count) =>
      `Excluded "${path}" and removed ${plural(count, 'track', 'tracks')} from the library`
  },

  backup: {
    title: 'Library data backup',
    description:
      'Saves the information only this app has, such as favorites, play counts, play history, playlists and dates added, together with the settings, to one file (the music files are not included). When moving to another Mac, restore the backup and then choose the new location of the library folders with "Change Location...".',
    save: 'Save Backup...',
    saving: 'Saving...',
    saved: (path, trackCount, playlistCount) =>
      `Saved the backup (${plural(trackCount, 'track', 'tracks')}, ${plural(playlistCount, 'playlist', 'playlists')}): ${path}`,
    restore: 'Restore from Backup...',
    autoBackup: 'Back up automatically',
    autoBackupHint: (keep) =>
      `Makes a backup in the app data folder once a day and keeps the newest ${keep}. "Restore from Backup..." opens this folder.`,
    folderTitle: 'Additional folder for automatic backups',
    folderHint: (keep) =>
      `Also makes the automatic backups in the folder you choose. With an external drive or a NAS, the library data survives a failure of this Mac's disk. The newest ${keep} backups made on this Mac are kept, and other files are never deleted.`,
    folderNotSet: 'Not chosen',
    folderPick: 'Choose Folder...',
    folderChange: 'Change Folder...',
    folderShow: 'Show in Finder',
    folderClear: 'Remove',
    folderCleared: 'Removed the additional folder (the backups in it are kept)',
    folderRunning: 'Making a backup...',
    folderLastBackup: (at) => `Last backup: ${at}`,
    folderNoBackup: 'No backup has been made in this folder yet',
    folderDisabled: 'No backups are made while "Back up automatically" is off',
    folderFailure: (reason, since) =>
      `${reason} (no backups since ${since}; trying again every hour)`,
    folderProblems: {
      notFound: 'The folder is not found. Check the connection to the drive or network',
      notWritable: 'The folder cannot be written to. Check its permissions',
      noSpace: 'There is not enough free space',
      notResponding: 'The folder is not responding. Check the connection to the drive or network',
      other: 'The backup could not be made. The details are in the log'
    },
    restoreTitle: 'Restore from Backup',
    restoreFile: 'File',
    restoreCreatedAt: 'Created',
    restoreUnknownDate: 'Unknown (a database file)',
    restoreContents: 'Contents',
    restoreContentsValue: (trackCount, playlistCount, folderCount) =>
      `${plural(trackCount, 'track', 'tracks')}, ${plural(playlistCount, 'playlist', 'playlists')}, ${plural(folderCount, 'library folder', 'library folders')}`,
    restoreConfirm:
      'The current library data is replaced with the contents of this backup. The current data and settings are saved to the app data folder before restoring. The app restarts after restoring.',
    restoreSettings: 'The settings are also returned to those at the time of the backup.',
    restoreNoSettings: 'This file does not include settings, so the current settings are kept.',
    restoreFoldersHint:
      'If library folders are not found (such as when restoring on another Mac), choose their new location with "Change Location..." after the restart.',
    restoreButton: 'Restore and Restart',
    restarting: 'The restore is ready. Restarting...',
    notBackup: (fileName) => `"${fileName}" is not a Muspice backup, so it cannot be restored`,
    damaged: (fileName) => `"${fileName}" is damaged, so it cannot be restored`,
    newerFormat: (fileName) =>
      `"${fileName}" was made by a newer version of Muspice and cannot be restored by this version. Update Muspice and restore it again`
  },

  musicFolder: {
    title: 'Music folder',
    hint: 'The folder where new music goes (one of the library folders). Changing it replaces the library with the contents of the new folder (no files are moved).',
    notReady: 'The default music folder could not be prepared. Choose a folder.',
    missing: 'Folder not found',
    useDefault: 'Use the default folder (Muspice)',
    pick: 'Choose a Folder...',
    change: 'Change Folder...',
    pendingLabel: 'Changes to this folder when you apply',
    pendingHint:
      'When you click Apply, the music folder changes and the library is replaced with the contents of this folder (you are asked before any tracks are removed).',
    badge: 'Music folder',
    set: (path) => `Set the music folder to "${path}"`,
    setWithTracks: (path, count) =>
      `Set the music folder to "${path}" and added ${plural(count, 'track', 'tracks')}`,
    replaceTitle: 'Replace the Library',
    replaceIntro: (path) =>
      `Changing the music folder to "${path}" replaces the library with the contents of this folder.`,
    replaceRemovedTracks: (count) =>
      `${plural(count, 'track', 'tracks')} outside this folder will be removed from the library (no files are deleted)`,
    replaceKeptTracks: (count) =>
      `${plural(count, 'track', 'tracks')} in this folder will keep their play counts and other history`,
    replacePlaylists: (count) =>
      `${plural(count, 'playlist', 'playlists')} and the playlist folders will be deleted (auto playlists are kept)`,
    replaceLostInfo:
      'Play counts, play history, favorites and other information of the removed tracks are lost (ratings are read again if they are in the tags). To keep playlists, export them first and bring them back with "Import M3U" after replacing.',
    replaceBackup: 'Back up before replacing',
    replaceBackupHint:
      'The library data is saved to "backups" in the app data folder. You can restore it from Settings > Backup.',
    replaceConfirm: 'Replace',
    replacing: 'Replacing the library...',
    replaced: (path, removedCount, playlistCount) =>
      `Set the music folder to "${path}" and replaced the library (removed ${plural(removedCount, 'track', 'tracks')} and deleted ${plural(playlistCount, 'playlist', 'playlists')})`,
    replacedBackup: (path) => `Backed up the library before replacing it to "${path}"`,
    replaceFromSettings:
      'The library has music, so change the music folder in Settings > Library (you will be asked before the library is replaced).',
    emptyFolder: (path) => `The music folder (${path}) has no music yet`,
    emptyFolderHint:
      'Put music in the folder, then rescan it in Settings > Library. If you keep your music in another folder, make it the music folder with "Change Folder..." (music in the folder is added). You can also add music from other folders with "Import Folder..." in the menu.',
    template: 'Music folder format',
    templateHint: 'How folders and files are named when music is placed in the music folder.',
    templateSyntax:
      'Fields: %title% %artist% %album% %albumartist% %genre% %year% %track% %disc% %filename%. Use "/" to make folders. Parts in [ ] are left out when none of their fields have a value.',
    preset: 'Format examples',
    examples: 'Examples (tracks from recently added albums)',
    noExamples: 'No examples yet because the library is empty',
    keepOrganized: 'Keep the music folder organized',
    keepOrganizedHint:
      'When you save tags in this app, songs in the music folder are moved to the place given by its format (songs whose new name is taken are not moved). If other apps (MusicBee, Plex, playlist files, and so on) refer to the same folder by path, they may lose renamed songs.',
    keepOrganizedNotMoved: (count) =>
      `${plural(count, 'song', 'songs')} could not be moved to the place given by the music folder format (for example, a file with the same name is already there). Check them with Organize Files`,
    copyOnImport: 'Copy imported songs to the music folder',
    copyOnImportHint:
      'Songs you choose, drop, or open with this app are copied into the music folder using its format before they are added (the original files are kept, and files with the same name are never overwritten). When you import a folder, you choose each time whether to copy it or use it where it is.'
  },

  devices: {
    nameLabel: 'Device name',
    nameTooLong: 'The device name is too long',
    added: (name) => `Added the device "${name}"`,
    notFound: 'Device not found',
    notFoundHint: 'The selected device does not exist or may have been removed',
    connected: 'Connected',
    disconnected: 'Not connected',
    disconnectedHint:
      'The destination folder was not found. Connect the device. If the folder has moved, choose it again under "Destination Folder" in Settings.',
    freeSpace: (free, total) => `${free} free of ${total}`,
    lastSynced: (at) => `Last sync: ${at}`,
    neverSynced: 'Not synced yet',
    sync: 'Sync',
    tabs: { sync: 'Sync', settings: 'Settings' },
    syncing: 'Syncing',
    syncingPercent: (percent) => `Syncing ${percent}%`,
    settingsLocked: 'The settings cannot be changed during a sync',
    /** Context menu in the sidebar (ADR-137) */
    renameEllipsis: 'Rename...',
    renameTitle: 'Rename Device',
    renameConfirm: 'Rename',
    removeEllipsis: 'Remove Device...',
    removeConfirm: 'Remove',
    /** Destination folder in the Layout section (ADR-137) */
    destination: 'Destination Folder',
    destinationHint:
      'Tracks go into the "Music" folder and playlists into the "Playlists" folder in this folder.',
    relink: 'Change',
    relinked: 'Changed the destination',
    /** Ejecting the drive (macOS, ADR-113) */
    eject: 'Eject',
    ejected: (name) => `Ejected "${name}"`,
    /** When a registered device is connected */
    connectedNotice: (name) => `"${name}" is connected. You can sync it from its device page`,
    /** Size of what will be synced */
    selectionSummary: (count, size) => `Selected: ${plural(count, 'track', 'tracks')} (${size})`,
    selectionTooLarge: (total) =>
      `This is larger than the device capacity (${total}), so not all tracks will fit`,
    confirmRemove: (name) =>
      `Remove the device "${name}"?\nThe tracks on the device are not deleted.`,
    removed: 'Removed the device',
    sourceTitle: 'What to sync',
    /** Folder layout on the device (ADR-111) */
    layoutTitle: 'Layout',
    layoutTemplate: 'Folder Layout on the Device',
    layoutTemplateHint:
      'After you change it, the next sync renames the copied tracks (without copying them again).',
    applyLayout: 'Apply Layout',
    layoutApplied: 'Changed the layout. The next sync renames the tracks on the device',
    layoutNotApplied:
      'The layout you typed has not been applied. Apply it, or restore the current layout, before syncing',
    /** What to sync (one or the other. ADR-135) */
    syncAll: 'All tracks in the library',
    syncAllHint: 'All playlists and auto playlists are written too.',
    syncPlaylists: 'Selected playlists',
    noPlaylists: 'No playlists',
    removeUnselected: 'Delete tracks that are no longer selected from the device',
    removeUnselectedHint: 'Only tracks copied by Muspice are deleted.',
    copyExtras: 'Also copy lyrics files (.lrc) and folder images',
    /** Playlist format (same content, only the extension differs. ADR-138) */
    playlistFormat: 'Playlist format',
    playlistFormats: {
      m3u8: 'M3U8',
      m3u: 'M3U'
    },
    noSource: 'Select what to sync',
    transcode: 'Convert when transferring',
    transcodeModes: {
      off: 'Do not convert',
      lossless: 'Convert lossless tracks (FLAC, ALAC, WAV, etc.) to AAC',
      aboveBitrate: 'Convert higher bit rate tracks to AAC'
    },
    transcodeBitrate: 'AAC bit rate',

    syncView: {
      title: (name) => `Sync to "${name}"`,
      idle: 'Press "Sync" to check the differences with the device. You can review them before the sync starts.',
      noSource: 'Select what to sync in Settings',
      otherDevice: 'Another device is syncing. Try again after it finishes.',
      planning: 'Checking the differences...',
      planFailed: (message) => `Could not check the differences: ${message}`,
      outdated: 'The library or the device has changed since the check',
      checkAgain: 'Check Again',
      copy: 'Copy',
      delete: 'Delete',
      rename: 'Rename',
      /** Lyrics files and folder images copied along with tracks (ADR-112) */
      extras: 'Lyrics and folder images',
      /** Lists of tracks in the preview (shown when expanded; only the first ones when there are many) */
      moreItems: (count) => `and ${plural(count, 'more track', 'more tracks')}`,
      showDetails: 'Show the tracks',
      extraCounts: (copied, deleted) =>
        [copied > 0 && `copy ${copied}`, deleted > 0 && `delete ${deleted}`]
          .filter(Boolean)
          .join(', '),
      unchanged: 'Unchanged',
      playlists: 'Playlists',
      countAndSize: (count, size) => `${plural(count, 'track', 'tracks')} (${size})`,
      transcodeCount: (count) =>
        `${plural(count, 'track', 'tracks')} will be converted to AAC (their sizes are estimates)`,
      freeSpace: 'Free space',
      upToDate: 'The tracks on the device are up to date',
      missingSources: (count) =>
        `The files of ${plural(count, 'track', 'tracks')} were not found (they cannot be copied; tracks already copied stay on the device)`,
      notEnoughSpace: (size) => `Not enough free space on the device (${size} more needed)`,
      start: 'Start Sync',
      preparing: 'Preparing...',
      copying: (current, total) => `Copying... (${current}/${total})`,
      converting: (current, total) => `Converting and copying... (${current}/${total})`,
      finishing: 'Finishing...',
      stop: 'Stop',
      stopping: 'Stopping...',
      failed: (message) => `Sync failed: ${message}`,
      completed: 'Sync completed',
      cancelled: 'Sync stopped',
      cancelledHint:
        'The tracks already copied stay on the device. Sync again to continue from where it stopped.',
      copied: 'Copied',
      deleted: 'Deleted',
      renamed: 'Renamed',
      playlistsWritten: 'Playlists',
      errors: 'Errors',
      errorDetails: 'Error details:',
      completedNotice: (name) => `Sync to "${name}" completed`,
      cancelledNotice: (name) => `Stopped the sync to "${name}"`,
      errorsNotice: (name, count) =>
        `Sync to "${name}" finished with ${plural(count, 'error', 'errors')}. See the device page for details.`,
      failedNotice: (name, reason) => `"${name}": ${reason}`
    },

    tagDifferences: {
      title: 'Tags changed on the device',
      hint: 'The tags of the checked tracks are copied to your Mac before the sync (audio and album art are not changed). Select a track to see what is different.',
      scanning: 'Checking the tags on the device...',
      scanningCount: (current, total) => `Checking the tags on the device... (${current}/${total})`,
      stopScan: 'Stop Checking',
      scanStopped:
        'The check was stopped before it finished, so there may be more tracks changed on the device',
      scanFailed: (message) => `Could not check the tags on the device: ${message}`,
      scanAgain: 'Check Again',
      unreadable: (count) =>
        `The tags of ${plural(count, 'track', 'tracks')} could not be read, so they were not compared`,
      selectAll: 'Select All',
      selectedCount: (selected, total) =>
        `${selected} of ${plural(total, 'track', 'tracks')} selected`,
      selectTrack: (title) => `Copy the tags of "${title}" to your Mac`,
      libraryChanged: 'Also changed on your Mac',
      libraryChangedHint:
        'The track on your Mac has also changed since the last sync. If you copy the tags, the following fields take the values from the device.',
      lostCount: (count) =>
        `This sync discards the device changes of ${plural(count, 'unchecked track', 'unchecked tracks')} (overwritten by the track on your Mac, or deleted from the device)`,
      lostHint: 'If you do not copy the tags, this sync discards the changes on the device.',
      field: 'Field',
      library: 'Mac',
      device: 'Device',
      noValue: '(none)',
      on: 'On',
      start: 'Copy Tags and Start Sync',
      importing: 'Copying the tags to your Mac...',
      importingCount: (current, total) => `Copying the tags to your Mac... (${current}/${total})`,
      imported: 'Tags copied to your Mac',
      ratingNotUndoable: 'Copied ratings cannot be undone (the other tags can)',
      importFailed: (message) => `Could not copy the tags: ${message} (the sync has not started)`,
      partiallyImported: (imported, failed) =>
        `The tags of ${plural(failed, 'track', 'tracks')} could not be copied (${imported} copied). The sync has not started. Uncheck the tracks you do not want to copy, then sync again.`,
      importStopped: (imported) =>
        `Stopped copying the tags (${plural(imported, 'track', 'tracks')} copied). The sync has not started.`
    }
  }
};
