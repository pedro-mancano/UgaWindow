import { defineStore } from 'pinia';
import { ref, computed } from 'vue';
import { ipc } from '../services/tauri';
import type {
  AppSettings,
  AuthState,
  CatalogState,
  CopilotQuotaInfo,
  CustomizationSection,
  LoginEventPayload,
  PortablePathsInfo,
  ThemeMode,
} from '../types/ipc';

export type CentralView =
  | { kind: 'session' }
  | { kind: 'automations' }
  | { kind: 'customizations'; section: CustomizationSection }
  | { kind: 'settings' };

export type NavTargetKey =
  | { kind: 'session'; sessionId: string }
  | { kind: 'automations' }
  | { kind: 'customizations'; section: CustomizationSection }
  | { kind: 'settings' };

export type RightTab = 'changes' | 'files' | 'runner' | 'logs';

export interface ToastItem {
  id: number;
  message: string;
  isError: boolean;
}

export const useAppStore = defineStore('app', () => {
  const auth = ref<AuthState>({ kind: 'checking' });
  const catalog = ref<CatalogState>({
    models: [],
    model_config_id: null,
    effort_config_id: null,
    fusion_tier_config_id: null,
    available_commands: [],
  });
  const quota = ref<CopilotQuotaInfo>({
    account_login: null,
    plan_name: null,
    quota_used: null,
    quota_limit: null,
    quota_unit: null,
    percent_used: null,
    reset_date: null,
    fusion_discount_note: null,
    source_note: '',
    fetched_at: null,
    loading: false,
  });

  const settings = ref<AppSettings>({
    custom_copilot_path: null,
    last_model_id: 'auto',
    last_effort: 'Standard',
    theme_mode: 'Dark',
    ui_scale: 1,
    timeline_max_width: 820,
    send_on_enter: false,
    default_permission_mode: 'Manual',
    external_editor_command: '',
    customizations_expanded: true,
    sidebar_visible: true,
    right_panel_visible: true,
    sidebar_width: 276,
    right_panel_width: 440,
    blocked_command_patterns: [],
  });

  const gitAvailable = ref(false);
  const externalEditorAvailable = ref(false);
  const externalEditorPath = ref<string | null>(null);
  const portablePaths = ref<PortablePathsInfo>({
    data_dir: './data',
    logs_dir: './data/logs',
    bin_dir: './bin',
    webview2_dir: './data/webview2',
  });

  const centralView = ref<CentralView>({ kind: 'session' });
  const rightTab = ref<RightTab>('changes');
  const commandPaletteOpen = ref(false);
  const quotaPopoverOpen = ref(false);
  const importHistoryModalOpen = ref(false);
  const toasts = ref<ToastItem[]>([]);
  let nextToastId = 1;

  // Login UI state
  const loginInProgress = ref(false);
  const loginVerificationUri = ref<string | null>(null);
  const loginUserCode = ref<string | null>(null);
  const loginStatusLines = ref<string[]>([]);

  // NavHistory
  const navEntries = ref<NavTargetKey[]>([]);
  const navCursor = ref<number>(-1);

  const canBack = computed(() => navCursor.value > 0);
  const canForward = computed(
    () => navCursor.value >= 0 && navCursor.value + 1 < navEntries.value.length,
  );

  function navEquals(a: NavTargetKey, b: NavTargetKey): boolean {
    if (a.kind !== b.kind) return false;
    if (a.kind === 'session' && b.kind === 'session') return a.sessionId === b.sessionId;
    if (a.kind === 'customizations' && b.kind === 'customizations') {
      return a.section === b.section;
    }
    return true;
  }

  function applyNavTarget(target: NavTargetKey) {
    if (target.kind === 'session') {
      centralView.value = { kind: 'session' };
    } else if (target.kind === 'automations') {
      centralView.value = { kind: 'automations' };
    } else if (target.kind === 'customizations') {
      centralView.value = { kind: 'customizations', section: target.section };
    } else {
      centralView.value = { kind: 'settings' };
    }
  }

  function pushNav(target: NavTargetKey) {
    applyNavTarget(target);
    const cur = navEntries.value[navCursor.value];
    if (cur && navEquals(cur, target)) return;
    navEntries.value = navEntries.value.slice(0, navCursor.value + 1);
    navEntries.value.push(target);
    navCursor.value = navEntries.value.length - 1;
  }

  function stepBack(): NavTargetKey | null {
    if (!canBack.value) return null;
    navCursor.value -= 1;
    const target = navEntries.value[navCursor.value] ?? null;
    if (target) applyNavTarget(target);
    return target;
  }

  function stepForward(): NavTargetKey | null {
    if (!canForward.value) return null;
    navCursor.value += 1;
    const target = navEntries.value[navCursor.value] ?? null;
    if (target) applyNavTarget(target);
    return target;
  }

  function applyDocumentTheme() {
    const mode = settings.value.theme_mode === 'Light' ? 'light' : 'dark';
    document.documentElement.setAttribute('data-theme', mode);
    document.documentElement.style.setProperty(
      '--ui-scale',
      String(Math.min(1.3, Math.max(0.85, settings.value.ui_scale || 1))),
    );
    document.documentElement.style.setProperty(
      '--timeline-max-w',
      `${Math.min(1280, Math.max(560, settings.value.timeline_max_width || 820))}px`,
    );
  }

  function dismissToast(id: number) {
    toasts.value = toasts.value.filter((t) => t.id !== id);
  }

  function showToast(message: string, isError = false) {
    const id = nextToastId++;
    toasts.value.push({ id, message, isError });
    window.setTimeout(() => {
      dismissToast(id);
    }, isError ? 15000 : 3800);
  }

  async function toggleTheme() {
    const next: ThemeMode = settings.value.theme_mode === 'Dark' ? 'Light' : 'Dark';
    await updateSettings({ ...settings.value, theme_mode: next });
  }

  async function toggleSidebar() {
    await updateSettings({
      ...settings.value,
      sidebar_visible: !settings.value.sidebar_visible,
    });
  }

  async function toggleRightPanel(tab?: RightTab) {
    if (tab) {
      if (settings.value.right_panel_visible && rightTab.value === tab) {
        await updateSettings({ ...settings.value, right_panel_visible: false });
      } else {
        rightTab.value = tab;
        if (!settings.value.right_panel_visible) {
          await updateSettings({ ...settings.value, right_panel_visible: true });
        }
      }
      return;
    }
    await updateSettings({
      ...settings.value,
      right_panel_visible: !settings.value.right_panel_visible,
    });
  }

  async function updateSettings(next: AppSettings) {
    settings.value = next;
    applyDocumentTheme();
    externalEditorAvailable.value =
      Boolean(externalEditorPath.value) || Boolean(next.external_editor_command.trim());
    await ipc.saveAppSettings(next);
  }

  function handleLoginEvent(ev: LoginEventPayload) {
    if (ev.kind === 'status' && ev.message) {
      loginStatusLines.value.push(ev.message);
    } else if (ev.kind === 'device_code') {
      loginVerificationUri.value = ev.verification_uri;
      loginUserCode.value = ev.user_code;
    } else if (ev.kind === 'completed') {
      loginInProgress.value = false;
      if (ev.message) loginStatusLines.value.push(ev.message);
    } else if (ev.kind === 'failed') {
      loginInProgress.value = false;
      if (ev.message) loginStatusLines.value.push(ev.message);
    }
  }

  return {
    auth,
    catalog,
    quota,
    settings,
    gitAvailable,
    externalEditorAvailable,
    externalEditorPath,
    portablePaths,
    centralView,
    rightTab,
    commandPaletteOpen,
    quotaPopoverOpen,
    importHistoryModalOpen,
    toasts,
    loginInProgress,
    loginVerificationUri,
    loginUserCode,
    loginStatusLines,
    canBack,
    canForward,
    pushNav,
    stepBack,
    stepForward,
    applyDocumentTheme,
    dismissToast,
    showToast,
    toggleTheme,
    toggleSidebar,
    toggleRightPanel,
    updateSettings,
    handleLoginEvent,
  };
});
