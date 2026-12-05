<script lang="ts">
  // « La voix en voiture, sur Travail » (CAR-3, docs/CAR.md § 4.2): on a server space, the calls from the car are heard
  // and spoken by the server, not by this computer nor the phone. Whisper and Piper there need no key; a service on line
  // needs its key kept on the server (its file of secrets: « Gardée dans un fichier sur Travail »), never sent back, never
  // on the phone. Each change goes to the server at once. In the page a server serves (BC-3), the same: its core is the
  // server, named by its machine.
  import { coreMachine } from '../../lib/connection.svelte';
  import { t } from '../../lib/i18n';
  import { api, type CarVoiceView } from '../../lib/ipc';
  import { app } from '../../lib/state.svelte';
  import Icon from '../Icon.svelte';
  import SecretsOnServer from '../servers/SecretsOnServer.svelte';
  import Chips from './Chips.svelte';
  import Group from './Group.svelte';
  import Row from './Row.svelte';

  let view = $state<CarVoiceView | null>(null);
  let draft = $state('');
  const core = $derived(coreMachine());
  const shown = $derived(core !== null);
  const name = $derived(core?.name ?? '');

  $effect(() => {
    if (!shown) return;
    void api
      .carVoiceGet()
      .then((v) => (view = v))
      .catch(() => (view = null));
  });

  /** The service whose key the calls need: the one that hears, else the one that speaks. */
  const keyed = $derived.by(() => {
    if (!view) return null;
    const id = view.transcription === 'online' ? view.service : view.speech === 'online' ? view.speechService : null;
    return id ? (view.services.find((s) => s.id === id) ?? { id, label: id }) : null;
  });
  const hasKey = $derived(!!keyed && !!view?.keys.includes(keyed.id));

  async function set(patch: Partial<CarVoiceView>) {
    if (!view) return;
    const next = { ...view, ...patch };
    // A service chosen by default: the first one.
    const first = view.services[0]?.id ?? '';
    try {
      view = await api.carVoiceSet({
        transcription: next.transcription,
        service: next.service || first,
        speech: next.speech,
        speechService: next.speechService || next.service || first,
      });
      app.toast(t('moves.voice.car.saved', { name }));
    } catch (e) {
      app.toast(String(e), 'error');
    }
  }

  async function saveKey() {
    if (!keyed || !draft.trim()) return;
    try {
      view = await api.carVoiceKeySet(keyed.id, draft);
      draft = '';
    } catch (e) {
      app.toast(String(e), 'error');
    }
  }

  async function forgetKey() {
    if (!keyed) return;
    try {
      view = await api.carVoiceKeyDelete(keyed.id);
    } catch (e) {
      app.toast(String(e), 'error');
    }
  }
</script>

{#if shown && view}
  <Group title={t('moves.voice.car.title', { name })}>
    <p class="vnote" data-testid="car-voice">{t('moves.voice.car.desc', { name })}</p>
    {#if !view.onlineAllowed}
      <p class="vnote"><Icon name="lock" size={12} /> {t('moves.voice.car.onlineDenied', { name })}</p>
    {:else}
      <Row label={t('moves.voice.car.hear')}>
        <Chips
          label={t('moves.voice.car.hear')}
          options={[
            { value: 'local', label: t('moves.voice.car.whisper', { name }) },
            { value: 'online', label: t('moves.voice.car.online') },
          ]}
          bind:value={() => (view?.transcription === 'online' ? 'online' : 'local'), (v) => void set({ transcription: v })}
        />
      </Row>
      {#if view.transcription === 'online'}
        <Row label={t('moves.voice.car.service')}>
          <select
            class="field input"
            aria-label={t('moves.voice.car.service')}
            value={view.service}
            onchange={(e) => void set({ service: e.currentTarget.value })}
          >
            {#each view.services as s (s.id)}<option value={s.id}>{s.label}</option>{/each}
          </select>
        </Row>
      {/if}
      <Row label={t('moves.voice.car.speak')}>
        <Chips
          label={t('moves.voice.car.speak')}
          options={[
            { value: 'local', label: t('moves.voice.car.piper', { name }) },
            { value: 'online', label: t('moves.voice.car.online') },
          ]}
          bind:value={() => (view?.speech === 'online' ? 'online' : 'local'), (v) => void set({ speech: v })}
        />
      </Row>
      {#if view.speech === 'online'}
        <Row label={t('moves.voice.car.service')}>
          <select
            class="field input"
            aria-label={t('moves.voice.car.service')}
            value={view.speechService}
            onchange={(e) => void set({ speechService: e.currentTarget.value })}
          >
            {#each view.services as s (s.id)}<option value={s.id}>{s.label}</option>{/each}
          </select>
        </Row>
      {/if}
      {#if keyed}
        <Row
          label={t('moves.voice.car.key', { service: keyed.label })}
          desc={hasKey ? undefined : t('moves.voice.car.keyMissing', { name })}
        >
          <div class="keys" data-car-key={keyed.id}>
            {#if hasKey}
              <span class="ok"><Icon name="check" size={14} />{t('moves.voice.car.keySaved', { name })}</span>
              <button class="btn" onclick={forgetKey}>{t('moves.voice.car.keyDelete')}</button>
            {:else}
              <input
                class="field input mono"
                type="password"
                aria-label={t('moves.voice.car.key', { service: keyed.label })}
                placeholder={t('moves.voice.car.keyPlaceholder')}
                autocomplete="off"
                spellcheck="false"
                bind:value={draft}
                onkeydown={(e) => e.key === 'Enter' && draft.trim() && (e.preventDefault(), void saveKey())}
              />
              <button class="btn" disabled={!draft.trim()} onclick={saveKey}>{t('moves.voice.car.keySave')}</button>
            {/if}
          </div>
        </Row>
        <SecretsOnServer one />
      {/if}
    {/if}
  </Group>
{/if}

<style>
  .vnote {
    margin: 0 0 8px;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
  }
  .keys {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .ok {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--soft);
    font-size: 12.5px;
  }
</style>
