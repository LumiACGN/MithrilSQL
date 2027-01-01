<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import {
  autocompletion,
  closeBrackets,
  closeBracketsKeymap,
  completionKeymap,
  startCompletion,
  type CompletionContext,
  type CompletionResult,
} from '@codemirror/autocomplete';
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
} from '@codemirror/commands';
import { MySQL, PostgreSQL, StandardSQL, sql as sqlLang } from '@codemirror/lang-sql';
import {
  HighlightStyle,
  bracketMatching,
  indentOnInput,
  syntaxHighlighting,
} from '@codemirror/language';
import { highlightSelectionMatches, searchKeymap } from '@codemirror/search';
import { Compartment, EditorState, Prec, RangeSetBuilder } from '@codemirror/state';
import {
  EditorView,
  GutterMarker,
  drawSelection,
  gutter,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
  type ViewUpdate,
} from '@codemirror/view';
import { tags } from '@lezer/highlight';
import { ENGINE_META } from '@/types/connection';
import type { EngineType } from '@/types/ipc';
import type { ThemeMode } from '@/stores/ui';
import { querySchemaCompletions } from '@/composables/useSchemaIndex';
import { getStatementRange } from '@/utils/sqlStatement';

const props = defineProps<{
  tabId: string;
  modelValue: string;
  connectionId: string;
  database: string;
  engine: EngineType;
  theme: ThemeMode;
}>();

const emit = defineEmits<{
  'update:modelValue': [value: string];
  execute: [statementSql: string];
  explain: [statementSql: string];
  cursorChange: [pos: { line: number; col: number }];
}>();

const hostRef = ref<HTMLElement | null>(null);

// Keep CodeMirror view completely outside Vue's reactive proxy graph
let view: EditorView | null = null;
const dialectCompartment = new Compartment();
const themeCompartment = new Compartment();
let isSyncingFromProp = false;

class StatementMarker extends GutterMarker {
  constructor(private readonly isSelection: boolean) {
    super();
  }
  toDOM() {
    const el = document.createElement('div');
    el.className = this.isSelection
      ? 'cm-stmt-marker cm-stmt-marker-selection'
      : 'cm-stmt-marker';
    return el;
  }
}

const stmtMarker = new StatementMarker(false);
const selMarker = new StatementMarker(true);

const activeStatementGutter = gutter({
  class: 'cm-stmt-gutter',
  markers(v) {
    const builder = new RangeSetBuilder<GutterMarker>();
    const sel = v.state.selection.main;
    const range = getStatementRange(v.state.doc.toString(), sel.from, sel.to);
    if (!range) return builder.finish();
    const startLine = v.state.doc.lineAt(range.from).number;
    const endLine = v.state.doc.lineAt(Math.max(range.from, range.to)).number;
    const marker = range.isSelection ? selMarker : stmtMarker;
    for (let ln = startLine; ln <= endLine; ln++) {
      const line = v.state.doc.line(ln);
      builder.add(line.from, line.from, marker);
    }
    return builder.finish();
  },
  lineMarkerChange(update) {
    return update.docChanged || update.selectionSet;
  },
});

const mithrilHighlight = HighlightStyle.define([
  { tag: tags.keyword, color: 'var(--sql-kw)', fontWeight: '500' },
  { tag: tags.operatorKeyword, color: 'var(--sql-kw)', fontWeight: '500' },
  { tag: [tags.typeName, tags.standard(tags.typeName)], color: 'var(--sql-type)' },
  { tag: [tags.function(tags.variableName), tags.function(tags.name), tags.className], color: 'var(--sql-fn)' },
  { tag: tags.string, color: 'var(--sql-str)' },
  { tag: tags.special(tags.string), color: 'var(--sql-ident)' },
  { tag: tags.number, color: 'var(--sql-num)' },
  { tag: tags.bool, color: 'var(--sql-num)' },
  { tag: tags.null, color: 'var(--sql-kw)', fontStyle: 'italic' },
  { tag: [tags.comment, tags.lineComment, tags.blockComment], color: 'var(--sql-comment)', fontStyle: 'italic' },
  { tag: [tags.operator, tags.punctuation, tags.separator], color: 'var(--sql-op)' },
  { tag: [tags.variableName, tags.propertyName, tags.name], color: 'var(--sql-ident)' },
]);

function makeThemeExtension(mode: ThemeMode) {
  return EditorView.theme({}, { dark: mode !== 'light' });
}

function makeSqlExtension(engine: EngineType) {
  const dialectKind = ENGINE_META[engine].codemirrorDialect;
  return sqlLang({
    dialect: dialectKind === 'mysql' ? MySQL : dialectKind === 'postgres' ? PostgreSQL : StandardSQL,
    upperCaseKeywords: false,
  });
}

function localSchemaCompletionSource(context: CompletionContext): CompletionResult | null {
  const word = context.matchBefore(/[\w.$`]*/);
  if (!word) return null;
  if (word.from === word.to && !context.explicit) return null;

  const text = word.text;
  const dotIdx = text.lastIndexOf('.');
  const dotTarget = dotIdx >= 0 ? text.slice(0, dotIdx).split('.').pop() ?? null : null;
  const prefixFrom = dotIdx >= 0 ? word.from + dotIdx + 1 : word.from;

  const fullDoc = context.state.doc.toString();
  const stmtRange = getStatementRange(fullDoc, context.pos, context.pos);
  const statementSql = stmtRange?.text ?? fullDoc;
  const beforeCursor = fullDoc.slice(Math.max(0, context.pos - 120), word.from);

  const items = querySchemaCompletions({
    connectionId: props.connectionId,
    activeDatabase: props.database,
    engine: props.engine,
    statementSql,
    beforeCursor: beforeCursor + (dotIdx < 0 ? '' : text),
    dotTarget,
  });

  if (items.length === 0) return null;

  return {
    from: prefixFrom,
    options: items.map((it) => ({
      label: it.label,
      type: it.type,
      detail: it.detail,
      info: it.info,
      boost: it.boost,
    })),
    validFor: /^[\w$]*$/,
  };
}

function runCursorStatement() {
  if (!view) return false;
  const sel = view.state.selection.main;
  const range = getStatementRange(view.state.doc.toString(), sel.from, sel.to);
  emit('execute', range?.text ?? view.state.doc.toString());
  return true;
}

function explainCursorStatement() {
  if (!view) return false;
  const sel = view.state.selection.main;
  const range = getStatementRange(view.state.doc.toString(), sel.from, sel.to);
  emit('explain', range?.text ?? view.state.doc.toString());
  return true;
}

function createView(doc: string) {
  if (!hostRef.value) return;
  const state = EditorState.create({
    doc,
    extensions: [
      activeStatementGutter,
      lineNumbers(),
      highlightActiveLine(),
      highlightActiveLineGutter(),
      drawSelection(),
      bracketMatching(),
      closeBrackets(),
      indentOnInput(),
      highlightSelectionMatches(),
      history(),
      syntaxHighlighting(mithrilHighlight),
      themeCompartment.of(makeThemeExtension(props.theme)),
      dialectCompartment.of(makeSqlExtension(props.engine)),
      autocompletion({
        override: [localSchemaCompletionSource],
        activateOnTyping: true,
        maxRenderedOptions: 40,
      }),
      Prec.highest(
        keymap.of([
          {
            key: 'Mod-Enter',
            run: runCursorStatement,
          },
          {
            key: 'Mod-Shift-e',
            run: explainCursorStatement,
          },
          {
            key: 'Ctrl-Space',
            run: startCompletion,
          },
        ]),
      ),
      keymap.of([
        indentWithTab,
        ...closeBracketsKeymap,
        ...completionKeymap,
        ...searchKeymap,
        ...historyKeymap,
        ...defaultKeymap,
      ]),
      EditorView.updateListener.of((update: ViewUpdate) => {
        if (update.docChanged && !isSyncingFromProp) {
          emit('update:modelValue', update.state.doc.toString());
        }
        if (update.selectionSet || update.docChanged) {
          const head = update.state.selection.main.head;
          const line = update.state.doc.lineAt(head);
          emit('cursorChange', {
            line: line.number,
            col: head - line.from + 1,
          });
        }
      }),
    ],
  });

  view = new EditorView({ state, parent: hostRef.value });
}

onMounted(() => {
  createView(props.modelValue);
});

onBeforeUnmount(() => {
  view?.destroy();
  view = null;
});

watch(
  () => props.tabId,
  () => {
    if (!view) return;
    isSyncingFromProp = true;
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: props.modelValue },
      selection: { anchor: 0 },
    });
    isSyncingFromProp = false;
  },
);

watch(
  () => props.modelValue,
  (next) => {
    if (!view) return;
    if (view.state.doc.toString() === next) return;
    isSyncingFromProp = true;
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: next },
    });
    isSyncingFromProp = false;
  },
);

watch(
  () => props.engine,
  (next) => {
    view?.dispatch({
      effects: dialectCompartment.reconfigure(makeSqlExtension(next)),
    });
  },
);

watch(
  () => props.theme,
  (next) => {
    view?.dispatch({
      effects: themeCompartment.reconfigure(makeThemeExtension(next)),
    });
  },
);

defineExpose({
  triggerRun: runCursorStatement,
  triggerExplain: explainCursorStatement,
  focus: () => view?.focus(),
  insertText: (text: string) => {
    if (!view) return;
    const sel = view.state.selection.main;
    view.dispatch({
      changes: { from: sel.from, to: sel.to, insert: text },
      selection: { anchor: sel.from + text.length },
    });
    view.focus();
  },
});
</script>

<template>
  <div ref="hostRef" class="mithril-cm-host"></div>
</template>
