import { Clock, ShieldAlert, ShieldCheck } from 'lucide-vue-next';
import type { ApprovalStatus } from '../types/ipc';

export interface ApprovalBadgeMeta {
  label: string;
  cls: string;
  icon: typeof ShieldCheck;
}

export function getApprovalMeta(status: ApprovalStatus | null | undefined): ApprovalBadgeMeta | null {
  switch (status) {
    case 'pending':
      return {
        label: 'Aguardando aprovação',
        cls: 'border-[var(--status-amber)]/35 bg-[var(--status-amber-soft)] text-[var(--status-amber)]',
        icon: Clock,
      };
    case 'approved_once':
      return {
        label: 'Aceito',
        cls: 'border-[var(--status-green)]/30 bg-[var(--status-green-soft)] text-[var(--status-green)]',
        icon: ShieldCheck,
      };
    case 'approved_session':
      return {
        label: 'Aceito (sessão)',
        cls: 'border-[var(--status-green)]/30 bg-[var(--status-green-soft)] text-[var(--status-green)]',
        icon: ShieldCheck,
      };
    case 'auto_approved':
      return {
        label: 'Auto-aprovado',
        cls: 'border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]',
        icon: ShieldCheck,
      };
    case 'rejected':
      return {
        label: 'Recusado',
        cls: 'border-[var(--status-red)]/35 bg-[var(--status-red-soft)] text-[var(--status-red)]',
        icon: ShieldAlert,
      };
    default:
      return null;
  }
}
