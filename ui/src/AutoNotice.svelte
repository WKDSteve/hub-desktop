<script lang="ts">
  // Above the tiles, only when there is something to say: once, that the hub can update by itself and where to
  // switch it on (nothing is ticked until a person does); and what the rounds of the hub installed since a person
  // last looked. Each goes with its button; the hub remembers it for every page.
  import { type AutoUpdateView, hintDue, hintText, installedOf } from './lib/autoupdate';
  import { t } from './lib/i18n.svelte';

  let {
    view,
    apps,
    onOptions = () => {},
    onHintSeen = () => {},
    onSeen = () => {},
  }: {
    view: AutoUpdateView | null;
    /** The apps of the tiles: their names. */
    apps: { id: string; name: string }[];
    /** Go to the options, where the boxes are. */
    onOptions?: () => void;
    onHintSeen?: () => void;
    onSeen?: () => void;
  } = $props();

  const hint = $derived(hintDue(view));
  const installed = $derived(installedOf(view, apps));
</script>

{#if hint || installed.length > 0}
  <section class="notice" aria-labelledby="auto-notice-heading" data-auto-notice>
    <!-- Not "Updates" in its name: the list under the tiles is the region of that name. -->
    <h2 id="auto-notice-heading" class="visually-hidden">{t('Notes of the hub')}</h2>
    {#if installed.length > 0}
      <div class="row" data-auto-installed>
        <ul>
          {#each installed as line (line)}<li>{line}</li>{/each}
        </ul>
        <button type="button" onclick={onSeen}>{t('Got it')}</button>
      </div>
    {/if}
    {#if hint}
      <div class="row" data-auto-hint>
        <p>{hintText()}</p>
        <button type="button" onclick={onOptions}>{t('Open the options')}</button>
        <button type="button" onclick={onHintSeen}>{t('Do not show again')}</button>
      </div>
    {/if}
  </section>
{/if}

<style>
  .notice {
    display: grid;
    gap: 0.4rem;
    margin: 0 0 0.75rem;
    padding: 0.5rem 0.6rem;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: center;
  }
  p,
  ul {
    margin: 0;
  }
  ul {
    padding-left: 1.2rem;
  }
  button {
    font: inherit;
    color: var(--text);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 0.1rem 0.75rem;
    min-height: 1.5rem;
    cursor: pointer;
  }
  button:hover {
    background: var(--line);
  }
  button:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  @media (pointer: coarse) {
    button {
      min-height: 2.75rem;
    }
  }
</style>
