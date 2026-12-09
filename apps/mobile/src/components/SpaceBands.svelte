<script lang="ts">
  // A band for each space shown that is cut (MO-1, docs/MOBILE.md § 5): its name, the next try and « Réessayer »; a
  // space that refuses this phone says why (its token revoked, another version). The other spaces go on. ESC-842,
  // direction B: each band a row of the sheet, in fixed columns as « Agents »: the dot of its state, the space and its
  // state in a coloured word, read at a glance (amber when cut, red when refused), what follows in meta, its gesture.
  import { t } from '$shared/lib/i18n';
  import { fTime } from '$shared/lib/format';
  import { callIn, phone, refreshSpace, retrySpace, shownSpaces, stateOf } from '../lib/phone-spaces.svelte';

  type Space = (typeof phone.spaces)[number];

  // A space that stopped brutally (ESC-81): when, the agents that went on, « Reprendre » those left to the user.
  const crashed = $derived(shownSpaces(phone.spaces, phone.filter).filter((s) => s.glance?.crash));
  function crashText(s: Space): string {
    const c = s.glance!.crash!;
    const said = t('mobile.band.crashResumed', { count: c.resumed });
    return c.toResume ? `${said} · ${t('mobile.band.crashToResume', { count: c.toResume })}` : said;
  }
  async function crashAct(id: string, cmd: 'crash_resume' | 'dismiss_crash') {
    await callIn(id, cmd, cmd === 'crash_resume' ? { agent: null } : {}).catch(() => {});
    await refreshSpace(id);
  }
  const cut = $derived(shownSpaces(phone.spaces, phone.filter).filter((s) => ['cut', 'refused'].includes(stateOf(s))));
  let now = $state(Date.now());

  $effect(() => {
    if (!cut.length) return;
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  function nextTry(s: Space): string {
    const at = s.conn.retryAt;
    const seconds = at ? Math.ceil((at - now) / 1000) : 0;
    return seconds > 0 ? t('mobile.band.retryIn', { seconds }) : t('mobile.band.retryNow');
  }
</script>

{#each crashed as s (s.id)}
  <div class="band bad" role="status" data-space={s.id} data-testid="crash-band">
    <i class="m-dot" aria-hidden="true"></i>
    <span class="tx">
      <span class="l1"><b>{s.name}</b> <span class="st">{t('mobile.band.crashState', { time: fTime(s.glance!.crash!.at) })}</span></span>
      <span class="l2"><span class="sep">{'· '}</span>{crashText(s)}</span>
    </span>
    <span class="acts">
      {#if s.glance?.crash?.toResume}
        <button type="button" onclick={() => crashAct(s.id, 'crash_resume')}>{t('mobile.band.crashResume')}</button>
      {/if}
      <button type="button" class="quiet" onclick={() => crashAct(s.id, 'dismiss_crash')}>{t('mobile.band.crashClose')}</button>
    </span>
  </div>
{/each}

{#each cut as s (s.id)}
  {@const refused = stateOf(s) === 'refused'}
  <div class="band" class:bad={refused} role="status" data-space={s.id} data-testid="space-band">
    <i class="m-dot" class:wait={!refused} aria-hidden="true"></i>
    <span class="tx">
      <span class="l1"><b>{s.name}</b> <span class="st">{refused ? t('mobile.band.refusedState') : t('mobile.band.cutState')}</span></span>
      <span class="l2"><span class="sep">{'· '}</span>{refused ? s.conn.reason : nextTry(s)}</span>
    </span>
    {#if !refused}
      <span class="acts"><button type="button" onclick={() => retrySpace(s.id)}>{t('mobile.band.retry')}</button></span>
    {/if}
  </div>
{/each}

<style>
  .band {
    display: grid;
    grid-template-columns: 8px minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    min-height: calc(var(--target) + 12px);
    padding: 6px calc(var(--gut) - 8px + var(--safe-right)) 6px calc(var(--gut) + var(--safe-left));
    background: var(--wait-bg);
    box-shadow:
      inset 0 1px 0 var(--wait-line),
      inset 0 -1px 0 var(--wait-line);
    color: var(--wait-ink);
  }
  .band.bad {
    background: color-mix(in oklch, var(--del) 9%, transparent);
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, var(--del) 32%, transparent),
      inset 0 -1px 0 color-mix(in oklch, var(--del) 32%, transparent);
    color: var(--del);
  }
  .band + .band {
    box-shadow: inset 0 -1px 0 var(--wait-line);
  }
  .band.bad + .band.bad {
    box-shadow: inset 0 -1px 0 color-mix(in oklch, var(--del) 32%, transparent);
  }
  .m-dot {
    background: currentColor;
  }
  .m-dot.wait {
    background: transparent;
    box-shadow: inset 0 0 0 2px currentColor;
  }
  .tx {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .l1 {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--body);
  }
  b {
    font-weight: 600;
    color: var(--text);
  }
  .st {
    font-weight: 600;
  }
  .l2 {
    font-size: var(--meta);
    line-height: 1.35;
    color: var(--soft);
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }
  /* The joint read aloud and copied, not drawn: the state on its line, what follows on the next. */
  .sep {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: pre;
  }
  .acts {
    display: flex;
  }
  button {
    flex: none;
    min-height: var(--target);
    padding: 0 10px;
    border: 0;
    border-radius: var(--r-b);
    background: transparent;
    color: inherit;
    font: inherit;
    font-size: var(--body);
    font-weight: 600;
    cursor: pointer;
  }
  button.quiet {
    color: var(--soft);
  }
  button:active {
    background: var(--hover);
  }
  button:focus-visible {
    outline: 2px solid currentColor;
    outline-offset: -2px;
  }
</style>
