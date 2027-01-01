<script lang="ts">
  // Goals, grouped under the areas they belong to, in the todo app.
  //
  // This was a pane of the Overview, which was the wrong address for it in a
  // way that was only obvious once the Overview stopped being four fixed
  // screens. A goal is what work is *for*: the projects and tasks that make
  // it happen are one click away in this app, "File under" on a project's
  // menu points at it, and reading how a goal is going means reading what is
  // open under it. Keeping it in the reporting app meant leaving the place
  // where the work is to look at the reason for the work.
  //
  // The areas it groups by are not edited here. They are defined once, in
  // Settings under About You, because an area is a fact about the person that
  // four different apps file things under -- not this pane's data.

  import { askByVoice } from '../../lib/ui/action-pane.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import { friendlyDate, formatMinutes, plural } from '../../lib/format'
  import { menu } from '../../lib/ui/menu.svelte'
  import { swipeBetween } from '../../lib/ui/swipe-between'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { goalAreaItems, goalStatusItems } from '../../lib/shell/menus'
  import { details, phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import DetailShell from '../ui/DetailShell.svelte'
  import { GOAL_STATUS_LABELS as STATUS_LABELS } from '../../lib/todo/labels'
  import { panels } from '../../lib/ui/panels.svelte'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { app } from '../../lib/state.svelte'
  import { FORECAST_LABELS, attentionLabel, shelfOf } from '../../lib/goals/goal-plan'
  import { focusOnMount } from '../../lib/ui/focus'
  import type { AreaId, Goal, GoalId, GoalStatus, QuickBackfillPick } from '../../lib/types'
  import { api } from '../../lib/api'
  import { ask, quick, slot } from '../../lib/assistant/quick.svelte'
  import { tracking } from '../../lib/trackers/tracking.svelte'
  import Suggestions from '../ui/Suggestions.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import GoalAttention from './GoalAttention.svelte'
  import GoalExperiments from './GoalExperiments.svelte'
  import GoalPlan from './GoalPlan.svelte'
  import GoalTargets from './GoalTargets.svelte'
  import GoalWeek from './GoalWeek.svelte'
  import Icon from '../ui/Icon.svelte'
  import VideoLinks from '../video/VideoLinks.svelte'
  import SubTabs from '../ui/SubTabs.svelte'
  import { goalPage, talkAbout, talkMessage, type GoalTab } from './goalpage.svelte'
  import type { GoalRow } from '../../lib/goals/purpose.svelte'
  import PaneHeader from '../ui/PaneHeader.svelte'
  import Prop from '../ui/Prop.svelte'
  import DateField from '../ui/DateField.svelte'

  let newGoal = $state<Record<string, string>>({})
  let pendingDelete = $state<{ id: string; title: string } | null>(null)

  const goal = $derived(purpose.selected ? purpose.goal(purpose.selected) : undefined)

  const areaChoices = $derived(goal ? purpose.areasFor(goal) : [])

  /**
   * Move the open goal to the area just picked, or put the select back if
   * the save is refused -- it shows the pick before anything is written.
   */
  async function moveGoal(select: HTMLSelectElement) {
    const target = goal
    if (!target || target.areaId === select.value) return
    if (!(await purpose.saveGoal({ ...$state.snapshot(target), areaId: select.value }))) {
      select.value = target.areaId
    }
  }
  const activity = $derived(goal ? (purpose.activity.get(goal.id) ?? null) : null)

  async function add(areaId: AreaId) {
    const title = (newGoal[areaId] ?? '').trim()
    if (!title) return
    newGoal = { ...newGoal, [areaId]: '' }
    await create(areaId, title)
  }

  /** Write a goal under an area, select it, and ask for its proposals. */
  async function create(areaId: AreaId, title: string): Promise<Goal | null> {
    const made = await purpose.addGoal(areaId, title)
    if (!made) return null
    purpose.selected = made.id

    // Two things at once, both proposals against a goal that already exists.
    //
    // The wording, because "get fitter" is not a goal and "run 10k without
    // stopping" is -- and the difference is what makes it possible to tell
    // whether you got there.
    //
    // And the backfill, because a goal written today has nothing pointing at
    // it: its activity chart is empty and it looks abandoned on the day it
    // was made. Matching it against tasks that have no purpose yet is what
    // makes the balance report useful in week one rather than month three.
    void ask('purpose.goal', () => api.quickGoalWording({ title, areaId })).then((better) => {
      if (better && better !== title) wording = { goalId: made.id, text: better }
    })
    void backfill(made.id)
    return made
  }

  // ── a goal typed without an area ─────────────────────────────────────
  //
  // A goal cannot exist without an area, so unlike a task it cannot be saved
  // first and filed a second later: the title is sent for a suggestion, and
  // whatever comes back -- an area, a new area to make, or no idea -- ends
  // with the person's own say or a note that says where it went.

  let topTitle = $state('')
  let finding = $state(false)
  /** What is waiting on the person: the typed title, and why we are asking. */
  let asking = $state<{ title: string; newArea: string | null; why: string } | null>(null)
  /** Where the last goal went, so it can be moved. Fades by itself. */
  let placed = $state<{ goalId: GoalId } | null>(null)
  let placedTimer: ReturnType<typeof setTimeout> | undefined

  $effect(() => () => clearTimeout(placedTimer))

  function clearPlaced() {
    clearTimeout(placedTimer)
    placed = null
  }

  async function placeGoal(areaId: AreaId, title: string) {
    const made = await create(areaId, title)
    if (!made) {
      // Not written, and the title is still wanted.
      topTitle = title
      return
    }
    asking = null
    placed = { goalId: made.id }
    clearTimeout(placedTimer)
    placedTimer = setTimeout(() => (placed = null), 8000)
  }

  async function addTop() {
    const title = topTitle.trim()
    if (!title || finding) return
    clearPlaced()
    asking = null
    finding = true
    const answer = await purpose.suggestArea(title)
    finding = false
    if (answer?.type === 'area' && purpose.area(answer.areaId)) {
      topTitle = ''
      await placeGoal(answer.areaId, title)
    } else if (answer?.type === 'newArea' && answer.name.trim()) {
      asking = { title, newArea: answer.name.trim(), why: '' }
    } else {
      asking = { title, newArea: null, why: answer?.type === 'unsure' ? answer.why.trim() : '' }
    }
  }

  async function makeAreaFor(name: string, title: string) {
    const area = await purpose.addArea(name)
    if (!area) return
    topTitle = ''
    await placeGoal(area.id, title)
  }

  function chooseAreaFor(event: MouseEvent, title: string) {
    const areas = purpose.activeAreas
    menu.show(
      event,
      areas.length === 0
        ? [{ label: 'No areas yet', disabled: true }]
        : areas.map((a) => ({
            label: a.name,
            dot: a.color,
            run: () => {
              topTitle = ''
              void placeGoal(a.id, title)
            },
          })),
    )
  }

  function moveMenu(event: MouseEvent) {
    const g = placed ? purpose.goal(placed.goalId) : undefined
    if (g) menu.show(event, goalAreaItems(g))
  }

  const placedGoal = $derived(placed ? purpose.goal(placed.goalId) : undefined)
  const placedArea = $derived(placedGoal ? purpose.area(placedGoal.areaId) : undefined)

  // ── proposals against a goal just written ────────────────────────────

  let wording = $state<{ goalId: GoalId; text: string } | null>(null)
  let backfillPicks = $state<QuickBackfillPick[]>([])
  let backfillChips = $state<{ key: string; label: string }[]>([])
  const backfillSlot = slot<QuickBackfillPick[]>()

  async function backfill(goalId: GoalId) {
    await backfillSlot.run(
      'purpose.backfill',
      () => api.quickGoalBackfill(goalId),
      (picks) => {
        backfillPicks = picks ?? []
        backfillChips = backfillPicks.map((p) => ({ key: p.taskId, label: p.title }))
      },
    )
  }

  /** File one existing task under the open goal. The ordinary patch. */
  function acceptBackfill(taskId: string) {
    const target = purpose.selected
    if (!target) return
    todo.patch(taskId, {
      purpose: { type: 'goal', id: target },
    })
  }

  /** The goal whose title is being edited in the rail, if any. */
  let renamingId = $state<GoalId | null>(null)
  let renameDraft = $state('')

  function startRename(target: Goal) {
    renameDraft = target.title
    renamingId = target.id
    purpose.selected = target.id
  }

  async function commitRename() {
    const target = goal
    const title = renameDraft.trim()
    renamingId = null
    if (!target || !title || title === target.title) return
    await purpose.saveGoal({ ...$state.snapshot(target), title })
  }

  function goalMenu(target: Goal): MenuItem[] {
    return tidyMenu([
      {
        label: 'Open goal',
        icon: 'target',
        run: () => todo.setScope({ kind: 'goal', id: target.id }),
      },
      {
        label: 'Targets and notes',
        icon: 'pencil',
        disabled: purpose.selected === target.id,
        run: () => (purpose.selected = target.id),
      },
      { label: 'Rename…', icon: 'pencil', run: () => startRename(target) },
      SEP,
      { label: 'Area', icon: 'compass', items: goalAreaItems(target) },
      { label: 'Status', icon: 'flag', items: goalStatusItems(target) },
      SEP,
      {
        label: 'Delete goal…',
        icon: 'trash',
        danger: true,
        run: () => (pendingDelete = { id: target.id, title: target.title }),
      },
    ])
  }

  // The two shelves: goals with a date to reach, and goals to keep up.
  const SHELVES = [
    { id: 'reaching', label: 'Reaching for', note: 'Goals with a date' },
    { id: 'keeping', label: 'Keeping up', note: 'No end date' },
  ] as const

  /** Each area's goals on one shelf. Keeping up lists every area, to add to. */
  function onShelf(id: 'reaching' | 'keeping') {
    return purpose.byArea
      .map((g) => ({ ...g, goals: g.goals.filter((r) => shelfOf(r.goal) === id) }))
      .filter((g) => id === 'keeping' || g.goals.length > 0)
  }
  const reaching = $derived(onShelf('reaching'))
  const keeping = $derived(onShelf('keeping'))

  /** A row toggles its rail on a desktop; on a phone the goal's page is
   *  shown over the list, and this opens it. A different goal starts on its
   *  Overview. */
  function openRow(id: GoalId) {
    const closing = !phone.on && purpose.selected === id
    if (!closing && purpose.selected !== id) goalPage.tab = 'overview'
    purpose.selected = closing ? null : id
  }

  /** Counts up each time "Add a target" is asked for from the action pane. */
  let addRequest = $state(0)

  /** The goal's pages. Which is open is shared, so the experiments list can open one. */
  const tabs = $derived.by(() => {
    const live = (goal?.experiments ?? []).filter(
      (x) => x.status === 'collecting' || x.status === 'running',
    ).length
    return [
      { id: 'overview' as GoalTab, label: 'Overview' },
      { id: 'plan' as GoalTab, label: 'Plan' },
      { id: 'experiments' as GoalTab, label: 'Experiments', count: live },
    ]
  })
  /** The tab `by` along from the open one, for a phone's swipe. */
  function tabStep(by: number): (() => void) | null {
    const to = tabs[tabs.findIndex((t) => t.id === goalPage.tab) + by]
    return to ? () => (goalPage.tab = to.id) : null
  }

  /** What the goal's menu has that the action pane already does. */
  const IN_PANE = new Set(['Targets and notes', 'Rename…', 'Delete goal…', 'Status'])

  /** What can be done with the open goal, in the action pane. */
  const spec = $derived.by<ActionPaneSpec | null>(() => {
    const now = goal
    if (!now) return null
    const writable = !!app.status?.writable
    const done = now.status === 'done'
    return {
      // A phone's way back is in its top bar.
      back: phone.on ? undefined : { label: 'Close', run: () => (purpose.selected = null) },
      main: {
        id: 'done',
        label: done ? 'Not done' : 'Complete',
        icon: 'tick',
        on: done || undefined,
        disabled: !writable,
        run: () => purpose.saveGoal({ ...$state.snapshot(now), status: done ? 'active' : 'done' }),
      },
      variants: () => goalStatusItems(now),
      voice: askByVoice(),
      actions: [
        tracking.enabled && {
          id: 'target',
          label: 'Add a target',
          icon: 'target',
          run: () => {
            goalPage.tab = 'overview'
            addRequest += 1
          },
        },
        agent.supported && {
          id: 'talk',
          label: 'Talk about it',
          icon: 'sparkle',
          run: () => void talkAbout(talkMessage(now)),
        },
        {
          id: 'delete',
          label: 'Delete goal',
          icon: 'trash',
          danger: true,
          disabled: !writable,
          run: () => (pendingDelete = { id: now.id, title: now.title }),
        },
        { id: 'edit', label: 'Rename', icon: 'pencil', run: () => startRename(now) },
      ],
      more: () => [
        ...(quick.enabled('purpose.backfill') && backfillChips.length === 0
          ? [
              {
                label: 'Find work this already covers',
                icon: 'search' as const,
                run: () => void backfill(now.id),
              },
              SEP,
            ]
          : []),
        ...goalMenu(now).filter((row) => row.kind || !IN_PANE.has(row.label)),
      ],
    }
  })

  // ── A phone's top bar ────────────────────────────────────────────────
  //
  // The list of goals, or the goal opened over it, whose own name stays at
  // the head of its page: pressing that is how it is renamed.

  let topField = $state<HTMLInputElement | null>(null)

  inTopBar(() =>
    goal && details.isOpen('todo')
      ? { back: { label: 'Goals', run: () => details.close('todo') } }
      : {
          title: 'Goals',
          detail: plural(purpose.openGoals.length, 'open goal'),
          actions: [
            purpose.areas.some((r) => !r.archived) && {
              id: 'add',
              label: 'New goal',
              icon: 'plus',
              primary: true,
              run: () => topField?.focus(),
            },
          ],
          more: paneMenu,
        },
  )

  /** The pane itself, where there is no goal under the pointer. */
  function paneMenu(): MenuItem[] {
    return tidyMenu([
      {
        label: 'Edit areas in Settings',
        icon: 'compass',
        run: () => panels.openSettings('profile'),
      },
      { label: 'Back to the tasks', icon: 'list', run: () => todo.setScope({ kind: 'all' }) },
    ])
  }
</script>

<div class="pane column-page">
  <!-- A phone has these in its top bar: `inTopBar`, above. -->
  <PaneHeader heading title="Goals" sub={plural(purpose.openGoals.length, 'open goal')} />

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="scroll goals" oncontextmenu={(e) => menu.show(e, paneMenu())}>
    <div class="page-column goalscol">
      {#if purpose.areas.filter((r) => !r.archived).length === 0}
        <!-- Areas are never written for somebody. A list of what a life is made
         of is a claim, and an application that filled it in would be telling
         its owner who they are. -->
        <EmptyState lead="Set goals for each part of your life">
          {#snippet note()}
            An <em>area</em> is a part of your life, such as Work or Family. A <em>goal</em> is something
            you want in one. Set up your areas to start.
          {/snippet}
          {#snippet action()}
            <button class="btn btn-primary" onclick={() => panels.openSettings('profile')}>
              Set up your areas
            </button>
          {/snippet}
        </EmptyState>
      {:else}
        <div
          class="topadd tucked"
          class:out={topTitle.trim() !== '' || finding || asking !== null || !!placedGoal}
        >
          <div class="adder">
            <Icon name="plus" size={14} />
            <input
              bind:this={topField}
              class="newgoal topnew"
              data-newgoal-top
              placeholder="New goal…"
              aria-label="New goal, in whichever area fits"
              disabled={finding}
              bind:value={topTitle}
              oninput={() => {
                clearPlaced()
                asking = null
              }}
              onkeydown={(e) => {
                if (e.key === 'Enter') void addTop()
                if (e.key === 'Escape') asking = null
              }}
            />
          </div>
          {#if finding}
            <p class="note" role="status">Choosing an area…</p>
          {:else if asking}
            <div class="ask" role="group" aria-label="Where this goal goes">
              {#if asking.newArea}
                <p class="note">
                  None of your areas fits. Make a new area, “{asking.newArea}”, for it?
                </p>
              {:else}
                <p class="note">
                  Which area is this for?{#if asking.why}
                    <span class="why">{asking.why}</span>{/if}
                </p>
              {/if}
              <div class="asked">
                {#if asking.newArea}
                  <button
                    class="btn btn-sm btn-outline"
                    onclick={() => asking && void makeAreaFor(asking.newArea ?? '', asking.title)}
                    >Make area</button
                  >
                {/if}
                <button
                  class={asking.newArea ? 'btn btn-sm' : 'btn btn-sm btn-outline'}
                  onclick={(e) => asking && chooseAreaFor(e, asking.title)}>Choose an area</button
                >
                <button class="btn btn-sm" onclick={() => (asking = null)}>Cancel</button>
              </div>
            </div>
          {:else if placedGoal}
            <p class="note" role="status">
              Added to {placedArea?.icon ?? ''}
              {placedArea?.name ?? 'an area'}.
              <button class="linkbtn" onclick={moveMenu}>Move</button>
            </p>
          {/if}
        </div>
        {#snippet goalRow(row: GoalRow)}
          <li>
            <button
              class="goalrow"
              class:sel={purpose.selected === row.goal.id}
              class:closed={row.goal.status === 'done' || row.goal.status === 'dropped'}
              aria-current={purpose.selected === row.goal.id ? 'true' : undefined}
              oncontextmenu={(e) => menu.show(e, goalMenu(row.goal))}
              onclick={() => openRow(row.goal.id)}
            >
              <Icon name="target" size={14} />
              <span class="gname">{row.goal.title}</span>
              {#if row.goal.status !== 'active'}
                <span class="state">{STATUS_LABELS[row.goal.status]}</span>
              {/if}
              {#if (row.goal.attention ?? 'quiet') !== 'quiet'}
                {@const forecast = row.goal.reviews?.at(-1)?.forecast}
                <span
                  class="drivemark {forecast ?? ''}"
                  title={forecast
                    ? `${attentionLabel(row.goal.attention ?? 'quiet')}: ${FORECAST_LABELS[forecast].toLowerCase()}`
                    : `Jatayu helps with this goal: ${attentionLabel(row.goal.attention ?? 'quiet')}`}
                >
                  <Icon name="wing" size={11} />
                  {forecast
                    ? FORECAST_LABELS[forecast]
                    : attentionLabel(row.goal.attention ?? 'quiet')}
                </span>
              {/if}
              {#if row.goal.horizon}
                <span class="num">by {friendlyDate(row.goal.horizon)}</span>
              {/if}
              {#if row.activity}
                <!-- Not drawn empty: its gap would push this row's date out of
                   line with the others. -->
                {#if row.activity.actualMinutes > 0 || row.activity.openTasks > 0}
                  <span class="num">
                    {#if row.activity.actualMinutes > 0}
                      {formatMinutes(row.activity.actualMinutes)}
                    {/if}
                    {#if row.activity.openTasks > 0}
                      · {row.activity.openTasks} open
                    {/if}
                  </span>
                {/if}
                <!-- Drawn for a goal nothing has happened to as well, so the
                   dates stay in one column. -->
                {#if row.activity.lastTouched}
                  <span class="when">{friendlyDate(row.activity.lastTouched.slice(0, 10))}</span>
                {:else}
                  <span class="when" title="No activity yet">
                    <span aria-hidden="true">–</span>
                    <span class="sr-only">No activity yet</span>
                  </span>
                {/if}
              {/if}
            </button>
          </li>
        {/snippet}

        {#each SHELVES as shelf (shelf.id)}
          {@const groups = shelf.id === 'reaching' ? reaching : keeping}
          {#if groups.length > 0}
            <section class="shelf" aria-labelledby="shelf-{shelf.id}">
              <h2 class="shelfhead" id="shelf-{shelf.id}">
                {shelf.label}
                <span class="shelfnote">{shelf.note}</span>
              </h2>
              {#each groups as group (group.area.id)}
                <div class="areagroup">
                  <button
                    class="areahead"
                    aria-expanded={!purpose.collapsed.has(group.area.id)}
                    onclick={() => purpose.toggleArea(group.area.id)}
                  >
                    <span
                      class="disclose"
                      class:shut={purpose.collapsed.has(group.area.id)}
                      aria-hidden="true"><Icon name="chevron" size={12} /></span
                    >
                    {#if group.area.icon}
                      <span class="glyph">{group.area.icon}</span>
                    {:else}
                      <span class="dot" style="background: {group.area.color}"></span>
                    {/if}
                    <span class="rname">{group.area.name}</span>
                    <span class="num">{plural(group.goals.length, 'goal')}</span>
                  </button>

                  {#if !purpose.collapsed.has(group.area.id)}
                    <ul class="plain">
                      {#each group.goals as row (row.goal.id)}
                        {@render goalRow(row)}
                      {/each}
                    </ul>

                    <!-- A goal written here has no date yet, so it starts on the
                       Keeping up shelf; a date moves it. -->
                    {#if shelf.id === 'keeping'}
                      <div class="adder under" class:filled={!!newGoal[group.area.id]}>
                        <Icon name="plus" size={14} />
                        <input
                          class="newgoal"
                          data-newgoal={group.area.id}
                          placeholder="Something you want under {group.area.name}…"
                          value={newGoal[group.area.id] ?? ''}
                          oninput={(e) =>
                            (newGoal = { ...newGoal, [group.area.id]: e.currentTarget.value })}
                          onkeydown={(e) => {
                            if (e.key === 'Enter') void add(group.area.id)
                          }}
                        />
                      </div>
                    {/if}
                  {/if}
                </div>
              {/each}
            </section>
          {/if}
        {/each}
      {/if}
    </div>
  </div>
</div>

{#if goal}
  <!-- The detail rail, on the right, as this app's task detail is. -->
  <aside class="detail">
    <!-- Beside a pointer it is straight above the goal; a phone has it
         floating at the foot, below. -->
    <DetailShell {spec} label="Actions for this goal">
      <div class="scroll railbody" use:swipeBetween={{ next: tabStep(1), prev: tabStep(-1) }}>
        <header>
          {#if renamingId === goal.id}
            <input
              class="titleedit field"
              aria-label="Goal name"
              bind:value={renameDraft}
              use:focusOnMount
              onblur={commitRename}
              onkeydown={(e) => {
                if (e.key === 'Enter') void commitRename()
                if (e.key === 'Escape') renamingId = null
              }}
            />
          {:else}
            <h2>
              <button class="titlebtn" title="Rename this goal" onclick={() => startRename(goal)}
                >{goal.title}</button
              >
            </h2>
          {/if}
        </header>

        <SubTabs {tabs} bind:value={goalPage.tab} label="This goal" />

        {#if goalPage.tab === 'overview'}
          <!-- "Get fitter" is not a goal; "run 10k without stopping" is. Offered
         against a goal that already exists, so declining costs nothing. -->
          {#if wording && wording.goalId === goal.id}
            <Suggestions
              scope={goal.id}
              items={[{ key: 'w', label: wording.text }]}
              label="Try:"
              onaccept={() => {
                void purpose.saveGoal({ ...$state.snapshot(goal), title: wording!.text })
                wording = null
              }}
              ondismiss={() => (wording = null)}
            />
          {/if}

          <!-- A goal written today points at nothing, so its chart is empty and it
         looks abandoned on the day it was made. These are tasks with no
         purpose yet that it might already cover. -->
          <Suggestions
            scope={goal.id}
            items={backfillChips}
            label="Part of this goal?"
            onaccept={acceptBackfill}
            ondismiss={() => backfillSlot.dismiss(() => (backfillChips = []))}
          />

          <div class="props">
            <!-- Which part of a life it sits under. A goal is moved here, or from
               its menu anywhere it is listed; nothing filed under it moves with
               it or needs to, since everything points at the goal. -->
            <Prop label="Area" for="g-area">
              <select
                id="g-area"
                class="field-quiet"
                value={goal.areaId}
                disabled={!app.status?.writable}
                onchange={(e) => moveGoal(e.currentTarget)}
              >
                {#if !purpose.area(goal.areaId)}
                  <!-- An area that has gone: said, rather than shown as the first one. -->
                  <option value={goal.areaId} disabled>No area</option>
                {/if}
                {#each areaChoices as a (a.id)}
                  <option value={a.id}>{a.icon} {a.name}{a.archived ? ' (retired)' : ''}</option>
                {/each}
              </select>
            </Prop>

            <Prop label="Status" for="g-status">
              <select
                id="g-status"
                class="field-quiet"
                value={goal.status}
                onchange={(e) =>
                  purpose.saveGoal({
                    ...$state.snapshot(goal),
                    status: e.currentTarget.value as GoalStatus,
                  })}
              >
                {#each Object.entries(STATUS_LABELS) as [id, label] (id)}
                  <option value={id}>{label}</option>
                {/each}
              </select>
            </Prop>

            <Prop
              label="By when"
              for="g-horizon"
              tip="With a date it’s under Reaching for, without one under Keeping up."
            >
              <DateField
                id="g-horizon"
                class="field-quiet"
                label="By when"
                value={goal.horizon ?? ''}
                onchange={(iso: string) =>
                  purpose.saveGoal({ ...$state.snapshot(goal), horizon: iso || null })}
              />
            </Prop>
          </div>

          <!-- In their own words, and the one thing the assistant is told about
         the goal before anything else. -->
          <label class="eyebrow lab" for="g-why">Why it matters</label>
          <textarea
            id="g-why"
            class="field-quiet"
            rows="2"
            value={goal.why ?? ''}
            disabled={!app.status?.writable}
            placeholder="In your own words."
            onchange={(e) =>
              purpose.saveGoal({ ...$state.snapshot(goal), why: e.currentTarget.value.trim() })}
          ></textarea>

          <label class="eyebrow lab" for="g-notes">What done looks like</label>
          <textarea
            id="g-notes"
            class="field-quiet"
            rows="4"
            value={goal.notes}
            onchange={(e) =>
              purpose.saveGoal({ ...$state.snapshot(goal), notes: e.currentTarget.value })}
          ></textarea>
          <VideoLinks text={[goal.why, goal.notes].join('\n')} />

          <GoalAttention {goal} disabled={!app.status?.writable} />

          <GoalTargets {goal} request={addRequest} />

          <GoalWeek {goal} />

          {#if activity}
            <h3 class="eyebrow">Filed under it</h3>
            <ul class="tally">
              {#if activity.actualMinutes > 0}<li>
                  {formatMinutes(activity.actualMinutes)} logged
                </li>{/if}
              {#if activity.openTasks > 0}<li>{plural(activity.openTasks, 'task')} open</li>{/if}
              {#if activity.doneTasks > 0}<li>
                  {plural(activity.doneTasks, 'task')} finished
                </li>{/if}
              {#if activity.projects > 0}<li>
                  <button
                    class="link"
                    onclick={() => todo.setScope({ kind: 'goal', id: goal.id })}
                    title="The projects filed under this goal"
                    >{plural(activity.projects, 'project')}</button
                  >
                </li>{/if}
              {#if activity.entries > 0}<li>{plural(activity.entries, 'entry', 'entries')}</li>{/if}
              {#if activity.readings > 0}<li>{plural(activity.readings, 'reading')}</li>{/if}
              {#if activity.items > 0}<li>{plural(activity.items, 'item')} in the Library</li>{/if}
            </ul>
            {#if activity.openTasks === 0 && activity.actualMinutes === 0 && activity.entries === 0 && activity.readings === 0 && (goal.targets?.length ?? 0) === 0}
              <p class="dim small">
                Nothing filed here yet. Add a project, time or a tracker to see progress.
              </p>
            {/if}
          {/if}
        {:else if goalPage.tab === 'plan'}
          <GoalPlan {goal} />
        {:else}
          <GoalExperiments {goal} />
        {/if}
      </div>
    </DetailShell>
  </aside>
{/if}

{#if pendingDelete}
  <ConfirmDialog
    title={'Delete “' + pendingDelete.title + '”?'}
    detail="Its projects, tasks and entries are kept, but no longer count toward a goal. You can restore it from Recently deleted."
    confirmLabel="Delete goal"
    onconfirm={() => {
      const doomed = pendingDelete
      pendingDelete = null
      if (doomed) void purpose.deleteGoal(doomed.id)
    }}
    oncancel={() => (pendingDelete = null)}
  />
{/if}

<style>
  .pane {
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
  }

  .goals {
    flex: 1;
    min-width: 0;
  }
  .page-column.goalscol {
    gap: 0;
  }

  .shelf {
    margin-bottom: var(--sp-8);
  }
  .shelfhead {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    margin: 0 0 var(--sp-2);
    font-size: var(--text-md);
    font-weight: 600;
    color: var(--fg-muted);
  }
  .shelfnote {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-weight: 400;
  }

  .areagroup {
    position: relative;
    margin-bottom: var(--sp-5);
  }

  .areahead {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    width: 100%;
    padding: var(--sp-2) 0;
    text-align: left;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 600;
  }

  /* Points down while open and right when the area is folded away. */
  .disclose {
    display: grid;
    flex: none;
    color: var(--fg-subtle);
    rotate: 90deg;
    transition: rotate var(--fast) var(--ease);
  }
  .disclose.shut {
    rotate: 0deg;
  }

  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }

  .glyph {
    font-size: var(--text-sm);
    line-height: 1;
  }

  .rname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .num,
  .when {
    flex: none;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 400;
    font-variant-numeric: tabular-nums;
  }
  /* The dates in a column of their own down the right. */
  .when {
    min-width: 6.5rem;
    text-align: right;
  }

  .plain {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .goalrow {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    width: 100%;
    min-height: var(--ctl-lg);
    padding: 0 var(--sp-2);
    border-radius: var(--radius);
    color: var(--fg-muted);
    text-align: left;
    font-size: var(--text-base);
  }
  .goalrow:hover {
    background: var(--bg-hover);
  }
  .goalrow.sel {
    background: var(--bg-selected);
  }
  /* A finished goal is a fact worth keeping and not a thing to act on. */
  .goalrow.closed .gname {
    color: var(--fg-subtle);
    text-decoration: line-through;
  }

  /* The goal is what the page is for: its name is the strongest text. */
  .gname {
    flex: 1;
    min-width: 0;
    color: var(--fg);
    font-size: var(--text-md);
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .state {
    flex: none;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
  }

  .topadd {
    margin-bottom: var(--sp-3);
  }
  .topadd .note {
    margin: var(--sp-1) 0 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .topadd .why {
    display: block;
    color: var(--fg-subtle);
  }
  .asked {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }
  .linkbtn {
    border: none;
    background: none;
    padding: 0;
    color: var(--accent);
    font: inherit;
    cursor: pointer;
  }
  .linkbtn:hover {
    text-decoration: underline;
  }

  /* A line to type a goal into, quiet until it is wanted: a plus and words. */
  /* The rows' and the adders' fills reach past the headings' left edge, so
     their marks and words stand on it. */
  .plain,
  .adder {
    margin-inline: calc(-1 * var(--sp-2));
  }
  .adder {
    position: relative;
    display: flex;
    align-items: center;
    color: var(--fg-subtle);
  }
  .adder :global(svg) {
    position: absolute;
    left: var(--sp-2);
    pointer-events: none;
  }
  .newgoal {
    width: 100%;
    height: var(--ctl-lg);
    padding: 0 var(--sp-2) 0 30px;
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: none;
    color: var(--fg);
    font: inherit;
    font-size: var(--text-base);
  }
  .newgoal::placeholder {
    color: var(--fg-subtle);
  }
  .newgoal:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .newgoal:focus {
    outline: none;
    border-color: var(--accent);
    background: var(--bg-raised);
  }
  /* An area's own line waits for the pointer or the keyboard to be in its
     group: one on every group at once said more than the goals did. */
  /* It lies in the gap under its group and takes no height, or every group
     that has one would stand further from the next. */
  .adder.under {
    position: absolute;
    top: 100%;
    left: 0;
    right: 0;
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .adder.under .newgoal {
    height: var(--ctl-sm);
  }
  .areagroup:hover .adder.under,
  .adder.under:focus-within,
  .adder.under.filled {
    opacity: 1;
  }
  :global([data-phone]) .adder.under {
    position: relative;
    top: auto;
    opacity: 1;
  }

  /* ── The rail ───────────────────────────────────────────────────── */

  .detail {
    flex: none;
    width: var(--detail-w);
    display: flex;
    flex-direction: column;
    border-left: 1px solid var(--border);
    background: var(--bg-panel);
  }
  .railbody {
    flex: 1;
    min-height: 0;
    padding: var(--sp-4);
  }

  .detail header {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    margin-bottom: var(--sp-4);
  }

  .detail h2 {
    flex: 1;
    margin: 0;
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: var(--track-title);
    line-height: var(--leading-snug);
  }

  .detail h3 {
    margin: var(--sp-5) 0 var(--sp-2);
  }

  /* The title is the rename affordance, and reads as a heading. */
  .titlebtn {
    max-width: 100%;
    padding: 0;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: text;
  }
  .detail .titleedit {
    flex: 1;
    min-width: 0;
    font-size: var(--text-md);
    font-weight: 600;
  }

  /* What the assistant reckons of it, said in words; the wing carries the
     colour. */
  .drivemark {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex: none;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
    white-space: nowrap;
  }
  .drivemark :global(svg) {
    color: var(--wing-ink);
  }
  .drivemark.onTrack :global(svg) {
    color: var(--success);
  }
  .drivemark.atRisk :global(svg) {
    color: var(--warning);
  }
  .drivemark.offTrack :global(svg) {
    color: var(--danger);
  }

  /* `.eyebrow` supplies the type; this is the label's place above its control. */
  .lab {
    display: block;
    margin: var(--sp-4) 0 var(--sp-1);
  }

  .props select,
  .props :global(.datefield) {
    width: 100%;
    min-width: 0;
  }
  /* What is written stands on the labels' left edge; its field reaches past
     it when pointed at. */
  .detail textarea.field-quiet {
    width: calc(100% + var(--sp-4));
    margin-inline: calc(-1 * var(--sp-2));
    resize: vertical;
    line-height: var(--leading-normal);
  }

  .tally {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }

  /* The projects line in the tally leads to them, so it reads as a link. */
  .link {
    color: inherit;
    font: inherit;
    text-decoration: underline;
    text-decoration-color: var(--border-strong);
    text-underline-offset: 2px;
  }
  .link:hover {
    color: var(--fg);
    text-decoration-color: currentColor;
  }

  .dim {
    color: var(--fg-subtle);
  }
  .small {
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The goal's rail is a page over the list of goals, the whole of the stage,
     scrolling its own length; the way back is in the top bar. */
  :global([data-phone]) .detail {
    position: absolute;
    inset: 0;
    z-index: 3;
    width: auto;
    border-left: none;
    background: var(--stage);
  }
  :global([data-phone]) .railbody {
    padding: 0 var(--sp-4) var(--fab-clear);
  }
  :global([data-phone]) .detail header {
    align-items: center;
    margin: 0 0 var(--sp-2);
    padding: var(--sp-1) 0;
  }
  :global([data-phone]) .small {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .detail textarea.field-quiet {
    width: 100%;
    margin-inline: 0;
    min-height: 96px;
    font-size: var(--text-md);
  }
  :global([data-phone]) .titlebtn {
    min-height: 44px;
  }
  :global([data-phone]) .link {
    display: inline-block;
    padding: var(--sp-2) 0;
  }
  :global([data-phone]) .tally {
    gap: 0;
    font-size: var(--text-base);
  }

  /* The list of goals: a row is a finger tall and may take two lines -- its
     name, and under it what has been done against it. */
  :global([data-phone]) .areahead {
    min-height: 44px;
  }
  :global([data-phone]) .goalrow {
    flex-wrap: wrap;
    min-height: 48px;
    row-gap: 0;
    /* A second line starts under the name, not under the icon. */
    padding: var(--sp-2) var(--sp-2) var(--sp-2) calc(var(--sp-2) + 22px);
  }
  :global([data-phone]) .goalrow > :global(svg) {
    margin-left: -22px;
  }
  :global([data-phone]) .goalrow .gname {
    flex: 1 1 8rem;
    white-space: normal;
  }
  :global([data-phone]) .goalrow .num,
  :global([data-phone]) .goalrow .when,
  :global([data-phone]) .goalrow .state,
  :global([data-phone]) .goalrow .drivemark {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .goalrow .when {
    min-width: 0;
  }
  :global([data-phone]) .newgoal,
  :global([data-phone]) .adder.under .newgoal {
    height: 44px;
  }
</style>
