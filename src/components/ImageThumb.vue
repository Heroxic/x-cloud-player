<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { core } from "../bridge";
import { coverUrl } from "../bridge";

const props = defineProps<{ fid: string; name?: string }>();

const src = ref("");
const failed = ref(false);
const root = ref<HTMLElement | null>(null);
let observer: IntersectionObserver | null = null;
let loaded = false;

async function load() {
  if (loaded) return;
  loaded = true;
  try {
    const data = await core<{ local_path: string }>("image.open", { fid: props.fid });
    src.value = coverUrl(data.local_path);
  } catch {
    failed.value = true;
  }
}

onMounted(() => {
  if (!root.value) return;
  observer = new IntersectionObserver(
    (entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        void load();
        observer?.disconnect();
      }
    },
    { rootMargin: "300px" },
  );
  observer.observe(root.value);
});

onUnmounted(() => {
  observer?.disconnect();
});
</script>

<template>
  <div ref="root" class="image-thumb">
    <img v-if="src" :src="src" :alt="name" loading="lazy" @error="failed = true" />
    <svg v-else-if="!failed" class="ph" viewBox="0 0 24 24" width="22" height="22">
      <path fill="currentColor" d="M21 19V5c0-1.1-.9-2-2-2H5c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h14c1.1 0 2-.9 2-2zM8.5 13.5l2.5 3 3.5-4.5 4.5 6H5l3.5-4.5z"/>
    </svg>
    <svg v-else class="ph warn" viewBox="0 0 24 24" width="22" height="22">
      <path fill="currentColor" d="M1 21h22L12 2 1 21zm12-3h-2v-2h2v2zm0-4h-2v-4h2v4z"/>
    </svg>
  </div>
</template>

<style scoped>
.image-thumb {
  width: 100%;
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  background: linear-gradient(135deg, var(--card), var(--card-hover));
}

.image-thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}

.ph {
  color: var(--accent);
  opacity: 0.7;
}

.ph.warn {
  color: #d08080;
}
</style>
