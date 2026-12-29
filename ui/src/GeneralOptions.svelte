<script lang="ts">
  // The page "General" of the options: the language and the look of the page. Both hold in this browser and at once,
  // so there is nothing to save.
  import { LANG_NAMES, LANGS, type LangChoice, msg, t } from './lib/i18n.svelte';
  import { type Theme, THEMES } from './lib/theme';

  const THEME_WORDS: Record<Theme, string> = {
    system: msg('Follow the system'),
    light: msg('Light'),
    dark: msg('Dark'),
  };
  const LANG_WORDS: Record<LangChoice, string> = { system: msg('Follow the browser'), en: LANG_NAMES.en, de: LANG_NAMES.de };
  const LANG_CHOICES: LangChoice[] = ['system', ...LANGS];

  let {
    theme = 'system',
    onTheme = () => {},
    langChoice = 'system',
    onLang = () => {},
  }: {
    /** The look of the page, and what happens when the person picks another. */
    theme?: Theme;
    onTheme?: (theme: Theme) => void;
    /** The language the person picked (`system`: the browser's), and what happens when they pick another. */
    langChoice?: LangChoice;
    onLang?: (choice: LangChoice) => void;
  } = $props();
</script>

<fieldset data-lang-options>
  <legend>{t('Language')}</legend>
  {#each LANG_CHOICES as choice (choice)}
    <label>
      <input type="radio" name="lang" value={choice} checked={langChoice === choice} onchange={() => onLang(choice)} />
      {t(LANG_WORDS[choice])}
    </label>
  {/each}
</fieldset>
<fieldset data-theme-options>
  <legend>{t('Appearance')}</legend>
  {#each THEMES as th (th)}
    <label>
      <input type="radio" name="theme" value={th} checked={theme === th} onchange={() => onTheme(th)} />
      {t(THEME_WORDS[th])}
    </label>
  {/each}
</fieldset>

<style>
  fieldset {
    display: grid;
    gap: 0.4rem;
    justify-items: start;
    margin: 0 0 0.75rem;
    padding: 0.6rem;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  legend {
    margin: 0;
    padding: 0 0.25rem;
  }
  label {
    display: flex;
    gap: 0.5rem;
    align-items: center;
  }
  input:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  @media (pointer: coarse) {
    label {
      min-height: 2.75rem;
    }
  }
</style>
