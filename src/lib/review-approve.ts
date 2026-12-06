// « Relire avant de valider » (LR-5, ESC-57; docs/LIVE-REVIEW.md § 4, décision LR12): a setting of the project's Kanban,
// off by default. On, « Valider » in the window (the card of the board, the box « À toi ») asks first when files of the
// ticket's agent's turn are not reviewed: « 2 fichiers ne sont pas relus. Valider quand même ? ». It never blocks: the
// confirmation validates. The autopilot and the MCP server (`approve_ticket`) never come here.
import { t } from './i18n';
import { reviewing } from './reviewing.svelte';
import { app } from './state.svelte';
import { asksBeforeApprove, summary } from './turnreview';
import type { Project, Ticket } from './types';

/**
 * Runs `go` (the validation as it was), after the confirmation when the setting is on and files are not reviewed. Whether
 * it went: false when the user said no.
 */
export async function reviewFirst(
  ticket: Pick<Ticket, 'key' | 'agentId'>,
  project: Pick<Project, 'board'> | undefined,
  go: () => unknown,
): Promise<boolean> {
  const agentId = ticket.agentId;
  if (!agentId || !project?.board.reviewBeforeApprove) {
    await go();
    return true;
  }
  if (!reviewing.views[agentId]) await reviewing.read(agentId);
  const view = reviewing.views[agentId];
  if (!asksBeforeApprove(project.board.reviewBeforeApprove, view)) {
    await go();
    return true;
  }
  return new Promise((resolve) => {
    app.modal = {
      kind: 'confirm',
      title: t('board.card.reviewFirstTitle', { key: ticket.key }),
      body: t('board.card.reviewFirstBody', { count: summary(view).toReview }),
      confirm: t('board.card.reviewFirstConfirm'),
      // What validating asks next (files open in the editor lost) takes the dialog's place.
      onConfirm: async () => {
        await go();
        resolve(true);
      },
      onCancel: () => resolve(false),
    };
  });
}
