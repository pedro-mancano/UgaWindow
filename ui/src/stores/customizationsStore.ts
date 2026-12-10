import { defineStore } from 'pinia';
import { ref, computed } from 'vue';
import { ipc } from '../services/tauri';
import type { AutomationItem, CustomizationsSnapshot } from '../types/ipc';

export const useCustomizationsStore = defineStore('customizations', () => {
  const snapshot = ref<CustomizationsSnapshot>({
    project_root: null,
    scanned_paths: [],
    mcp_servers: [],
    skills: [],
    instructions: [],
    agents: [],
    hooks: [],
    tools: [],
  });

  const automations = ref<AutomationItem[]>([]);
  const editorPath = ref<string | null>(null);
  const editorTitle = ref('');
  const editorContent = ref('');
  const editorDirty = ref(false);

  const totalCount = computed(
    () =>
      snapshot.value.mcp_servers.length +
      snapshot.value.skills.length +
      snapshot.value.instructions.length +
      snapshot.value.agents.length +
      snapshot.value.hooks.length +
      snapshot.value.tools.length,
  );

  async function openDoc(path: string, title: string) {
    const content = await ipc.readDocFile(path);
    editorPath.value = path;
    editorTitle.value = title;
    editorContent.value = content;
    editorDirty.value = false;
  }

  async function saveDoc() {
    if (!editorPath.value) return;
    snapshot.value = await ipc.saveDocFile(editorPath.value, editorContent.value);
    editorDirty.value = false;
  }

  return {
    snapshot,
    automations,
    editorPath,
    editorTitle,
    editorContent,
    editorDirty,
    totalCount,
    openDoc,
    saveDoc,
  };
});
