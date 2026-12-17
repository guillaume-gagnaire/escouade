<script lang="ts">
  // The state of the team a recovery found on the server (ESC-908, docs/TEAM-SERVER.md §3.5), before anything is
  // written: its date, its members and their devices, each to keep or to take out. Those this computer had seen leave the
  // team since are ticked already. Whoever is ticked is out before the first content.
  import { untrack } from 'svelte';
  import { fDateTime } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { app } from '../../lib/state.svelte';
  import { initials, kindText, memberName, membersLine, roleText, seenText, sortMembers } from '../../lib/team-window';
  import type { FoundMember, FoundTeam } from '../../lib/teams.svelte';
  import Icon from '../Icon.svelte';

  let {
    found,
    busy = false,
    failure = '',
    oncancel,
    onrecover,
  }: {
    found: FoundTeam;
    busy?: boolean;
    failure?: string;
    oncancel: () => void;
    onrecover: (members: string[], devices: string[]) => void;
  } = $props();

  /** The devices that leave, by id, and the members without a device who do. */
  let out = $state<Record<string, boolean>>({});
  // Ticked at first, and again when another state is read: what this computer had seen leave. A choice already made stays.
  $effect(() => {
    const members = found.members;
    untrack(() => {
      const next: Record<string, boolean> = {};
      for (const m of members) {
        next[m.id] = out[m.id] ?? m.knownGone;
        for (const d of m.devices) next[d.id] = out[d.id] ?? (m.knownGone || d.knownGone);
      }
      out = next;
    });
  });

  /** A member leaves when they are ticked, or when each of their devices is. */
  const leaves = (m: FoundMember) => (m.devices.length ? m.devices.every((d) => out[d.id]) : !!out[m.id]);
  function setMember(m: FoundMember, gone: boolean) {
    out[m.id] = gone;
    for (const d of m.devices) out[d.id] = gone;
  }

  const sorted = $derived(sortMembers(found.members) as { people: FoundMember[]; machines: FoundMember[] });
  const rows = $derived([...sorted.people, ...sorted.machines]);
  const membersOut = $derived(rows.filter(leaves));
  const devicesOut = $derived(rows.filter((m) => !leaves(m)).flatMap((m) => m.devices.filter((d) => out[d.id])));
  const known = $derived(rows.filter((m) => m.knownGone || m.devices.some((d) => d.knownGone)).length);

  const go = () =>
    onrecover(
      membersOut.map((m) => m.id),
      devicesOut.map((d) => d.id),
    );
</script>

<section class="found" aria-label={t('team.found.label')} data-testid="team-found">
  <header>
    <h3 data-testid="team-found-date">
      {found.at === null ? t('team.found.noDate') : t('team.found.date', { date: fDateTime(found.at * 1000) })}
    </h3>
    <p class="lead">{membersLine(sorted.people)} {t('team.found.lead')}</p>
    {#if !found.signed}<p class="hint">{t('team.found.unsigned')}</p>{/if}
  </header>

  {#if found.against}
    <div class="older" role="note" data-testid="team-found-older">
      <Icon name="info" size={15} />
      <p>
        {found.against === 'other'
          ? t('team.found.other')
          : found.knownAt === null
            ? t('team.found.olderNoDate')
            : t('team.found.older', { date: fDateTime(found.knownAt * 1000) })}
        {#if known}{t('team.found.ticked', { count: known })}{/if}
      </p>
    </div>
  {/if}

  <ul class="members">
    {#each rows as m (m.id)}
      {@const gone = leaves(m)}
      <li class="member" class:gone data-testid="team-found-member" aria-label={memberName(m)}>
        <div class="line">
          <span class="av" aria-hidden="true">{initials(memberName(m))}</span>
          <div class="id">
            <span class="name">
              {memberName(m)}{#if m.me}<span class="you">{` · ${t('teamWindow.members.you')}`}</span>{/if}
            </span>
            <span class="rl">
              {roleText(m.role)}{#if m.knownGone}<span class="known">{` · ${t('team.found.knownGone')}`}</span>{/if}
            </span>
          </div>
          <label class="out">
            <input
              type="checkbox"
              checked={gone}
              disabled={busy}
              aria-label={t('team.found.removeOf', { name: memberName(m) })}
              onchange={(e) => setMember(m, e.currentTarget.checked)}
            />
            <span aria-hidden="true">{t('team.found.remove')}</span>
          </label>
        </div>
        {#if m.me}<p class="mine">{t('team.found.mine')}</p>{/if}
        {#if m.devices.length}
          <ul class="devs">
            {#each m.devices as d (d.id)}
              <li>
                <Icon name={d.kind === 'phone' ? 'phone' : d.kind === 'server' ? 'server' : 'monitor'} size={13} />
                <span class="k">{kindText(d.kind)}</span>
                <span class="seen">
                  {`· ${d.me ? t('teamWindow.devices.here') : seenText(d.lastSeen, app.now)}`}{#if d.knownGone && !m.knownGone}<span
                      class="known"
                    >
                      {` · ${t('team.found.knownGone')}`}
                    </span>{/if}
                </span>
                {#if m.devices.length > 1}
                  <label class="out">
                    <input
                      type="checkbox"
                      checked={!!out[d.id]}
                      disabled={busy}
                      aria-label={t('team.found.removeDevice', { device: kindText(d.kind), name: memberName(m) })}
                      onchange={(e) => (out[d.id] = e.currentTarget.checked)}
                    />
                    <span aria-hidden="true">{t('team.found.remove')}</span>
                  </label>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </li>
    {/each}
  </ul>

  {#if failure}<p class="error" role="alert">{failure}</p>{/if}
  <div class="foot">
    <p class="hint">{t('team.found.nothing')}</p>
    <button type="button" class="btn ghost" disabled={busy} onclick={oncancel} data-testid="team-found-cancel">{t('common.cancel')}</button>
    <button type="button" class="btn primary" disabled={busy} onclick={go} data-testid="team-found-go">
      {busy
        ? t('team.recover.working')
        : membersOut.length
          ? t('team.found.goWithout', { count: membersOut.length })
          : t('team.recover.submit')}
    </button>
  </div>
</section>

<style>
  .found {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  h3 {
    margin: 0 0 4px;
    color: var(--text);
    font-size: 17px;
    font-weight: 650;
    letter-spacing: -0.01em;
  }
  p {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .lead {
    color: var(--soft);
  }
  .hint {
    color: var(--muted);
    font-size: 12.5px;
  }
  .error {
    color: var(--del);
  }
  .older {
    display: flex;
    gap: 10px;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--text);
  }
  .older :global(.icon) {
    flex: none;
    margin-top: 2px;
    color: var(--warn-ink);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .members {
    border-radius: 12px;
    background: var(--panel);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .member {
    padding: 11px 14px;
  }
  .member + .member {
    border-top: 1px solid var(--line);
  }
  .line,
  .devs li {
    display: flex;
    align-items: center;
  }
  .line {
    gap: 10px;
  }
  .av {
    flex: none;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    background: rgba(var(--fg-rgb), 0.08);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--soft);
    font-size: 11px;
    font-weight: 650;
  }
  .id {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    color: var(--text);
    font-size: 13.5px;
    font-weight: 620;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .gone .name {
    text-decoration: line-through;
    text-decoration-thickness: 1px;
  }
  .you {
    color: var(--muted);
    font-weight: 500;
  }
  .rl,
  .seen {
    color: var(--muted);
    font-size: 12.5px;
  }
  .known {
    color: var(--warn-ink);
  }
  .mine {
    padding: 4px 0 0 40px;
    color: var(--muted);
    font-size: 12.5px;
  }
  .devs {
    display: grid;
    gap: 4px;
    padding: 6px 0 0 40px;
    font-size: 12.5px;
  }
  .devs li {
    gap: 6px;
    color: var(--soft);
  }
  .devs :global(.icon) {
    flex: none;
    color: var(--muted);
  }
  .out {
    display: flex;
    flex: none;
    align-items: center;
    gap: 7px;
    margin-left: auto;
    color: var(--soft);
    font-size: 12.5px;
    cursor: pointer;
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
  }
  .foot .hint {
    flex: 1;
  }
</style>
