<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { core, coverUrl } from "../bridge";
import { openImage, openPlayer, showToast, store } from "../store";
import type { Episode } from "../types";

const episodes = ref<Episode[]>([]);
const loading = ref(true);
const enriching = ref(false);

const album = computed(() => store.activeAlbum);
const cover = computed(() => coverUrl(album.value?.cover_path));

async function load() {
  if (!album.value) return;
  try {
    episodes.value = await core<Episode[]>("library.episodes", { album_id: album.value.id });
  } catch (e) {
    showToast(String(e), true);
  } finally {
    loading.value = false;
  }
}

function playEpisode(ep: Episode) {
  if (!album.value) return;
  openPlayer({
    fid: ep.fid,
    albumId: album.value.id,
    episodeTitle: ep.title,
    albumTitle: album.value.title,
  });
}

/** 条目点击按媒体类型分派：图片进查看器，视频进播放器 */
function openEpisode(ep: Episode) {
  if (ep.media_kind === "image") {
    void openImage({
      fid: ep.fid,
      name: ep.title || ep.file_name,
      dir_path: "",
      size: ep.size,
      modified_at: ep.updated_at,
    });
    return;
  }
  playEpisode(ep);
}

/** 视频条目（连播/继续观看只针对视频，media_kind 缺省视为视频） */
const videoEpisodes = computed(() => episodes.value.filter((e) => e.media_kind !== "image"));

/** 计数文案兼容"N 集 / N 张" */
const countTag = computed(() => {
  const imageCount = episodes.value.filter((e) => e.media_kind === "image").length;
  const videoCount = episodes.value.length - imageCount;
  const parts: string[] = [];
  if (videoCount > 0) parts.push(`${videoCount} 集`);
  if (imageCount > 0) parts.push(`${imageCount} 张`);
  if (parts.length > 0) return parts.join(" / ");
  const total = album.value?.episode_count ?? 0;
  return total > 1 ? `${total} 集` : "单视频影片";
});

/** 继续观看：定位到进度未完成的第一集（仅视频） */
function resumeAlbum() {
  const target =
    videoEpisodes.value.find((e) => e.position > 1 && e.duration - e.position > 10) ??
    videoEpisodes.value[0];
  if (target) playEpisode(target);
}

async function enrich() {
  if (!album.value) return;
  enriching.value = true;
  try {
    await core("settings.tmdb_enrich", { album_id: album.value.id });
    showToast("TMDB 刮削成功");
    const albums = await core<(typeof album.value)[]>("library.albums");
    const updated = albums.find((a) => a?.id === album.value?.id);
    if (updated) store.activeAlbum = updated;
  } catch (e) {
    showToast(`刮削失败：${e}`, true);
  } finally {
    enriching.value = false;
  }
}

function progressOf(ep: Episode): number {
  if (!ep.duration || !ep.position) return 0;
  return Math.min(100, (ep.position / ep.duration) * 100);
}

function coverOf(ep: Episode): string {
  return coverUrl(ep.cover_path);
}

onMounted(load);
</script>

<template>
  <div class="page" v-if="album">
    <div class="page-body">
      <section class="hero glass-card">
        <div class="hero-cover">
          <img v-if="cover" :src="cover" :alt="album.title" />
          <div v-else class="cover-fallback">{{ album.title.slice(0, 2) }}</div>
        </div>
        <div class="hero-meta">
          <h2>{{ album.title }}</h2>
          <div class="tags">
            <span class="tag" v-if="album.season && album.season > 1">第{{ album.season }}季</span>
            <span class="tag">{{ countTag }}</span>
            <span class="tag" v-if="album.tmdb_id">TMDB 已刮削</span>
          </div>
          <p class="summary">{{ album.summary }}</p>
          <div class="hero-actions">
            <button class="btn primary" data-focusable @click="resumeAlbum" :disabled="videoEpisodes.length === 0">
              <svg viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="M8 5v14l11-7z"/></svg>
              继续观看
            </button>
            <button
              v-if="store.settings.tmdb_enabled"
              class="btn"
              data-focusable
              @click="enrich"
              :disabled="enriching"
            >
              {{ enriching ? "刮削中…" : "TMDB 刮削" }}
            </button>
          </div>
        </div>
      </section>

      <section class="ep-section">
        <h3>剧集列表</h3>
        <div v-if="loading" class="empty-hint"><div class="spinner"></div></div>
        <div v-else class="ep-grid">
          <div
            v-for="ep in episodes"
            :key="ep.fid"
            class="ep-card glass-card"
            data-focusable
            role="button"
            tabindex="0"
            @click="openEpisode(ep)"
            @keydown.enter.prevent="openEpisode(ep)"
            @keydown.space.prevent="openEpisode(ep)"
          >
            <div class="ep-cover">
              <img v-if="coverOf(ep)" :src="coverOf(ep)" :alt="ep.title" loading="lazy" />
              <div v-else class="cover-fallback small">{{ ep.ep_index > 0 ? ep.ep_index : "▶" }}</div>
              <div v-if="progressOf(ep) > 0" class="ep-progress">
                <div class="fill" :style="{ width: progressOf(ep) + '%' }"></div>
              </div>
            </div>
            <div class="ep-meta">
              <h4>{{ ep.title }}</h4>
              <p :title="ep.summary">{{ ep.summary }}</p>
              <span v-if="ep.position > 1" class="resume-hint">
                看到 {{ Math.floor(ep.position / 60) }} 分钟
              </span>
            </div>
          </div>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.page {
  height: 100%;
  display: flex;
  flex-direction: column;
  padding: 0 28px;
}

.page-body {
  flex: 1;
  overflow-y: auto;
  padding: 10px 4px 40px;
}

.hero {
  display: flex;
  gap: 28px;
  padding: 26px;
}

.hero-cover {
  width: 300px;
  aspect-ratio: 16 / 9;
  border-radius: 14px;
  overflow: hidden;
  flex-shrink: 0;
  background: var(--bg);
}

.hero-cover img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.cover-fallback {
  width: 100%;
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 44px;
  font-weight: 700;
  color: var(--accent);
  background: linear-gradient(135deg, var(--card), var(--card-hover));
}

.cover-fallback.small {
  font-size: 26px;
}

.hero-meta {
  display: flex;
  flex-direction: column;
  gap: 14px;
  min-width: 0;
}

.hero-meta h2 {
  font-size: 26px;
}

.tags {
  display: flex;
  gap: 8px;
}

.summary {
  color: var(--text-secondary);
  font-size: 13px;
  line-height: 1.8;
  max-width: 720px;
  display: -webkit-box;
  -webkit-line-clamp: 4;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.hero-actions {
  display: flex;
  gap: 12px;
  margin-top: auto;
}

.ep-section h3 {
  margin: 26px 0 16px;
  font-size: 17px;
}

.ep-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
  gap: 18px;
}

.ep-card {
  overflow: hidden;
  cursor: pointer;
  transition: transform 0.2s;
}

.ep-card:hover {
  transform: translateY(-3px);
}

.ep-cover {
  position: relative;
  aspect-ratio: 16 / 9;
  background: var(--bg);
  overflow: hidden;
}

.ep-cover img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.ep-progress {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 4px;
  background: rgba(0, 0, 0, 0.45);
}

.ep-progress .fill {
  height: 100%;
  background: var(--accent);
}

.ep-meta {
  padding: 12px 14px 14px;
}

.ep-meta h4 {
  font-size: 14px;
}

.ep-meta p {
  margin-top: 5px;
  font-size: 12px;
  color: var(--text-faint);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.resume-hint {
  display: inline-block;
  margin-top: 6px;
  font-size: 11px;
  color: var(--accent);
}
</style>
