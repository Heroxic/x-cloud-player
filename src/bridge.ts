/**
 * 双端统一桥接层
 * - Windows: Tauri 2 invoke + libmpv 原生视频窗口
 * - Android TV: JavascriptInterface -> JNI -> Rust 核心 + ExoPlayer
 * 前端业务代码只依赖本模块，不关心平台差异。
 */
import type { VideoEvent } from "./types";
import { convertFileSrc } from "@tauri-apps/api/core";

export type Platform = "windows" | "tv" | "web";

interface AndroidBridge {
  invoke(request: string): string;
  videoOpen(options: string): void;
  videoSetRect(rect: string): void;
  videoControl(action: string, value: number): void;
  videoClose(): void;
  readLog(lines: number): string;
}

declare global {
  interface Window {
    XcpAndroid?: AndroidBridge;
    __xcpVideoEvent?: (event: VideoEvent) => void;
    __xcpBack?: () => void;
  }
}

export const platform: Platform = window.XcpAndroid
  ? "tv"
  : "__TAURI_INTERNALS__" in window
    ? "windows"
    : "web";

export const isTv = platform === "tv";

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export interface CoreResponse<T = unknown> {
  ok: boolean;
  data: T;
  error: string | null;
}

/** 调用 Rust 共享核心 */
export async function core<T = unknown>(command: string, payload: Record<string, unknown> = {}): Promise<T> {
  let resp: CoreResponse<T>;
  if (platform === "tv") {
    resp = JSON.parse(window.XcpAndroid!.invoke(JSON.stringify({ command, payload })));
  } else if (platform === "windows") {
    resp = await tauriInvoke<CoreResponse<T>>("core_invoke", { command, payload });
  } else {
    throw new Error("请在 X网盘播放器 桌面端或电视端中运行");
  }
  if (!resp.ok) {
    throw new Error(resp.error ?? "核心调用失败");
  }
  return resp.data;
}

/** 本地封面路径转可加载 URL */
export function coverUrl(path: string | null | undefined): string {
  if (!path) return "";
  if (path.startsWith("http")) return path;
  if (platform === "tv") return `file://${path}`;
  if (platform === "windows") return convertFileSrc(path);
  return "";
}

// ---------------- 视频播放 ----------------

export interface VideoOpenOptions {
  url: string;
  cookie: string;
  startPosition: number;
  hwdec: boolean;
  rect: { x: number; y: number; width: number; height: number };
}

type VideoEventHandler = (event: VideoEvent) => void;
let videoHandler: VideoEventHandler | null = null;
let tauriListenReady = false;

export function onVideoEvent(handler: VideoEventHandler | null) {
  videoHandler = handler;
  if (platform === "tv") {
    window.__xcpVideoEvent = (event) => videoHandler?.(event);
  }
}

async function ensureTauriListener() {
  if (tauriListenReady || platform !== "windows") return;
  tauriListenReady = true;
  const { listen } = await import("@tauri-apps/api/event");
  await listen<VideoEvent>("video-event", (e) => videoHandler?.(e.payload));
}

export const video = {
  async open(options: VideoOpenOptions): Promise<void> {
    if (platform === "tv") {
      window.XcpAndroid!.videoOpen(JSON.stringify(options));
      return;
    }
    void ensureTauriListener();
    return tauriInvoke("video_open", {
      rect: options.rect,
      url: options.url,
      cookie: options.cookie,
      startPosition: options.startPosition,
      hwdec: options.hwdec,
    });
  },
  async setRect(rect: VideoOpenOptions["rect"]): Promise<void> {
    if (platform === "tv") {
      window.XcpAndroid!.videoSetRect(JSON.stringify(rect));
      return;
    }
    return tauriInvoke("video_set_rect", { rect });
  },
  async control(action: string, value?: number): Promise<void> {
    if (platform === "tv") {
      window.XcpAndroid!.videoControl(action, value ?? 0);
      return;
    }
    return tauriInvoke("video_control", { action, value });
  },
  async setVisible(visible: boolean): Promise<void> {
    if (platform === "tv") return; // TV 播放页始终可见
    return tauriInvoke("video_set_visible", { visible });
  },
  async close(): Promise<void> {
    onVideoEvent(null);
    if (platform === "tv") {
      window.XcpAndroid!.videoClose();
      return;
    }
    return tauriInvoke("video_close");
  },
};

export async function readLog(lines = 200): Promise<string> {
  if (platform === "tv") return window.XcpAndroid!.readLog(lines);
  if (platform === "windows") return tauriInvoke("read_log", { lines });
  return "";
}

/** 封面图片转 blob URL（TMDB 等远程封面需要代理时备用） */
export function platformLabel(): string {
  return platform === "tv" ? "小米电视" : platform === "windows" ? "Windows" : "浏览器预览";
}
