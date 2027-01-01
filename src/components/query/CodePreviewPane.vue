<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { json as jsonLang } from '@codemirror/lang-json';
import { sql as sqlLang } from '@codemirror/lang-sql';
import { xml as xmlLang } from '@codemirror/lang-xml';
import {
  HighlightStyle,
  bracketMatching,
  foldGutter,
  foldKeymap,
  syntaxHighlighting,
} from '@codemirror/language';
import { highlightSelectionMatches, searchKeymap } from '@codemirror/search';
import { Compartment, EditorState, type Extension } from '@codemirror/state';
import { EditorView, drawSelection, keymap, lineNumbers } from '@codemirror/view';
import { tags } from '@lezer/highlight';
import type { PreviewLanguage } from '@/core/codecs/types';
import { useUiStore, type ThemeMode } from '@/stores/ui';

const props = withDefaults(
  defineProps<{
    modelValue: string;
    language?: PreviewLanguage;
    wrap?: boolean;
    showLineNumbers?: boolean;
  }>(),
  {
    language: 'text',
    wrap: true,
    showLineNumbers: true,
  },
);

const ui = useUiStore();
const hostRef = ref<HTMLElement | null>(null);

// Keep CodeMirror 6 view strictly outside Vue's reactive proxy graph
let view: EditorView | null = null;
const langCompartment = new Compartment();
const themeCompartment = new Compartment();
const wrapCompartment = new Compartment();
const gutterCompartment = new Compartment();

const previewHighlight = HighlightStyle.define([
  { tag: [tags.keyword, tags.operatorKeyword], color: 'var(--sql-kw)', fontWeight: '500' },
  { tag: [tags.propertyName, tags.attributeName], color: 'var(--sql-kw)' },
  { tag: [tags.typeName, tags.tagName], color: 'var(--sql-fn)' },
  { tag: [tags.string, tags.attributeValue], color: 'var(--sql-str)' },
  { tag: [tags.number, tags.bool], color: 'var(--sql-num)' },
  { tag: tags.null, color: 'var(--sql-kw)', fontStyle: 'italic' },
  { tag: [tags.comment, tags.lineComment, tags.blockComment], color: 'var(--sql-comment)', fontStyle: 'italic' },
  { tag: [tags.operator, tags.punctuation, tags.separator, tags.angleBracket], color: 'var(--sql-op)' },
  { tag: [tags.variableName, tags.name], color: 'var(--sql-ident)' },
]);

function makeLanguageExtension(lang: PreviewLanguage): Extension {
  switch (lang) {
    case 'json':
      return [jsonLang(), foldGutter({ openText: '▾', closedText: '▸' })];
    case 'xml':
      return [xmlLang(), foldGutter({ openText: '▾', closedText: '▸' })];
    case 'sql':
      return [sqlLang()];
    default:
      return [];
  }
}

function makeThemeExtension(mode: ThemeMode): Extension {
  return EditorView.theme({}, { dark: mode !== 'light' });
}

function makeGutterExtension(show: boolean): Extension {
  return show ? lineNumbers() : [];
}

function makeWrapExtension(enabled: boolean): Extension {
  return enabled ? EditorView.lineWrapping : [];
}

onMounted(() => {
  if (!hostRef.value) return;
  const state = EditorState.create({
    doc: props.modelValue,
    extensions: [
      EditorState.readOnly.of(true),
      EditorView.editable.of(false),
      drawSelection(),
      bracketMatching(),
      highlightSelectionMatches(),
      syntaxHighlighting(previewHighlight),
      gutterCompartment.of(makeGutterExtension(props.showLineNumbers)),
      langCompartment.of(makeLanguageExtension(props.language)),
      wrapCompartment.of(makeWrapExtension(props.wrap)),
      themeCompartment.of(makeThemeExtension(ui.theme)),
      keymap.of([...foldKeymap, ...searchKeymap]),
    ],
  });
  view = new EditorView({ state, parent: hostRef.value });
});

onBeforeUnmount(() => {
  // Always destroy CodeMirror 6 instance immediately for prompt GC
  view?.destroy();
  view = null;
});

watch(
  () => props.modelValue,
  (next) => {
    if (!view) return;
    if (view.state.doc.toString() === next) return;
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: next },
      selection: { anchor: 0 },
    });
  },
);

watch(
  () => props.language,
  (next) => {
    view?.dispatch({
      effects: langCompartment.reconfigure(makeLanguageExtension(next)),
    });
  },
);

watch(
  () => props.wrap,
  (next) => {
    view?.dispatch({
      effects: wrapCompartment.reconfigure(makeWrapExtension(next)),
    });
  },
);

watch(
  () => props.showLineNumbers,
  (next) => {
    view?.dispatch({
      effects: gutterCompartment.reconfigure(makeGutterExtension(next)),
    });
  },
);

watch(
  () => ui.theme,
  (next) => {
    view?.dispatch({
      effects: themeCompartment.reconfigure(makeThemeExtension(next)),
    });
  },
);
</script>

<template>
  <div ref="hostRef" class="mithril-cm-host mithril-cm-readonly"></div>
</template>
