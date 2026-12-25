<script lang="ts">
  // What a project is about, on its page above its tasks: the words it was
  // made with, or anything worth having to hand. A video linked to there
  // plays there, as in a task's notes.
  import type { Project } from '../../lib/types'
  import { app } from '../../lib/state.svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import VideoLinks from '../video/VideoLinks.svelte'

  let { project }: { project: Project } = $props()

  /** Lines to show where the webview cannot size a field to its words. */
  const rows = $derived(Math.min(6, project.notes.split('\n').length))
</script>

<div class="notes">
  <textarea
    class="field-quiet"
    {rows}
    aria-label="Notes about {project.name}"
    placeholder="Add notes"
    value={project.notes}
    disabled={!app.status?.writable}
    onchange={(e) =>
      todo.saveProject({ ...$state.snapshot(project), notes: e.currentTarget.value.trim() })}
  ></textarea>
  <VideoLinks text={project.notes} />
</div>

<style>
  /* Never more than part of the page: the tasks are what it is for, and what
     does not fit is scrolled to. */
  .notes {
    flex: none;
    max-height: 45%;
    overflow-y: auto;
    padding: 0 var(--page-pad) var(--sp-2);
  }
  textarea {
    width: calc(100% + 2 * var(--sp-2));
    margin-inline: calc(-1 * var(--sp-2));
    color: var(--fg-muted);
    resize: none;
    field-sizing: content;
  }
  /* A small picture until it is played, and then room to watch it. */
  .notes :global(.videos:not(:has(iframe))) {
    max-width: 280px;
  }
  .notes:has(:global(iframe)) {
    max-height: 75%;
  }
  :global([data-phone]) .notes {
    padding-inline: var(--sp-4);
  }
</style>
