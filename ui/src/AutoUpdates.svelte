<script lang="ts">
  // The boxes for updates without a click: one for every app and one per installed app, clear until a person ticks
  // them. The hub holds the choice (one file for the family), decides and installs; this form shows it, sends what
  // the person changed on "Save", and says what the last round of the hub came to and why something waited.
  import { untrack } from 'svelte';

  import { warnBeforeUnload } from 'appkit-ui/unsaved';
  import {
    type AutoUpdateView,
    boxLabel,
    boxNote,
    changeable,
    changesOf,
    linesOf,
    roundNote,
  } from './lib/autoupdate';
  import { t } from './lib/i18n.svelte';

  let {
    view,
    apps,
    saving = false,
    onsave = () => {},
  }: {
    /** What the hub holds and what its last round came to. */
    view: AutoUpdateView;
    /** The installed apps, in the order of the tiles. */
    apps: { id: string; name: string }[];
    /** The save is on its way: the button says so and the form is busy. */
    saving?: boolean;
    onsave?: (all: boolean, apps: Record<string, boolean>) => void;
  } = $props();

  // The boxes follow the hub until the person changes one; a saved change comes back from the hub.
  let all = $state(false);
  let own = $state<Record<string, boolean>>({});
  let shown: string | null = null;
  $effect(() => {
    // Only what the hub says is tracked: the boxes of the person are not.
    // A choice that cannot be used is off, whatever its file says: no box is shown ticked.
    const on = view.off === null;
    const key = JSON.stringify([on, view.all, view.apps, apps.map((a) => a.id)]);
    untrack(() => {
      if (key === shown) return;
      shown = key;
      all = on && view.all;
      own = Object.fromEntries(apps.map((a) => [a.id, on && view.apps[a.id] === true]));
    });
  });

  const usable = $derived(changeable(view));
  const changed = $derived(usable && changesOf(view, all, own).length > 0);
  // A box that is ticked and not saved is lost with the tab: the browser asks first.
  $effect(() => {
    if (changed) return warnBeforeUnload();
  });

  const rounds = $derived(
    apps.flatMap((a) => {
      const lines = linesOf(view, a.id);
      return lines.length > 0 ? [{ app: a, lines }] : [];
    }),
  );

  function save(event: SubmitEvent): void {
    event.preventDefault();
    if (!usable) return;
    onsave(all, { ...own });
  }
</script>

<form class="auto" novalidate onsubmit={save} aria-labelledby="auto-heading" aria-busy={saving} data-auto-updates>
  <h3 id="auto-heading">{t('Automatic updates')}</h3>
  <p id="auto-note" class="help" class:bad={view.off !== null} data-auto-note>{boxNote(view)}</p>
  <div class="box">
    <input id="auto-all" type="checkbox" name="all" bind:checked={all} disabled={!usable} aria-describedby="auto-note" />
    <label for="auto-all">{boxLabel(true)}</label>
  </div>
  {#if apps.length > 0}
    <fieldset disabled={!usable}>
      <legend>{t('Only these apps')}</legend>
      {#if all}
        <p id="auto-by-all" class="help">{t('Every app is updated through the box above.')}</p>
      {/if}
      {#each apps as a (a.id)}
        <div class="box">
          <!-- Ticked through the box of the hub: shown ticked, and not changeable until that box is cleared. -->
          <input
            id="auto-app-{a.id}"
            type="checkbox"
            name="app"
            value={a.id}
            checked={all || own[a.id] === true}
            disabled={all}
            aria-describedby={all ? 'auto-by-all' : undefined}
            onchange={(event) => (own = { ...own, [a.id]: event.currentTarget.checked })}
          />
          <label for="auto-app-{a.id}" translate="no">{a.name}</label>
        </div>
      {/each}
    </fieldset>
  {/if}
  <button type="submit" class="save" disabled={!changed}>{saving ? t('Saving …') : t('Save')}</button>

  {#if usable}
    <div class="round" data-auto-round>
      <p class="help">{roundNote(view, rounds.length > 0)}</p>
      {#if rounds.length > 0}
        <ul>
          {#each rounds as { app, lines } (app.id)}
            <li>
              <span class="name" translate="no">{app.name}</span>
              <ul>
                {#each lines as line (line.text)}
                  <li class={line.kind} data-auto-line={line.kind}>{line.text}</li>
                {/each}
              </ul>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}
</form>

<style>
  .auto {
    margin-bottom: 0.75rem;
    display: grid;
    gap: 0.5rem;
    justify-items: start;
    padding: 0.6rem;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  h3 {
    font-size: 1em;
    margin: 0;
  }
  .box {
    display: flex;
    gap: 0.5rem;
    align-items: center;
  }
  fieldset {
    display: grid;
    gap: 0.4rem;
    justify-items: start;
    margin: 0;
    padding: 0.5rem 0.6rem;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  legend {
    margin: 0;
    padding: 0 0.25rem;
  }
  .help {
    margin: 0;
    color: var(--muted);
    max-width: 70ch;
  }
  .help.bad {
    color: var(--bad);
  }
  .round {
    display: grid;
    gap: 0.4rem;
  }
  ul {
    margin: 0;
    padding-left: 1.2rem;
  }
  .name {
    font-weight: 600;
  }
  li.failed {
    color: var(--bad);
  }
  input:focus-visible,
  .save:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  .save {
    font: inherit;
    color: var(--text);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 0.1rem 0.75rem;
    min-height: 1.5rem;
    cursor: pointer;
  }
  .save:hover:not(:disabled) {
    background: var(--line);
  }
  .save:disabled {
    cursor: default;
    color: var(--muted);
  }
  @media (pointer: coarse) {
    .save,
    .box {
      min-height: 2.75rem;
    }
  }
</style>
