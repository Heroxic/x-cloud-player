<script setup lang="ts">
import { computed } from "vue";
import { coverUrl } from "../bridge";
import type { Album } from "../types";

const props = defineProps<{ album: Album }>();
const emit = defineEmits<{ open: [album: Album] }>();

const cover = computed(() => coverUrl(props.album.cover_path));
const seasonText = computed(() =>
  props.album.season && props.album.season > 1 ? `第${props.album.season}季` : "",
);
/** 数量文案按专辑类型区分：图片专辑（以 source_path 标记）显示"张"，视频显示"集" */
const countText = computed(() => {
  const album = props.album;
  if (album.source_path) return `${album.episode_count} 张`;
  return album.episode_count > 1 ? `${album.episode_count} 集` : "影片";
});
</script>

<template>
  <div
    class="album-card glass-card"
    data-focusable
    role="button"
    tabindex="0"
    @click="emit('open', album)"
    @keydown.enter.prevent="emit('open', album)"
    @keydown.space.prevent="emit('open', album)"
  >
    <div class="cover-wrap">
      <img v-if="cover" :src="cover" :alt="album.title" loading="lazy" />
      <div v-else class="cover-fallback">
        <span>{{ album.title.slice(0, 2) }}</span>
      </div>
      <span class="ep-count">{{ countText }}</span>
    </div>
    <div class="meta">
      <h3 :title="album.title">{{ album.title }}<span v-if="seasonText" class="season"> · {{ seasonText }}</span></h3>
      <p :title="album.summary">{{ album.summary }}</p>
    </div>
  </div>
</template>

<style scoped>
.album-card {
  overflow: hidden;
  cursor: pointer;
  transition: transform 0.2s ease, background 0.2s ease;
}

.album-card:hover {
  background: var(--card-hover);
  transform: translateY(-4px);
}

.cover-wrap {
  position: relative;
  aspect-ratio: 16 / 9;
  background: var(--bg);
  overflow: hidden;
}

.cover-wrap img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}

.cover-fallback {
  width: 100%;
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  background: linear-gradient(135deg, var(--card), var(--card-hover));
}

.cover-fallback span {
  font-size: 40px;
  font-weight: 700;
  color: var(--accent);
  opacity: 0.75;
  letter-spacing: 4px;
}

.ep-count {
  position: absolute;
  right: 10px;
  bottom: 10px;
  padding: 3px 10px;
  border-radius: 8px;
  font-size: 12px;
  background: rgba(0, 0, 0, 0.6);
  color: #fff;
  backdrop-filter: blur(6px);
}

.meta {
  padding: 14px 16px 16px;
}

.meta h3 {
  font-size: 15px;
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.season {
  color: var(--accent);
  font-size: 12px;
}

.meta p {
  margin-top: 6px;
  font-size: 12px;
  color: var(--text-faint);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
</style>
