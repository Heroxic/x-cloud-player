<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { core, onVideoEvent, platform, video } from "../bridge";
import { goBack, showToast, store } from "../store";
import type { Episode, PlayCatalog, PlaySource, VideoEvent } from "../types";

const SPEEDS = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0];

const videoArea = ref<HTMLElement | null>(null);
const loading = ref(true);
const position = ref(0);
const duration = ref(0);
const paused = ref(false);
const speed = ref(store.settings.default_speed || 1);
const volume = ref(100);
const resolution = ref("");
const controlsVisible = ref(true);
const speedMenuOpen = ref(false);
const qualityMenuOpen = ref(false);
const qualitySources = ref<PlaySource[]>([]);
const episodes = ref<Episode[]>([]);

let hideTimer: ReturnType<typeof setTimeout> | null = null;
let lastSave = 0;
let currentFid = "";
let ended = false;
let sourceIsOriginal = false;
let fallbackAttempted = false;
/** 已尝试过的画质源（播放出错时逐个回退，避免在坏源间打转） */
const triedSources = new Set<string>();
let currentSource: PlaySource | null = null;

/** 画质英文值 → 中文标签 */
const QUALITY_LABELS: Record<string, string> = {
  original: "原画",
  "4k": "4K",
  "2k": "2K",
  super: "超清",
  high: "高清",
  normal: "标清",
  low: "流畅",
};

function qualityLabel(source: { resolution: string; is_original: boolean }): string {
  if (source.is_original) return "原画";
  return QUALITY_LABELS[source.resolution.toLowerCase()] ?? source.resolution.toUpperCase();
}

/** 分辨率 + 是否原画 唯一标识一种画质（与电视端协议一致） */
function qualitySignature(source: { resolution: string; is_original: boolean }): string {
  return `${source.resolution}|${source.is_original}`;
}

function isCurrentQuality(source: PlaySource): boolean {
  return currentSource !== null && qualitySignature(source) === qualitySignature(currentSource);
}

// #region debug-point A-E:runtime-evidence
const debugReport = (hypothesisId: string, location: string, msg: string, data: Record<string, unknown>) => {
  void fetch("http://127.0.0.1:7777/event", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ sessionId: "video-library-playback", runId: "post-fix", hypothesisId, location, msg: `[DEBUG] ${msg}`, data, ts: Date.now() }),
  }).catch(() => {});
};
// #endregion

const session = computed(() => store.playerSession);

function formatTime(sec: number): string {
  if (!isFinite(sec) || sec < 0) sec = 0;
  const s = Math.floor(sec);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  return h > 0
    ? `${h}:${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`
    : `${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
}

const progressPercent = computed(() => (duration.value > 0 ? (position.value / duration.value) * 100 : 0));

/** 连播列表只包含视频条目（media_kind 缺省视为 video） */
const videoEpisodes = computed(() => episodes.value.filter((e) => e.media_kind !== "image"));
const currentIndex = computed(() => videoEpisodes.value.findIndex((e) => e.fid === currentFid));
const nextEpisode = computed(() => {
  const idx = currentIndex.value;
  return idx >= 0 && idx < videoEpisodes.value.length - 1 ? videoEpisodes.value[idx + 1] : null;
});

function videoRect() {
  const el = videoArea.value;
  if (!el) return { x: 0, y: 0, width: 1, height: 1 };
  const r = el.getBoundingClientRect();
  // #region debug-point B:dom-rect
  debugReport("B", "PlayerView.vue:videoRect", "视频区域矩形", { x: r.x, y: r.y, width: r.width, height: r.height, dpr: window.devicePixelRatio, visibility: getComputedStyle(el).visibility, display: getComputedStyle(el).display });
  // #endregion
  return { x: r.x, y: r.y, width: r.width, height: r.height };
}

async function syncRect() {
  await video.setRect(videoRect());
}

async function saveProgress(force = false) {
  if (!session.value || position.value < 1) return;
  const now = Date.now();
  if (!force && now - lastSave < 5000) return;
  lastSave = now;
  try {
    await core("player.save_progress", {
      fid: currentFid,
      album_id: session.value.albumId,
      position: position.value,
      duration: duration.value,
    });
  } catch {
    /* 进度保存失败不打扰播放 */
  }
}

function handleVideoEvent(event: VideoEvent) {
  // #region debug-point B:video-track-events
  if (event.type === "end" || ["duration", "width", "height", "native-visible", "native-width", "native-height"].includes(event.name ?? "") || (event.name === "time-pos" && position.value === 0)) {
    debugReport("B", "PlayerView.vue:handleVideoEvent", "原生播放事件", { event });
  }
  // #endregion
  if (event.type === "property") {
    switch (event.name) {
      case "time-pos":
        position.value = Number(event.value) || 0;
        saveProgress();
        break;
      case "duration":
        duration.value = Number(event.value) || 0;
        break;
      case "pause":
        paused.value = Boolean(event.value);
        if (paused.value) saveProgress(true);
        break;
      case "volume":
        volume.value = Number(event.value) || 100;
        break;
      case "speed":
        speed.value = Number(event.value) || 1;
        break;
    }
  } else if (event.type === "end") {
    // reason: 0=EOF 自然播完, 2=停止, 4=错误
    if (event.reason === 0 && !ended) {
      ended = true;
      saveProgress(true);
      if (nextEpisode.value) {
        playEpisode(nextEpisode.value);
      } else {
        showToast("已播放完毕");
        closePlayer();
      }
    } else if (event.reason === 4) {
      if (sourceIsOriginal && !fallbackAttempted) {
        fallbackAttempted = true;
        showToast("原画加载失败，正在切换转码流");
        void startPlayback(false);
      } else {
        // 原画回退也失败后，继续尝试目录中剩余画质源（保留当前进度）
        const next = qualitySources.value.find((s) => !triedSources.has(qualitySignature(s)));
        if (next) {
          triedSources.add(qualitySignature(next));
          showToast(`当前源加载失败，切换到 ${qualityLabel(next)}`);
          void changeQuality(next, position.value);
        } else {
          showToast("播放出错，请检查网络或稍后重试", true);
        }
      }
    }
  }
}

async function playEpisode(ep: Episode) {
  ended = false;
  fallbackAttempted = false;
  triedSources.clear();
  currentFid = ep.fid;
  position.value = 0;
  duration.value = 0;
  loading.value = true;
  store.playerSession = {
    fid: ep.fid,
    albumId: ep.album_id,
    episodeTitle: ep.title,
    albumTitle: store.playerSession?.albumTitle ?? "",
  };
  await startPlayback();
}

/** 拉取画质目录（current + sources）；旧核心未提供 play_catalog 时退回单源接口保证可播 */
async function fetchCatalog(preferOriginal: boolean): Promise<PlayCatalog> {
  try {
    return await core<PlayCatalog>("player.play_catalog", { fid: currentFid, prefer_original: preferOriginal });
  } catch (e) {
    // #region debug-point A:play-catalog-fallback
    debugReport("A", "PlayerView.vue:fetchCatalog", "play_catalog 不可用，回退 play_source", { fid: currentFid, error: String(e) });
    // #endregion
    const source = await core<PlaySource>("player.play_source", { fid: currentFid, prefer_original: preferOriginal });
    return { current: source, sources: [source] };
  }
}

/** 原生 video.open 打开指定播放源（初次播放与画质切换共用同一路径） */
async function openVideo(source: PlaySource, startPosition: number) {
  onVideoEvent(handleVideoEvent);
  await video.open({
    url: source.url,
    cookie: source.cookie,
    startPosition,
    hwdec: store.settings.hwdec,
    rect: videoRect(),
  });
}

async function startPlayback(preferOriginal = store.settings.prefer_original) {
  if (!session.value) return;
  try {
    // #region debug-point A:play-source-request
    debugReport("A", "PlayerView.vue:startPlayback", "请求播放地址", { fid: currentFid, prefer_original: preferOriginal });
    // #endregion
    const catalog = await fetchCatalog(preferOriginal);
    const source = catalog.current;
    // #region debug-point A:play-source-response
    debugReport("A", "PlayerView.vue:startPlayback", "播放地址获取成功", { fid: currentFid, resolution: source.resolution, isOriginal: source.is_original, urlHost: new URL(source.url).host, cookieLength: source.cookie.length, qualityCount: catalog.sources.length });
    // #endregion
    sourceIsOriginal = source.is_original;
    currentSource = source;
    resolution.value = qualityLabel(source);
    qualitySources.value = catalog.sources;
    triedSources.add(qualitySignature(source));

    // 续播：进度超过 1 秒且未接近结尾时从上次的进度开始
    const saved = await core<[number, number] | null>("player.get_progress", { fid: currentFid });
    let start = 0;
    if (saved && saved[0] > 1 && (saved[1] <= 0 || saved[1] - saved[0] > 10)) {
      start = saved[0];
      showToast(`已从 ${formatTime(start)} 续播`);
    }

    await openVideo(source, start);
    if (speed.value !== 1) await video.control("speed", speed.value);
    loading.value = false;
    showControls();
  } catch (e) {
    // #region debug-point A:play-source-error
    debugReport("A", "PlayerView.vue:startPlayback", "播放初始化失败", { fid: currentFid, error: String(e) });
    // #endregion
    loading.value = false;
    showToast(`播放失败：${e}`, true);
  }
}

/** 手动切换画质：以当前进度重开播放器，成功后恢复倍速与暂停状态；出错回退时可指定续播位置 */
async function changeQuality(source: PlaySource, resumePosition = position.value) {
  qualityMenuOpen.value = false;
  if (isCurrentQuality(source)) {
    showControls();
    return;
  }
  loading.value = true;
  ended = false;
  fallbackAttempted = false;
  const resume = { position: resumePosition, speed: speed.value, paused: paused.value };
  try {
    sourceIsOriginal = source.is_original;
    currentSource = source;
    resolution.value = qualityLabel(source);
    triedSources.add(qualitySignature(source));
    await openVideo(source, resume.position);
    if (resume.speed !== 1) await video.control("speed", resume.speed);
    if (resume.paused) await video.control("pause");
    loading.value = false;
    showControls();
  } catch (e) {
    loading.value = false;
    showToast(`画质切换失败：${e}`, true);
  }
}

function showControls() {
  controlsVisible.value = true;
  if (hideTimer) clearTimeout(hideTimer);
  hideTimer = setTimeout(() => {
    if (!paused.value && !speedMenuOpen.value && !qualityMenuOpen.value) controlsVisible.value = false;
  }, 4000);
}

async function togglePause() {
  await video.control("toggle");
  showControls();
}

async function seekRelative(delta: number) {
  await video.control("seek_rel", delta);
  showControls();
}

async function seekTo(clientX: number, el: HTMLElement) {
  const rect = el.getBoundingClientRect();
  const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
  if (duration.value > 0) {
    await video.control("seek", ratio * duration.value);
    position.value = ratio * duration.value;
  }
  showControls();
}

async function changeSpeed(s: number) {
  speed.value = s;
  speedMenuOpen.value = false;
  await video.control("speed", s);
  showControls();
}

async function changeVolume(delta: number) {
  const target = Math.min(130, Math.max(0, volume.value + delta));
  await video.control("volume", target);
  showControls();
}

async function toggleFullscreen() {
  if (platform !== "windows") return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const win = getCurrentWindow();
  const full = await win.isFullscreen();
  await win.setFullscreen(!full);
  setTimeout(syncRect, 120);
}

async function closePlayer() {
  await saveProgress(true);
  onVideoEvent(null);
  await video.close();
  if (hideTimer) clearTimeout(hideTimer);
  goBack();
}

/** 播放页键盘 / 遥控器处理（捕获阶段优先于焦点导航） */
function onKeyDown(e: KeyboardEvent) {
  showControls();
  const tag = (e.target as HTMLElement)?.tagName;
  if (tag === "INPUT") return;

  if (e.key === " ") {
    e.preventDefault();
    e.stopPropagation();
    togglePause();
    return;
  }
  // 控制条隐藏时，方向键直接控制播放
  if (!controlsVisible.value || !document.body.classList.contains("focus-mode")) {
    switch (e.key) {
      case "ArrowLeft":
        e.preventDefault();
        e.stopPropagation();
        seekRelative(-10);
        return;
      case "ArrowRight":
        e.preventDefault();
        e.stopPropagation();
        seekRelative(10);
        return;
      case "ArrowUp":
        e.preventDefault();
        e.stopPropagation();
        changeVolume(5);
        return;
      case "ArrowDown":
        e.preventDefault();
        e.stopPropagation();
        changeVolume(-5);
        return;
      case "Enter":
        e.preventDefault();
        e.stopPropagation();
        togglePause();
        return;
    }
  }
}

let resizeObserver: ResizeObserver | null = null;

watch(controlsVisible, () => {
  // 控制条显隐改变视频区域尺寸
  setTimeout(syncRect, 60);
});

onMounted(async () => {
  if (!session.value) {
    goBack();
    return;
  }
  currentFid = session.value.fid;
  window.addEventListener("keydown", onKeyDown, true);
  resizeObserver = new ResizeObserver(() => syncRect());
  if (videoArea.value) resizeObserver.observe(videoArea.value);

  try {
    episodes.value = await core<Episode[]>("library.episodes", { album_id: session.value.albumId });
  } catch {
    /* 单集播放不依赖剧集列表 */
  }
  await startPlayback();
});

onUnmounted(async () => {
  window.removeEventListener("keydown", onKeyDown, true);
  resizeObserver?.disconnect();
  await saveProgress(true);
  onVideoEvent(null);
  await video.close();
  if (hideTimer) clearTimeout(hideTimer);
});
</script>

<template>
  <div class="player-page" @mousemove="showControls">
    <!-- 顶部拖拽条：位于视频矩形之外的空带，用于拖动无边框窗口 -->
    <div class="drag-strip" data-tauri-drag-region title="拖动窗口"></div>
    <div ref="videoArea" class="video-area" :class="{ expanded: !controlsVisible }" @click="togglePause">
      <div v-if="loading" class="video-loading">
        <div class="spinner"></div>
        <p>正在获取播放地址…</p>
      </div>
    </div>

    <Transition name="fade">
      <div v-if="controlsVisible" class="controls" :class="{ 'glass-card': true }">
        <div class="top-row">
          <button class="ctrl-btn" data-focusable @click="closePlayer" title="返回">
            <svg viewBox="0 0 24 24" width="20" height="20"><path fill="currentColor" d="M20 11H7.8l5.6-5.6L12 4l-8 8 8 8 1.4-1.4L7.8 13H20v-2z"/></svg>
          </button>
          <div class="title-block">
            <h3>{{ session?.albumTitle }}</h3>
            <span>{{ session?.episodeTitle }}</span>
          </div>
          <div class="quality-wrap">
            <button class="ctrl-btn text-btn" data-focusable @click="qualityMenuOpen = !qualityMenuOpen" title="切换画质">
              {{ resolution || "画质" }}
            </button>
            <Transition name="fade">
              <div v-if="qualityMenuOpen" class="quality-menu glass-card">
                <button
                  v-for="(s, i) in qualitySources"
                  :key="qualitySignature(s) + '-' + i"
                  data-focusable
                  :class="{ active: isCurrentQuality(s) }"
                  @click="changeQuality(s)"
                >
                  {{ qualityLabel(s) }}
                </button>
              </div>
            </Transition>
          </div>
        </div>

        <div class="seek-row">
          <span class="time">{{ formatTime(position) }}</span>
          <div
            class="seek-bar"
            data-focusable
            @click="(e) => seekTo(e.clientX, e.currentTarget as HTMLElement)"
          >
            <div class="seek-track">
              <div class="seek-fill" :style="{ width: progressPercent + '%' }"></div>
              <div class="seek-thumb" :style="{ left: progressPercent + '%' }"></div>
            </div>
          </div>
          <span class="time">{{ formatTime(duration) }}</span>
        </div>

        <div class="button-row">
          <button class="ctrl-btn" data-focusable @click="togglePause" :title="paused ? '播放' : '暂停'">
            <svg v-if="paused" viewBox="0 0 24 24" width="24" height="24"><path fill="currentColor" d="M8 5v14l11-7z"/></svg>
            <svg v-else viewBox="0 0 24 24" width="24" height="24"><path fill="currentColor" d="M6 5h4v14H6zm8 0h4v14h-4z"/></svg>
          </button>
          <button class="ctrl-btn" data-focusable @click="seekRelative(-10)" title="快退 10 秒">
            <svg viewBox="0 0 24 24" width="22" height="22"><path fill="currentColor" d="M12 5V1L7 6l5 5V7a6 6 0 1 1-6 6H4a8 8 0 1 0 8-8z"/><text x="8" y="17" font-size="8" fill="currentColor">10</text></svg>
          </button>
          <button class="ctrl-btn" data-focusable @click="seekRelative(10)" title="快进 10 秒">
            <svg viewBox="0 0 24 24" width="22" height="22"><path fill="currentColor" d="M12 5V1l5 5-5 5V7a6 6 0 1 0 6 6h2a8 8 0 1 1-8-8z"/><text x="8" y="17" font-size="8" fill="currentColor">10</text></svg>
          </button>

          <div class="speed-wrap">
            <button class="ctrl-btn text-btn" data-focusable @click="speedMenuOpen = !speedMenuOpen" title="倍速">
              {{ speed }}x
            </button>
            <Transition name="fade">
              <div v-if="speedMenuOpen" class="speed-menu glass-card">
                <button
                  v-for="s in SPEEDS"
                  :key="s"
                  data-focusable
                  :class="{ active: s === speed }"
                  @click="changeSpeed(s)"
                >
                  {{ s }}x
                </button>
              </div>
            </Transition>
          </div>

          <div class="volume-group">
            <button class="ctrl-btn" data-focusable @click="changeVolume(-5)" title="音量-">
              <svg viewBox="0 0 24 24" width="20" height="20"><path fill="currentColor" d="M3 9v6h4l5 5V4L7 9H3zm13.5 3a4.5 4.5 0 0 0-2.5-4v8a4.5 4.5 0 0 0 2.5-4z"/></svg>
            </button>
            <div class="volume-bar" @click="(e) => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); video.control('volume', Math.round(((e.clientX - r.left) / r.width) * 130)); }">
              <div class="volume-fill" :style="{ width: Math.min(100, (volume / 130) * 100) + '%' }"></div>
            </div>
            <button class="ctrl-btn" data-focusable @click="changeVolume(5)" title="音量+">
              <svg viewBox="0 0 24 24" width="20" height="20"><path fill="currentColor" d="M3 9v6h4l5 5V4L7 9H3zm13.5 3a4.5 4.5 0 0 0-2.5-4v8a4.5 4.5 0 0 0 2.5-4zM14 3.2v2.1a7 7 0 0 1 0 13.4v2.1a9 9 0 0 0 0-17.6z"/></svg>
            </button>
          </div>

          <div class="spacer"></div>

          <button v-if="nextEpisode" class="ctrl-btn text-btn" data-focusable @click="playEpisode(nextEpisode)" title="下一集">
            下一集
            <svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M6 18l8.5-6L6 6v12zM16 6h2v12h-2z"/></svg>
          </button>
          <button v-if="platform === 'windows'" class="ctrl-btn" data-focusable @click="toggleFullscreen" title="全屏">
            <svg viewBox="0 0 24 24" width="20" height="20"><path fill="currentColor" d="M7 14H5v5h5v-2H7v-3zm-2-4h2V7h3V5H5v5zm12 7h-3v2h5v-5h-2v3zM14 5v2h3v3h2V5h-5z"/></svg>
          </button>
        </div>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.player-page {
  height: 100%;
  display: flex;
  flex-direction: column;
  background: #000;
  position: relative;
}

.video-area {
  flex: 1;
  min-height: 0;
  position: relative;
  /* 顶部留出拖拽条空带，保证 mpv 原生矩形不覆盖拖拽区域 */
  margin-top: 28px;
}

.drag-strip {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  height: 28px;
  z-index: 30;
  cursor: grab;
  transition: background 0.15s;
}

.drag-strip:hover {
  background: rgba(255, 255, 255, 0.08);
}

.video-loading {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 16px;
  color: #cbd5e1;
  background: #000;
}

.controls {
  margin: 12px 16px 16px;
  padding: 14px 20px 16px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  flex-shrink: 0;
}

.top-row {
  display: flex;
  align-items: center;
  gap: 14px;
}

.title-block {
  flex: 1;
  min-width: 0;
}

.title-block h3 {
  font-size: 15px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.title-block span {
  font-size: 12px;
  color: var(--text-secondary);
}

.seek-row {
  display: flex;
  align-items: center;
  gap: 14px;
}

.time {
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  color: var(--text-secondary);
  min-width: 52px;
  text-align: center;
}

.seek-bar {
  flex: 1;
  padding: 10px 0;
  cursor: pointer;
}

.seek-track {
  position: relative;
  height: 5px;
  border-radius: 4px;
  background: var(--progress-track);
}

.seek-fill {
  height: 100%;
  border-radius: 4px;
  background: var(--accent);
}

.seek-thumb {
  position: absolute;
  top: 50%;
  width: 13px;
  height: 13px;
  border-radius: 50%;
  background: var(--accent);
  transform: translate(-50%, -50%);
  box-shadow: 0 0 8px rgba(0, 0, 0, 0.4);
}

.button-row {
  display: flex;
  align-items: center;
  gap: 8px;
}

.ctrl-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  min-width: 40px;
  height: 40px;
  padding: 0 8px;
  border-radius: 10px;
  color: var(--text);
  transition: background 0.15s;
}

.ctrl-btn:hover {
  background: var(--card-hover);
}

.text-btn {
  font-size: 14px;
  font-weight: 600;
}

.speed-wrap {
  position: relative;
}

.speed-menu,
.quality-menu {
  position: absolute;
  left: 50%;
  transform: translateX(-50%);
  display: flex;
  flex-direction: column;
  padding: 6px;
  gap: 2px;
  z-index: 60;
}

.speed-menu {
  bottom: calc(100% + 10px);
}

.quality-menu {
  top: calc(100% + 10px);
  min-width: 96px;
}

.quality-wrap {
  position: relative;
  flex-shrink: 0;
}

.speed-menu button,
.quality-menu button {
  padding: 8px 20px;
  border-radius: 8px;
  font-size: 13px;
  color: var(--text);
  white-space: nowrap;
}

.speed-menu button:hover,
.speed-menu button.active,
.quality-menu button:hover,
.quality-menu button.active {
  background: var(--card-hover);
  color: var(--accent);
}

.volume-group {
  display: flex;
  align-items: center;
  gap: 4px;
}

.volume-bar {
  width: 90px;
  height: 5px;
  border-radius: 4px;
  background: var(--progress-track);
  cursor: pointer;
}

.volume-fill {
  height: 100%;
  border-radius: 4px;
  background: var(--accent);
}

.spacer {
  flex: 1;
}
</style>
