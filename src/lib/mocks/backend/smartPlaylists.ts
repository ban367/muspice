/**
 * ブラウザモック用のバックエンド: オートプレイリスト
 *
 * Rustの`commands/smart_playlist_cmd.rs`のコマンドと、その中で使う関数。
 */
import type {
  SmartPlaylist,
  SmartRule,
  SmartRule_Deserialize,
  SmartRules,
  SmartRules_Deserialize,
  Track
} from '#lib/types/models.js';
import { flatRules } from '#lib/utils/smartPlaylist.js';
import {
  countSmartPlaylistTracks,
  findSmartPlaylistTracks,
  type SmartPlaylistContext,
  smartRulesError
} from '../smartPlaylist.js';
import { albumArtOf } from './albumArt.js';
import { trackLyrics } from './metadata.js';
import { newPlaylist, nextPosition, validatePlaylistName } from './playlists.js';
import { fail, now, UUID_PATTERN } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

export function findSmartPlaylist(s: MockState, id: string): SmartPlaylist {
  if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なオートプレイリストID形式です');
  const smartPlaylist = s.smartPlaylists.find((p) => p.id === id);
  if (!smartPlaylist) fail('NOT_FOUND', 'オートプレイリストが見つかりません');
  return smartPlaylist;
}

/** 音楽フォルダのパス（未設定ならnull。オートプレイリストの「音楽フォルダの中にある」に使う） */
const musicFolderPath = (s: MockState): string | null =>
  s.libraryFolders.find((folder) => folder.isMusicFolder)?.path ?? null;

const smartContext = (
  s: MockState,
  visiting: ReadonlySet<string> = new Set()
): SmartPlaylistContext => ({
  now: Date.now(),
  shuffleSeed: s.shuffleSeed,
  musicFolderPath: musicFolderPath(s),
  // 通常のプレイリストは入れてある曲（消したプレイリストは空）
  playlistMembers: (playlistId) =>
    new Set(
      s.playlists.find((p) => p.id === playlistId)?.tracks.map((entry) => entry.trackId) ?? []
    ),
  smartPlaylistMembers: smartPlaylistMembers(s, visiting),
  hasAlbumArt: (track) => albumArtOf(s, track).info !== null,
  hasLyrics: (track) => trackLyrics(s, track.id) !== null
});

/**
 * オートプレイリストの曲のID（実装と同じく、条件に合う曲。消したものは空。`visiting`は求めている
 * 途中のオートプレイリストで、循環していれば空で止める）
 */
function smartPlaylistMembers(s: MockState, visiting: ReadonlySet<string>) {
  return (smartPlaylistId: string): ReadonlySet<string> => {
    const smartPlaylist = s.smartPlaylists.find((p) => p.id === smartPlaylistId);
    if (!smartPlaylist || visiting.has(smartPlaylistId)) return new Set();
    const context = smartContext(s, new Set([...visiting, smartPlaylistId]));
    return new Set(
      findSmartPlaylistTracks(s.tracks, smartPlaylist.rules, context).map((t) => t.id)
    );
  };
}

function validateSmartRules(rules: SmartRules): void {
  const error = smartRulesError(rules);
  if (error !== null) fail('VALIDATION', error);
}

/** 条件にしたプレイリスト・オートプレイリストを検証する（Rustの`validate_playlist_references`に対応） */
function validatePlaylistReferences(
  s: MockState,
  smartPlaylistId: string | null,
  rules: SmartRules
): void {
  for (const rule of flatRules(rules.rules)) {
    if (rule.kind === 'playlist' && !s.playlists.some((p) => p.id === rule.playlistId)) {
      fail('VALIDATION', '条件にしたプレイリストが見つかりません');
    }
  }
  const referenced = (rules: SmartRules) =>
    flatRules(rules.rules).flatMap((rule) =>
      rule.kind === 'smartPlaylist' ? [rule.playlistId] : []
    );
  const refersTo = (rules: SmartRules, target: string, visited: Set<string>): boolean =>
    referenced(rules).some((id) => {
      if (id === target) return true;
      if (visited.has(id)) return false;
      visited.add(id);
      const next = s.smartPlaylists.find((p) => p.id === id)?.rules;
      return next !== undefined && refersTo(next, target, visited);
    });

  for (const id of referenced(rules)) {
    if (id === smartPlaylistId) {
      fail('VALIDATION', 'オートプレイリストの条件に、そのオートプレイリスト自身は使えません');
    }
    const target = s.smartPlaylists.find((p) => p.id === id);
    if (!target) fail('VALIDATION', '条件にしたオートプレイリストが見つかりません');
    if (smartPlaylistId !== null && refersTo(target.rules, smartPlaylistId, new Set())) {
      fail(
        'VALIDATION',
        '条件にしたオートプレイリストが、このオートプレイリストを条件にしています（互いを条件にはできません）'
      );
    }
  }
}

/** オートプレイリストの曲（条件に合う曲を、条件の並び順で） */
export const smartPlaylistTracks = (s: MockState, smartPlaylist: SmartPlaylist): Track[] =>
  findSmartPlaylistTracks(s.tracks, smartPlaylist.rules, smartContext(s));

/**
 * 受け取った条件を、持っておく形にする（省かれた項目は、Rustと同じく、値なしにする）
 *
 * コマンドの引数は、Rustが読み込む形（`…_Deserialize`。`Option`の項目は省ける）で届く。
 */
function receivedRules(rules: SmartRules_Deserialize): SmartRules {
  return { ...rules, limit: rules.limit ?? null, rules: rules.rules.map(receivedRule) };
}

function receivedRule(rule: SmartRule_Deserialize): SmartRule {
  switch (rule.kind) {
    case 'number':
      return { ...rule, valueTo: rule.valueTo ?? null };
    case 'date':
      return { ...rule, from: rule.from ?? null, to: rule.to ?? null };
    case 'group':
      return { ...rule, rules: rule.rules.map(receivedRule) };
    default:
      return rule;
  }
}

/** `commands/smart_playlist_cmd.rs`のコマンド */
export function smartPlaylistsHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'getSmartPlaylists'
  | 'createSmartPlaylist'
  | 'updateSmartPlaylist'
  | 'updateSmartPlaylistInfo'
  | 'reorderSmartPlaylists'
  | 'deleteSmartPlaylist'
  | 'getSmartPlaylistTracks'
  | 'saveSmartPlaylistAsPlaylist'
  | 'countSmartPlaylistTracks'
  | 'reshuffleSmartPlaylists'
> {
  return {
    getSmartPlaylists: () =>
      [...s.smartPlaylists]
        .sort((a, b) => a.position - b.position || a.createdAt.localeCompare(b.createdAt))
        .map((smartPlaylist) => ({ ...smartPlaylist })),
    createSmartPlaylist: (name, received) => {
      const rules = receivedRules(received);
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      validateSmartRules(rules);
      validatePlaylistReferences(s, null, rules);
      const timestamp = now();
      const smartPlaylist: SmartPlaylist = {
        id: crypto.randomUUID(),
        name: trimmed,
        description: null,
        rules,
        position: nextPosition(s.smartPlaylists),
        createdAt: timestamp,
        updatedAt: timestamp
      };
      s.smartPlaylists.push(smartPlaylist);
      return { ...smartPlaylist };
    },
    updateSmartPlaylist: (smartPlaylistId, name, received) => {
      const rules = receivedRules(received);
      const smartPlaylist = findSmartPlaylist(s, smartPlaylistId);
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      validateSmartRules(rules);
      validatePlaylistReferences(s, smartPlaylistId, rules);
      smartPlaylist.name = trimmed;
      smartPlaylist.rules = rules;
      smartPlaylist.updatedAt = now();
      return null;
    },
    updateSmartPlaylistInfo: (smartPlaylistId, name, description) => {
      const smartPlaylist = findSmartPlaylist(s, smartPlaylistId);
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      if (description !== null && [...description].length > 1000) {
        fail('VALIDATION', '説明は1000文字以内で入力してください');
      }
      smartPlaylist.name = trimmed;
      smartPlaylist.description = description?.trim() || null;
      smartPlaylist.updatedAt = now();
      return null;
    },
    reorderSmartPlaylists: (smartPlaylistIds) => {
      smartPlaylistIds.forEach((id, position) => {
        if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なオートプレイリストID形式です');
        const smartPlaylist = s.smartPlaylists.find((p) => p.id === id);
        if (smartPlaylist) smartPlaylist.position = position;
      });
      return null;
    },
    deleteSmartPlaylist: (smartPlaylistId) => {
      findSmartPlaylist(s, smartPlaylistId);
      s.smartPlaylists = s.smartPlaylists.filter((p) => p.id !== smartPlaylistId);
      return null;
    },
    getSmartPlaylistTracks: (smartPlaylistId) => {
      if (!UUID_PATTERN.test(smartPlaylistId)) {
        fail('VALIDATION', '不正なオートプレイリストID形式です');
      }
      const smartPlaylist = s.smartPlaylists.find((p) => p.id === smartPlaylistId);
      return smartPlaylist ? smartPlaylistTracks(s, smartPlaylist) : [];
    },
    saveSmartPlaylistAsPlaylist: (smartPlaylistId, name) => {
      const smartPlaylist = findSmartPlaylist(s, smartPlaylistId);
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      return newPlaylist(
        s,
        trimmed,
        smartPlaylistTracks(s, smartPlaylist).map((track) => track.id)
      );
    },
    countSmartPlaylistTracks: (received) => {
      const rules = receivedRules(received);
      validateSmartRules(rules);
      return countSmartPlaylistTracks(s.tracks, rules, smartContext(s));
    },
    reshuffleSmartPlaylists: () => {
      s.shuffleSeed++;
      return null;
    }
  };
}
