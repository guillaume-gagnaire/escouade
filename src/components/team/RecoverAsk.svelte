<script lang="ts">
  // « Récupérer une équipe », asked of who runs the server (MT-10, docs/TEAM-MULTI.md § 13): this device draws the token
  // and sends only its fingerprint; the operator reads the request in « À toi », compares the code and answers. Granted,
  // the words of the rescue sheet bring the team back here. No one ever sees a token; the 24 words stay the only key.
  import { onMount } from 'svelte';
  import { fAgo } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { app } from '../../lib/state.svelte';
  import { serverManageApi, shortId, type RecoveryPending } from '../../lib/team-server-manage';
  import { tip } from '../../lib/tip';
  import { errorText } from '../../lib/teams.svelte';

  let {
    server = $bindable(''),
    team: given = '',
    ongranted,
  }: { server?: string; team?: string; ongranted: (r: RecoveryPending) => void } = $props();

  const EVERY_MS = 3000;
  let pending = $state<RecoveryPending[]>([]);
  // svelte-ignore state_referenced_locally
  let team = $state(given);
  let pasted = $state('');
  /** The server has its own certificate, that this device does not know: its fingerprint is to paste. */
  let proof = $state(false);
  let busy = $state(false);
  let failure = $state('');

  async function read() {
    try {
      pending = (await serverManageApi.recoveries()) ?? [];
    } catch (e) {
      failure = errorText(e);
    }
  }
  onMount(() => {
    void read();
    const timer = setInterval(() => void read(), EVERY_MS);
    return () => clearInterval(timer);
  });

  async function ask(host: string, id: string, fingerprint: string | null) {
    busy = true;
    failure = '';
    try {
      const r = await serverManageApi.recoveryAsk(host, id, fingerprint);
      if (r.state === 'needsProof') {
        proof = true;
        return;
      }
      proof = false;
      team = '';
      pasted = '';
      await read();
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function forget(r: RecoveryPending) {
    try {
      await serverManageApi.recoveryForget(r.id);
    } catch (e) {
      failure = errorText(e);
    }
    await read();
  }
</script>

{#if pending.length}
  <ul>
    {#each pending as r (r.id)}
      <li data-testid="recovery-pending" data-state={r.state}>
        <b>
          {t(
            r.state === 'granted'
              ? 'teamServer.recover.granted'
              : r.state === 'refused'
                ? 'teamServer.recover.refused'
                : 'teamServer.recover.waiting',
          )}
        </b>
        <span class="dim" use:tip={r.team}>
          <span class="mono">{shortId(r.team)}</span> · {r.server} · {t('teamServer.recover.asked', { ago: fAgo(r.askedAt, app.now) })}
        </span>
        <span data-testid="recovery-check">
          {r.state === 'granted'
            ? t('teamServer.recover.grantedText')
            : r.state === 'refused'
              ? t('teamServer.recover.refusedText')
              : t('teamServer.recover.waitingText', { code: r.check })}
        </span>
        <div class="acts">
          {#if r.state === 'granted'}
            <button class="btn primary" onclick={() => ongranted(r)} data-testid="recovery-words">{t('team.recover.submit')}</button>
          {:else if r.state === 'refused'}
            <button class="btn" disabled={busy} onclick={() => void ask(r.server, r.team, null)}>{t('teamServer.recover.again')}</button>
          {/if}
          <button class="btn ghost" onclick={() => void forget(r)}>{t('teamServer.recover.forget')}</button>
        </div>
      </li>
    {/each}
  </ul>
{/if}

<p class="lead">{t('teamServer.recover.lead')}</p>
<form onsubmit={(e) => (e.preventDefault(), void ask(server, team, proof ? pasted : null))} data-testid="recovery-ask">
  <label>
    <span class="lbl">{t('team.recover.server')}</span>
    <input
      class="field mono"
      bind:value={server}
      oninput={() => (proof = false)}
      autocomplete="off"
      spellcheck="false"
      placeholder={t('team.create.serverPlaceholder')}
    />
  </label>
  <label>
    <span class="lbl">{t('teamServer.recover.team')}</span>
    <input class="field mono" bind:value={team} autocomplete="off" spellcheck="false" />
    <span class="dim">{t('teamServer.recover.teamHint')}</span>
  </label>
  {#if proof}
    <label>
      <span class="lbl">{t('teamServer.recover.proof')}</span>
      <input class="field mono" bind:value={pasted} autocomplete="off" spellcheck="false" />
      <span class="dim">{t('teamServer.recover.proofHint')}</span>
    </label>
  {/if}
  {#if failure}<p class="error" role="alert">{failure}</p>{/if}
  <div class="acts end">
    <button class="btn primary" disabled={busy || !server.trim() || !team.trim() || (proof && !pasted.trim())}>
      {busy ? t('teamServer.recover.asking') : t('teamServer.recover.ask')}
    </button>
  </div>
</form>

<style>
  ul {
    display: grid;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: grid;
    gap: 4px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--raise-2);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--soft);
    font-size: 13px;
    line-height: 1.5;
  }
  li b {
    color: var(--text);
    font-weight: 620;
  }
  .lead,
  .error {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .lead {
    color: var(--soft);
  }
  .error {
    color: var(--del);
  }
  .dim {
    color: var(--muted);
    font-size: 12px;
  }
  form {
    display: grid;
    gap: 12px;
  }
  label {
    display: grid;
    gap: 5px;
  }
  .lbl {
    color: var(--soft);
    font-size: 12.5px;
    font-weight: 560;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 4px;
  }
  .end {
    justify-content: flex-end;
  }
</style>
