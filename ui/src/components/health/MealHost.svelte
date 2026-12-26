<script lang="ts">
  // Where "Log a meal" is drawn: once, over whatever app is open, so that it can
  // be opened from anywhere (`log-meal.ts`, `health.openMeal`).

  import { health } from '../../lib/health/health.svelte'
  import MealSheet from './MealSheet.svelte'
</script>

{#if health.editingMeal}
  <!-- Another meal opened over this one is another sitting. -->
  {#key health.editingMeal.id}
    <MealSheet meal={health.editingMeal} stored={health.editingStored} />
  {/key}
{/if}
