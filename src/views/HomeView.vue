<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { core } from "../bridge";
import { loadImages, navigate, openAlbum, openImage, openPlayer, refreshLibrary, showToast, startScanPolling, store } from "../store";
import type { Album, RecentItem, ImageItem } from "../types";
import AlbumCard from "../components/AlbumCard.vue";
import RecentCard from "../components/RecentCard.vue";
import ImageThumb from "../components/ImageThumb.vue";

const albums = ref<Album[]>([]);
const recent = ref<RecentItem[]>([]);
const loading = ref(true);
const refreshMenuOpen = ref(false);
/** 首页媒体页签：默认展示视频 */
const activeTab = ref<"video" | "image">("video");
/** 图片视图模式：大缩略图 / 小缩略图 / 列表（本地记忆） */
const imageMode = ref<"large" | "small" | "list">(
  (localStorage.getItem("xcp-image-view") as "large" | "small" | "list") || "large",
);
/** 分批渲染：一次只挂载一部分图片卡片，滚动到底部自动追加，避免几千个 DOM 卡住页面 */
const IMAGE_BATCH = 240;
const visibleCount = ref(IMAGE_BATCH);
const moreSentinel = ref<HTMLElement | null>(null);
let moreObserver: IntersectionObserver | null = null;
let imagesLoaded = false;

const visibleImages = computed<ImageItem[]>(() => store.images.slice(0, visibleCount.value));

function setImageMode(mode: "large" | "small" | "list") {
  imageMode.value = mode;
  localStorage.setItem("xcp-image-view", mode);
}

function watchMoreImages() {
  moreObserver?.disconnect();
  if (!moreSentinel.value) return;
  moreObserver = new IntersectionObserver((entries) => {
    if (entries.some((e) => e.isIntersecting) && visibleCount.value < store.images.length) {
      visibleCount.value = Math.min(visibleCount.value + IMAGE_BATCH, store.images.length);
    }
  });
  moreObserver.observe(moreSentinel.value);
}

watch(() => activeTab.value === "image" && visibleCount.value < store.images.length, (needWatch) => {
  nextTick(() => {
    if (needWatch) watchMoreImages();
    else moreObserver?.disconnect();
  });
});

/** 切换到图片页签时按需加载图片列表 */
function switchTab(tab: "video" | "image") {
  activeTab.value = tab;
  if (tab === "image" && !imagesLoaded) {
    imagesLoaded = true;
    void loadImages();
  }
}

async function loadData() {
  try {
    const [a, r] = await Promise.all([
      core<Album[]>("library.albums"),
      core<RecentItem[]>("library.recent", { limit: 12 }),
    ]);
    albums.value = a;
    recent.value = r;
  } catch (e) {
    showToast(String(e), true);
  } finally {
    loading.value = false;
  }
}

function doRefresh(mode: "full" | "incremental") {
  refreshMenuOpen.value = false;
  refreshLibrary(mode, loadData);
}

function resume(item: RecentItem) {
  openPlayer({
    fid: item.fid,
    albumId: item.album_id,
    episodeTitle: item.episode_title,
    albumTitle: item.album_title,
  });
}

/** 文件大小格式化 */
function formatSize(bytes: number): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

onMounted(() => {
  loadData();
  startScanPolling(loadData);
});
</script>

<template>
  <div class="page">
    <header class="page-header">
      <div>
        <h2>我的媒体库</h2>
        <p class="hint">{{ albums.length }} 个专辑 · {{ store.scan.running ? store.scan.message : "夸克网盘" }}</p>
      </div>
      <div class="actions">
        <div v-if="store.scan.running" class="scan-badge">
          <div class="spinner small"></div>
          <span>扫描中 {{ store.scan.videos_found }}</span>
        </div>
        <div class="refresh-wrap">
          <button class="btn primary" data-focusable @click="refreshMenuOpen = !refreshMenuOpen">
            <svg viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="M17.65 6.35A8 8 0 1 0 19.7 14h-2.1a6 6 0 1 1-1.4-6.2L13 11h7V4l-2.35 2.35z"/></svg>
            刷新网盘
          </button>
          <Transition name="fade">
            <div v-if="refreshMenuOpen" class="refresh-menu glass-card">
              <button data-focusable @click="doRefresh('incremental')">
                <strong>增量刷新</strong><span>仅同步最近变更，速度快</span>
              </button>
              <button data-focusable @click="doRefresh('full')">
                <strong>全量刷新</strong><span>重新扫描并重建全部展示内容</span>
              </button>
            </div>
          </Transition>
        </div>
        <button class="btn" data-focusable @click="navigate('settings')">
          <svg viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="m9.25 22-.4-3.2c-.5-.15-1-.4-1.45-.7l-3.05 1.25-2.4-4.15L4.5 12.9a7.6 7.6 0 0 1 0-1.8L1.95 8.8l2.4-4.15L7.4 5.9c.45-.3.95-.55 1.45-.7l.4-3.2h5.5l.4 3.2c.5.15 1 .4 1.45.7l3.05-1.25 2.4 4.15-2.55 2.1c.05.6.05 1.2 0 1.8l2.55 2.1-2.4 4.15-3.05-1.25c-.45.3-.95.55-1.45.7l-.4 3.2h-5.5zM12 15.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7z"/></svg>
          设置
        </button>
      </div>
    </header>

    <div class="page-body">
      <div class="media-tabs">
        <button :class="{ active: activeTab === 'video' }" data-focusable @click="switchTab('video')">视频</button>
        <button :class="{ active: activeTab === 'image' }" data-focusable @click="switchTab('image')">图片</button>
      </div>

      <template v-if="activeTab === 'video'">
      <div v-if="store.scan.running && albums.length === 0" class="empty-hint">
        <div class="spinner"></div>
        <p>{{ store.scan.message || "正在扫描夸克网盘…" }}</p>
      </div>

      <template v-else>
        <section v-if="recent.length" class="recent-section">
          <div class="section-title">
            <h3>最近观看</h3>
            <button class="link-btn" data-focusable @click="navigate('recent')">查看全部 ›</button>
          </div>
          <div class="recent-row">
            <RecentCard v-for="item in recent" :key="item.fid" :item="item" @play="resume" />
          </div>
        </section>

        <section>
          <div class="section-title"><h3>全部专辑</h3></div>
          <div v-if="loading" class="empty-hint"><div class="spinner"></div></div>
          <div v-else-if="albums.length === 0" class="empty-hint">
            <svg viewBox="0 0 24 24" width="56" height="56"><path fill="currentColor" d="M4 6H2v14c0 1.1.9 2 2 2h14v-2H4V6zm16-4H8c-1.1 0-2 .9-2 2v12c0 1.1.9 2 2 2h12c1.1 0 2-.9 2-2V4c0-1.1-.9-2-2-2zm-8 12.5v-9l6 4.5-6 4.5z"/></svg>
            <p>媒体库还是空的，点击右上角「刷新网盘」检索夸克网盘中的视频</p>
            <button class="btn primary" data-focusable @click="doRefresh('full')">立即全量刷新</button>
          </div>
          <div v-else class="album-grid">
            <AlbumCard v-for="album in albums" :key="album.id" :album="album" @open="openAlbum" />
          </div>
        </section>
      </template>
      </template>

      <template v-else>
        <div class="image-toolbar">
          <div class="view-switch" role="group" aria-label="视图切换">
            <button
              :class="{ active: imageMode === 'large' }"
              data-focusable
              title="大缩略图"
              @click="setImageMode('large')"
            >
              <svg viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="M4 4h7v7H4zm9 0h7v7h-7zM4 13h7v7H4zm9 0h7v7h-7z"/></svg>
            </button>
            <button
              :class="{ active: imageMode === 'small' }"
              data-focusable
              title="小缩略图"
              @click="setImageMode('small')"
            >
              <svg viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="M3 3h4v4H3zm7 0h4v4h-4zm7 0h4v4h-4zM3 10h4v4H3zm7 0h4v4h-4zm7 0h4v4h-4zM3 17h4v4H3zm7 0h4v4h-4zm7 0h4v4h-4z"/></svg>
            </button>
            <button
              :class="{ active: imageMode === 'list' }"
              data-focusable
              title="列表"
              @click="setImageMode('list')"
            >
              <svg viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="M3 5h4v4H3zm0 5h4v4H3zm0 5h4v4H3zm6-10h12v4H9zm0 5h12v4H9zm0 5h12v4H9z"/></svg>
            </button>
          </div>
          <span class="image-count">{{ store.images.length }} 张</span>
        </div>

        <div v-if="store.images.length === 0" class="empty-hint">
          <svg viewBox="0 0 24 24" width="56" height="56"><path fill="currentColor" d="M21 19V5c0-1.1-.9-2-2-2H5c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h14c1.1 0 2-.9 2-2zM8.5 13.5l2.5 3 3.5-4.5 4.5 6H5l3.5-4.5z"/></svg>
          <p>暂无图片，刷新网盘后自动同步</p>
        </div>

        <div v-else-if="imageMode === 'large'" class="image-grid large">
          <div
            v-for="img in visibleImages"
            :key="img.fid"
            class="image-tile glass-card"
            data-focusable
            role="button"
            tabindex="0"
            :title="img.name"
            @click="openImage(img)"
            @keydown.enter.prevent="openImage(img)"
            @keydown.space.prevent="openImage(img)"
          >
            <div class="tile-thumb"><ImageThumb :fid="img.fid" :name="img.name" /></div>
            <div class="tile-name" :title="img.name">{{ img.name }}</div>
          </div>
        </div>

        <div v-else-if="imageMode === 'small'" class="image-grid small">
          <div
            v-for="img in visibleImages"
            :key="img.fid"
            class="image-tile glass-card"
            data-focusable
            role="button"
            tabindex="0"
            :title="img.name"
            @click="openImage(img)"
            @keydown.enter.prevent="openImage(img)"
            @keydown.space.prevent="openImage(img)"
          >
            <div class="tile-thumb"><ImageThumb :fid="img.fid" :name="img.name" /></div>
          </div>
        </div>

        <div v-else class="image-grid">
          <div
            v-for="img in visibleImages"
            :key="img.fid"
            class="image-card glass-card"
            data-focusable
            role="button"
            tabindex="0"
            :title="img.name"
            @click="openImage(img)"
            @keydown.enter.prevent="openImage(img)"
            @keydown.space.prevent="openImage(img)"
          >
            <div class="image-icon">
              <svg viewBox="0 0 24 24" width="26" height="26"><path fill="currentColor" d="M21 19V5c0-1.1-.9-2-2-2H5c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h14c1.1 0 2-.9 2-2zM8.5 13.5l2.5 3 3.5-4.5 4.5 6H5l3.5-4.5z"/></svg>
            </div>
            <div class="image-meta">
              <h4>{{ img.name }}</h4>
              <span>{{ formatSize(img.size) }}</span>
            </div>
          </div>
        </div>

        <div
          v-if="visibleCount < store.images.length"
          ref="moreSentinel"
          class="image-more-sentinel"
        >
          <span>加载更多图片…</span>
        </div>
      </template>
    </div>
  </div>
</template>

<style scoped>
.page {
  height: 100%;
  display: flex;
  flex-direction: column;
  padding: 0 28px 0;
}

.page-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 14px 0 20px;
  flex-shrink: 0;
}

h2 {
  font-size: 22px;
  letter-spacing: 1px;
}

.hint {
  margin-top: 6px;
  font-size: 12px;
  color: var(--text-faint);
}

.actions {
  display: flex;
  align-items: center;
  gap: 12px;
}

.scan-badge {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--accent);
  font-size: 13px;
}

.spinner.small {
  width: 16px;
  height: 16px;
  border-width: 2px;
}

.refresh-wrap {
  position: relative;
}

.refresh-menu {
  position: absolute;
  right: 0;
  top: calc(100% + 8px);
  width: 260px;
  padding: 8px;
  z-index: 50;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.refresh-menu button {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 4px;
  padding: 12px 14px;
  border-radius: 12px;
  text-align: left;
  color: var(--text);
}

.refresh-menu button:hover {
  background: var(--card-hover);
}

.refresh-menu span {
  font-size: 12px;
  color: var(--text-faint);
}

.page-body {
  flex: 1;
  overflow-y: auto;
  padding-bottom: 40px;
}

.media-tabs {
  display: flex;
  gap: 8px;
  margin: 4px 0 8px;
}

.media-tabs button {
  padding: 7px 22px;
  border-radius: 999px;
  font-size: 14px;
  color: var(--text-secondary);
  background: var(--card);
  transition: all 0.15s;
}

.media-tabs button:hover {
  color: var(--text);
  background: var(--card-hover);
}

.media-tabs button.active {
  color: var(--accent-text);
  background: linear-gradient(135deg, var(--accent), var(--accent-strong));
}

.image-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin: 4px 0 12px;
}

.image-count {
  font-size: 12px;
  color: var(--text-faint);
}

.image-more-sentinel {
  height: 48px;
  margin: 12px 0;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 13px;
  color: var(--text-faint);
}

.view-switch {
  display: inline-flex;
  gap: 4px;
  padding: 4px;
  border-radius: 10px;
  background: var(--card);
}

.view-switch button {
  width: 32px;
  height: 28px;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 8px;
  color: var(--text-secondary);
}

.view-switch button:hover {
  background: var(--card-hover);
  color: var(--text);
}

.view-switch button.active {
  background: linear-gradient(135deg, var(--accent), var(--accent-strong));
  color: var(--accent-text);
}

.image-grid.large {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
  gap: 16px;
  padding: 4px;
}

.image-grid.small {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
  gap: 10px;
  padding: 4px;
}

.image-tile {
  padding: 0;
  overflow: hidden;
  cursor: pointer;
  transition: transform 0.2s ease, background 0.2s ease;
}

.image-tile:hover {
  background: var(--card-hover);
  transform: translateY(-3px);
}

.tile-thumb {
  width: 100%;
  aspect-ratio: 1 / 1;
  overflow: hidden;
}

.tile-name {
  padding: 8px 10px;
  font-size: 12px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.image-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
  gap: 16px;
  padding: 4px;
}

.image-card {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 12px 14px;
  cursor: pointer;
  transition: transform 0.2s ease, background 0.2s ease;
}

.image-card:hover {
  background: var(--card-hover);
  transform: translateY(-3px);
}

.image-icon {
  width: 44px;
  height: 44px;
  border-radius: 10px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--accent);
  background: linear-gradient(135deg, var(--card), var(--card-hover));
}

.image-meta {
  min-width: 0;
}

.image-meta h4 {
  font-size: 13px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.image-meta span {
  font-size: 11px;
  color: var(--text-faint);
}

.section-title {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin: 18px 0 16px;
}

.section-title h3 {
  font-size: 17px;
}

.link-btn {
  color: var(--accent);
  font-size: 13px;
  padding: 4px 8px;
  border-radius: 8px;
}

.recent-row {
  display: grid;
  grid-auto-flow: column;
  grid-auto-columns: 240px;
  gap: 16px;
  overflow-x: auto;
  padding: 4px 4px 14px;
}

.album-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
  gap: 20px;
  padding: 4px;
}

body.tv-mode .album-grid {
  grid-template-columns: repeat(auto-fill, minmax(320px, 1fr));
}
</style>

