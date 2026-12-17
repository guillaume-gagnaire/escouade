<script lang="ts">
  // What the operator reads of an entry before removing it (MT-10), as the console showed it (`drop-entry`): its team, its
  // stream, its number, its fingerprint, the device that wrote it, when. Never its content, which the server cannot read.
  import { fDateTime, fSize } from '../../../lib/format';
  import { t } from '../../../lib/i18n';
  import type { EntryAsked } from '../../../lib/team-server-manage';

  let { entry: e }: { entry: EntryAsked } = $props();
</script>

<dl data-testid="entry-facts">
  <dt>{t('teamServer.asks.team')}</dt>
  <dd>
    {#if e.teamName}{e.teamName} ·{/if}
    <span class="mono">{e.team}</span>
  </dd>
  <dt>{t('teamServer.asks.stream')}</dt>
  <dd>
    {#if e.project}<span class="mono">{e.project}</span>{:else}{t('teamServer.asks.teamStream')}{/if}
  </dd>
  <dt>{t('teamServer.asks.seq')}</dt>
  <dd>{e.seq}</dd>
  <dt>{t('teamServer.asks.digest')}</dt>
  <dd class="mono">{e.id}</dd>
  <dt>{t('teamServer.asks.device')}</dt>
  <dd class="mono">{e.device}</dd>
  <dt>{t('teamServer.asks.written')}</dt>
  <dd>{fDateTime(e.writtenAt * 1000)} · {fSize(e.size)}</dd>
</dl>

<style>
  dl {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 2px 12px;
    margin: 2px 0 0;
    font-size: 12.5px;
    line-height: 1.5;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    color: var(--soft);
    overflow-wrap: anywhere;
  }
  dd.mono,
  dd .mono {
    font-size: 12px;
  }
</style>
