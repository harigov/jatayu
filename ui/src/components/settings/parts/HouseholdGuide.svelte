<script lang="ts">
  // How to give other people a Jatayu of their own on this computer. The app
  // holds one person's vault; a server of several is the `jatayu` program,
  // run beside it, so this is the exact commands for this vault. Nothing
  // changes until they are run.
  import { app } from '../../../lib/state.svelte'
  import { notify } from '../../../lib/ui/notify.svelte'
  import { householdCommands } from '../../onboarding/setup-helpers'
  import SettingsSection from '../SettingsSection.svelte'

  let handle = $state('')
  let root = $state('')
  let copied = $state<number | null>(null)

  const commands = $derived(householdCommands(app.status?.path ?? '', handle, root))
  const STEPS = [
    'Make this vault the first one on a new server. It stays where it is.',
    'Start the server, and leave it running. It’s a program of its own, not part of this window.',
    'Add each person. This prints a link for them to join with.',
  ]

  async function copy(i: number) {
    try {
      await navigator.clipboard.writeText(commands[i] ?? '')
      copied = i
      setTimeout(() => (copied = null), 2000)
    } catch {
      notify.error('That couldn’t be copied. Select the command and copy it yourself.')
    }
  }
</script>

<SettingsSection
  title="Share with your household"
  note="A Jatayu for each person, on one computer that stays on. Everybody’s is locked with their own password."
>
  <details class="set-pad">
    <summary>Set up a server</summary>
    <div class="guide">
      <p class="hint">
        Run these in a terminal on the computer that will be the server. They need the
        <code>jatayu</code> command line program, which isn’t part of this app. The project’s README says
        how to get it.
      </p>
      <div class="inputs">
        <label class="field-label">
          Your sign-in name
          <input class="field" bind:value={handle} placeholder="sam" spellcheck="false" />
        </label>
        <label class="field-label">
          Folder for the server
          <input class="field" bind:value={root} placeholder="~/jatayu-server" spellcheck="false" />
        </label>
      </div>

      <ol class="steps">
        {#each commands as command, i (i)}
          <li>
            <span class="say">{STEPS[i]}</span>
            <div class="cmd">
              <code>{command}</code>
              <button class="btn btn-outline btn-sm" onclick={() => copy(i)}
                >{copied === i ? 'Copied' : 'Copy'}</button
              >
            </div>
          </li>
        {/each}
      </ol>

      <p class="hint">
        Then each person installs Jatayu, chooses <b>I already use Jatayu</b> and pastes their link. This
        computer joins the same way.
      </p>
    </div>
  </details>
</SettingsSection>

<style>
  summary {
    cursor: pointer;
  }
  .guide {
    margin-top: var(--sp-4);
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }

  .hint {
    margin: 0;
  }

  .inputs {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(14rem, 1fr));
    gap: var(--sp-3);
  }

  .steps {
    margin: 0;
    padding-left: 1.2rem;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }

  .say {
    display: block;
    margin-bottom: 0.3rem;
    font-size: var(--text-sm);
  }

  .cmd {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
  }

  code {
    flex: 1;
    min-width: 0;
    max-width: 100%;
    overflow-x: auto;
    overflow-wrap: anywhere;
    padding: 0.4rem 0.5rem;
    border-radius: 4px;
    background: var(--bg-sunken);
    font-size: var(--text-xs);
  }

  .guide,
  .steps li {
    min-width: 0;
  }

  :global([data-phone]) .steps {
    padding-left: 1.4rem;
  }
  :global([data-phone]) .cmd {
    flex-direction: column;
    align-items: stretch;
  }
  :global([data-phone]) .cmd .btn {
    min-height: 44px;
  }
  :global([data-phone]) .field {
    font-size: var(--text-md);
    min-height: 44px;
  }
</style>
