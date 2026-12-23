<script lang="ts">
  // Settings → Appearance: the theme, and young Jatayu.

  import { onDestroy } from 'svelte'
  import { agent } from '../lib/agent.svelte'
  import {
    DEFAULT_LOOK,
    PLUMAGES,
    companionOf,
    lookOf,
    type Act,
    type Look,
    type Plumage,
  } from '../lib/companion'
  import Companion from './Companion.svelte'
  import SettingRow from './settings/SettingRow.svelte'
  import SettingsSection from './settings/SettingsSection.svelte'
  import SwitchRow from './settings/SwitchRow.svelte'
  import ThemePicker from './ThemePicker.svelte'

  if (agent.supported) void agent.load()
  const settings = $derived(agent.supported ? agent.settings : null)

  // ── Young Jatayu ─────────────────────────────────────────────────────
  //
  // One bird, and one thing about it to choose: the colour of its feathers.
  // Five swatches and a switch are few enough to show at once, so nothing
  // here is folded away behind a button.

  const look = $derived(settings ? lookOf(settings.companion) : null)

  /**
   * The plumage to come back in when the bird is switched on again. Kept so
   * that hiding it and thinking better of it, in one sitting, does not also
   * repaint it; a bird that was already hidden when this page opened has no
   * colour to remember, and comes back as the default.
   */
  let lastLook: Look = DEFAULT_LOOK

  function pick(plumage: Plumage) {
    lastLook = { plumage }
    void agent.change({ companion: companionOf(lastLook) })
  }

  function show(on: boolean) {
    if (!on && look) lastLook = look
    return agent.change({ companion: on ? companionOf(lastLook) : null })
  }

  /**
   * What the preview acts out, in turn, with what each one means beneath it.
   *
   * A bird in Settings that only sat there would sell the one thing it is for:
   * that the header shows, at a glance, what the assistant is doing.
   */
  const SHOW: { act: Act; caption: string }[] = [
    { act: 'idle', caption: 'Waiting for you' },
    { act: 'listen', caption: 'Listening while you type' },
    { act: 'think', caption: 'Thinking' },
    { act: 'sniff', caption: 'Looking something up' },
    { act: 'type', caption: 'Writing' },
    { act: 'ask', caption: 'Asking before it goes ahead' },
    { act: 'cheer', caption: 'Done' },
    { act: 'droop', caption: 'Something went wrong' },
    { act: 'sleep', caption: 'Not set up, or left alone a while' },
  ]
  let showing = $state(0)
  const showTimer = setInterval(() => (showing = (showing + 1) % SHOW.length), 3800)
  onDestroy(() => clearInterval(showTimer))
</script>

<SettingsSection
  title="Theme"
  info="Match desktop follows the system between Paper and Ink. Glass themes float the sidebar and the page as frosted cards over a coloured backdrop."
  plain
>
  <ThemePicker />
</SettingsSection>

{#if settings}
  <SettingsSection
    title="Young Jatayu"
    info="A young eagle that acts out what the assistant does: looking something up, writing, thinking, waiting for you. It watches the pointer and likes being petted. The wake word is trained on its name, Jatayu."
  >
    <div class="set-pad stage">
      {#if look}
        <Companion {look} act={SHOW[showing]!.act} width={200} height={170} name="Jatayu" />
        <span class="caption">{SHOW[showing]!.caption}</span>
      {:else}
        <span class="caption">Hidden</span>
      {/if}
    </div>
    <SwitchRow
      label="Show young Jatayu"
      hint="Over the conversation, in the rail and in the Assistant app."
      checked={look !== null}
      onchange={show}
    />
    {#if look}
      <SettingRow label="Plumage" child>
        <div class="swatches" role="group" aria-label="Plumage">
          {#each PLUMAGES as plumage (plumage.id)}
            <button
              type="button"
              class="swatch"
              class:on={look.plumage === plumage.id}
              style="--plumage: {plumage.base}"
              aria-pressed={look.plumage === plumage.id}
              aria-label={plumage.label}
              title={plumage.label}
              onclick={() => pick(plumage.id)}
            ></button>
          {/each}
        </div>
      </SettingRow>
    {/if}
  </SettingsSection>
{/if}

<style>
  .stage {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-1);
    min-height: 206px;
  }
  .caption {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-3);
  }
  .swatch {
    position: relative;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 1px solid color-mix(in oklab, var(--fg) 18%, transparent);
    border-radius: 50%;
    background: var(--plumage);
    cursor: pointer;
  }
  /* A finger's worth of target round each. */
  :global([data-phone]) .swatch::after {
    content: '';
    position: absolute;
    inset: -6px;
  }
  .swatch.on {
    box-shadow:
      0 0 0 2px var(--bg),
      0 0 0 4px var(--accent);
  }
</style>
