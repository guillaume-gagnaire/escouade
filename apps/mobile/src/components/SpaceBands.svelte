<script lang="ts">
  // A band for each space shown that is cut (MO-1, docs/MOBILE.md § 5): its name, the next try and « Réessayer »; a
  // space that refuses this phone says why (its token revoked, another version). The other spaces go on.
  import Icon from '$shared/components/Icon.svelte';
  import { t } from '$shared/lib/i18n';
  import { fTime } from '$shared/lib/format';
  import { callIn, phone, refreshSpace, retrySpace, shownSpaces, stateOf } from '../lib/phone-spaces.svelte';

  // A space that stopped brutally (ESC-81): when, the agents that went on, « Reprendre » those left to the user.
  const crashed = $derived(shownSpaces(phone.spaces, phone.filter).filter((s) => s.glance?.crash));
  function crashText(s: (typeof phone.spaces)[number]): string {
    const c = s.glance!.crash!;
    const said = t('mobile.band.crash', { name: s.name, time: fTime(c.at), count: c.resumed });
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

  function textOf(s: (typeof phone.spaces)[number]): string {
    if (stateOf(s) === 'refused') return t('mobile.band.refused', { name: s.name, reason: s.conn.reason });
    const at = s.conn.retryAt;
    const seconds = at ? Math.ceil((at - now) / 1000) : 0;
    return seconds > 0 ? t('mobile.band.cut', { name: s.name, seconds }) : t('mobile.band.cutNow', { name: s.name });
  }
</script>

{#each crashed as s (s.id)}
  <div class="band" role="status" data-space={s.id} data-testid="crash-band">
    <Icon name="warn" size={16} />
    <span class="tx">{crashText(s)}</span>
    {#if s.glance?.crash?.toResume}
      <button type="button" onclick={() => crashAct(s.id, 'crash_resume')}>{t('mobile.band.crashResume')}</button>
    {/if}
    <button type="button" onclick={() => crashAct(s.id, 'dismiss_crash')}>{t('mobile.band.crashClose')}</button>
  </div>
{/each}

{#each cut as s (s.id)}
  <div class="band" role="status" data-space={s.id}>
    <Icon name="unlink" size={16} />
    <span class="tx">{textOf(s)}</span>
    {#if stateOf(s) === 'cut'}
      <button type="button" onclick={() => retrySpace(s.id)}>{t('mobile.band.retry')}</button>
    {/if}
  </div>
{/each}

<style>
  .band {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 4px var(--gut) 6px;
    padding: 6px 6px 6px 12px;
    border-radius: var(--r-m);
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
    color: var(--wait);
    font-size: var(--small);
    font-weight: 600;
  }
  .tx {
    flex: 1;
    min-width: 0;
    color: var(--text);
  }
  button {
    flex: none;
    min-height: var(--target);
    padding: 0 12px;
    border: 0;
    border-radius: 10px;
    background: transparent;
    color: var(--wait);
    font-weight: 650;
    cursor: pointer;
  }
</style>
