<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { core, coverUrl } from "../bridge";
import { goBack, openImage, store } from "../store";

const failed = ref(false);
const loading = ref(false);
const zoom = ref(1);
const current = computed(() => store.currentImage);
/** 本地缓存路径复用 coverUrl 的 URL 转换（Windows 走 convertFileSrc，TV 走 file://） */
const src = computed(() => (current.value ? coverUrl(current.value.localPath) : ""));
const name = computed(() => current.value?.item.name ?? "");
const index = computed(() => {
  if (!current.value) return -1;
  return store.images.findIndex((i) => i.fid === current.value!.item.fid);
});
const hasPrev = computed(() => index.value > 0);
const hasNext = computed(() => index.value >= 0 && index.value < store.images.length - 1);

function onError() {
  failed.value = true;
  loading.value = false;
}

function resetZoom() {
  zoom.value = 1;
}

function zoomIn() {
  zoom.value = Math.min(8, Math.round(zoom.value * 1.25 * 100) / 100);
}

function zoomOut() {
  zoom.value = Math.max(0.2, Math.round((zoom.value / 1.25) * 100) / 100);
}

function onWheel(e: WheelEvent) {
  e.preventDefault();
  if (e.deltaY < 0) zoomIn();
  else zoomOut();
}

async function step(delta: number) {
  if (loading.value) return;
  const target = index.value + delta;
  if (target < 0 || target >= store.images.length) return;
  loading.value = true;
  await openImage(store.images[target]);
  loading.value = false;
}

/** 预取相邻图片的本地缓存，切换上一张/下一张更流畅 */
function prefetch(delta: number) {
  const target = index.value + delta;
  if (target < 0 || target >= store.images.length) return;
  const fid = store.images[target].fid;
  void core<{ local_path: string }>("image.open", { fid }).catch(() => {});
}

/** Esc / 返回键退出查看器；方向键切换；+/- 缩放；0 复位 */
function onKeyDown(e: KeyboardEvent) {
  if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    goBack();
  } else if (e.key === "ArrowLeft") {
    e.preventDefault();
    void step(-1);
  } else if (e.key === "ArrowRight") {
    e.preventDefault();
    void step(1);
  } else if (e.key === "+" || e.key === "=") {
    e.preventDefault();
    zoomIn();
  } else if (e.key === "-") {
    e.preventDefault();
    zoomOut();
  } else if (e.key === "0") {
    e.preventDefault();
    resetZoom();
  }
}

watch(src, () => {
  failed.value = false;
  resetZoom();
  prefetch(1);
  prefetch(-1);
});

onMounted(() => {
  if (!current.value) {
    goBack();
    return;
  }
  window.addEventListener("keydown", onKeyDown, true);
});

onUnmounted(() => {
  window.removeEventListener("keydown", onKeyDown, true);
});
</script>

<template>
  <div class="viewer-page" @wheel="onWheel" @dblclick="resetZoom">
    <button class="back-btn" data-focusable @click="goBack" title="返回">
      <svg viewBox="0 0 24 24" width="20" height="20"><path fill="currentColor" d="M20 11H7.8l5.6-5.6L12 4l-8 8 8 8 1.4-1.4L7.8 13H20v-2z"/></svg>
      返回
    </button>

    <div class="toolbar">
      <span class="pos">{{ index >= 0 ? `${index + 1} / ${store.images.length}` : "" }}</span>
      <div class="zoom-group">
        <button data-focusable title="缩小（-）" @click="zoomOut">
          <svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M19 13H5v-2h14v2z"/></svg>
        </button>
        <span class="zoom-value">{{ Math.round(zoom * 100) }}%</span>
        <button data-focusable title="放大（+）" @click="zoomIn">
          <svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M19 13h-6v6h-2v-6H5v-2h6V5h2v6h6v2z"/></svg>
        </button>
        <button data-focusable title="复位（0）" @click="resetZoom">1:1</button>
      </div>
    </div>

    <button v-if="hasPrev" class="nav-btn prev" data-focusable title="上一张（←）" @click="step(-1)">
      <svg viewBox="0 0 24 24" width="26" height="26"><path fill="currentColor" d="M15.4 7.4 14 6l-6 6 6 6 1.4-1.4L10.8 12z"/></svg>
    </button>
    <button v-if="hasNext" class="nav-btn next" data-focusable title="下一张（→）" @click="step(1)">
      <svg viewBox="0 0 24 24" width="26" height="26"><path fill="currentColor" d="M8.6 16.6 10 18l6-6-6-6-1.4 1.4 4.6 4.6z"/></svg>
    </button>

    <div v-if="src && !failed" class="image-stage">
      <div v-if="loading" class="loading-spinner"></div>
      <img
        :src="src"
        :alt="name"
        :style="{ transform: `scale(${zoom})` }"
        @error="onError"
        @load="loading = false"
      />
      <p class="image-name" :title="name">{{ name }}</p>
    </div>
    <div v-else class="image-error">
      <p>{{ failed ? `图片加载失败：${name}` : "没有正在查看的图片" }}</p>
    </div>

    <p class="tips">滚轮 / +－ 缩放 · 双击复位 · ← → 切换 · Esc 返回</p>
  </div>
</template>

<style scoped>
.viewer-page {
  height: 100%;
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  background: #000;
  overflow: hidden;
}

.back-btn {
  position: absolute;
  top: 16px;
  left: 20px;
  z-index: 20;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 8px 14px;
  border-radius: 10px;
  font-size: 14px;
  color: var(--text);
  background: rgba(255, 255, 255, 0.08);
  backdrop-filter: blur(8px);
  transition: background 0.15s;
}

.back-btn:hover {
  background: rgba(255, 255, 255, 0.18);
}

.toolbar {
  position: absolute;
  top: 16px;
  right: 20px;
  z-index: 20;
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 6px 12px;
  border-radius: 10px;
  background: rgba(255, 255, 255, 0.08);
  backdrop-filter: blur(8px);
  font-size: 13px;
  color: var(--text-secondary);
}

.pos {
  min-width: 64px;
  text-align: right;
}

.zoom-group {
  display: flex;
  align-items: center;
  gap: 6px;
}

.zoom-group button {
  min-width: 30px;
  height: 28px;
  padding: 0 8px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: 8px;
  font-size: 12px;
  color: var(--text);
}

.zoom-group button:hover {
  background: rgba(255, 255, 255, 0.14);
}

.zoom-value {
  min-width: 44px;
  text-align: center;
}

.nav-btn {
  position: absolute;
  top: 50%;
  transform: translateY(-50%);
  z-index: 20;
  width: 46px;
  height: 46px;
  border-radius: 50%;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--text);
  background: rgba(255, 255, 255, 0.08);
  backdrop-filter: blur(8px);
  transition: background 0.15s;
}

.nav-btn:hover {
  background: rgba(255, 255, 255, 0.2);
}

.nav-btn.prev {
  left: 18px;
}

.nav-btn.next {
  right: 18px;
}

.image-stage {
  max-width: 100%;
  max-height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  padding: 24px;
}

.image-stage img {
  max-width: 100%;
  max-height: calc(100vh - 120px);
  object-fit: contain;
  border-radius: 6px;
  transform-origin: center center;
  transition: transform 0.12s ease-out;
}

.loading-spinner {
  position: absolute;
  width: 30px;
  height: 30px;
  border-radius: 50%;
  border: 3px solid rgba(255, 255, 255, 0.25);
  border-top-color: var(--accent);
  animation: spin 0.9s linear infinite;
}

.image-name {
  font-size: 13px;
  color: var(--text-secondary);
  max-width: 80vw;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.image-error {
  color: var(--text-secondary);
  font-size: 14px;
}

.tips {
  position: absolute;
  bottom: 14px;
  left: 50%;
  transform: translateX(-50%);
  font-size: 12px;
  color: rgba(255, 255, 255, 0.45);
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
