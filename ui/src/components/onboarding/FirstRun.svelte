<script lang="ts">
  // The first run, once the vault exists: which screen is showing, and the
  // way between them. Each screen draws itself (`Stage`) and does its own
  // saving; this only says which one, and where Back goes.
  //
  // See docs/plans/onboarding.md for what each asks and why.
  import { onboarding, type StepProps } from '../../lib/onboarding/onboarding.svelte'
  import type { Component } from 'svelte'
  import YouStep from './YouStep.svelte'
  import AppsStep from './AppsStep.svelte'
  import AiStep from './AiStep.svelte'
  import AccountsStep from './AccountsStep.svelte'
  import ComputerStep from './ComputerStep.svelte'
  import MorningStep from './MorningStep.svelte'
  import GoalsStep from './GoalsStep.svelte'
  import ReadyStep from './ReadyStep.svelte'

  let loaded = $state(false)
  void onboarding.load().finally(() => (loaded = true))

  const SCREENS: Record<typeof onboarding.step, Component<StepProps>> = {
    you: YouStep,
    apps: AppsStep,
    ai: AiStep,
    accounts: AccountsStep,
    computer: ComputerStep,
    morning: MorningStep,
    goals: GoalsStep,
    done: ReadyStep,
  }

  const step = $derived(onboarding.step)
  const Screen = $derived(SCREENS[step])
  const at = $derived(Math.max(0, onboarding.steps.indexOf(step)))
</script>

{#if loaded}
  {#key step}
    <Screen
      done={() => onboarding.complete(step)}
      skip={() => onboarding.skip(step)}
      onback={at > 0 ? () => onboarding.back() : null}
      {at}
      of={onboarding.steps.length}
    />
  {/key}
{/if}
