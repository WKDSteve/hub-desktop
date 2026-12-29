<script lang="ts">
  // The options of the hub in one float (`OptionsFloat` of the kit): General, Updates, CI watcher and About are its
  // pages. The page behind it stays usable, so a change of the look shows at once.
  //
  // The kit draws a page anew each time its tab is opened. What a person typed and did not save therefore lives here
  // and not in the page: another tab, or closing the float, loses nothing. This component stays mounted while the
  // float is closed.
  import { type ComponentProps, untrack } from 'svelte';

  import OptionsFloat, { type OptionsPage } from 'appkit-ui/OptionsFloat.svelte';
  import type { ShellKey } from 'appkit-ui/shell';
  import { warnBeforeUnload } from 'appkit-ui/unsaved';
  import About from './About.svelte';
  import AutoUpdates from './AutoUpdates.svelte';
  import CiOptions from './CiOptions.svelte';
  import GeneralOptions from './GeneralOptions.svelte';
  import { type AutoUpdateView, changeable, changesOf } from './lib/autoupdate';
  import type { CiSettings } from './lib/ci';
  import { msg, t } from './lib/i18n.svelte';
  import type { OptionsPageId } from './lib/tabs';

  let {
    open,
    page = $bindable('general'),
    onclose,
    general,
    auto,
    apps,
    savingAuto = false,
    onsaveAuto = () => {},
    ci,
    savingCi = false,
    onsaveCi = () => {},
    about,
  }: {
    open: boolean;
    /** The page in front. One that is not there (no watcher, no updates) gives way to the first. */
    page?: OptionsPageId;
    onclose: () => void;
    general: ComponentProps<typeof GeneralOptions>;
    /** The updates without a click, as the hub says them; `null`: this hub has none, and there is no page for them. */
    auto: AutoUpdateView | null;
    /** The installed apps, in the order of the tiles. */
    apps: { id: string; name: string }[];
    savingAuto?: boolean;
    onsaveAuto?: (all: boolean, apps: Record<string, boolean>) => void;
    /** What `config.json` says of the CI watcher; `null`: there is nothing to set here, and no page for it. */
    ci: CiSettings | null;
    savingCi?: boolean;
    onsaveCi?: (on: boolean, intervalMin: number) => void;
    about: ComponentProps<typeof About>;
  } = $props();

  // The word the float shows, in the catalog of the hub: `shellTexts` of the kit would bring the thirty words of a shell
  // the hub does not have. It asks for the words of its move button too, which is only there with `float`
  // (`floatingIn` of the kit, 5.5 kB): the float of the hub stays where it opens.
  const FLOAT_WORDS: Partial<Record<ShellKey, string>> = {
    'kit.options.close': msg('Close the options'),
  };
  const words = (key: ShellKey): string => t(FLOAT_WORDS[key] ?? key);
  let options: { focus(): void } | undefined = $state();
  /** To the open tab: the options were asked for again while they are open. */
  export function focus(): void {
    options?.focus();
  }

  // The fields of the CI watcher follow the hub until the person changes one; a saved change comes back from the hub.
  let ciOn = $state(true);
  // `bind:value` of a number field is a number, or null while it is empty or no number.
  let ciMinutes = $state<number | null>(5);
  let ciShown: string | null = null;
  $effect(() => {
    // Only what the hub says is tracked: the fields of the person are not.
    const key = ci ? `${ci.on}:${ci.interval_min}` : null;
    untrack(() => {
      if (!ci || key === ciShown) return;
      ciShown = key;
      ciOn = ci.on;
      ciMinutes = ci.interval_min;
    });
  });
  const ciChanged = $derived(ci !== null && (ciOn !== ci.on || ciMinutes !== ci.interval_min));

  // The boxes of the updates likewise. A choice that cannot be used is off, whatever its file says: no box is shown
  // ticked.
  let autoAll = $state(false);
  let autoOwn = $state<Record<string, boolean>>({});
  let autoShown: string | null = null;
  $effect(() => {
    const usable = auto !== null && auto.off === null;
    const key = auto ? JSON.stringify([usable, auto.all, auto.apps, apps.map((a) => a.id)]) : null;
    untrack(() => {
      if (!auto || key === autoShown) return;
      autoShown = key;
      autoAll = usable && auto.all;
      autoOwn = Object.fromEntries(apps.map((a) => [a.id, usable && auto.apps[a.id] === true]));
    });
  });
  const autoChanged = $derived(auto !== null && changeable(auto) && changesOf(auto, autoAll, autoOwn).length > 0);

  // A change that is not saved is lost with the tab of the browser: it asks first, whatever page is in front.
  $effect(() => {
    if (ciChanged || autoChanged) return warnBeforeUnload();
  });

  const pages = $derived<OptionsPage[]>([
    { id: 'general', label: t('General'), content: generalPage },
    ...(auto ? [{ id: 'updates', label: t('Updates'), content: updatesPage }] : []),
    ...(ci ? [{ id: 'ci', label: t('CI watcher'), content: ciPage }] : []),
    { id: 'about', label: t('About'), content: aboutPage, apart: true },
  ]);
</script>

{#snippet generalPage()}
  <div class="measure"><GeneralOptions {...general} /></div>
{/snippet}
{#snippet updatesPage()}
  {#if auto}
    <div class="measure">
      <AutoUpdates
        view={auto}
        {apps}
        bind:all={autoAll}
        bind:own={autoOwn}
        changed={autoChanged}
        saving={savingAuto}
        onsave={onsaveAuto}
      />
    </div>
  {/if}
{/snippet}
{#snippet ciPage()}
  {#if ci}
    <div class="measure">
      <CiOptions
        settings={ci}
        bind:on={ciOn}
        bind:minutes={ciMinutes}
        changed={ciChanged}
        saving={savingCi}
        onsave={onsaveCi}
      />
    </div>
  {/if}
{/snippet}
{#snippet aboutPage()}
  <div class="measure"><About {...about} /></div>
{/snippet}

<OptionsFloat bind:this={options} {open} title={t('Options')} {pages} bind:current={
  () => page, (next) => (page = (next ?? 'general') as OptionsPageId)
} t={words} {onclose} />

<style>
  /* The float is as wide as its content; its text is never wider than it reads well. */
  .measure {
    max-inline-size: 70ch;
  }
</style>
