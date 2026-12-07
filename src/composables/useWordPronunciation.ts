import { onBeforeUnmount, ref } from "vue";
import { api } from "../api";

export type WordAccent = "uk" | "us";

/** 英文单词真人发音播放：优先走后端音频代理，失败自动回退系统 TTS。 */
export function useWordPronunciation(stopOtherSpeech?: () => void) {
  const speakingAccent = ref<WordAccent | null>(null);
  const audioCache = new Map<string, string>();
  let currentAudio: HTMLAudioElement | null = null;
  let playSeq = 0;

  function stopPronunciation(): void {
    playSeq += 1;
    if (currentAudio) {
      currentAudio.pause();
      currentAudio.onended = null;
      currentAudio.onerror = null;
      currentAudio = null;
    }
    if (typeof window !== "undefined" && "speechSynthesis" in window) {
      window.speechSynthesis.cancel();
    }
    speakingAccent.value = null;
  }

  function fallbackTts(word: string, accent: WordAccent, seq: number): void {
    if (typeof window === "undefined" || !("speechSynthesis" in window)) {
      if (seq === playSeq) speakingAccent.value = null;
      return;
    }
    try {
      window.speechSynthesis.cancel();
      const utterance = new SpeechSynthesisUtterance(word);
      utterance.lang = accent === "uk" ? "en-GB" : "en-US";
      utterance.onend = () => {
        if (seq === playSeq) speakingAccent.value = null;
      };
      utterance.onerror = () => {
        if (seq === playSeq) speakingAccent.value = null;
      };
      window.speechSynthesis.speak(utterance);
    } catch {
      if (seq === playSeq) speakingAccent.value = null;
    }
  }

  async function playWord(word: string, accent: WordAccent): Promise<void> {
    const clean = word.trim();
    if (!clean) return;

    if (speakingAccent.value === accent) {
      stopPronunciation();
      return;
    }

    stopOtherSpeech?.();
    stopPronunciation();

    const seq = ++playSeq;
    speakingAccent.value = accent;

    const cacheKey = `${accent}:${clean.toLowerCase()}`;
    try {
      let dataUrl = audioCache.get(cacheKey);
      if (!dataUrl) {
        dataUrl = await api.translateWordAudio(clean, accent);
        if (audioCache.size >= 64) {
          const oldest = audioCache.keys().next().value;
          if (oldest) audioCache.delete(oldest);
        }
        audioCache.set(cacheKey, dataUrl);
      }
      if (seq !== playSeq) return;

      const audio = new Audio(dataUrl);
      currentAudio = audio;
      audio.onended = () => {
        if (seq === playSeq) {
          currentAudio = null;
          speakingAccent.value = null;
        }
      };
      audio.onerror = () => {
        if (seq === playSeq) {
          currentAudio = null;
          fallbackTts(clean, accent, seq);
        }
      };
      await audio.play();
    } catch {
      if (seq === playSeq) {
        currentAudio = null;
        fallbackTts(clean, accent, seq);
      }
    }
  }

  onBeforeUnmount(() => {
    stopPronunciation();
  });

  return {
    speakingAccent,
    playWord,
    stopPronunciation,
  };
}
