import { defineStore } from 'pinia';
import { ref, computed } from 'vue';
import { ipc } from '../services/tauri';
import type {
  QuickCommand,
  RunnerOutputPayload,
  RunnerStatusPayload,
  RunnerTabState,
} from '../types/ipc';

export const useRunnerStore = defineStore('runner', () => {
  const tabsBySession = ref<Record<string, RunnerTabState[]>>({});
  const activeTabBySession = ref<Record<string, string>>({});
  const quickCommandsBySession = ref<Record<string, QuickCommand[]>>({});

  const totalRunningCount = computed(() => {
    let count = 0;
    for (const tabs of Object.values(tabsBySession.value)) {
      for (const t of tabs) {
        if (t.running) count++;
      }
    }
    return count;
  });

  function ensureTabs(sessionId: string): RunnerTabState[] {
    if (!tabsBySession.value[sessionId] || tabsBySession.value[sessionId].length === 0) {
      const id = crypto.randomUUID();
      tabsBySession.value[sessionId] = [
        {
          id,
          title: 'Task 1',
          command_input: '',
          history: [],
          history_idx: null,
          running: false,
          last_command: '',
          last_exit_code: null,
          lines: [],
        },
      ];
      activeTabBySession.value[sessionId] = id;
    }
    return tabsBySession.value[sessionId];
  }

  function getActiveTab(sessionId: string): RunnerTabState {
    const tabs = ensureTabs(sessionId);
    const activeId = activeTabBySession.value[sessionId];
    return tabs.find((t) => t.id === activeId) ?? tabs[0]!;
  }

  async function loadQuickCommands(sessionId: string) {
    quickCommandsBySession.value[sessionId] = await ipc.runnerDetectQuickCommands(sessionId);
  }

  async function addTab(sessionId: string) {
    const tab = await ipc.runnerAddTab(sessionId);
    const tabs = ensureTabs(sessionId);
    tabs.push(tab);
    activeTabBySession.value[sessionId] = tab.id;
  }

  async function closeTab(sessionId: string, tabId: string) {
    await ipc.runnerCloseTab(sessionId, tabId);
    const tabs = ensureTabs(sessionId).filter((t) => t.id !== tabId);
    tabsBySession.value[sessionId] = tabs;
    if (tabs.length === 0) {
      ensureTabs(sessionId);
    } else if (activeTabBySession.value[sessionId] === tabId) {
      activeTabBySession.value[sessionId] = tabs[0]!.id;
    }
  }

  async function runCommand(sessionId: string, tabId: string, command: string) {
    const tabs = ensureTabs(sessionId);
    const tab = tabs.find((t) => t.id === tabId);
    if (tab) {
      tab.last_command = command;
      tab.last_exit_code = null;
      tab.lines = [];
      tab.running = true;
      tab.history_idx = null;
      if (tab.history[tab.history.length - 1] !== command) {
        tab.history.push(command);
      }
    }
    await ipc.runnerRunCommand(sessionId, tabId, command);
  }

  async function stopTab(tabId: string) {
    await ipc.runnerStopTab(tabId);
  }

  function handleOutput(ev: RunnerOutputPayload) {
    const tabs = tabsBySession.value[ev.session_id];
    const tab = tabs?.find((t) => t.id === ev.tab_id);
    if (tab) {
      tab.lines.push([ev.spans, ev.raw_text]);
      if (tab.lines.length > 2000) {
        tab.lines.shift();
      }
    }
  }

  function handleStatus(ev: RunnerStatusPayload) {
    const tabs = tabsBySession.value[ev.session_id];
    const tab = tabs?.find((t) => t.id === ev.tab_id);
    if (tab) {
      tab.running = ev.running;
      tab.last_exit_code = ev.exit_code;
    }
  }

  return {
    tabsBySession,
    activeTabBySession,
    quickCommandsBySession,
    totalRunningCount,
    ensureTabs,
    getActiveTab,
    loadQuickCommands,
    addTab,
    closeTab,
    runCommand,
    stopTab,
    handleOutput,
    handleStatus,
  };
});
