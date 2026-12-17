// What a line of the box says of a view of Escouade's (ESC-513): its title, and the label of a gesture.
import { t, type Key } from '../../lib/i18n';
import type { Gesture, InboxItem } from '../../lib/inbox/views';
import { fTime } from '../../lib/format';
import { shortId } from '../../lib/team-server-manage';

/** The view's title: the request, the ticket's, the decision's; for the docs, how many files; for a plan its first line. */
export function viewTitle(v: InboxItem): string {
  switch (v.source) {
    case 'docs':
      return t('inboxViews.docsTitle', { count: v.files });
    case 'plan':
      return v.title || t('inboxViews.planTitle');
    case 'review':
      return t('inboxViews.prTitle', { word: v.word ?? 'PR', number: v.number ?? 0, title: v.title });
    case 'handoff':
      return t('inboxViews.handoffTitle', { name: v.by ?? '', key: v.ticketKey ?? '', title: v.title });
    case 'teamAccept':
      return t('inboxViews.teamAcceptTitle', { name: v.by ?? '', key: v.ticketKey ?? '', title: v.title });
    case 'scheduled':
      return t('inboxViews.scheduledTitle', { name: v.by ?? '', title: v.title });
    // A proposal of the team's Overseer (OE-3): who proposes, about which ticket, in its words.
    case 'teamProposal':
      return v.ticketKey
        ? t('inboxViews.proposalTitle', { name: v.by ?? '', key: v.ticketKey, title: v.title })
        : t('inboxViews.proposalSettingTitle', { name: v.by ?? '', title: v.title });
    // A project a member proposes (TU-3): who, and the name proposed.
    case 'teamProject':
      return t('inboxViews.teamProjectTitle', { name: v.by || t('inboxViews.teamProject.someone'), title: v.title });
    // A request to enter a team (TU-6): who comes, and where.
    case 'teamAdmission':
      // By the team code (MT-6): the name they gave.
      if (v.teamRequest) return t('teamEntry.ask.title', { name: v.teamRequest.request.name, team: v.teamRequest.teamName });
      return v.teamAdmission?.admission.kind === 'device'
        ? t('inboxViews.teamAdmissionDevice', { team: v.teamAdmission?.teamName ?? v.title })
        : t('inboxViews.teamAdmissionTitle', {
            team: v.teamAdmission?.teamName ?? v.title,
            role: t(v.teamAdmission?.admission.role === 'admin' ? 'team.card.admin' : 'team.card.member'),
          });
    // What a team asks of who runs its server (MT-10): the team by its name when this computer is in it, else its id.
    case 'serverRecovery': {
      const r = v.serverRecovery?.recovery;
      return t('inboxViews.serverRecoveryTitle', {
        team: r?.teamName ?? shortId(r?.team ?? ''),
        server: v.serverRecovery?.server ?? '',
      });
    }
    case 'serverEntry': {
      const e = v.serverEntry?.entry;
      return t('inboxViews.serverEntryTitle', {
        seq: e?.seq ?? 0,
        team: e?.teamName ?? shortId(e?.team ?? ''),
        server: v.serverEntry?.server ?? '',
      });
    }
    case 'connector':
      return t('inboxViews.connectorTitle', { name: v.title, since: fTime(v.connector?.since ?? v.since) });
    default:
      return v.title;
  }
}

/** A gesture's label: « Ouvrir la PR » names the host's word. */
export function gestureLabel(v: InboxItem, g: Gesture): string {
  if (g.id === 'openPr') return t('inboxViews.act.openPr', { word: v.word ?? 'PR' });
  if (g.id === 'retarget') return t('inboxViews.act.retarget', { branch: v.otherLine ?? '' });
  // The others take nothing.
  return (t as (k: Key) => string)(g.label);
}
