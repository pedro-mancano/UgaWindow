<script setup lang="ts">
import { computed } from 'vue';
import { Check, Circle, ListChecks, Loader2 } from 'lucide-vue-next';
import type { PlanChecklist } from '../types/ipc';

const { plan } = defineProps<{
  plan: PlanChecklist;
}>();

const completedCount = computed(
  () => plan.steps.filter((s) => s.status === 'Completed').length,
);

const progressPct = computed(() => {
  if (plan.steps.length === 0) return 0;
  return Math.round((completedCount.value / plan.steps.length) * 100);
});
</script>

<template>
  <div
    v-if="plan.steps.length > 0"
    class="min-w-0 w-full max-w-full overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]"
    style="box-shadow: var(--shadow-card)"
  >
    <div class="flex items-center justify-between gap-3 border-b border-[var(--border-subtle)] px-3.5 py-2.5">
      <div class="flex items-center gap-2 text-[12px] font-semibold text-[var(--text-primary)]">
        <span class="flex h-5 w-5 items-center justify-center rounded-md bg-[var(--accent-soft)] text-[var(--accent)]">
          <ListChecks class="h-3.5 w-3.5" :stroke-width="1.7" />
        </span>
        <span>Plano de Execução</span>
      </div>

      <div class="flex items-center gap-2.5">
        <div class="h-1.5 w-20 overflow-hidden rounded-full bg-[var(--bg-hover)]">
          <div
            class="h-full rounded-full bg-[var(--accent)] transition-all duration-200"
            :style="{ width: `${progressPct}%` }"
          />
        </div>
        <span class="rounded-full bg-[var(--bg-elevated)] px-2 py-0.5 font-mono text-[10.5px] font-medium tabular-nums text-[var(--text-secondary)]">
          {{ completedCount }}/{{ plan.steps.length }}
        </span>
      </div>
    </div>

    <ul class="space-y-1 p-2.5">
      <li
        v-for="(step, idx) in plan.steps"
        :key="step.id"
        class="flex min-w-0 items-start gap-2.5 rounded-lg px-2.5 py-1.5 text-[12.5px] leading-snug transition"
        :class="
          step.status === 'InProgress'
            ? 'bg-[var(--accent-soft)]/70'
            : ''
        "
      >
        <span
          v-if="step.status === 'Completed'"
          class="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-[var(--status-green-soft)] text-[var(--status-green)]"
        >
          <Check class="h-2.5 w-2.5" :stroke-width="2.4" />
        </span>
        <span
          v-else-if="step.status === 'InProgress'"
          class="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-[var(--accent)]/20 text-[var(--accent)]"
        >
          <Loader2 class="h-3 w-3 animate-spin" :stroke-width="2" />
        </span>
        <span
          v-else
          class="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center text-[var(--text-tertiary)]"
        >
          <Circle class="h-3 w-3" :stroke-width="1.7" />
        </span>

        <span class="mt-0.5 shrink-0 font-mono text-[10.5px] tabular-nums text-[var(--text-tertiary)]">
          {{ idx + 1 }}.
        </span>

        <span
          class="min-w-0 flex-1 break-words"
          :class="
            step.status === 'Completed'
              ? 'text-[var(--text-tertiary)] line-through'
              : step.status === 'InProgress'
                ? 'font-medium text-[var(--text-primary)]'
                : 'text-[var(--text-secondary)]'
          "
        >
          {{ step.content }}
        </span>
      </li>
    </ul>
  </div>
</template>
