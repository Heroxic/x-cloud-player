export interface Album {
  id: number;
  title: string;
  summary: string;
  cover_path: string | null;
  season: number | null;
  source_dir: string | null;
  /** 图片专辑的来源目录路径（视频专辑使用 source_dir） */
  source_path?: string;
  tmdb_id: number | null;
  episode_count: number;
  updated_at: number;
}

export interface Episode {
  id: number;
  album_id: number;
  fid: string;
  title: string;
  ep_index: number;
  summary: string;
  cover_path: string | null;
  file_name: string;
  size: number;
  duration: number;
  position: number;
  updated_at: number;
  /** 条目媒体类型，缺省视为视频 */
  media_kind?: MediaKind;
}

export interface RecentItem {
  fid: string;
  album_id: number;
  album_title: string;
  episode_title: string;
  ep_index: number;
  cover_path: string | null;
  position: number;
  duration: number;
  updated_at: number;
}

export interface PlaySource {
  url: string;
  resolution: string;
  cookie: string;
  is_original: boolean;
}

export interface PlayCatalog {
  current: PlaySource;
  sources: PlaySource[];
}

/** 图片条目（字段命名与 Rust 序列化保持一致） */
export interface ImageItem {
  fid: string;
  name: string;
  dir_path: string;
  size: number;
  modified_at: number;
}

export interface ScanStatus {
  running: boolean;
  mode: "full" | "incremental" | null;
  phase: string;
  dirs_scanned: number;
  videos_found: number;
  videos_changed: number;
  message: string;
}

export interface QrSession {
  qr_content: string;
  token: string;
  expires_in: number;
}

export interface QrPollResult {
  status: "pending" | "scanned" | "confirmed" | "expired";
  cookie: string | null;
  nickname: string | null;
}

export interface AccountInfo {
  nickname: string;
  avatar: string | null;
  is_member: boolean;
}

export interface VideoEvent {
  type: "property" | "end";
  name?: string;
  value?: number | boolean;
  reason?: number;
  error?: number;
}

export type MediaKind = "video" | "image";

export type RouteName = "login" | "home" | "album" | "player" | "recent" | "settings" | "image";

export interface PlayerSession {
  fid: string;
  albumId: number;
  episodeTitle: string;
  albumTitle: string;
}
