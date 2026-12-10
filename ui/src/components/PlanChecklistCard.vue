<script setup lang="ts">
import { computed } from 'vue';
import { Check, Circle, ListChecks, Loader2 } from 'lucide-vue-next';
import type { PlanChecklist } from '../types/ipc';

const props = defineProps<{
  plan: PlanChecklist;
}>();

const completedCount = computed(
  () => props.plan.steps.filter((s) => s.status === 'Completed').length,
);
</script>

<template>
  <div
    v-if="plan.steps.length > 0"
    class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] px-3.5 py-2.5"
  >
    <div class="mb-2 flex items-center justify-between text-[11.5px] font-medium text-[var(--text-secondary)]">
      <div class="flex items-center gap-1.5">
        <ListChecks class="h-3.5 w-3.5 text-[var(--accent)]" />
        <span>Plano de Execução</span>
      </div>
      <span class="tabular-nums text-[var(--text-muted)]">
        {{ completedCount }}/{{ plan.steps.length }}
      </span>
    </div>

    <ul class="space-y-1.5">
      <li
        v-for="step in plan.steps"
        :key="step.id"
        class="flex items-start gap-2 text-[12.5px] leading-snug"
      >
        <Check
          v-if="step.status === 'Completed'"
          class="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--success)]"
        />
        <Loader2
          v-else-if="step.status === 'InProgress'"
          class="mt-0.5 h-3.5 w-3.5 shrink-0 animate-spin text-[var(--accent)]"
        />
        <Circle
          v-else
          class="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]"
        />
        <span
          :class="
            step.status === 'Completed'
              ? 'text-[var(--text-muted)] line-through'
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
