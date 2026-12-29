<script setup lang="ts">
import { computed, defineComponent, h, nextTick, onBeforeUnmount, onMounted, ref, watch, type PropType } from 'vue';

interface InlineToken {
  type: 'text' | 'strong' | 'code';
  text: string;
}

interface NoteBlock {
  kind: 'heading' | 'paragraph' | 'list';
  level?: number;
  tokens?: InlineToken[];
  items?: InlineToken[][];
}

const props = defineProps<{ body: string }>();

const InlineTokens = defineComponent({
  name: 'InlineTokens',
  props: { tokens: { type: Array as PropType<InlineToken[]>, required: true } },
  setup(tokenProps) {
    return () =>
      tokenProps.tokens.map((token, index) => {
        if (token.type === 'strong') return h('strong', { key: index }, token.text);
        if (token.type === 'code') return h('code', { key: index }, token.text);
        return token.text;
      });
  },
});

function parseInline(text: string): InlineToken[] {
  const tokens: InlineToken[] = [];
  const pattern = /`([^`]+)`|\*\*([^*]+)\*\*/g;
  let last = 0;
  let match: RegExpExecArray | null;
  while ((match = pattern.exec(text)) !== null) {
    if (match.index > last) tokens.push({ type: 'text', text: text.slice(last, match.index) });
    if (match[1] !== undefined) tokens.push({ type: 'code', text: match[1] });
    else tokens.push({ type: 'strong', text: match[2] ?? '' });
    last = pattern.lastIndex;
  }
  if (last < text.length) tokens.push({ type: 'text', text: text.slice(last) });
  return tokens.length ? tokens : [{ type: 'text', text }];
}

function parseNotes(raw: string): NoteBlock[] {
  const lines = raw.replace(/\r\n?/g, '\n').split('\n');
  const blocks: NoteBlock[] = [];
  let paragraph: string[] = [];
  let list: string[] = [];
  let skippedTitle = false;

  const flushParagraph = () => {
    if (!paragraph.length) return;
    blocks.push({ kind: 'paragraph', tokens: parseInline(paragraph.join(' ')) });
    paragraph = [];
  };
  const flushList = () => {
    if (!list.length) return;
    blocks.push({ kind: 'list', items: list.map(parseInline) });
    list = [];
  };

  for (const line of lines) {
    const trimmed = line.trim();
    if (!trimmed) {
      flushParagraph();
      flushList();
      continue;
    }
    const heading = /^(#{1,3})\s+(.*)$/.exec(trimmed);
    if (heading) {
      flushParagraph();
      flushList();
      const level = heading[1].length;
      const text = heading[2].trim();
      // 发布说明首行 H1 与卡片标题重复，直接省略。
      if (!skippedTitle && level === 1 && /^LightGuard\b/i.test(text)) {
        skippedTitle = true;
        continue;
      }
      blocks.push({ kind: 'heading', level, tokens: parseInline(text) });
      continue;
    }
    const bullet = /^[-*]\s+(.*)$/.exec(trimmed);
    if (bullet) {
      flushParagraph();
      list.push(bullet[1]);
      continue;
    }
    if (list.length) list[list.length - 1] = `${list[list.length - 1]} ${trimmed}`;
    else paragraph.push(trimmed);
  }
  flushParagraph();
  flushList();
  return blocks;
}

const blocks = computed(() => parseNotes(props.body));
const scrollEl = ref<HTMLElement | null>(null);
const atTop = ref(true);
const atEnd = ref(true);
let observer: ResizeObserver | null = null;

function updateScroll() {
  const element = scrollEl.value;
  if (!element) {
    atTop.value = true;
    atEnd.value = true;
    return;
  }
  atTop.value = element.scrollTop <= 2;
  atEnd.value = element.scrollHeight - element.scrollTop - element.clientHeight <= 2;
}

watch(blocks, async () => {
  await nextTick();
  updateScroll();
});

onMounted(() => {
  updateScroll();
  if (typeof ResizeObserver !== 'undefined' && scrollEl.value) {
    observer = new ResizeObserver(updateScroll);
    observer.observe(scrollEl.value);
  }
});

onBeforeUnmount(() => {
  observer?.disconnect();
  observer = null;
});
</script>

<template>
  <div class="release-notes">
    <div
      ref="scrollEl"
      class="update-panel__notes"
      tabindex="0"
      role="region"
      aria-label="更新说明"
      @scroll.passive="updateScroll"
    >
      <template v-for="(block, index) in blocks" :key="index">
        <h3
          v-if="block.kind === 'heading'"
          class="release-notes__heading"
          :class="`is-level-${block.level ?? 2}`"
        >
          <InlineTokens :tokens="block.tokens ?? []" />
        </h3>
        <ul v-else-if="block.kind === 'list'" class="release-notes__list">
          <li v-for="(item, itemIndex) in block.items ?? []" :key="itemIndex">
            <InlineTokens :tokens="item" />
          </li>
        </ul>
        <p v-else class="release-notes__paragraph">
          <InlineTokens :tokens="block.tokens ?? []" />
        </p>
      </template>
    </div>
    <span v-if="!atTop" class="release-notes__fade is-top" aria-hidden="true" />
    <span v-if="!atEnd" class="release-notes__fade is-bottom" aria-hidden="true" />
  </div>
</template>

<style scoped>
.release-notes {
  --notes-bg: var(--lg-bg-soft, var(--lg-surface-2));
  position: relative;
  min-width: 0;
  overflow: hidden;
  border: var(--lg-border-width) solid var(--lg-border);
  border-radius: var(--lg-radius-md);
  background: var(--notes-bg);
}

.update-panel__notes {
  max-height: 220px;
  padding: 10px 12px;
  overflow-y: auto;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-sm);
  line-height: 1.65;
  overscroll-behavior: contain;
}

.update-panel__notes:focus-visible {
  outline: 2px solid var(--lg-focus);
  outline-offset: -2px;
  border-radius: inherit;
}

.release-notes__paragraph {
  margin: 0 0 8px;
}

.release-notes__paragraph:last-child,
.release-notes__list:last-child {
  margin-bottom: 0;
}

.release-notes__heading {
  margin: 12px 0 6px;
  color: var(--lg-text);
  font-size: var(--lg-fs-sm);
  font-weight: 650;
  line-height: 1.5;
}

.release-notes__heading:first-child {
  margin-top: 0;
}

.release-notes__heading.is-level-1 {
  font-size: var(--lg-fs-body);
}

.release-notes__list {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin: 0 0 8px;
  padding: 0;
  list-style: none;
}

.release-notes__list li {
  position: relative;
  padding-left: 14px;
}

.release-notes__list li::before {
  position: absolute;
  top: 0.68em;
  left: 2px;
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: var(--lg-border-strong);
  content: '';
}

.release-notes :deep(strong) {
  color: var(--lg-text);
  font-weight: 600;
}

.release-notes :deep(code) {
  padding: 1px 5px;
  border-radius: 4px;
  background: var(--lg-bg-soft, var(--lg-surface-2));
  color: var(--lg-text);
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-label);
  word-break: break-word;
}

.release-notes__fade {
  position: absolute;
  right: 0;
  left: 0;
  height: 34px;
  pointer-events: none;
}

.release-notes__fade.is-top {
  top: 0;
  background: linear-gradient(to bottom, var(--notes-bg) 18%, transparent);
}

.release-notes__fade.is-bottom {
  bottom: 0;
  background: linear-gradient(to top, var(--notes-bg) 18%, transparent);
}
</style>
