import { defineZone } from '../types';

// « Ce que l'audit de l'équipe reçoit de ce poste » (AU-4): see the French catalog.
export default defineZone('teamAudit', {
  title: 'What the team’s audit receives from this device',
  off: 'The team’s audit is off: nothing of this device goes to it.',
  lead: 'This team sends an audit log to its security tool. This device tells it what happens on it alone, sealed for the audit machine only: the server reads none of it, nor does another member. Never a title, a prompt, a file nor the text of a command.',
  kinds: 'The kinds of events',
  last: 'The last that went',
  none: 'Nothing has gone from this device yet.',
  pending: '{n} waiting to go (offline, or the audit key not there yet)',
  loading: 'Reading the audit…',
  failed: 'The team’s audit could not be read: {error}',
  event: {
    'team.fork': 'Fork of the journal seen',
    'team.rollback': 'Rollback of the server seen',
    'settings.sensitive.answered': 'Sensitive key accepted or refused',
    'command.approved': 'Command approved',
    'command.revoked': 'Command taken back',
    'policy.applied': 'Device policy read',
    'lock.refused': 'Locked setting refused',
    'killswitch.applied': 'Circuit breaker applied',
    'plugin.installed': 'Plugin installed',
    'plugin.removed': 'Plugin removed',
    'plugin.updated': 'Plugin updated',
    'plugin.refused': 'Plugin refused',
    'ticket.approved': 'Ticket approved',
    'ticket.rejected': 'Ticket sent back',
    'permission.answered': 'Permission given or refused',
    'agent.mode.changed': 'Agent’s mode widened',
    'directive.added': 'Overseer instruction added',
    'directive.revoked': 'Overseer instruction withdrawn',
  },
});
