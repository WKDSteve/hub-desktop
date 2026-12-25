// The areas behind the first one, in a file of their own: the page starts on Apps and reads this file when one of the
// others is opened for the first time (App.svelte), so the script of every start does not carry them.

export { default as About } from './About.svelte';
export { default as AutoUpdates } from './AutoUpdates.svelte';
export { default as Monitor } from './Monitor.svelte';
export { default as Options } from './Options.svelte';
