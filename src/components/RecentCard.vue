<script setup lang="ts">
import { computed } from "vue";
import { coverUrl } from "../bridge";
import type { RecentItem } from "../types";

const props = defineProps<{ item: RecentItem; removable?: boolean }>();
const emit = defineEmits<{ play: [item: RecentItem]; remove: [item: RecentItem] }>();

const cover = computed(() => coverUrl(props.item.cover_path));
const progress = computed(() => {
  if (!props.item.duration) return 0;
  return Math.min(100, (props.item.position / props.item.duration) * 100);
});

function formatTime(sec: number): string {
  const s = Math.max(0, Math.floor(sec));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  return h > 0
    ? `${h}:${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`
    : `${m}:${String(r).padStart(2, "0")}`;
}

const remainText = computed(() => {
  if (!props.item.duration) return "继续观看";
  const remain = Math.max(0, props.item.duration - props.item.position);
  return remain < 10 ? "重新观看" : `剩余 ${formatTime(remain)}`;
});
</script>

<template>
  <div
    class="recent-card glass-card"
    data-focusable
    role="button"
    tabindex="0"
    @click="emit('play', item)"
    @keydown.enter.prevent="emit('play', item)"
    @keydown.space.prevent="emit('play', item)"
  >
    <div class="cover-wrap">
      <img v-if="cover" :src="cover" :alt="item.album_title" loading="lazy" />
      <div v-else class="cover-fallback"><span>{{ item.album_title.slice(0, 2) || "视频" }}</span></div>
      <div class="play-mask">
        <svg viewBox="0 0 24 24" width="40" height="40"><path fill="currentColor" d="M8 5v14l11-7z"/></svg>
      </div>
      <div class="progress-track">
        <div class="progress-fill" :style="{ width: progress + '%' }"></div>
      </div>
      <button v-if="removable" class="remove-btn" title="从最近观看移除" @click.stop="emit('remove', item)">
        <svg viewBox="0 0 24 24" width="14" height="14"><path fill="currentColor" d="M19 6.4 17.6 5 12 10.6 6.4 5 5 6.4 10.6 12 5 17.6 6.4 19 12 13.4 17.6 19 19 17.6 13.4 12z"/></svg>
      </button>
    </div>
    <div class="meta">
      <h4 :title="item.album_title">{{ item.album_title }}</h4>
      <p>{{ item.episode_title }} · {{ remainText }}</p>
    </div>
  </div>
</template>

<style scoped>
.recent-card {
  overflow: hidden;
  cursor: pointer;
  transition: transform 0.2s ease;
}

.recent-card:hover {
  transform: translateY(-3px);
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
}

.cover-fallback {
  width: 100%;
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--accent);
  font-size: 28px;
  font-weight: 700;
}

.play-mask {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: #fff;
  background: rgba(0, 0, 0, 0.25);
  opacity: 0;
  transition: opacity 0.2s;
}

.recent-card:hover .play-mask,
.recent-card.focused .play-mask {
  opacity: 1;
}

.progress-track {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 4px;
  background: rgba(0, 0, 0, 0.45);
}

.progress-fill {
  height: 100%;
  background: var(--accent);
}

.remove-btn {
  position: absolute;
  top: 8px;
  right: 8px;
  width: 26px;
  height: 26px;
  border-radius: 8px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(0, 0, 0, 0.55);
  color: #fff;
}

.remove-btn:hover {
  background: var(--danger);
}

.meta {
  padding: 12px 14px 14px;
}

.meta h4 {
  font-size: 14px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.meta p {
  margin-top: 4px;
  font-size: 12px;
  color: var(--text-faint);
}
</style>
