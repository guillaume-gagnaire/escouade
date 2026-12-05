import { defineZone } from '../types';

// « Coûts » de l'équipe (TS-16): see the French catalog.
export default defineZone('teamCosts', {
  open: 'Costs',
  title: 'Costs and quotas',
  leadAdmin: 'Daily totals for each device in the team, readable by administrators only.',
  leadMember: 'Your daily totals and each project’s.',
  loading: 'Reading the costs…',
  empty: 'No turn on a project of the team over this period.',
  period: {
    label: 'Period',
    week: 'Week',
    month: 'Month',
    custom: 'Chosen period',
    from: 'From',
    to: 'to',
  },
  by: {
    label: 'Group',
    member: 'By member',
    project: 'By project',
    ticket: 'By ticket',
    model: 'By harness and model',
  },
  col: {
    name: 'Name',
    tokens: 'Tokens',
    cost: 'Cost',
    quota: 'Highest quota',
  },
  total: 'Total',
  member: {
    me: 'You',
    other: 'Member {id}',
    unnamed: 'Unnamed (by project)',
    machine: 'Team’s machine {id}',
  },
  overseer: 'Team’s Overseer',
  plan: {
    only: 'API equivalent',
    some: 'partly an API equivalent',
    hint: 'For a subscription (Claude Max, ChatGPT Pro), the quota used is counted at the API’s price.',
  },
  budgets: {
    title: 'Budgets for the month',
    none: 'No budgets. An administrator can set them in the team’s settings (costs.budgets).',
    stop: 'Beyond a budget, the autopilot stops (imposed by the team).',
    spent: '{spent} of {budget}',
  },
  summary: {
    title: 'The team’s month',
    team: 'The whole team',
  },
  key: {
    none: 'Waiting for an administrator’s costs key. Your totals stay on this device.',
    stale: 'An administrator left: the costs key must be changed. Your totals stay on this device.',
    epoch: 'Administrators’ key no. {epoch}',
  },
  mine: {
    title: 'What goes up of you',
    lead: 'Once an hour, your daily totals: tokens, estimated cost, quota and total per ticket.',
    pending: {
      one: '{count} day waits to be sent.',
      other: '{count} days wait to be sent.',
    },
    none: 'Nothing has gone from this device yet.',
    show: 'See what went',
    hide: 'Hide',
    send: 'Send now',
  },
  grain: {
    project: 'The team {team} sees the totals by project: yours go without your name.',
    member: 'The team {team} sees the totals by member: its administrators see your totals by day, under your name.',
    memberUntold: 'The team {team} sees totals by member. Yours stay anonymous until you’ve read this.',
  },
  told: {
    title: 'Your team sees your totals by day',
    body: 'The team {team}’s administrators now see your daily totals under your name: tokens, estimated cost, quota, total per ticket.',
    never: 'Never a prompt, a reply or a file name.',
    where: 'What is sent shows in Team › Costs.',
    ok: 'Got it',
    see: 'See what goes up',
  },
  notice: {
    launchBody: '{text}. Launch it anyway?',
    launchStops: '{text}: the team {team} stopped this project’s autopilot. Launch anyway?',
    stopped: 'Autopilot stopped: {text}.',
  },
});
