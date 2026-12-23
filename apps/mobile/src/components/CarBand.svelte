<script lang="ts">
  // The band of a car mode that is on without the right to the microphone (ESC-985): said when the app opens, since no
  // agent can be called from the car. « Autoriser » has the phone ask, or opens its settings once it asks no more;
  // « Plus tard » puts it away, across openings: the space's screen goes on saying it.
  import { t } from '$shared/lib/i18n';
  import { allowCar, car, carMuted, laterCar } from '../lib/car.svelte';
</script>

{#if carMuted() && !car.later}
  <div class="band" role="status" data-testid="car-band">
    <i class="m-dot" aria-hidden="true"></i>
    <span class="tx">
      <span class="l1"><b>{t('mobile.car.title')}</b> <span class="st">{t('mobile.car.micState')}</span></span>
      <span class="l2"><span class="sep">{'· '}</span>{t('mobile.car.micWhy')}</span>
    </span>
    <span class="acts">
      <button type="button" onclick={allowCar}>
        {car.access?.microphone === 'denied' ? t('mobile.car.micSettings') : t('mobile.car.micAllow')}
      </button>
      <button type="button" class="quiet" onclick={laterCar}>{t('mobile.car.micLater')}</button>
    </span>
  </div>
{/if}

<style>
  .band {
    display: grid;
    grid-template-columns: 8px minmax(0, 1fr);
    align-items: baseline;
    gap: 0 12px;
    min-height: calc(var(--target) + 12px);
    padding: 10px calc(var(--gut) - 8px + var(--safe-right)) 6px calc(var(--gut) + var(--safe-left));
    background: var(--wait-bg);
    box-shadow:
      inset 0 1px 0 var(--wait-line),
      inset 0 -1px 0 var(--wait-line);
    color: var(--wait-ink);
  }
  .m-dot {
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
  /* Under the text: beside it, two gestures leave no room for what is wrong on a narrow phone. */
  .acts {
    grid-column: 2;
    margin-left: -10px;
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
