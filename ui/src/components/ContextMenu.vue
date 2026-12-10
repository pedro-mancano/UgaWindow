<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue';
import { Clipboard, Copy, Scissors, TextSelect } from 'lucide-vue-next';
import { platform } from '../services/tauri';
import { useAppStore } from '../stores/appStore';

interface MenuAction {
  id: string;
  label: string;
  shortcut?: string;
  icon: typeof Copy;
  disabled?: boolean;
  run: () => Promise<void> | void;
}

const appStore = useAppStore();

const visible = ref(false);
const posX = ref(0);
const posY = ref(0);
const actions = ref<MenuAction[]>([]);

const menuStyle = computed(() => {
  const estWidth = 210;
  const estHeight = Math.max(44, actions.value.length * 34 + 12);
  const maxX = typeof window !== 'undefined' ? Math.max(8, window.innerWidth - estWidth - 8) : posX.value;
  const maxY = typeof window !== 'undefined' ? Math.max(8, window.innerHeight - estHeight - 8) : posY.value;
  return {
    left: `${Math.min(posX.value, maxX)}px`,
    top: `${Math.min(posY.value, maxY)}px`,
  };
});

function closeMenu() {
  visible.value = false;
  actions.value = [];
}

function isEditableInput(el: HTMLElement | null): el is HTMLInputElement | HTMLTextAreaElement {
  if (!el) return false;
  if (el instanceof HTMLTextAreaElement) {
    return !el.readOnly && !el.disabled;
  }
  if (el instanceof HTMLInputElement) {
    const type = (el.type || 'text').toLowerCase();
    const textTypes = ['text', 'search', 'url', 'email', 'password', 'tel'];
    return textTypes.includes(type) && !el.readOnly && !el.disabled;
  }
  return false;
}

async function safeCopy(text: string, label = 'Copiado') {
  try {
    await platform.copyClipboard(text);
    appStore.showToast(label);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

function dispatchInputUpdate(el: HTMLInputElement | HTMLTextAreaElement, nextVal: string, cursorPos: number) {
  el.value = nextVal;
  el.setSelectionRange(cursorPos, cursorPos);
  el.dispatchEvent(new Event('input', { bubbles: true }));
}

function onContextMenu(event: MouseEvent) {
  // Desabilita o menu de contexto nativo do WebView2 em toda a aplicação
  event.preventDefault();

  const target = event.target as HTMLElement | null;
  const menuItems: MenuAction[] = [];

  if (isEditableInput(target)) {
    const start = target.selectionStart ?? target.value.length;
    const end = target.selectionEnd ?? target.value.length;
    const selected = target.value.slice(start, end);
    const hasSelection = end > start;

    menuItems.push(
      {
        id: 'cut',
        label: 'Recortar',
        shortcut: 'Ctrl+X',
        icon: Scissors,
        disabled: !hasSelection,
        run: async () => {
          if (!hasSelection) return;
          await safeCopy(selected, 'Recortado');
          const next = target.value.slice(0, start) + target.value.slice(end);
          target.focus();
          dispatchInputUpdate(target, next, start);
        },
      },
      {
        id: 'copy',
        label: 'Copiar',
        shortcut: 'Ctrl+C',
        icon: Copy,
        disabled: !hasSelection,
        run: () => safeCopy(selected),
      },
      {
        id: 'paste',
        label: 'Colar',
        shortcut: 'Ctrl+V',
        icon: Clipboard,
        run: async () => {
          const clip = await platform.readClipboard();
          if (!clip) return;
          const next = target.value.slice(0, start) + clip + target.value.slice(end);
          const cursor = start + clip.length;
          target.focus();
          dispatchInputUpdate(target, next, cursor);
        },
      },
      {
        id: 'select-all',
        label: 'Selecionar tudo',
        shortcut: 'Ctrl+A',
        icon: TextSelect,
        disabled: target.value.length === 0,
        run: () => {
          target.focus();
          target.select();
        },
      },
    );
  } else {
    const selectionText = window.getSelection()?.toString() ?? '';
    if (selectionText.trim().length > 0) {
      menuItems.push({
        id: 'copy-selection',
        label: 'Copiar seleção',
        shortcut: 'Ctrl+C',
        icon: Copy,
        run: () => safeCopy(selectionText),
      });
    }

    const codeBlock = target?.closest<HTMLElement>('.uga-code-block');
    if (codeBlock) {
      const encoded = codeBlock.querySelector<HTMLButtonElement>('.uga-code-copy')?.dataset.code;
      const codeText = encoded
        ? decodeURIComponent(encoded)
        : (codeBlock.querySelector('pre')?.textContent ?? '');
      if (codeText.trim().length > 0) {
        menuItems.push({
          id: 'copy-code',
          label: 'Copiar bloco de código',
          icon: Copy,
          run: () => safeCopy(codeText, 'Código copiado'),
        });
      }
    } else {
      const preEl = target?.closest<HTMLElement>('pre');
      const preText = preEl?.textContent ?? '';
      if (preText.trim().length > 0) {
        menuItems.push({
          id: 'copy-pre',
          label: 'Copiar conteúdo',
          icon: Copy,
          run: () => safeCopy(preText),
        });
      }
    }

    const proseEl = target?.closest<HTMLElement>('.prose-agent');
    if (proseEl && proseEl.textContent?.trim()) {
      menuItems.push({
        id: 'select-block',
        label: 'Selecionar texto do bloco',
        icon: TextSelect,
        run: () => {
          const sel = window.getSelection();
          if (!sel) return;
          const range = document.createRange();
          range.selectNodeContents(proseEl);
          sel.removeAllRanges();
          sel.addRange(range);
        },
      });
    }
  }

  if (menuItems.length === 0) {
    closeMenu();
    return;
  }

  actions.value = menuItems;
  posX.value = event.clientX;
  posY.value = event.clientY;
  visible.value = true;
}

function onGlobalPointerDown(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  if (target?.closest('[data-uga-context-menu]')) return;
  closeMenu();
}

function onGlobalKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape' && visible.value) {
    closeMenu();
  }
}

async function runAction(action: MenuAction) {
  if (action.disabled) return;
  closeMenu();
  await action.run();
}

onMounted(() => {
  window.addEventListener('contextmenu', onContextMenu, true);
  window.addEventListener('mousedown', onGlobalPointerDown, true);
  window.addEventListener('keydown', onGlobalKeydown, true);
  window.addEventListener('blur', closeMenu);
  window.addEventListener('resize', closeMenu);
});

onUnmounted(() => {
  window.removeEventListener('contextmenu', onContextMenu, true);
  window.removeEventListener('mousedown', onGlobalPointerDown, true);
  window.removeEventListener('keydown', onGlobalKeydown, true);
  window.removeEventListener('blur', closeMenu);
  window.removeEventListener('resize', closeMenu);
});
</script>

<template>
  <Teleport to="body">
    <div
      v-if="visible"
      data-uga-context-menu
      class="fixed z-[100] min-w-[200px] rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] p-1 text-[12px] text-[var(--text-primary)]"
      :style="[menuStyle, { boxShadow: 'var(--shadow-popover)' }]"
    >
      <button
        v-for="item in actions"
        :key="item.id"
        type="button"
        :disabled="item.disabled"
        class="flex w-full items-center justify-between gap-4 rounded-md px-2.5 py-1.5 text-left transition hover:bg-[var(--bg-hover)] disabled:pointer-events-none disabled:opacity-40"
        @click="runAction(item)"
      >
        <span class="flex items-center gap-2">
          <component :is="item.icon" class="h-3.5 w-3.5 text-[var(--text-secondary)]" :stroke-width="1.6" />
          <span>{{ item.label }}</span>
        </span>
        <span
          v-if="item.shortcut"
          class="font-mono text-[10.5px] text-[var(--text-tertiary)]"
        >
          {{ item.shortcut }}
        </span>
      </button>
    </div>
  </Teleport>
</template>
