<script lang="ts">
  // The page "CI watcher" of the options: on or off, and the minutes between two of its rounds. The hub writes them
  // into `config.json`; the watcher reads them before its next round, without a new start. A page of a file (the web
  // hub) has no watcher and no such page. What the person typed is held by the options (Options.svelte): it outlives
  // this page.
  import { tick } from 'svelte';

  import { type CiSettings, intervalProblem } from './lib/ci';
  import { focusFirstInvalid } from 'appkit-ui/formErrors';
  import { t } from './lib/i18n.svelte';

  let {
    settings,
    on = $bindable(),
    minutes = $bindable(),
    changed,
    saving = false,
    onsave,
  }: {
    /** What `config.json` says now. */
    settings: CiSettings;
    /** What the fields hold; `minutes` is null while the field is empty or no number. */
    on: boolean;
    minutes: number | null;
    /** The fields hold something the hub does not have yet. */
    changed: boolean;
    /** The save is on its way: the button says so and the form is busy. */
    saving?: boolean;
    onsave: (on: boolean, intervalMin: number) => void;
  } = $props();

  const text = $derived(minutes === null ? '' : String(minutes));
  const problem = $derived(intervalProblem(text, settings));

  let form: HTMLFormElement | undefined = $state();

  // A wrong interval can be sent: the field says what is wrong (`aria-invalid`, the help text it points to) and the
  // focus goes there, instead of a button that is locked for no visible reason.
  function save(event: SubmitEvent): void {
    event.preventDefault();
    if (problem || minutes === null) {
      void tick().then(() => focusFirstInvalid(form));
      return;
    }
    onsave(on, minutes);
  }
</script>

<form class="ci-options" bind:this={form} novalidate onsubmit={save} aria-label={t('CI watcher')} aria-busy={saving} data-ci-options>
  <label class="switch">
    <input type="checkbox" bind:checked={on} />
    {t('CI watcher: write the verdict of the hosted CI into finished tasks')}
  </label>
  <label class="interval">
    {t('Minutes between two rounds')}
    <input
      type="number"
      inputmode="numeric"
      min={settings.min}
      max={settings.max}
      step="1"
      bind:value={minutes}
      aria-invalid={problem !== null ? 'true' : undefined}
      aria-describedby="ci-interval-help"
      disabled={!on}
    />
  </label>
  <p id="ci-interval-help" class="help" class:bad={problem !== null}>
    {problem ??
      t('{min} to {max}, default {default}. It counts from the next round.', {
        min: settings.min,
        max: settings.max,
        default: settings.default,
      })}
  </p>
  <button type="submit" class="save" disabled={!changed}>{saving ? t('Saving …') : t('Save')}</button>
</form>

<style>
  .ci-options {
    margin-bottom: 0.75rem;
    display: grid;
    gap: 0.5rem;
    justify-items: start;
    padding: 0.6rem;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  label {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    flex-wrap: wrap;
  }
  /* The box stays beside its words, however narrow the window is. */
  .switch {
    flex-wrap: nowrap;
  }
  .switch input {
    flex: none;
  }
  input[type='number'] {
    font: inherit;
    width: 5rem;
    color: var(--text);
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 0.1rem 0.4rem;
  }
  input[type='number']:disabled {
    color: var(--muted);
  }
  input:focus-visible,
  .save:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  .help {
    margin: 0;
    color: var(--muted);
  }
  .help.bad {
    color: var(--bad);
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
    .save {
      min-height: 2.75rem;
    }
  }
</style>
