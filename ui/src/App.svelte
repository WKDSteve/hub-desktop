<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Brand from 'appkit-ui/Brand.svelte';
  import SignOutButton from 'appkit-ui/SignOutButton.svelte';
  import { logoFor } from './lib/icons';
  import ContextMenu from 'appkit-ui/ContextMenu.svelte';
  import Toast from 'appkit-ui/Toast.svelte';
  import { ContextRegistry } from 'appkit-ui/contextmenu';
  import type { App } from './lib/app.svelte';
  import { areas, hasMenu, hasMode, missingReason, moveFocus, otherMode, stopReason } from './lib/tiles';
  import { active, updatable, whyNot } from './lib/updating';
  import MenuBar, { type Menu } from 'appkit-ui/MenuBar.svelte';
  import { helpItems } from 'appkit-ui/docs';
  import { coreTexts, type KitKey, lookup } from 'appkit-ui/i18n';
  import { helpDocs } from './help';
  import { hubStatus } from './lib/about';
  import { LICENSE, REPO_URL } from './lib/project';
  import type { VersionsAsked } from './lib/versions';
  import { ciLines, settingsOf } from './lib/ci';
  import type { Address } from './lib/address';
  import { effectiveTab, type OptionsPageId, TAB_NAMES, type Tab, tabAfterKey, visibleTabs } from './lib/tabs';
  import { applyTheme, loadTheme, saveTheme, type Theme } from './lib/theme';
  import { lang, loadChoice, type LangChoice, resolveLang, saveChoice, setLang, t } from './lib/i18n.svelte';
  import Tile from './Tile.svelte';
  import Updates from './Updates.svelte';
  import AutoNotice from './AutoNotice.svelte';

  let { app, address, code }: { app: App; address: Address; code: string | null } = $props();

  const groups = $derived(areas(app.apps, app.filter));
  // The tiles in the order of the page: what is on the machine, then the rest. One order for the arrow keys.
  // The boxes of the updates without a click: every installed app, whatever the filter hides.
  const installedApps = $derived(app.apps.filter((a) => a.installed));
  const order = $derived([...groups.installed, ...groups.other]);
  let focused = $state<string | null>(null);
  // The one tile that is in the tab order: the one that had the focus last, else the first.
  const tabId = $derived(order.some((a) => a.id === focused) ? focused : (order[0]?.id ?? null));

  let filterBox: HTMLInputElement | undefined = $state();

  // The tabs: Testing only where there is something to show. A tab that went away gives way to the first.
  const shown = $derived(visibleTabs(app.monitor.state !== 'not_configured' || ciLines(app.ci).length > 0));
  const tab = $derived(effectiveTab(app.tab, shown));
  // The area in front is in the address (`#view=testing`): a reload opens it again, Back and Forward walk the areas.
  $effect(() => address.show(app.tab));
  $effect(() => {
    // The focus on an update is for one visit of the list: leaving Apps drops it.
    if (tab !== 'apps' && app.updateFocus !== null) app.updateFocus = null;
  });

  // Testing and the options come with the first opening of one of them, not with the start of the page. A failed load
  // is tried again with the next opening.
  let Areas = $state.raw<typeof import('./areas') | null>(null);
  let areasFailed = $state(false);
  async function loadAreas(): Promise<void> {
    areasFailed = false;
    try {
      Areas = await import('./areas');
    } catch {
      areasFailed = true;
    }
  }
  $effect(() => {
    if (app.phase === 'ready' && tab !== 'apps' && Areas === null) void loadAreas();
  });

  // The options are one float over the page (Options.svelte): the button in the header, Help > About the hub and the
  // note above the tiles open it, each on the page it is about.
  let optionsOpen = $state(false);
  let optionsPage = $state<OptionsPageId>('general');
  let options: { focus(): void } | undefined = $state();
  async function openOptions(page?: OptionsPageId): Promise<void> {
    if (Areas === null) await loadAreas();
    if (Areas === null) {
      app.toast = { kind: 'error', text: t('The options could not be loaded. Load the page again.') };
      return;
    }
    if (page) optionsPage = page;
    const again = optionsOpen;
    optionsOpen = true;
    // Open already: the focus goes to the page that was asked for.
    if (again) {
      await tick();
      options?.focus();
    }
  }

  // The arrow keys walk the areas; Options and Help stand in the same row and are no areas.
  function onAreaKey(event: KeyboardEvent): void {
    if (!(event.target instanceof HTMLElement) || !event.target.closest('.area')) return;
    const to = tabAfterKey(shown, tab, event.key);
    if (to === null) return;
    event.preventDefault();
    app.tab = to;
    document.getElementById(`tab-${to}`)?.focus();
  }

  let langChoice = $state<LangChoice>('system');
  function pickLang(next: LangChoice): void {
    langChoice = next;
    saveChoice(themeStorage(), next);
    setLang(resolveLang(next, navigator.language));
  }
  // The root element says which language the page is in (screen readers, hyphenation, spell check).
  $effect(() => {
    document.documentElement.lang = lang();
  });

  let theme = $state<Theme>('system');
  function themeStorage(): Storage | null {
    try {
      return window.localStorage;
    } catch {
      return null;
    }
  }
  function setTheme(next: Theme): void {
    theme = next;
    saveTheme(themeStorage(), next);
    applyTheme(document.documentElement, next);
  }

  // The second action of a tile (concept 6.1): the mode a click does not open, and keeping it as the default.
  const registry = new ContextRegistry();
  registry.provide('tile', (target) => {
    const tile = app.apps.find((a) => a.id === target.id);
    if (!tile) return undefined;
    // The web hub cannot look at a machine: the one thing a viewer can do is say whether the page is there.
    if (tile.href !== undefined || tile.missing) {
      return [
        {
          kind: 'action',
          label: tile.missing ? t('Mark as present') : t('Mark as not present'),
          onselect: () => void app.mark(tile, !tile.missing),
        },
      ];
    }
    const other = otherMode(tile);
    const there = hasMode(tile, other);
    const hint = there ? undefined : missingReason(tile, other);
    const as = other === 'web' ? t('web app') : t('native app');
    return [
      {
        kind: 'action',
        label: other === 'web' ? t('Open as web app') : t('Open natively'),
        disabled: !there,
        hint,
        onselect: () => void app.launch(tile, other),
      },
      {
        kind: 'action',
        label: t('Make {as} the default', { as }),
        disabled: !there,
        hint,
        onselect: () => void app.makeDefault(tile, other),
      },
      {
        kind: 'action',
        label: t('Stop'),
        disabled: !tile.stoppable,
        hint: tile.stoppable ? undefined : stopReason(tile),
        onselect: () => void app.stop(tile),
      },
      {
        kind: 'action',
        label: t('Update'),
        disabled: !canUpdateTile(tile.id),
        hint: canUpdateTile(tile.id) ? undefined : updateHint(tile.id),
        onselect: () => void app.update(tile),
      },
      // The output of the last update (the lines git and the steps printed), in the Updates tab.
      {
        kind: 'action',
        label: t('Update output →'),
        disabled: !app.updates[tile.id]?.job,
        hint: app.updates[tile.id]?.job ? undefined : t('No update of this app has run yet'),
        onselect: () => app.showUpdate(tile.id),
      },
      // The start with the login: the same state the app shows and switches itself. Only where it can be told.
      ...(typeof tile.autostart === 'boolean'
        ? [
            {
              kind: 'check' as const,
              label: t('Start at login'),
              checked: tile.autostart,
              onselect: () => void app.setAutostart(tile, !tile.autostart),
            },
          ]
        : []),
    ];
  });

  /** The hub can update the app here, and no update of it is on its way. */
  const canUpdateTile = (id: string): boolean => updatable(app.updates[id]) && !active(app.updates[id]?.job);
  const updateHint = (id: string): string =>
    active(app.updates[id]?.job) ? t('An update is on its way') : whyNot(app.updates[id]);

  // The Help menu and the documentation window of the kit, as in the other apps.
  const docs = $derived(helpDocs(lang()));
  // Only `coreTexts`: the words of the kit's repository panel are for an app that shows it.
  const kit = (key: KitKey, params?: Record<string, string | number>): string => lookup(coreTexts[lang()], key, params);
  let docsOpen = $state(false);
  let docsAt = $state<string | null>(null);
  // The window reads Markdown: it comes with the first opening of Help, not with the start of the page.
  let DocsDialog = $state.raw<(typeof import('appkit-ui/DocsDialog.svelte'))['default'] | null>(null);
  async function openDocs(id: string | null): Promise<void> {
    try {
      DocsDialog = (await import('appkit-ui/DocsDialog.svelte')).default;
    } catch {
      app.toast = { kind: 'error', text: t('The help could not be loaded. Load the page again.') };
      return;
    }
    docsAt = id;
    docsOpen = true;
  }
  // The window "Versions": it comes with its first opening, from the Help menu or from the page About of the options.
  let versions = $state.raw<{ Dialog: typeof import('./VersionsDialog.svelte').default; asked: VersionsAsked } | null>(null);
  async function openVersions(): Promise<void> {
    try {
      const Dialog = (await import('./VersionsDialog.svelte')).default;
      versions = { Dialog, asked: { web: !app.canUpdate, version: app.hubSelf?.version ?? app.version, build: app.build } };
    } catch {
      app.toast = { kind: 'error', text: t('The versions could not be loaded. Load the page again.') };
    }
  }
  const menus = $derived<Menu[]>([
    {
      id: 'help',
      label: t('Help'),
      mnemonic: 'H',
      items: [
        {
          kind: 'action',
          label: t('About the hub'),
          disabled: app.phase !== 'ready',
          onselect: () => void openOptions('about'),
        },
        {
          kind: 'action',
          label: t('Keyboard shortcuts'),
          shortcut: '?',
          onselect: () => void openDocs('keys'),
        },
        { kind: 'action', label: t('Versions'), onselect: () => void openVersions() },
        // The shortcuts have an entry of their own above (with the key shown); the list holds the other pages.
        ...helpItems({
          text: kit,
          docs: docs.filter((d) => d.id !== 'keys'),
          opendoc: (id) => void openDocs(id),
          opensearch: () => void openDocs(null),
          repo: { url: REPO_URL },
          license: LICENSE,
        }),
      ],
    },
  ]);

  onMount(() => {
    langChoice = loadChoice(themeStorage());
    setLang(resolveLang(langChoice, navigator.language));
    theme = loadTheme(themeStorage());
    applyTheme(document.documentElement, theme);
    void app.start(code);
    // Fresh when the page is looked at again (concept 5.1), and now and then while it stays in front.
    const refresh = () => void app.reload();
    const onVisible = () => {
      if (document.visibilityState === 'visible') {
        refresh();
        // A watch loop that waited in the hidden tab looks now.
        app.tabShown();
      }
    };
    window.addEventListener('focus', refresh);
    document.addEventListener('visibilitychange', onVisible);
    // Every 10 s, and only while the tab is shown: an app that was started or stopped outside of the hub appears without
    // a click, and the hub sends no event for it. A hidden tab asks nothing; `onVisible` looks once when it is back.
    const timer = setInterval(() => {
      if (document.visibilityState === 'visible') refresh();
    }, 10_000);
    return () => {
      window.removeEventListener('focus', refresh);
      document.removeEventListener('visibilitychange', onVisible);
      clearInterval(timer);
    };
  });

  // Bar and tab show one node per app on this machine, in its colour. A filter changes neither: it only hides tiles.
  const mark = $derived(logoFor(app.apps.filter((a) => a.installed).map((a) => a.id)));
  $effect(() => {
    document.head.querySelector('link[rel="icon"]')?.setAttribute('href', mark);
  });

  function typing(target: EventTarget | null): boolean {
    return (
      target instanceof HTMLElement &&
      (target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName))
    );
  }

  /** The main element of every tile, in the order of the page. */
  const mains = (): HTMLElement[] => [...document.querySelectorAll<HTMLElement>('[data-tile]')];

  function openMenu(id: string): void {
    const el = mains().find((m) => m.dataset['tile'] === id);
    if (!el) return;
    const box = el.getBoundingClientRect();
    el.dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: box.left, clientY: box.bottom }),
    );
  }

  function onWindowKey(event: KeyboardEvent): void {
    if (event.ctrlKey || event.metaKey || event.altKey || event.isComposing) return;
    // The documentation window and the window "Versions" are modal: their keys are their own.
    if (docsOpen || versions !== null) return;
    if (typing(event.target)) {
      if (event.key === 'Escape' && event.target === filterBox) {
        app.filter = '';
        filterBox?.blur();
      }
      return;
    }
    if (event.key === '?') {
      event.preventDefault();
      void openDocs(null);
    } else if (tab !== 'apps' || app.phase !== 'ready') {
      // The filter and the buttons of the tools row are only there under Apps.
      return;
    } else if (event.key === '/') {
      event.preventDefault();
      filterBox?.focus();
    } else if (event.key === 'r' && app.canRescan) {
      event.preventDefault();
      void app.rescan();
    }
  }

  function onTileKey(event: KeyboardEvent): void {
    const el = event.target instanceof HTMLElement ? event.target.closest<HTMLElement>('[data-tile]') : null;
    if (!el || event.ctrlKey || event.metaKey || event.altKey) return;
    const id = el.dataset['tile'] ?? '';
    if (event.key === 'Enter' && event.shiftKey) {
      // The second action: the menu, from the keyboard (an installed tile has one).
      event.preventDefault();
      const tile = app.apps.find((a) => a.id === id);
      if (tile && hasMenu(tile)) openMenu(id);
      return;
    }
    const list = mains();
    const boxes = list.map((m) => m.getBoundingClientRect());
    const to = moveFocus(boxes, list.indexOf(el), event.key);
    if (to !== null) {
      event.preventDefault();
      list[to]?.focus();
    }
  }

</script>

<svelte:window onkeydown={onWindowKey} />

{#snippet area(name: Tab)}
  <button
    type="button"
    id={`tab-${name}`}
    class="area"
    aria-current={tab === name ? 'page' : undefined}
    tabindex={tab === name ? 0 : -1}
    onclick={() => (app.tab = name)}
  >
    {t(TAB_NAMES[name])}{#if name === 'apps' && app.updating}<span class="dot" aria-hidden="true"></span><span class="sr-only">
        {t('An update is on its way')}</span
      >{/if}
  </button>
{/snippet}

<header class="bar">
  <Brand label="Hub"><span class="brand-mark"><img src={mark} alt="" width="20" height="20" />Hub</span></Brand>
  <h1 class="sr-only">Hub</h1>
  {#if app.phase === 'ready'}
    <!-- One row: the areas, Options (a float over the page) and the Help menu. The area in front says so (aria-current). -->
    <div class="area-row">
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <nav class="area-row" aria-label={t('Areas of the hub')} onkeydown={onAreaKey}>
        {#each shown as name (name)}
          {@render area(name)}
        {/each}
      </nav>
      <button type="button" id="open-options" class="area" aria-haspopup="dialog" onclick={() => void openOptions()}>
        {t('Options')}
      </button>
      <MenuBar {menus} label={t('Menu of the hub')} />
    </div>
  {:else}
    <MenuBar {menus} label={t('Menu of the hub')} />
  {/if}
  <span class="spacer"></span>
  {#if app.canSignOut}
    <SignOutButton label={t('Sign out')} onsignout={() => app.signOut()} />
  {/if}
</header>
{#if app.phase === 'ready' && tab === 'apps'}
  <!-- Under Apps only: what acts on the tiles. -->
  <section class="tools" aria-label={t('Tools for the apps')}>
    <label class="filter">
      <span class="sr-only">{t('Filter the apps')}</span>
      <input bind:this={filterBox} type="search" spellcheck="false" autocomplete="off" placeholder={t('Filter  (/)')} aria-keyshortcuts="/" bind:value={app.filter} />
    </label>
    {#if app.canRescan}
      <button type="button" class="tool" aria-keyshortcuts="r" onclick={() => void app.rescan()}>{t('Look again')}</button>
    {/if}
    {#if app.canChooseFolder}
      <button type="button" class="tool" onclick={() => void app.chooseFolder()}>{t('Choose the folder of the clones')}</button>
    {/if}
    {#if app.canCheckUpdates}
      <button type="button" class="tool" disabled={app.checking} onclick={() => void app.checkUpdates()}>
        {t('Check for updates')}
      </button>
    {/if}
    {#if app.canUpdate}
      <button
        type="button"
        class="tool"
        disabled={!app.anyUpdatable || app.updating}
        title={app.anyUpdatable ? undefined : t('Nothing can be updated on this machine')}
        onclick={() => void app.updateAll()}
      >
        {app.updating ? t('Updating…') : t('Update all')}
      </button>
    {/if}
  </section>
{/if}

<main>
  {#if app.phase === 'starting'}
    <p role="status">{t('Connecting to the hub…')}</p>
  {:else if app.phase === 'unpaired'}
    <h2>{t('Open the hub with its link')}</h2>
    <p>
      {t('This page has no session. Run')} <code translate="no">hub-desktop open</code>
      {t('in a terminal, or start the hub from its link, and the browser opens it paired.')}
    </p>
  {:else if app.phase === 'error'}
    <h2>{t('The hub does not answer')}</h2>
    <p role="alert" class="problem">{app.problem}</p>
  {:else}
    {#if tab === 'apps'}
      <div id="panel-apps">
      <AutoNotice
        view={app.auto}
        apps={app.apps}
        onOptions={() => void openOptions('updates')}
        onHintSeen={() => void app.autoHintSeen()}
        onSeen={() => void app.autoSeen()}
      />
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div class="areas" onkeydown={onTileKey} role="presentation">
        <section aria-labelledby="installed-heading">
          <h2 id="installed-heading">{t('Installed')}</h2>
          {#if groups.installed.length > 0}
            <ul class="grid">
              {#each groups.installed as tile (tile.id)}
                <Tile
                  app={tile}
                  starting={app.starting[tile.id] !== undefined}
                  failed={app.failed[tile.id]}
                  tab={tabId === tile.id}
                  update={app.hasUpdate(tile.id)}
                  job={app.updates[tile.id]?.job ?? null}
                  canUpdate={canUpdateTile(tile.id)}
                  onupdate={() => void app.update(tile)}
                  onlaunch={() => void app.launch(tile)}
                  onmore={() => openMenu(tile.id)}
                  onfocus={() => (focused = tile.id)}
                />
              {/each}
            </ul>
          {:else}
            <p class="none">{app.filter ? t('No installed app matches.') : t('No app is installed on this machine yet.')}</p>
          {/if}
        </section>
        <section aria-labelledby="other-heading">
          <h2 id="other-heading">{t('Install or download')}</h2>
          {#if groups.other.length > 0}
            <ul class="grid">
              {#each groups.other as tile (tile.id)}
                <Tile
                  app={tile}
                  starting={false}
                  failed={undefined}
                  tab={tabId === tile.id}
                  onlaunch={() => undefined}
                  onmore={() => openMenu(tile.id)}
                  onfocus={() => (focused = tile.id)}
                />
              {/each}
            </ul>
          {:else}
            <p class="none">{app.filter ? t('No other app matches.') : t('Everything is installed.')}</p>
          {/if}
        </section>
      </div>
      <!-- Under the tiles, only when there is something to show: the output of the updates, the lines to type for the
           web pages. A running update marks Apps in the row above. -->
      <Updates
        apps={app.apps}
        updates={app.updates}
        web={!app.canUpdate}
        focus={app.updateFocus}
        onfocused={() => (app.updateFocus = null)}
      />
      </div>
    {:else if Areas === null}
      {#if areasFailed}
        <p role="alert" class="problem">{t('This area could not be loaded. Load the page again.')}</p>
      {:else}
        <p role="status">{t('Loading …')}</p>
      {/if}
    {:else}
      <div id="panel-testing">
        <Areas.Monitor
          monitor={app.monitor}
          ci={app.ci}
          open={app.openCases}
          cases={app.cases}
          ontoggle={(key) => void app.toggleCases(key)}
          canRun={app.canRun}
          onrun={(name, key, file) => void app.runTests(name, key, file)}
        />
      </div>
    {/if}
  {/if}
  {#if DocsDialog}
    <DocsDialog
      open={docsOpen}
      {docs}
      docId={docsAt}
      onclose={() => (docsOpen = false)}
      labels={{
        title: kit('kit.docs.title'),
        label: kit('kit.docs.label'),
        placeholder: kit('kit.docs.placeholder'),
        none: kit('kit.docs.none'),
        list: kit('kit.docs.list'),
        close: kit('kit.dismiss'),
      }}
    />
  {/if}
  {#if versions}
    <versions.Dialog asked={versions.asked} onclose={() => (versions = null)} />
  {/if}
  <!-- Inside the landmark: the menu is drawn at the pointer, but its content belongs to the page (axe: region). -->
  <ContextMenu {registry} label={t('Other ways to open the app')} />
</main>

{#if Areas}
  <Areas.Options
    bind:this={options}
    open={optionsOpen && app.phase === 'ready'}
    bind:page={optionsPage}
    onclose={() => (optionsOpen = false)}
    general={{ theme, onTheme: setTheme, langChoice, onLang: pickLang }}
    auto={app.auto}
    apps={installedApps}
    savingAuto={app.savingAuto}
    onsaveAuto={(all, apps) => void app.saveAuto(all, apps)}
    ci={settingsOf(app.ci)}
    savingCi={app.savingCi}
    onsaveCi={(on, minutes) => void app.saveCi(on, minutes)}
    about={{
      version: app.version,
      build: app.build,
      self: app.hubSelf,
      web: !app.canUpdate,
      status: hubStatus(app.hubSelf?.channel, app.build, app.hubSelf?.version ?? app.version, app.hubCheck, app.hubUpdate),
      release: app.hubCheck?.release ?? null,
      checked: app.hubCheck !== null,
      checking: app.hubChecking,
      problem: app.hubCheckProblem,
      onCheck: () => void app.checkHub(),
      onUpdateHub: () => void app.updateHub(),
      onVersions: () => void openVersions(),
    }}
  />
{/if}

<!-- Above the options: in a narrow window they are a sheet at the lower edge, where the message stands. -->
<div class="messages">
  <Toast
    toast={app.toast}
    onundo={() => undefined}
    ondismiss={() => app.dismissToast()}
    labels={{ undo: t('Undo'), dismiss: t('Dismiss the message') }}
  />
</div>

<style>
  .brand-mark {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
  }
  .messages {
    position: relative;
    z-index: 41;
  }
  .problem {
    overflow-wrap: anywhere;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.75rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--line);
    background: var(--surface);
  }
  .spacer {
    flex: 1;
  }
  /* The row of the tools under the header: a line of its own, set off from the header by the border of the bar. */
  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--line);
  }
  .area-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.1rem;
  }
  .filter input {
    font: inherit;
    color: var(--text);
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 0.2rem 0.5rem;
    min-width: 12rem;
  }
  .tool:disabled {
    cursor: default;
    color: var(--muted);
  }
  .tool {
    font: inherit;
    color: var(--text);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 0.2rem 0.6rem;
    cursor: pointer;
  }
  /* --line, not --accent-soft: the button rests on --surface-2, which the translucent accent hardly changes. */
  .tool:hover:not(:disabled) {
    background: var(--line);
  }
  /* Like the titles of the menu bar of the kit (the Help menu stands among them), the one in front set off. */
  .area {
    font: inherit;
    color: var(--text);
    background: none;
    border: 1px solid transparent;
    border-radius: var(--radius);
    padding: 0.25rem 0.6rem;
    white-space: nowrap;
    cursor: pointer;
  }
  .area:hover {
    background: var(--surface-2);
    border-color: var(--line);
  }
  .area[aria-current='page'] {
    font-weight: 600;
    background: var(--surface-2);
    border-color: var(--line);
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  .dot {
    display: inline-block;
    width: 0.45rem;
    height: 0.45rem;
    margin-left: 0.4rem;
    border-radius: 50%;
    background: var(--accent);
  }
  main {
    padding: 1rem;
  }
  h2 {
    font-size: 1.1em;
    margin: 1rem 0 0.5rem;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(10rem, 1fr));
    gap: 0.75rem;
    padding: 0;
    margin: 0;
  }
  .none {
    color: var(--muted);
  }
</style>
