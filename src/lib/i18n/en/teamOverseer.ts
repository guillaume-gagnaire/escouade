import { defineZone } from '../types';

// The screen “Team’s Overseer” (OE-4): see the French catalog.
export default defineZone('teamOverseer', {
  open: 'Team’s Overseer',
  title: 'Team’s Overseer',
  loading: 'Reading the thread…',
  back: 'Back',
  lease: {
    label: 'Where the team’s Overseer runs',
    running: 'Runs on {machine}',
    runningSince: 'Runs on {machine} (said at {at})',
    waiting: 'Waiting for a machine',
    waitingOn: 'Waiting: {machine} is about to start it',
    off: 'Off',
    onBy: 'Switched on by {by} on {at}',
    offBy: 'Switched off by {by} on {at}',
  },
  switch: {
    machine: 'Machine',
    on: 'Switch on the team’s Overseer',
    off: 'Switch off',
    adminOnly: 'Only an administrator switches it on or off.',
    noMachine: 'No machine in the team. Enroll one to run the Overseer on it.',
  },
  role: {
    admin: 'administrator',
    member: 'member',
    service: 'Team’s Overseer',
    overseerOn: 'Overseer · {machine}',
  },
  thread: {
    title: 'The thread',
    empty: 'No messages. Write to the team’s Overseer below.',
    revoked: 'device removed from the team: ignored',
    refused: {
      one: '{count} entry refused (invalid signature or rights).',
      other: '{count} entries refused (invalid signature or rights).',
    },
  },
  event: {
    on: '{by} switched on the team’s Overseer on {machine}',
    off: '{by} switched off the team’s Overseer',
  },
  outcome: {
    done: 'done',
    refused: 'refused by Escouade',
    failed: 'failed',
  },
  undo: {
    button: 'Undo',
    asked: 'undo asked',
    undone: 'undone',
    refused: 'undo refused',
    refusedWhy: 'undo refused: {why}',
    over: 'can no longer be undone',
  },
  directives: {
    title: 'Instructions in force',
    none: 'No instructions. Actions outside the project wait for an administrator’s approval.',
    by: '{author}, on {at}',
    void: 'its author is no longer an administrator',
    withdraw: 'Withdraw',
    gone: { one: '{count} instruction withdrawn', other: '{count} instructions withdrawn' },
    withdrawnBy: 'From {author}, withdrawn by {by}',
    rule: 'Only an administrator gives a durable instruction.',
  },
  composer: {
    label: 'Message to the team’s Overseer',
    placeholder: 'Ask the team’s Overseer something…',
    by: 'Signed',
    send: 'Send',
    hintAdmin: 'A permission like “you may merge on api” becomes a durable instruction.',
    hintMember: 'Your request applies once, within your rights.',
    reader: 'Read only: only members write here.',
  },
});
