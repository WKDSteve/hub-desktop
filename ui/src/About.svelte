<script lang="ts">
  // "About": which hub this is, its links, and its update: the newest version release, whether there is a newer build,
  // and the button that installs it (or why it cannot here). The page asks GitHub for nothing here: "Check the hub for
  // updates" asks the hub.
  import AboutLinks from 'appkit-ui/AboutLinks.svelte';
  import { aboutHub, type HubStatus } from './lib/about';
  import type { SelfUpdateInfo } from './lib/api';
  import { t } from './lib/i18n.svelte';
  import { LICENSE, REPO_URL, WEB_REPO_URL } from './lib/project';
  import { active, handedOver, jobLabel, reasonText } from './lib/updating';

  /** A tag release of the hub (`vX.Y.Z`), else the commit of the rolling build. */
  const TAG_RELEASE = /^v[0-9]{1,9}\.[0-9]{1,9}\.[0-9]{1,9}$/;

  let {
    version = '',
    build = null,
    self = null,
    web = false,
    status,
    release = null,
    checked = false,
    checking = false,
    problem = null,
    onCheck = () => {},
    onUpdateHub = () => {},
    onVersions = () => {},
  }: {
    /** The version of the hub, as it said hello. */
    version?: string;
    /** The commit the hub was built from; `null` for a release. */
    build?: string | null;
    /** What the hub can do about an update of itself here, and its last one; `null`: nothing (web hub, older hub). */
    self?: SelfUpdateInfo | null;
    /** The page is the web hub (one file): it runs nothing. */
    web?: boolean;
    /** What is known about a newer build. */
    status: HubStatus;
    /** The newest version release the hub was told of; `null`: none, or not asked (`checked`). */
    release?: string | null;
    /** The hub was asked and answered. */
    checked?: boolean;
    checking?: boolean;
    /** Why the last question had no answer. */
    problem?: string | null;
    onCheck?: () => void;
    /** The person asked for the update of the hub (the button is only there when it can run here). */
    onUpdateHub?: () => void;
    /** The window "Versions". */
    onVersions?: () => void;
  } = $props();

  const selfJob = $derived(self?.job ?? null);
  // A hand-over ends this hub: the button stays off, there is nothing more to ask of it.
  const selfBusy = $derived(active(selfJob) || handedOver(selfJob));
  const canUpdate = $derived(status.kind === 'newer' && self !== null && self.native === 'ready');
  const releasePage = (tag: string): string => `${REPO_URL}/releases/tag/${tag}`;
</script>

<section aria-labelledby="about-heading" data-about>
  <h2 id="about-heading">{t('About')}</h2>
  <div class="group">
    <p class="line">{t('Hub')}{version ? ` ${aboutHub(version, build)}` : ''}</p>
    <AboutLinks
      repo={REPO_URL}
      repoLabel={t('GitHub repository')}
      license={LICENSE}
      licenseLabel={t('License: {name}', { name: LICENSE.name })}
    />
    <button type="button" onclick={() => onVersions()}>{t('Versions')}</button>
  </div>
  <div class="group" data-hub-release>
    <h3>{t('Updates')}</h3>
    {#if web}
      <p class="line">{t('This page is one file and updates nothing. A new version comes from the repository of the web hub.')}</p>
      <p class="line"><a href={WEB_REPO_URL} target="_blank" rel="noopener noreferrer">{t('Repository of the web hub')}</a></p>
    {:else}
      <p class="line" role="status" data-hub-update>
        {#if status.kind === 'newer' && TAG_RELEASE.test(status.what)}
          {t('GitHub has a newer release of the hub: {tag}.', { tag: status.what })}
          <a href={releasePage(status.what)} target="_blank" rel="noopener noreferrer"
            >{t('Release {tag} of the hub', { tag: status.what })}</a
          >
        {:else if status.kind === 'newer'}
          {t('GitHub has a newer build of the hub: {build}.', { build: status.what })}
          <a href={releasePage('latest')} target="_blank" rel="noopener noreferrer">{t('Rolling release of the hub')}</a>
        {:else if status.kind === 'current'}
          {t('The hub is current.')}
        {:else if status.kind === 'unnamed'}
          {t('GitHub names nothing this build can be compared with.')}
        {:else}
          {t('Not checked yet.')}
        {/if}
      </p>
      {#if release}
        <p class="line">
          <a class="button" href={releasePage(release)} target="_blank" rel="noopener noreferrer" data-version-release>
            {t('Version release {tag}', { tag: release })}
          </a>
        </p>
      {:else if checked}
        <p class="line" data-version-release>{t('There is no version release yet.')}</p>
      {/if}
      {#if self && self.native !== 'ready'}
        <p class="line" data-hub-update-why>{t('The hub cannot update itself here: {why}', { why: reasonText(self.native) })}</p>
      {/if}
      {#if canUpdate}
        <p class="line" id="hub-update-note">
          {t('The update stops the hub and starts the new build; this page then has to be paired again.')}
        </p>
      {/if}
      <div class="actions">
        <button type="button" disabled={checking} onclick={() => onCheck()}>
          {checking ? t('Checking …') : t('Check the hub for updates')}
        </button>
        {#if canUpdate}
          <button
            type="button"
            data-hub-update-button
            aria-describedby="hub-update-note"
            disabled={selfBusy}
            onclick={() => onUpdateHub()}>{t('Update the hub')}</button
          >
        {/if}
      </div>
      {#if problem}<p class="line bad" role="alert">{problem}</p>{/if}
      {#if selfJob}
        <p class="line" class:bad={jobLabel(selfJob).kind === 'failed'} data-hub-update-state>{jobLabel(selfJob).text}</p>
      {/if}
    {/if}
  </div>
</section>

<style>
  h2 {
    font-size: 1.1em;
    margin: 1rem 0 0.5rem;
  }
  .group {
    display: grid;
    gap: 0.4rem;
    justify-items: start;
    margin: 0 0 0.75rem;
    padding: 0.6rem;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  h3 {
    margin: 0;
    font-size: 1em;
  }
  .line {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .bad {
    color: var(--bad);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  a {
    color: var(--accent);
  }
  button,
  .button {
    display: inline-flex;
    align-items: center;
    font: inherit;
    color: var(--text);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 0.1rem 0.75rem;
    min-height: 1.5rem;
    text-decoration: none;
    cursor: pointer;
  }
  button:hover:not(:disabled),
  .button:hover {
    background: var(--line);
  }
  button:disabled {
    cursor: default;
    color: var(--muted);
  }
  button:focus-visible,
  a:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  @media (pointer: coarse) {
    button,
    .button {
      min-height: 2.75rem;
    }
  }
</style>
