<template>
  <div class="word-dict" :class="{ 'is-compact': compact }">
    <div class="dict-phonetics">
      <button
        type="button"
        class="dict-phonetic-btn"
        :class="{ 'is-speaking': speakingAccent === 'uk' }"
        title="点击播放英音"
        @click.stop="emit('speak', 'uk')"
      >
        <span class="dict-accent">英</span>
        <span v-if="dict.ukPhonetic" class="dict-ipa">/{{ dict.ukPhonetic }}/</span>
        <AppIcon name="volume" :size="16" />
      </button>

      <button
        type="button"
        class="dict-phonetic-btn"
        :class="{ 'is-speaking': speakingAccent === 'us' }"
        title="点击播放美音"
        @click.stop="emit('speak', 'us')"
      >
        <span class="dict-accent">美</span>
        <span v-if="dict.usPhonetic" class="dict-ipa">/{{ dict.usPhonetic }}/</span>
        <AppIcon name="volume" :size="16" />
      </button>
    </div>

    <ul v-if="dict.meanings.length" class="dict-meanings">
      <li v-for="(item, idx) in dict.meanings" :key="idx" class="dict-meaning-row">
        <span v-if="item.pos" class="dict-pos">{{ item.pos }}</span>
        <span class="dict-defs">{{ item.definitions.join("；") }}</span>
      </li>
    </ul>
  </div>
</template>

<script setup lang="ts">
import type { WordDictEntry } from "../../types";
import type { WordAccent } from "../../composables/useWordPronunciation";
import AppIcon from "../AppIcon.vue";

defineProps<{
  dict: WordDictEntry;
  compact?: boolean;
  speakingAccent?: WordAccent | null;
}>();

const emit = defineEmits<{
  (e: "speak", accent: WordAccent): void;
}>();
</script>

<style scoped>
.word-dict {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding-bottom: 10px;
  margin-bottom: 10px;
  border-bottom: 1px dashed var(--border);
}

.word-dict.is-compact {
  gap: 6px;
  padding-bottom: 8px;
  margin-bottom: 8px;
}

.dict-phonetics {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.dict-phonetic-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 8px;
  border: 1px solid var(--border);
  border-radius: var(--r-pill);
  background: var(--surface-soft);
  color: var(--text-2);
  font-size: var(--fs-12);
  line-height: 1.4;
  cursor: pointer;
  transition: border-color 0.12s ease, background-color 0.12s ease, color 0.12s ease;
}

.dict-phonetic-btn:hover {
  border-color: var(--primary);
  color: var(--primary);
  background: var(--primary-soft);
}

.dict-phonetic-btn.is-speaking {
  border-color: var(--primary);
  background: var(--primary-soft);
  color: var(--primary);
}

.dict-accent {
  font-weight: 600;
  color: var(--muted);
}

.dict-phonetic-btn:hover .dict-accent,
.dict-phonetic-btn.is-speaking .dict-accent {
  color: var(--primary);
}

.dict-ipa {
  font-family: var(--font-mono);
  font-size: var(--fs-12);
}

.dict-meanings {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.dict-meaning-row {
  display: flex;
  align-items: baseline;
  gap: 6px;
  font-size: var(--fs-13);
  line-height: 1.5;
  color: var(--text);
}

.word-dict.is-compact .dict-meaning-row {
  font-size: var(--fs-12);
  line-height: 1.45;
}

.dict-pos {
  flex: none;
  padding: 0 5px;
  border-radius: 4px;
  background: var(--primary-soft);
  color: var(--primary);
  font-family: var(--font-mono);
  font-size: var(--fs-12);
  font-weight: 600;
}

.dict-defs {
  min-width: 0;
  word-break: break-word;
}
</style>
