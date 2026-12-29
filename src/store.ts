/** 全局轻量状态：路由、登录、扫描、设置、提示 */
import { reactive } from "vue";
import { core, platform } from "./bridge";
import type { Album, ImageItem, PlayerSession, RouteName, ScanStatus } from "./types";

export const THEMES = [
  { id: "cinema", name: "深色影院", desc: "默认 · 沉浸观影" },
  { id: "obsidian", name: "曜石黑", desc: "纯粹极黑" },
  { id: "cloud", name: "云雾白", desc: "轻盈浅色" },
  { id: "glacier", name: "冰川玻璃", desc: "半透明毛玻璃" },
  { id: "ocean", name: "深海蓝", desc: "深邃海洋" },
  { id: "nebula", name: "星云紫", desc: "神秘星云" },
  { id: "sunset", name: "落日橙", desc: "温暖余晖" },
  { id: "rose", name: "玫瑰粉", desc: "柔美玫瑰" },
  { id: "amber", name: "琥珀金", desc: "温润琥珀" },
  { id: "lime-stripe", name: "条纹青柠", desc: "渐变条纹设计感" },
] as const;

interface Settings {
  theme: string;
  tmdb_enabled: boolean;
  tmdb_api_key: string;
  prefer_original: boolean;
  hwdec: boolean;
  default_speed: number;
  auto_incremental_on_start: boolean;
}

interface StoreState {
  route: RouteName;
  loggedIn: boolean;
  booted: boolean;
  activeAlbum: Album | null;
  playerSession: PlayerSession | null;
  /** 网盘图片列表（library.images） */
  images: ImageItem[];
  /** 当前正在查看的图片（fid 条目 + 本地缓存路径） */
  currentImage: { item: ImageItem; localPath: string } | null;
  scan: ScanStatus;
  settings: Settings;
  toast: { text: string; error: boolean } | null;
}

export const store = reactive<StoreState>({
  route: "home",
  loggedIn: false,
  booted: false,
  activeAlbum: null,
  playerSession: null,
  images: [],
  currentImage: null,
  scan: {
    running: false,
    mode: null,
    phase: "idle",
    dirs_scanned: 0,
    videos_found: 0,
    videos_changed: 0,
    message: "",
  },
  settings: {
    theme: "cinema",
    tmdb_enabled: false,
    tmdb_api_key: "",
    prefer_original: true,
    hwdec: true,
    default_speed: 1,
    auto_incremental_on_start: true,
  },
  toast: null,
});

let toastTimer: ReturnType<typeof setTimeout> | null = null;

export function showToast(text: string, error = false) {
  store.toast = { text, error };
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (store.toast = null), error ? 5000 : 2800);
}

export function applyTheme(themeId: string) {
  document.body.dataset.theme = themeId;
  store.settings.theme = themeId;
}

export async function setSetting(key: string, value: string) {
  await core("settings.set", { key, value });
}

export async function loadSettings() {
  const data = await core<Record<string, string | null>>("settings.get_all");
  applyTheme(data.theme ?? "cinema");
  store.settings.tmdb_enabled = data.tmdb_enabled === "true";
  store.settings.tmdb_api_key = data.tmdb_api_key ?? "";
  store.settings.prefer_original = data.prefer_original !== "false";
  store.settings.hwdec = data.hwdec !== "false";
  store.settings.default_speed = Number(data.default_speed ?? "1") || 1;
  store.settings.auto_incremental_on_start = data.auto_incremental_on_start !== "false";
}

export function navigate(route: RouteName) {
  store.route = route;
}

export function openAlbum(album: Album) {
  store.activeAlbum = album;
  store.route = "album";
}

export function openPlayer(session: PlayerSession) {
  store.playerSession = session;
  store.route = "player";
}

/** 拉取网盘图片列表；失败时保持空列表（图片页签展示空态） */
export async function loadImages() {
  try {
    const data = await core<{ images: ImageItem[] }>("library.images");
    store.images = data.images ?? [];
  } catch {
    store.images = [];
  }
}

/** 打开图片：换取本地缓存路径后进入图片查看路由 */
export async function openImage(item: ImageItem) {
  try {
    const data = await core<{ local_path: string }>("image.open", { fid: item.fid });
    store.currentImage = { item, localPath: data.local_path };
    store.route = "image";
  } catch (e) {
    showToast(String(e), true);
  }
}

export function goBack() {
  switch (store.route) {
    case "player":
    case "album":
    case "recent":
    case "settings":
    case "image":
      store.route = "home";
      break;
    default:
      break;
  }
}

let scanTimer: ReturnType<typeof setInterval> | null = null;
let lastScanPhase = "";

export function startScanPolling(onDone?: () => void) {
  if (scanTimer) return;
  scanTimer = setInterval(async () => {
    try {
      const status = await core<ScanStatus>("library.scan_status");
      const wasRunning = store.scan.running;
      store.scan = status;
      // 扫描进入 error 阶段时把后端消息展示出来（此前该状态被静默吞掉）
      if (status.phase === "error" && lastScanPhase !== "error") {
        showToast(status.message || "扫描失败", true);
      }
      lastScanPhase = status.phase;
      if (wasRunning && !status.running) {
        onDone?.();
      }
    } catch {
      /* 轮询失败忽略 */
    }
  }, 1200);
}

export async function refreshLibrary(mode: "full" | "incremental", onDone?: () => void) {
  try {
    await core("library.refresh", { mode });
    showToast(mode === "full" ? "已开始全量刷新网盘" : "已开始增量刷新网盘");
    startScanPolling(onDone);
  } catch (e) {
    showToast(String(e), true);
  }
}

export async function bootstrap() {
  try {
    await loadSettings();
    const status = await core<{ logged_in: boolean }>("auth.status");
    store.loggedIn = status.logged_in;
    store.route = status.logged_in ? "home" : "login";
    // Windows 由原生壳在启动阶段刷新；TV 在这里触发以复用封面生成调度。
    if (platform === "tv" && status.logged_in && store.settings.auto_incremental_on_start) {
      core("library.refresh", { mode: "incremental" }).then(() => startScanPolling());
    }
  } catch (e) {
    showToast(String(e), true);
  } finally {
    store.booted = true;
  }
}
