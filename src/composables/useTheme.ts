import { onMounted } from 'vue';
import { storeToRefs } from 'pinia';
import { useUiStore } from '@/stores/ui';

export function useTheme() {
  const ui = useUiStore();
  const { theme, decorEnabled } = storeToRefs(ui);

  onMounted(() => {
    ui.applyTheme(ui.theme);
    ui.setDecorEnabled(ui.decorEnabled);
  });

  return {
    theme,
    decorEnabled,
    applyTheme: ui.applyTheme,
    cycleTheme: ui.cycleTheme,
    setDecorEnabled: ui.setDecorEnabled,
    toggleDecor: ui.toggleDecor,
  };
}
