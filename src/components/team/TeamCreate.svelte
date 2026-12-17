<script lang="ts">
  // The first step of « Créer une équipe » (MT-4, docs/TEAM-MULTI.md § 6.2, design/team-multi `creer`), under its team
  // server in Réglages › Serveurs: a name — no token: the server decides whether this account may create one —, its
  // plate, what comes next, and, in option, the organisation's escrow key (C7-B: pasted, or made here: its secret is
  // shown once, for its holder).
  import { t } from '../../lib/i18n';
  import { initials } from '../../lib/team-window';
  import { errorText, teamsApi, type Created } from '../../lib/teams.svelte';

  let { server, onmade, oncancel }: { server: string; onmade: (c: Created) => void; oncancel: () => void } = $props();

  let name = $state('');
  let escrow = $state(false);
  let holder = $state('');
  let publicKey = $state('');
  /** The secret of a pair made here, shown once. */
  let secret = $state('');
  let copied = $state(false);
  let busy = $state(false);
  let failure = $state('');

  const ready = $derived(!!name.trim() && !busy && (!escrow || (!!holder.trim() && !!publicKey.trim())));

  const steps = $derived([
    { title: t('team.create.step1'), text: t('team.create.step1Text', { server }) },
    { title: t('team.create.step2'), text: t('team.create.step2Text') },
    { title: t('team.create.step3'), text: t('team.create.step3Text') },
  ]);

  async function makePair() {
    failure = '';
    try {
      const pair = await teamsApi.escrowNew(holder);
      publicKey = pair.public;
      secret = pair.secret;
      copied = false;
    } catch (e) {
      failure = errorText(e);
    }
  }

  async function copySecret() {
    try {
      await navigator.clipboard.writeText(secret);
      copied = true;
    } catch {
      copied = false;
    }
  }

  async function create() {
    busy = true;
    failure = '';
    try {
      const made = await teamsApi.create(server, name, escrow ? publicKey : null, escrow ? holder : null);
      secret = '';
      onmade(made);
    } catch (e) {
      failure = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<form class="form" onsubmit={(e) => (e.preventDefault(), ready && create())}>
  <label class="line">
    <span class="lbl">{t('team.create.name')}</span>
    <!-- svelte-ignore a11y_autofocus -->
    <input
      class="field"
      bind:value={name}
      maxlength="80"
      autofocus
      autocomplete="off"
      placeholder={t('team.create.namePlaceholder')}
      data-testid="team-create-name"
    />
  </label>
  <div class="line">
    <span class="lbl">{t('team.create.plaque')}</span>
    <div class="its">
      <span class="plaque" aria-hidden="true" data-testid="team-create-plaque">{name.trim() ? initials(name, 1) : ''}</span>
      <span class="hint">{t('team.create.plaqueHint')}</span>
    </div>
  </div>

  <section aria-label={t('team.create.next')}>
    <h3>{t('team.create.next')}</h3>
    <ol class="steps">
      {#each steps as s, i (i)}
        <li aria-current={i === 0 ? 'step' : undefined}>
          <span class="n" aria-hidden="true">{i + 1}</span>
          <div>
            <b>{s.title}</b>
            <p>{s.text}</p>
          </div>
        </li>
      {/each}
    </ol>
  </section>

  <label class="check">
    <input type="checkbox" bind:checked={escrow} />
    <span>{t('team.create.escrow')}</span>
  </label>
  {#if escrow}
    <div class="escrow">
      <p class="hint">{t('team.create.escrowHint')}</p>
      <label class="row">
        <span class="lbl">{t('team.create.escrowHolder')}</span>
        <input class="field" bind:value={holder} maxlength="120" placeholder={t('team.create.escrowHolderPlaceholder')} />
      </label>
      <label class="row">
        <span class="lbl">{t('team.create.escrowPublic')}</span>
        <input class="field mono" bind:value={publicKey} spellcheck="false" placeholder={t('team.create.escrowPublicPlaceholder')} />
      </label>
      <div><button type="button" class="btn" disabled={!holder.trim()} onclick={makePair}>{t('team.create.escrowMake')}</button></div>
      {#if secret}
        <div class="secret" role="note">
          <p>{t('team.create.escrowSecret')}</p>
          <code class="mono">{secret}</code>
          <div>
            <button type="button" class="btn" onclick={copySecret}>{copied ? t('team.create.copied') : t('team.create.copy')}</button>
          </div>
        </div>
      {/if}
    </div>
  {/if}

  {#if failure}<p class="error" role="alert">{failure}</p>{/if}

  <div class="foot">
    <button type="button" class="btn ghost" onclick={oncancel}>{t('common.cancel')}</button>
    <button type="submit" class="btn primary" disabled={!ready}>{busy ? t('team.create.working') : t('team.create.submit')}</button>
  </div>
</form>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .line {
    display: grid;
    grid-template-columns: 150px minmax(0, 1fr);
    gap: 14px;
    align-items: center;
  }
  .line .lbl {
    color: var(--soft);
    font-size: 13px;
    font-weight: 500;
  }
  .its {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .plaque {
    flex: none;
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 10px;
    background: var(--raise-2);
    box-shadow: inset 0 0 0 1px var(--line-3);
    color: var(--text);
    font-size: 17px;
    font-weight: 700;
  }
  h3 {
    margin: 4px 0 0;
    color: var(--soft);
    font-size: 12.5px;
    font-weight: 600;
  }
  .steps {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .steps li {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 12px;
    align-items: center;
    padding: 11px 0;
  }
  .steps li + li {
    border-top: 1px solid var(--line);
  }
  .steps .n {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1.5px var(--line-3);
    color: var(--muted);
    font-size: 11.5px;
    font-weight: 650;
  }
  .steps li[aria-current] .n {
    box-shadow: inset 0 0 0 1.5px var(--p);
    color: var(--text);
  }
  .steps b {
    font-size: 13px;
    font-weight: 620;
  }
  .steps p {
    margin: 3px 0 0;
    color: var(--muted);
    font-size: 12.5px;
    line-height: 1.45;
  }
  .row {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .lbl {
    color: var(--soft);
    font-size: 12.5px;
    font-weight: 560;
  }
  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.45;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--soft);
    font-size: 13px;
  }
  .escrow {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .secret {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--wait-bg);
    box-shadow: inset 0 0 0 1px var(--wait-line);
    color: var(--text);
    font-size: 12.5px;
  }
  .secret p {
    margin: 0;
  }
  .secret code {
    word-break: break-all;
    font-size: 12px;
  }
  .error {
    margin: 0;
    color: var(--del);
    font-size: 13px;
  }
  .foot {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  @container settings (max-width: 560px) {
    .line {
      grid-template-columns: minmax(0, 1fr);
      gap: 6px;
    }
  }
</style>
