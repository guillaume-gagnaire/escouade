<script lang="ts">
  // « Rejoindre avec un code » (MT-7, docs/TEAM-MULTI.md § 6.4 and § 12.2, design/team-multi `reconnu`, `rejoindre`):
  // one field, the team code or the link an administrator gave. An invitation link (`escouade://team/join/…`) goes on to
  // « Rejoindre une équipe » on it: its server, the team's six words, then the request. A team code is read (its
  // characters, its server when its link says it) and said as not opened yet: the card and the request of a code are
  // MT-5 and MT-6. Nothing leaves this computer before the user's gesture on the next screen.
  import { untrack } from 'svelte';
  import { t } from '../../lib/i18n';
  import { app } from '../../lib/state.svelte';
  import { readJoin } from '../../lib/team-servers';

  let { server = '', autofocus = false }: { server?: string; autofocus?: boolean } = $props();

  let typed = $state('');
  let said = $state('');
  let field = $state<HTMLInputElement>();

  $effect(() => {
    if (untrack(() => autofocus)) field?.focus();
  });

  function go() {
    const read = readJoin(typed);
    switch (read.kind) {
      case 'empty':
        said = t('servers.join.empty');
        return;
      case 'bad':
        said = t('servers.join.notLink');
        return;
      case 'link':
        said = '';
        app.modal = { kind: 'team', step: 'join', link: read.link };
        return;
      case 'code':
        said = !server && !read.server ? t('servers.join.needServer') : t('servers.join.codeNotYet');
        return;
    }
  }
</script>

<form class="join" onsubmit={(e) => (e.preventDefault(), go())} data-testid="join-code">
  <input
    bind:this={field}
    class="field mono"
    class:bad={!!said}
    bind:value={typed}
    oninput={() => (said = '')}
    aria-label={t('servers.join.label')}
    placeholder={t('servers.join.placeholder')}
    spellcheck="false"
    autocomplete="off"
    data-testid="join-code-field"
  />
  <div><button type="submit" class="btn primary" data-testid="add-server-join">{t('servers.join.go')}</button></div>
  {#if said}<p class="said" role="alert" data-testid="join-code-said">{said}</p>{/if}
</form>

<style>
  .join {
    display: grid;
    gap: 10px;
  }
  .field {
    width: 100%;
    height: var(--control-h);
    padding: 0 12px;
    font-size: 13.5px;
  }
  .field.bad {
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--del) 45%, transparent);
  }
  .said {
    max-width: 62ch;
    margin: 0;
    color: var(--soft);
    font-size: 12.5px;
    line-height: 1.5;
    text-wrap: pretty;
  }
</style>
